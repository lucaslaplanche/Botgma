//! What the maquette gathers for its look, in `maquette.json`: the inspiration images. The
//! generated Inspiration page of the Library shows them, and agents read and write them with
//! the `brief` MCP tool. What the project is for lives in project.md
//! ([`crate::project_docs`]); another look to compare is an alternative ([`crate::versions`]).

use crate::store::Store;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
pub struct Brief {
    /// Inspiration: images (screens, photos, textures, illustrations…) or links.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<Reference>,
    /// Fields an older Botgma kept here (goal, audience, flows, rules, mood, keywords, avoid,
    /// colors, fonts), kept as written until [`Brief::older_text`] has moved them to project.md,
    /// and its graphic directions (`directions`), kept as written but no longer shown.
    #[serde(flatten)]
    pub older: Map<String, Value>,
}

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
pub struct Reference {
    /// "r1", "r2"… stable, so the user and the agent can talk about one.
    pub id: String,
    /// Image in the maquette's assets ("asset:<file>"); empty for a link-only reference.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub src: String,
    /// What to take from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Kind of inspiration: layout, color, typography, illustration, photo, texture, motion…
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// Where it comes from (URL, app, site).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// Fields `set` accepts.
pub const FIELDS: &[&str] = &["references"];

/// Where what the brief no longer keeps goes.
const PROJECT_MD: &str = "what the project is for, its flows and its look go in project.md (`brief` action=write)";

/// What replaces the graphic directions an older Botgma proposed in the Library.
pub const DIRECTIONS_ARE_VERSIONS: &str = "graphic directions are alternatives now: make each look a version (`versions` action=create, from 0, with a `description` of the style), design the key screen there, and let the user keep one";

fn older_field(key: &str) -> bool {
    OLDER_FIELDS.iter().any(|(f, _)| *f == key)
}

/// The fields an older Botgma kept, in the order project.md gets them, with their label.
const OLDER_FIELDS: &[(&str, &str)] = &[
    ("goal", "Goal"),
    ("audience", "Audience"),
    ("flows", "Key flows"),
    ("rules", "Rules"),
    ("direction", "Mood"),
    ("keywords", "Keywords"),
    ("avoid", "Avoid"),
    ("colors", "Colors"),
    ("fonts", "Fonts"),
];

impl Brief {
    pub fn is_empty(&self) -> bool {
        *self == Brief::default()
    }

    /// Merge fields from `o`: each given field replaces the current one, null clears it.
    /// Reference images must already be imported (see [`import_references`]). Returns
    /// warnings (unknown fields).
    pub fn set(&mut self, o: &Map<String, Value>) -> Result<Vec<String>, String> {
        self.apply(o, false)
    }

    /// Like [`Brief::set`], but the given references are appended.
    pub fn add(&mut self, o: &Map<String, Value>) -> Result<Vec<String>, String> {
        self.apply(o, true)
    }

    fn apply(&mut self, o: &Map<String, Value>, append: bool) -> Result<Vec<String>, String> {
        if o.contains_key("directions") {
            return Err(DIRECTIONS_ARE_VERSIONS.to_string());
        }
        if !o.keys().any(|k| FIELDS.contains(&k.as_str())) {
            return Err(format!("give the fields: {} ({PROJECT_MD})", FIELDS.join(", ")));
        }
        let mut warnings = vec![];
        for (k, v) in o {
            let v = if v.is_null() { None } else { Some(v) };
            match k.as_str() {
                "references" => {
                    if !append {
                        self.references.clear();
                    }
                    self.add_references(references(v)?);
                }
                _ if ["project", "action", "ids"].contains(&k.as_str()) => {}
                other if older_field(other) => warnings.push(format!("'{other}' is not kept here: {PROJECT_MD}")),
                other => warnings.push(format!("unknown brief field '{other}' (fields: {})", FIELDS.join(", "))),
            }
        }
        Ok(warnings)
    }

    /// Append references, giving an id to those without one. Returns their ids.
    pub fn add_references(&mut self, refs: Vec<Reference>) -> Vec<String> {
        let mut ids = vec![];
        for mut r in refs {
            if r.id.is_empty() || self.references.iter().any(|x| x.id == r.id) {
                r.id = crate::store::next_id('r', self.references.iter().map(|r| r.id.as_str()));
            }
            ids.push(r.id.clone());
            self.references.push(r);
        }
        ids
    }

