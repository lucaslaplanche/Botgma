# Changelog

Notable changes to Botgma. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
and versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html); the rules are
in [docs/versioning.md](docs/versioning.md). Each release's section becomes its release notes in
the Homebrew tap and in the update manifest.

## [Unreleased]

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
