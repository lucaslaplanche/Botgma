# Versioning

Botgma follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html) and keeps a
[changelog](../CHANGELOG.md) in the [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
format. `mise run test` and `mise run release` check these rules.

## One version, one place

- The version lives only in the root `Cargo.toml`, `[workspace.package] version`.
- Every crate inherits it (`version.workspace = true`); the app, the `botgma` CLI
  (`botgma --version`) and the MCP server (`serverInfo.version`) report it.
- `Cargo.lock` records it for each crate: never edit it by hand, `mise run version -- bump`
  refreshes it.
- Never change the version by hand: `mise run version -- bump` changes `Cargo.toml`,
  `Cargo.lock` and `CHANGELOG.md` together.

## Which number to bump

The public interface of Botgma is what users and agents depend on: the maquette files on disk
(`maquette.json`, `pages/*.json`, `annotations.json`), the MCP tools and their parameters, the
`botgma` commands, and the skills.

`mise run release` picks the number from the Unreleased lines of the CHANGELOG
(`cargo xtask version bump auto`): **Removed** → MAJOR (MINOR before 1.0.0), **Added** or
**Deprecated** → MINOR, anything else → PATCH. A breaking change that removes nothing still
needs a **Removed** line, or a version chosen in a pull request ([below](#release-a-version)).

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
  `main`. Only the release commands make it; never create, move, delete or reuse one otherwise.

## Release a version

Every merge into `main` with lines under Unreleased publishes a version: the
[CI workflow](../.github/workflows/ci.yml) bumps it and builds the Linux `.deb` and the macOS
installers side by side, while its check jobs run clippy and the tests; once all of them pass,
it runs `scripts/release.sh` with those installers (notes, cask, manifest), then
`scripts/publish.sh` (what `mise run publish` runs).
A merge without Unreleased lines publishes nothing. **Run workflow** (Actions › CI) starts
it again, e.g. after a failure. To choose the number (1.0.0, or a breaking change that removes
nothing), a pull request runs `mise run version -- bump <major|minor|patch|X.Y.Z>`: the
workflow releases that version as is. Its secrets: [Install › Release](install.md#release-a-version).

The same release from a Mac (Apple silicon), when the workflow cannot: you need the update
signing key (`~/.tauri/botgma-updater.key`, [Install › Release key](install.md#release-key)),
Docker for the Linux build and `gh` signed in with write access to the tap and to the Botgma
repository. Docker with Colima, once: `softwareupdate --install-rosetta --agree-to-license`,
then `colima start --vm-type vz --vz-rosetta`: the x86_64 container then runs through Rosetta
(the Linux build takes about 5 minutes the first time, less with its cache) instead of QEMU,
several times slower. A Colima VM made before Rosetta was installed keeps QEMU: `colima delete`,
then start it again.

1. On `main`, up to date and clean: `mise run release` (or `mise run release -- minor`, `major`,
   `patch`, `X.Y.Z` to choose the number). It runs the tests, bumps the version, builds the
   macOS installers here and the Linux `.deb` in Docker (or takes the one in `BOTGMA_DEB`), and
   writes `target/release-dist/vX.Y.Z/` (installers, signed update archive, release notes, cask
   and update manifest).
2. `mise run publish`: the release commit `🔖 Release vX.Y.Z` and its tag pushed to `main`; the
   release `botgma-vX.Y.Z` in the tap with the installers, and the release `vX.Y.Z` of the
   Botgma repository with the `.dmg` and the `.deb` (the README links there); the cask and
   `latest.json` pushed to the tap ([Install › Release](install.md#release-a-version)).

A failed build changes nothing but the version files: fix the cause, then
`mise run release -- current` builds the same version again. Nothing is published before
`mise run publish`.

Other commands: `mise run version` (current version), `mise run version -- check` (the rules
above), `mise run version -- notes [X.Y.Z]` (a version's CHANGELOG section).
