//! Generated pages: "Inspiration" (the inspiration images), "Design system" (variables per mode,
//! text styles, spacing, radius, shadows; the app's Library shows it as a bento) and "Icons"
//! (icons used by the maquette and icon components). They are built from the maquette's data at
//! render time, so they are always up to date.

use crate::store::Project;
use crate::tokens_export::category;
use crate::vars::{Modes, Vars};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const MUTED: &str = "#6b7280";
const LINE: &str = "#ececec";

/// Ids of a generated page's layers, `g<page><n>`: one letter per page (`d` Design system, `l`
/// its bento in the Library, `i` Icons, `r` Inspiration), so that the layers of two generated
/// pages never share an id.
struct Ids(char, std::cell::Cell<u32>);

impl Ids {
    fn new(page: char) -> Ids {
        Ids(page, std::cell::Cell::new(0))
    }
    fn next(&self) -> String {
        self.1.set(self.1.get() + 1);
        format!("g{}{}", self.0, self.1.get())
    }
}

fn text(ids: &Ids, t: &str, size: f32, weight: u16, color: &str) -> Value {
    json!({"id": ids.next(), "type": "text", "text": t, "size": size, "weight": weight, "color": color})
}

/// A white card, named for its canvas title (no heading inside: the canvas labels it).
fn card(ids: &Ids, name: &str, w: f32, children: Vec<Value>) -> Value {
    json!({"id": ids.next(), "type": "frame", "name": name, "w": w, "layout": "column", "gap": 16, "padding": 28,
           "radius": 16, "fill": "#ffffff", "stroke": "1 #e5e7eb", "align": "stretch", "clip": false, "children": children})
}

/// Cards stacked in columns side by side (unnamed sections: each card gets its own title).
fn columns(ids: &Ids, cols: Vec<(f32, Vec<Value>)>) -> Vec<Value> {
    let mut x = 0.0;
    let mut out = vec![];
    for (w, cards) in cols.into_iter().filter(|(_, c)| !c.is_empty()) {
        out.push(json!({"id": ids.next(), "type": "section", "name": "", "x": x, "y": 0, "w": w,
                        "layout": "column", "gap": 72, "align": "stretch", "children": cards}));
        x += w + 120.0;
    }
    out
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
        Value::Bool(b) => if *b { "true".into() } else { "false".into() },
        other => other.to_string(),
    }
}

