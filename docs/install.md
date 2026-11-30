# Install, update, release

## Install on a Mac

### Homebrew

```sh
brew install --cask lucaslaplanche/tap/botgma
```

This installs `Botgma.app` in Applications and the `botgma` command (the MCP server). The cask
comes from the public tap [lucaslaplanche/homebrew-tap](https://github.com/lucaslaplanche/homebrew-tap),
which holds the built app. Botgma needs a Mac with Apple silicon and macOS 14 or later. The app
is signed ad hoc (no Apple Developer account): the cask removes the quarantine flag so
Gatekeeper does not block it.

Then connect your agent to the MCP server, `botgma mcp` (stdio), with your agent's own
command or settings: see [Botgma for agents](agents.md#setup).

Update: the app updates itself (below), or `brew upgrade --cask botgma`. Uninstall:
`brew uninstall --cask botgma` (`--zap` also removes `~/.botgma` and the app's caches; your
mockups folder is never touched).

### From the .dmg

Download `Botgma_<version>_aarch64.dmg` from the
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

Each release in the tap also has a `.deb` (x86_64; Ubuntu 24.04 or any system with GTK 4 and
WebKitGTK 6.0) in the [releases](https://github.com/lucaslaplanche/homebrew-tap/releases):

```sh
sudo apt install ./botgma_<version>_amd64.deb
```

It installs `botgma-app` (the app, also in the applications menu) and `botgma` (the MCP
server). Updates: the app says when a new version is out and opens the release page; install
its `.deb` the same way.

## In-app updates

Every merge into `main` publishes a new version ([Release a version](#release-a-version)). The
app checks for one a few seconds after launch, then every hour, and from **Botgma › Check for
Updates…**. When one is ready, a dot shows on the logo at the top left (and a badge on the app
icon); the logo's menu then offers to install it: on a Mac the app downloads it, checks its
signature, replaces itself and restarts; on Linux it opens the release page.

How it works (`crates/botgma-app/src/updater.rs`):

- The app reads `https://raw.githubusercontent.com/lucaslaplanche/homebrew-tap/main/botgma/latest.json`.
  The file has a fixed path in the tap rather than "latest release", since the tap can hold
  other apps' releases.
- Each release ships a signed update archive for macOS (`Botgma_darwin-aarch64.app.tar.gz` +
  `.sig`, minisign); `latest.json` lists it (made by `cargo xtask manifest`).
- The app only installs archives signed with the private key whose public half is in
  `updater.rs`. Versions before 0.4 (on Tauri) read the same file, check the same key and
  install the same archive: they update to the PrismSDK app by themselves. It needs macOS 14:
  on an older macOS the updated app does not start; reinstall 0.3.0 from its `.dmg`
  ([releases](https://github.com/lucaslaplanche/homebrew-tap/releases)) and stay on it.

## Release a version

Nothing to do: merging a pull request into `main` publishes a version. The workflow
(`.github/workflows/desktop-app.yml`) tests `main`, bumps the version from the CHANGELOG's
Unreleased lines ([Versioning](versioning.md)), builds every platform, then commits
`🔖 Release vX.Y.Z` on `main`, tags it, and in the tap: creates the release `botgma-vX.Y.Z` with
the installers, the update archives and the CHANGELOG section as notes, and pushes
`Casks/botgma.rb` (made by `cargo xtask cask`) and `botgma/latest.json`. Installed apps
show the update; `brew upgrade --cask botgma` gets it too.

Secrets of this repository (once):

- `TAURI_SIGNING_PRIVATE_KEY`: the update signing key (made with the Tauri CLI's `signer
  generate`, which also signs each archive: `scripts/build-installers.sh`),
  `~/.tauri/botgma-updater.key` on the Mac that generated it; never commit or share it.
  `gh secret set TAURI_SIGNING_PRIVATE_KEY -R lucaslaplanche/Botgma < ~/.tauri/botgma-updater.key`
- `TAP_TOKEN`: a fine-grained token limited to `lucaslaplanche/homebrew-tap` with
  **Contents: read and write**, so the workflow can publish there.
  `gh secret set TAP_TOKEN -R lucaslaplanche/Botgma` (paste the token when asked).

The workflow runs on `main` only (no CI on pull requests): the installers are built there, for
the release, and kept as artifacts too (Actions › run › Artifacts).
