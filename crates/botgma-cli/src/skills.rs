//! Botgma's skills (`skills/*/SKILL.md`): built into the binary, so every MCP client gets the
//! workflows that match its tools, with nothing to install. The server instructions list them
//! (`index`), the `skills` MCP tool reads them (action=read) and the MCP prompts serve them as
//! commands; action=install adds pointers to them in ~/.claude/skills for Claude Code.

use std::path::{Path, PathBuf};

pub struct Skill {
    /// The folder name in `skills/` (`botgma-annotations`).
    pub name: &'static str,
    /// Its MCP prompt name: Claude Code shows it as `/botgma:annotations`.
    pub prompt: &'static str,
    /// The tasks it is for, as the server instructions list them.
    pub when: &'static str,
    /// The whole SKILL.md, front matter included.
    text: &'static str,
}

macro_rules! skills {
    ($(($name:literal, $prompt:literal, $when:literal)),* $(,)?) => {
        &[$(Skill {
            name: $name,
            prompt: $prompt,
            when: $when,
            text: include_str!(concat!("../../../skills/", $name, "/SKILL.md")),
        }),*]
    };
}

/// Every skill of `skills/` (a test checks that none is missing).
pub const ALL: &[Skill] = skills!(
    ("botgma", "design", "design or change screens, tidy a maquette"),
    ("botgma-annotations", "annotations", "fix the user's annotations"),
    ("botgma-design-system", "design-system", "variables, components, spacing and radius rules, dark mode, polish the look, tokens"),
    ("botgma-directions", "directions", "graphic directions, a style or a look"),
    ("botgma-figma", "figma", "import a Figma link or .fig file into Botgma"),
    ("botgma-from-code", "from-code", "mockups of an existing app from its code"),
    ("botgma-handoff", "handoff", "code a screen or component, Tailwind"),
);

impl Skill {
    /// The `description:` line of the front matter.
    pub fn description(&self) -> &'static str {
        self.parts()
            .0
            .lines()
            .find_map(|l| l.strip_prefix("description:"))
            .unwrap_or("")
            .trim()
    }

    /// The instructions, without the front matter.
    pub fn body(&self) -> &'static str {
        self.parts().1
    }

    /// (front matter, body).
    fn parts(&self) -> (&'static str, &'static str) {
        match self.text.strip_prefix("---\n").and_then(|rest| rest.split_once("\n---\n")) {
            Some((front, body)) => (front, body.trim()),
            None => ("", self.text.trim()),
        }
    }
}

/// A skill by its name or its prompt name, case ignored.
pub fn find(name: &str) -> Option<&'static Skill> {
    let name = name.trim();
    ALL.iter()
        .find(|s| s.name.eq_ignore_ascii_case(name) || s.prompt.eq_ignore_ascii_case(name))
}

/// The task → skill list of the server instructions; `read` says how to read one there.
pub fn index(read: &str) -> String {
    let lines: Vec<String> = ALL.iter().map(|k| format!("- {}: `{}`", k.when, k.name)).collect();
    format!("Skills: before one of these tasks, read its workflow once with {read}:\n{}", lines.join("\n"))
}

/// ~/.claude, Claude Code's user folder.
fn claude_dir() -> Result<PathBuf, String> {
    Ok(PathBuf::from(std::env::var_os("HOME").ok_or("HOME is not set")?).join(".claude"))
}

/// Adds every skill to `target` (default ~/.claude/skills) as a pointer: its front matter, for
/// Claude Code to pick it by itself, and a line that reads the workflow from the server, so an
/// installed skill never lags behind the app. A skill linked there by a source install
/// (`scripts/install.sh`) is left as is. The pointer of a skill Botgma no longer has is
/// removed. Returns one line per skill.
pub fn install(target: Option<PathBuf>) -> Result<Vec<String>, String> {
    let target = match target {
        Some(t) => t,
        None => claude_dir()?.join("skills"),
    };
    let mut lines = vec![];
    for skill in ALL {
        let dest = target.join(skill.name);
        if dest.is_symlink() {
            lines.push(format!(
                "{}: linked to {}, left as is",
                skill.name,
                std::fs::read_link(&dest)
                    .map(|p| p.display().to_string())
                    .unwrap_or_default()
            ));
            continue;
        }
        std::fs::create_dir_all(&dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        botgma_core::store::write_atomic(&dest.join("SKILL.md"), pointer(skill).as_bytes())?;
        lines.push(format!("{}: installed in {}", skill.name, dest.display()));
    }
    for entry in std::fs::read_dir(&target).map_err(|e| format!("{}: {e}", target.display()))?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let stale = name.starts_with("botgma")
            && find(&name).is_none()
            && !path.is_symlink()
            && std::fs::read_to_string(path.join("SKILL.md")).is_ok_and(|t| t.contains(POINTER));
        if stale {
            std::fs::remove_dir_all(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            lines.push(format!("{name}: removed (no longer a Botgma skill)"));
        }
    }
    Ok(lines)
}

/// The sentence every installed pointer holds: how a stale one is told from the user's own skill.
const POINTER: &str = "This workflow comes from the Botgma MCP server";

/// The SKILL.md `install` writes.
fn pointer(skill: &Skill) -> String {
    format!(
        "---\nname: {name}\ndescription: {}\n---\n\n{POINTER}, in the version of the installed app: \
         read it with its `execute` tool, `async () => await botgma.skills({{\"action\": \"read\", \"name\": \"{name}\"}})` \
         (with `botgma mcp --tools`: its `skills` tool with those arguments), and follow what it returns.\n",
        skill.description(),
        name = skill.name,
    )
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

/// A Claude Code hook that runs `botgma hook`.
#[derive(Clone, Copy)]
pub enum Hook {
    /// After the agent's Edit and Write calls: the layers of the maquette to update.
    Edits,
    /// When the agent stops: the user's new notes, which it goes on to fix (only on request).
    Stop,
}

impl Hook {
    fn event(self) -> &'static str {
        match self {
            Hook::Edits => "PostToolUse",
            Hook::Stop => "Stop",
        }
    }

    fn what(self) -> &'static str {
        match self {
            Hook::Edits => "after each edit of UI code, the agent updates the maquette",
            Hook::Stop => "an agent about to stop while you wrote new notes on the maquette of its folder goes on to fix them",
        }
    }
}

