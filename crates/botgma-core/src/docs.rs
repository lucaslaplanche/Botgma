//! Generated pages: "Design system" (variables per mode, text styles, spacing, radius,
//! shadows), "Icons" (icons used by the maquette and icon components) and "Moodboard" (the
//! brief and its inspiration). They are built from the maquette's data at render time, so they
//! are always up to date.

use crate::store::Project;
use crate::tokens_export::category;
use crate::vars::{Modes, Vars};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const MUTED: &str = "#6b7280";
const LINE: &str = "#ececec";

/// Ids of a generated page's layers, `g<page><n>`: one letter per page (`d` Design system, `i`
/// Icons, `m` Moodboard), so that the app's Library, which shows the Design system and the
/// Icons on one canvas, never gets the same id twice.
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
    let ids = Ids::new('i');
    let used = used_icons(p);
    let lib = p.components();
    let icon_mains: Vec<(String, String)> = lib
        .iter()
        .filter(|(k, m)| m[0].get("component").and_then(Value::as_str) == Some(k.as_str()) && k.to_lowercase().contains("icon"))
        .flat_map(|(k, mains)| {
            mains.iter().filter_map(move |m| {
                let id = m.get("id").and_then(Value::as_str)?.to_string();
                let variant = m.get("variant").and_then(Value::as_object).map(|v| v.values().map(show).collect::<Vec<_>>().join(", ")).unwrap_or_default();
                Some((id, if variant.is_empty() { k.clone() } else { variant }))
            })
        })
        .collect();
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

/// A small uppercase heading above a block of a card.
fn label(ids: &Ids, t: &str) -> Value {
    json!({"id": ids.next(), "type": "text", "text": t, "size": 11, "weight": 600, "color": MUTED,
           "transform": "uppercase", "letterSpacing": "6%"})
}

/// A labelled block of a card: heading + paragraph (or list: "bullet" / "number").
fn block(ids: &Ids, heading: &str, body: &str, list: Option<&str>) -> Value {
    let mut text = json!({"id": ids.next(), "type": "text", "text": literal(body), "size": 15, "lineHeight": 1.5,
                          "color": "#111827", "w": "fill"});
    if let Some(l) = list {
        text["list"] = json!(l);
    }
    json!({"id": ids.next(), "type": "frame", "layout": "column", "gap": 6, "align": "stretch", "clip": false,
           "children": [label(ids, heading), text]})
}

/// Width of a reference tile on the Moodboard page.
const TILE: f32 = 300.0;

