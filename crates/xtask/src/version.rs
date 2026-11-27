//! One version, kept in sync and checked (docs/versioning.md). It lives only in the root
//! Cargo.toml (`[workspace.package]`); the crates inherit it, Tauri reads it from botgma-app,
//! Cargo.lock records it for each workspace crate, and CHANGELOG.md has a section per version.

use std::fs;
use std::path::{Path, PathBuf};

const REPO_URL: &str = "https://github.com/lucaslaplanche/Botgma";
/// The section of a release whose pull requests changed nothing users or agents can notice.
const MAINTENANCE: &str = "### Changed\n\n- Maintenance: internal changes only.";

/// The files of a repository (the real one, or a copy in tests).
pub struct Repo {
    root: PathBuf,
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// MAJOR.MINOR.PATCH, stable only: a release updates every installed app, so no pre-releases.
pub fn parse(version: &str) -> Result<(u64, u64, u64), String> {
    let bad = || format!("'{version}' is not a stable SemVer version (MAJOR.MINOR.PATCH)");
    let parts: Vec<&str> = version.split('.').collect();
    let [a, b, c] = parts.as_slice() else { return Err(bad()) };
    let num = |s: &str| -> Result<u64, String> {
        let digits = !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if !digits || (s.len() > 1 && s.starts_with('0')) {
            return Err(bad());
        }
        s.parse().map_err(|_| bad())
    };
    Ok((num(a)?, num(b)?, num(c)?))
}

/// Byte range of the `version = "…"` value of `[workspace.package]` in Cargo.toml.
fn workspace_version(cargo: &str) -> Option<(usize, usize)> {
    let start = cargo.find("[workspace.package]")?;
    let mut offset = start;
    for (i, line) in cargo[start..].split_inclusive('\n').enumerate() {
        if i > 0 && line.starts_with('[') {
            return None;
        }
        if let Some(rest) = line.strip_prefix("version = \"") {
            let value = offset + "version = \"".len();
            return Some((value, value + rest.find('"')?));
        }
        offset += line.len();
    }
    None
}

/// Byte range of the version of the workspace crate `name` in Cargo.lock.
fn lock_version(lock: &str, name: &str) -> Option<(usize, usize)> {
    let entry = format!("name = \"{name}\"\nversion = \"");
    let at = lock.match_indices(&entry).map(|(i, _)| i).find(|&i| i == 0 || lock[..i].ends_with('\n'))?;
    let value = at + entry.len();
    Some((value, value + lock[value..].find('"')?))
}

fn replace(text: &str, (start, end): (usize, usize), with: &str) -> String {
    format!("{}{with}{}", &text[..start], &text[end..])
}

/// A link definition at the bottom of the changelog: `[0.2.0]: https://…`.
fn is_link(line: &str) -> bool {
    line.starts_with('[') && line.contains("]: ")
}

/// Byte range of the body of `## [version] …`: up to the next `## ` heading or the links.
fn section_range(text: &str, version: &str) -> Option<(usize, usize)> {
    let heading = format!("## [{version}]");
    let mut offset = 0;
    let mut body: Option<usize> = None;
    for line in text.split_inclusive('\n') {
        match body {
            None if line.starts_with(&heading) => body = Some(offset + line.len()),
            Some(start) if line.starts_with("## ") || is_link(line) => return Some((start, offset)),
            _ => {}
        }
        offset += line.len();
    }
    body.map(|start| (start, text.len()))
}

/// The body of a version's section, trimmed ("" when empty), or None without the section.
pub fn section<'a>(text: &'a str, version: &str) -> Option<&'a str> {
    section_range(text, version).map(|(a, b)| text[a..b].trim())
}

/// The level the Unreleased lines call for (docs/versioning.md): a removal breaks (MAJOR, or
/// MINOR before 1.0.0), a new or deprecated feature is MINOR, anything else PATCH.
pub fn auto_level(unreleased: &str, major: u64) -> &'static str {
    // The group is the heading's first word: `### Added (MCP)` is Added.
    let groups: Vec<&str> = unreleased.lines().filter_map(|l| l.strip_prefix("### ")?.split_whitespace().next()).collect();
    if groups.contains(&"Removed") {
        if major >= 1 { "major" } else { "minor" }
    } else if groups.iter().any(|g| ["Added", "Deprecated"].contains(g)) {
        "minor"
    } else {
        "patch"
    }
}

