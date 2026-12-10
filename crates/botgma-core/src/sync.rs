//! Code to maquette: layers say which project file draws them (`source`, a path relative to
//! the project folder), so a change in the code points at the layers to update. The Claude Code
//! hook (`botgma hook`, after each Edit or Write) tells the agent right away which layers draw
//! the file it just changed, or that the file is UI code the maquette does not show yet.

use crate::store::{Project, Store};
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Component, Path};

/// Whether `source` is a path inside the project: relative, without `..`, not empty.
pub fn is_relative_source(source: &str) -> bool {
    let source = source.trim();
    !source.is_empty()
        && !source.starts_with('~')
        && Path::new(source).components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// A layer drawn by a project file.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    pub id: String,
    pub name: String,
    /// "component", "screen" or "layer".
    pub kind: &'static str,
    pub page: String,
}

/// `./src/A.tsx` and `src/A.tsx` are the same file.
fn normalize(path: &str) -> String {
    Path::new(path.trim())
        .components()
        .filter(|c| matches!(c, Component::Normal(_)))
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// The layers whose `source` is `file` (relative to the project folder), in page order.
pub fn drawn_by(p: &Project, file: &str) -> Vec<Drawn> {
    let file = normalize(file);
    let mut out = vec![];
    for page in &p.pages {
        let screens: HashSet<&str> = if page.is_device() {
            page.screens().filter_map(|s| s.get("id").and_then(Value::as_str)).collect()
        } else {
            HashSet::new()
        };
        visit(&page.children, &mut |node| {
            let Some(src) = node.get("source").and_then(Value::as_str) else { return };
            if normalize(src) != file {
                return;
            }
            let id = node.get("id").and_then(Value::as_str).unwrap_or_default();
            let kind = if node.get("component").is_some() {
                "component"
            } else if screens.contains(id) {
                "screen"
            } else {
                "layer"
            };
            out.push(Drawn {
                id: id.to_string(),
                name: node.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
                kind,
                page: page.name.clone(),
            });
        });
    }
    out
}

/// The project files that draw layers of the maquette (their `source`), each once, by path.
pub fn sources(p: &Project) -> Vec<String> {
    let mut out = std::collections::BTreeSet::new();
    for page in &p.pages {
        visit(&page.children, &mut |node| {
            if let Some(src) = node.get("source").and_then(Value::as_str).filter(|s| is_relative_source(s)) {
                out.insert(normalize(src));
            }
        });
    }
    out.into_iter().collect()
}

fn visit(list: &[Value], f: &mut impl FnMut(&Value)) {
    for v in list {
        f(v);
        if let Some(kids) = v.get("children").and_then(Value::as_array) {
            visit(kids, f);
        }
    }
}

/// How a file's name says it may draw an interface: surely (markup, styles, native UI), maybe
/// (scripts that hold markup when they hold JSX or templates), or not at all.
#[derive(PartialEq)]
enum Ui {
    Yes,
    Maybe,
    No,
}

fn ui_kind(path: &Path) -> Ui {
    const UI: &[&str] = &[
        "tsx", "jsx", "vue", "svelte", "astro", "html", "htm", "liquid", "erb", "hbs", "njk", "twig",
        "swift", "dart", "css", "scss", "sass", "less",
    ];
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    // A Blade template is `name.blade.php`.
    if UI.contains(&ext.as_str()) || path.to_string_lossy().ends_with(".blade.php") {
        Ui::Yes
    } else if matches!(ext.as_str(), "ts" | "js" | "mjs" | "kt") {
        Ui::Maybe
    } else {
        Ui::No
    }
}

fn holds_markup(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|s| s.contains("className=") || s.contains("html`") || s.contains("@Composable"))
}

