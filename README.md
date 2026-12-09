# Botgma

A local design tool, Figma-like, that AI agents drive. You describe screens to your agent
(Claude Code, Codex, Cursor…); Botgma builds them as real design files (variables, components,
auto-layout) and you watch them live in the Botgma app. Everything stays on your Mac, as plain
JSON files you can version with git.

![The Screens view: a plant-care app's mobile screens, by flow, in light and dark, with a note from the agent](docs/images/screens.jpg)

## What you can do

- **Design with an agent**: mockups, screens, design systems, from a prompt (one MCP server,
  its skills built in).
- **Follow along**: the view you are on refreshes as the agent works, without moving; a bar
  at the bottom shows which agent is working and what it did.
- **Point at things**: select a layer and say "change this"; pin **annotations** on the
  mockup and send them to your agent app (T3 Code, Claude Code or Codex): it fixes them and
  removes each one once done. Its own proposals come as notes you answer in the app.
- **One project.md**: tell your agent what the project is for and how it will be made; it
  writes it in `botgma/project.md` with the platforms, the code, what must keep working, the
  decisions and the open questions (open it in your editor to change it), reads it before it
  designs, codes or fixes anything, keeps it current, and proposes graphic directions as
  alternatives you compare and keep one of, from your inspiration images (drop images on the
  app, or let the agent add them).
- **Browse a mockup** by device (Mobile, Tablet, Desktop) and its **Library** (the design
  system and the components on one canvas) from the bar at the top; light / dark switch; ⌘K
  searches commands, pages, screens and mockups.
- **Create, delete** mockups from the Mockups view (M); **export** the selection as PNG, WebP,
  vector PDF or SVG (⌘C copies it as PNG, WebP or SVG).
- **Alternatives** of a mockup, from the version button beside its name: next to its default
  version, try other takes (yours or the agent's proposals), described by the agent, and switch
  between them without losing any. Versions are for comparing options, not releases: the default version
  stays as it was. Each annotation says the version it is about.
- **Export design tokens** to Tailwind v4 / v3, CSS variables or W3C JSON.
- **Import Figma**: drop a `.fig` file (Figma › Save local copy) or give a Figma URL.

![The Library view: the design system as tiles (colors in light and dark, text styles, radius, shadows, icons) beside the components](docs/images/library.jpg)

## Install

Download the installer from the [latest release](https://github.com/lucaslaplanche/Botgma/releases/latest):

| System | File |
| --- | --- |
| macOS 14 or later, Apple silicon | `Botgma_<version>_aarch64.dmg`: drag Botgma to Applications, then [allow its first launch](docs/install.md#from-the-dmg) |
| Linux x86_64 (GTK 4, WebKitGTK 6.0) | `botgma_<version>_amd64.deb`: `sudo apt install ./botgma_<version>_amd64.deb` |

Or with Homebrew, which also puts the `botgma` command on your PATH:

```sh
brew install --cask lucaslaplanche/tap/botgma
```

Then add Botgma's MCP server to your agent (Claude Code, Codex, Cursor or any MCP client): the
command is `botgma mcp` (stdio), see [docs/agents.md](docs/agents.md#setup): two tools that run
the agent's JavaScript, for far fewer round trips and tokens
([code mode](docs/agents.md#code-mode)); `botgma mcp --tools` for agents that write no code. Updates, Linux and releases: [docs/install.md](docs/install.md).

The desktop app is built with [PrismSDK](https://github.com/0xtlt/prismsdk).

## Documentation

- [Using the app](docs/app.md): views, selection, annotations, versions, export, themes, shortcuts
- [Botgma for agents](docs/agents.md): MCP setup, tools, what the agent can do
- [Install, update, release](docs/install.md)
- [Versioning](docs/versioning.md): SemVer, changelog, tags · [Changelog](CHANGELOG.md)
- [Development](docs/development.md): crates, tests, how the app stays live
- [MCP reference](crates/botgma-cli/src/reference.md): node types and props, by topic
- [Skills](docs/agents.md#skills): the agent's workflows, served by the MCP server (nothing to
  install)

## License

[MIT](LICENSE) © 2026 Lucas Laplanche. Bundled assets keep their own licenses: Lucide icons
([ISC / MIT](crates/botgma-core/assets/LUCIDE-LICENSE)) and JetBrains Mono
([OFL 1.1](crates/botgma-core/assets/ui-fonts/JETBRAINS-MONO-OFL.txt)).
