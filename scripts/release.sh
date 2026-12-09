#!/usr/bin/env bash
# Build a release of Botgma, ready to publish (docs/versioning.md#release-a-version):
#
#   scripts/release.sh [auto|major|minor|patch|X.Y.Z|current]   (default: auto)
#
# Run it on an up-to-date, clean `main`, on a Mac. It
#   1. runs the tests;
#   2. bumps the version (`cargo xtask version bump <level>`; `current` keeps the version in
#      Cargo.toml, e.g. to build again after a failure, or after a release pull request);
#   3. builds the macOS installers here (.dmg and the update archive signed with the key in
#      $BOTGMA_SIGNING_KEY, default ~/.tauri/botgma-updater.key) and the Linux .deb in Docker
#      (linux/amd64: Ubuntu 24.04 with GTK 4, WebKitGTK 6.0 and the Rust of rust-toolchain.toml,
#      the image botgma-linux-builder:<rust version>, made on the first run with that version);
#   4. writes target/release-dist/vX.Y.Z/: the installers, the update archive, the release notes
#      (the version's CHANGELOG section), the cask and the update manifest of the Homebrew tap.
# Installers already built from the same commit and version bump (the CI workflow's jobs) are
# taken instead: $BOTGMA_MACOS, the folder of the macOS ones (dmg/ and macos/, as
# scripts/build-installers.sh writes them), and $BOTGMA_DEB, the .deb. With $BOTGMA_MACOS it
# runs on any system and skips the tests, which the workflow's check jobs ran.
# The installers are published twice: in the tap (Homebrew and the in-app updates read it) and
# on the release vX.Y.Z of the Botgma repository (the README's download links).
# It changes no branch, tag or release: scripts/publish.sh (mise run publish) publishes the build.
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"

repo="$(cd "$(dirname "$0")/.." && pwd)"
level="${1:-auto}"
key="${BOTGMA_SIGNING_KEY:-$HOME/.tauri/botgma-updater.key}"
tap="lucaslaplanche/homebrew-tap"
mac_target="aarch64-apple-darwin"
linux_target="x86_64-unknown-linux-gnu"
cd "$repo"

# Everything the build needs, checked before anything changes.
if [ -n "${BOTGMA_MACOS:-}" ]; then
  [ -d "$BOTGMA_MACOS" ] || { echo "no macOS installers folder at $BOTGMA_MACOS" >&2; exit 1; }
elif [ ! -s "$key" ]; then
  echo "no update signing key at $key (set BOTGMA_SIGNING_KEY to its path)" >&2
  exit 1
fi
if [ -n "${BOTGMA_DEB:-}" ]; then
  [ -f "$BOTGMA_DEB" ] || { echo "no .deb at $BOTGMA_DEB" >&2; exit 1; }
elif ! docker info >/dev/null 2>&1; then
  echo "Docker is not running: start it (colima start --vm-type vz --vz-rosetta, docs/versioning.md) and run again" >&2
  exit 1
fi

if [ -n "${BOTGMA_MACOS:-}" ]; then
  echo "→ tests: skipped, the installers in BOTGMA_MACOS come from a tested build"
else
  echo "→ tests"
  cargo test --workspace --locked --quiet
fi

if [ "$level" != "current" ]; then
  echo "→ version ($level)"
  cargo xtask version bump "$level"
else
  cargo xtask version check
fi
version="$(cargo xtask version show)"
dist="target/release-dist/v$version"
rm -rf "$dist"
mkdir -p "$dist"

if [ -n "${BOTGMA_MACOS:-}" ]; then
  echo "→ macOS $version: $BOTGMA_MACOS"
  mac="$BOTGMA_MACOS"
else
  echo "→ macOS $version"
  TAURI_SIGNING_PRIVATE_KEY="$(cat "$key")" TAURI_SIGNING_PRIVATE_KEY_PASSWORD="" \
    scripts/build-installers.sh --target "$mac_target"
  mac="target/$mac_target/release/bundle"
