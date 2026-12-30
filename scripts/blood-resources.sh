#!/usr/bin/env bash
# Puts together what the Blood engine gives and reads: to agents (blood-engine/mcp.blood), to the
# app (blood-engine/viewer.blood):
#   scripts/blood-resources.sh <folder>
# `tools.json`, `code-tools.json` and `code-mode.md` (blood-engine/resources/) are what the Rust
# command says; `scripts/blood-resources.sh update <botgma>` writes the two lists again.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
if [ "$1" = update ]; then
  data="$(mktemp -d)"
  trap 'rm -rf "$data"' EXIT
  for mode in tools code-tools; do
    echo '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' |
      BOTGMA_DATA="$data" BOTGMA_WORKSPACE="$data" "$2" mcp $([ "$mode" = tools ] && echo --tools) |
      sed -e 's/^{"id":1,"jsonrpc":"2.0","result":{"tools"://' -e 's/}}$//' > "$root/blood-engine/resources/$mode.json"
  done
  exit
fi
mkdir -p "$1/skills"
cp "$root/crates/botgma-core/assets/lucide-icons.tsv" "$root/crates/botgma-cli/src/instructions.md" "$root/crates/botgma-cli/src/reference.md" "$root"/blood-engine/resources/* "$1/"
cp -R "$root/skills/." "$1/skills/"
sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" > "$1/version"
# The app's page.
cp "$root/crates/botgma-core/src/viewer.html" "$root/crates/botgma-core/src/bridge.js" "$1/"
mkdir -p "$1/ui-fonts"
cp "$root"/crates/botgma-core/assets/ui-fonts/*.woff2 "$1/ui-fonts/"