pub fn design_system(p: &Project) -> Vec<Value> {
    let ids = Ids::new('d');
    let vars = Vars::new(&p.variables);
    let modes_of = |c: &crate::store::Collection, m: &str| {
        let mut modes = Modes::new();
        modes.insert(c.name.to_ascii_lowercase(), m.to_string());
        modes
    };
    let value_label = |c: &crate::store::Collection, name: &str, def: &Value, m: &str| {
        let raw = Vars::raw(def, c, m);
        let resolved = vars.resolve(name, &modes_of(c, m)).unwrap_or(Value::Null);
        if raw != resolved { format!("{} → {}", show(&raw), show(&resolved)) } else { show(&raw) }
    };
    // Values in every mode, named when they differ: "mobile 24 · tablet 48 · desktop 64".
    let mode_values = |c: &crate::store::Collection, name: &str, def: &Value| {
        let values: Vec<String> = c.modes.iter().map(|m| value_label(c, name, def, m)).collect();
        if values.windows(2).all(|w| w[0] == w[1]) {
            return values.into_iter().next().unwrap_or_default();
        }
        c.modes.iter().zip(values).map(|(m, v)| format!("{m} {v}")).collect::<Vec<_>>().join(" · ")
    };

    let mut color_cards = vec![];
    let mut color_width: f32 = 0.0;
    let (mut spacing, mut radius, mut shadows, mut others) = (vec![], vec![], vec![], vec![]);
    for c in &p.variables {
        let mut rows = vec![];
        for (name, def) in &c.vars {
            let ty = vars.type_of(name);
            if ty == "color" {
                let mut cells = vec![cell(&ids, 260.0, vec![text(&ids, &format!("$${name}"), 13.0, 500, "#111827")])];
                for m in &c.modes {
                    let swatch = json!({"id": ids.next(), "type": "rect", "w": 28, "h": 28, "radius": 7, "fill": format!("${name}"), "stroke": "1 #0000001f"});
                    let label = json!({"id": ids.next(), "type": "text", "text": value_label(c, name, def, m).replace('$', "$$"), "size": 12, "color": "#374151", "w": "fill", "maxLines": 1});
                    let mut cellv = cell(&ids, 200.0, vec![swatch, label]);
                    cellv["modes"] = json!({c.name.clone(): m});
                    cells.push(cellv);
                }
                rows.push(row(&ids, cells));
                continue;
            }
            // Tailwind's defaults need no definition: only the changes show.
            let changed = c.modes.iter().any(|m| {
                let v = vars.resolve(name, &modes_of(c, m)).unwrap_or(Value::Null);
                !crate::tailwind::is_default(name, &v)
            });
            if !changed {
                continue;
            }
            match (category(name, ty, vars.scope_of(name).as_deref()), ty) {
                (Some("spacing"), "number") => spacing.push((name.clone(), (c.modes.len() > 1).then(|| mode_values(c, name, def)))),
                (Some("radius"), "number") => radius.push(name.clone()),
                (Some("shadow"), _) => shadows.push(name.clone()),
                _ => others.push((c, name.clone(), def.clone())),
            }
        }
        if !rows.is_empty() {
            let mut header = vec![cell(&ids, 260.0, vec![])];
            for m in &c.modes {
                header.push(cell(&ids, 200.0, vec![text(&ids, m, 12.0, 600, MUTED)]));
            }
            rows.insert(0, row(&ids, header));
            color_width = color_width.max(56.0 + 260.0 + 200.0 * c.modes.len() as f32);
            color_cards.push((format!("Colors · {}", c.name), rows));
        }
    }
    // One column, its cards as wide as the widest: colors, typography, then the other tokens.
    let width = color_width.max(960.0);
    let mut cards: Vec<Value> = color_cards.into_iter().map(|(name, rows)| card(&ids, &name, width, rows)).collect();

    if !p.styles.text.is_empty() {
        let mut rows = vec![];
        // Each device page: its label, kind and variable modes.
        let device_pages: Vec<(&str, &str, Modes)> = crate::vars::devices()
            .map(|d| (crate::store::media_label(d).unwrap_or(d), d, crate::vars::device_modes(&p.variables, Some(d))))
            .collect();
        for (name, st) in &p.styles.text {
            // Size / line height · weight on each device page (its overrides and device modes):
            // the `default` style then this one, each resolved for the device, as the canvas does.
            if !st.is_object() {
                continue;
            }
            let on = |device: Option<&str>, modes: &Modes| {
                let mut st = Value::Object(crate::layout::effective_text_style(&p.styles.text, Some(name), device));
                vars.apply(&mut st, modes);
                let g = |k: &str| st.get(k).map(show);
                let font = g("font").unwrap_or_else(|| "default font".into());
                let size = format!("{} / {}", g("size").unwrap_or_else(|| "16".into()), g("lineHeight").unwrap_or_else(|| "auto".into()));
                (font, format!("{size} · {}", g("weight").unwrap_or_else(|| "400".into())))
            };
            let (font, base) = on(None, &Modes::new());
            let devices: Vec<(&str, String)> = device_pages.iter().map(|(label, d, modes)| (*label, on(Some(d), modes).1)).collect();
            let spec = if devices.iter().all(|(_, v)| *v == base) {
                format!("{font} · {base}")
            } else {
                std::iter::once(font).chain(devices.iter().map(|(d, v)| format!("{d} · {v}"))).collect::<Vec<_>>().join("\n")
            };
            let sample = json!({"id": ids.next(), "type": "text", "text": "The quick brown fox jumps over the lazy dog", "textStyle": name, "w": "fill", "maxLines": 1});
            rows.push(row(&ids, vec![
                cell(&ids, 160.0, vec![text(&ids, name, 13.0, 600, "#111827")]),
                json!({"id": ids.next(), "type": "frame", "w": "fill", "layout": "row", "clip": false, "children": [sample]}),
                cell(&ids, 220.0, vec![text(&ids, &spec, 12.0, 400, MUTED)]),
            ]));
        }
        cards.push(card(&ids, "Typography", width, rows));
    }

    if !spacing.is_empty() {
        let rows = spacing
            .iter()
            .map(|(n, values)| {
                let bar = json!({"id": ids.next(), "type": "rect", "w": format!("${n}"), "h": 12, "radius": 3, "fill": "#6366f1", "maxW": 300});
                let name = cell(&ids, 160.0, vec![text(&ids, &format!("$${n}"), 13.0, 500, "#111827")]);
                let Some(values) = values else { return row(&ids, vec![name, bar]) };
                let label = json!({"id": ids.next(), "type": "text", "text": values.replace('$', "$$"), "size": 12, "color": "#374151"});
                row(&ids, vec![name, json!({"id": ids.next(), "type": "frame", "layout": "row", "gap": 12, "align": "center", "clip": false, "children": [bar, label]})])
            })
            .collect();
        cards.push(card(&ids, "Spacing", width, rows));
    }
    if !radius.is_empty() {
        let tiles: Vec<Value> = radius
            .iter()
            .map(|n| {
                json!({"id": ids.next(), "type": "frame", "layout": "column", "gap": 8, "align": "center", "children": [
                    {"id": ids.next(), "type": "rect", "w": 64, "h": 64, "radius": format!("${n}"), "fill": "#eef2ff", "stroke": "1.5 #a5b4fc"},
                    text(&ids, &format!("$${n}"), 12.0, 500, "#374151")
                ]})
            })
            .collect();
        let grid = json!({"id": ids.next(), "type": "frame", "layout": "row", "wrap": true, "gap": 24, "children": tiles});
        cards.push(card(&ids, "Radius", width, vec![grid]));
    }
    if !shadows.is_empty() {
        let tiles: Vec<Value> = shadows
            .iter()
            .map(|n| {
                json!({"id": ids.next(), "type": "frame", "layout": "column", "gap": 12, "align": "center", "padding": 12, "children": [
                    {"id": ids.next(), "type": "rect", "w": 120, "h": 80, "radius": 12, "fill": "#ffffff", "shadow": format!("${n}")},
                    text(&ids, &format!("$${n}"), 12.0, 500, "#374151")
                ]})
            })
            .collect();
        let grid = json!({"id": ids.next(), "type": "frame", "layout": "row", "wrap": true, "gap": 16, "padding": [8, 8, 16, 8], "fill": "#f9fafb", "radius": 12, "children": tiles});
        cards.push(card(&ids, "Shadows", width, vec![grid]));
    }
    if !others.is_empty() {
        let rows = others
            .iter()
            .map(|(c, name, def)| {
                row(&ids, vec![
                    cell(&ids, 200.0, vec![text(&ids, &format!("$${name}"), 13.0, 500, "#111827")]),
                    json!({"id": ids.next(), "type": "text", "text": mode_values(c, name, def).replace('$', "$$"), "size": 12, "color": "#374151", "w": "fill", "maxLines": 1}),
                ])
            })
            .collect();
        cards.push(card(&ids, "Other variables", width, rows));
    }
    cards.push(json!({"id": ids.next(), "type": "text", "name": "Tailwind", "w": width,
        "text": "Spacing, radius, type sizes, weights, line heights, letter spacing, shadows and blur follow Tailwind's defaults; only the changes show here.",
        "size": 12, "color": MUTED}));
    columns(&ids, vec![(width, cards)])
}

