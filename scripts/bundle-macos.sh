#!/usr/bin/env bash
# Build Botgma.app: the desktop app, the `botgma` CLI next to it (the MCP server for Claude
# Code) and the skills folder (installed by Claude with the `skills` MCP tool). Signed ad hoc:
# no Apple Developer account, so build it on the Mac that runs it (a downloaded copy would be
# blocked by Gatekeeper).
#
#   scripts/bundle-macos.sh [--out <folder>]    default: target/release/bundle/macos
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"

repo="$(cd "$(dirname "$0")/.." && pwd)"
out="$repo/target/release/bundle/macos"
while [ $# -gt 0 ]; do
  case "$1" in
    --out) out="$2"; shift ;;
    *) echo "unknown option: $1" >&2; exit 1 ;;
  esac
  shift
done

version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$repo/Cargo.toml" | head -1)"
identifier="$(sed -n 's/.*"identifier": "\(.*\)".*/\1/p' "$repo/crates/botgma-app/tauri.conf.json")"

echo "→ building botgma $version"
cd "$repo"
cargo build --release --locked -p botgma
# custom-protocol: production build of Tauri (what `cargo tauri build` enables).
cargo build --release --locked -p botgma-app --features tauri/custom-protocol

app="$out/Botgma.app"
echo "→ assembling $app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/botgma-app target/release/botgma "$app/Contents/MacOS/"
cp crates/botgma-app/icons/icon.icns "$app/Contents/Resources/icon.icns"
cp -R skills "$app/Contents/Resources/skills"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>fr</string>
  <key>CFBundleDisplayName</key><string>Botgma</string>
  <key>CFBundleExecutable</key><string>botgma-app</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundleIdentifier</key><string>$identifier</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>Botgma</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

echo "→ ad hoc signature"
codesign --force --sign - "$app/Contents/MacOS/botgma"
codesign --force --sign - "$app"
codesign --verify --strict "$app"

echo "done — $app"
