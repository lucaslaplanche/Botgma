# maquette

A lightweight, local mockup tool written in Rust, made to be driven by Claude through MCP.
Claude designs with JSON nodes (frames, auto-layout, text, shapes, images, icons, components,
tokens, effects); you watch the result live in a read-only browser view (pan and zoom only).

- One binary (~10 MB), no Docker, no database. Projects are plain JSON files.
- The same SVG renderer feeds the browser view and the PNG export Claude looks at.
- 2,400+ built-in Lucide icons, Google Fonts download, undo/redo.

## Install

```sh
cargo install --path .
claude mcp add --scope user maquette -- ~/.cargo/bin/maquette mcp
```

The MCP server also starts the viewer on http://localhost:4747 (if the port is free).
To open the viewer without Claude running: `maquette serve`.

## Figma import

Import a Figma file (all pages) or one page / frame (URL with `node-id`) as an editable project:
auto-layout, sizing modes, text styles, paints, strokes, effects, images and exact vector shapes.
Instances are detached; fonts used by the file are downloaded from Google Fonts.

```sh
maquette figma-token        # paste a personal access token (scope "File content: read-only")
maquette import-figma "https://www.figma.com/design/<key>/<name>?node-id=1-2" [--name "My project"]
```

Claude can do the same with the `import_figma` tool. The token is read from `FIGMA_TOKEN` or
`~/.maquette/figma-token` (mode 600) and is never passed through MCP.

## Viewer

| Action | Input |
| --- | --- |
| Pan | drag, trackpad scroll, arrow keys |
| Zoom | pinch, ctrl/⌘ + scroll, mouse wheel, `+` / `-` |
| Fit all / 100% | `0` / `1`, or click the zoom value |
| Zoom on a screen | double-click it or click its label |

The view refreshes when Claude edits a project and follows the project Claude works on.

## Data

Stored in `~/.maquette` (override with `MAQUETTE_DATA`): `projects/*.json`, `assets/` (imported
images), `fonts/`, `history/` (undo/redo), `exports/`, `trash/`. Port: `MAQUETTE_PORT`.

## What Claude can use

See [src/reference.md](src/reference.md) — the reference sent to Claude in the MCP instructions.
Tools: `projects`, `pages`, `get_tree`, `add`, `update`, `delete`, `move`, `duplicate`, `render`,
`export`, `tokens`, `components`, `icons`, `fonts`, `history`, `show`, `import_figma`, `reference`.

CLI: `maquette render <project> [--page p] [--id node] [--scale 2] [-o out.png|out.svg]`.

## Code map

| File | Role |
| --- | --- |
| `src/model.rs` | Lenient parsing of props (colors, gradients, strokes, shadows, sizes) |
| `src/layout.rs` | Component instances, typography styles, flex / grid / absolute layout |
| `src/text.rs` | Font database, glyph measurement, line breaking |
| `src/svg.rs` | SVG emitter (shapes, paints, effects, masks, booleans, text, icons) |
| `src/render.rs` | Page / node rendering, PNG rasterisation (resvg), outlines |
| `src/mcp.rs` | MCP stdio server and tools |
| `src/server.rs`, `src/viewer.html` | Read-only web viewer with live updates (SSE) |
| `src/store.rs` | Project files, undo/redo, assets |
| `src/figma.rs` | Figma REST API import |

Icons: [Lucide](https://lucide.dev) (ISC, see `assets/LUCIDE-LICENSE`).
