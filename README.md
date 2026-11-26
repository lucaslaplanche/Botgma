# Botgma

A local design tool, Figma-like, that Claude drives. You describe screens to Claude; Botgma
builds them as real design files (variables, components, auto-layout) and you watch them live
in the Botgma app. Everything stays on your Mac, as plain JSON files you can version with git.

## What you can do

- **Design with Claude**: mockups, screens, design systems, from a prompt (MCP server + skills).
- **Follow along live**: the app refreshes as Claude works, without moving your view; a small
  chip says what Claude edited, **Show** goes there.
- **Browse a maquette** by view: **Components** (all components, filtered by media),
  **Screens** (Mobile, Tablet, Desktop, or **All** side by side), **Design system**, **Icons**.
- **Select a layer** with a click (⌘ click inside a component) to see its name; right click
  or two-finger click copies its id or name.
- **Export or copy the selection** as PNG, PDF or SVG (Export and Copy menus; ⌘C copies a PNG).
- **Export design tokens** to Tailwind v4 / v3, CSS variables or W3C JSON. Spacing, radius,
  type and shadows follow Tailwind's defaults; only your changes are exported.
- **Import Figma**: drop a `.fig` file (Figma › Save local copy) or a Figma URL; components,
  variants, variables and text styles come along.
- **Keep your mockups in a git repository**: the app tells you when the mockups folder is one;
  commit and push them as you like.

## Install

- **From source** (Homebrew-style, no Apple developer account needed): `scripts/install.sh`
  installs the `botgma` CLI, registers the MCP server in Claude Code and copies the skills;
  `scripts/bundle-macos.sh` builds `Botgma.app`. Formula: `packaging/homebrew/botgma.rb`.
- **Installers**: the GitHub workflow builds a macOS `.dmg` (Apple silicon and Intel) and
  Linux `.deb` / `.AppImage` (`scripts/build-installers.sh`, Tauri bundler). The macOS app is
  signed ad hoc only: allow it once with right click › Open.
- **Claude**: `claude mcp add --scope user botgma -- <path to botgma> mcp`, then ask Claude to
  install the Botgma skills.

## The app

- **File › Import .fig File…** (⌘O) or drop a `.fig` on the window.
- **File › Change Mockups Folder…**, or **Change…** in the Mockups dialog (`M`): one folder
  per maquette, anywhere you like; the app itself can live elsewhere.
- Keyboard: arrows pan, `+` / `-` zoom, `0` fits, `1` is 100%, `[` / `]` go from frame to
  frame, `G` toggles layout grids, `Esc` clears the selection.
- Without the app: `botgma serve` opens the same viewer on http://localhost:4747.

## For Claude

Tools: `projects`, `pages` (incl. `reorganize`, which puts a maquette in order without
deleting anything), `get_tree`, `add`, `update`, `delete`, `move`, `duplicate`, `render`,
`export`, `variables`, `styles`, `export_tokens`, `components`, `icons`, `fonts`, `history`,
`show`, `workspace`, `import_figma`, `audit`, `skills`, `reference`. Reference:
[`crates/botgma-cli/src/reference.md`](crates/botgma-cli/src/reference.md).

Skills (`skills/`): `botgma` (designing screens), `botgma-design-system`, `botgma-figma`,
`botgma-handoff` (to code with Tailwind), `botgma-reorganize`.

## A maquette

```
<mockups folder>/
  fonts/                 fonts used by the maquettes
  inbox/                 drop .fig files here to import them
  <maquette>/
    maquette.json        name, pages, variables, text styles
    pages/<page>.json    the layers of each page
    assets/  exports/
```

Standard pages: **Components** (every main component, one section per media), **Design
system** and **Icons** (generated), **Mobile / Tablet / Desktop** (screens in titled scenario
sections). Machine state (undo history, Figma cache, thumbnails) lives in `~/.botgma`.

## Development

| Crate | Role |
| --- | --- |
| `crates/botgma-core` | Engine: store, layout, SVG/PNG/PDF rendering, rules, Figma import, tokens, viewer page and routes |
| `crates/botgma-cli` | `botgma` binary: CLI, MCP server, web viewer server |
| `crates/botgma-app` | Desktop app (Tauri v2): the viewer in a native window, `botgma://` protocol |

`cargo test`, `cargo run -p botgma-app`. Environment: `BOTGMA_WORKSPACE`, `BOTGMA_DATA`,
`BOTGMA_PORT`. Icons: [Lucide](https://lucide.dev) (ISC); UI font: JetBrains Mono (OFL).
