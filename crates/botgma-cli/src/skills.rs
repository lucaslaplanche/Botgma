//! Botgma skills for Claude Code (SKILL.md files): shipped as a folder next to the binary and
//! installed into ~/.claude/skills when the user asks Claude for them (`skills` MCP tool).

use std::path::{Path, PathBuf};

/// The skills folder: `BOTGMA_SKILLS`, the app bundle (Botgma.app/Contents/Resources/skills,
/// or /usr/lib/Botgma/skills on Linux), a Homebrew-style share folder, or the source checkout
/// this binary was built from.
pub fn dir() -> Option<PathBuf> {
    if let Some(d) = botgma_core::env_var("SKILLS") {
        return Some(PathBuf::from(d));
    }
    let exe = std::env::current_exe().ok()?;
    let exe = exe.canonicalize().unwrap_or(exe);
    let bin = exe.parent()?;
    [
        bin.join("../Resources/skills"),
        // The Linux package keeps them in /usr/lib/Botgma (scripts/build-installers.sh).
        bin.join("../lib/Botgma/skills"),
        bin.join("../share/botgma/skills"),
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../skills")),
    ]
    .into_iter()
    .find(|d| d.join("botgma/SKILL.md").is_file())
    .map(|d| d.canonicalize().unwrap_or(d))
}

/// (name, first line of the description) of each skill.
pub fn list(dir: &Path) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let text = std::fs::read_to_string(e.path().join("SKILL.md")).ok()?;
            let desc = text
                .lines()
                .find_map(|l| l.strip_prefix("description:"))
                .unwrap_or("")
                .trim()
                .to_string();
            Some((e.file_name().to_string_lossy().into_owned(), desc))
        })
        .collect();
    out.sort();
    out
}

/// Copies every skill into `target` (default ~/.claude/skills). A skill linked there by a
/// source install (`scripts/install.sh`) is left as is. Returns one line per skill.
pub fn install(dir: &Path, target: Option<PathBuf>) -> Result<Vec<String>, String> {
    let target = match target {
        Some(t) => t,
        None => {
            PathBuf::from(std::env::var_os("HOME").ok_or("HOME is not set")?).join(".claude/skills")
        }
    };
    let mut lines = vec![];
    for (name, _) in list(dir) {
        let dest = target.join(&name);
        if dest.is_symlink() {
            lines.push(format!(
                "{name}: linked to {}, left as is",
                std::fs::read_link(&dest)
                    .map(|p| p.display().to_string())
                    .unwrap_or_default()
            ));
            continue;
        }
        std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
        for file in std::fs::read_dir(dir.join(&name))
            .map_err(|e| e.to_string())?
            .flatten()
        {
            if file.path().is_file() {
                std::fs::copy(file.path(), dest.join(file.file_name()))
                    .map_err(|e| e.to_string())?;
            }
        }
        lines.push(format!("{name}: installed in {}", dest.display()));
    }
    Ok(lines)
}
