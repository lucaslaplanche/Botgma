//! Updates. Each release publishes `botgma/latest.json` in the Homebrew tap: the new
//! version, its notes and, per platform, the update archive (`Botgma_darwin-aarch64.app.tar.gz`)
//! with its minisign signature, made with the key of the `TAURI_SIGNING_PRIVATE_KEY` secret.
//! The app checks the signature against the public key below before it replaces its own bundle,
//! then starts again. Apps installed before the move to Prism (Tauri's updater) read the same
//! manifest, check the same signature and install the same archive.
//!
//! macOS only: on Linux the .deb is installed by the system, so the app points to the release
//! page instead.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The manifest each release updates.
const MANIFEST: &str = "https://raw.githubusercontent.com/lucaslaplanche/homebrew-tap/main/botgma/latest.json";
/// The release page of `version`, for the platforms without an update archive (the tap holds
/// other apps' releases too: not "latest").
pub fn release_page(version: &str) -> String {
    format!("https://github.com/lucaslaplanche/homebrew-tap/releases/tag/botgma-v{version}")
}
/// The public half of the update signing key (base64 of minisign's public key file).
const PUBLIC_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDU4OUIxOTVBNjczQzIwM0EKUldRNklEeG5XaG1iV0FVdG5TVVBURXlmS1dmaWt4cTVaZzdlYUc2UDk3WVF2K1dodXZDeDc4eWcK";
/// Update archives are a few tens of MB.
const MAX_ARCHIVE: u64 = 512 * 1024 * 1024;

/// A newer version than this app's.
#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    pub version: String,
    pub notes: String,
    /// The update archive's URL and signature for this platform, if the release has one.
    pub archive: Option<(String, String)>,
}

/// This platform's key in the manifest.
fn platform() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "darwin-aarch64",
        ("macos", _) => "darwin-x86_64",
        ("linux", "aarch64") => "linux-aarch64",
        ("linux", _) => "linux-x86_64",
        _ => "windows-x86_64",
    }
}

/// The newer version published, if any.
pub fn check() -> Result<Option<Update>, String> {
    let body = botgma_core::http_get(MANIFEST, 30)
        .call()
        .map_err(|e| format!("cannot reach the update server: {e}"))?
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("cannot read the update manifest: {e}"))?;
    newer_in(&body, env!("CARGO_PKG_VERSION"), platform())
}

/// The update `manifest` offers over version `current`, for `platform`.
fn newer_in(manifest: &str, current: &str, platform: &str) -> Result<Option<Update>, String> {
    let m: Value = serde_json::from_str(manifest).map_err(|e| format!("bad update manifest: {e}"))?;
    let version = m["version"].as_str().ok_or("bad update manifest: no version")?.trim_start_matches('v');
    if !is_newer(version, current) {
        return Ok(None);
    }
    let entry = &m["platforms"][platform];
    let archive = match (entry["url"].as_str(), entry["signature"].as_str()) {
        (Some(url), Some(sig)) => Some((url.to_string(), sig.to_string())),
        _ => None,
    };
    Ok(Some(Update { version: version.to_string(), notes: m["notes"].as_str().unwrap_or("").to_string(), archive }))
}

/// Whether `candidate` (X.Y.Z) comes after `current`. A version that does not read as
/// numbers is never newer.
fn is_newer(candidate: &str, current: &str) -> bool {
    let parse = |v: &str| -> Option<Vec<u64>> {
        let v = v.split(['-', '+']).next()?;
        v.split('.').map(|n| n.parse().ok()).collect()
    };
    matches!((parse(candidate), parse(current)), (Some(a), Some(b)) if a > b)
}

/// Downloads `update`'s archive, checks its signature and replaces this app's bundle with it.
/// Returns the bundle to start again.
pub fn install(update: &Update) -> Result<PathBuf, String> {
    let (url, signature) = update.archive.as_ref().ok_or("this release has no update for this platform")?;
    let bundle = current_bundle()?;
    let mut bytes = vec![];
    botgma_core::http_get(url, 600)
        .call()
        .map_err(|e| format!("cannot download the update: {e}"))?
        .body_mut()
        .with_config()
        .limit(MAX_ARCHIVE)
        .reader()
        .read_to_end(&mut bytes)
        .map_err(|e| format!("cannot download the update: {e}"))?;
    verify(&bytes, signature, PUBLIC_KEY)?;
    replace_bundle(&bundle, &bytes, &update.version)?;
    Ok(bundle)
}

/// Checks a minisign `signature` of `data` (both base64 of minisign's text files, as a release
/// writes them) against `public_key`.
fn verify(data: &[u8], signature: &str, public_key: &str) -> Result<(), String> {
    let text = |b64: &str, what: &str| -> Result<String, String> {
        let bytes = STANDARD.decode(b64.trim()).map_err(|_| format!("bad update {what}"))?;
        String::from_utf8(bytes).map_err(|_| format!("bad update {what}"))
    };
    let key = minisign_verify::PublicKey::decode(&text(public_key, "key")?).map_err(|_| "bad update key")?;
    let sig = minisign_verify::Signature::decode(&text(signature, "signature")?).map_err(|_| "bad update signature")?;
    // Only prehashed signatures (what the signing tools make since minisign 0.10).
    key.verify(data, &sig, false)
        .map_err(|_| "the update's signature does not match: not installed".to_string())
}

