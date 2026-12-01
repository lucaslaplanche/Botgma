//! A maquette's brief documents: Markdown files in `<maquette>/brief/` (`brief.md`, `plan.md`,
//! and any other the user or the agent adds). The user writes what the app is for in the app's
//! Brief view; the agent reads them before designing, keeps the plan there, and fills the
//! Moodboard's structured brief from them.

use crate::store::Store;
use serde::Serialize;
use std::path::PathBuf;

/// The folder of the documents, in the maquette's folder.
pub const DIR: &str = "brief";

/// What a new maquette starts with: the user says what to build (`brief.md`), the agent plans
/// the design, then the build, and tracks both in one inventory (`plan.md`).
const TEMPLATES: &[(&str, &str)] = &[
    (
        "brief.md",
        "# Brief\n\n\
         What this app is for, in your own words. Your agent reads this file before it designs\n\
         anything and checks every screen against it. Short answers are fine; leave a section\n\
         empty when you do not know yet.\n\n\
         ## Problem and goal\n\n\
         The problem it solves, for whom, and how you will know it works.\n\n\
         ## Users\n\n\
         Who uses it, where and when (on the go, at a desk), what they use today.\n\n\
         ## Key flows\n\n\
         The journeys that matter, most important first: \"As a …, I want to … so that …\".\n\n\
         ## Scope\n\n\
         - First version:\n\
         - Later:\n\
         - Not planned:\n\n\
         ## Content and data\n\n\
         The things the app handles (an order, a friend, an expense…), their fields, real example\n\
         values, and what an empty list or an error looks like.\n\n\
         ## Rules\n\n\
         What the screens must enforce or show: statuses, permissions, limits, calculations.\n\n\
         ## Platforms\n\n\
         Devices (mobile, tablet, desktop), web or native, languages, offline use.\n\n\
         ## Constraints\n\n\
         Brand, accessibility, the tech stack of the build, what must not change.\n\n\
         ## Look and feel\n\n\
         References, mood, keywords, what to avoid.\n",
    ),
    (
        "plan.md",
        "# Plan\n\n\
         The agent's plan for this maquette: first the design, then the build. The agent keeps\n\
         it up to date; edit it to change the priorities or to answer a question.\n\n\
         Status: todo · doing · review (waiting for you) · done.\n\n\
         ## 1. Design\n\n\
         ### Direction\n\n\
         Keywords, colors and fonts taken from the brief (the Moodboard shows them).\n\n\
         ### Components\n\n\
         | Component | Variants and states | Design | Build |\n\
         | --- | --- | --- | --- |\n\n\
         ### Screens\n\n\
         One row per screen, in the order of the flows; the same name on every device.\n\n\
         | Flow | Screen | Devices | Design | Build |\n\
         | --- | --- | --- | --- | --- |\n\n\
         ### Review\n\n\
         What you check in the app before the build (pin annotations on what to change).\n\n\
         ## 2. Build\n\n\
         ### Stack\n\n\
         Framework, styling (the tokens exported from the maquette), data, hosting.\n\n\
         ### Steps\n\n\
         Each step works on its own: tokens, then components, then the screens flow by flow,\n\
         then data, tests and release. The Build columns above track the details.\n\n\
         1. Tokens\n\
         2. Components\n\
         3. Screens\n\
         4. Data\n\
         5. Tests and release\n\n\
         ## Questions\n\n\
         Open questions for you, with the answer once given.\n\n\
         ## Decisions\n\n\
         What was decided, when and why.\n",
    ),
];

/// One document.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Doc {
    /// File name, e.g. `plan.md`.
    pub name: String,
    pub text: String,
}

fn dir(store: &Store, project: &str) -> PathBuf {
    store.project_dir(project).join(DIR)
}

/// A path in `brief/`: folders and a file separated by `/`, each part a plain name (no `..`,
/// no hidden file, no `\`).
fn relative_path(name: &str) -> Option<String> {
    let parts: Vec<&str> = name.trim().trim_matches('/').split('/').map(str::trim).collect();
    let ok = parts.iter().all(|p| !p.is_empty() && !p.starts_with('.') && !p.contains(['\\', '\0']));
    ok.then(|| parts.join("/"))
}