/// Adds `hook` to Claude Code's user settings (`settings`, default ~/.claude/settings.json),
/// keeping everything else in the file. Does nothing when its `botgma hook` entry is already
/// there.
pub fn install_hook(hook: Hook, settings: Option<PathBuf>) -> Result<String, String> {
    let path = match settings {
        Some(p) => p,
        None => claude_dir()?.join("settings.json"),
    };
    add_hook(&path, &hook_command()?, hook)
}

fn add_hook(path: &Path, command: &str, hook: Hook) -> Result<String, String> {
    // Only a missing or empty file starts empty: one that cannot be read is never replaced.
    let mut settings: serde_json::Value = match std::fs::read_to_string(path) {
        Ok(text) if !text.trim().is_empty() => serde_json::from_str(&text)
            .map_err(|e| format!("{} is not valid JSON ({e}): left as is", path.display()))?,
        Ok(_) => serde_json::json!({}),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => serde_json::json!({}),
        Err(e) => return Err(format!("cannot read {} ({e}): left as is", path.display())),
    };
    let Some(root) = settings.as_object_mut() else {
        return Err(format!("{} is not a JSON object: left as is", path.display()));
    };
    let hooks = root.entry("hooks").or_insert_with(|| serde_json::json!({}));
    let event = hook.event();
    let Some(entries) = hooks.as_object_mut().map(|h| h.entry(event).or_insert_with(|| serde_json::json!([]))) else {
        return Err(format!("`hooks` in {} is not an object: left as is", path.display()));
    };
    let Some(list) = entries.as_array_mut() else {
        return Err(format!("`hooks.{event}` in {} is not a list: left as is", path.display()));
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
        return Ok(format!("Claude Code {event} hook: already in {}", path.display()));
    }
    if !found {
        let run = serde_json::json!([{"type": "command", "command": command, "timeout": 10}]);
        list.push(match hook {
            Hook::Edits => serde_json::json!({"matcher": "Edit|MultiEdit|Write", "hooks": run}),
            Hook::Stop => serde_json::json!({"hooks": run}),
        });
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut text = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    text.push('\n');
    // Written whole then renamed: Claude Code never reads half a file.
    botgma_core::store::write_atomic(path, text.as_bytes())?;
    Ok(format!(
        "Claude Code {event} hook: {} {} ({})",
        if found { "updated in" } else { "added to" },
        path.display(),
        hook.what()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_skill_folder_is_built_in() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills");
        let mut on_disk: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().join("SKILL.md").is_file())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        on_disk.sort();
        // Only SKILL.md is built in: another file in a skill's folder would be lost.
        for name in &on_disk {
            for file in std::fs::read_dir(dir.join(name)).unwrap().flatten() {
                assert_eq!(file.file_name(), "SKILL.md", "{name}: only SKILL.md is built into the binary");
            }
        }
        let mut built_in: Vec<&str> = ALL.iter().map(|k| k.name).collect();
        built_in.sort();
        assert_eq!(on_disk, built_in, "add the new skill to `ALL`");
    }

    #[test]
    fn skills_split_into_description_and_body() {
        let k = find("botgma-annotations").unwrap();
        assert!(k.description().starts_with("Use when the user asks to do, fix or process the annotations"), "{}", k.description());
        assert!(k.body().starts_with("# Fix the annotations"), "{}", k.body());
        for k in ALL {
            assert!(!k.description().is_empty(), "{} has no description", k.name);
            assert!(k.body().starts_with("# ") && !k.body().contains("\ndescription:"), "{}", k.name);
        }
        // By its name or its prompt name, case ignored.
        assert_eq!(find("Annotations").map(|k| k.name), Some("botgma-annotations"));
        assert_eq!(find("design").map(|k| k.name), Some("botgma"));
        assert!(find("nope").is_none());
        let index = index("`skills` action=read");
        assert!(index.contains("- fix the user's annotations: `botgma-annotations`"), "{index}");
        assert!(index.contains("- graphic directions, a style or a look: `botgma-directions`"), "{index}");
        assert_eq!(find("directions").map(|k| k.name), Some("botgma-directions"));
    }

    #[test]
    fn install_writes_pointers_and_keeps_links() {
        let dir = std::env::temp_dir().join(format!("botgma-skills-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let linked = std::env::temp_dir().join(format!("botgma-skills-src-{}", std::process::id()));
        std::fs::create_dir_all(&linked).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&linked, dir.join("botgma-figma")).unwrap();
        // The pointer of a skill Botgma no longer has goes; a skill of the user's own stays.
        for (name, text) in [("botgma-old", pointer(&ALL[0]).replace("name: botgma\n", "name: botgma-old\n")), ("botgma-mine", "---\nname: botgma-mine\n---\n\nMine.\n".to_string())] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            std::fs::write(dir.join(name).join("SKILL.md"), text).unwrap();
        }
        let lines = install(Some(dir.clone())).unwrap();
        assert_eq!(lines.len(), ALL.len() + 1);
        assert!(lines.contains(&"botgma-old: removed (no longer a Botgma skill)".to_string()), "{lines:?}");
        assert!(!dir.join("botgma-old").exists() && dir.join("botgma-mine/SKILL.md").exists());
        // Claude Code picks it by the source's front matter, then reads the text from the server.
        let installed = std::fs::read_to_string(dir.join("botgma-handoff/SKILL.md")).unwrap();
        let source = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/botgma-handoff/SKILL.md")).unwrap();
        let front = |t: &str| t.split("\n---\n").next().unwrap().to_string();
        assert_eq!(front(&installed), front(&source));
        assert!(installed.contains(r#"{"action": "read", "name": "botgma-handoff"}"#), "{installed}");
        #[cfg(unix)]
        {
            assert!(lines.iter().any(|l| l.starts_with("botgma-figma: linked to")), "{lines:?}");
            assert!(!linked.join("SKILL.md").exists());
        }
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(linked);
    }

    #[test]
    fn the_hook_joins_existing_settings_once() {
        let dir = std::env::temp_dir().join(format!("botgma-hook-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("settings.json");
        // A file without hooks keeps its other settings.
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, r#"{"model": "opus", "hooks": {"PostToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "lint"}]}]}}"#).unwrap();
        assert!(add_hook(&path, "botgma hook", Hook::Edits).unwrap().contains("added"));
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["model"], "opus");
        assert_eq!(v["hooks"]["PostToolUse"][0]["hooks"][0]["command"], "lint");
        assert_eq!(v["hooks"]["PostToolUse"][1]["matcher"], "Edit|MultiEdit|Write");
        assert_eq!(v["hooks"]["PostToolUse"][1]["hooks"][0]["command"], "botgma hook");
        // Twice: once.
        assert!(add_hook(&path, "botgma hook", Hook::Edits).unwrap().contains("already"));
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["hooks"]["PostToolUse"].as_array().unwrap().len(), 2);
        // The binary moved: the entry follows it.
        assert!(add_hook(&path, "'/opt/homebrew/bin/botgma' hook", Hook::Edits).unwrap().contains("updated"));
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["hooks"]["PostToolUse"].as_array().unwrap().len(), 2);
        assert_eq!(v["hooks"]["PostToolUse"][1]["hooks"][0]["command"], "'/opt/homebrew/bin/botgma' hook");
        assert_eq!(v["hooks"]["PostToolUse"][0]["hooks"][0]["command"], "lint");
        // A file that is not JSON is never overwritten.
        std::fs::write(&path, "{ oops").unwrap();
        assert!(add_hook(&path, "botgma hook", Hook::Edits).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ oops");
        // Nor one that cannot be read (here a folder where the file should be).
        let unreadable = dir.join("unreadable");
        std::fs::create_dir_all(unreadable.join("keep")).unwrap();
        assert!(add_hook(&unreadable, "botgma hook", Hook::Edits).unwrap_err().contains("cannot read"));
        assert!(unreadable.join("keep").is_dir());
        // No file yet.
        let fresh = dir.join("new/settings.json");
        add_hook(&fresh, "botgma hook", Hook::Edits).unwrap();
        assert!(std::fs::read_to_string(&fresh).unwrap().contains("botgma hook"));
        // The Stop hook, asked for: its own entry, with no matcher, once.
        assert!(add_hook(&fresh, "botgma hook", Hook::Stop).unwrap().contains("Stop hook: added"));
        assert!(add_hook(&fresh, "botgma hook", Hook::Stop).unwrap().contains("already"));
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&fresh).unwrap()).unwrap();
        assert_eq!(v["hooks"]["Stop"], serde_json::json!([{"hooks": [{"type": "command", "command": "botgma hook", "timeout": 10}]}]));
        assert_eq!(v["hooks"]["PostToolUse"].as_array().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
