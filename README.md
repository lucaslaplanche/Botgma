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
cargo install --path .
claude mcp add --scope user maquette -- ~/.cargo/bin/maquette mcp
```

The MCP server also starts the viewer on http://localhost:4747 (if the port is free).
To open the viewer without Claude running: `maquette serve`.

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

Import a Figma file (all pages) or one page / frame (URL with `node-id`) as an editable project:
auto-layout, sizing modes, text styles, color / effect styles and bound variables (as
variables), components with variants and properties, linked instances with overrides, paints,
strokes, effects, images and exact vector shapes. An instance stays linked only when its
expansion renders exactly like the Figma instance; otherwise it is imported detached. Fonts used
by the file are downloaded from Google Fonts.

```sh
maquette figma-token        # paste a personal access token (scope "File content: read-only")
maquette import-figma "https://www.figma.com/design/<key>/<name>?node-id=1-2" [--name "My project"] [--refresh] [--detach]
maquette import-figma <url> --from-file saved-figma-file.json
```

Figma only allows a few REST API calls per month for files on Starter plans
([rate limits](https://developers.figma.com/docs/rest-api/rate-limits/)): every download is
cached in `~/.maquette/figma-cache` and reused; `--refresh` downloads again. Variable names
need the Enterprise-only variables API, so bound variables are imported as `color.var-<id>`
(rename them with `variables` action=rename). Claude can do all of this with the `import_figma`
tool. The token is read from `FIGMA_TOKEN` or `~/.maquette/figma-token` (mode 600) and is never
passed through MCP.

## Viewer

| Action | Input |
| --- | --- |
| Pan | drag, trackpad scroll, arrow keys |
| Zoom | pinch, ctrl/⌘ + scroll, mouse wheel, `+` / `-` |
| Fit all / 100% | `0` / `1`, or click the zoom value |
| Zoom on a screen | double-click it or click its label |
| Layout grids | `G` or the `#` button |

The view refreshes when Claude edits a project and follows the project Claude works on.

## Data

Stored in `~/.maquette` (override with `MAQUETTE_DATA`): `projects/*.json`, `assets/` (imported
images), `fonts/`, `history/` (undo/redo patches), `exports/`, `figma-cache/`, `trash/`.
Port: `MAQUETTE_PORT`.

## What Claude can use

See [src/reference.md](src/reference.md) — the reference sent to Claude in the MCP instructions.
Tools: `projects`, `pages`, `get_tree`, `add`, `update`, `delete`, `move`, `duplicate`, `render`,
`export`, `variables`, `styles`, `export_tokens`, `components`, `icons`, `fonts`, `history`,
`show`, `import_figma`, `reference`.

CLI: `maquette render <project> [--page p] [--id node] [--scale 2] [-o out.png|out.svg]`,
`maquette tokens <project> [--format …]`.

## Architecture

| File | Role |
| --- | --- |
| `src/store.rs` | Project files (compact JSON), in-memory cache shared by the MCP server and the viewer, assets |
| `src/history.rs` | Undo/redo as patches of the changed top-level frames (not full copies) |
| `src/model.rs` | Lenient parsing of props (colors, gradients, strokes, shadows, sizes) |
| `src/vars.rs` | Variables: collections, modes, aliases, `$name` resolution |
| `src/components.rs` | Main components, variants, props placeholders, overrides, nested instances |
| `src/layout.rs` | Build (instances, styles, variables per mode) and flex / grid / absolute layout |
| `src/text.rs` | Font database, glyph measurement, line breaking |
| `src/svg.rs` | SVG emitter (shapes, paints, effects, filters, masks, booleans, text, icons, grids) |
| `src/render.rs` | Page / node rendering, PNG rasterisation (resvg), outlines |
| `src/tokens_export.rs` | Tailwind v4 / v3, CSS and W3C JSON token export |
| `src/figma.rs` | Figma REST API import (cache, styles, components, linked instances) |
| `src/mcp.rs` | MCP stdio server and tools |
| `src/server.rs`, `src/viewer.html` | Read-only web viewer with live updates (SSE) |

Tests: `cargo test` (variables, components, history, token export, Figma import fixture in
`tests/fixtures/`).

Icons: [Lucide](https://lucide.dev) (ISC, see `assets/LUCIDE-LICENSE`).