/// A document name: a path in `brief/` ending with `.md` (added when missing), e.g. `plan.md`
/// or `research/interviews.md`.
pub fn file_name(name: &str) -> Result<String, String> {
    let bad = || format!("\"{}\" is not a document name: a file name like plan.md, or research/notes.md in a folder", name.trim());
    if name.trim().ends_with('/') {
        return Err(bad());
    }
    let path = relative_path(name).ok_or_else(bad)?;
    let path = if path.to_lowercase().ends_with(".md") { path } else { format!("{path}.md") };
    let file = path.rsplit('/').next().unwrap_or(&path);
    if file.len() <= 3 {
        return Err(bad());
    }
    Ok(path)
}

/// A folder name: a path in `brief/`, e.g. `research` or `research/2026`.
pub fn folder_name(name: &str) -> Result<String, String> {
    relative_path(name).ok_or_else(|| format!("\"{}\" is not a folder name: a name like research", name.trim()))
}

/// Writes the templates of a new maquette (existing files are kept).
pub fn seed(store: &Store, project: &str) -> Result<(), String> {
    let dir = dir(store, project);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for (name, text) in TEMPLATES {
        let path = dir.join(name);
        if !path.exists() {
            crate::store::write_atomic(&path, text.as_bytes())?;
        }
    }
    Ok(())
}

/// The documents a new maquette starts with (shown, unsaved, for a maquette that has none).
pub fn templates() -> Vec<Doc> {
    TEMPLATES.iter().map(|(name, text)| Doc { name: name.to_string(), text: text.to_string() }).collect()
}

/// Every file and folder under `dir`, with its path relative to `root` (`/` separated).
fn walk(root: &std::path::Path, dir: &std::path::Path, files: &mut Vec<(String, PathBuf)>, folders: &mut Vec<String>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        // Links are skipped: one to a big folder (or to brief/ itself) would be walked on every
        // refresh of the app.
        if e.file_type().map_or(true, |t| t.is_symlink()) {
            continue;
        }
        let path = e.path();
        let Some(rel) = path.strip_prefix(root).ok().and_then(|r| r.to_str()).map(|r| r.replace('\\', "/")) else {
            continue;
        };
        if path.is_dir() {
            if folder_name(&rel).is_ok_and(|n| n == rel) {
                folders.push(rel);
                walk(root, &path, files, folders);
            }
        } else if file_name(&rel).is_ok_and(|n| n == rel) {
            files.push((rel, path));
        }
    }
}

/// The documents: `brief.md` and `plan.md` first, then the others by path.
pub fn list(store: &Store, project: &str) -> Vec<Doc> {
    let root = dir(store, project);
    let (mut files, mut folders) = (vec![], vec![]);
    walk(&root, &root, &mut files, &mut folders);
    let rank = |n: &str| TEMPLATES.iter().position(|(t, _)| *t == n).unwrap_or(TEMPLATES.len());
    let mut docs: Vec<Doc> = files
        .into_iter()
        .filter_map(|(name, path)| Some(Doc { name, text: std::fs::read_to_string(path).ok()? }))
        .collect();
    docs.sort_by(|a, b| rank(&a.name).cmp(&rank(&b.name)).then_with(|| a.name.cmp(&b.name)));
    docs
}

/// The folders of `brief/` (empty ones too), by path.
pub fn folders(store: &Store, project: &str) -> Vec<String> {
    let root = dir(store, project);
    let (mut files, mut folders) = (vec![], vec![]);
    walk(&root, &root, &mut files, &mut folders);
    folders.sort();
    folders
}

/// Folders of a project never shown in the Brief: dependencies, builds, version control.
const SKIPPED: &[&str] = &["node_modules", "target", "dist", "build", "vendor", "Pods", "DerivedData", "venv", "__pycache__", crate::store::MAQUETTE_DIR];

