#!/usr/bin/env bash
set -euo pipefail
URL="https://github.com/killywilly/rbx-ext/releases/download/v0.1/RBXExt.zip"
DEST="$HOME/Applications"
mkdir -p "$DEST"
echo "[install] Fetching $URL"
curl -fsSL "$URL" -o /tmp/RBXExt.zip
unzip -oq /tmp/RBXExt.zip -d "$DEST"
rm -f /tmp/RBXExt.zip
xattr -dr com.apple.quarantine "$DEST/RBXExt.app" 2>/dev/null || true
echo "[install] Done. Launch: sudo $DEST/RBXExt.app/Contents/MacOS/rbx-gui"
