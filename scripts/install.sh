#!/usr/bin/env bash
# Install Botgma for Claude Code: the binary, the MCP server, the skills and the hook.
#
#   scripts/install.sh [--copy] [--workspace <folder>]
#
#   --copy        copy the skills into ~/.claude/skills instead of linking them to this repo
#   --workspace   folder where new projects go (each project a folder, its maquette in botgma/)
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"

repo="$(cd "$(dirname "$0")/.." && pwd)"
mode="link"
workspace=""
while [ $# -gt 0 ]; do
  case "$1" in
    --copy) mode="copy" ;;
    --workspace) workspace="$2"; shift ;;
    *) echo "unknown option: $1" >&2; exit 1 ;;
  esac
  shift
done

echo "→ building and installing the Botgma binary"
cargo install --path "$repo/crates/botgma-cli" --locked --quiet
bin="$HOME/.cargo/bin/botgma"
# First run: moves ~/.maquette (pre-rename machine state) to ~/.botgma.
"$bin" workspace >/dev/null

# The project used to be called "maquette": retire its binary, MCP entry and skills.
if claude mcp get maquette >/dev/null 2>&1; then
  echo "→ removing the old 'maquette' MCP server"
  claude mcp remove --scope user maquette || true
fi
if [ -x "$HOME/.cargo/bin/maquette" ]; then
  cargo uninstall maquette --quiet || true
fi
for old in maquette maquette-design-system maquette-figma maquette-handoff; do
  if [ -e "$HOME/.claude/skills/$old" ] || [ -L "$HOME/.claude/skills/$old" ]; then
    trash="$HOME/.botgma/trash/skills"
    mkdir -p "$trash"
    mv "$HOME/.claude/skills/$old" "$trash/$old-$(date +%s)"
    echo "  old skill $old moved to $trash"
  fi
done

echo "→ MCP server"
registered="$(claude mcp get botgma 2>/dev/null || true)"
if printf '%s' "$registered" | grep -q -- '--code-mode'; then
  echo "  already registered"
elif [ -n "$registered" ]; then
  echo "  already registered, without code mode; to spend fewer tokens:"
  echo "  claude mcp remove botgma -s user && claude mcp add --scope user botgma -- \"$bin\" mcp --code-mode"
else
  claude mcp add --scope user botgma -- "$bin" mcp --code-mode
fi

echo "→ skills ($mode)"
mkdir -p "$HOME/.claude/skills"
for dir in "$repo"/skills/*/; do
  name="$(basename "$dir")"
  target="$HOME/.claude/skills/$name"
  if [ "$mode" = "link" ]; then
    if [ -e "$target" ] && [ ! -L "$target" ]; then
      echo "  $name: $target exists and is not a link, left as is (use --copy to update it)"
      continue
    fi
    ln -sfn "${dir%/}" "$target"
  else
    if [ -L "$target" ]; then
      rm "$target"
    fi
    mkdir -p "$target"
    cp "$dir/SKILL.md" "$target/SKILL.md"
  fi
  echo "  $name"
done

echo "→ Claude Code hook (the maquette follows new UI code)"
"$bin" hook install | sed 's/^/  /' || echo "  not added (see the error above): run \"$bin hook install\" once it is fixed"

if [ -n "$workspace" ]; then
  echo "→ folder for new projects"
  "$bin" workspace "$workspace"
fi

echo "done — open the Botgma app to see the maquettes"
