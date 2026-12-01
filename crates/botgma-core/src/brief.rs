//! The maquette's brief: what the app is for, who uses it, its key flows and rules, and the
//! design direction (mood, palette, fonts, inspiration images). It lives in `maquette.json`,
//! the generated Moodboard page shows it, and agents read and write it with the `brief` MCP
//! tool, so the intent behind the screens travels with the maquette.

use crate::model::{Tokens, parse_color};
use crate::store::Store;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
pub struct Brief {
    /// What the app is for: the problem it solves, its promise.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub goal: String,
    /// Who uses it, in which context.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub audience: String,
    /// Key user journeys, in order of importance.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flows: Vec<String>,
    /// Business rules and behaviours the screens must follow.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
    /// Design direction: tone, mood, what the design should feel like.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub direction: String,
    /// Mood words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
    /// What the design must avoid.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub avoid: Vec<String>,
    /// Palette ideas (not variables yet: the design system turns them into variables).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<Swatch>,
    /// Font ideas with their role.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fonts: Vec<FontPick>,
    /// Inspiration: images (screens, photos, textures, illustrations…) or links.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<Reference>,
    /// Graphic directions the agent proposes at the start (at least three): each a type screen
    /// of the project; the user ticks one in the Moodboard, the design system follows it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub directions: Vec<Direction>,
}

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
pub struct Direction {
    /// "d1", "d2"… stable, like references.
    pub id: String,
    /// E.g. "A · Neo-brutal".
    pub name: String,
    /// The style in a few words (palette, fonts, shapes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The type screen: the project's key screen in this style, showing every kind of element
    /// (titles, text, numbers, badges, cards, a field, buttons, navigation), as nodes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<Value>,
    /// Ticked by the user in the Moodboard (one at most).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chosen: bool,
}

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
pub struct Swatch {
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
pub struct FontPick {
    pub family: String,
    /// What it is for: titles, body, numbers…
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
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
pub const FIELDS: &[&str] = &[
    "goal", "audience", "flows", "rules", "direction", "keywords", "avoid", "colors", "fonts", "references", "directions",
];

impl Brief {
    pub fn is_empty(&self) -> bool {
        *self == Brief::default()
    }

    /// Merge fields from `o`: each given field replaces the current one, null clears it.
    /// Reference images must already be imported (see [`import_references`]). Returns
    /// warnings (bad colors, unknown fields).
    pub fn set(&mut self, o: &Map<String, Value>) -> Result<Vec<String>, String> {
        self.apply(o, false)
    }

    /// Like [`Brief::set`], but list fields (flows, rules, keywords, avoid, colors, fonts,
    /// references) get the given items appended instead of replaced.
    pub fn add(&mut self, o: &Map<String, Value>) -> Result<Vec<String>, String> {
        self.apply(o, true)
    }

    fn apply(&mut self, o: &Map<String, Value>, append: bool) -> Result<Vec<String>, String> {
        fn put<T>(field: &mut Vec<T>, items: Vec<T>, append: bool) {
            if !append {
                field.clear();
            }
            field.extend(items);
        }
        let mut warnings = vec![];
        for (k, v) in o {
            let v = if v.is_null() { None } else { Some(v) };
            match k.as_str() {
                "goal" => self.goal = text(v, k)?,
                "audience" => self.audience = text(v, k)?,
                "direction" => self.direction = text(v, k)?,
                "flows" => put(&mut self.flows, lines(v, k)?, append),
                "rules" => put(&mut self.rules, lines(v, k)?, append),
                "keywords" => put(&mut self.keywords, lines(v, k)?, append),
                "avoid" => put(&mut self.avoid, lines(v, k)?, append),
                "colors" => put(&mut self.colors, list(v, k, |x| swatch(x, &mut warnings))?, append),
                "fonts" => put(&mut self.fonts, list(v, k, font)?, append),
                "references" => {
                    if !append {
                        self.references.clear();
                    }
                    self.add_references(references(v)?);
                }
                "directions" => {
                    if !append {
                        self.directions.clear();
                    }
                    for d in list(v, k, direction)? {
                        let id = self.next_id('d', self.directions.iter().map(|d| d.id.as_str()));
                        self.directions.push(Direction { id, ..d });
                    }
                }
                _ if ["project", "action", "ids"].contains(&k.as_str()) => {}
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
                r.id = self.next_id('r', self.references.iter().map(|r| r.id.as_str()));
            }
            ids.push(r.id.clone());
            self.references.push(r);
        }
        ids
    }

    /// Remove references by id; returns how many were removed.
    /// Removes references and directions by id. Returns how many were removed.
    pub fn remove(&mut self, ids: &[String]) -> usize {
        let before = self.references.len() + self.directions.len();
        self.references.retain(|r| !ids.contains(&r.id));
        self.directions.retain(|d| !ids.contains(&d.id));
        before - self.references.len() - self.directions.len()
    }

