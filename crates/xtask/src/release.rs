//! Files the release workflow publishes in the Homebrew tap (lucaslaplanche/homebrew-tap): the
//! cask (`Casks/botgma.rb`, `brew install --cask lucaslaplanche/tap/botgma`) and the in-app
//! updater manifest (`botgma/latest.json`, read through `plugins.updater` in
//! crates/botgma-app/tauri.conf.json).

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// The date and time (UTC) `seconds` after the Unix epoch: (year, month, day, hour, minute,
/// second). Days to a civil date: Howard Hinnant's algorithm.
fn utc(seconds: u64) -> (i64, u32, u32, u64, u64, u64) {
    let (days, rest) = ((seconds / 86_400) as i64, seconds % 86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day, rest / 3_600, rest % 3_600 / 60, rest % 60)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Today (UTC), YYYY-MM-DD: the date of a CHANGELOG section.
pub fn today() -> String {
    let (y, m, d, ..) = utc(now());
    format!("{y:04}-{m:02}-{d:02}")
}

fn sha256(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    Ok(Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect())
}

/// The cask for the two macOS installers `Botgma_<version>_{aarch64,x64}.dmg` of `dir`, downloaded
/// from `<url>/botgma-v<version>/` (the tap's release).
pub fn cask(dir: &Path, version: &str, url: &str) -> Result<String, String> {
    let url = url.trim_end_matches('/');
    let arm = sha256(&dir.join(format!("Botgma_{version}_aarch64.dmg")))?;
    let intel = sha256(&dir.join(format!("Botgma_{version}_x64.dmg")))?;
    Ok(format!(
        r##"cask "botgma" do
  arch arm: "aarch64", intel: "x64"

  version "{version}"
  sha256 arm:   "{arm}",
         intel: "{intel}"

  url "{url}/botgma-v#{{version}}/Botgma_#{{version}}_#{{arch}}.dmg"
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
end"##
    ))
}

/// The updater manifest: one platform per signed archive of `dir`
/// (`Botgma_darwin-aarch64.app.tar.gz` + `.sig`, `Botgma_linux-x86_64.AppImage` + `.sig`…),
/// downloaded from `url`; the notes are the version's CHANGELOG section.
pub fn manifest(dir: &Path, version: &str, url: &str, notes: Option<&Path>) -> Result<String, String> {
    let url = url.trim_end_matches('/');
    let notes = match notes {
        Some(path) => fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?.trim().to_string(),
        None => format!("Botgma {version}"),
    };
    let mut sigs: Vec<_> = fs::read_dir(dir)
        .map_err(|e| format!("cannot read {}: {e}", dir.display()))?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("Botgma_") && name.ends_with(".sig"))
        .collect();
    sigs.sort();
    let mut platforms = Map::new();
    for sig in sigs {
        let archive = sig.trim_end_matches(".sig");
        let platform = archive.trim_start_matches("Botgma_").split('.').next().unwrap_or_default();
        let signature = fs::read_to_string(dir.join(&sig)).map_err(|e| format!("cannot read {sig}: {e}"))?;
        platforms.insert(platform.to_string(), json!({"signature": signature.trim(), "url": format!("{url}/{archive}")}));
    }
    let (y, mo, d, h, mi, s) = utc(now());
    let manifest = json!({
        "version": version,
        "notes": notes,
        "pub_date": format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z"),
        "platforms": Value::Object(platforms),
    });
    serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_dates() {
        assert_eq!(utc(0), (1970, 1, 1, 0, 0, 0));
        // 2000-02-29 12:34:56 UTC (a leap day), and 2026-11-27 00:00:00 UTC.
        assert_eq!(utc(951_827_696), (2000, 2, 29, 12, 34, 56));
        assert_eq!(utc(1_795_737_600), (2026, 11, 27, 0, 0, 0));
    }

    #[test]
    fn cask_and_manifest() {
        let dir = std::env::temp_dir().join(format!("xtask-release-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Botgma_1.2.3_aarch64.dmg"), b"abc").unwrap();
        fs::write(dir.join("Botgma_1.2.3_x64.dmg"), b"").unwrap();
        fs::write(dir.join("Botgma_darwin-aarch64.app.tar.gz"), b"").unwrap();
        fs::write(dir.join("Botgma_darwin-aarch64.app.tar.gz.sig"), "SIG-A\n").unwrap();
        fs::write(dir.join("Botgma_linux-x86_64.AppImage.sig"), "SIG-L").unwrap();
        fs::write(dir.join("notes.md"), "\n### Fixed\n\n- A fix.\n").unwrap();

        let rb = cask(&dir, "1.2.3", "https://example.com/dl/").unwrap();
        // SHA-256 of "abc" and of nothing (FIPS 180-2 test vectors).
        assert!(rb.contains("arm:   \"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\""), "{rb}");
        assert!(rb.contains("intel: \"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\""));
        assert!(rb.contains("url \"https://example.com/dl/botgma-v#{version}/Botgma_#{version}_#{arch}.dmg\""));
        assert!(rb.contains("\"{{appdir}}/Botgma.app\"]") && rb.contains("binary \"#{appdir}/Botgma.app"));

        let json: Value = serde_json::from_str(&manifest(&dir, "1.2.3", "https://example.com/r/", Some(&dir.join("notes.md"))).unwrap()).unwrap();
        assert_eq!(json["version"], "1.2.3");
        assert_eq!(json["notes"], "### Fixed\n\n- A fix.");
        assert_eq!(json["platforms"]["darwin-aarch64"], json!({"signature": "SIG-A", "url": "https://example.com/r/Botgma_darwin-aarch64.app.tar.gz"}));
        assert_eq!(json["platforms"]["linux-x86_64"]["url"], "https://example.com/r/Botgma_linux-x86_64.AppImage");
        assert!(cask(&dir, "9.9.9", "u").is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
