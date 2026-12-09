# Botgma — notes for agents

Botgma is a local Figma-like mockup tool driven by AI agents: a Rust engine (`botgma-core`), the
`botgma` CLI and MCP server (`botgma-cli`), and a desktop app on PrismSDK (`botgma-app`) that
shows the viewer page (`crates/botgma-core/src/viewer.html`). Crates and layout:
[docs/development.md](docs/development.md).

Every pull request leaves three things clean: the code, the docs, the version. Do the checklist
at the end before you open one.

## Commands

Tools and commands go through mise (`mise tasks ls`):

- `mise run test`: Rust tests, the viewer page check (its scripts compile with no function
  declared twice, every `$("id")` exists, every command it invokes is an arm of
  `Shell::invoke`) and the versioning rules.
- `mise run lint`: clippy on the workspace; any warning fails it, as in CI.
- `cargo run -p botgma-app`: the app; `mise run app` builds `Botgma.app`.

## Code

- Change the cause, at the right depth: a helper used everywhere rather than a special case at
  one call site.
- When a change replaces something (a dependency, a platform, a feature), remove what it
  leaves behind in the same pull request: dead code, unused dependencies or features, files,
  scripts, mise tasks, CI steps, and comments or names that describe the old way. Search the
  whole repository for its name (`git grep -i <name>`), docs included.
- The app's commands: the page calls `window.botgma.invoke("name", args)` (`bridge.js`), the app
  answers in `Shell::invoke` (`crates/botgma-app/src/main.rs`). Work off the main thread goes
  through `Shell::later` or `guarded`, never a bare `cx.background` (a panic there would leave
  the page waiting forever).
- Every new behavior has a test through the public interface (`viewer::handle` routes, MCP
  tools, `Shell` helpers, `updater`), with its expected value from an independent source.
- No `unwrap` on input the user or an agent controls (maquette JSON, .fig files, requests from
  the page, the update manifest).

## Docs

One place per topic; update it in the same pull request as the code:

| Change | Update |
| --- | --- |
| Something the user sees or does in the app (views, menus, shortcuts, export, updates) | [docs/app.md](docs/app.md) (the keyboard table follows the page's keydown handler) |
| An MCP tool, a parameter or an agent workflow | `crates/botgma-cli/src/mcp/schema.rs`, `instructions.md` (sent to agents in both modes; code mode adds `code_mode.rs`'s `INSTRUCTIONS`), `reference.md`, [docs/agents.md](docs/agents.md) and the skills in `skills/` that use it |
| Install, platforms, updates, the release key | [docs/install.md](docs/install.md) |
| Crates, commands, how the app works inside | [docs/development.md](docs/development.md) |
| Versioning rules | [docs/versioning.md](docs/versioning.md) and `crates/xtask/src/version.rs` |

- Say a thing once and link to it from the other docs; README.md stays a short entry point.
- Describe what the code does now: no history ("used to", "since the move to…") outside
  CHANGELOG.md, and no feature that is not merged.
- Docs, comments and names are in English.

## Versioning ([docs/versioning.md](docs/versioning.md))

- The version lives only in `[workspace.package]` of the root `Cargo.toml`. Never edit it,
  `Cargo.lock` or a crate's version by hand.
- A change users or agents can notice adds a line under `## [Unreleased]` in `CHANGELOG.md`
  (Added, Changed, Deprecated, Removed, Fixed, Security), in the same pull request, written for
  users (what changes for them, not how the code changed). Internal changes add none.
- Each merge into `main` with Unreleased lines publishes a version: the Release workflow bumps
  it from those lines ([which number](docs/versioning.md#which-number-to-bump)), builds, tags
  `main` and publishes ([Release a version](docs/versioning.md#release-a-version)). Do not bump
  in a feature pull request. `mise run release` then `mise run publish` on a Mac do the same,
  only when the workflow cannot and the user asks.
- Never create, move, delete or push a `v*` tag outside the release.
- Installed apps update themselves from every release: a change to `updater.rs`, the update
  archive or `latest.json` must keep older apps able to install the next version.

## Before a pull request

1. `mise run test` and `mise run lint` pass.
2. Review the diff: `/code-review` for bugs, `/simplify` for duplicated or dead code (a large
   change: both). Fix what they find or say why not.
3. Leftovers: `git grep -i` the names of what you replaced or removed; nothing stale remains in
   code, scripts, CI or docs.
4. Docs: each row of the table above that your change touches is updated.
5. Versioning: an Unreleased line if users or agents can notice the change, none otherwise.
