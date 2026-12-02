#!/usr/bin/env bash
# Build Botgma.app: the desktop app (PrismSDK) and the `botgma` CLI next to it (the MCP server,
# the skills built in). No Apple Developer account, so the cask removes the quarantine flag of
# a downloaded copy. Signed with the identity "Botgma Code Signing" (scripts/codesign-identity.sh)
# when the keychain has it, or the one in $BOTGMA_CODESIGN_IDENTITY: macOS then keeps the
# permissions users granted across updates. Without one, signed ad hoc (permissions asked again
# after each update).
#
#   scripts/bundle-macos.sh [--out <folder>] [--target <rust target triple>]
#   default: target/release/bundle/macos, this Mac's target
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"

repo="$(cd "$(dirname "$0")/.." && pwd)"
target=""
out=""
while [ $# -gt 0 ]; do
  case "$1" in
    --out) out="$2"; shift ;;
    --target) target="$2"; shift ;;
    *) echo "unknown option: $1" >&2; exit 1 ;;
  esac
  shift
done

version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$repo/Cargo.toml" | head -1)"
identifier="io.github.lucaslaplanche.botgma"
build=(--release --locked)
bin="$repo/target/release"
if [ -n "$target" ]; then
  build+=(--target "$target")
  bin="$repo/target/$target/release"
fi
out="${out:-$bin/bundle/macos}"

echo "→ building botgma $version"
cd "$repo"
cargo build "${build[@]}" -p botgma -p botgma-app

app="$out/Botgma.app"
echo "→ assembling $app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin/botgma-app" "$bin/botgma" "$app/Contents/MacOS/"
cp crates/botgma-app/icons/icon.icns "$app/Contents/Resources/icon.icns"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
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
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

identity="${BOTGMA_CODESIGN_IDENTITY:-}"
if [ -z "$identity" ] && security find-identity -p codesigning | grep -qF '"Botgma Code Signing"'; then
  identity="Botgma Code Signing"
fi
if [ -n "$identity" ]; then
  echo "→ signature: $identity"
else
  echo "→ ad hoc signature (no \"Botgma Code Signing\" identity: scripts/codesign-identity.sh)"
fi
codesign --force --sign "${identity:--}" "$app/Contents/MacOS/botgma"
codesign --force --sign "${identity:--}" "$app"
codesign --verify --strict "$app"

echo "done — $app"