/// The message for the agent after it wrote `file` (absolute, or relative to `cwd`), or None
/// when the file is not UI code of a project that has a maquette. The store is opened only for
/// a file whose name says it may be UI code: the hook runs after every edit, in any folder.
pub fn after_edit(open: impl FnOnce() -> Store, cwd: &Path, file: &str) -> Option<String> {
    let path = if Path::new(file).is_absolute() { Path::new(file).to_path_buf() } else { cwd.join(file) };
    let ui = ui_kind(&path);
    if ui == Ui::No {
        return None;
    }
    let path = path.canonicalize().ok()?;
    let store = open();
    let project = store.project_at(path.parent()?)?;
    let folder = store.project_folder(&project)?.canonicalize().ok()?;
    // A file of a worktree stands for the same file of the main checkout, whose maquette it is.
    let in_main = crate::git::worktree(&path)
        .and_then(|(root, main)| Some(main.join(path.strip_prefix(root).ok()?)))
        .filter(|p| p.starts_with(&folder))
        .unwrap_or_else(|| path.clone());
    let rel = in_main.strip_prefix(&folder).ok()?;
    // The maquette's own files, and what the project does not ship.
    let first = rel.components().next()?.as_os_str().to_string_lossy();
    if first.starts_with('.') || crate::project_docs::SKIPPED.contains(&first.as_ref()) || (ui == Ui::Maybe && !holds_markup(&path)) {
        return None;
    }
    let rel = normalize(&rel.to_string_lossy());
    let p = store.load_shared(&project).ok()?;
    let drawn = drawn_by(&p, &rel);
    Some(if drawn.is_empty() {
        format!(
            "Botgma: {rel} is UI code of \"{}\" and no layer of its maquette has `source` \"{rel}\". \
             If it draws a screen, a component or design tokens, put it in the maquette now, with \
             `source` set, the way the botgma-from-code skill does (one `add` or `update`, then \
             `render` to check). Otherwise, ignore this.",
            p.name
        )
    } else {
        let list: Vec<String> = drawn.iter().map(|d| format!("{} \"{}\" ({}, page {})", d.kind, d.name, d.id, d.page)).collect();
        format!(
            "Botgma: {rel} draws {} in the maquette of \"{}\". Update {} now so the maquette shows \
             what this code does (`get_tree` the id, one `update`, then `render` to check).",
            list.join(", "),
            p.name,
            if drawn.len() == 1 { "it" } else { "them" }
        )
    })
}

/// The Claude Code PostToolUse hook: reads the hook's JSON input, answers the JSON that adds
/// context for the agent (or nothing). `open` gives the store, opened only when needed.
pub fn hook(input: &str, open: impl FnOnce() -> Store) -> Option<String> {
    let v: Value = serde_json::from_str(input).ok()?;
    if v.get("hook_event_name").and_then(Value::as_str) == Some("Stop") {
        return on_stop(&v, open);
    }
    let file = v.pointer("/tool_input/file_path").or_else(|| v.pointer("/tool_input/notebook_path")).and_then(Value::as_str)?;
    let cwd = v.get("cwd").and_then(Value::as_str).unwrap_or(".");
    let event = v.get("hook_event_name").and_then(Value::as_str).unwrap_or("PostToolUse");
    let message = after_edit(open, Path::new(cwd), file)?;
    Some(serde_json::json!({"hookSpecificOutput": {"hookEventName": event, "additionalContext": message}}).to_string())
}

/// The Stop hook (installed only when the user asks): an agent about to stop while the user
/// wrote new notes or replies on the maquette of its folder goes on to read and fix them. Once
/// per note: the next stop counts only newer ones, and a stop the hook already made go on
/// (`stop_hook_active`) is let through, so the agent can always stop.
fn on_stop(v: &Value, open: impl FnOnce() -> Store) -> Option<String> {
    if v.get("stop_hook_active").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let session = v.get("session_id").and_then(Value::as_str).filter(|s| crate::store::safe_name(s).is_some())?;
    let cwd = v.get("cwd").and_then(Value::as_str)?;
    let store = open();
    let project = store.project_at(Path::new(cwd))?;
    let seen = store.sessions_dir().join(format!("{session}.{project}"));
    // First stop of the session in this maquette: the notes written since it started (its
    // transcript's birth). Notes an agent listed (`annotations`) are not new.
    let said = std::fs::read_to_string(&seen).ok().and_then(|t| t.trim().parse().ok()).or_else(|| {
        let transcript = v.get("transcript_path").and_then(Value::as_str)?;
        let born = std::fs::metadata(transcript).and_then(|m| m.created()).ok()?;
        Some(born.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64)
    });
    let read = crate::annotations::read_mark(&store, &project);
    let since = said.max(read).unwrap_or_else(crate::store::now_ms);
    let (new, newest) = crate::annotations::from_user_since(&store, &project, since);
    forget_old_sessions(&store.sessions_dir());
    let _ = std::fs::create_dir_all(store.sessions_dir());
    let _ = std::fs::write(&seen, newest.to_string());
    (new > 0).then(|| {
        let reason = format!("The user wrote {new} new note(s) or replies on the Botgma maquette {project}: read them (`annotations`) and fix them with the botgma-annotations skill, or answer them.");
        serde_json::json!({"decision": "block", "reason": reason}).to_string()
    })
}

