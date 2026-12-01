#!/bin/sh
# Builds a release binary into ~/.local/bin (replacing any older one), then
# restarts the core the planned way so running terminals pick up the new build
# (never handing this shell's environment to a core it has to start).
set -eu
cd "$(dirname "$0")/.."
nice -n 10 cargo build --release
bin="${QC_INSTALL_DIR:-${HC_INSTALL_DIR:-$HOME/.local/bin}}"
mkdir -p "$bin"
if [ "$(uname -s)" = Darwin ]; then
  app="target/release/Quoterm Core.app"
  rm -rf "$app"
  sh scripts/mac-bundle target/release/qc "$app"
  bash scripts/mac-sign "$app"
  "$app/Contents/MacOS/qc" --hc-install-bundle "$app/Contents/MacOS/qc" "$bin/qc"
else
  install -m 755 target/release/qc "$bin/qc.new"
  mv -f "$bin/qc.new" "$bin/qc"
  # Until the old names go: herdr-core (an older core restarts by that path) and hc link to qc.
  if [ ! -L "$bin/herdr-core" ]; then ln -s qc "$bin/.herdr-core.$$" && mv -f "$bin/.herdr-core.$$" "$bin/herdr-core"; fi
fi
[ -e "$bin/hc" ] || [ -L "$bin/hc" ] || ln -s qc "$bin/hc"
sh scripts/restart-core.sh "$bin/qc"
