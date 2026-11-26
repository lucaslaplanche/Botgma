#!/usr/bin/env bash
# Build the desktop app installers with the Tauri bundler (used by the GitHub workflow):
# macOS .app + .dmg, Linux .deb + .AppImage. The `botgma` CLI ships inside as a sidecar
# (the MCP server for Claude Code) and the skills as resources. When TAURI_SIGNING_PRIVATE_KEY
# is set, the signed update archives used by the in-app updater are made too.
#
#   scripts/build-installers.sh [--target <rust target triple>] [--bundles app,dmg]
#
# Uses `cargo tauri` when installed (cargo install tauri-cli --version "^2" --locked), else the
# prebuilt CLI from npm (Node needed), which skips compiling the CLI on CI.
# Output: target/<target>/release/bundle/
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"

repo="$(cd "$(dirname "$0")/.." && pwd)"
target="$(rustc -vV | sed -n 's/^host: //p')"
bundles=""
while [ $# -gt 0 ]; do
  case "$1" in
    --target) target="$2"; shift ;;
    --bundles) bundles="$2"; shift ;;
    *) echo "unknown option: $1" >&2; exit 1 ;;
  esac
  shift
done

cd "$repo"
echo "→ botgma CLI for $target"
cargo build --release --locked -p botgma --target "$target"
# Tauri looks for sidecars named <name>-<target triple>.
mkdir -p crates/botgma-app/binaries
ext=""
case "$target" in *windows*) ext=".exe" ;; esac
cp "target/$target/release/botgma$ext" "crates/botgma-app/binaries/botgma-$target$ext"

echo "→ desktop app installers"
cd crates/botgma-app
args=(build --target "$target" --config tauri.bundle.json)
# With the update signing key (GitHub secret), also make the in-app update archives (.sig).
if [ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
  args+=(--config '{"bundle":{"createUpdaterArtifacts":true}}')
fi
if [ -n "$bundles" ]; then
  args+=(--bundles "$bundles")
fi
if cargo tauri --version >/dev/null 2>&1; then
  cargo tauri "${args[@]}"
else
  npx --yes @tauri-apps/cli@2.12.6 "${args[@]}"
fi
echo "done — $repo/target/$target/release/bundle"
