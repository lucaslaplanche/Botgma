"""Write the Homebrew cask of Botgma (Casks/botgma.rb in lucaslaplanche/homebrew-tap).

    python3 scripts/homebrew-cask.py <folder with Botgma_<version>_{aarch64,x64}.dmg> <version> <releases download url>

<releases download url>: https://github.com/lucaslaplanche/homebrew-tap/releases/download (the
release tag is botgma-v<version>). Run by the release workflow, which pushes the result to the
tap. Install:
    brew install --cask lucaslaplanche/tap/botgma
"""
import hashlib
import pathlib
import sys

folder, version, base = pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3].rstrip("/")


def sha256(arch):
    dmg = folder / f"Botgma_{version}_{arch}.dmg"
    return hashlib.sha256(dmg.read_bytes()).hexdigest()


print(f'''cask "botgma" do
  arch arm: "aarch64", intel: "x64"

  version "{version}"
  sha256 arm:   "{sha256("aarch64")}",
         intel: "{sha256("x64")}"

  url "{base}/botgma-v#{{version}}/Botgma_#{{version}}_#{{arch}}.dmg"
  name "Botgma"
  desc "Local Figma-like design tool driven by AI agents through MCP"
  homepage "https://github.com/lucaslaplanche/homebrew-tap"

  auto_updates true
  depends_on :macos

  app "Botgma.app"
  binary "#{{appdir}}/Botgma.app/Contents/MacOS/botgma"

  # Signed ad hoc (no Apple Developer account): without this, Gatekeeper blocks the app.
  postflight_steps do
    run "/usr/bin/xattr", args: ["-dr", "com.apple.quarantine", "{{{{appdir}}}}/Botgma.app"]
  end

  zap trash: [
    "~/.botgma",
    "~/Library/Application Support/io.github.lucaslaplanche.botgma",
    "~/Library/Caches/io.github.lucaslaplanche.botgma",
    "~/Library/WebKit/io.github.lucaslaplanche.botgma",
  ]

  caveats <<~EOS
    Connect your agent (Claude Code, Codex, Cursor…) to Botgma's MCP server (stdio):
      botgma mcp
  EOS
end''')
