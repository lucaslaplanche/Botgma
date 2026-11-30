//! A maquette's brief documents: Markdown files in `<maquette>/brief/` (`brief.md`, `plan.md`,
//! and any other the user or the agent adds). The user writes what the app is for in the app's
//! Brief view; the agent reads them before designing, keeps the plan there, and fills the
//! Moodboard's structured brief from them.

use crate::store::Store;
use serde::Serialize;
use std::path::PathBuf;

/// The folder of the documents, in the maquette's folder.
pub const DIR: &str = "brief";

/// What a new maquette starts with: the user describes the app, the agent writes its plan.
const TEMPLATES: &[(&str, &str)] = &[
    (
        "brief.md",
        "# Brief\n\n\
         What this app is for. Write it in your own words: your agent reads this file before it\n\
         designs anything, and keeps the Moodboard in line with it.\n\n\
         ## Goal\n\n\
         ## Audience\n\n\
         ## Key flows\n\n\
         ## Content and data\n\n\
         ## Constraints\n\n\
         Platforms, brand, accessibility, what must not change.\n\n\
         ## Look and feel\n\n\
         References, mood, what to avoid.\n",
    ),
    (
        "plan.md",
        "# Plan\n\n\
         The agent's plan for this maquette: the screens to design, in which order, and the open\n\
         questions. The agent keeps it up to date; edit it to change the priorities.\n\n\
         ## Screens\n\n\
         ## Steps\n\n\
         ## Questions\n",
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

/// A document name: a file name ending with `.md` (added when missing), without a folder.
pub fn file_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    let name = if name.to_lowercase().ends_with(".md") { name.to_string() } else { format!("{name}.md") };
    let stem = &name[..name.len() - 3];
    if stem.is_empty() || stem.starts_with('.') || name.contains(['/', '\\', '\0']) {
        return Err(format!("\"{name}\" is not a document name: a file name like plan.md"));
    }
    Ok(name)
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

/// The documents: `brief.md` and `plan.md` first, then the others by name.
pub fn list(store: &Store, project: &str) -> Vec<Doc> {
    let rank = |n: &str| TEMPLATES.iter().position(|(t, _)| *t == n).unwrap_or(TEMPLATES.len());
    let mut docs: Vec<Doc> = std::fs::read_dir(dir(store, project))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_string();
            file_name(&name).ok().filter(|n| *n == name)?;
            let text = std::fs::read_to_string(e.path()).ok()?;
            Some(Doc { name, text })
        })
        .collect();
    docs.sort_by(|a, b| rank(&a.name).cmp(&rank(&b.name)).then_with(|| a.name.cmp(&b.name)));
    docs
}

/// Writes (or creates) a document; returns its file name. The first document written to a
/// maquette that has none comes with the templates (they are what the app showed).
pub fn write(store: &Store, project: &str, name: &str, text: &str) -> Result<String, String> {
    if !store.exists(project) {
        return Err(format!("no maquette \"{project}\""));
    }
    let name = file_name(name)?;
    let dir = dir(store, project);
    if !dir.exists() {
        seed(store, project)?;
    }
    crate::store::write_atomic(&dir.join(&name), text.as_bytes())?;
    Ok(name)
}

/// Creates a document unless one of that name exists (any case: APFS ignores it), which is
/// kept as it is. Returns the file name, and whether it was created.
pub fn create(store: &Store, project: &str, name: &str, text: &str) -> Result<(String, bool), String> {
    let name = file_name(name)?;
    if let Some(d) = list(store, project).into_iter().find(|d| d.name.eq_ignore_ascii_case(&name)) {
        return Ok((d.name, false));
    }
    Ok((write(store, project, &name, text)?, true))
}

/// Changes when a document is added, edited or removed (the app refreshes its Brief view).
pub fn stamp(store: &Store, project: &str) -> u128 {
    let dir = dir(store, project);
    std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| crate::store::mtime(&e.path()))
        .fold(crate::store::mtime(&dir), |a, b| a.max(b).wrapping_add(1))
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
        for bad in ["../x", "a/b.md", ".md", ".env.md", "", "  "] {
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
        let _ = std::fs::remove_dir_all(dir);
    }
}