    /// Ticks a direction (the user's choice in the Moodboard; the others stay, unticked).
    /// Returns its name.
    pub fn choose(&mut self, id: &str) -> Result<String, String> {
        let name = self.directions.iter().find(|d| d.id == id).map(|d| d.name.clone()).ok_or_else(|| format!("no direction {id}"))?;
        for d in &mut self.directions {
            d.chosen = d.id == id;
        }
        Ok(name)
    }

    /// The next free id with this prefix: "r3", "d2"…
    fn next_id<'a>(&self, prefix: char, used: impl Iterator<Item = &'a str>) -> String {
        let max = used.filter_map(|id| id.strip_prefix(prefix).and_then(|n| n.parse::<u32>().ok())).max().unwrap_or(0);
        format!("{prefix}{}", max + 1)
    }

    /// Compact text for agents: one line per field, lists inline when short.
    pub fn summary(&self) -> String {
        let mut out = String::new();
        let mut line = |label: &str, value: String| {
            if !value.is_empty() {
                out += &format!("{label}: {value}\n");
            }
        };
        line("Goal", self.goal.clone());
        line("Audience", self.audience.clone());
        line("Flows", numbered(&self.flows));
        line("Rules", bulleted(&self.rules));
        line("Direction", self.direction.clone());
        line("Keywords", self.keywords.join(", "));
        line("Avoid", self.avoid.join("; "));
        line(
            "Colors",
            self.colors
                .iter()
                .map(|c| match &c.name {
                    Some(n) => format!("{n} {}", c.color),
                    None => c.color.clone(),
                })
                .collect::<Vec<_>>()
                .join(", "),
        );
        line(
            "Fonts",
            self.fonts
                .iter()
                .map(|f| match &f.role {
                    Some(r) => format!("{} ({r})", f.family),
                    None => f.family.clone(),
                })
                .collect::<Vec<_>>()
                .join(", "),
        );
        if !self.directions.is_empty() {
            out += &format!("Directions ({}):\n", self.directions.len());
            for d in &self.directions {
                let mut l = format!("  {} {}", d.id, d.name);
                if d.chosen {
                    l += " (chosen by the user: build the design system from it)";
                }
                if let Some(n) = &d.note {
                    l += &format!(" — {n}");
                }
                if d.screen.is_none() {
                    l += " [no type screen yet]";
                }
                out += &l;
                out.push('\n');
            }
        }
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

fn numbered(items: &[String]) -> String {
    items.iter().enumerate().map(|(i, s)| format!("{}. {s}", i + 1)).collect::<Vec<_>>().join(" ")
}

fn bulleted(items: &[String]) -> String {
    items.join("; ")
}

fn text(v: Option<&Value>, k: &str) -> Result<String, String> {
    match v {
        None => Ok(String::new()),
        Some(Value::String(s)) => Ok(s.trim().to_string()),
        Some(Value::Array(a)) => Ok(lines(Some(&Value::Array(a.clone())), k)?.join("\n")),
        Some(other) => Err(format!("'{k}' must be text, got {other}")),
    }
}

/// A list of strings: an array, or one string with one item per line.
fn lines(v: Option<&Value>, k: &str) -> Result<Vec<String>, String> {
    let items: Vec<String> = match v {
        None => vec![],
        Some(Value::String(s)) => s.lines().map(str::to_string).collect(),
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| x.as_str().map(str::to_string).ok_or_else(|| format!("'{k}' items must be text, got {x}")))
            .collect::<Result<_, _>>()?,
        Some(other) => return Err(format!("'{k}' must be a list of text, got {other}")),
    };
    Ok(items
        .into_iter()
        .map(|s| s.trim().trim_start_matches(['-', '•', '*']).trim().to_string())
        .filter(|s| !s.is_empty())
        .collect())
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

/// "#c2410c", "Terracotta #c2410c" or {"color", "name"}.
fn swatch(v: &Value, warnings: &mut Vec<String>) -> Result<Swatch, String> {
    let s = match v {
        Value::String(s) => {
            let s = s.trim();
            match s.rsplit_once(char::is_whitespace) {
                Some((name, color)) if parse_color(color, &Tokens::default()).is_ok() => {
                    Swatch { color: color.to_string(), name: Some(name.trim().to_string()) }
                }
                _ => Swatch { color: s.to_string(), name: None },
            }
        }
        Value::Object(o) => Swatch {
            color: opt(o, "color").ok_or("each color needs a 'color'")?,
            name: opt(o, "name"),
        },
        other => return Err(format!("bad color {other}: use \"#c2410c\", \"Terracotta #c2410c\" or {{\"color\",\"name\"}}")),
    };
    if parse_color(&s.color, &Tokens::default()).is_err() {
        warnings.push(format!("'{}' is not a color (#rgb, #rrggbb, rgb(), hsl() or a CSS name)", s.color));
    }
    Ok(s)
}

/// "Inter", "Fraunces (titles)" or {"family", "role"}.
fn font(v: &Value) -> Result<FontPick, String> {
    match v {
        Value::String(s) => {
            let s = s.trim();
            Ok(match s.strip_suffix(')').and_then(|r| r.split_once(" (")) {
                Some((family, role)) => FontPick { family: family.trim().into(), role: Some(role.trim().into()) },
                None => FontPick { family: s.into(), role: None },
            })
        }
        Value::Object(o) => Ok(FontPick { family: opt(o, "family").ok_or("each font needs a 'family'")?, role: opt(o, "role") }),
        other => Err(format!("bad font {other}: use \"Inter\", \"Fraunces (titles)\" or {{\"family\",\"role\"}}")),
    }
}

/// References given to `set` / `add`: one or a list (see [`reference`]).
/// A direction from an agent: `{"name", "note"?, "screen"?: {node}}`.
fn direction(v: &Value) -> Result<Direction, String> {
    let o = v.as_object().ok_or("a direction is an object: {\"name\", \"note\", \"screen\": {node}}")?;
    let name = o.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty()).ok_or("a direction needs a 'name'")?;
    let screen = match o.get("screen") {
        None | Some(Value::Null) => None,
        Some(s @ Value::Object(_)) => Some(s.clone()),
        Some(_) => return Err(format!("direction '{name}': 'screen' is a node, e.g. {{\"type\":\"frame\",\"children\":[…]}}")),
    };
    Ok(Direction {
        id: String::new(),
        name: name.to_string(),
        note: o.get("note").and_then(Value::as_str).map(str::to_string),
        screen,
        chosen: false,
    })
}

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
    fn directions_to_choose_from() {
        let mut b = Brief::default();
        let screen = json!({"type": "frame", "name": "Expenses", "w": 240, "children": [{"type": "text", "text": "Expenses"}]});
        b.add(json!({"directions": [{"name": "A · Neo-brutal", "note": "ink and lime", "screen": screen}, {"name": "B · Soft"}]}).as_object().unwrap()).unwrap();
        b.add(json!({"directions": [{"name": "C · Pastel"}]}).as_object().unwrap()).unwrap();
        assert_eq!(b.directions.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), ["d1", "d2", "d3"]);
        assert_eq!(b.directions[0].screen.as_ref().unwrap()["name"], "Expenses");
        // The user ticks one; ticking another moves the tick, the others stay.
        assert_eq!(b.choose("d2").unwrap(), "B · Soft");
        assert_eq!(b.choose("d1").unwrap(), "A · Neo-brutal");
        assert_eq!(b.directions.iter().filter(|d| d.chosen).count(), 1);
        assert!(b.choose("d9").is_err());
        let summary = b.summary();
        assert!(summary.contains("d1 A · Neo-brutal (chosen by the user"), "{summary}");
        assert!(summary.contains("d3 C · Pastel [no type screen yet]"), "{summary}");
        // Bad input says what a direction is.
        assert!(b.add(json!({"directions": [{"note": "x"}]}).as_object().unwrap()).is_err());
        assert!(b.add(json!({"directions": [{"name": "D", "screen": "big"}]}).as_object().unwrap()).is_err());
        assert_eq!(b.remove(&["d3".into()]), 1);
        assert_eq!(b.directions.len(), 2);
    }

