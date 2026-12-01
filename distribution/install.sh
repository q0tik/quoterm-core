#!/bin/sh
# Installs qc (Quoterm Core), or updates it:
#
#   curl -fsSL https://raw.githubusercontent.com/q0tik/quoterm-core/releases/core/install.sh | sh
#
# Into ~/.local/bin/qc. Until the old names go (2026-12-31), `herdr-core` and
# `hc` beside it are links to qc (hc only if no other hc exists: some window
# managers ship one). A qc (or an older herdr-core) already there is swapped
# the planned way (qc update --from): running terminals keep running. One
# from a package manager is left to it. QC_VERSION=0.2.0 picks a version;
# QC_RELEASES_URL points elsewhere (tests). Their older names (HC_*, and
# HERDR_RELEASES_URL for QC_RELEASES_URL) still work.
set -eu

releases=${QC_RELEASES_URL:-${HERDR_RELEASES_URL:-https://raw.githubusercontent.com/q0tik/quoterm-core/releases}}
bin=${QC_INSTALL_DIR:-${HC_INSTALL_DIR:-$HOME/.local/bin}}
want_version=${QC_VERSION:-${HC_VERSION:-}}
bundle_only=${QC_BUNDLE_ONLY:-${HC_BUNDLE_ONLY:-0}}

say() { printf '%s\n' "$*"; }
fail() { say "qc: $*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || fail "needs $1"; }
need curl
need tar

case "$(uname -s)" in
  Linux) os=linux ;;
  Darwin) os=macos ;;
  *) fail "qc runs on Linux and macOS for now" ;;
esac
case "$(uname -m)" in
  x86_64 | amd64) arch=x86_64 ;;
  arm64 | aarch64) arch=aarch64 ;;
  *) fail "no build for $(uname -m)" ;;
esac
target="$os-$arch"

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1
  else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

tmp=$(mktemp -d)
trap 'rm -rf "$tmp" "$bin/qc.staged" "$bin/herdr-core.staged"' EXIT

manifest="$releases/core/latest.json"
[ -n "$want_version" ] && manifest="$releases/core/$want_version/manifest.json"
curl -fsSL "$manifest" -o "$tmp/manifest.json" || fail "cannot reach $manifest"
# Read without jq: the manifest is flat enough for sed once spaces are gone.
flat=$(tr -d '\n ' < "$tmp/manifest.json")
entry=$(printf '%s' "$flat" | sed -n "s/.*\"$target\":{\([^}]*\)}.*/\1/p")
url=$(printf '%s' "$entry" | sed -n 's/.*"url":"\([^"]*\)".*/\1/p')
want=$(printf '%s' "$entry" | sed -n 's/.*"sha256":"\([^"]*\)".*/\1/p')
version=$(printf '%s' "$flat" | sed -n 's/^{"version":"\([^"]*\)".*/\1/p')
[ -n "$url" ] && [ -n "$want" ] || fail "no build for $target in $manifest"

# The installed one: qc, or herdr-core from a release before qc. That one
# swaps in only a build that says hc, not qc: one run by its old name does.
installed=
for name in qc herdr-core; do
  if [ -z "$installed" ] && [ -x "$bin/$name" ]; then installed=$bin/$name; fi
done
name=qc
case $installed in */herdr-core) name=herdr-core ;; esac

