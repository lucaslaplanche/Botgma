# Install, update, release

## Install on a Mac

### Homebrew

```sh
brew install --cask lucaslaplanche/tap/botgma
```

This installs `Botgma.app` in Applications and the `botgma` command (the MCP server). The cask
comes from the public tap [lucaslaplanche/homebrew-tap](https://github.com/lucaslaplanche/homebrew-tap),
which holds the built app only (this repository stays private). The app is signed ad hoc (no
Apple Developer account): the cask removes the quarantine flag so Gatekeeper does not block it.

Then connect your agent to the MCP server, `botgma mcp` (stdio), with your agent's own
command or settings: see [Botgma for agents](agents.md#setup).

Update: the app updates itself (below), or `brew upgrade --cask botgma`. Uninstall:
`brew uninstall --cask botgma` (`--zap` also removes `~/.botgma` and the app's caches; your
mockups folder is never touched).

### From the .dmg

Download `Botgma_<version>_aarch64.dmg` (Apple silicon) or `_x64.dmg` (Intel) from the
[releases](https://github.com/lucaslaplanche/homebrew-tap/releases), then drag Botgma to
Applications. The app is signed ad hoc, so macOS blocks its first launch: remove the
quarantine flag once,

```sh
xattr -dr com.apple.quarantine /Applications/Botgma.app
```

or open it, then **System Settings › Privacy & Security › Open Anyway**. The welcome screen
gives the MCP command with the full path of the bundled `botgma`; to type `botgma` in a
terminal, link it:
`sudo mkdir -p /usr/local/bin && sudo ln -sf /Applications/Botgma.app/Contents/MacOS/botgma /usr/local/bin/botgma`.
Homebrew does both for you.

### From a clone

```sh
mise run app -- --out /Applications   # Botgma.app, signed ad hoc
mise run install -- --copy            # botgma CLI, MCP server in Claude Code, skills
```

### Linux

Each release in the tap also has a `.deb` and an `.AppImage`
([releases](https://github.com/lucaslaplanche/homebrew-tap/releases)).

## In-app updates

Every merge into `main` publishes a new version ([Release a version](#release-a-version)). The
app checks for one a few seconds after launch, then every hour, and from **Botgma › Check for
Updates…**. When one is ready, a dot shows on the logo at the top left (and a badge on the app
icon); the logo's menu then offers to install it: the app downloads it, checks its signature,
installs it and restarts.

How it works (Tauri updater):

- The app reads `https://raw.githubusercontent.com/lucaslaplanche/homebrew-tap/main/botgma/latest.json`
  (`plugins.updater` in `crates/botgma-app/tauri.conf.json`). The file has a fixed path in the
  tap rather than "latest release", since the tap can hold other apps' releases.
- Each release ships signed update archives (`*.app.tar.gz` + `.sig`, `*.AppImage` + `.sig`);
  `latest.json` lists them (made by `scripts/updater-manifest.py`).
- The app only installs archives signed with the private key whose public half is in
  `tauri.conf.json`.

## Release a version

Nothing to do: merging a pull request into `main` publishes a version. The workflow
(`.github/workflows/desktop-app.yml`) tests `main`, bumps the version from the CHANGELOG's
Unreleased lines ([Versioning](versioning.md)), builds every platform, then commits
`🔖 Release vX.Y.Z` on `main`, tags it, and in the tap: creates the release `botgma-vX.Y.Z` with
the installers, the update archives and the CHANGELOG section as notes, and pushes
`Casks/botgma.rb` (made by `scripts/homebrew-cask.py`) and `botgma/latest.json`. Installed apps
show the update; `brew upgrade --cask botgma` gets it too.

Secrets of this repository (once):

- `TAURI_SIGNING_PRIVATE_KEY`: the update signing key, `~/.tauri/botgma-updater.key` on the
  Mac that generated it; never commit or share it.
  `gh secret set TAURI_SIGNING_PRIVATE_KEY -R lucaslaplanche/Botgma < ~/.tauri/botgma-updater.key`
- `TAP_TOKEN`: a fine-grained token limited to `lucaslaplanche/homebrew-tap` with
  **Contents: read and write**, so the workflow can publish there.
  `gh secret set TAP_TOKEN -R lucaslaplanche/Botgma` (paste the token when asked).

The workflow runs on `main` only (no CI on pull requests): the installers are built there, for
the release, and kept as artifacts too (Actions › run › Artifacts).