/// The running app's bundle (`…/Botgma.app`), from the executable in `Contents/MacOS`.
fn current_bundle() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    bundle_of(&exe.canonicalize().unwrap_or(exe))
        .ok_or_else(|| "updates are installed in Botgma.app only (this copy runs outside an app bundle)".into())
}

/// `X.app` when `exe` is `X.app/Contents/MacOS/<exe>` and the bundle has its Info.plist; never
/// a folder that only happens to end with `.app` (a checkout's `target/release`).
fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent().filter(|p| p.file_name().is_some_and(|n| n == "MacOS"))?;
    let contents = macos.parent().filter(|p| p.file_name().is_some_and(|n| n == "Contents"))?;
    let bundle = contents.parent().filter(|b| b.extension().is_some_and(|e| e == "app"))?;
    contents.join("Info.plist").is_file().then(|| bundle.to_path_buf())
}

/// The version in a bundle's Info.plist (`CFBundleShortVersionString`).
fn bundle_version(app: &Path) -> Option<String> {
    let plist = std::fs::read_to_string(app.join("Contents/Info.plist")).ok()?;
    let rest = plist.split_once("<key>CFBundleShortVersionString</key>")?.1.trim_start();
    let value = rest.strip_prefix("<string>")?.split_once("</string>")?.0;
    Some(value.trim().to_string())
}