    /// Removes references by id. Returns how many were removed.
    pub fn remove(&mut self, ids: &[String]) -> usize {
        let before = self.references.len();
        self.references.retain(|r| !ids.contains(&r.id));
        before - self.references.len()
    }

    /// The fields an older Botgma kept, as Markdown for project.md (none when there are none).
    pub fn older_text(&self) -> Option<String> {
        fn item(v: &Value) -> String {
            match v {
                Value::String(s) => s.trim().to_string(),
                // A color {name, color} or a font {family, role}: its words.
                Value::Object(o) => {
                    let get = |k: &str| o.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
                    match (get("name").or(get("family")), get("color").or(get("role"))) {
                        (Some(a), Some(b)) if o.contains_key("role") => format!("{a} ({b})"),
                        (Some(a), Some(b)) => format!("{a} {b}"),
                        (a, b) => a.or(b).map(str::to_string).unwrap_or_else(|| v.to_string()),
                    }
                }
                other => other.to_string(),
            }
        }
        let mut out = vec![];
        for (key, label) in OLDER_FIELDS {
            match self.older.get(*key) {
                Some(Value::Array(items)) if !items.is_empty() => {
                    out.push(format!("- {label}:"));
                    out.extend(items.iter().map(|i| format!("  - {}", item(i))));
                }
                Some(Value::Array(_) | Value::Null) | None => {}
                Some(v) if item(v).is_empty() => {}
                Some(v) => out.push(format!("- {label}: {}", item(v))),
            }
        }
        (!out.is_empty()).then(|| out.join("\n"))
    }

    /// Drops the fields [`Brief::older_text`] gave; other keys (older directions, a newer
    /// Botgma's fields) stay.
    pub fn clear_older(&mut self) {
        self.older.retain(|k, _| !older_field(k));
    }

