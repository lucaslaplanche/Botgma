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