/// Unpacks the archive (a `.app.tar.gz`) next to `bundle`, then swaps the bundles. The old one is
/// kept until the new one is in place, and put back if the swap fails. The archive's app must be
/// `version`: an older signed archive offered as a newer version is not installed.
fn replace_bundle(bundle: &Path, archive: &[u8], version: &str) -> Result<(), String> {
    let parent = bundle.parent().ok_or("the app has no folder")?;
    let id = std::process::id();
    let work = parent.join(format!(".botgma-update-{id}"));
    let old = parent.join(format!(".botgma-old-{id}.app"));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| match e.kind() {
        // An app installed by an administrator for a standard account.
        std::io::ErrorKind::PermissionDenied => format!(
            "Botgma cannot replace itself in {} (no write access): update it with `brew upgrade --cask botgma`, or install the new version's .dmg",
            parent.display()
        ),
        _ => format!("cannot write next to the app: {e}"),
    })?;
    let result = (|| {
        // `unpack` keeps every entry inside `work` (no `..`, no absolute path).
        tar::Archive::new(flate2::read::GzDecoder::new(archive))
            .unpack(&work)
            .map_err(|e| format!("bad update archive: {e}"))?;
        let new = std::fs::read_dir(&work)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|e| e == "app") && p.join("Contents/MacOS").is_dir())
            .ok_or("the update archive has no app")?;
        if bundle_version(&new).as_deref() != Some(version) {
            return Err(format!("the update archive is not version {version}: not installed"));
        }
        std::fs::rename(bundle, &old).map_err(|e| format!("cannot replace the app: {e}"))?;
        if let Err(e) = std::fs::rename(&new, bundle) {
            let _ = std::fs::rename(&old, bundle);
            return Err(format!("cannot replace the app: {e}"));
        }
        let _ = std::fs::remove_dir_all(&old);
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// Starts the new bundle and quits this process; returns only if it could not be started.
pub fn relaunch(bundle: &Path) -> Result<std::convert::Infallible, String> {
    std::process::Command::new("/usr/bin/open")
        .arg("-n")
        .arg(bundle)
        .spawn()
        .map_err(|e| e.to_string())?;
    std::process::exit(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Made with the Tauri CLI releases are signed with (`signer generate`, then
    // `signer sign` of a file holding DATA): an independent check of `verify`.
    const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDM4N0IwNTVGQzYxQkM5RDgKUldUWXlSdkdYd1Y3T09UMTV0cFpYVjQxamlYN3M2MkRxdThuRjBabExSVlNyZ1NqaFBjMVdRZzQK";
    const SIG: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUWXlSdkdYd1Y3T1BMcjMzM0kyRzYxV0J3RS9wdG1oQmxxT1hjZUo1cGYvYm85NkJhS2QrV0ZURW9QdDBmQVZFRUNIMk5mOGNsMDJYSkZyejlaYU50U3hQUkUxM2hpc3dnPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk2MDYyMTYwCWZpbGU6ZGF0YS50eHQKditQSG5zOVk2Z3JObEJvMEVRRkM3SGlyMjd4djFBM3Q3WjlYdjFuVGU3SzdsVWoreFNsVHRCMVBkYm1IYmpGUmlBbkJPWnhrQlB5YlUvbWhhcC8zQ0E9PQo=";
    const DATA: &[u8] = b"Botgma update archive";

    #[test]
    fn only_signed_archives_pass() {
        assert_eq!(verify(DATA, SIG, KEY), Ok(()));
        assert!(verify(b"Botgma update archivE", SIG, KEY).is_err(), "changed data");
        assert!(verify(DATA, SIG, PUBLIC_KEY).is_err(), "another key");
        assert!(verify(DATA, "not base64!", KEY).is_err());
        // The release key reads.
        let text = String::from_utf8(STANDARD.decode(PUBLIC_KEY).unwrap()).unwrap();
        assert!(minisign_verify::PublicKey::decode(&text).is_ok());
    }

    #[test]
    fn only_a_real_bundle_is_replaced() {
        let dir = std::env::temp_dir().join(format!("botgma-bundle-of-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let app = dir.join("Botgma.app");
        std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        assert_eq!(bundle_of(&app.join("Contents/MacOS/botgma-app")), None, "no Info.plist");
        std::fs::write(app.join("Contents/Info.plist"), "<plist/>").unwrap();
        assert_eq!(bundle_of(&app.join("Contents/MacOS/botgma-app")), Some(app.clone()));
        // A checkout in a folder named like an app: target/release/botgma-app.
        let checkout = dir.join("tools.app");
        std::fs::create_dir_all(checkout.join("target/release")).unwrap();
        assert_eq!(bundle_of(&checkout.join("target/release/botgma-app")), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn newer_versions_only() {
        assert!(is_newer("0.4.0", "0.3.9") && is_newer("1.0.0", "0.10.0") && is_newer("0.3.10", "0.3.9"));
        assert!(!is_newer("0.3.0", "0.3.0") && !is_newer("0.2.9", "0.3.0") && !is_newer("next", "0.3.0"));
        let manifest = r#"{"version": "0.5.0", "notes": "- A fix.", "platforms": {
            "darwin-aarch64": {"url": "https://x/Botgma_darwin-aarch64.app.tar.gz", "signature": "S"}}}"#;
        let mac = newer_in(manifest, "0.4.2", "darwin-aarch64").unwrap().unwrap();
        assert_eq!(mac.version, "0.5.0");
        assert_eq!(mac.notes, "- A fix.");
        assert_eq!(mac.archive, Some(("https://x/Botgma_darwin-aarch64.app.tar.gz".into(), "S".into())));
        // Linux: the version is known, the update is the package on the release page.
        assert_eq!(newer_in(manifest, "0.4.2", "linux-x86_64").unwrap().unwrap().archive, None);
        assert_eq!(newer_in(manifest, "0.5.0", "darwin-aarch64").unwrap(), None);
        assert!(newer_in("{}", "0.5.0", "darwin-aarch64").is_err());
    }

    /// A .app.tar.gz holding `name`.app of `version` (its Info.plist, as scripts/bundle-macos.sh
    /// writes it) with `Contents/MacOS/botgma-app` = `exe`.
    fn archive(name: &str, version: &str, exe: &[u8]) -> Vec<u8> {
        let gz = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
        let mut tar = tar::Builder::new(gz);
        let plist = format!("<plist version=\"1.0\">\n<dict>\n  <key>CFBundleShortVersionString</key><string>{version}</string>\n</dict>\n</plist>\n");
        for (path, data, mode) in [("Contents/Info.plist", plist.as_bytes(), 0o644), ("Contents/MacOS/botgma-app", exe, 0o755)] {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(mode);
            header.set_cksum();
            tar.append_data(&mut header, format!("{name}.app/{path}"), data).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn the_bundle_is_swapped_or_kept() {
        let dir = std::env::temp_dir().join(format!("botgma-updater-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bundle = dir.join("Botgma.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        std::fs::write(bundle.join("Contents/MacOS/botgma-app"), b"old").unwrap();

        replace_bundle(&bundle, &archive("Botgma", "0.5.0", b"new"), "0.5.0").unwrap();
        assert_eq!(std::fs::read(bundle.join("Contents/MacOS/botgma-app")).unwrap(), b"new");
        // Nothing left next to the app.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);

        // A broken archive leaves the app as it was.
        assert!(replace_bundle(&bundle, b"not an archive", "0.5.0").is_err());
        assert!(replace_bundle(&bundle, &archive_without_app(), "0.5.0").is_err());
        // An older app offered as a newer version.
        let older = replace_bundle(&bundle, &archive("Botgma", "0.4.0", b"older"), "0.6.0");
        assert!(older.is_err_and(|e| e.contains("not version 0.6.0")));
        assert_eq!(std::fs::read(bundle.join("Contents/MacOS/botgma-app")).unwrap(), b"new");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    fn archive_without_app() -> Vec<u8> {
        let gz = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
        let mut tar = tar::Builder::new(gz);
        let mut header = tar::Header::new_gnu();
        header.set_size(1);
        header.set_cksum();
        tar.append_data(&mut header, "readme.txt", &b"x"[..]).unwrap();
        tar.into_inner().unwrap().finish().unwrap()
    }
}
