#!/usr/bin/env bash
# Show the published version on the portfolio site (docs/versioning.md#release-a-version):
#
#   scripts/publish-site.sh
#
# scripts/publish.sh runs it last; run it again by hand when it failed there. It writes the
# version and the number of published releases of Botgma into src/data/releases.json of the site
# and pushes that to the site's main, which Cloudflare Pages deploys. Nothing is committed when
# the site already shows them. The site is reached with $TAP_TOKEN when it is set (the CI
# workflow), otherwise with gh's and git's own sign-in.
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"

repo="$(cd "$(dirname "$0")/.." && pwd)"
site="lucaslaplanche/lucaslaplanche"
repo_slug="lucaslaplanche/Botgma"
file="src/data/releases.json"
cd "$repo"
version="$(cargo xtask version show)"
count="$(gh release list -R "$repo_slug" --exclude-drafts --exclude-pre-releases --limit 1000 \
  --json tagName --jq length)"

if [ -n "${TAP_TOKEN:-}" ]; then
  url="https://x-access-token:$TAP_TOKEN@github.com/$site.git"
else
  url="git@github.com:$site.git"
fi
clone="$(mktemp -d)"
trap 'rm -rf "$clone"' EXIT
git clone -q --depth 1 "$url" "$clone"
updated="$(jq --arg version "v$version" --argjson count "$count" \
  '.botgma.version = $version | .botgma.releaseCount = $count' "$clone/$file")"
printf '%s\n' "$updated" > "$clone/$file"
if git -C "$clone" diff --quiet; then
  echo "The site already shows Botgma $version."
  exit 0
fi
git -C "$clone" commit -qam "🔖 Botgma v$version"
git -C "$clone" push -q origin HEAD:main
echo "The site shows Botgma $version."
