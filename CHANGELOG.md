# Changelog

Notable changes to Botgma. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
and versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html); the rules are
in [docs/versioning.md](docs/versioning.md). Each release's section becomes its release notes in
the Homebrew tap and in the update manifest.

## [Unreleased]

### Added

- `botgma mcp --code-mode`: two MCP tools, `search` and `execute`, that run the agent's
  JavaScript in a sandbox against Botgma's tools. A whole screen takes one round trip, and the
  tools and instructions take about 2.5 kB instead of 30 kB. `botgma` is about 1 MB larger.
- `code` MCP tool: JSX or HTML with Tailwind classes of a screen, a component (a React
  function with its props and variants) or any layer, from the maquette's tokens; its header
  lists the other device versions, the components used and what is left to do.
- `as` (element in code: button, input, nav, h1…), `link` (prototype link to a screen or a
  URL) and `scroll` (`fixed` / `sticky`) on layers; Figma prototype links are imported as
  `link`.
- The presentation window follows `link`s like a Figma prototype, and keeps the same screen
  (same name) when switching device.
- Annotations: **Annotate** (`N`) enters annotate mode, then a click on a layer or a spot adds
  the note; notes can be edited (pin › Edit); **Notes** (`A`) lists every annotation with Show,
  Edit and Delete. The `annotations` MCP tool gains `update`.
- **Brief and Moodboard**: each maquette keeps a brief (what the app is for, its audience, key
  flows, business rules and behaviours, design direction, keywords, what to avoid, palette,
  fonts) and inspiration references (images or links, each with a note and a tag). Agents read
  and write it with the new `brief` MCP tool, `projects` open returns it, and the skills fill it
  before the first screen. The new **Moodboard** page and view show it; older maquettes get the
  page with their first brief (or `pages` ensure_standard).
- Drop images on an open maquette in the app to add them to its Moodboard.

- First launch: the welcome shows the mockups folder and "✓ Connected" once an agent has used
  Botgma; it also shows on a new Mac whose mockups folder already has mockups, until an agent
  connects. Close it with ×, **File › Connect an Agent…** shows it again.
- Install from the `.dmg`: how to get past Gatekeeper and put `botgma` on the PATH.

### Changed

- The media of the Screens view (All, Mobile, Tablet, Desktop) and the groups of Components
  are a bar at the bottom center instead of a menu.
- Screens › All loads about 40% faster (each device page is laid out once) and repaints only
  what is near the view.
- Agents spend far fewer tokens (measured on a 2,800-layer maquette): the server instructions
  went from 13.7 k to 1.8 k characters and the tool list from 15.4 k to 10.3 k, the prop syntax
  now comes from `reference` by topic; `get_tree` on a page lists sections and screens (2 k
  characters instead of 160 k) and gives props only for a node, without nulls or decimals,
  with overrides by layer name; `render` returns screens at 1× (about 4× fewer image tokens)
  and lists the screens of a page too large to read instead of a blurred image; `add` and
  `update` report only the warnings about what they touched; `components` list is one line per
  component (`name` for the details); `export_tokens` returns the file paths, not the files.
- `reference` takes a `topic`; without one it lists the topics.

- Views follow the order a design is built: Design system, Icons, Components, Screens.
- **Present** opens a separate window, like Figma's presentation view: one screen at a time at
  its format, fitted to the window or at 100%, in scenario order, with the theme switch, full
  screen and live updates. The main view stays where it was.

- PNG and PDF renders, exports and thumbnails are about 20× faster (3.5 s → 0.17 s on a page
  of 600 texts): each font file is mapped once instead of once per glyph.
- Smaller app and `botgma` command (about a third lighter): optimized release builds, and two
  unused or duplicated dependencies removed.

- The canvas keeps the content in view: no more panning or zooming out into empty space.
- The layout grids button (`#`, `G`) only shows on pages that have layout grids; elsewhere it
  did nothing.
- The logo in the window has the vector handle of the app icon again.

### Security

- A mockup can no longer run scripts or load anything from the network in the app: its pages
  now have a Content Security Policy. Before, SVG markup in a mockup (from an agent or a shared
  repository) could run JavaScript with access to the app's commands.

### Fixed

- The first mockup an agent makes opens on the page it edited instead of an empty Components
  page.

## [0.1.0] - 2026-11-27

First release.

### Added

- Maquette engine driven by AI agents through an MCP server: frames, auto-layout, components
  with variants and props, instances, variables with light / dark modes, text styles.
- Standard pages (Components, Design system, Icons, Mobile / Tablet / Desktop), component
  states, `audit` and a `reorganize` command that keeps every layer.
- Botgma desktop app (Tauri v2): live view of the maquettes, layer selection, annotations for
  the agent, agent activity, light / dark switch, ⌘K search and presentation mode.
- Export as PNG, vector PDF or SVG; design tokens to Tailwind v4 / v3, CSS variables or W3C
  JSON.
- Figma import from a `.fig` file or a Figma URL.
- Skills for agents: `botgma`, `botgma-design-system`, `botgma-figma`, `botgma-handoff`,
  `botgma-reorganize`.
- Install with Homebrew (`brew install --cask lucaslaplanche/tap/botgma`) and in-app updates
  signed with the release key.
- `botgma --version`.

[Unreleased]: https://github.com/lucaslaplanche/Botgma/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/lucaslaplanche/Botgma/tree/v0.1.0
