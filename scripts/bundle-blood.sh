#!/usr/bin/env bash
# Build "Botgma Blood.app", the trial of Botgma in Blood: the app (blood-app/) and the `botgma`
# command (blood-cli/), over the engine of blood-engine/. Its own name and identifier, so it can be
# installed next to Botgma.app. Needs Blood 0.0.28 (https://github.com/anomalyco/blood).
#
#   scripts/bundle-blood.sh [--out <folder>]
#   default: target/release/bundle/macos
set -euo pipefail
export PATH="$HOME/.blood/bin:$PATH"

repo="$(cd "$(dirname "$0")/.." && pwd)"
out="$repo/target/release/bundle/macos"
[ "${1:-}" = "--out" ] && out="$2"
mkdir -p "$out"
out="$(cd "$out" && pwd)"

cd "$repo"
app="$out/Botgma Blood.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
scripts/blood-resources.sh "$app/Contents/Resources/engine"
version="$(cat "$app/Contents/Resources/engine/version")"
echo "→ building the app and the command, $version, in $app"
blood build app.main --release -o "$app/Contents/MacOS/botgma-blood"
blood build botgma.main --release -o "$app/Contents/MacOS/botgma"
strip -x "$app/Contents/MacOS/botgma-blood" "$app/Contents/MacOS/botgma"
cp crates/botgma-app/icons/icon.icns "$app/Contents/Resources/icon.icns"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleDisplayName</key><string>Botgma Blood</string>
  <key>CFBundleExecutable</key><string>botgma-blood</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundleIdentifier</key><string>io.github.lucaslaplanche.botgma-blood</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>Botgma Blood</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>15.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
codesign --force --sign - "$app/Contents/MacOS/botgma"
codesign --force --sign - "$app"
codesign --verify --strict "$app"

echo "done — $app"
