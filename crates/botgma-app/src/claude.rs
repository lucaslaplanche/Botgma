//! "Connect Claude": registers the Botgma MCP server in Claude Code and installs the skills,
//! like `scripts/install.sh --copy` does for a source install.

use std::path::{Path, PathBuf};
use std::process::Command;

const SKILLS: &[(&str, &str)] = &[
    ("botgma", include_str!("../../../skills/botgma/SKILL.md")),
    (
        "botgma-design-system",
        include_str!("../../../skills/botgma-design-system/SKILL.md"),
    ),
    (
        "botgma-figma",
        include_str!("../../../skills/botgma-figma/SKILL.md"),
    ),
    (
        "botgma-handoff",
        include_str!("../../../skills/botgma-handoff/SKILL.md"),
    ),
];

/// Returns a summary for the user.
pub fn connect() -> Result<String, String> {
    let cli = cli_binary()?;
    let claude = find_claude().ok_or(
        "Claude Code est introuvable (commande `claude`). Installe-le, puis relance « Connecter Claude ».",
    )?;
    // Replace any previous registration so Claude starts the binary shipped with this app.
    let _ = claude_command(&claude)
        .args(["mcp", "remove", "--scope", "user", "botgma"])
        .output();
    let out = claude_command(&claude)
        .args(["mcp", "add", "--scope", "user", "botgma", "--"])
        .arg(&cli)
        .arg("mcp")
        .output()
        .map_err(|e| format!("impossible de lancer {}: {e}", claude.display()))?;
    if !out.status.success() {
        return Err(format!(
            "`claude mcp add` a échoué : {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let skills = install_skills()?;
    Ok(format!(
        "Serveur MCP « botgma » enregistré dans Claude Code :\n{} mcp\n\nSkills installées dans {} : {}.\n\nRedémarre Claude Code pour qu'il les prenne en compte.",
        cli.display(),
        skills.display(),
        SKILLS
            .iter()
            .map(|(n, _)| *n)
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

/// The `botgma` CLI shipped next to the app executable (sidecar in the .app bundle, or
/// `target/<profile>/botgma` in development).
fn cli_binary() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let cli = exe.with_file_name(if cfg!(windows) {
        "botgma.exe"
    } else {
        "botgma"
    });
    if cli.exists() {
        Ok(cli)
    } else {
        Err(format!(
            "le binaire botgma est introuvable ({}). En développement : cargo build -p botgma.",
            cli.display()
        ))
    }
}

/// Apps opened from the Finder get a minimal PATH: look in the usual install folders too.
fn search_path() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    dirs.extend([
        home.join(".local/bin"),
        home.join(".claude/local"),
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ]);
    dirs
}

fn find_claude() -> Option<PathBuf> {
    search_path()
        .into_iter()
        .map(|d| d.join("claude"))
        .find(|p| p.is_file())
}

fn claude_command(claude: &Path) -> Command {
    let mut cmd = Command::new(claude);
    // An npm-installed `claude` needs `node` on the PATH.
    if let Ok(path) = std::env::join_paths(search_path()) {
        cmd.env("PATH", path);
    }
    cmd
}

/// Copies the skills into ~/.claude/skills (a link left by a source install is replaced).
fn install_skills() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
    let root = PathBuf::from(home).join(".claude/skills");
    for (name, content) in SKILLS {
        let dir = root.join(name);
        if dir.is_symlink() {
            std::fs::remove_file(&dir).map_err(|e| e.to_string())?;
        }
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("SKILL.md"), content).map_err(|e| e.to_string())?;
    }
    Ok(root)
}