/// Generated "Moodboard" page: the brief (goal, audience, flows, rules), the design direction,
/// palette and fonts, and the inspiration images, side by side.
pub fn moodboard(p: &Project) -> Vec<Value> {
    let ids = Ids::new('m');
    let b = &p.brief;
    if b.is_empty() {
        return vec![json!({"id": ids.next(), "type": "text", "name": "Moodboard", "x": 0, "y": 0, "w": 520, "size": 15,
            "lineHeight": 1.5, "color": MUTED,
            "text": "No moodboard yet. Tell your agent what you want to build: it turns it into the design direction and gathers inspiration; or drop images here: they become references."})];
    }
    const SIDE: f32 = 560.0;
    let mut brief = vec![];
    if !b.goal.is_empty() {
        brief.push(block(&ids, "Goal", &b.goal, None));
    }
    if !b.audience.is_empty() {
        brief.push(block(&ids, "Audience", &b.audience, None));
    }
    if !b.flows.is_empty() {
        brief.push(block(&ids, "Key flows", &b.flows.join("\n"), Some("number")));
    }
    if !b.rules.is_empty() {
        brief.push(block(&ids, "Rules & behaviours", &b.rules.join("\n"), Some("bullet")));
    }

    let mut direction = vec![];
    if !b.direction.is_empty() {
        direction.push(block(&ids, "Mood", &b.direction, None));
    }
    if !b.keywords.is_empty() {
        let chips: Vec<Value> = b
            .keywords
            .iter()
            .map(|k| {
                json!({"id": ids.next(), "type": "frame", "layout": "row", "padding": [6, 12], "radius": "full", "fill": "#f3f4f6",
                       "children": [text(&ids, &literal(k), 13.0, 500, "#111827")]})
            })
            .collect();
        let row = json!({"id": ids.next(), "type": "frame", "layout": "row", "wrap": true, "gap": 8, "rowGap": 8, "w": "fill", "children": chips});
        direction.push(json!({"id": ids.next(), "type": "frame", "layout": "column", "gap": 8, "align": "stretch",
                              "children": [label(&ids, "Keywords"), row]}));
    }
    if !b.avoid.is_empty() {
        direction.push(block(&ids, "Avoid", &b.avoid.join("\n"), Some("bullet")));
    }

    let mut palette = vec![];
    if !b.colors.is_empty() {
        let tiles: Vec<Value> = b
            .colors
            .iter()
            .map(|c| {
                let valid = crate::model::parse_color(&c.color).is_ok();
                let swatch = if valid {
                    json!({"id": ids.next(), "type": "rect", "w": 112, "h": 88, "radius": 12, "fill": literal(&c.color), "stroke": "1 #0000001a"})
                } else {
                    json!({"id": ids.next(), "type": "rect", "w": 112, "h": 88, "radius": 12, "fill": "#ffffff", "stroke": "1 dashed #d1d5db"})
                };
                let mut kids = vec![swatch];
                if let Some(n) = &c.name {
                    kids.push(json!({"id": ids.next(), "type": "text", "text": literal(n), "size": 13, "weight": 600, "color": "#111827", "w": "fill", "maxLines": 1}));
                }
                kids.push(json!({"id": ids.next(), "type": "text", "text": literal(&c.color), "size": 12, "color": MUTED, "w": "fill", "maxLines": 1}));
                json!({"id": ids.next(), "type": "frame", "w": 112, "layout": "column", "gap": 6, "clip": false, "children": kids})
            })
            .collect();
        palette.push(json!({"id": ids.next(), "type": "frame", "layout": "row", "wrap": true, "gap": 16, "rowGap": 20, "w": "fill", "clip": false, "children": tiles}));
    }

    let mut fonts = vec![];
    for f in &b.fonts {
        let mut kids = vec![];
        if let Some(r) = &f.role {
            kids.push(label(&ids, r));
        }
        kids.push(json!({"id": ids.next(), "type": "text", "text": literal(&f.family), "font": f.family, "size": 34, "lineHeight": 1.15, "color": "#111827", "w": "fill"}));
        kids.push(json!({"id": ids.next(), "type": "text", "text": "The quick brown fox jumps over the lazy dog — 0123456789", "font": f.family,
                         "size": 15, "lineHeight": 1.5, "color": "#374151", "w": "fill"}));
        fonts.push(json!({"id": ids.next(), "type": "frame", "layout": "column", "gap": 6, "align": "stretch", "clip": false, "children": kids}));
    }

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
    let n_cols = cols.iter().filter(|c| !c.is_empty()).count() as f32;
    let references: Vec<Value> = if n_cols > 0.0 {
        let columns: Vec<Value> = cols
            .into_iter()
            .filter(|c| !c.is_empty())
            .map(|c| json!({"id": ids.next(), "type": "frame", "w": TILE, "layout": "column", "gap": 24, "clip": false, "children": c}))
            .collect();
        vec![json!({"id": ids.next(), "type": "frame", "name": "References", "w": n_cols * TILE + (n_cols - 1.0) * 24.0,
                    "layout": "row", "gap": 24, "align": "start", "clip": false, "children": columns})]
    } else {
        vec![]
    };

    let cards = |name: &str, w: f32, kids: Vec<Value>| (w, if kids.is_empty() { vec![] } else { vec![card(&ids, name, w, kids)] });
    // Every card on one row, tops aligned.
    let mut out = columns(&ids, vec![
        cards("Brief", SIDE, brief),
        cards("Direction", 440.0, direction),
        cards("Palette", 440.0, palette),
        cards("Typography", 440.0, fonts),
        (TILE * 3.0 + 48.0, references),
    ]);
    // The graphic directions come first, above the brief.
    if !b.directions.is_empty() {
        let (row, height) = directions(&ids, &b.directions);
        for col in &mut out {
            col["y"] = json!(height + 120.0);
        }
        out.insert(0, row);
    }
    out
}

