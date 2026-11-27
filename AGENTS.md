# Botgma — notes for agents

- Tools and commands go through mise: `mise run test` before a pull request (Rust tests,
  viewer page check, versioning rules). Crates and layout: [docs/development.md](docs/development.md).
- Versioning ([docs/versioning.md](docs/versioning.md)):
  - The version lives only in `[workspace.package]` of the root `Cargo.toml`. Never edit it,
    `Cargo.lock` or a crate's version by hand; never add `version` to `tauri.conf.json`.
  - A change users or agents can notice adds a line under `## [Unreleased]` in `CHANGELOG.md`
    (Added, Changed, Deprecated, Removed, Fixed, Security), in the same pull request.
  - Every merge into `main` publishes a version: the workflow bumps it from the Unreleased
    lines (Removed → MINOR before 1.0.0, Added / Deprecated → MINOR, else PATCH), commits and
    tags `main`. Do not bump in a feature pull request; a release pull request
    (`mise run version -- bump <level>`) is only for choosing another level (e.g. 1.0.0).
  - Never create, move, delete or push a `v*` tag: the workflow tags each release.
