//! Generated pages: "Design system" (variables per mode, text styles, spacing, radius,
//! shadows) and "Icônes" (icons used by the maquette and icon components). They are built
//! from the maquette's data at render time, so they are always up to date.

use crate::store::Project;
use crate::tokens_export::category;
use crate::vars::{Modes, Vars};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const MUTED: &str = "#6b7280";
const LINE: &str = "#ececec";

struct Ids(std::cell::Cell<u32>);

impl Ids {
    fn new() -> Ids {
        Ids(std::cell::Cell::new(0))
    }
    fn next(&self) -> String {
        self.0.set(self.0.get() + 1);
        format!("g{}", self.0.get())
    }
}

fn text(ids: &Ids, t: &str, size: f32, weight: u16, color: &str) -> Value {
    json!({"id": ids.next(), "type": "text", "text": t, "size": size, "weight": weight, "color": color})
}

fn panel(ids: &Ids, title: &str, subtitle: &str, children: Vec<Value>) -> Value {
    let mut kids = vec![json!({"id": ids.next(), "type": "frame", "name": "Header", "layout": "column", "gap": 4, "children": [
        text(ids, title, 20.0, 700, "#111827"),
        text(ids, subtitle, 13.0, 400, MUTED),
    ]})];
    kids.extend(children);
    json!({"id": ids.next(), "type": "frame", "name": title, "layout": "column", "gap": 20, "padding": 32,
           "w": "fill", "radius": 16, "fill": "#ffffff", "stroke": "1 #e5e7eb", "align": "stretch", "children": kids})
}

fn row(ids: &Ids, cells: Vec<Value>) -> Value {
    json!({"id": ids.next(), "type": "frame", "layout": "row", "align": "center", "padding": [10, 0],
           "stroke": {"width": 1, "color": LINE, "sides": ["bottom"]}, "children": cells})
}

fn cell(ids: &Ids, w: f32, children: Vec<Value>) -> Value {
    json!({"id": ids.next(), "type": "frame", "w": w, "layout": "row", "gap": 10, "align": "center", "clip": false, "children": children})
}

fn show(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => {
            let x = n.as_f64().unwrap_or(0.0);
            if x.fract() == 0.0 { format!("{}", x as i64) } else { format!("{x}") }
        }
        Value::Bool(b) => if *b { "vrai".into() } else { "faux".into() },
        other => other.to_string(),
    }
}

