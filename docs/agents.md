# Botgma for agents (MCP)

Botgma's MCP server is the `botgma` binary run as `botgma mcp` (stdio). Any MCP client works:
Claude Code, Codex, Cursor… The app shows which agent is working (the name comes from the
client, e.g. "Claude Code", "Codex").

## Setup

```sh
# Claude Code (path of the binary inside the app, or `botgma` when installed with brew)
claude mcp add --scope user botgma -- /Applications/Botgma.app/Contents/MacOS/botgma mcp
```

The app's welcome screen shows this command with the right path. Then ask the agent to
install the Botgma skills (`skills` action=install copies them to `~/.claude/skills`).

The full prop reference is sent as the server instructions (and by the `reference` tool):
[`crates/botgma-cli/src/reference.md`](../crates/botgma-cli/src/reference.md).

## Everything the app does, the agent can do

| In the app | MCP tool |
| --- | --- |
| Pick a maquette, change view | `projects` action=open, `show` (a suggestion: the user's view never jumps) |
| Screens › All | `show` page=`all` |
| Theme switch (light / dark) | `show`, `render`, `export` with `mode` |
| Change the mockups folder | `workspace` action=set |
| Import a `.fig` file | `import_figma` file=… (or a file in `<mockups folder>/inbox`) |
| Export PNG / PDF / SVG | `export` (format, path, scale, mode) |
| See a screen | `render` (returns a PNG) |
| Inspect a layer | `get_tree` (ids, computed sizes, props) |
| Search | `projects` action=list, `pages`, `get_tree` |
| Select a layer | `selection` reads what the user selected |
| Annotations | `annotations` list / resolve / add |
| Export design tokens | `export_tokens` (Tailwind v4 / v3, CSS, JSON) |
| — (no undo in the app) | `history` undo / redo |

The agent also edits: `add`, `update`, `delete`, `move`, `duplicate`, `variables`, `styles`,
`components`, `icons`, `fonts`, `pages` (incl. `reorganize`), `audit`, `skills`.

## Working with the user

- **Selection**: "change this" means the layer returned by `selection`.
- **Annotations**: the user pins notes in the app. List them with `annotations`, make each
  change, then `annotations` action=resolve with the fixed ids: the pins go away.
- **Show, don't move**: `show` offers the user a shortcut ("Claude suggests …"); the app never
  moves the view by itself.
- **Undo**: only through `history`.
- **Background work**: the MCP server and the app run at a low priority (macOS "utility"
  QoS), one heavy render at a time, and the app refreshes only the view the user is on, less
  often when it is in the background, never when hidden. The Mac stays usable while the agent
  works.

## Skills

`skills/` ships five skills: `botgma` (designing screens), `botgma-design-system`,
`botgma-figma` (import), `botgma-handoff` (to code with Tailwind), `botgma-reorganize`.