/// The graphic directions to choose from: each its type screen under a checkbox and its name
/// (the app ticks it from a click on "Choose direction <id>"), then a card to ask for another
/// one ("Another direction": the app pins a note for the agent there). Returns the row and its
/// height.
fn directions(ids: &Ids, list: &[crate::brief::Direction]) -> (Value, f32) {
    let mut kids = vec![];
    let mut tallest: f32 = 0.0;
    for d in list {
        let tick: Vec<Value> = if d.chosen {
            vec![json!({"id": ids.next(), "type": "icon", "icon": "check", "size": 13, "strokeWidth": 3, "color": "#111827"})]
        } else {
            vec![]
        };
        let choose = format!("Choose direction {}", d.id);
        let checkbox = json!({"id": ids.next(), "type": "frame", "name": choose, "w": 18, "h": 18, "radius": 4, "stroke": "1.5 #111827",
            "fill": if d.chosen { "#d8f999" } else { "#ffffff" }, "layout": "row", "align": "center", "justify": "center", "children": tick});
        let head = json!({"id": ids.next(), "type": "frame", "name": choose, "layout": "row", "gap": 8, "align": "center", "clip": false,
            "children": [checkbox, text(ids, &literal(&d.name), 15.0, 700, "#111827")]});
        let mut col = vec![head];
        match &d.screen {
            Some(screen) => {
                tallest = tallest.max(screen.get("h").and_then(Value::as_f64).unwrap_or(900.0) as f32);
                col.push(with_ids(ids, screen));
            }
            None => col.push(text(ids, "No type screen yet: ask your agent to draw it.", 13.0, 400, MUTED)),
        }
        if let Some(n) = &d.note {
            col.push(json!({"id": ids.next(), "type": "text", "text": literal(n), "size": 13, "lineHeight": 1.45, "color": MUTED, "w": 240}));
        }
        kids.push(json!({"id": ids.next(), "type": "frame", "name": format!("Direction {}", d.id), "layout": "column", "gap": 12, "clip": false, "children": col}));
    }
    kids.push(json!({"id": ids.next(), "type": "frame", "name": "Another direction", "w": 260, "layout": "column", "gap": 8, "padding": 20,
        "radius": 14, "fill": "#ffffff", "stroke": "1 dashed #9ca3af", "children": [
            {"id": ids.next(), "type": "frame", "layout": "row", "gap": 8, "align": "center", "children": [
                {"id": ids.next(), "type": "icon", "icon": "plus", "size": 16, "color": "#111827"},
                text(ids, "Another direction", 15.0, 700, "#111827")]},
            {"id": ids.next(), "type": "text", "text": "Click to describe a style or a reference: your agent proposes one more.",
             "size": 13, "lineHeight": 1.45, "color": MUTED, "w": "fill"}]}));
    let row = json!({"id": ids.next(), "type": "section", "name": "Directions", "x": 0, "y": 0, "layout": "row", "gap": 48,
        "align": "start", "children": kids});
    // The name above and the note below.
    (row, tallest + 160.0)
}

/// A copy of an agent's node tree with ids of the generated page.
fn with_ids(ids: &Ids, v: &Value) -> Value {
    let Some(src) = v.as_object() else { return v.clone() };
    let mut o = crate::components::without_children(src);
    o.insert("id".into(), json!(ids.next()));
    if let Some(Value::Array(kids)) = src.get("children") {
        o.insert("children".into(), Value::Array(kids.iter().map(|k| with_ids(ids, k)).collect()));
    }
    Value::Object(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moodboard_directions_to_tick() {
        let mut p = Project::new("demo", "Demo");
        let screen = json!({"type": "frame", "name": "Expenses", "w": 240, "h": 520, "id": "n5", "children": [{"type": "text", "text": "Expenses", "id": "n6"}]});
        p.brief.add(json!({"goal": "Split expenses", "directions": [{"name": "A · Neo-brutal", "screen": screen}, {"name": "B · Soft"}]}).as_object().unwrap()).unwrap();
        p.brief.choose("d1").unwrap();
        let nodes = moodboard(&p);
        // First the directions, above the brief.
        assert_eq!(nodes[0]["name"], "Directions");
        assert!(nodes[1]["y"].as_f64().unwrap() >= 520.0);
        let row = nodes[0]["children"].as_array().unwrap();
        let names: Vec<&str> = row.iter().map(|d| d["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Direction d1", "Direction d2", "Another direction"]);
        let d1 = &row[0]["children"];
        assert_eq!(d1[0]["name"], "Choose direction d1");
        // Ticked: a lime box with a check.
        assert_eq!(d1[0]["children"][0]["fill"], "#d8f999");
        assert_eq!(row[1]["children"][0]["children"][0]["fill"], "#ffffff");
        // The type screen, with ids of the generated page.
        assert_eq!(d1[1]["name"], "Expenses");
        assert!(d1[1]["id"].as_str().unwrap().starts_with('g') && d1[1]["children"][0]["id"].as_str().unwrap().starts_with('g'));
        // Without a type screen yet, a line says so.
        assert!(row[1]["children"][1]["text"].as_str().unwrap().contains("No type screen yet"));
    }

    #[test]
    fn moodboard_cards_on_one_row_design_system_in_one_column() {
        let mut p = Project::new("demo", "Demo");
        p.brief.add(json!({"goal": "Split expenses", "direction": "Calm", "colors": [{"color": "#111111"}],
            "fonts": [{"family": "Inter"}]}).as_object().unwrap()).unwrap();
        let nodes = moodboard(&p);
        let names: Vec<&str> = nodes.iter().map(|n| n["children"][0]["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Brief", "Direction", "Palette", "Typography"]);
        assert!(nodes.iter().all(|n| n["y"] == 0 && n["children"].as_array().unwrap().len() == 1));
        let xs: Vec<f64> = nodes.iter().map(|n| n["x"].as_f64().unwrap()).collect();
        assert!(xs.windows(2).all(|w| w[0] < w[1]), "{xs:?}");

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