pub fn design_system(p: &Project) -> Vec<Value> {
    let ids = Ids::new();
    let vars = Vars::new(&p.variables);
    let total: usize = p.variables.iter().map(|c| c.vars.len()).sum();
    let mut sections = vec![json!({"id": ids.next(), "type": "frame", "name": "Titre", "layout": "column", "gap": 6, "children": [
        text(&ids, "Design system", 36.0, 800, "#111827"),
        text(&ids, &format!("{} · {} variable(s) dans {} collection(s) · {} style(s) de texte", p.name, total, p.variables.len(), p.styles.text.len()), 14.0, 400, MUTED),
    ]})];

    let mut spacing = vec![];
    let mut radius = vec![];
    let mut shadows = vec![];
    for c in &p.variables {
        // One table per collection: a column per mode, like Figma's variables table.
        let mut header = vec![cell(&ids, 300.0, vec![text(&ids, "Variable", 12.0, 600, MUTED)])];
        for m in &c.modes {
            header.push(cell(&ids, 240.0, vec![text(&ids, m, 12.0, 600, MUTED)]));
        }
        let mut rows = vec![row(&ids, header)];
        for (name, def) in &c.vars {
            let ty = vars.type_of(name);
            let cat = category(name, ty, vars.scope_of(name).as_deref());
            let mut cells = vec![cell(&ids, 300.0, vec![text(&ids, &format!("$${name}"), 13.0, 500, "#111827")])];
            for m in &c.modes {
                let raw = Vars::raw(def, c, m);
                let mut modes = Modes::new();
                modes.insert(c.name.to_ascii_lowercase(), m.clone());
                let resolved = vars.resolve(name, &modes).unwrap_or(Value::Null);
                let mut label = show(&raw);
                if raw != resolved {
                    label = format!("{label} → {}", show(&resolved));
                }
                let mut kids = vec![];
                if ty == "color" {
                    kids.push(json!({"id": ids.next(), "type": "rect", "w": 28, "h": 28, "radius": 7, "fill": format!("${name}"), "stroke": "1 #0000001f"}));
                }
                kids.push(json!({"id": ids.next(), "type": "text", "text": label.replace('$', "$$"), "size": 12, "color": "#374151", "w": "fill", "maxLines": 1}));
                let mut cellv = cell(&ids, 240.0, kids);
                cellv["modes"] = json!({c.name.clone(): m});
                cells.push(cellv);
            }
            rows.push(row(&ids, cells));
            match (cat, ty) {
                (Some("spacing"), "number") => spacing.push(name.clone()),
                (Some("radius"), "number") => radius.push(name.clone()),
                (Some("shadow"), _) => shadows.push(name.clone()),
                _ => {}
            }
        }
        let sub = format!("{} variable(s) · modes : {}", c.vars.len(), c.modes.join(", "));
        sections.push(panel(&ids, &format!("Variables · {}", c.name), &sub, rows));
    }

    if !p.styles.text.is_empty() {
        let mut rows = vec![];
        for (name, st) in &p.styles.text {
            let mut st = st.clone();
            if let (Some(o), Some(Value::Object(def))) = (st.as_object_mut(), p.styles.text.get("default")) {
                for (k, v) in def {
                    o.entry(k.clone()).or_insert_with(|| v.clone());
                }
            }
            vars.apply(&mut st, &Modes::new());
            let g = |k: &str| st.get(k).map(show);
            let spec = [
                g("font").unwrap_or_else(|| "police par défaut".into()),
                format!("{} / {}", g("size").unwrap_or_else(|| "16".into()), g("lineHeight").unwrap_or_else(|| "auto".into())),
                g("weight").unwrap_or_else(|| "400".into()),
            ]
            .join(" · ");
            let sample = json!({"id": ids.next(), "type": "text", "text": "Portez ce vieux whisky au juge blond", "textStyle": name, "w": "fill", "maxLines": 1});
            rows.push(row(&ids, vec![
                cell(&ids, 200.0, vec![text(&ids, name, 13.0, 600, "#111827")]),
                json!({"id": ids.next(), "type": "frame", "w": "fill", "layout": "row", "clip": false, "children": [sample]}),
                cell(&ids, 260.0, vec![text(&ids, &spec, 12.0, 400, MUTED)]),
            ]));
        }
        sections.push(panel(&ids, "Typographie", "Styles de texte (textStyle)", rows));
    }

    if !spacing.is_empty() {
        let rows = spacing
            .iter()
            .map(|n| {
                let bar = json!({"id": ids.next(), "type": "rect", "w": format!("${n}"), "h": 12, "radius": 3, "fill": "#6366f1", "maxW": 600});
                row(&ids, vec![cell(&ids, 200.0, vec![text(&ids, &format!("$${n}"), 13.0, 500, "#111827")]), bar])
            })
            .collect();
        sections.push(panel(&ids, "Espacements", "Variables d'espacement", rows));
    }
    if !radius.is_empty() {
        let tiles: Vec<Value> = radius
            .iter()
            .map(|n| {
                json!({"id": ids.next(), "type": "frame", "layout": "column", "gap": 8, "align": "center", "children": [
                    {"id": ids.next(), "type": "rect", "w": 72, "h": 72, "radius": format!("${n}"), "fill": "#eef2ff", "stroke": "1.5 #a5b4fc"},
                    text(&ids, &format!("$${n}"), 12.0, 500, "#374151")
                ]})
            })
            .collect();
        let grid = json!({"id": ids.next(), "type": "frame", "layout": "row", "wrap": true, "gap": 24, "children": tiles});
        sections.push(panel(&ids, "Rayons", "Variables de rayon", vec![grid]));
    }
    if !shadows.is_empty() {
        let tiles: Vec<Value> = shadows
            .iter()
            .map(|n| {
                json!({"id": ids.next(), "type": "frame", "layout": "column", "gap": 12, "align": "center", "padding": 12, "children": [
                    {"id": ids.next(), "type": "rect", "w": 140, "h": 90, "radius": 12, "fill": "#ffffff", "shadow": format!("${n}")},
                    text(&ids, &format!("$${n}"), 12.0, 500, "#374151")
                ]})
            })
            .collect();
        let grid = json!({"id": ids.next(), "type": "frame", "layout": "row", "wrap": true, "gap": 24, "padding": [8, 8, 16, 8], "fill": "#f9fafb", "radius": 12, "children": tiles});
        sections.push(panel(&ids, "Ombres", "Variables d'ombre", vec![grid]));
    }
    if p.variables.is_empty() && p.styles.text.is_empty() {
        sections.push(panel(&ids, "Aucune variable pour l'instant", "Les variables (couleurs, espacements, rayons…) et les styles de texte de la maquette apparaîtront ici.", vec![]));
    }
    vec![json!({"id": ids.next(), "type": "frame", "name": "Design system", "x": 0, "y": 0, "w": 1200, "layout": "column", "gap": 40,
                "align": "stretch", "clip": false, "children": sections})]
}

