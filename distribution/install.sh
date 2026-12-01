#!/bin/sh
# Installs herdr-core (qc), or updates it:
#
#   curl -fsSL https://raw.githubusercontent.com/q0tik/quoterm-core/releases/core/install.sh | sh
#
# Into ~/.local/bin/qc, with `qc` beside it only if no `qc` exists
# (some window managers ship one). An qc that is already there is swapped
# the planned way (qc update --from): running terminals keep running. One
# from a package manager is left to it. QC_VERSION=0.2.0 picks a version;
# QC_RELEASES_URL points elsewhere (tests).
set -eu

releases=${QC_RELEASES_URL:-https://raw.githubusercontent.com/q0tik/quoterm-core/releases}
bin=${QC_INSTALL_DIR:-$HOME/.local/bin}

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
trap 'rm -rf "$tmp" "$bin/qc.staged"' EXIT

manifest="$releases/core/latest.json"
[ -n "${QC_VERSION:-}" ] && manifest="$releases/core/$QC_VERSION/manifest.json"
curl -fsSL "$manifest" -o "$tmp/manifest.json" || fail "cannot reach $manifest"
# Read without jq: the manifest is flat enough for sed once spaces are gone.
flat=$(tr -d '\n ' < "$tmp/manifest.json")
entry=$(printf '%s' "$flat" | sed -n "s/.*\"$target\":{\([^}]*\)}.*/\1/p")
url=$(printf '%s' "$entry" | sed -n 's/.*"url":"\([^"]*\)".*/\1/p')
want=$(printf '%s' "$entry" | sed -n 's/.*"sha256":"\([^"]*\)".*/\1/p')
version=$(printf '%s' "$flat" | sed -n 's/^{"version":"\([^"]*\)".*/\1/p')
[ -n "$url" ] && [ -n "$want" ] || fail "no build for $target in $manifest"

# Tells the release server's download counter a new install from an update;
# the file is the same either way. Only plain URLs on the release server in
# use are marked: one with a query or fragment (a mirror's signed URL) is
# fetched exactly as the manifest gives it.
src=install
if [ -x "$bin/qc" ]; then src=update; fi
case $url in
  *[?#]*) download=$url ;;
  "$releases"/*) download="$url?src=$src" ;;
  *) download=$url ;;
esac
curl -fsSL "$download" -o "$tmp/hc.tar.gz" || fail "download failed: $url"
[ "$(sha256 "$tmp/hc.tar.gz")" = "$want" ] || fail "the download is damaged (checksum mismatch); try again"
tar -xzf "$tmp/hc.tar.gz" -C "$tmp"
core=$tmp/herdr-core
if ! "$core" --version >/dev/null 2>&1; then
  # A noexec mount under the temp dir fails the check with EACCES, which is
  # not "cannot run here": stage on the destination filesystem and re-check.
  mkdir -p "$bin"
  core=$bin/qc.staged
  cp "$tmp/herdr-core" "$core" && chmod 755 "$core" || fail "cannot stage qc in $bin"
  "$core" --version >/dev/null 2>&1 || fail "the downloaded qc does not run on this machine"
fi
# App completion must converge even before the first bundled release exists.
if [ "${QC_BUNDLE_ONLY:-0}" = 1 ] && [ ! -x "$tmp/Quoterm Core.app/Contents/MacOS/qc" ]; then
  exit 0
fi
mkdir -p "$bin"

bundle=0
if [ "$os" = macos ] && [ "$(id -u)" != 0 ]; then
  case "$bin" in "$HOME"/*) bundle=1 ;; esac
fi
if [ "$bundle" = 1 ] && [ -x "$tmp/Quoterm Core.app/Contents/MacOS/qc" ]; then
  action=installed
  [ ! -x "$bin/qc" ] || action=updated
  bundled="$tmp/Quoterm Core.app/Contents/MacOS/qc"
  if [ "$action" = updated ]; then
    installed=$("$bin/qc" --version)
    candidate=$("$bundled" --version)
    # 0.1.22 < 0.1.22-qt.1 < 0.1.22-qt.2 < 0.1.23 (Quoterm's releases on top of Herdr's).
    awk -v old="$installed" -v new="$candidate" 'BEGIN {
      sub(/^qc /, "", old); sub(/^qc /, "", new); sub(/-qt\./, ".", old); sub(/-qt\./, ".", new)
      split(old, a, /[.-]/); split(new, b, /[.-]/)
      for (i=1; i<=4; i++) { if (a[i]+0 > b[i]+0) exit 1; if (a[i]+0 < b[i]+0) exit 0 }
    }' || fail "$candidate is older than $installed; use qc update --from with --force to downgrade"
  fi
  case "$releases" in
    https://releases.herdr.dev | https://releases.herdr.dev/)
      /usr/bin/codesign --verify --strict -R '=identifier "dev.herdr.core" and anchor apple generic and certificate leaf[subject.OU] = "2W9652Q7QR"' "$tmp/Quoterm Core.app" || fail "not a signed Herdr release" ;;
  esac
  "$bundled" --hc-install-bundle "$bundled" "$bin/qc" || fail "installing Quoterm Core.app failed"
  # A fresh install must not start a core (especially not a system/root core).
  if [ "$action" = updated ]; then
    "$bin/qc" server restart >/dev/null || fail "restarting the core failed"
  fi
  say "qc $version $action as Quoterm Core.app. Recreate pre-update terminals if macOS privacy access is broken; running terminals were kept."
elif [ -x "$bin/qc" ]; then
  # Swapped the planned way, so its terminals keep running.
  "$bin/qc" update --from "$core" >/dev/null || fail "updating $bin/qc failed (see above)"
  say "qc updated to $version."
else
  cp "$core" "$bin/qc.new"
  chmod 755 "$bin/qc.new"
  mv -f "$bin/qc.new" "$bin/qc"
  say "qc $version installed into $bin/qc."
fi
if ! command -v qc >/dev/null 2>&1 && [ ! -e "$bin/hc" ]; then
  ln -s herdr-core "$bin/hc"
fi

case ":$PATH:" in
  *":$bin:"*) ;;
  *) say "Add $bin to your PATH to use qc." ;;
esac
say "Agents: qc --skill. People: qc --help."
