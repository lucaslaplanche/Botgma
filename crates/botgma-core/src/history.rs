//! Undo/redo patches. A patch stores only what is needed to go back from a new project
//! state to an older one: project metadata (variables, styles…) when it changed, and per page
//! the previous order of top-level nodes plus the old versions of the top-level nodes that
//! changed. Editing one screen of a large file stores that screen, not the whole file.

use crate::store::{Page, Project};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

fn meta(p: &Project) -> Value {
    json!({"name": p.name, "variables": p.variables, "styles": p.styles, "brief": p.brief, "next_id": p.next_id})
}

fn header(pg: &Page) -> Value {
    json!({"name": pg.name, "background": pg.background, "modes": pg.modes, "kind": pg.kind, "device": pg.device})
}

fn node_id(v: &Value) -> &str {
    v.get("id").and_then(Value::as_str).unwrap_or("")
}

/// Patch that turns `new` back into `old`. None when nothing changed.
pub fn diff(old: &Project, new: &Project) -> Option<Value> {
    let mut patch = Map::new();
    let mut changed = false;
    if meta(old) != meta(new) {
        patch.insert("meta".into(), meta(old));
        changed = true;
    }
    let old_ids: Vec<&str> = old.pages.iter().map(|p| p.id.as_str()).collect();
    let new_ids: Vec<&str> = new.pages.iter().map(|p| p.id.as_str()).collect();
    if old_ids != new_ids {
        changed = true;
    }
    patch.insert("page_order".into(), json!(old_ids));
    let mut pages = Map::new();
    for op in &old.pages {
        let np = new.pages.iter().find(|p| p.id == op.id);
        let mut entry = Map::new();
        if np.map(|np| header(np) != header(op)).unwrap_or(true) {
            entry.insert("header".into(), header(op));
        }
        let new_nodes: HashMap<&str, &Value> = np
            .map(|np| np.children.iter().map(|c| (node_id(c), c)).collect())
            .unwrap_or_default();
        let old_order: Vec<&str> = op.children.iter().map(node_id).collect();
        let new_order: Vec<&str> = np
            .map(|np| np.children.iter().map(node_id).collect())
            .unwrap_or_default();
        let mut nodes = Map::new();
        for c in &op.children {
            if new_nodes.get(node_id(c)).map(|n| *n != c).unwrap_or(true) {
                nodes.insert(node_id(c).to_string(), c.clone());
            }
        }
        if old_order != new_order || !nodes.is_empty() {
            entry.insert("order".into(), json!(old_order));
            entry.insert("nodes".into(), Value::Object(nodes));
        }
        if !entry.is_empty() {
            changed = true;
            pages.insert(op.id.clone(), Value::Object(entry));
        }
    }
    patch.insert("pages".into(), Value::Object(pages));
    changed.then_some(Value::Object(patch))
}

/// Apply a patch made by `diff(old, new)` to `new`, giving back `old`.
pub fn apply(cur: &Project, patch: &Value) -> Project {
    let mut out = cur.clone();
    if let Some(m) = patch.get("meta") {
        if let Some(n) = m.get("name").and_then(Value::as_str) {
            out.name = n.to_string();
        }
        if let Ok(v) = serde_json::from_value(m.get("variables").cloned().unwrap_or(Value::Null)) {
            out.variables = v;
        }
        if let Ok(v) = serde_json::from_value(m.get("styles").cloned().unwrap_or(Value::Null)) {
            out.styles = v;
        }
        // Patches recorded before briefs existed have none: the brief stays as it is.
        if let Some(Ok(v)) = m.get("brief").map(|b| serde_json::from_value(b.clone())) {
            out.brief = v;
            // Fields an older Botgma kept moved to project.md when the maquette was opened: an
            // undo does not bring them back.
            out.brief.clear_older();
        }
        if let Some(n) = m.get("next_id").and_then(Value::as_u64) {
            out.next_id = n;
        }
    }
    let empty = Map::new();
    let page_patches = patch
        .get("pages")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let order: Vec<String> = patch
        .get("page_order")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_else(|| cur.pages.iter().map(|p| p.id.clone()).collect());
    let mut pages = vec![];
    for pid in order {
        let mut page = cur
            .pages
            .iter()
            .find(|p| p.id == pid)
            .cloned()
            .unwrap_or_else(|| Page::new(&pid, &pid));
        if let Some(pp) = page_patches.get(&pid) {
            if let Some(h) = pp.get("header") {
                if let Some(n) = h.get("name").and_then(Value::as_str) {
                    page.name = n.to_string();
                }
                page.background = h
                    .get("background")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                page.kind = h.get("kind").and_then(Value::as_str).map(str::to_string);
                page.device = serde_json::from_value(h.get("device").cloned().unwrap_or(Value::Null)).ok().flatten();
                page.modes = serde_json::from_value(h.get("modes").cloned().unwrap_or(Value::Null))
                    .unwrap_or_default();
            }
            if let Some(Value::Array(ids)) = pp.get("order") {
                let nodes = pp.get("nodes").and_then(Value::as_object).unwrap_or(&empty);
                let current: HashMap<&str, &Value> =
                    page.children.iter().map(|c| (node_id(c), c)).collect();
                let children = ids
                    .iter()
                    .filter_map(|id| id.as_str())
                    .filter_map(|id| nodes.get(id).or(current.get(id).copied()).cloned())
                    .collect();
                page.children = children;
            }
        }
        pages.push(page);
    }
    out.pages = pages;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> Project {
        let mut p = Project::new("t", "Test");
        p.pages[0].children = vec![json!({"id": "n1", "x": 0}), json!({"id": "n2", "x": 10})];
        p
    }

    #[test]
    fn roundtrip() {
        let old = project();
        let mut new = old.clone();
        new.pages[0].children[1]["x"] = json!(99);
        new.pages[0].children.push(json!({"id": "n3"}));
        new.pages.push(Page::new("p9", "Two"));
        new.name = "Renamed".into();
        new.brief.add_references(vec![crate::brief::reference(&json!({"note": "Calm"})).unwrap()]);
        let patch = diff(&old, &new).unwrap();
        // Only the changed top-level node is stored.
        assert_eq!(patch["pages"]["p1"]["nodes"].as_object().unwrap().len(), 1);
        let back = apply(&new, &patch);
        assert_eq!(
            serde_json::to_value(&back).unwrap(),
            serde_json::to_value(&old).unwrap()
        );
        let redo = diff(&new, &back).unwrap();
        let again = apply(&back, &redo);
        assert_eq!(
            serde_json::to_value(&again).unwrap(),
            serde_json::to_value(&new).unwrap()
        );
        assert!(diff(&old, &old).is_none());
    }

    #[test]
    fn an_undo_recorded_by_an_older_botgma_leaves_its_brief_fields_out() {
        let cur = project();
        // As an older Botgma recorded it: the whole brief, goal included.
        let patch = json!({"meta": {"brief": {"goal": "Split bills", "references": [{"id": "r1", "note": "Calm"}]}}});
        let back = apply(&cur, &patch);
        assert_eq!(back.brief.references.len(), 1);
        assert!(back.brief.older.is_empty(), "{:?}", back.brief.older);
    }
}