/// The project's own Markdown files (README.md, docs/…), for the Brief view to show, read
/// only: Botgma never changes them. At most 300 files of 1 MB each, outside hidden folders
/// (`.git`…), dependencies and builds.
pub fn project_files(store: &Store, project: &str) -> Vec<Doc> {
    fn walk(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<Doc>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            if out.len() >= 300 {
                return;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(kind) = e.file_type() else { continue };
            if name.starts_with('.') || kind.is_symlink() {
                continue;
            }
            let path = e.path();
            if kind.is_dir() {
                if !SKIPPED.contains(&name.as_str()) {
                    walk(root, &path, out);
                }
            } else if name.to_lowercase().ends_with(".md")
                && e.metadata().is_ok_and(|m| m.len() <= 1_000_000)
                && let (Ok(rel), Ok(text)) = (path.strip_prefix(root), std::fs::read_to_string(&path))
            {
                out.push(Doc { name: rel.to_string_lossy().replace('\\', "/"), text });
            }
        }
    }
    let mut out = vec![];
    if let Some(root) = store.project_folder(project) {
        walk(&root, &root, &mut out);
    }
    out
}

/// Writes (or creates) a document, and its folders; returns its path. The first document
/// written to a maquette that has none comes with the templates (they are what the app showed).
pub fn write(store: &Store, project: &str, name: &str, text: &str) -> Result<String, String> {
    if !store.exists(project) {
        return Err(format!("no maquette \"{project}\""));
    }
    let name = existing_case(store, project, &file_name(name)?);
    let dir = dir(store, project);
    if !dir.exists() {
        seed(store, project)?;
    }
    let path = dir.join(&name);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    crate::store::write_atomic(&path, text.as_bytes())?;
    Ok(name)
}

/// The path with its folders spelled as on disk: `Research/x.md` is `research/x.md` when
/// `research` exists (APFS ignores case, so the app would not find the document otherwise).
fn existing_case(store: &Store, project: &str, path: &str) -> String {
    let folders = folders(store, project);
    let mut out = String::new();
    let parts: Vec<&str> = path.split('/').collect();
    for (i, part) in parts.iter().enumerate() {
        let candidate = if out.is_empty() { part.to_string() } else { format!("{out}/{part}") };
        out = if i + 1 < parts.len() {
            folders.iter().find(|f| f.eq_ignore_ascii_case(&candidate)).cloned().unwrap_or(candidate)
        } else {
            candidate
        };
    }
    out
}

/// Creates a document unless one of that path exists (any case: APFS ignores it), which is
/// kept as it is. Returns the path, and whether it was created.
pub fn create(store: &Store, project: &str, name: &str, text: &str) -> Result<(String, bool), String> {
    let name = existing_case(store, project, &file_name(name)?);
    if let Some(d) = list(store, project).into_iter().find(|d| d.name.eq_ignore_ascii_case(&name)) {
        return Ok((d.name, false));
    }
    Ok((write(store, project, &name, text)?, true))
}

/// Creates a folder in `brief/` (an existing one is kept); returns its path.
pub fn create_folder(store: &Store, project: &str, name: &str) -> Result<String, String> {
    if !store.exists(project) {
        return Err(format!("no maquette \"{project}\""));
    }
    let name = folder_name(name)?;
    let dir = dir(store, project);
    if !dir.exists() {
        seed(store, project)?;
    }
    if let Some(f) = folders(store, project).into_iter().find(|f| f.eq_ignore_ascii_case(&name)) {
        return Ok(f);
    }
    std::fs::create_dir_all(dir.join(&name)).map_err(|e| e.to_string())?;
    Ok(name)
}