    #[test]
    fn set_merges_and_parses_short_forms() {
        let mut b = Brief::default();
        let w = set(&mut b, json!({
            "goal": "Split expenses between friends",
            "flows": "- Add an expense\n- Settle up",
            "colors": ["Terracotta #c2410c", "#f5e6d3", {"color": "nope"}],
            "fonts": ["Fraunces (titles)", "Inter"],
            "keywords": ["warm", "playful"],
        }));
        assert_eq!(b.flows, ["Add an expense", "Settle up"]);
        assert_eq!(b.colors[0], Swatch { color: "#c2410c".into(), name: Some("Terracotta".into()) });
        assert_eq!(b.colors[1].name, None);
        assert_eq!(b.fonts[0], FontPick { family: "Fraunces".into(), role: Some("titles".into()) });
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(w[0].contains("'nope' is not a color"));

        // Given fields replace, others stay; null clears.
        set(&mut b, json!({"goal": null, "audience": "Students"}));
        assert_eq!((b.goal.as_str(), b.audience.as_str(), b.keywords.len()), ("", "Students", 2));
        assert!(set(&mut b, json!({"mood": "x"}))[0].contains("unknown brief field 'mood'"));
        assert!(b.set(json!({"flows": 3}).as_object().unwrap()).is_err());

        // add appends to lists and still replaces text.
        b.add(json!({"keywords": "calm", "audience": "Couples"}).as_object().unwrap()).unwrap();
        assert_eq!((b.keywords.join(","), b.audience.as_str()), ("warm,playful,calm".into(), "Couples"));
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

    #[test]
    fn summary_skips_empty_fields() {
        let mut b = Brief::default();
        assert_eq!(b.summary(), "");
        set(&mut b, json!({"goal": "G", "flows": ["A", "B"], "fonts": ["Inter (body)"]}));
        assert_eq!(b.summary(), "Goal: G\nFlows: 1. A 2. B\nFonts: Inter (body)\n");
    }
}
