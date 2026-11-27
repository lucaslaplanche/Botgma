# Botgma for agents (MCP)

Botgma's MCP server is the `botgma` binary run as `botgma mcp` (stdio). Any MCP client works:
Claude Code, Codex, Cursor… The app shows which agent is working (the name comes from the
client, e.g. "Claude Code", "Codex").

## Setup

Add an MCP server named `botgma` whose command is `botgma mcp` (stdio), with your agent's own
command or settings. With Homebrew, `botgma` is on the PATH; otherwise use the binary inside
the app, `/Applications/Botgma.app/Contents/MacOS/botgma` (the app's welcome screen shows the
full command). Most clients take a JSON config like this one (Cursor, Claude Desktop…):

```json
{ "mcpServers": { "botgma": { "command": "botgma", "args": ["mcp"] } } }
```

Claude Code, for example: `claude mcp add --scope user botgma -- botgma mcp`.

Then ask the agent to install the Botgma skills (`skills` action=install copies them to
`~/.claude/skills`).

The full prop reference is sent as the server instructions (and by the `reference` tool):
[`crates/botgma-cli/src/reference.md`](../crates/botgma-cli/src/reference.md).

## Code mode

`botgma mcp --code-mode` offers two tools instead of one per operation, after Cloudflare's
[Code Mode](https://blog.cloudflare.com/code-mode-mcp/). Both take `code`, a JavaScript async
arrow function:

- `search` gets `api` (every tool: name, description, input schema) and `reference` (the prop
  reference), and returns what the agent needs from them.
- `execute` gets `botgma`, one method per tool: `await botgma.add({page: "Mobile", nodes: […]})`
  returns the tool's text and throws on error. Images (`render`, `render:true`) are attached
  after the text and read `[image N]` in it; `console.log` output is returned too.

```json
{ "mcpServers": { "botgma": { "command": "botgma", "args": ["mcp", "--code-mode"] } } }
```

Claude Code: `claude mcp add --scope user botgma -- botgma mcp --code-mode`.

Prefer it when the agent's context is tight or a task chains many calls (build a screen, read
its tree and render it in one round trip): tools and instructions take about 2.5 kB instead of
30 kB. Plain `botgma mcp` stays the default: each call shows on its own, and agents that write
little code do better with it.

The code runs in QuickJS without its std/os modules: no file system, network, environment or
timers, a fresh runtime per call, 10 s of JavaScript (time inside the tools not counted),
64 MB and 100 kB of returned text. The tools it calls act as in plain mode (`export` still
writes its file).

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
| Code of a screen or component | `code` (JSX or HTML with Tailwind classes from the tokens) |
| — (no undo in the app) | `history` undo / redo |

The agent also edits: `add`, `update`, `delete`, `move`, `duplicate`, `variables`, `styles`,
`components`, `icons`, `fonts`, `pages` (incl. `reorganize`), `audit`, `skills`.

## Working with the user

- **Selection**: "change this" means the layer returned by `selection`.
- **Annotations**: the user pins notes in the app. List them with `annotations`, make each
  change, then `annotations` action=resolve with the fixed ids: the pins go away.
- **Show, don't move**: `show` offers the user a shortcut ("<agent> suggests …"); the app never
  moves the view by itself.
- **Undo**: only through `history`.
- **Background work**: the MCP server and the app run at a low priority (macOS "utility"
  QoS), one heavy render at a time, and the app refreshes only the view the user is on, less
  often when it is in the background, never when hidden. The Mac stays usable while the agent
  works.

## Skills

`skills/` ships five skills: `botgma` (designing screens), `botgma-design-system`,
`botgma-figma` (import), `botgma-handoff` (to code with Tailwind), `botgma-reorganize`.