/// Lucide icon names used anywhere in the maquette (icon layers, props, overrides).
fn used_icons(p: &Project) -> BTreeSet<String> {
    fn walk(v: &Value, key: Option<&str>, out: &mut BTreeSet<String>) {
        match v {
            Value::Object(o) => {
                for (k, x) in o {
                    walk(x, Some(k), out);
                }
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, key, out)),
            Value::String(s) => {
                let is_icon_key = key.map(|k| k == "icon" || k.to_ascii_lowercase().contains("icon")).unwrap_or(false);
                if is_icon_key && !s.starts_with('{') && crate::icons::get(s).is_some() {
                    out.insert(s.clone());
                }
            }
            _ => {}
        }
    }
    let mut out = BTreeSet::new();
    for pg in p.pages.iter().filter(|pg| !pg.generated()) {
        for c in &pg.children {
            walk(c, None, &mut out);
        }
    }
    out
}

pub fn icons(p: &Project) -> Vec<Value> {
    let ids = Ids::new();
    let used = used_icons(p);
    let lib = p.components();
    let icon_mains: Vec<(String, String)> = lib
        .iter()
        .filter(|(k, m)| m[0].get("component").and_then(Value::as_str) == Some(k.as_str()) && k.to_lowercase().contains("icon"))
        .flat_map(|(k, mains)| {
            mains.iter().filter_map(move |m| {
                let id = m.get("id").and_then(Value::as_str)?.to_string();
                let variant = m.get("variant").and_then(Value::as_object).map(|v| v.values().map(show).collect::<Vec<_>>().join(", ")).unwrap_or_default();
                Some((id, if variant.is_empty() { k.clone() } else { format!("{k} · {variant}") }))
            })
        })
        .collect();
    let tile = |ids: &Ids, content: Value, label: &str| {
        json!({"id": ids.next(), "type": "frame", "w": 132, "h": 104, "radius": 12, "fill": "#ffffff", "stroke": "1 #e5e7eb",
               "layout": "column", "gap": 10, "align": "center", "justify": "center", "padding": [12, 8], "children": [
                   content,
                   {"id": ids.next(), "type": "text", "text": label, "size": 11, "color": MUTED, "w": "fill", "align": "center", "maxLines": 2}
               ]})
    };
    let mut sections = vec![json!({"id": ids.next(), "type": "frame", "name": "Titre", "layout": "column", "gap": 6, "children": [
        text(&ids, "Icônes", 36.0, 800, "#111827"),
        text(&ids, &format!("{} icône(s) Lucide utilisée(s) · {} composant(s) d'icône", used.len(), icon_mains.len()), 14.0, 400, MUTED),
    ]})];
    if !icon_mains.is_empty() {
        let tiles: Vec<Value> = icon_mains
            .iter()
            .map(|(id, label)| {
                let inst = json!({"id": ids.next(), "of": id});
                tile(&ids, inst, label)
            })
            .collect();
        let grid = json!({"id": ids.next(), "type": "frame", "layout": "row", "wrap": true, "gap": 12, "children": tiles});
        sections.push(panel(&ids, "Composants d'icônes", "Composants dont le nom contient « icon »", vec![grid]));
    }
    if !used.is_empty() {
        let tiles: Vec<Value> = used
            .iter()
            .map(|name| {
                let icon = json!({"id": ids.next(), "icon": name, "size": 24, "color": "#111827"});
                tile(&ids, icon, name)
            })
            .collect();
        let grid = json!({"id": ids.next(), "type": "frame", "layout": "row", "wrap": true, "gap": 12, "children": tiles});
        sections.push(panel(&ids, "Icônes Lucide utilisées", "Bibliothèque intégrée (2 400+ icônes) — {\"icon\": \"nom\"}", vec![grid]));
    }
    if used.is_empty() && icon_mains.is_empty() {
        sections.push(panel(&ids, "Aucune icône pour l'instant", "Les icônes utilisées par la maquette et les composants d'icône apparaîtront ici.", vec![]));
    }
    vec![json!({"id": ids.next(), "type": "frame", "name": "Icônes", "x": 0, "y": 0, "w": 1200, "layout": "column", "gap": 40,
                "align": "stretch", "clip": false, "children": sections})]
}