/// The changelog once `new` is released: the Unreleased lines move into a dated section, and
/// the comparison links follow.
fn released_changelog(text: &str, current: &str, new: &str, date: &str, notes: &str) -> Result<String, String> {
    let (start, end) = section_range(text, "Unreleased").ok_or("CHANGELOG.md needs an `## [Unreleased]` section")?;
    let text = replace(text, (start, end), &format!("\n## [{new}] - {date}\n\n{notes}\n\n"));
    let links = format!("[Unreleased]: {REPO_URL}/compare/v{new}...HEAD\n[{new}]: {REPO_URL}/compare/v{current}...v{new}");
    let mut out = String::with_capacity(text.len() + links.len());
    let mut done = false;
    for line in text.split_inclusive('\n') {
        if !done && line.starts_with("[Unreleased]: ") {
            out += &links;
            out += if line.ends_with('\n') { "\n" } else { "" };
            done = true;
        } else {
            out += line;
        }
    }
    Ok(out)
}

impl Repo {
    pub fn at(root: PathBuf) -> Repo {
        Repo { root }
    }

    fn path(&self, file: &str) -> PathBuf {
        self.root.join(file)
    }

    pub fn version(&self) -> Result<String, String> {
        let cargo = read(&self.path("Cargo.toml"))?;
        let (a, b) = workspace_version(&cargo).ok_or("no version in [workspace.package] of Cargo.toml")?;
        Ok(cargo[a..b].to_string())
    }

    /// The workspace members' directories and crate names.
    fn members(&self) -> Result<Vec<(PathBuf, String)>, String> {
        let cargo = read(&self.path("Cargo.toml"))?;
        let list = cargo
            .split_once("members = [")
            .and_then(|(_, rest)| rest.split_once(']'))
            .map(|(list, _)| list)
            .ok_or("no workspace members in Cargo.toml")?;
        list.split(',')
            .map(|m| m.trim().trim_matches('"'))
            .filter(|m| !m.is_empty())
            .map(|m| {
                let dir = self.path(m);
                let manifest = read(&dir.join("Cargo.toml"))?;
                let name = manifest
                    .lines()
                    .find_map(|l| l.strip_prefix("name = \""))
                    .and_then(|r| r.split('"').next())
                    .ok_or_else(|| format!("{m}/Cargo.toml has no name"))?;
                Ok((dir, name.to_string()))
            })
            .collect()
    }

