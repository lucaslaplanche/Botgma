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

The release workflow picks the number from the Unreleased lines of the CHANGELOG
(`cargo xtask version bump auto`): **Removed** → MAJOR (MINOR before 1.0.0), **Added** or
**Deprecated** → MINOR, anything else → PATCH. A breaking change that removes nothing still
needs a **Removed** line, or a release pull request (below).

| Change | From 1.0.0 | Before 1.0.0 (now) |
| --- | --- | --- |
| Breaking: an older maquette no longer opens, an MCP tool, parameter or command is removed or renamed, a skill changes what it asks the agent to do | MAJOR | MINOR |
| New feature that keeps everything working | MINOR | MINOR |
| Bug fix, performance, docs, internal change | PATCH | PATCH |

- Stable versions only (`MAJOR.MINOR.PATCH`, no `-beta`): each release updates every installed
  app.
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
  A release with no Unreleased line gets "Maintenance: internal changes only."

## Tags

- One tag per release: `vX.Y.Z`, the exact version in `Cargo.toml`, annotated, on a commit of
  `main`. The release workflow makes it; never create, move, delete or reuse one by hand.

## Release a version

Merge a pull request into `main`: the workflow (`.github/workflows/desktop-app.yml`) runs the
tests, then

1. bumps the version (`mise run version -- bump auto`) — unless the merge already set a version
   that has no tag yet, which is released as is;
2. builds every platform with it;
3. once every platform has built, commits `🔖 Release vX.Y.Z` on `main`, tags it `vX.Y.Z` and
   publishes the release in the tap ([Install, update, release](install.md#release-a-version)).

Only the tested commit is released: when another merge landed meanwhile, the newer run releases
both. A failed build pushes nothing (fix it in a pull request); a failed publish is retried with
**Re-run failed jobs**.

To choose the number yourself (e.g. 1.0.0), merge a release pull request from a branch of
`main`: `mise run version -- bump <major|minor|patch|X.Y.Z>`, then commit `🔖 Release vX.Y.Z`.

Other commands: `mise run version` (current version), `mise run version -- check` (the rules
above), `mise run version -- notes [X.Y.Z]` (a version's CHANGELOG section).