/// The Design system as the app's Library shows it: a bento of tiles that show the tokens
/// without their names or values (colors in a column per mode, each text style written in its
/// style, spacing bars, radius and shadow samples, the icons). `design_system` keeps the
/// detailed page for agents.
pub fn library_design_system(p: &Project) -> Vec<Value> {
    let ids = Ids::new('l');
    let vars = Vars::new(&p.variables);
    let tile = |name: &str, body: Vec<Value>| {
        let mut children = vec![text(&ids, name, 11.0, 600, MUTED)];
        children.extend(body);
        json!({"id": ids.next(), "type": "frame", "name": name, "w": "fill", "layout": "column", "gap": 12, "padding": 16,
               "radius": 12, "fill": "#ffffff", "stroke": "1 #e5e7eb", "children": children})
    };
    let frame = |name: &str, layout: &str, gap: f32, children: Vec<Value>| {
        json!({"id": ids.next(), "type": "frame", "name": name, "w": "fill", "layout": layout, "gap": gap, "align": "stretch", "children": children})
    };

    // A column per mode; a collection without a second mode repeats its colors under Dark.
    let color_collections: Vec<(&crate::store::Collection, Vec<&String>)> = p
        .variables
        .iter()
        .map(|c| (c, c.vars.keys().filter(|n| vars.type_of(n) == "color").collect::<Vec<_>>()))
        .filter(|(c, names)| !names.is_empty() && !c.modes.is_empty())
        .collect();
    let several = color_collections.len() > 1;
    let colors: Vec<Value> = color_collections
        .into_iter()
        .map(|(c, names)| {
            let columns: Vec<(&str, &String)> = match c.modes.as_slice() {
                [only] => vec![("Light", only), ("Dark", only)],
                modes => modes.iter().map(|m| (m.as_str(), m)).collect(),
            };
            let labels = columns.iter().map(|(m, _)| json!({"id": ids.next(), "type": "text", "text": literal(m), "size": 11, "color": MUTED, "w": "fill", "transform": "capitalize"}));
            let swatches = names.iter().map(|n| {
                let pair = columns.iter().map(|(_, m)| {
                    json!({"id": ids.next(), "type": "frame", "w": "fill", "h": 24, "radius": 6, "fill": format!("${n}"), "stroke": "1 #0000001f",
                           "modes": {c.name.clone(): m}})
                });
                frame("Pair", "row", 8.0, pair.collect())
            });
            let name = if several { format!("Colors · {}", c.name) } else { "Colors".into() };
            tile(&name, vec![frame("Modes", "row", 8.0, labels.collect()), frame("Swatches", "column", 6.0, swatches.collect())])
        })
        .collect();

    // Each style but `default` (applied to every text), the largest first.
    let size_of = |name: &str| {
        let mut st = Value::Object(crate::layout::effective_text_style(&p.styles.text, Some(name), None));
        vars.apply(&mut st, &Modes::new());
        st.get("size").and_then(Value::as_f64).unwrap_or(16.0)
    };
    let mut by_size: Vec<(f64, &String)> =
        p.styles.text.iter().filter(|(name, st)| st.is_object() && name.as_str() != "default").map(|(name, _)| (size_of(name), name)).collect();
    by_size.sort_by(|a, b| b.0.total_cmp(&a.0));
    let styles: Vec<Value> = by_size
        .into_iter()
        .map(|(_, name)| json!({"id": ids.next(), "type": "text", "text": literal(name), "textStyle": name, "w": "fill", "maxLines": 1}))
        .collect();
    let (mut spacing, mut radius, mut shadows) = (vec![], vec![], vec![]);
    for c in &p.variables {
        for name in c.vars.keys() {
            let ty = vars.type_of(name);
            let token = format!("${name}");
            match (category(name, ty, vars.scope_of(name).as_deref()), ty) {
                (Some("spacing"), "number") => spacing.push(json!({"id": ids.next(), "type": "rect", "w": token, "h": 8, "radius": 2, "fill": "#a5b4fc", "maxW": 172})),
                (Some("radius"), "number") => radius.push(json!({"id": ids.next(), "type": "rect", "w": 28, "h": 28, "radius": token, "fill": "#eef2ff", "stroke": "1.5 #a5b4fc"})),
                (Some("shadow"), _) => shadows.push(json!({"id": ids.next(), "type": "rect", "w": 40, "h": 32, "radius": 8, "fill": "#ffffff", "shadow": token})),
                _ => {}
            }
        }
    }
    let icons: Vec<Value> = icon_components(p)
        .into_iter()
        .map(|(id, _)| json!({"id": ids.next(), "of": id}))
        .chain(used_icons(p).iter().map(|icon| json!({"id": ids.next(), "icon": icon, "size": 18, "color": "#111111"})))
        .collect();
    // A tile of samples, none without any.
    let samples = |name: &str, layout: &str, gap: f32, padding: Value, items: Vec<Value>| {
        (!items.is_empty()).then(|| {
            let row = json!({"id": ids.next(), "type": "frame", "name": "Samples", "w": "fill", "layout": layout, "wrap": layout == "row", "gap": gap,
                             "padding": padding, "clip": false, "children": items});
            tile(name, vec![row])
        })
    };
    let text_styles = (!styles.is_empty()).then(|| tile("Text styles", styles));
    let spacing = samples("Spacing", "column", 6.0, json!(0), spacing);
    let radius = samples("Radius", "row", 8.0, json!(0), radius);
    let shadows = samples("Shadows", "row", 12.0, json!([8, 16, 16, 16]), shadows);
    let icons = samples("Icons", "row", 12.0, json!(0), icons);

    // Tiles side by side, as tall as the tallest; none when every tile is missing.
    let side_by_side = |name: &str, tiles: Vec<Value>| (!tiles.is_empty()).then(|| frame(name, "row", 12.0, tiles));
    let column = |name: &str, tiles: Vec<Value>| (!tiles.is_empty()).then(|| frame(name, "column", 12.0, tiles));
    // The colors beside the text styles and spacing, then radius and shadows, then the icons.
    let top = [column("Colors", colors), column("Right", [text_styles, spacing].into_iter().flatten().collect())];
    let rows: Vec<Value> = [
        side_by_side("Top", top.into_iter().flatten().collect()),
        side_by_side("Bottom", [radius, shadows].into_iter().flatten().collect()),
        icons,
    ]
    .into_iter()
    .flatten()
    .collect();
    if rows.is_empty() {
        return vec![json!({"id": ids.next(), "type": "text", "name": "Design system", "x": 0, "y": 0, "w": 240, "size": 14, "lineHeight": 1.5,
            "color": MUTED, "text": "Tailwind's default colors and type sizes until your agent sets the project's own."})];
    }
    vec![json!({"id": ids.next(), "type": "frame", "name": "Bento", "x": 0, "y": 0, "w": 420, "layout": "column", "gap": 12,
                "align": "stretch", "clip": false, "children": rows})]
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

/// Main components of the icon sets (a name with "icon"): their id and label (the variant's
/// values, else the set's name).
fn icon_components(p: &Project) -> Vec<(String, String)> {
    p.components()
        .iter()
        .filter(|(k, m)| m[0].get("component").and_then(Value::as_str) == Some(k.as_str()) && k.to_lowercase().contains("icon"))
        .flat_map(|(k, mains)| {
            mains.iter().filter_map(move |m| {
                let id = m.get("id").and_then(Value::as_str)?.to_string();
                let variant = m.get("variant").and_then(Value::as_object).map(|v| v.values().map(show).collect::<Vec<_>>().join(", ")).unwrap_or_default();
                Some((id, if variant.is_empty() { k.clone() } else { variant }))
            })
        })
        .collect()
}

pub fn icons(p: &Project) -> Vec<Value> {
    let ids = Ids::new('i');
    let used = used_icons(p);
    let icon_mains = icon_components(p);
    // Plain icons with a short name under each: no cards.
    let tile = |ids: &Ids, content: Value, label: &str| {
        json!({"id": ids.next(), "type": "frame", "w": 88, "layout": "column", "gap": 8, "align": "center", "children": [
            content,
            {"id": ids.next(), "type": "text", "text": label, "size": 10, "color": MUTED, "w": "fill", "align": "center", "maxLines": 1}
        ]})
    };
    let grid = |ids: &Ids, name: &str, x: f32, tiles: Vec<Value>| {
        json!({"id": ids.next(), "type": "frame", "name": name, "x": x, "y": 0, "w": 720, "layout": "row", "wrap": true,
               "gap": 16, "rowGap": 24, "clip": false, "children": tiles})
    };
    let mut out = vec![];
    let mut x = 0.0;
    if !icon_mains.is_empty() {
        let tiles = icon_mains.iter().map(|(id, label)| tile(&ids, json!({"id": ids.next(), "of": id}), label)).collect();
        out.push(grid(&ids, "Icon components", x, tiles));
        x += 840.0;
    }
    if !used.is_empty() {
        let tiles = used.iter().map(|name| tile(&ids, json!({"id": ids.next(), "icon": name, "size": 24, "color": "#111827"}), name)).collect();
        out.push(grid(&ids, "Lucide icons", x, tiles));
    }
    if out.is_empty() {
        out.push(json!({"id": ids.next(), "type": "text", "name": "Icons", "x": 0, "y": 0, "text": "No icons used yet.", "size": 13, "color": MUTED}));
    }
    out
}

/// User text shown as is ("$19" is not a variable).
fn literal(s: &str) -> String {
    s.replace('$', "$$")
}

/// Width of a reference tile on the Inspiration page.
const TILE: f32 = 300.0;

/// Generated "Inspiration" page: the inspiration images.
pub fn inspiration(p: &Project) -> Vec<Value> {
    let ids = Ids::new('r');
    let b = &p.brief;
    if b.references.is_empty() {
        return vec![json!({"id": ids.next(), "type": "text", "name": "Inspiration", "x": 0, "y": 0, "w": 520, "size": 15,
            "lineHeight": 1.5, "color": MUTED,
            "text": "No inspiration yet. Drop images on the app, or ask your agent for references: they show here."})];
    }
    let mut out = vec![];
    // Inspiration in three columns (a masonry: images keep their ratio).
    let mut cols: Vec<Vec<Value>> = vec![vec![], vec![], vec![]];
    for (i, r) in b.references.iter().enumerate() {
        let mut kids = vec![];
        if r.src.is_empty() {
            let link = r.source.clone().unwrap_or_else(|| "Note".into());
            kids.push(json!({"id": ids.next(), "type": "frame", "w": "fill", "layout": "row", "gap": 8, "align": "center", "padding": 14,
                             "radius": 8, "fill": "#f3f4f6", "children": [
                {"id": ids.next(), "type": "icon", "icon": if r.source.is_some() { "link" } else { "sticky-note" }, "size": 16, "color": MUTED},
                {"id": ids.next(), "type": "text", "text": literal(&link), "size": 12, "color": "#374151", "w": "fill", "maxLines": 2}
            ]}));
        } else {
            kids.push(json!({"id": ids.next(), "type": "image", "src": r.src, "w": TILE - 20.0, "radius": 8}));
        }
        if let Some(n) = &r.note {
            kids.push(json!({"id": ids.next(), "type": "text", "text": literal(n), "size": 13, "lineHeight": 1.45, "color": "#111827", "w": "fill"}));
        }
        let meta: Vec<String> = [Some(r.id.clone()), r.tag.clone(), r.source.clone().filter(|_| !r.src.is_empty())]
            .into_iter()
            .flatten()
            .collect();
        kids.push(json!({"id": ids.next(), "type": "text", "text": literal(&meta.join(" · ")), "size": 11, "color": MUTED, "w": "fill", "maxLines": 1}));
        cols[i % 3].push(json!({"id": ids.next(), "type": "frame", "name": format!("Reference {}", r.id), "w": TILE, "layout": "column",
            "gap": 8, "padding": 10, "radius": 14, "fill": "#ffffff", "stroke": "1 #e5e7eb", "align": "stretch", "clip": false, "children": kids}));
    }
    let columns: Vec<Value> = cols
        .into_iter()
        .filter(|c| !c.is_empty())
        .map(|c| json!({"id": ids.next(), "type": "frame", "w": TILE, "layout": "column", "gap": 24, "clip": false, "children": c}))
        .collect();
    if !columns.is_empty() {
        out.push(json!({"id": ids.next(), "type": "section", "name": "References", "x": 0, "y": 0, "layout": "row", "gap": 24,
                        "align": "start", "children": columns}));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspiration_shows_the_references() {
        let mut p = Project::new("demo", "Demo");
        assert!(inspiration(&p)[0]["text"].as_str().unwrap().starts_with("No inspiration yet."));
        p.brief.add(json!({"references": [{"note": "Calm"}, {"note": "Bold"}]}).as_object().unwrap()).unwrap();
        let nodes = inspiration(&p);
        assert_eq!((nodes.len(), nodes[0]["name"].as_str(), nodes[0]["y"].as_f64()), (1, Some("References"), Some(0.0)));
        assert_eq!(nodes[0]["children"].as_array().unwrap().len(), 2, "one column per reference, up to three");
    }

    #[test]
    fn design_system_in_one_column() {
        let mut p = Project::new("demo", "Demo");
        p.variables = vec![crate::store::Collection {
            name: "Colors".into(),
            modes: vec!["Light".into()],
            vars: serde_json::from_value(json!({"bg": {"Light": "#ffffff"}, "space.lg": {"Light": 40}})).unwrap(),
        }];
        p.styles.text.insert("body".into(), json!({"size": 16}));
        let page = design_system(&p);
        assert_eq!(page.len(), 1, "one column");
        let cards: Vec<&str> = page[0]["children"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
        assert_eq!(cards, ["Colors · Colors", "Typography", "Spacing", "Tailwind"]);
    }

    #[test]
    fn library_design_system_is_a_bento_without_names() {
        let mut p = Project::new("demo", "Demo");
        assert!(library_design_system(&p)[0]["text"].as_str().unwrap().starts_with("Tailwind's default colors"));
        p.variables = vec![crate::store::Collection {
            name: "Theme".into(),
            modes: vec!["light".into()],
            vars: serde_json::from_value(json!({"color.bg": {"light": "#ffffff"}, "space.lg": {"light": 40}, "radius.card": {"light": 12}})).unwrap(),
        }];
        p.styles.text.insert("body".into(), json!({"size": 16}));
        p.styles.text.insert("title".into(), json!({"size": 24}));
        p.styles.text.insert("default".into(), json!({"font": "Inter"}));
        let bento = &library_design_system(&p)[0];
        let mut all = vec![];
        texts(bento, &mut all);
        // Tile titles, the mode columns (one mode: its colors again under Dark) and each style
        // in its style, the largest first, `default` left out.
        assert_eq!(all, ["Colors", "Light", "Dark", "Text styles", "title", "body", "Spacing", "Radius"]);
        let rows: Vec<&str> = bento["children"].as_array().unwrap().iter().map(|r| r["name"].as_str().unwrap()).collect();
        assert_eq!(rows, ["Top", "Bottom"]);
        let swatches = &bento["children"][0]["children"][0]["children"][0]["children"][2]["children"][0]["children"];
        assert_eq!(swatches[0]["modes"], json!({"Theme": "light"}));
        assert_eq!(swatches[1]["modes"], json!({"Theme": "light"}));
    }

    /// Every text of a generated tree.
    fn texts(v: &Value, out: &mut Vec<String>) {
        if let Some(t) = v["text"].as_str() {
            out.push(t.to_string());
        }
        for k in v["children"].as_array().into_iter().flatten() {
            texts(k, out);
        }
    }

    #[test]
    fn design_system_shows_values_per_device() {
        let mut p = Project::new("demo", "Demo");
        p.variables = vec![crate::store::Collection {
            name: "Responsive".into(),
            modes: vec!["mobile".into(), "tablet".into(), "desktop".into()],
            vars: serde_json::from_value(json!({
                "font-size.title": {"mobile": 28, "tablet": 36, "desktop": 48},
                "space.section": {"mobile": 24, "tablet": 48, "desktop": 64}
            }))
            .unwrap(),
        }];
        p.styles.text.insert("title".into(), json!({"font": "Inter", "size": "$font-size.title", "weight": 700, "lineHeight": 1.2}));
        p.styles.text.insert("lead".into(), json!({"size": 18, "lineHeight": 1.5, "desktop": {"size": 22}}));
        p.styles.text.insert("body".into(), json!({"size": 16, "lineHeight": 1.5}));
        let mut all = vec![];
        for n in design_system(&p) {
            texts(&n, &mut all);
        }
        for expected in [
            "Inter\nMobile · 28 / 1.2 · 700\nTablet · 36 / 1.2 · 700\nDesktop · 48 / 1.2 · 700",
            "default font\nMobile · 18 / 1.5 · 400\nTablet · 18 / 1.5 · 400\nDesktop · 22 / 1.5 · 400",
            "default font · 16 / 1.5 · 400",
            "mobile 24 · tablet 48 · desktop 64",
            "mobile 28 · tablet 36 · desktop 48",
        ] {
            assert!(all.iter().any(|t| t == expected), "{expected:?} not in {all:#?}");
        }

        // The default style's own device values never leak into a style that sets the prop.
        p.styles.text.insert("default".into(), json!({"size": 16, "desktop": {"size": 18}}));
        p.styles.text.insert("lead".into(), json!({"size": 32, "lineHeight": 1.5}));
        let mut all = vec![];
        for n in design_system(&p) {
            texts(&n, &mut all);
        }
        assert!(all.iter().any(|t| t == "default font · 32 / 1.5 · 400"), "{all:#?}");
    }
}
