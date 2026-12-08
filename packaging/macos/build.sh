#!/usr/bin/env bash
# Builds dist/Rustle.app and a universal .dmg on macOS (Apple Silicon + Intel).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
APP="$ROOT/dist/Rustle.app"

for target in aarch64-apple-darwin x86_64-apple-darwin; do
    cargo build --release -p rustle --target "$target"
done

rm -rf "$ROOT/dist"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/licenses"
lipo -create -output "$APP/Contents/MacOS/rustle" \
    target/aarch64-apple-darwin/release/rustle target/x86_64-apple-darwin/release/rustle
cp LICENSE "$APP/Contents/Resources/licenses/Rustle-MIT.txt"

ICONS="$(mktemp -d)/rustle.iconset"
mkdir -p "$ICONS"
for size in 16 32 128 256 512; do
    sips -z $size $size packaging/icons/1024x1024.png --out "$ICONS/icon_${size}x${size}.png" >/dev/null
    sips -z $((size * 2)) $((size * 2)) packaging/icons/1024x1024.png --out "$ICONS/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONS" -o "$APP/Contents/Resources/rustle.icns"

NEEDS="$(otool -arch all -l "$APP/Contents/MacOS/rustle" | awk '
    $1 == "cmd" {kind = $2}
    kind == "LC_BUILD_VERSION" && $1 == "minos" {print $2}
    kind == "LC_VERSION_MIN_MACOSX" && $1 == "version" {print $2}' | sort -t. -k1,1n -k2,2n | tail -1)"
NEEDS="${NEEDS:-11.0}"

cat >"$APP/Contents/Info.plist" <<EOT
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Rustle</string>
  <key>CFBundleDisplayName</key><string>Rustle</string>
  <key>CFBundleIdentifier</key><string>io.github.webhookstudios.Rustle</string>
  <key>CFBundleExecutable</key><string>rustle</string>
  <key>CFBundleIconFile</key><string>rustle</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION%%-*}</string>
  <key>CFBundleVersion</key><string>${VERSION%%-*}</string>
  <key>LSMinimumSystemVersion</key><string>$NEEDS</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.music</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>Rustle uses your microphone to record audio tracks in your song.</string>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key><string>Rustle Song</string>
      <key>CFBundleTypeRole</key><string>Editor</string>
      <key>LSHandlerRank</key><string>Owner</string>
      <key>CFBundleTypeExtensions</key>
      <array>
        <string>rustle</string>
      </array>
    </dict>
    <dict>
      <key>CFBundleTypeName</key><string>Audio &amp; MIDI</string>
      <key>CFBundleTypeRole</key><string>Viewer</string>
      <key>LSHandlerRank</key><string>Alternate</string>
      <key>CFBundleTypeExtensions</key>
      <array>
        <string>mid</string>
        <string>midi</string>
        <string>wav</string>
      </array>
    </dict>
  </array>
</dict></plist>
EOT
plutil -lint "$APP/Contents/Info.plist"
codesign --force --sign - "$APP"

DISK="$(mktemp -d)"
cp -R "$APP" "$DISK/"
ln -s /Applications "$DISK/Applications"
hdiutil create -volname Rustle -srcfolder "$DISK" -ov -format UDZO \
    "$ROOT/dist/Rustle-$VERSION-macos-universal.dmg" >/dev/null
echo "Built dist/Rustle-$VERSION-macos-universal.dmg"
