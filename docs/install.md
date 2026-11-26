# Install, update, release

## Install on a Mac

### Homebrew (builds from source)

The repository is its own Homebrew tap (`HomebrewFormula/botgma.rb`). It is private, so the
clone uses SSH and your GitHub key.

```sh
brew tap lucaslaplanche/botgma git@github.com:lucaslaplanche/Botgma.git
brew install --HEAD lucaslaplanche/botgma/botgma
ln -sfn "$(brew --prefix botgma)/Botgma.app" /Applications/Botgma.app
claude mcp add --scope user botgma -- "$(brew --prefix)/bin/botgma" mcp
```

`--HEAD` builds the `main` branch (no release tag yet). Update with
`brew upgrade --fetch-HEAD botgma`. A Homebrew install updates through brew: the app's own
updater stays off.

### From a clone

```sh
scripts/bundle-macos.sh --out /Applications   # Botgma.app, signed ad hoc
scripts/install.sh --copy                      # botgma CLI, MCP server in Claude Code, skills
```

### Installers

The GitHub workflow builds a macOS `.dmg` (Apple silicon and Intel) and Linux `.deb` /
`.AppImage` (`scripts/build-installers.sh`, Tauri bundler) on every push to `main`
(Actions › run › Artifacts). There is no Apple Developer account: the macOS app is signed ad
hoc, so a downloaded copy has to be allowed once (right click › Open, or
`xattr -dr com.apple.quarantine /Applications/Botgma.app`).

## In-app updates

An app installed from a `.dmg` checks for updates a few seconds after launch and from
**Botgma › Check for Updates…**. An update is downloaded, its signature checked, installed,
then the app restarts.

How it works (Tauri updater):

- The app reads `https://github.com/lucaslaplanche/Botgma/releases/latest/download/latest.json`
  (`plugins.updater` in `crates/botgma-app/tauri.conf.json`).
- Each release ships signed update archives (`*.app.tar.gz` + `.sig`, `*.AppImage` + `.sig`)
  and `latest.json` (made by `scripts/updater-manifest.py`).
- The app only installs archives signed with the private key whose public half is in
  `tauri.conf.json`.

Requirements:

1. **The signing key as a GitHub secret** (once). The key is `~/.tauri/botgma-updater.key` on
   the Mac that generated it; never commit or share it.
   ```sh
   gh secret set TAURI_SIGNING_PRIVATE_KEY -R lucaslaplanche/Botgma < ~/.tauri/botgma-updater.key
   ```
2. **Public release files**. The app downloads without a GitHub login: with a private
   repository, release assets are not reachable and the check fails (Check for Updates… says
   so). Make the repository public, or publish the releases in a public repository and change
   the endpoint.

## Release a version

1. Bump `version` in the root `Cargo.toml` (`[workspace.package]`); the app uses it.
2. Merge to `main`, then tag: `git tag v0.2.0 && git push origin v0.2.0`.
3. The workflow tests, builds every platform, and publishes the GitHub release with the
   installers, the update archives and `latest.json`. Installed apps offer the update.
4. For Homebrew, once tags exist, pin the version in the formula (`url` + `tag` +
   `revision`) so `brew install` works without `--HEAD`.
