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

/// The command Claude Code runs for the hook: the absolute path of this binary, as found on
/// the PATH (`/opt/homebrew/bin/botgma`, `~/.cargo/bin/botgma`: stable across upgrades, unlike
/// the versioned folder they link to), else as started (the app bundle). Claude Code may run
/// hooks with a shorter PATH than the terminal's: never a bare `botgma`.
fn hook_command() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let real = exe.canonicalize().unwrap_or_else(|_| exe.clone());
    let on_path = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .map(|d| d.join("botgma"))
        .find(|c| c.is_absolute() && c.is_file() && c.canonicalize().is_ok_and(|r| r == real));
    let path = on_path.unwrap_or(exe);
    Ok(format!("'{}' hook", path.display().to_string().replace('\'', r"'\''")))
}

/// Adds the PostToolUse hook that runs `botgma hook` after the agent's Edit and Write calls
/// to Claude Code's user settings (`settings`, default ~/.claude/settings.json), keeping
/// everything else in the file. Does nothing when a `botgma hook` entry is already there.
pub fn install_hook(settings: Option<PathBuf>) -> Result<String, String> {
    let path = match settings {
        Some(p) => p,
        None => PathBuf::from(std::env::var_os("HOME").ok_or("HOME is not set")?).join(".claude/settings.json"),
    };
    add_hook(&path, &hook_command()?)
}

fn add_hook(path: &Path, command: &str) -> Result<String, String> {
    let mut settings: serde_json::Value = match std::fs::read_to_string(path) {
        Ok(text) if !text.trim().is_empty() => serde_json::from_str(&text)
            .map_err(|e| format!("{} is not valid JSON ({e}): left as is", path.display()))?,
        _ => serde_json::json!({}),
    };
    let Some(root) = settings.as_object_mut() else {
        return Err(format!("{} is not a JSON object: left as is", path.display()));
    };
    let hooks = root.entry("hooks").or_insert_with(|| serde_json::json!({}));
    let Some(post) = hooks.as_object_mut().map(|h| h.entry("PostToolUse").or_insert_with(|| serde_json::json!([]))) else {
        return Err(format!("`hooks` in {} is not an object: left as is", path.display()));
    };
    let Some(list) = post.as_array_mut() else {
        return Err(format!("`hooks.PostToolUse` in {} is not a list: left as is", path.display()));
    };
    // An entry from an earlier install is updated in place (the binary may have moved).
    let ours = |c: &str| c.contains("botgma") && c.trim_end().ends_with(" hook");
    let mut found = false;
    let mut changed = false;
    for h in list.iter_mut().filter_map(|m| m.get_mut("hooks").and_then(serde_json::Value::as_array_mut)).flatten() {
        let Some(c) = h.get("command").and_then(serde_json::Value::as_str) else { continue };
        if ours(c) {
            found = true;
            if c != command {
                h["command"] = serde_json::json!(command);
                changed = true;
            }
        }
    }
    if found && !changed {
        return Ok(format!("Claude Code hook: already in {}", path.display()));
    }
    if !found {
        list.push(serde_json::json!({"matcher": "Edit|MultiEdit|Write", "hooks": [{"type": "command", "command": command, "timeout": 10}]}));
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut text = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    text.push('\n');
    // Written whole then renamed: Claude Code never reads half a file.
    botgma_core::store::write_atomic(path, text.as_bytes())?;
    Ok(format!(
        "Claude Code hook: {} {} (after each edit of UI code, the agent updates the maquette)",
        if found { "updated in" } else { "added to" },
        path.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hook_joins_existing_settings_once() {
        let dir = std::env::temp_dir().join(format!("botgma-hook-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("settings.json");
        // A file without hooks keeps its other settings.
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, r#"{"model": "opus", "hooks": {"PostToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "lint"}]}]}}"#).unwrap();
        assert!(add_hook(&path, "botgma hook").unwrap().contains("added"));
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["model"], "opus");
        assert_eq!(v["hooks"]["PostToolUse"][0]["hooks"][0]["command"], "lint");
        assert_eq!(v["hooks"]["PostToolUse"][1]["matcher"], "Edit|MultiEdit|Write");
        assert_eq!(v["hooks"]["PostToolUse"][1]["hooks"][0]["command"], "botgma hook");
        // Twice: once.
        assert!(add_hook(&path, "botgma hook").unwrap().contains("already"));
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["hooks"]["PostToolUse"].as_array().unwrap().len(), 2);
        // The binary moved: the entry follows it.
        assert!(add_hook(&path, "'/opt/homebrew/bin/botgma' hook").unwrap().contains("updated"));
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["hooks"]["PostToolUse"].as_array().unwrap().len(), 2);
        assert_eq!(v["hooks"]["PostToolUse"][1]["hooks"][0]["command"], "'/opt/homebrew/bin/botgma' hook");
        assert_eq!(v["hooks"]["PostToolUse"][0]["hooks"][0]["command"], "lint");
        // A file that is not JSON is never overwritten.
        std::fs::write(&path, "{ oops").unwrap();
        assert!(add_hook(&path, "botgma hook").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ oops");
        // No file yet.
        let fresh = dir.join("new/settings.json");
        add_hook(&fresh, "botgma hook").unwrap();
        assert!(std::fs::read_to_string(&fresh).unwrap().contains("botgma hook"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
