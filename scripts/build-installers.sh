#!/usr/bin/env bash
# Build the desktop app's installers (used by the GitHub workflow), with the `botgma` CLI (the
# MCP server for Claude Code) and the skills inside:
#   macOS: Botgma.app (scripts/bundle-macos.sh), Botgma_<version>_aarch64.dmg and, when
#          TAURI_SIGNING_PRIVATE_KEY is set, the signed update archive Botgma.app.tar.gz(.sig)
#          that the app's updater (and the Tauri app it replaces) installs;
#   Linux: botgma_<version>_amd64.deb (GTK 4 and WebKitGTK 6.0 from the system).
#
#   scripts/build-installers.sh [--target <rust target triple>]
#
# The update archive is signed with the Tauri CLI's `signer` (minisign), run by bun (`mise
# install`): the same signatures as before the move to PrismSDK, checked by the same key.
# Output: target/<target>/release/bundle/{macos,dmg,deb}/
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"

repo="$(cd "$(dirname "$0")/.." && pwd)"
target="$(rustc -vV | sed -n 's/^host: //p')"
while [ $# -gt 0 ]; do
  case "$1" in
    --target) target="$2"; shift ;;
    *) echo "unknown option: $1" >&2; exit 1 ;;
  esac
  shift
done

cd "$repo"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
bundle="target/$target/release/bundle"

case "$target" in
  *apple-darwin)
    scripts/bundle-macos.sh --target "$target"
    arch="${target%%-*}"
    echo "→ disk image"
    mkdir -p "$bundle/dmg"
    stage="$(mktemp -d)"
    cp -R "$bundle/macos/Botgma.app" "$stage/"
    ln -s /Applications "$stage/Applications"
    dmg="$bundle/dmg/Botgma_${version}_${arch}.dmg"
    rm -f "$dmg"
    hdiutil create -volname Botgma -srcfolder "$stage" -ov -format UDZO "$dmg"
    rm -rf "$stage"
    if [ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
      echo "→ signed update archive"
      archive="$bundle/macos/Botgma.app.tar.gz"
      # No AppleDouble (._*) entries: they would land in the installed bundle.
      COPYFILE_DISABLE=1 tar --no-mac-metadata --no-xattrs -czf "$archive" -C "$bundle/macos" Botgma.app
      bunx @tauri-apps/cli@2.12.6 signer sign "$archive"
    fi
    ;;
  *linux*)
    echo "→ botgma $version for $target"
    cargo build --release --locked --target "$target" -p botgma -p botgma-app
    bin="target/$target/release"
    case "$target" in aarch64-*) debarch=arm64 ;; *) debarch=amd64 ;; esac
    root="$(mktemp -d)"
    # mktemp makes it 0700, and the package's root keeps that mode.
    chmod 755 "$root"
    install -Dm755 "$bin/botgma-app" "$root/usr/bin/botgma-app"
    install -Dm755 "$bin/botgma" "$root/usr/bin/botgma"
    mkdir -p "$root/usr/lib/Botgma"
    cp -R skills "$root/usr/lib/Botgma/skills"
    install -Dm644 crates/botgma-app/icons/icon.png "$root/usr/share/icons/hicolor/1024x1024/apps/botgma.png"
    install -Dm644 /dev/stdin "$root/usr/share/applications/botgma.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Botgma
Comment=Local Figma-like mockups driven by AI agents
Exec=botgma-app
Icon=botgma
Categories=Development;Graphics;
DESKTOP
    mkdir -p "$root/DEBIAN"
    cat > "$root/DEBIAN/control" <<CONTROL
Package: botgma
Version: $version
Architecture: $debarch
Maintainer: Lucas Laplanche
Depends: libgtk-4-1, libwebkitgtk-6.0-4
Section: graphics
Priority: optional
Homepage: https://github.com/lucaslaplanche/homebrew-tap
Description: Local Figma-like design tool driven by AI agents through MCP
 The Botgma app shows the maquettes; the botgma command is the MCP server agents use.
CONTROL
    mkdir -p "$bundle/deb"
    dpkg-deb --root-owner-group --build "$root" "$bundle/deb/botgma_${version}_${debarch}.deb"
    rm -rf "$root"
    ;;
  *)
    echo "no installer for $target" >&2
    exit 1
    ;;
esac
echo "done — $repo/$bundle"