/// Changes when a document or a folder is added, edited or removed (the app refreshes its
/// Brief view).
pub fn stamp(store: &Store, project: &str) -> u128 {
    let root = dir(store, project);
    let (mut files, mut folders) = (vec![], vec![]);
    walk(&root, &root, &mut files, &mut folders);
    files
        .iter()
        .map(|(_, p)| crate::store::mtime(p))
        .chain(folders.iter().map(|f| crate::store::mtime(&root.join(f))))
        .fold(crate::store::mtime(&root), |a, b| a.max(b).wrapping_add(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documents_of_a_maquette() {
        let dir = std::env::temp_dir().join(format!("botgma-brief-docs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let p = store.create("Demo").unwrap();

        // A new maquette has the templates, brief first.
        let docs = list(&store, &p.id);
        assert_eq!(docs.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["brief.md", "plan.md"]);
        assert!(docs[0].text.starts_with("# Brief"));

        let before = stamp(&store, &p.id);
        assert_eq!(write(&store, &p.id, "research", "# Research\n").unwrap(), "research.md");
        assert_eq!(write(&store, &p.id, "plan.md", "# Plan\n\n- Sign in\n").unwrap(), "plan.md");
        assert_ne!(stamp(&store, &p.id), before);
        let docs = list(&store, &p.id);
        assert_eq!(docs.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["brief.md", "plan.md", "research.md"]);
        assert_eq!(docs[1].text, "# Plan\n\n- Sign in\n");

        // Never outside the folder, never a hidden file, only a maquette that exists.
        for bad in ["../x", "a\\b.md", ".md", ".env.md", "", "  "] {
            assert!(write(&store, &p.id, bad, "x").is_err(), "{bad:?}");
        }
        assert!(write(&store, "nope", "a.md", "x").is_err());
        // Creating never replaces a document, whatever its case: it gives the existing one.
        assert_eq!(create(&store, &p.id, "Plan", "# x").unwrap(), ("plan.md".into(), false));
        assert_eq!(list(&store, &p.id)[1].text, "# Plan\n\n- Sign in\n");
        assert_eq!(create(&store, &p.id, "notes", "# Notes\n").unwrap(), ("notes.md".into(), true));
        // A maquette without documents gets the templates with its first one.
        std::fs::remove_dir_all(store.project_dir(&p.id).join(DIR)).unwrap();
        write(&store, &p.id, "brief.md", "# Brief\n\nSplit expenses.\n").unwrap();
        let docs = list(&store, &p.id);
        assert_eq!(docs.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["brief.md", "plan.md"]);
        assert!(docs[0].text.contains("Split expenses") && docs[1].text.starts_with("# Plan"));
        // Seeding again keeps what was written.
        seed(&store, &p.id).unwrap();
        assert!(list(&store, &p.id)[0].text.contains("Split expenses"));

        // Folders: documents at a path, empty folders listed, never outside brief/.
        assert_eq!(write(&store, &p.id, "research/interviews", "# Interviews\n").unwrap(), "research/interviews.md");
        assert_eq!(create_folder(&store, &p.id, "copy").unwrap(), "copy");
        assert_eq!(create_folder(&store, &p.id, "Copy/").unwrap(), "copy");
        assert_eq!(create_folder(&store, &p.id, "research/2026").unwrap(), "research/2026");
        assert_eq!(folders(&store, &p.id), ["copy", "research", "research/2026"]);
        let docs = list(&store, &p.id);
        assert_eq!(docs.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["brief.md", "plan.md", "research/interviews.md"]);
        let before = stamp(&store, &p.id);
        write(&store, &p.id, "research/2026/notes.md", "# Notes\n").unwrap();
        assert_ne!(stamp(&store, &p.id), before);
        for bad in ["research/../x", "research/.hidden", "a//b.md", "research/.md", "../copy"] {
            assert!(file_name(bad).is_err(), "{bad:?}");
        }
        assert!(write(&store, &p.id, "research/../x", "x").is_err());
        assert!(create_folder(&store, &p.id, "../out").is_err());
        assert!(create_folder(&store, &p.id, ".git").is_err());
        assert!(create_folder(&store, "nope", "a").is_err());
        // The project's own Markdown files, read only, without its maquette, builds or hidden folders.
        let root = store.project_folder(&p.id).unwrap();
        std::fs::write(root.join("README.md"), "# Demo\n").unwrap();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(root.join("docs").join("api.md"), "# API\n").unwrap();
        for skipped in ["node_modules/pkg", ".git", "target"] {
            std::fs::create_dir_all(root.join(skipped)).unwrap();
            std::fs::write(root.join(skipped).join("x.md"), "x").unwrap();
        }
        let names: Vec<String> = project_files(&store, &p.id).into_iter().map(|d| d.name).collect();
        assert_eq!(names, ["README.md", "docs/api.md"]);
        // A folder keeps its case; a name ending with "/" is not a document.
        assert_eq!(create(&store, &p.id, "Research/plans.md", "# Plans\n").unwrap(), ("research/plans.md".into(), true));
        assert!(file_name("research/").is_err());
        // Links are not followed.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&dir, store.project_dir(&p.id).join(DIR).join("loop")).unwrap();
            assert!(!folders(&store, &p.id).iter().any(|f| f.starts_with("loop")));
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
