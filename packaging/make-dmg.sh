#!/usr/bin/env bash
set -euo pipefail

# Build a macOS .app bundle and DMG for Burnard.
# Run on macOS (used by CI on macos-latest).

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

VERSION="${1:-0.1.0}"
APP="Burnard"
APP_BUNDLE="$ROOT/target/${APP}.app"
DMG="$ROOT/${APP}-macOS.dmg"

echo "==> Building release binary"
cargo build --release

echo "==> Creating app bundle"
rm -rf "$APP_BUNDLE"
mkdir -p "$APP_BUNDLE/Contents/MacOS"
mkdir -p "$APP_BUNDLE/Contents/Resources"

cp "$ROOT/target/release/burnard" "$APP_BUNDLE/Contents/MacOS/burnard"
chmod +x "$APP_BUNDLE/Contents/MacOS/burnard"
cp "$ROOT/packaging/Info.plist" "$APP_BUNDLE/Contents/Info.plist"

# Create .icns from PNG if iconutil/sips are available
if command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
  ICONSET="$ROOT/target/Burnard.iconset"
  rm -rf "$ICONSET"
  mkdir -p "$ICONSET"
  sips -z 16 16     "$ROOT/assets/burnard-256.png" --out "$ICONSET/icon_16x16.png" >/dev/null
  sips -z 32 32     "$ROOT/assets/burnard-256.png" --out "$ICONSET/icon_16x16@2x.png" >/dev/null
  sips -z 32 32     "$ROOT/assets/burnard-256.png" --out "$ICONSET/icon_32x32.png" >/dev/null
  sips -z 64 64     "$ROOT/assets/burnard-256.png" --out "$ICONSET/icon_32x32@2x.png" >/dev/null
  sips -z 128 128   "$ROOT/assets/burnard-256.png" --out "$ICONSET/icon_128x128.png" >/dev/null
  sips -z 256 256   "$ROOT/assets/burnard-256.png" --out "$ICONSET/icon_128x128@2x.png" >/dev/null
  sips -z 256 256   "$ROOT/assets/burnard-256.png" --out "$ICONSET/icon_256x256.png" >/dev/null
  cp "$ROOT/assets/burnard-256.png" "$ICONSET/icon_256x256@2x.png"
  iconutil -c icns "$ICONSET" -o "$APP_BUNDLE/Contents/Resources/icon.icns"
  rm -rf "$ICONSET"
else
  echo "WARN: sips/iconutil not found; skipping .icns generation"
fi

echo "==> Creating DMG"
rm -f "$DMG"
hdiutil create -volname "$APP" -srcfolder "$APP_BUNDLE" -ov -format UDZO "$DMG"

echo "==> Done: $DMG"
