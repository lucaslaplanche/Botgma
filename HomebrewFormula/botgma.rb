# frozen_string_literal: true

# Homebrew formula that builds Botgma from source: the `botgma` CLI (MCP server)
# and Botgma.app (desktop app), signed ad hoc on the Mac that builds it, so Gatekeeper does
# not block it (no Apple Developer account, no notarisation).
#
# This repository is its own tap (Homebrew reads HomebrewFormula/):
#   brew tap lucaslaplanche/botgma git@github.com:lucaslaplanche/Botgma.git
#   brew install --HEAD lucaslaplanche/botgma/botgma
# The repository is private: the clone goes through SSH and needs your GitHub key. No release
# tag yet, so only --HEAD works (it builds main); update with `brew upgrade --fetch-HEAD botgma`.
# A Homebrew install updates through brew: the app's own updater stays off.
class Botgma < Formula
  desc "Local Figma-like mockup tool driven by Claude through MCP"
  homepage "https://github.com/lucaslaplanche/Botgma"
  license :cannot_represent
  head "git@github.com:lucaslaplanche/Botgma.git", branch: "main", using: :git
  # Once a version is tagged (v0.1.0), pin it so `brew install botgma` works without --HEAD:
  # url "git@github.com:lucaslaplanche/Botgma.git", tag: "v0.1.0", revision: "<commit sha>", using: :git

  depends_on "rust" => :build
  depends_on :macos

  def install
    system "scripts/bundle-macos.sh", "--out", prefix
    bin.install_symlink prefix/"Botgma.app/Contents/MacOS/botgma"
  end

  def caveats
    <<~EOS
      Botgma.app is in #{opt_prefix}. To find it in Applications and Spotlight:
        ln -sfn #{opt_prefix}/Botgma.app /Applications/Botgma.app
      Register the MCP server in Claude Code:
        claude mcp add --scope user botgma -- #{opt_bin}/botgma mcp
      then ask Claude to install the Botgma skills.
    EOS
  end

  test do
    assert_match "Botgma", shell_output("#{bin}/botgma help")
    assert_path_exists prefix/"Botgma.app/Contents/MacOS/botgma-app"
  end
end
