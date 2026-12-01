//! Annotations: notes the user pins on a maquette in the app, for the agent to act on. They
//! live in `<maquette>/annotations.json`; the agent reads them with the `annotations` MCP tool
//! and removes each one once it has made the change.

use crate::store::{Store, now_ms};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Annotation {
    pub id: String,
    pub page: String,
    /// The annotated layer, if the note is about one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_name: Option<String>,
    pub text: String,
    /// Where the pin sits on the canvas (0, 0 for a note on the whole page).
    pub x: f64,
    pub y: f64,
    /// A note on the whole page: no layer, no pin (listed in the app's Annotations panel).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub general: bool,
    pub created: u64,
}

fn path(store: &Store, project: &str) -> PathBuf {
    store.project_dir(project).join("annotations.json")
}

/// Annotations of a maquette, oldest first.
pub fn list(store: &Store, project: &str) -> Vec<Annotation> {
    std::fs::read(path(store, project))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save(store: &Store, project: &str, list: &[Annotation]) -> Result<(), String> {
    let file = path(store, project);
    if list.is_empty() {
        let _ = std::fs::remove_file(&file);
        return Ok(());
    }
    let body = serde_json::to_vec_pretty(list).map_err(|e| e.to_string())?;
    crate::store::write_atomic(&file, &body)
}

/// Add a note on a layer (`node`), at a spot (`x` and `y`), or on the whole page (neither);
/// returns it with its id.
pub fn add(
    store: &Store,
    project: &str,
    page: &str,
    node: Option<(String, String)>,
    text: &str,
    (x, y): (Option<f64>, Option<f64>),
) -> Result<Annotation, String> {
    if x.is_some() != y.is_some() {
        return Err("a note at a spot needs both x and y".into());
    }
    let at = x.zip(y);
    if !store.exists(project) {
        return Err(format!("maquette '{project}' not found"));
    }
    let text = text.trim();
    if text.is_empty() {
        return Err("an annotation needs a text".into());
    }
    let mut all = list(store, project);
    let n = all
        .iter()
        .filter_map(|a| a.id.strip_prefix('a').and_then(|n| n.parse::<u64>().ok()))
        .max()
        .unwrap_or(0)
        + 1;
    let general = node.is_none() && at.is_none();
    let (x, y) = at.unwrap_or_default();
    let (node, node_name) = match node {
        Some((id, name)) => (Some(id), Some(name)),
        None => (None, None),
    };
    let a = Annotation {
        id: format!("a{n}"),
        page: page.to_string(),
        node,
        node_name,
        text: text.to_string(),
        x,
        y,
        general,
        created: now_ms(),
    };
    all.push(a.clone());
    save(store, project, &all)?;
    Ok(a)
}

/// Change the text of a note (the user edits it in the app); returns the updated note.
pub fn update(store: &Store, project: &str, id: &str, text: &str) -> Result<Annotation, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("an annotation needs a text".into());
    }
    let mut all = list(store, project);
    let a = all.iter_mut().find(|a| a.id == id).ok_or_else(|| format!("annotation '{id}' not found"))?;
    a.text = text.to_string();
    let updated = a.clone();
    save(store, project, &all)?;
    Ok(updated)
}

/// Remove notes (once fixed, or dismissed by the user). Returns how many were removed.
pub fn remove(store: &Store, project: &str, ids: &[String]) -> Result<usize, String> {
    let mut all = list(store, project);
    let before = all.len();
    all.retain(|a| !ids.contains(&a.id));
    save(store, project, &all)?;
    Ok(before - all.len())
}

/// Last change of a maquette's annotations (0 when it has none), to refresh the viewer.
pub fn stamp(store: &Store, project: &str) -> u128 {
    crate::store::mtime(&path(store, project))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_list_remove() {
        let dir = std::env::temp_dir().join(format!("botgma-annotations-{}", std::process::id()));
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let p = crate::store::Project::new("demo", "Demo");
        store.write(&p).unwrap();
        let a = add(&store, "demo", "p4", Some(("n12".into(), "Button".into())), "Make it red", (Some(10.0), Some(20.0))).unwrap();
        let b = add(&store, "demo", "p4", None, "More spacing here", (Some(0.0), Some(0.0))).unwrap();
        assert_eq!((a.id.as_str(), b.id.as_str()), ("a1", "a2"));
        assert!(!a.general && !b.general);
        assert!(add(&store, "demo", "p4", None, "  ", (None, None)).is_err());
        assert!(add(&store, "demo", "p4", None, "Half a spot", (Some(1.0), None)).is_err());
        assert_eq!(list(&store, "demo").len(), 2);
        let edited = update(&store, "demo", "a2", " Even more spacing ").unwrap();
        assert_eq!((edited.text.as_str(), edited.x), ("Even more spacing", 0.0));
        assert!(update(&store, "demo", "a2", " ").is_err());
        assert!(update(&store, "demo", "a9", "x").is_err());
        let b = edited;
        assert_eq!(remove(&store, "demo", &["a1".into()]).unwrap(), 1);
        assert_eq!(list(&store, "demo"), vec![b]);
        assert_eq!(remove(&store, "demo", &["a2".into()]).unwrap(), 1);
        assert!(!dir.join("workspace/demo/annotations.json").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_note_on_the_whole_page() {
        let dir = std::env::temp_dir().join(format!("botgma-annotations-general-{}", std::process::id()));
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        store.write(&crate::store::Project::new("demo", "Demo")).unwrap();
        let a = add(&store, "demo", "p4", None, "Darker overall", (None, None)).unwrap();
        assert!(a.general && a.node.is_none());
        let saved = std::fs::read_to_string(dir.join("workspace/demo/annotations.json")).unwrap();
        assert!(saved.contains("\"general\": true"), "{saved}");
        // Notes written before `general` existed read as pinned ones.
        std::fs::write(dir.join("workspace/demo/annotations.json"), r#"[{"id":"a1","page":"p4","text":"x","x":1,"y":2,"created":3}]"#).unwrap();
        assert!(!list(&store, "demo")[0].general);
        let _ = std::fs::remove_dir_all(dir);
    }
}