# Tells the release server's download counter a new install from an update;
# the file is the same either way. Only plain URLs on the release server in
# use are marked: one with a query or fragment (a mirror's signed URL) is
# fetched exactly as the manifest gives it.
src=install
if [ -n "$installed" ]; then src=update; fi
case $url in
  *[?#]*) download=$url ;;
  "$releases"/*) download="$url?src=$src" ;;
  *) download=$url ;;
esac
curl -fsSL "$download" -o "$tmp/qc.tar.gz" || fail "download failed: $url"
[ "$(sha256 "$tmp/qc.tar.gz")" = "$want" ] || fail "the download is damaged (checksum mismatch); try again"
tar -xzf "$tmp/qc.tar.gz" -C "$tmp"
# Releases before qc hold herdr-core and Herdr Core.app instead of qc's names.
packed=$tmp/$name
[ -e "$packed" ] || packed=$tmp/qc
[ -e "$packed" ] || packed=$tmp/herdr-core
app="$tmp/Quoterm Core.app/Contents/MacOS/qc"
[ -x "$app" ] || app="$tmp/Herdr Core.app/Contents/MacOS/herdr-core" # before qc
core=$packed
if ! "$core" --version >/dev/null 2>&1; then
  # A noexec mount under the temp dir fails the check with EACCES, which is
  # not "cannot run here": stage on the destination filesystem and re-check.
  mkdir -p "$bin"
  core=$bin/$name.staged
  cp "$packed" "$core" && chmod 755 "$core" || fail "cannot stage qc in $bin"
  "$core" --version >/dev/null 2>&1 || fail "the downloaded qc does not run on this machine"
fi
# App completion must converge even before the first bundled release exists.
if [ "$bundle_only" = 1 ] && [ ! -x "$app" ]; then
  exit 0
fi
mkdir -p "$bin"

bundle=0
if [ "$os" = macos ] && [ "$(id -u)" != 0 ]; then
  case "$bin" in "$HOME"/*) bundle=1 ;; esac
fi
if [ "$bundle" = 1 ] && [ -x "$app" ]; then
  action=installed
  [ -z "$installed" ] || action=updated
  if [ "$action" = updated ]; then
    was=$("$installed" --version)
    candidate=$("$app" --version)
    # 0.1.22 < 0.1.22-qt.1 < 0.1.22-qt.2 < 0.1.23 (Quoterm's releases on top of Herdr's).
    awk -v old="$was" -v new="$candidate" 'BEGIN {
      sub(/^[hq]c /, "", old); sub(/^[hq]c /, "", new); sub(/-qt\./, ".", old); sub(/-qt\./, ".", new)
      split(old, a, /[.-]/); split(new, b, /[.-]/)
      for (i=1; i<=4; i++) { if (a[i]+0 > b[i]+0) exit 1; if (a[i]+0 < b[i]+0) exit 0 }
    }' || fail "$candidate is older than $was; use qc update --from with --force to downgrade"
  fi
  case "$releases" in
    https://releases.herdr.dev | https://releases.herdr.dev/)
      /usr/bin/codesign --verify --strict -R '=identifier "dev.herdr.core" and anchor apple generic and certificate leaf[subject.OU] = "2W9652Q7QR"' "${app%/Contents/MacOS/*}" || fail "not a signed Herdr release" ;;
  esac
  "$app" --hc-install-bundle "$app" "$bin/qc" || fail "installing Quoterm Core.app failed"
  # A fresh install must not start a core (especially not a system/root core).
  if [ "$action" = updated ]; then
    "$bin/qc" server restart >/dev/null || fail "restarting the core failed"
  fi
  say "qc $version $action as Quoterm Core.app. Recreate pre-update terminals if macOS privacy access is broken; running terminals were kept."
elif [ -n "$installed" ]; then
  # Swapped the planned way, so its terminals keep running. A herdr-core from
  # before qc is swapped in place; the core it restarts renames it qc.
  "$installed" update --from "$core" >/dev/null || fail "updating $installed failed (see above)"
  say "qc updated to $version."
else
  cp "$core" "$bin/qc.new"
  chmod 755 "$bin/qc.new"
  mv -f "$bin/qc.new" "$bin/qc"
  say "qc $version installed into $bin/qc."
fi
# Until the old names go: links to qc for what still runs herdr-core or hc.
[ -e "$bin/qc" ] || [ -L "$bin/qc" ] || ln -s herdr-core "$bin/qc"
[ -e "$bin/herdr-core" ] || [ -L "$bin/herdr-core" ] || ln -s qc "$bin/herdr-core"
if ! command -v hc >/dev/null 2>&1 && [ ! -e "$bin/hc" ] && [ ! -L "$bin/hc" ]; then # hc -> qc
  ln -s qc "$bin/hc"
fi

case ":$PATH:" in
  *":$bin:"*) ;;
  *) say "Add $bin to your PATH to use qc." ;;
esac
say "Agents: qc --skill. People: qc --help."
