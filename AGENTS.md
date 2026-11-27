# Botgma — notes for agents

- Tools and commands go through mise: `mise run test` before a pull request (Rust tests,
  viewer page check, versioning rules). Crates and layout: [docs/development.md](docs/development.md).
- Versioning ([docs/versioning.md](docs/versioning.md)):
  - The version lives only in `[workspace.package]` of the root `Cargo.toml`. Never edit it,
    `Cargo.lock` or a crate's version by hand; never add `version` to `tauri.conf.json`.
  - A change users or agents can notice adds a line under `## [Unreleased]` in `CHANGELOG.md`
    (Added, Changed, Deprecated, Removed, Fixed, Security), in the same pull request.
  - Releases only with `mise run version -- bump <major|minor|patch>`, in their own pull
    request. Before 1.0.0, a breaking change (maquette format, MCP tool or parameter, command,
    skill) bumps MINOR.
  - Never create, move, delete or push a `v*` tag: a tag publishes a release to every user.
    The maintainer tags `main` after the merge.
