# Development

| Crate | Role |
| --- | --- |
| `crates/botgma-core` | Engine: store, layout, SVG / PNG / PDF rendering, rules, Figma import, tokens, annotations, the app's viewer page (`viewer.html`) and its routes (`viewer.rs`) |
| `crates/botgma-cli` | `botgma` binary: CLI and MCP server (`mcp/mod.rs` protocol, `mcp/schema.rs` tool descriptions, `mcp/tools.rs` tool code) |
| `crates/botgma-app` | Desktop app (Tauri v2): the viewer in a native window, `botgma://` protocol, file dialogs, clipboard, updater |

## Run and test

```sh
cargo run -p botgma-app          # the app (debug)
cargo test --workspace           # engine, viewer routes, live events, MCP tools
node scripts/check-viewer.mjs    # viewer.html: script parses, ids and app commands exist
```

CI (`.github/workflows/desktop-app.yml`) runs both on every pull request and push, then builds
the installers.

Environment: `BOTGMA_WORKSPACE` (mockups folder), `BOTGMA_DATA` (machine state, default
`~/.botgma`), `BOTGMA_SKILLS` (skills folder).

## How the app stays live

- The app polls the mockups folder every 250 ms (`viewer::Changes`): file stamps of each
  maquette, its annotations, and `state.json` (`show`, `agent`). It emits `change` (with the
  edited page), `annotations`, `show` and `agent` events.
- The viewer refreshes only the view on screen (debounced, slower when the window is in the
  background, skipped when hidden), with one heavy render at a time.
- Polling was kept over a file-watcher crate: it costs a few `stat` calls per maquette, needs
  no new dependency and behaves the same on every file system.

## A maquette on disk

```
<mockups folder>/
  fonts/                 fonts used by the maquettes
  inbox/                 drop .fig files here to import them
  <maquette>/
    maquette.json        name, pages, variables, text styles
    pages/<page>.json    the layers of each page
    annotations.json     the user's notes for the agent (while there are any)
    assets/  exports/
```

Machine state (undo history, Figma cache, thumbnails, app state) lives in `~/.botgma`.

## Dependencies

`resvg`, `imagesize` and `svgtypes` follow the `usvg` version that `svg2pdf` uses, so one copy
of usvg, tiny-skia, fontdb, svgtypes and kurbo is built. Update them together with `svg2pdf`.

Icons: [Lucide](https://lucide.dev) (ISC). UI font: JetBrains Mono (OFL).
