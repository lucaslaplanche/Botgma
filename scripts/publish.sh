#!/usr/bin/env bash
# Publish the version scripts/release.sh built (docs/versioning.md#release-a-version):
#
#   scripts/publish.sh
#
# Run it right after release.sh, on main, with nothing else changed. In order:
#   1. the release commit "🔖 Release vX.Y.Z" and its tag, pushed to main together;
#   2. the releases with the installers: botgma-vX.Y.Z in the Homebrew tap (with the update
#      archive), and vX.Y.Z on Botgma's own repository (the README's download links);
#   3. the cask and the update manifest in the tap: installed apps then see the update;
#   4. the version on the portfolio site (scripts/publish-site.sh), which only warns when it fails:
#      the version is out by then.
# The tap and the site are reached with $TAP_TOKEN when it is set (the CI workflow), otherwise
# with gh's and git's own sign-in.
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"

repo="$(cd "$(dirname "$0")/.." && pwd)"
tap="lucaslaplanche/homebrew-tap"
repo_slug="lucaslaplanche/Botgma"
cd "$repo"
version="$(cargo xtask version show)"
dist="target/release-dist/v$version"
if [ ! -f "$dist/latest.json" ]; then
  echo "no build of $version in $dist: run scripts/release.sh first" >&2
  exit 1
fi

tap_gh() {
  if [ -n "${TAP_TOKEN:-}" ]; then GH_TOKEN="$TAP_TOKEN" gh "$@"; else gh "$@"; fi
}

echo "→ release commit and tag v$version on main"
# Nothing to commit when a pull request already set the version (release.sh current).
git diff --quiet || git commit -qam "🔖 Release v$version"
git tag -a "v$version" -m "Botgma $version"
git push --atomic origin HEAD:main "v$version"

echo "→ releases with the installers"
tap_gh release create "botgma-v$version" -R "$tap" --target main --title "Botgma $version" \
  --notes-file "$dist/notes.md" "$dist"/Botgma_* "$dist"/botgma_*.deb
gh release create "v$version" -R "$repo_slug" --verify-tag --title "Botgma $version" \
  --notes-file "$dist/notes.md" "$dist"/Botgma_*.dmg "$dist"/botgma_*.deb

echo "→ cask and update manifest in the tap"
if [ -n "${TAP_TOKEN:-}" ]; then
  url="https://x-access-token:$TAP_TOKEN@github.com/$tap.git"
else
  url="git@github.com:$tap.git"
fi
clone="$(mktemp -d)"
git clone -q "$url" "$clone"
mkdir -p "$clone/Casks" "$clone/botgma"
cp "$dist/botgma.rb" "$clone/Casks/botgma.rb"
cp "$dist/latest.json" "$clone/botgma/latest.json"
git -C "$clone" add Casks/botgma.rb botgma/latest.json
git -C "$clone" commit -qm "Botgma $version"
git -C "$clone" push -q
rm -rf "$clone"

echo "→ version on the portfolio site"
if ! scripts/publish-site.sh; then
  echo "::warning::The site still shows the previous version: run scripts/publish-site.sh again."
fi
echo "Botgma $version is published."