    pub fn check(&self) -> Result<String, String> {
        let version = self.version()?;
        parse(&version)?;
        let mut errors = vec![];
        let lock = read(&self.path("Cargo.lock"))?;
        for (dir, name) in self.members()? {
            let manifest = read(&dir.join("Cargo.toml"))?;
            if !manifest.lines().any(|l| l == "version.workspace = true") {
                errors.push(format!("{name}/Cargo.toml must use `version.workspace = true`"));
            }
            let locked = lock_version(&lock, &name).map(|(a, b)| &lock[a..b]);
            if locked != Some(version.as_str()) {
                errors.push(format!(
                    "Cargo.lock has {name} {}, not {version}: run `cargo update --workspace`",
                    locked.unwrap_or("(missing)")
                ));
            }
        }
        let tauri = read(&self.path("crates/botgma-app/tauri.conf.json"))?;
        if tauri.lines().any(|l| l.trim_start().starts_with("\"version\"")) {
            errors.push("tauri.conf.json must not set \"version\": Tauri reads it from Cargo.toml".into());
        }
        let changelog = read(&self.path("CHANGELOG.md"))?;
        if !changelog.lines().any(|l| l == "## [Unreleased]") {
            errors.push("CHANGELOG.md needs an `## [Unreleased]` section".into());
        }
        let heading = format!("## [{version}] - ");
        let dated = changelog.lines().any(|l| {
            l.strip_prefix(&heading).is_some_and(|d| {
                d.len() == 10 && d.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() })
            })
        });
        if !dated {
            errors.push(format!("CHANGELOG.md needs a `## [{version}] - YYYY-MM-DD` section"));
        } else if section(&changelog, &version).is_some_and(str::is_empty) {
            errors.push(format!("CHANGELOG.md section {version} is empty"));
        }
        if !changelog.lines().any(|l| l.starts_with(&format!("[{version}]: "))) {
            errors.push(format!("CHANGELOG.md needs the link `[{version}]: …` at the bottom"));
        }
        if !errors.is_empty() {
            return Err(format!("version rules not met:\n  {}", errors.join("\n  ")));
        }
        Ok(format!("version {version}: Cargo.toml, crates, Cargo.lock and CHANGELOG.md agree"))
    }

    /// The new version (major, minor, patch, auto: from the Unreleased lines, or X.Y.Z) in
    /// Cargo.toml, Cargo.lock (the workspace crates only: no cargo, no registry) and
    /// CHANGELOG.md (dated `date`), then checked.
    pub fn bump(&self, level: &str, date: &str) -> Result<String, String> {
        let current = self.version()?;
        let (major, minor, patch) = parse(&current)?;
        let changelog = read(&self.path("CHANGELOG.md"))?;
        let mut notes = section(&changelog, "Unreleased").unwrap_or("").to_string();
        let level = if level == "auto" {
            if notes.is_empty() {
                notes = MAINTENANCE.into();
            }
            auto_level(&notes, major)
        } else {
            level
        };
        let new = match level {
            "major" => format!("{}.0.0", major + 1),
            "minor" => format!("{major}.{}.0", minor + 1),
            "patch" => format!("{major}.{minor}.{}", patch + 1),
            exact => exact.to_string(),
        };
        if parse(&new)? <= (major, minor, patch) {
            return Err(format!("{new} is not above the current version {current}"));
        }
        if notes.is_empty() {
            return Err("the `## [Unreleased]` section of CHANGELOG.md is empty: list the changes first".into());
        }
        write(&self.path("CHANGELOG.md"), &released_changelog(&changelog, &current, &new, date, &notes)?)?;
        let cargo = read(&self.path("Cargo.toml"))?;
        let range = workspace_version(&cargo).ok_or("no version in [workspace.package] of Cargo.toml")?;
        write(&self.path("Cargo.toml"), &replace(&cargo, range, &new))?;
        let mut lock = read(&self.path("Cargo.lock"))?;
        for (_, name) in self.members()? {
            if let Some(range) = lock_version(&lock, &name) {
                lock = replace(&lock, range, &new);
            }
        }
        write(&self.path("Cargo.lock"), &lock)?;
        let checked = self.check()?;
        Ok(format!("{checked}\n{current} → {new}"))
    }

    pub fn notes(&self, version: &str) -> Result<String, String> {
        let changelog = read(&self.path("CHANGELOG.md"))?;
        match section(&changelog, version) {
            Some(notes) if !notes.is_empty() => Ok(notes.to_string()),
            _ => Err(format!("no CHANGELOG.md section for {version}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANGELOG: &str = "# Changelog\n\nIntro.\n\n## [Unreleased]\n\n### Fixed\n\n- A fix.\n\n## [0.2.0] - 2026-11-27\n\n### Added\n\n- Things.\n\n[Unreleased]: https://github.com/lucaslaplanche/Botgma/compare/v0.2.0...HEAD\n[0.2.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.1.0...v0.2.0\n";

    /// A repository with two crates at 0.2.0.
    fn repo(name: &str, changelog: &str) -> Repo {
        let root = std::env::temp_dir().join(format!("xtask-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (dir, crate_name) in [("crates/a", "alpha"), ("crates/botgma-app", "app")] {
            fs::create_dir_all(root.join(dir)).unwrap();
            fs::write(root.join(dir).join("Cargo.toml"), format!("[package]\nname = \"{crate_name}\"\nversion.workspace = true\n")).unwrap();
        }
        fs::write(root.join("crates/botgma-app/tauri.conf.json"), "{\n  \"productName\": \"Botgma\"\n}\n").unwrap();
        fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/a\", \"crates/botgma-app\"]\n\n[workspace.package]\nversion = \"0.2.0\"\nedition = \"2024\"\n\n[workspace.dependencies]\nserde = { version = \"1\" }\n",
        )
        .unwrap();
        fs::write(
            root.join("Cargo.lock"),
            "[[package]]\nname = \"alpha\"\nversion = \"0.2.0\"\n\n[[package]]\nname = \"serde\"\nversion = \"0.2.0\"\nsource = \"registry\"\n\n[[package]]\nname = \"app\"\nversion = \"0.2.0\"\n",
        )
        .unwrap();
        fs::write(root.join("CHANGELOG.md"), changelog).unwrap();
        Repo::at(root)
    }

    #[test]
    fn semver_and_levels() {
        assert_eq!(parse("1.20.3"), Ok((1, 20, 3)));
        for bad in ["1.2", "1.2.3-beta", "01.2.3", "1..3", "a.b.c"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert_eq!(auto_level("", 0), "patch");
        assert_eq!(auto_level("### Fixed\n\n- x", 0), "patch");
        assert_eq!(auto_level("### Added\n\n- x\n### Fixed", 0), "minor");
        assert_eq!(auto_level("### Removed\n\n- x", 0), "minor");
        assert_eq!(auto_level("### Removed\n\n- x", 1), "major");
        assert_eq!(auto_level("### Added (MCP)\n\n- x", 0), "minor");
    }

    #[test]
    fn sections() {
        assert_eq!(section(CHANGELOG, "Unreleased"), Some("### Fixed\n\n- A fix."));
        assert_eq!(section(CHANGELOG, "0.2.0"), Some("### Added\n\n- Things."));
        assert_eq!(section(CHANGELOG, "9.9.9"), None);
    }

    #[test]
    fn bump_moves_the_unreleased_lines_and_only_the_workspace_versions() {
        let repo = repo("bump", CHANGELOG);
        assert!(repo.check().is_ok());
        let out = repo.bump("auto", "2026-12-01").unwrap();
        assert!(out.ends_with("0.2.0 → 0.2.1"), "{out}");
        let changelog = fs::read_to_string(repo.path("CHANGELOG.md")).unwrap();
        assert!(changelog.contains("## [Unreleased]\n\n## [0.2.1] - 2026-12-01\n\n### Fixed\n\n- A fix.\n\n## [0.2.0]"), "{changelog}");
        assert!(changelog.contains("[Unreleased]: https://github.com/lucaslaplanche/Botgma/compare/v0.2.1...HEAD\n[0.2.1]: https://github.com/lucaslaplanche/Botgma/compare/v0.2.0...v0.2.1\n[0.2.0]"));
        let lock = fs::read_to_string(repo.path("Cargo.lock")).unwrap();
        assert_eq!(lock.matches("version = \"0.2.1\"").count(), 2, "{lock}");
        assert!(lock.contains("name = \"serde\"\nversion = \"0.2.0\""), "a registry crate keeps its version");
        assert_eq!(repo.version().unwrap(), "0.2.1");
        assert!(fs::read_to_string(repo.path("Cargo.toml")).unwrap().contains("serde = { version = \"1\" }"));
        assert_eq!(repo.notes("0.2.1").unwrap(), "### Fixed\n\n- A fix.");
        assert!(repo.bump("0.2.1", "2026-12-01").unwrap_err().contains("not above"));
        let _ = fs::remove_dir_all(&repo.root);
    }

    #[test]
    fn auto_bump_without_lines_is_a_maintenance_patch() {
        let repo = repo("maintenance", &CHANGELOG.replace("### Fixed\n\n- A fix.\n\n", ""));
        assert!(repo.bump("patch", "2026-12-01").unwrap_err().contains("is empty"));
        repo.bump("auto", "2026-12-01").unwrap();
        assert_eq!(repo.notes("0.2.1").unwrap(), MAINTENANCE);
        let _ = fs::remove_dir_all(&repo.root);
    }

    #[test]
    fn check_reports_each_broken_rule() {
        let repo = repo("check", &CHANGELOG.replace("## [0.2.0] - 2026-11-27", "## [0.2.0]"));
        fs::write(repo.path("crates/botgma-app/tauri.conf.json"), "{\n  \"version\": \"1.0.0\"\n}\n").unwrap();
        let lock = fs::read_to_string(repo.path("Cargo.lock")).unwrap().replacen("0.2.0", "0.1.0", 1);
        fs::write(repo.path("Cargo.lock"), lock).unwrap();
        let err = repo.check().unwrap_err();
        assert!(err.contains("Cargo.lock has alpha 0.1.0, not 0.2.0"), "{err}");
        assert!(err.contains("tauri.conf.json must not set"), "{err}");
        assert!(err.contains("`## [0.2.0] - YYYY-MM-DD`"), "{err}");
        let _ = fs::remove_dir_all(&repo.root);
    }

    /// The real repository follows the rules (`mise run test` relies on it).
    #[test]
    fn this_repository_follows_the_rules() {
        Repo::at(crate::root()).check().unwrap();
    }
}
