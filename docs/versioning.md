# Versioning

Botgma follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html) and keeps a
[changelog](../CHANGELOG.md) in the [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
format. `mise run test` and the release workflow check these rules.

## One version, one place

- The version lives only in the root `Cargo.toml`, `[workspace.package] version`.
- Every crate inherits it (`version.workspace = true`); the app, the `botgma` CLI
  (`botgma --version`) and the MCP server (`serverInfo.version`) report it.
- `crates/botgma-app/tauri.conf.json` has no `version`: Tauri reads it from `Cargo.toml`.
- `Cargo.lock` records it for each crate: never edit it by hand, `mise run version -- bump`
  refreshes it.
- Never change the version by hand: `mise run version -- bump` changes `Cargo.toml`,
  `Cargo.lock` and `CHANGELOG.md` together.

## Which number to bump

The public interface of Botgma is what users and agents depend on: the maquette files on disk
(`maquette.json`, `pages/*.json`, `annotations.json`), the MCP tools and their parameters, the
`botgma` commands, and the skills.

| Change | From 1.0.0 | Before 1.0.0 (now) |
| --- | --- | --- |
| Breaking: an older maquette no longer opens, an MCP tool, parameter or command is removed or renamed, a skill changes what it asks the agent to do | MAJOR | MINOR |
| New feature that keeps everything working | MINOR | MINOR |
| Bug fix, performance, docs, internal change | PATCH | PATCH |

- Stable versions only (`MAJOR.MINOR.PATCH`, no `-beta`): a tag updates every installed app.
- A released version never changes. A bad release is fixed by a new PATCH release, never by
  moving or deleting its tag.
- Deprecate before removing: mark it under **Deprecated** in one release, remove it in a later
  one.

## Changelog

- Every pull request with a change users or agents can notice adds a line under
  `## [Unreleased]`, in the right group: **Added**, **Changed**, **Deprecated**, **Removed**,
  **Fixed**, **Security**. Internal changes (refactoring, CI) need no line.
- Write for users: what changed for them, not how it was coded.
- On a release, `bump` moves the Unreleased lines into a dated section `## [X.Y.Z] - YYYY-MM-DD`.
  That section becomes the release notes in the tap and in the update manifest (`latest.json`).

## Tags

- One tag per release: `vX.Y.Z`, the exact version in `Cargo.toml`.
- Annotated (`git tag -a`), on a commit of `main`, after the release pull request is merged.
- Never moved, deleted or reused. The release workflow refuses a tag that is not
  `v<Cargo.toml version>`, not on `main`, or without its CHANGELOG section.

## Release a version

1. On a branch from `main` (`lucas/release-vX.Y.Z`):
   ```sh
   mise run version -- bump minor      # or major, patch, or an exact X.Y.Z
   ```
   It refuses an empty Unreleased section or a version that is not above the current one.
2. Read the new CHANGELOG section, commit (`🔖 Release vX.Y.Z`), open the pull request, merge it.
3. Tag the merged `main` and push the tag:
   ```sh
   git fetch origin
   git tag -a vX.Y.Z origin/main -m "Botgma X.Y.Z"
   git push origin vX.Y.Z
   ```
4. The workflow checks the tag, builds every platform and publishes the release in the tap
   ([Install, update, release](install.md#release-a-version)).

Other commands: `mise run version` (current version), `mise run version -- check` (the rules
above), `mise run version -- notes [X.Y.Z]` (a version's CHANGELOG section).
