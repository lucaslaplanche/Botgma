# maquette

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

It runs `cargo install --path .`, registers the MCP server
(`claude mcp add --scope user maquette -- ~/.cargo/bin/maquette mcp`), links the skills of
`skills/` into `~/.claude/skills/` (`--copy` to copy them instead) and sets the maquettes
folder. The MCP server also starts the viewer on http://localhost:4747 (if the port is free);
without Claude: `maquette serve`.

## Maquettes folder

All maquettes live in one folder meant to be its own git repository (`maquette workspace
<folder>`, the `workspace` MCP tool, or `MAQUETTE_WORKSPACE`):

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

Machine state stays out of the repo, in `~/.maquette`: undo history, Figma cache and token,
viewer state, thumbnails, trash.

### Pages of a maquette

Every new maquette starts with six pages (older ones get them with `pages` action=ensure_standard):

| Page | Content |
| --- | --- |
| Composants | Main components, arranged automatically into sets (dashed purple frame, one column per state) |
| Design system | Generated: variables with a column per mode, text styles, spacing, radius, shadows |
| Icônes | Generated: icon components and the Lucide icons used |
| Mobile · Tablette · Desktop | Screens at 390 · 768 · 1440 px wide, grouped in titled scenario sections (may stay empty) |

Screens are built from component instances; `audit` reports screens without instances,
repeated structures, raw colors, unstyled texts and missing component states.

## Viewer

http://localhost:4747 — read-only: pick a maquette (`M`, with thumbnails), a page (tabs), pan
and zoom on a dotted grey canvas; scenario sections and screens show their titles. Drop a
`.fig` file on it to import it.

| Action | Input |
| --- | --- |
| Pick a maquette | `M` or the name at the top left |
| Pan | drag, trackpad scroll, arrow keys |
| Zoom | pinch, ctrl/⌘ + scroll, mouse wheel, `+` / `-` |
| Fit all / 100% | `0` / `1`, or click the zoom value |
| Zoom on a screen | double-click it or click its label |
| Layout grids | `G` or the `#` button |
| Import | drop a `.fig` file |
| Design tokens | Export menu: Tailwind v4, Tailwind v3, CSS, JSON |

The view refreshes when Claude edits a maquette and follows the maquette Claude works on.

## Skills

`skills/` holds Claude Code skills (installed by `scripts/install.sh`):

| Skill | Use |
| --- | --- |
| `maquette` | Designing screens: workflow, checks, conventions |
| `maquette-design-system` | Variables & modes, text styles, components with variants, Tailwind export |
| `maquette-figma` | Importing from Figma (.fig preferred) and tidying the result |
| `maquette-handoff` | From maquette to code with Tailwind |

## Figma feature coverage (design)

| Figma | maquette |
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
maquette tokens <project> --format tailwind      # Tailwind v4: @theme + dark variant
maquette tokens <project> --format tailwind-v3   # tailwind.config.js (use with --format css)
maquette tokens <project> --format css           # CSS variables, one block per mode
maquette tokens <project> --format json          # W3C design tokens (modes + aliases)
```

Variables with several modes (light / dark…) become CSS variables switched by `.dark` /
`[data-theme="dark"]` (or `.<mode>` / `[data-<collection>="<mode>"]`) and mapped into the theme
with `@theme inline`, so `bg-bg dark:…` utilities follow the mode. Aliases stay aliases
(`--color-brand: var(--color-indigo-600)`). Text styles become `--text-<name>` with
`--line-height`, `--letter-spacing` and `--font-weight`.
Reference: [Tailwind theme variables](https://tailwindcss.com/docs/theme#theme-variable-namespaces).

## Figma import

**From a .fig file** (recommended): in Figma, main menu → File → *Save local copy…*, then drop
the file on the viewer, into `<workspace>/inbox/`, or run `maquette import <file.fig>`. No API
call, so no rate limit, and the file keeps everything: pages, auto-layout, components with
variants and properties, linked instances with their overrides, variables (real names and
modes), text / color / effect styles, vectors and images. The `.fig` format (kiwi binary,
https://github.com/evanw/kiwi) is decoded with the schema embedded in each file.

**From a Figma URL** (REST API): `maquette figma-token` once, then
`maquette import-figma "<url>" [--refresh] [--detach]`. Figma allows only a few REST calls per
month for files on Starter plans ([rate limits](https://developers.figma.com/docs/rest-api/rate-limits/)):
responses are cached in `~/.maquette/figma-cache`. REST instances stay linked only when their
expansion renders exactly like Figma, otherwise they are detached; variable names need the
Enterprise-only variables API, so bound variables come as `color.var-<id>`.

Claude does the same with the `import_figma` tool (`file` or `url`). The token is read from
`FIGMA_TOKEN` or `~/.maquette/figma-token` (mode 600) and never passes through MCP.

## Environment

`MAQUETTE_WORKSPACE` (maquettes folder), `MAQUETTE_DATA` (machine state, default `~/.maquette`),
`MAQUETTE_PORT` (viewer, default 4747), `FIGMA_TOKEN`.

## What Claude can use

See [src/reference.md](src/reference.md) — the reference sent to Claude in the MCP instructions.
Tools: `projects`, `pages`, `get_tree`, `add`, `update`, `delete`, `move`, `duplicate`, `render`,
`export`, `variables`, `styles`, `export_tokens`, `components`, `icons`, `fonts`, `history`,
`show`, `workspace`, `import_figma`, `reference`.

CLI: `maquette serve`, `maquette workspace [folder]`, `maquette import <file.fig>`,
`maquette render <maquette> [--page p] [--id node] [--scale 2] [-o out.png|out.svg]`,
`maquette tokens <maquette> [--format …]`, `maquette figma-token`, `maquette fig-dump <file.fig> [--schema]`.

## Architecture

| File | Role |
| --- | --- |
| `src/store.rs` | Maquettes folder (one folder per maquette, one file per page), in-memory cache shared by the MCP server and the viewer, assets |
| `src/history.rs` | Undo/redo as patches of the changed top-level frames (not full copies) |
| `src/model.rs` | Lenient parsing of props (colors, gradients, strokes, shadows, sizes) |
| `src/vars.rs` | Variables: collections, modes, aliases, `$name` resolution |
| `src/components.rs` | Main components, variants, props placeholders, overrides, nested instances |
| `src/rules.rs` | Maquette rules: device widths, scenario sections, auto placement, component sets, states report, audit |
| `src/docs.rs` | Generated Design system and Icônes pages |
| `src/layout.rs` | Build (instances, styles, variables per mode) and flex / grid / absolute layout |
| `src/text.rs` | Font database, glyph measurement, line breaking |
| `src/svg.rs` | SVG emitter (shapes, paints, effects, filters, masks, booleans, text, icons, grids) |
| `src/render.rs` | Page / node rendering, PNG rasterisation (resvg), outlines |
| `src/tokens_export.rs` | Tailwind v4 / v3, CSS and W3C JSON token export |
| `src/fig.rs` | `.fig` reader: ZIP, kiwi schema + message decoding, mapping to the REST node format |
| `src/figma.rs` | Figma import (REST or .fig): styles, variables, components, instances |
| `src/mcp.rs` | MCP stdio server and tools |
| `src/server.rs`, `src/viewer.html` | Read-only web viewer: maquette picker, live updates (SSE), .fig drop import, inbox watcher |

Tests: `cargo test` (variables, components, history, token export, Figma import fixture in
`tests/fixtures/`).

Icons: [Lucide](https://lucide.dev) (ISC, see `assets/LUCIDE-LICENSE`).
