# Botgma

A lightweight, local design tool written in Rust, made to be driven by Claude through MCP.
It follows Figma's design model — variables with modes, text styles, components with variants
and properties, auto-layout — and you watch the result live in a read-only browser view (pan
and zoom only). Design tokens export to Tailwind CSS (v4 and v3), CSS variables and W3C JSON.

- One binary (~10 MB), no Docker, no database. Projects are plain JSON files.
- The same SVG renderer feeds the browser view and the PNG renders Claude looks at.
- 2,400+ built-in Lucide icons, Google Fonts download, undo/redo, Figma import.

## Install

```sh
scripts/install.sh --workspace ~/Maquettes   # binary + MCP server + skills (+ maquettes folder)
```

It runs `cargo install --path crates/botgma-cli`, registers the MCP server
(`claude mcp add --scope user botgma -- ~/.cargo/bin/botgma mcp`), links the skills of
`skills/` into `~/.claude/skills/` (`--copy` to copy them instead) and sets the maquettes
folder. The MCP server also starts the viewer on http://localhost:4747 (if the port is free);
without Claude: `botgma serve`.

## Maquettes folder

All maquettes live in one folder meant to be its own git repository (`botgma workspace
<folder>`, the `workspace` MCP tool, or `BOTGMA_WORKSPACE`):

```
<workspace>/
  README.md
  fonts/                 fonts used by the maquettes (Google Fonts downloads)
  inbox/                 drop .fig files here: imported automatically, moved to inbox/imported/
  <maquette>/
    maquette.json        name, pages, variables, text styles
    pages/<page>.json    the layers of each page (pretty JSON, diff-friendly)
    assets/              images
    exports/             PNG / SVG / design tokens
```

Machine state stays out of the repo, in `~/.botgma`: undo history, Figma cache and token,
viewer state, thumbnails, trash.

### Pages of a maquette

Every new maquette starts with six pages. `pages` action=reorganize brings older ones (and
Figma imports, which do it themselves) in line without deleting anything: it adds the missing
pages, gives the standard pages their English names, moves every main component to Components
(a main drawn inside a screen leaves an instance in its place; Figma component sets become
sets), turns the row titles of device pages into scenario sections and arranges the sets.

| Page | Content |
| --- | --- |
| Components | Every main component, arranged automatically into sets (dashed purple frame, one column per state); components specific to one media sit in its section (Mobile, Tablet, Desktop) |
| Design system | Generated, one card per section in balanced columns: colors (a column per mode), text styles, and the spacing, radius, shadows and other values that differ from Tailwind's defaults |
| Icons | Generated: icon components and the Lucide icons used, as a plain grid |
| Mobile · Tablet · Desktop | Screens only, at 390 · 768 · 1440 px wide, grouped in titled scenario sections (may stay empty) |

Screens are built from component instances; `audit` reports screens without instances,
repeated structures, raw colors, unstyled texts and missing component states.

## Viewer