    /// Compact text for agents: the references.
    pub fn summary(&self) -> String {
        let mut out = String::new();
        if !self.references.is_empty() {
            out += &format!("References ({}):\n", self.references.len());
            for r in &self.references {
                let mut l = format!("  {}", r.id);
                if let Some(t) = &r.tag {
                    l += &format!(" [{t}]");
                }
                if r.src.is_empty() {
                    l += " (link)";
                }
                if let Some(n) = &r.note {
                    l += &format!(" {n}");
                }
                if let Some(s) = &r.source {
                    l += &format!(" — {s}");
                }
                out += &l;
                out.push('\n');
            }
        }
        out
    }
}

/// Import the images of new references into the maquette's assets ("asset:<file>"). A
/// reference whose image cannot be read keeps its link (`source`) and gets a warning.
pub fn import_references(store: &Store, project: &str, refs: &mut [Reference]) -> Vec<String> {
    let mut warnings = vec![];
    for r in refs.iter_mut().filter(|r| !r.src.is_empty()) {
        match store.import_asset(project, &r.src) {
            Ok(asset) => r.src = asset,
            Err(e) => {
                if r.src.starts_with("http") && r.source.is_none() {
                    r.source = Some(r.src.clone());
                }
                r.src.clear();
                warnings.push(format!("reference image not imported: {e}"));
            }
        }
    }
    warnings
}

fn list<T>(v: Option<&Value>, k: &str, mut item: impl FnMut(&Value) -> Result<T, String>) -> Result<Vec<T>, String> {
    match v {
        None => Ok(vec![]),
        Some(Value::Array(a)) => a.iter().map(&mut item).collect(),
        Some(other @ (Value::String(_) | Value::Object(_))) => Ok(vec![item(other)?]),
        Some(other) => Err(format!("'{k}' must be a list, got {other}")),
    }
}

fn opt(o: &Map<String, Value>, k: &str) -> Option<String> {
    o.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

/// References given to `set` / `add`: one or a list (see [`reference`]).
pub fn references(v: Option<&Value>) -> Result<Vec<Reference>, String> {
    list(v, "references", reference)
}

/// An image path / URL / data URI, or {"src", "note", "tag", "source", "id"}.
pub fn reference(v: &Value) -> Result<Reference, String> {
    match v {
        Value::String(s) => Ok(Reference { src: s.trim().into(), ..Reference::default() }),
        Value::Object(o) => {
            let r = Reference {
                id: opt(o, "id").unwrap_or_default(),
                src: opt(o, "src").unwrap_or_default(),
                note: opt(o, "note"),
                tag: opt(o, "tag"),
                source: opt(o, "source").or_else(|| opt(o, "url")),
            };
            if r.src.is_empty() && r.source.is_none() && r.note.is_none() {
                return Err("a reference needs an image 'src', a 'source' link or a 'note'".into());
            }
            Ok(r)
        }
        other => Err(format!("bad reference {other}: use an image path / URL or {{\"src\",\"note\",\"tag\",\"source\"}}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn set(b: &mut Brief, v: Value) -> Vec<String> {
        b.set(v.as_object().unwrap()).unwrap()
    }

    #[test]
    fn directions_are_versions_now() {
        // An older maquette's directions are kept as written, not shown.
        let mut b: Brief = serde_json::from_value(json!({"directions": [{"id": "d1", "name": "A · Neo-brutal"}], "references": [{"id": "r1", "note": "Calm"}]})).unwrap();
        assert_eq!(serde_json::to_value(&b).unwrap()["directions"][0]["name"], "A · Neo-brutal");
        assert!(!b.summary().contains("Neo-brutal"));
        b.clear_older();
        assert!(b.older.contains_key("directions"));
        // An agent that proposes one is told to make an alternative instead, and nothing changes.
        let before = b.clone();
        for v in [json!({"directions": [{"name": "B"}]}), json!({"directions": [], "references": ["x.png"]})] {
            let e = b.add(v.as_object().unwrap()).unwrap_err();
            assert!(e.starts_with("graphic directions are alternatives now") && e.contains("`versions` action=create"), "{e}");
        }
        assert_eq!(b, before);
    }

    #[test]
    fn fields_of_an_older_brief_become_markdown_for_project_md() {
        // As an older Botgma wrote maquette.json: they are kept until moved.
        let b: Brief = serde_json::from_value(json!({
            "goal": "Split expenses between friends",
            "flows": ["Add an expense", "Settle up"],
            "avoid": [],
            "colors": [{"color": "#c2410c", "name": "Terracotta"}, {"color": "#f5e6d3"}],
            "fonts": [{"family": "Fraunces", "role": "titles"}, {"family": "Inter"}],
            "direction": "Warm, playful",
            "references": [{"id": "r1", "note": "Calm"}],
            "palette": "a newer Botgma's field"
        }))
        .unwrap();
        assert_eq!(b.references.len(), 1);
        assert_eq!(
            b.older_text().unwrap(),
            "- Goal: Split expenses between friends\n- Key flows:\n  - Add an expense\n  - Settle up\n- Mood: Warm, playful\n- Colors:\n  - Terracotta #c2410c\n  - #f5e6d3\n- Fonts:\n  - Fraunces (titles)\n  - Inter"
        );
        // Written back as they were, until moved.
        assert_eq!(serde_json::to_value(&b).unwrap()["goal"], "Split expenses between friends");
        // Once moved, they go; a field this Botgma does not know stays as written.
        let mut moved = b.clone();
        moved.clear_older();
        assert_eq!(serde_json::to_value(&moved.older).unwrap(), json!({"palette": "a newer Botgma's field"}));
        assert_eq!(moved.older_text(), None);
        assert_eq!(Brief::default().older_text(), None);
        // A new brief only keeps references: the rest goes to project.md.
        let mut b = Brief::default();
        let only_older = b.set(json!({"goal": "G"}).as_object().unwrap()).unwrap_err();
        assert!(only_older.contains("give the fields: references (what the project is for"), "{only_older}");
        let w = set(&mut b, json!({"goal": "G", "mood": "x", "references": []}));
        assert!(w[0].contains("'goal' is not kept here") && w[1].contains("unknown brief field 'mood'"), "{w:?}");
        assert!(b.is_empty());
    }

    #[test]
    fn references_get_stable_ids() {
        let mut b = Brief::default();
        let ids = b.add_references(vec![reference(&json!({"note": "Calm"})).unwrap(), reference(&json!({"note": "Bold"})).unwrap()]);
        assert_eq!(ids, ["r1", "r2"]);
        assert_eq!(b.remove(&["r1".into()]), 1);
        assert_eq!(b.add_references(vec![reference(&json!({"id": "r2", "note": "Dup"})).unwrap()]), ["r3"]);
        assert!(reference(&json!({"tag": "layout"})).is_err());
        let text = b.summary();
        assert!(text.contains("References (2):\n  r2 (link) Bold\n  r3 (link) Dup"), "{text}");
    }
}
