# Botgma

A local design tool, Figma-like, that AI agents drive. You describe screens to Claude (or
another MCP agent); Botgma builds them as real design files (variables, components,
auto-layout) and you watch them live in the Botgma app. Everything stays on your Mac, as plain
JSON files you can version with git.

## What you can do

- **Design with an agent**: mockups, screens, design systems, from a prompt (MCP server +
  skills).
- **Follow along**: the view you are on refreshes as the agent works, without moving; a dot at
  the bottom left shows which agent is working and what it did.
- **Point at things**: select a layer and say "change this"; pin **annotations** on the
  maquette, the agent reads them and removes each one once fixed.
- **Browse a maquette** by view: **Components**, **Screens** (Mobile, Tablet, Desktop, or
  **All**), **Design system**, **Icons**; ⌘K search, presentation mode, light / dark switch.
- **Inspect, export or copy** the selection as PNG, vector PDF or SVG.
- **Export design tokens** to Tailwind v4 / v3, CSS variables or W3C JSON.
- **Import Figma**: drop a `.fig` file (Figma › Save local copy) or give a Figma URL.

## Install

```sh
brew tap lucaslaplanche/botgma git@github.com:lucaslaplanche/Botgma.git
brew install --HEAD lucaslaplanche/botgma/botgma
claude mcp add --scope user botgma -- "$(brew --prefix)/bin/botgma" mcp
```

Then ask Claude to install the Botgma skills. Installers, in-app updates and releases:
[docs/install.md](docs/install.md).

## Documentation

- [Using the app](docs/app.md): views, selection, annotations, export, theme, shortcuts
- [Botgma for agents](docs/agents.md): MCP setup, tools, what the agent can do
- [Install, update, release](docs/install.md)
- [Development](docs/development.md): crates, tests, how the app stays live
- [MCP reference](crates/botgma-cli/src/reference.md): node types and props
- Skills: [`skills/`](skills) (`botgma`, `botgma-design-system`, `botgma-figma`,
  `botgma-handoff`, `botgma-reorganize`)
