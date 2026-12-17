#!/usr/bin/env bash
set -euo pipefail

# Build a Linux AppImage for Burnard.
# Prerequisites (on Ubuntu): build-essential pkg-config libgtk-3-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev
# Also needs: appimagetool (or linuxdeploy) available in PATH or downloaded by CI.

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

VERSION="${1:-0.1.0}"
ARCH="x86_64"
APP="Burnard"
APPDIR="$ROOT/target/AppDir"

echo "==> Building release binary"
cargo build --release

echo "==> Creating AppDir"
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin"
mkdir -p "$APPDIR/usr/share/applications"
mkdir -p "$APPDIR/usr/share/icons/hicolor/256x256/apps"

cp "$ROOT/target/release/burnard" "$APPDIR/usr/bin/burnard"
cp "$ROOT/packaging/burnard.desktop" "$APPDIR/usr/share/applications/burnard.desktop"
cp "$ROOT/assets/burnard-256.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/burnard.png"
cp "$ROOT/assets/burnard-256.png" "$APPDIR/burnard.png"
cp "$ROOT/packaging/burnard.desktop" "$APPDIR/burnard.desktop"

# AppRun
cat > "$APPDIR/AppRun" << 'RUN'
#!/usr/bin/env bash
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/burnard" "$@"
RUN
chmod +x "$APPDIR/AppRun"

echo "==> Packaging AppImage"
OUT="$ROOT/Burnard-${ARCH}.AppImage"
if command -v appimagetool >/dev/null 2>&1; then
  appimagetool "$APPDIR" "$OUT"
elif command -v linuxdeploy >/dev/null 2>&1; then
  linuxdeploy --appdir "$APPDIR" --output appimage
  # normalize name
  find "$ROOT" -maxdepth 1 -name '*.AppImage' -newer "$APPDIR/AppRun" -exec mv {} "$OUT" \; || true
else
  echo "ERROR: appimagetool or linuxdeploy not found. Install one of them and retry." >&2
  echo "See: https://github.com/AppImage/appimagetool/releases" >&2
  exit 1
fi

echo "==> Done: $OUT"