The desktop app, or http://localhost:4747 — read-only. The top bar holds the Botgma wordmark,
then three parts: the mockup (`M` opens the Mockups dialog, with thumbnails, the folder and
its git sync), the view and the media. Views: **Components** (with a select to show one media's components),
**Screens** (with a select for the media: Mobile, Tablet, Desktop, other pages), **Design
system**, **Icons**. Pan and zoom on a dotted grey canvas; sections, sets and screens show
small titles. Drop a `.fig` file on it to import it. The interface uses JetBrains Mono (SIL
OFL 1.1, `crates/botgma-core/assets/ui-fonts/`).

| Action | Input |
| --- | --- |
| Pick a maquette | `M` or the name at the top left |
| Pick a view | Components · Screens · Design system · Icons, and the select next to them |
| Pan | drag, trackpad scroll, arrow keys |
| Zoom | pinch, ctrl/⌘ + scroll, mouse wheel, `+` / `-` |
| Fit all / 100% | `0` / `1`, or click the zoom value |
| Zoom on a screen | double-click it or click its label |
| Layout grids | `G` or the `#` button |
| Import | drop a `.fig` file |
| Design tokens | Export menu: Tailwind v4, Tailwind v3, CSS, JSON |

The open view refreshes in place when Claude edits the maquette, but it never jumps to what
Claude edits: a small chip at the bottom left says where Claude works ("Claude edited
Desktop", "Claude suggests …" after `show`), and **Show** goes there.

## Desktop app

`crates/botgma-app` is the same viewer in a native window (Tauri v2), without the local port:
the page and its routes go through a `botgma://` protocol and live updates are app events.
The window has no title bar: the viewer's top bar holds the window buttons and moves the
window.

- **File › Import .fig File…** (⌘O), or drop a `.fig` on the window.
- **File › Change Mockups Folder…**, or **Change…** in the Mockups dialog: the default folder
  of the app (one sub-folder per maquette); Claude uses it from its next session.
- **Sync with git** (Mockups dialog, shown when the folder is in a git repository): after
  Claude's edits (12 s without a new one, or when its session ends) and after imports, Botgma
  commits the maquettes folder (not `inbox/`) with a message listing the actions, then pushes.
  It never commits on the default branch or on main / master / prod / production / live /
  release / staging: it switches the repository to a `botgma` branch first.
- Export menu: saves the design tokens where you choose.

The app does not connect to Claude itself. Register the MCP server once
(`claude mcp add --scope user botgma -- <path to botgma> mcp`, or `scripts/install.sh`), then
ask Claude to install the Botgma skills: the `skills` MCP tool copies them from the skills
folder shipped with Botgma (`Botgma.app/Contents/Resources/skills`, or `skills/` in a source
checkout) into `~/.claude/skills/`.

Build `Botgma.app` (the app, the `botgma` CLI next to it and the skills, signed ad hoc):

```sh
scripts/bundle-macos.sh            # → target/release/bundle/macos/Botgma.app
open target/release/bundle/macos/Botgma.app
```

There is no Apple Developer account behind it: no Developer ID signature, no notarisation. An
app built on your Mac is not quarantined and opens normally; a copy downloaded from the web
would be blocked by Gatekeeper. Hence the Homebrew formula
[`packaging/homebrew/botgma.rb`](packaging/homebrew/botgma.rb), which builds from source
(`brew install --HEAD botgma` once it is in a tap).

Installers for macOS (.app, .dmg) and Linux (.deb, .AppImage) come from the Tauri bundler:
`scripts/build-installers.sh` (needs `cargo install tauri-cli --version "^2" --locked`), which
the GitHub workflow [`.github/workflows/desktop-app.yml`](.github/workflows/desktop-app.yml)
runs on pull requests, on `main` and on version tags (the installers are attached to the
release of a `v*` tag; otherwise download them from the run's artifacts). A downloaded macOS
app is quarantined (ad hoc signature only): allow it once with right click › Open, or
`xattr -dr com.apple.quarantine /Applications/Botgma.app`. The app can live anywhere: the
mockups folder is a setting (File › Change Mockups Folder…), the CLI and the skills ship
inside the app.

Development run:

```sh
cargo run -p botgma-app
```

## Skills

`skills/` holds Claude Code skills, installed by `scripts/install.sh` or by Claude itself
(`skills` MCP tool, when you ask for them):

| Skill | Use |
| --- | --- |
| `botgma` | Designing screens: workflow, checks, conventions |
| `botgma-design-system` | Variables & modes, text styles, components with variants, Tailwind export |
| `botgma-figma` | Importing from Figma (.fig preferred) and tidying the result |
| `botgma-handoff` | From Botgma to code with Tailwind |
| `botgma-reorganize` | Putting a maquette in order (`pages` action=reorganize) without deleting anything |

## Figma feature coverage (design)

| Figma | Botgma |
| --- | --- |
| Pages, frames, sections, groups, layer order, hide | ✅ `pages`, `frame`, `section`, `group`, `move`, `visible` |
| Rectangle, ellipse (arcs, donuts), polygon, star, line / arrow, vector paths, boolean operations | ✅ |
| Images (fill, fit, tile modes), image adjustments | ✅ `image`, image paints, `filter` (brightness, contrast, saturate, grayscale, sepia, hue-rotate, invert) |
| Text: font, size, weight, italic, line height, letter spacing, paragraph spacing, alignment, auto width / height / fixed, truncation, case, decoration, mixed styles, lists | ✅ |
| Fills: solid, linear, radial, image, multiple fills | ✅ (angular / diamond gradients are approximated as radial) |
| Strokes: inside / center / outside, per side, dashes, caps, joins, arrows | ✅ |
| Effects: drop shadow, inner shadow, layer blur, background blur | ✅ |
| Corner radius (per corner), corner smoothing | ✅ `radius`, `cornerSmoothing` (approximation) |
| Opacity, blend modes, masks, clip content | ✅ |
| Constraints (left, right, left & right, center, scale) | ✅ `x`/`right`/`bottom`, `"center"`, `%`, `w:"fill"` |
| Auto layout: direction, wrap, gap, auto gap, padding, alignment, hug / fill / fixed, min / max, absolute position, grid | ✅ |
| Layout grids (columns, rows, grid) | ✅ shown in the viewer (`G`) |
| Components, instances, overrides, nested instances, detach | ✅ |
| Variants, component properties (text, boolean, instance swap) | ✅ `variant`, `props` + `{prop}` placeholders |
| Variables: collections, modes, color / number / string / boolean, aliases, mode per frame | ✅ `variables`, `"$name"`, `"modes"` |
| Styles: color, text, effect | ✅ color & effect styles are variables, text styles are `styles` |
| Export PNG / SVG | ✅ `render`, `export` (PDF not supported) |
| Dev mode tokens | ✅ `export_tokens`: Tailwind v4 / v3, CSS, W3C JSON |
| Prototyping, comments, multiplayer, editing UI | ❌ out of scope (Claude edits, you view) |

## Design tokens → Tailwind

Name variables by category (`color.*`, `space.*`, `radius.*`, `font.*`, `font-size.*`,
`weight.*`, `leading.*`, `tracking.*`, `shadow.*`, `blur.*`, `breakpoint.*`) and export:

```sh
botgma tokens <project> --format tailwind      # Tailwind v4: @theme + dark variant
botgma tokens <project> --format tailwind-v3   # tailwind.config.js (use with --format css)
botgma tokens <project> --format css           # CSS variables, one block per mode
botgma tokens <project> --format json          # W3C design tokens (modes + aliases)
```

Variables with several modes (light / dark…) become CSS variables switched by `.dark` /
`[data-theme="dark"]` (or `.<mode>` / `[data-<collection>="<mode>"]`) and mapped into the theme
with `@theme inline`, so `bg-bg dark:…` utilities follow the mode. Aliases stay aliases
(`--color-brand: var(--color-indigo-600)`). Text styles become `--text-<name>` with
`--line-height`, `--letter-spacing` and `--font-weight`.
Reference: [Tailwind theme variables](https://tailwindcss.com/docs/theme#theme-variable-namespaces).

## Figma import

**From a .fig file** (recommended): in Figma, main menu → File → *Save local copy…*, then drop
the file on the viewer, into `<workspace>/inbox/`, or run `botgma import <file.fig>`. No API
call, so no rate limit, and the file keeps everything: pages, auto-layout, components with
variants and properties, linked instances with their overrides, variables (real names and
modes), text / color / effect styles, vectors and images. The `.fig` format (kiwi binary,
https://github.com/evanw/kiwi) is decoded with the schema embedded in each file.

**From a Figma URL** (REST API): `botgma figma-token` once, then
`botgma import-figma "<url>" [--refresh] [--detach]`. Figma allows only a few REST calls per
month for files on Starter plans ([rate limits](https://developers.figma.com/docs/rest-api/rate-limits/)):
responses are cached in `~/.botgma/figma-cache`. REST instances stay linked only when their
expansion renders exactly like Figma, otherwise they are detached; variable names need the
Enterprise-only variables API, so bound variables come as `color.var-<id>`.

Claude does the same with the `import_figma` tool (`file` or `url`). The token is read from
`FIGMA_TOKEN` or `~/.botgma/figma-token` (mode 600) and never passes through MCP.

## Tailwind defaults

Spacing (`$space.<n>` = n × 4px), radius, type sizes, weights, line heights, letter spacing,
shadows, blur, breakpoints and containers use the values of Tailwind CSS v4.3.5
(`packages/tailwindcss/theme.css`) without being defined. A maquette defines a variable of the
same name only to change it; the Design system page and the Tailwind v4 export list only those
changes (`crates/botgma-core/src/tailwind.rs`).

## Environment

`BOTGMA_WORKSPACE` (maquettes folder), `BOTGMA_DATA` (machine state, default `~/.botgma`),
`BOTGMA_PORT` (viewer, default 4747), `FIGMA_TOKEN`.

## What Claude can use

See [crates/botgma-cli/src/reference.md](crates/botgma-cli/src/reference.md) — the reference sent to Claude in the MCP instructions.
Tools: `projects`, `pages`, `get_tree`, `add`, `update`, `delete`, `move`, `duplicate`, `render`,
`export`, `variables`, `styles`, `export_tokens`, `components`, `icons`, `fonts`, `history`,
`show`, `workspace`, `import_figma`, `audit`, `skills`, `reference`.

CLI: `botgma serve`, `botgma workspace [folder]`, `botgma import <file.fig>`,
`botgma render <maquette> [--page p] [--id node] [--scale 2] [-o out.png|out.svg]`,
`botgma tokens <maquette> [--format …]`, `botgma figma-token`, `botgma fig-dump <file.fig> [--schema]`.

## Architecture

A Cargo workspace:

- `crates/botgma-core` — the engine library, with the viewer page and its routes.
- `crates/botgma-cli` — the `botgma` binary: CLI commands, MCP server and web viewer server.
- `crates/botgma-app` — the desktop app (Tauri v2): the viewer in a native window.

| File (`crates/botgma-…`) | Role |
| --- | --- |
| `core/src/store.rs` | Maquettes folder (one folder per maquette, one file per page), in-memory cache shared by the MCP server and the viewer, assets |
| `core/src/history.rs` | Undo/redo as patches of the changed top-level frames (not full copies) |
| `core/src/model.rs` | Lenient parsing of props (colors, gradients, strokes, shadows, sizes) |
| `core/src/vars.rs` | Variables: collections, modes, aliases, `$name` resolution |
| `core/src/components.rs` | Main components, variants, props placeholders, overrides, nested instances |
| `core/src/rules.rs` | Maquette rules: device widths, scenario sections, auto placement, component sets, states report, audit |
| `core/src/docs.rs` | Generated Design system and Icons pages |
| `core/src/layout.rs` | Build (instances, styles, variables per mode) and flex / grid / absolute layout |
| `core/src/text.rs` | Font database, glyph measurement, line breaking, Google Fonts download |
| `core/src/svg.rs` | SVG emitter (shapes, paints, effects, filters, masks, booleans, text, icons, grids) |
| `core/src/render.rs` | Page / node rendering, PNG rasterisation (resvg), outlines |
| `core/src/tokens_export.rs` | Tailwind v4 / v3, CSS and W3C JSON token export |
| `core/src/fig.rs` | `.fig` reader: ZIP, kiwi schema + message decoding, mapping to the REST node format |
| `core/src/figma.rs` | Figma import (REST or .fig): styles, variables, components, instances |
| `cli/src/mcp.rs`, `cli/src/reference.md` | MCP stdio server and tools |
| `cli/src/skills.rs` | Skills folder lookup and install (`skills` MCP tool) |
| `core/src/sync.rs` | Git sync of the maquettes folder: action journal, commit message, safe branch, push |
| `core/src/tailwind.rs` | Tailwind CSS default theme under Botgma's variable names |
| `core/src/viewer.rs`, `core/src/viewer.html` | Viewer (maquette picker, pan/zoom, .fig drop import) and its routes, shared by the web viewer and the desktop app: each request gives a status, a type and bytes; live update detection; inbox import |
| `cli/src/server.rs` | Web viewer server (axum): the core routes, live updates over SSE, inbox watcher |
| `cli/src/main.rs` | CLI commands |
| `app/src/main.rs` | Desktop app: `botgma://` protocol on the core routes, live update events, menus, .fig drop and import, tokens export |
| `scripts/bundle-macos.sh`, `packaging/homebrew/botgma.rb` | `Botgma.app` build (ad hoc signature) and Homebrew formula (build from source) |

Tests: `cargo test` (variables, components, history, token export, Figma import fixture in
`crates/botgma-core/tests/fixtures/`).

Icons: [Lucide](https://lucide.dev) (ISC, see `crates/botgma-core/assets/LUCIDE-LICENSE`).