fi
# Named after the version: built from another bump, it is missing and the copy fails.
cp "$mac/dmg/Botgma_${version}_aarch64.dmg" "$dist/"
# The update archive is named after its platform in the release (latest.json points at it).
cp "$mac/macos/Botgma.app.tar.gz" "$dist/Botgma_darwin-aarch64.app.tar.gz"
cp "$mac/macos/Botgma.app.tar.gz.sig" "$dist/Botgma_darwin-aarch64.app.tar.gz.sig"

deb="botgma_${version}_amd64.deb"
if [ -n "${BOTGMA_DEB:-}" ]; then
  echo "→ Linux $version: $BOTGMA_DEB"
  # Built from the same commit and version bump: another name means another version.
  if [ "$(basename "$BOTGMA_DEB")" != "$deb" ]; then
    echo "$BOTGMA_DEB is not $deb" >&2
    exit 1
  fi
  cp "$BOTGMA_DEB" "$dist/"
else
  echo "→ Linux $version (Docker, linux/amd64)"
  rust="$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)"
  image="botgma-linux-builder:$rust" setup="botgma-linux-builder-setup"
  # Made from a container rather than `docker build`: Docker's legacy builder (Colima has no
  # buildx) ignores --platform and would make an arm64 image.
  if [ "$(docker image inspect "$image" --format '{{.Architecture}}' 2>/dev/null)" != "amd64" ]; then
    echo "  first run: the build image ($image)"
    docker rm -f "$setup" >/dev/null 2>&1 || true
    docker run --platform linux/amd64 --name "$setup" ubuntu:24.04 bash -euo pipefail -c "
      apt-get update -qq
      export DEBIAN_FRONTEND=noninteractive
      packages='build-essential pkg-config curl ca-certificates libgtk-4-dev libwebkitgtk-6.0-dev'
      # Under Rosetta a package's setup sometimes fails once: finish it and install again.
      apt-get install -y -qq --no-install-recommends \$packages >/dev/null ||
        { dpkg --configure -a && apt-get install -y -qq --no-install-recommends \$packages >/dev/null; }
      rm -rf /var/lib/apt/lists/*
      curl -sSf https://sh.rustup.rs | sh -s -- -y -q --profile minimal --default-toolchain $rust"
    docker commit --change 'ENV PATH=/root/.cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin' \
      "$setup" "$image" >/dev/null
    docker rm "$setup" >/dev/null
  fi
  # The sources are copied in the container (without target/ and .git/); its build cache lives in
  # Docker volumes, so this Mac's target/ never mixes with Linux builds.
  # Thin LTO and parallel codegen for this build only: under emulation, the release profile's full
  # LTO on one codegen unit makes the last crates take most of the time (a slightly bigger .deb).
  docker run --rm --platform linux/amd64 \
    -e CARGO_PROFILE_RELEASE_LTO=thin -e CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 \
    -v "$repo":/src:ro \
    -v botgma-linux-cargo:/root/.cargo/registry \
    -v botgma-linux-target:/build/target \
    -v "$repo/$dist":/out \
    "$image" bash -euo pipefail -c "
      tar -C /src --exclude=./target --exclude=./.git -cf - . | tar -C /build -xf -
      cd /build
      scripts/build-installers.sh --target $linux_target
      cp target/$linux_target/release/bundle/deb/botgma_${version}_amd64.deb /out/"
fi

echo "→ release notes, cask and update manifest"
base="https://github.com/$tap/releases/download"
cargo xtask version notes "$version" > "$dist/notes.md"
cargo xtask cask "$dist" "$version" "$base" > "$dist/botgma.rb"
cargo xtask manifest "$dist" "$version" "$base/botgma-v$version" "$dist/notes.md" > "$dist/latest.json"

echo
echo "Botgma $version is built: $repo/$dist"
echo "Publish it (main, nothing else changed): mise run publish"
