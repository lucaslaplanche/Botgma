# Botgma

A local design tool, Figma-like, that AI agents drive. You describe screens to your agent
(Claude Code, Codex, Cursor…); Botgma builds them as real design files (variables, components,
auto-layout) and you watch them live in the Botgma app. Everything stays on your Mac, as plain
JSON files you can version with git.

## What you can do

- **Design with an agent**: mockups, screens, design systems, from a prompt (MCP server +
  skills).
- **Follow along**: the view you are on refreshes as the agent works, without moving; a dot at
  the bottom left shows which agent is working and what it did.
- **Point at things**: select a layer and say "change this"; pin **annotations** on the
  maquette, the agent reads them and removes each one once fixed.
- **Start from a brief**: the agent writes down what the app is for (goal, audience, key flows,
  business rules) and the design direction; the **Moodboard** view shows it with the palette,
  fonts and inspiration images (drop images on it, or let the agent add them).
- **Browse a maquette** by view: **Moodboard**, **Design system**, **Icons**, **Components**, **Screens**
  (Mobile, Tablet, Desktop, or **All**); ⌘K search, light / dark switch.
- **Present** the screens one by one in their own window, at their format, like Figma.
- **Inspect, export or copy** the selection as PNG, vector PDF or SVG.
- **Export design tokens** to Tailwind v4 / v3, CSS variables or W3C JSON.
- **Import Figma**: drop a `.fig` file (Figma › Save local copy) or give a Figma URL.

## Install

```sh
brew install --cask lucaslaplanche/tap/botgma
```

Then add Botgma's MCP server to your agent (Claude Code, Codex, Cursor or any MCP client): the
command is `botgma mcp` (stdio), see [docs/agents.md](docs/agents.md#setup). For a much smaller
context, `botgma mcp --code-mode` offers two tools that run the agent's JavaScript
([code mode](docs/agents.md#code-mode)). Updates, Linux and releases: [docs/install.md](docs/install.md).

## Documentation

- [Using the app](docs/app.md): views, selection, annotations, export, theme, shortcuts
- [Botgma for agents](docs/agents.md): MCP setup, tools, what the agent can do
- [Install, update, release](docs/install.md)
- [Versioning](docs/versioning.md): SemVer, changelog, tags · [Changelog](CHANGELOG.md)
- [Development](docs/development.md): crates, tests, how the app stays live
- [MCP reference](crates/botgma-cli/src/reference.md): node types and props, by topic
- Skills: [`skills/`](skills) (`botgma`, `botgma-design-system`, `botgma-figma`,
  `botgma-handoff`, `botgma-reorganize`)
