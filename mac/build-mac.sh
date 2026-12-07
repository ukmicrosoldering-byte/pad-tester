#!/bin/bash
# Builds Pad Tester for macOS and packages it as PadTester.app inside "Pad Tester.dmg".
# Run this on a Mac (Apple Silicon or Intel, macOS 11+) from the folder that holds Cargo.toml:
#     bash mac/build-mac.sh
# Needs: Xcode Command Line Tools (xcode-select --install). Rust is installed automatically if missing.
# The result is unsigned: the first time, right-click PadTester.app > Open (or allow it under
# System Settings > Privacy & Security). Signing/notarising needs an Apple Developer ID; see mac/README-mac.txt.
set -euo pipefail
cd "$(dirname "$0")/.."
if ! command -v cargo >/dev/null; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
  source "$HOME/.cargo/env"
fi
rustup target add aarch64-apple-darwin x86_64-apple-darwin
export MACOSX_DEPLOYMENT_TARGET=11.0
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin
OUT=target/mac; rm -rf "$OUT"; mkdir -p "$OUT"
APP="$OUT/PadTester.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
# one universal binary that runs on Apple Silicon and Intel Macs
lipo -create -output "$APP/Contents/MacOS/PadTester" \
  target/aarch64-apple-darwin/release/PadTester target/x86_64-apple-darwin/release/PadTester
# icon from the HTT logo
ICONSET="$OUT/AppIcon.iconset"; mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s mac/AppIcon.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s*2)) $((s*2)) mac/AppIcon.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"
cp mac/Info.plist "$APP/Contents/Info.plist"
# ad-hoc signature so macOS keeps the microphone permission between launches
codesign --force --deep --sign - "$APP"
# disk image with a drag-to-Applications layout
STAGE="$OUT/dmg"; mkdir -p "$STAGE"; cp -R "$APP" "$STAGE/"; ln -s /Applications "$STAGE/Applications"
# explicit size: hdiutil's own estimate can come out too small for a large universal binary ("No space left on device")
SIZE_MB=$(( $(du -sm "$STAGE" | cut -f1) * 2 + 100 ))
hdiutil create -volname "Pad Tester" -srcfolder "$STAGE" -size "${SIZE_MB}m" -ov -format UDZO "$OUT/Pad Tester.dmg"
echo "Done: $OUT/Pad Tester.dmg"
