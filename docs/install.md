# Install, update, release

## Install on a Mac

### Homebrew

```sh
brew install --cask lucaslaplanche/tap/botgma
```

This installs `Botgma.app` in Applications and the `botgma` command (the MCP server). The cask
comes from the public tap [lucaslaplanche/homebrew-tap](https://github.com/lucaslaplanche/homebrew-tap),
which holds the built app. Botgma needs a Mac with Apple silicon and macOS 14 or later. The app
is signed with Botgma's own certificate, not an Apple Developer one: the cask removes the
quarantine flag so Gatekeeper does not block it. The permissions you grant it (the Documents
folder, Accessibility) stay granted across updates ([Code signing identity](#code-signing-identity)).

Then connect your agent to the MCP server, `botgma mcp` (stdio), with your agent's own
command or settings; Claude Code: `claude mcp add --scope user botgma -- botgma mcp`
(see [Botgma for agents](agents.md#setup)).

Update: the app updates itself (below), or `brew upgrade --cask botgma`. Uninstall:
`brew uninstall --cask botgma` (`--zap` also removes `~/.botgma` and the app's caches; your
projects and their `botgma/` folders are never touched).

### From the .dmg

Download `Botgma_<version>_aarch64.dmg` from the
[latest release](https://github.com/lucaslaplanche/Botgma/releases/latest), then drag Botgma to
Applications. The app is not signed by an Apple Developer account, so macOS blocks its first
launch: remove the quarantine flag once,

```sh
xattr -dr com.apple.quarantine /Applications/Botgma.app
```

or open it, then **System Settings › Privacy & Security › Open Anyway**. The welcome screen
gives the MCP command with the full path of the bundled `botgma`; to type `botgma` in a
terminal, link it:
`sudo mkdir -p /usr/local/bin && sudo ln -sf /Applications/Botgma.app/Contents/MacOS/botgma /usr/local/bin/botgma`.
Homebrew does both for you.

### From a clone

`mise run app -- --out /Applications` builds `Botgma.app` (signed with the
[code signing identity](#code-signing-identity) when your keychain has it, ad hoc otherwise) and
`mise run install -- --copy` installs the `botgma` CLI, the MCP server in Claude Code and the
skills: [Development › Run and test](development.md#run-and-test).

### Linux

Each release also has a `.deb` (x86_64; Ubuntu 24.04 or any system with GTK 4 and WebKitGTK
6.0): download it from the [latest release](https://github.com/lucaslaplanche/Botgma/releases/latest), then

```sh
sudo apt install ./botgma_<version>_amd64.deb
```

It installs `botgma-app` (the app, also in the applications menu) and `botgma` (the MCP
server). Updates: the app says when a new version is out and opens the release page; install
its `.deb` the same way.

## In-app updates

Each release ([Release a version](#release-a-version)) reaches every installed app. The app
checks for one at launch, then every hour, and from **Botgma › Check for Updates…**. When
one is ready, **Install X.Y.Z** shows beside the logo (and a badge on the app icon); a click on
the logo installs it: on a Mac the app downloads it, checks its signature,
replaces itself and restarts; on Linux it opens the release page.

How it works (`crates/botgma-app/src/updater.rs`):

- The app reads `https://raw.githubusercontent.com/lucaslaplanche/homebrew-tap/main/botgma/latest.json`.
  The file has a fixed path in the tap rather than "latest release", since the tap can hold
  other apps' releases.
- Each release ships a signed update archive for macOS (`Botgma_darwin-aarch64.app.tar.gz` +
  `.sig`, minisign); `latest.json` lists it (made by `cargo xtask manifest`).
- The app only installs archives signed with the private key whose public half is in
  `updater.rs`, and whose app (its `Info.plist`) is the version `latest.json` announces: an
  older signed archive is never installed as a newer one. Apps of 0.3.x read the same file, check the same key and install the same
  archive. The app needs macOS 14: on an older macOS, stay on 0.3.0 (its `.dmg` is in the
  [releases](https://github.com/lucaslaplanche/homebrew-tap/releases)).

## Release a version

A merge into `main` with lines under Unreleased in the CHANGELOG publishes a version: the
CI workflow builds and publishes it (`mise run release` then `mise run publish` on a Mac do
the same by hand; the steps: [Versioning › Release a version](versioning.md#release-a-version)).
In the tap, they create the
release `botgma-vX.Y.Z` with the installers, the update archive and the CHANGELOG section as
notes, and push `Casks/botgma.rb` (made by `cargo xtask cask`) and `botgma/latest.json`.
The same `.dmg` and `.deb` go on the release `vX.Y.Z` of the Botgma repository, where the
README's download links point. Installed apps show the update; `brew upgrade --cask botgma`
gets it too. Last, `scripts/publish-site.sh` writes the version and the number of releases into
`src/data/releases.json` of the portfolio site (`lucaslaplanche/lucaslaplanche`) and pushes it to
the site's `main`; when it fails, the release stays published and the workflow warns.

Secrets of this repository, for the workflow (once):

- `TAURI_SIGNING_PRIVATE_KEY`: the [release key](#release-key).
  `gh secret set TAURI_SIGNING_PRIVATE_KEY -R lucaslaplanche/Botgma < ~/.tauri/botgma-updater.key`
- `TAP_TOKEN`: a fine-grained token limited to `lucaslaplanche/homebrew-tap` and
  `lucaslaplanche/lucaslaplanche` with **Contents: read and write**, to publish there.
  `gh secret set TAP_TOKEN -R lucaslaplanche/Botgma`
- `BOTGMA_CODESIGN_P12` and `BOTGMA_CODESIGN_PASSWORD`: the
  [code signing identity](#code-signing-identity). Without them the workflow warns and signs ad
  hoc.

### Release key

The update signing key, made once with the Tauri CLI's `signer generate` (which also signs each
archive: `scripts/build-installers.sh`), is `~/.tauri/botgma-updater.key` on the Mac that
releases (`BOTGMA_SIGNING_KEY` points elsewhere) and the workflow's `TAURI_SIGNING_PRIVATE_KEY` secret. Its public half is in `updater.rs`: without
this key no installed app accepts an update, so keep a copy somewhere safe, and never commit or
share it.

### Code signing identity

macOS ties the permissions a user grants an app to its signature. An ad hoc signature changes
with every build, so each update would ask again; `scripts/bundle-macos.sh` signs with the
self-signed certificate "Botgma Code Signing" instead, the same in every version (an Apple
Developer ID would also remove the quarantine step). Users grant the permissions once more on
the first version signed with it, then never again.

`scripts/codesign-identity.sh <folder>` makes it once: it adds the certificate and its private
key to the login keychain and writes the workflow's two secrets in `<folder>`:

```sh
gh secret set BOTGMA_CODESIGN_P12 -R lucaslaplanche/Botgma < <folder>/codesign.p12.b64
gh secret set BOTGMA_CODESIGN_PASSWORD -R lucaslaplanche/Botgma < <folder>/codesign.password
```

Then delete `<folder>`. Keep the identity (Keychain Access can export it): a new certificate
means one more permission prompt for every user. Never commit or share it.
