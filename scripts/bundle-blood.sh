#!/usr/bin/env bash
# Build "Botgma Blood.app", the trial shell written in Blood (blood-app/), next to Botgma.app: its
# own name and identifier, so both can be installed. Needs Blood 0.0.28 (https://github.com/anomalyco/blood).
#
#   scripts/bundle-blood.sh [--out <folder>]
#   default: target/release/bundle/macos
set -euo pipefail
export PATH="$HOME/.cargo/bin:$HOME/.blood/bin:$PATH"
# The oldest macOS Blood's own runtime links for: the engine must not ask for a newer one.
export MACOSX_DEPLOYMENT_TARGET=15.0

repo="$(cd "$(dirname "$0")/.." && pwd)"
out="$repo/target/release/bundle/macos"
[ "${1:-}" = "--out" ] && out="$2"
mkdir -p "$out"
out="$(cd "$out" && pwd)"

cd "$repo"
version="$(cargo xtask version show)"
echo "→ building the engine and the CLI, $version"
cargo build --release --locked -p botgma-ffi -p botgma
mkdir -p blood-app/vendor/lib
cp target/release/libbotgma_ffi.a blood-app/vendor/lib/

app="$out/Botgma Blood.app"
echo "→ building the shell, in $app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
(cd blood-app && blood build app.main -o "$app/Contents/MacOS/botgma-blood")
strip -x "$app/Contents/MacOS/botgma-blood"
cp target/release/botgma "$app/Contents/MacOS/"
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