/// Sessions not heard of for 30 days: their files go, one per agent session otherwise.
fn forget_old_sessions(dir: &Path) {
    let month = std::time::Duration::from_secs(30 * 24 * 3600);
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let old = entry.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|age| age > month));
        if old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sources_are_paths_in_the_project() {
        assert!(is_relative_source("src/components/Button.tsx"));
        assert!(is_relative_source("./app/page.tsx"));
        assert!(!is_relative_source("/etc/passwd"));
        assert!(!is_relative_source("../other/x.tsx"));
        assert!(!is_relative_source("~/x.tsx"));
        assert!(!is_relative_source(" ~/x.tsx"));
        assert!(!is_relative_source(" "));
        let bad = json!({"source": "../x.tsx"});
        assert_eq!(crate::model::bad_values(bad.as_object().unwrap()).len(), 1);
        let bad = json!({"source": 3});
        assert_eq!(crate::model::bad_values(bad.as_object().unwrap()).len(), 1);
        let good = json!({"source": "src/App.tsx"});
        assert!(crate::model::bad_values(good.as_object().unwrap()).is_empty());
        assert!(crate::model::unknown_keys(good.as_object().unwrap()).is_empty());
    }

    /// A code project with a maquette: a Button component and a Home screen drawn by files.
    fn project(name: &str) -> (std::path::PathBuf, Store, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("botgma-sync-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let code = dir.join("app");
        std::fs::create_dir_all(code.join("src/components")).unwrap();
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let mut p = store.open_folder(&code).unwrap();
        let components = p.page_index(Some("Components")).unwrap();
        p.pages[components].children.push(json!({"id": "b1", "name": "Button", "component": "Button", "source": "src/components/Button.tsx", "children": []}));
        let mobile = p.page_index(Some("Mobile")).unwrap();
        p.pages[mobile].children.push(json!({"id": "sec", "type": "section", "name": "Main", "children": [
            {"id": "s1", "name": "Home", "source": "./src/Home.tsx", "children": [{"id": "t", "text": "Hi", "source": "src/Home.tsx"}]}]}));
        store.save(&p).unwrap();
        (dir, store, code)
    }

    #[test]
    fn a_code_change_points_at_its_layers() {
        let (dir, store, code) = project("edit");
        let p = store.load(&store.project_at(&code).unwrap()).unwrap();
        let home = drawn_by(&p, "src/Home.tsx");
        assert_eq!(home.iter().map(|d| (d.id.as_str(), d.kind)).collect::<Vec<_>>(), [("s1", "screen"), ("t", "layer")]);
        // Every file that draws the maquette, once ("./src/Home.tsx" is "src/Home.tsx").
        assert_eq!(sources(&p), ["src/Home.tsx", "src/components/Button.tsx"]);

        std::fs::write(code.join("src/components/Button.tsx"), "export const Button = () => <button className=\"p-2\" />;").unwrap();
        let out = hook(&json!({"hook_event_name": "PostToolUse", "cwd": code, "tool_name": "Edit", "tool_input": {"file_path": "src/components/Button.tsx"}}).to_string(), || store.clone()).unwrap();
        let out: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(out["hookSpecificOutput"]["hookEventName"], "PostToolUse");
        let text = out["hookSpecificOutput"]["additionalContext"].as_str().unwrap();
        assert!(text.contains("src/components/Button.tsx draws component \"Button\" (b1, page Components)"), "{text}");

        // UI code the maquette does not show yet.
        std::fs::write(code.join("src/Settings.vue"), "<template><main /></template>").unwrap();
        let text = after_edit(|| store.clone(), &code, code.join("src/Settings.vue").to_str().unwrap()).unwrap();
        assert!(text.contains("no layer of its maquette has `source` \"src/Settings.vue\""), "{text}");

        // Not UI code, the maquette's own files, a folder without a maquette: nothing.
        std::fs::write(code.join("src/math.ts"), "export const add = (a: number, b: number) => a + b;").unwrap();
        assert_eq!(after_edit(|| store.clone(), &code, "src/math.ts"), None);
        assert_eq!(after_edit(|| store.clone(), &code, code.join("botgma/maquette.json").to_str().unwrap()), None);
        std::fs::write(dir.join("loose.tsx"), "<div className=\"x\" />").unwrap();
        assert_eq!(after_edit(|| store.clone(), &dir, "loose.tsx"), None);
        assert_eq!(hook("not json", || store.clone()), None);
        // A file that cannot be UI code never opens the store.
        assert_eq!(hook(&json!({"cwd": code, "tool_input": {"file_path": "notes.md"}}).to_string(), || unreachable!("store opened for a .md file")), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_agent_stopping_with_new_notes_goes_on_once() {
        use crate::annotations::{self, Author};
        let (dir, store, code) = project("stop");
        let project = store.project_at(&code).unwrap();
        let transcript = dir.join("session.jsonl");
        std::fs::write(&transcript, "").unwrap();
        let stop = |active: bool| hook(&json!({"hook_event_name": "Stop", "session_id": "s-1", "cwd": code, "transcript_path": transcript, "stop_hook_active": active}).to_string(), || store.clone());
        // A note from before the session is not new to it.
        assert_eq!(stop(false), None);
        // Times are in ms: a user writes a note later than that.
        std::thread::sleep(std::time::Duration::from_millis(2));
        let note = annotations::add(&store, &project, Author::User, None, None, "Bigger title", (None, None)).unwrap();
        let out: Value = serde_json::from_str(&stop(false).unwrap()).unwrap();
        assert_eq!(out["decision"], "block");
        assert!(out["reason"].as_str().unwrap().contains("1 new note"), "{out}");
        // Said once; a stop it made go on is let through.
        assert_eq!(stop(false), None);
        std::thread::sleep(std::time::Duration::from_millis(2));
        annotations::reply(&store, &project, &note.id, Author::User, "And bolder").unwrap();
        assert_eq!(stop(true), None);
        // The reply is news at the next stop; the agent's own notes never are.
        assert!(stop(false).is_some_and(|out| out.contains("1 new note")));
        annotations::add(&store, &project, Author::Agent, None, None, "Done?", (None, None)).unwrap();
        assert_eq!(stop(false), None);
        // An edited note is news; once an agent listed the notes, it is not.
        std::thread::sleep(std::time::Duration::from_millis(2));
        annotations::update(&store, &project, &note.id, "Smaller title").unwrap();
        annotations::mark_read(&store, &project);
        assert_eq!(stop(false), None);
        // A note sent to another agent app's thread is that thread's.
        std::thread::sleep(std::time::Duration::from_millis(2));
        let sent = annotations::add(&store, &project, Author::User, None, None, "For T3", (None, None)).unwrap();
        annotations::mark_sent(&store, &project, &[sent], "T3 Code", None).unwrap();
        assert_eq!(stop(false), None);
        std::thread::sleep(std::time::Duration::from_millis(2));
        annotations::update(&store, &project, &note.id, "Smallest title").unwrap();
        assert!(stop(false).is_some_and(|out| out.contains("1 new note")));
        let _ = std::fs::remove_dir_all(dir);
    }
}
