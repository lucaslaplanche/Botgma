//! Structure rules of a maquette:
//! - device pages (Mobile / Tablet / Desktop): every screen has the page's width and at
//!   least its height; scenarios are sections laying their screens out in a row;
//! - new top-level nodes without a position are stacked below the page's content;
//! - all main components live on the Components page, in one section per media (Mobile,
//!   Tablet, Desktop) when they are specific to one; each component's variants are grouped
//!   in a "set" (Figma-like dashed box);
//! - audits: missing component states, repeated structures that should be components,
//!   raw colors and text sizes that should be variables / text styles.

use crate::model::node_type;
use crate::render;
use crate::store::{Project, Store, media_label};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

const SCENARIO_GAP: f64 = 160.0;

fn is_screen_candidate(v: &Value) -> bool {
    v.as_object().map(|o| node_type(o) == "frame" && !o.contains_key("component") && !o.contains_key("set")).unwrap_or(false)
}

fn enforce_screen(v: &mut Value, size: (f32, f32), warnings: &mut Vec<String>) {
    let Some(o) = v.as_object_mut() else { return };
    let name = o.get("name").and_then(Value::as_str).unwrap_or("screen").to_string();
    if let Some(w) = o.get("w").and_then(Value::as_f64) {
        if (w as f32 - size.0).abs() > 0.5 {
            warnings.push(format!("screen '{name}': width {w} replaced by the page width {}", size.0));
        }
    }
    o.insert("w".into(), json!(size.0));
    if !o.contains_key("h") && !o.contains_key("minH") {
        o.insert("minH".into(), json!(size.1));
    }
}

/// Apply device-page rules to nodes about to be added under `parent`.
pub fn prepare_nodes(p: &Project, parent: &str, nodes: &mut [Value], warnings: &mut Vec<String>) -> Result<(), String> {
    let page_idx = p.pages.iter().position(|pg| pg.id == parent).or_else(|| p.page_of(parent));
    let Some(page_idx) = page_idx else { return Ok(()) };
    let page = &p.pages[page_idx];
    if page.generated() {
        return Err(format!(
            "page '{}' is generated from the maquette's data (brief, variables, styles, icons) and cannot be edited: change the brief with `brief`, put components on the Components page and screens on Mobile / Tablet / Desktop",
            page.name
        ));
    }
    if page.kind.as_deref() == Some("components") && parent == page.id {
        let loose: Vec<&str> = nodes
            .iter()
            .filter(|n| n.get("component").is_none())
            .map(|n| n.get("name").and_then(Value::as_str).unwrap_or("?"))
            .collect();
        if !loose.is_empty() {
            warnings.push(format!(
                "{} added to '{}' without \"component\": this page holds main components; put screens on Mobile / Tablet / Desktop (pass \"page\")",
                loose.join(", "),
                page.name
            ));
        }
    }
    let Some(size) = page.device else { return Ok(()) };
    let parent_is_page = parent == page.id;
    let parent_is_section = !parent_is_page
        && p.find(parent).and_then(|v| v.as_object()).map(|o| node_type(o) == "section").unwrap_or(false);
    for n in nodes.iter_mut() {
        let ty = n.as_object().map(node_type).unwrap_or_default();
        if parent_is_page && ty == "section" {
            // A scenario: its screens side by side.
            if let Some(o) = n.as_object_mut() {
                o.entry("layout").or_insert("row".into());
                o.entry("gap").or_insert(json!(80));
                o.entry("padding").or_insert(json!(0));
                o.entry("align").or_insert("start".into());
            }
            if let Some(Value::Array(kids)) = n.get_mut("children") {
                for k in kids.iter_mut().filter(|k| is_screen_candidate(k)) {
                    enforce_screen(k, size, warnings);
                }
            }
        } else if (parent_is_page || parent_is_section) && is_screen_candidate(n) {
            enforce_screen(n, size, warnings);
        }
    }
    Ok(())
}

/// Stack top-level nodes that came without a position below the existing content.
pub fn place_new(store: &Store, p: &mut Project, page_idx: usize, new_ids: &[String]) {
    let unplaced: Vec<String> = p.pages[page_idx]
        .children
        .iter()
        .filter(|c| {
            let id = c.get("id").and_then(Value::as_str).unwrap_or("");
            new_ids.iter().any(|n| n == id) && c.get("x").is_none() && c.get("y").is_none() && c.get("right").is_none() && c.get("bottom").is_none()
        })
        .filter_map(|c| c.get("id").and_then(Value::as_str).map(str::to_string))
        .collect();
    if unplaced.is_empty() {
        return;
    }
    let all: Vec<String> = p.pages[page_idx].children.iter().filter_map(|c| c.get("id").and_then(Value::as_str).map(str::to_string)).collect();
    let sizes = render::sizes(store, p, &all);
    let mut bottom: Option<f64> = None;
    let mut left: f64 = 0.0;
    for c in &p.pages[page_idx].children {
        let id = c.get("id").and_then(Value::as_str).unwrap_or("");
        if unplaced.iter().any(|u| u == id) {
            continue;
        }
        let y = c.get("y").and_then(Value::as_f64).unwrap_or(0.0);
        let h = sizes.get(id).map(|s| s.1 as f64).unwrap_or(0.0);
        bottom = Some(bottom.map_or(y + h, |b: f64| b.max(y + h)));
        left = left.min(c.get("x").and_then(Value::as_f64).unwrap_or(0.0));
    }
    let mut y = bottom.map(|b| b + SCENARIO_GAP).unwrap_or(0.0);
    for c in p.pages[page_idx].children.iter_mut() {
        let id = c.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        if unplaced.contains(&id) {
            if let Some(o) = c.as_object_mut() {
                o.insert("x".into(), json!(left));
                o.insert("y".into(), json!(y));
            }
            y += sizes.get(&id).map(|s| s.1 as f64).unwrap_or(0.0) + SCENARIO_GAP;
        }
    }
}

fn contains_component(v: &Value) -> bool {
    v.get("component").is_some() || v.get("children").and_then(Value::as_array).map(|k| k.iter().any(contains_component)).unwrap_or(false)
}

pub fn has_component(nodes: &[Value]) -> bool {
    nodes.iter().any(contains_component)
}

/// A section of a device page that only holds components (Figma files often keep a
/// "Components" section next to the screens).
fn is_component_section(v: &Value) -> bool {
    if v.get("type").and_then(Value::as_str) != Some("section") {
        return false;
    }
    let name = v.get("name").and_then(Value::as_str).unwrap_or("").to_lowercase();
    let kids = v.get("children").and_then(Value::as_array).cloned().unwrap_or_default();
    let mains = kids.iter().filter(|k| k.get("component").is_some() || k.get("set").is_some()).count();
    name.contains("component") || name.contains("composant") || (!kids.is_empty() && mains * 2 > kids.len())
}

/// A frame holding only the variants of one component: a Figma component set imported as a
/// plain frame.
fn variant_group(v: &Value) -> Option<&str> {
    if v.get("set").is_some() || v.get("component").is_some() {
        return None;
    }
    let kids = v.get("children")?.as_array()?;
    let first = kids.first()?.get("component")?.as_str()?;
    kids.iter().all(|k| k.get("component").and_then(Value::as_str) == Some(first)).then_some(first)
}

fn is_main_or_set(v: &Value) -> bool {
    v.get("component").is_some() || v.get("set").is_some() || variant_group(v).is_some()
}

/// Add layers to the Components page: into the section of their media, or at the top level
/// for components shared by every media.
fn add_to_components(p: &mut Project, target: usize, media: Option<&str>, nodes: Vec<Value>) {
    let Some(media) = media else {
        p.pages[target].children.extend(nodes);
        return;
    };
    let existing = p.pages[target].children.iter().position(|c| {
        c.get("type").and_then(Value::as_str) == Some("section") && c.get("name").and_then(Value::as_str) == Some(media)
    });
    let at = match existing {
        Some(i) => i,
        None => {
            let id = p.new_id("n");
            p.pages[target].children.push(json!({"id": id, "type": "section", "name": media, "children": []}));
            p.pages[target].children.len() - 1
        }
    };
    if let Some(Value::Array(kids)) = p.pages[target].children[at].get_mut("children") {
        kids.extend(nodes);
    }
}

/// Index of the Components page.
pub fn components_page(p: &Project) -> Option<usize> {
    p.pages.iter().position(|pg| pg.kind.as_deref() == Some("components"))
}

/// Move the main components found at the top level of device pages (component sections,
/// loose main components and sets) to the Components page, into the section of their media.
/// Returns the number of layers moved.
pub fn consolidate_components(p: &mut Project) -> usize {
    let Some(target) = components_page(p) else {
        return 0;
    };
    let mut moved: Vec<(&'static str, Vec<Value>)> = vec![];
    for page in p.pages.iter_mut() {
        let Some(media) = page.kind.as_deref().and_then(media_label) else { continue };
        let mut taken = vec![];
        for node in std::mem::take(&mut page.children) {
            if is_component_section(&node) {
                taken.extend(node.get("children").and_then(Value::as_array).cloned().unwrap_or_default());
            } else if is_main_or_set(&node) {
                taken.push(node);
            } else {
                page.children.push(node);
            }
        }
        if !taken.is_empty() {
            moved.push((media, taken));
        }
    }
    let count = moved.iter().map(|(_, nodes)| nodes.len()).sum();
    for (media, nodes) in moved {
        add_to_components(p, target, Some(media), nodes);
    }
    count
}

/// Main components drawn inside screens (or on other pages) move to the Components page and
/// leave an instance of themselves in place, at the same position and size.
pub fn extract_nested_components(p: &mut Project) -> usize {
    let Some(target) = components_page(p) else {
        return 0;
    };
    // Layout props the instance keeps from the main it replaces.
    const PLACE: &[&str] = &["x", "y", "w", "h", "right", "bottom", "absolute", "alignSelf", "minW", "maxW", "minH", "maxH", "rotation", "colSpan", "visible"];
    fn take(v: &mut Value, next_id: &mut u64, out: &mut Vec<Value>, top: bool) {
        let Some(kids) = v.get_mut("children").and_then(Value::as_array_mut) else { return };
        for k in kids.iter_mut() {
            if !top && k.get("component").is_some() {
                *next_id += 1;
                let mut inst = serde_json::Map::new();
                inst.insert("id".into(), json!(format!("n{next_id}")));
                inst.insert("name".into(), k.get("name").cloned().unwrap_or(Value::Null));
                inst.insert("of".into(), k["component"].clone());
                if let Some(v) = k.get("variant") {
                    inst.insert("variant".into(), v.clone());
                }
                for key in PLACE {
                    if let Some(v) = k.get(*key) {
                        inst.insert((*key).into(), v.clone());
                    }
                }
                let mut main = std::mem::replace(k, Value::Object(inst));
                if let Some(o) = main.as_object_mut() {
                    for key in PLACE {
                        o.remove(*key);
                    }
                }
                out.push(main);
            } else {
                take(k, next_id, out, false);
            }
        }
    }
    let mut next_id = p.next_id;
    let mut moved: Vec<(Option<&'static str>, Vec<Value>)> = vec![];
    for page in p.pages.iter_mut().filter(|pg| !pg.generated() && pg.kind.as_deref() != Some("components")) {
        let media = page.kind.as_deref().and_then(media_label);
        let mut out = vec![];
        let device = page.is_device();
        for node in std::mem::take(&mut page.children) {
            if is_main_or_set(&node) && !device {
                // A main or a set drawn at the top level of another page moves as it is
                // (device pages are handled by consolidate_components).
                out.push(node);
                continue;
            }
            let mut node = node;
            // The variants of a set stay in their set.
            let in_set = node.get("set").is_some() || variant_group(&node).is_some();
            take(&mut node, &mut next_id, &mut out, in_set);
            page.children.push(node);
        }
        if !out.is_empty() {
            moved.push((media, out));
        }
    }
    p.next_id = next_id;
    let count = moved.iter().map(|(_, n)| n.len()).sum();
    for (media, nodes) in moved {
        add_to_components(p, target, media, nodes);
    }
    count
}

/// On a device page, Figma files often label rows of screens with a loose text ("Onboarding").
/// Each such title becomes a scenario section holding the screens of its row (the title text
/// is the section's name). Nothing else changes; titles without screens stay as they are.
pub fn sections_from_titles(p: &mut Project) -> usize {
    let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64);
    let mut next_id = p.next_id;
    let mut made = 0;
    let group = |nodes: Vec<Value>, ox: f64, oy: f64, next_id: &mut u64| -> (Vec<Value>, Vec<Value>) {
        let mut titles: Vec<(f64, f64, String, Value)> = vec![];
        let mut screens: Vec<Value> = vec![];
        let mut rest = vec![];
        for n in nodes {
            let ty = n.as_object().map(node_type).unwrap_or_default();
            match (ty.as_str(), num(&n, "x"), num(&n, "y")) {
                ("text", Some(x), Some(y)) => {
                    let text = n.get("text").and_then(Value::as_str).unwrap_or("").trim().to_string();
                    if text.is_empty() { rest.push(n) } else { titles.push((y, x, text, n)) }
                }
                (_, Some(_), Some(_)) if is_screen_candidate(&n) => screens.push(n),
                _ => rest.push(n),
            }
        }
        if titles.is_empty() {
            rest.extend(screens);
            return (vec![], rest);
        }
        titles.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut rows: Vec<Vec<Value>> = vec![vec![]; titles.len()];
        for s in screens {
            let y = num(&s, "y").unwrap_or(0.0);
            match titles.iter().rposition(|t| t.0 <= y + 1.0) {
                Some(i) => rows[i].push(s),
                None => rest.push(s),
            }
        }
        let mut sections = vec![];
        for ((ty, tx, text, title), mut row) in titles.into_iter().zip(rows) {
            if row.is_empty() {
                rest.push(title);
                continue;
            }
            row.sort_by(|a, b| num(a, "x").unwrap_or(0.0).total_cmp(&num(b, "x").unwrap_or(0.0)));
            for s in row.iter_mut() {
                if let Some(o) = s.as_object_mut() {
                    o.remove("x");
                    o.remove("y");
                }
            }
            *next_id += 1;
            sections.push(json!({"id": format!("n{next_id}"), "type": "section", "name": text, "x": ox + tx, "y": oy + ty,
                                 "layout": "row", "gap": 80, "padding": 0, "align": "start", "children": row}));
        }
        (sections, rest)
    };
    for page in p.pages.iter_mut().filter(|pg| pg.is_device()) {
        let original = page.children.clone();
        let mut page_made = 0;
        let mut out = vec![];
        let mut loose = vec![];
        for node in std::mem::take(&mut page.children) {
            let is_section = node.get("type").and_then(Value::as_str) == Some("section");
            if is_section && node.get("layout").is_none() {
                let (ox, oy) = (num(&node, "x").unwrap_or(0.0), num(&node, "y").unwrap_or(0.0));
                let kids = node.get("children").and_then(Value::as_array).cloned().unwrap_or_default();
                let (sections, rest) = group(kids, ox, oy, &mut next_id);
                page_made += sections.len();
                out.extend(sections);
                // The wrapper section stays only if something is left in it.
                if !rest.is_empty() {
                    let mut wrapper = node;
                    wrapper["children"] = Value::Array(rest);
                    out.push(wrapper);
                }
            } else {
                loose.push(node);
            }
        }
        let (sections, rest) = group(loose, 0.0, 0.0, &mut next_id);
        page_made += sections.len();
        out.extend(sections);
        out.extend(rest);
        // A page without row titles keeps its layers as they were (order included).
        if page_made > 0 {
            made += page_made;
            page.children = out;
        } else {
            page.children = original;
        }
    }
    p.next_id = next_id;
    made
}

/// Put a maquette in order without removing anything: standard pages, every main component
/// on the Components page (an instance stays where a nested main was), scenario sections from
/// the row titles of device pages, component sets arranged (always with `arrange`, else only
/// when components moved). Returns what changed.
pub fn reorganize(store: &Store, p: &mut Project, arrange: bool) -> Vec<String> {
    let mut changes = p.ensure_standard_pages();
    let moved = consolidate_components(p);
    if moved > 0 {
        changes.push(format!("moved {moved} component layers from the device pages to the Components page"));
    }
    let nested = extract_nested_components(p);
    if nested > 0 {
        changes.push(format!("moved {nested} main components found inside screens to the Components page (an instance replaces each one)"));
    }
    let sections = sections_from_titles(p);
    if sections > 0 {
        changes.push(format!("made {sections} scenario sections from the row titles of the device pages"));
    }
    if let Some(i) = components_page(p).filter(|_| arrange || moved + nested > 0) {
        let before = serde_json::to_string(&p.pages[i].children).unwrap_or_default();
        let sets = arrange_components(store, p, i);
        if serde_json::to_string(&p.pages[i].children).unwrap_or_default() != before {
            changes.push(format!("arranged {sets} component sets on the Components page"));
        }
    }
    changes
}

/// Group main components into Figma-like sets: one dashed box per component, its variants
/// in a grid (one column per value of the last variant prop). Other layers are returned
/// untouched.
fn group_sets(nodes: Vec<Value>, next_id: &mut u64) -> (Vec<Value>, Vec<Value>) {
    let mut groups: Vec<(String, Vec<Value>)> = vec![];
    let mut others = vec![];
    // Sets keep their id when they are arranged again.
    let mut set_ids: HashMap<String, Value> = HashMap::new();
    for node in nodes {
        let mut mains = vec![];
        if let (Some(name), Some(id)) = (node.get("set").and_then(Value::as_str), node.get("id")) {
            set_ids.insert(name.to_string(), id.clone());
        }
        if node.get("set").is_some() || variant_group(&node).is_some() {
            for k in node.get("children").and_then(Value::as_array).cloned().unwrap_or_default() {
                if k.get("component").is_some() {
                    mains.push(k);
                } else {
                    others.push(k);
                }
            }
        } else if node.get("component").is_some() {
            mains.push(node);
        } else {
            others.push(node);
            continue;
        }
        for m in mains {
            let name = m.get("component").and_then(Value::as_str).unwrap_or("").to_string();
            match groups.iter_mut().find(|(n, _)| *n == name) {
                Some((_, list)) => list.push(m),
                None => groups.push((name, vec![m])),
            }
        }
    }
    let mut sets = vec![];
    for (name, mut mains) in groups {
        // Variant props and their values in order of appearance.
        let mut props: Vec<(String, Vec<String>)> = vec![];
        for m in &mains {
            for (k, v) in m.get("variant").and_then(Value::as_object).into_iter().flatten() {
                let v = v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string());
                match props.iter_mut().find(|(n, _)| n == k) {
                    Some((_, vals)) if !vals.contains(&v) => vals.push(v),
                    Some(_) => {}
                    None => props.push((k.clone(), vec![v])),
                }
            }
        }
        let key = |m: &Value| -> Vec<usize> {
            props
                .iter()
                .map(|(k, vals)| {
                    let v = m.get("variant").and_then(|v| v.get(k)).map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()));
                    v.and_then(|v| vals.iter().position(|x| *x == v)).unwrap_or(usize::MAX)
                })
                .collect()
        };
        mains.sort_by_key(key);
        let columns = props.last().map(|(_, v)| v.len()).unwrap_or_else(|| mains.len().min(4)).max(1);
        for m in mains.iter_mut() {
            if let Some(o) = m.as_object_mut() {
                o.remove("x");
                o.remove("y");
            }
        }
        let id = set_ids.remove(&name).unwrap_or_else(|| {
            *next_id += 1;
            json!(format!("n{next_id}"))
        });
        sets.push(json!({
            "id": id, "type": "frame", "name": name, "set": name,
            "layout": "grid", "columns": columns, "gap": 40, "padding": 40,
            "stroke": {"width": 1.5, "color": "#9747ff", "dash": [6, 4], "align": "inside"},
            "radius": 16, "clip": false, "children": mains,
        }));
    }
    (sets, others)
}

/// Arrange the Components page: sets of the shared components stacked on the left, then one
/// column per media section (its sets flowing in rows inside). Returns the number of sets.
pub fn arrange_components(store: &Store, p: &mut Project, page_idx: usize) -> usize {
    let mut next_id = p.next_id;
    let mut count = 0;
    let mut loose = vec![];
    let mut sections = vec![];
    for node in std::mem::take(&mut p.pages[page_idx].children) {
        if node.get("type").and_then(Value::as_str) == Some("section") {
            sections.push(node);
        } else {
            loose.push(node);
        }
    }
    for sec in sections.iter_mut() {
        let kids = sec.get("children").and_then(Value::as_array).cloned().unwrap_or_default();
        let (sets, others) = group_sets(kids, &mut next_id);
        count += sets.len();
        // Sets flow in rows, wide enough for a few components of that media side by side.
        let width = match sec.get("name").and_then(Value::as_str) {
            Some("Mobile") => 1800,
            Some("Desktop") => 3200,
            _ => 2400,
        };
        let o = sec.as_object_mut().expect("section object");
        o.insert("layout".into(), json!("row"));
        o.insert("wrap".into(), json!(true));
        o.insert("w".into(), json!(width));
        o.insert("gap".into(), json!(80));
        o.insert("rowGap".into(), json!(80));
        o.insert("padding".into(), json!(80));
        o.insert("align".into(), json!("start"));
        o.insert("children".into(), Value::Array(sets.into_iter().chain(others).collect()));
    }
    // Media sections in the standard order (Mobile, Tablet, Desktop), others after.
    let order = |s: &Value| {
        let name = s.get("name").and_then(Value::as_str).unwrap_or("");
        ["Mobile", "Tablet", "Desktop"].iter().position(|m| *m == name).unwrap_or(usize::MAX)
    };
    sections.sort_by_key(order);
    let (sets, others) = group_sets(loose, &mut next_id);
    count += sets.len();
    p.next_id = next_id;
    let page = &mut p.pages[page_idx];
    page.children = others
        .into_iter()
        .map(|mut o| {
            // Loose layers keep their place.
            if o.get("x").is_none() {
                o["x"] = json!(-600);
            }
            o
        })
        .collect();
    page.children.extend(sets);
    page.children.extend(sections);
    // Stack the shared sets, then line the sections up to their right (real sizes needed).
    let ids: Vec<String> = p.pages[page_idx]
        .children
        .iter()
        .filter(|c| c.get("set").is_some() || c.get("type").and_then(Value::as_str) == Some("section"))
        .filter_map(|c| c.get("id").and_then(Value::as_str).map(str::to_string))
        .collect();
    let sizes = render::sizes(store, p, &ids);
    let size = |c: &Value| sizes.get(c.get("id").and_then(Value::as_str).unwrap_or("")).copied().unwrap_or((400.0, 200.0));
    let (mut y, mut x) = (0.0, 0.0f64);
    for c in p.pages[page_idx].children.iter_mut().filter(|c| c.get("set").is_some()) {
        let (w, h) = size(c);
        c["x"] = json!(0);
        c["y"] = json!(y);
        y += h as f64 + 120.0;
        x = x.max(w as f64 + 200.0);
    }
    for c in p.pages[page_idx].children.iter_mut().filter(|c| c.get("type").and_then(Value::as_str) == Some("section")) {
        let (w, _) = size(c);
        c["x"] = json!(x);
        c["y"] = json!(0);
        x += w as f64 + 200.0;
    }
    count
}

/// States expected for common interactive components.
fn expected_states(name: &str) -> &'static [&'static str] {
    let n = name.to_lowercase();
    if ["button", "bouton", "btn", "cta", "link", "lien", "tab", "onglet", "chip", "nav item", "menu item"].iter().any(|w| n.contains(w)) {
        &["default", "hover", "pressed", "focus", "disabled"]
    } else if ["input", "field", "champ", "textarea", "select", "search", "dropdown"].iter().any(|w| n.contains(w)) {
        &["default", "hover", "focus", "filled", "error", "disabled"]
    } else if ["checkbox", "radio", "switch", "toggle"].iter().any(|w| n.contains(w)) {
        &["off", "on", "disabled"]
    } else {
        &[]
    }
}

/// Missing variant combinations and missing interaction states, per component.
pub fn states_report(p: &Project) -> String {
    let lib = p.components();
    let mut out = String::new();
    for (name, mains) in &lib {
        if mains[0].get("component").and_then(Value::as_str) != Some(name.as_str()) {
            continue;
        }
        let mut props: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut combos: Vec<BTreeMap<String, String>> = vec![];
        for m in mains {
            let mut c = BTreeMap::new();
            for (k, v) in m.get("variant").and_then(Value::as_object).into_iter().flatten() {
                let v = v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string());
                let vals = props.entry(k.clone()).or_default();
                if !vals.contains(&v) {
                    vals.push(v.clone());
                }
                c.insert(k.clone(), v);
            }
            combos.push(c);
        }
        let mut lines = vec![];
        // Cartesian product of the variant values.
        let mut all: Vec<BTreeMap<String, String>> = vec![BTreeMap::new()];
        for (k, vals) in &props {
            all = all.into_iter().flat_map(|c| vals.iter().map(move |v| {
                let mut c = c.clone();
                c.insert(k.clone(), v.clone());
                c
            })).collect();
        }
        let missing: Vec<String> = all
            .iter()
            .filter(|c| !combos.contains(c))
            .map(|c| c.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(", "))
            .collect();
        if !missing.is_empty() && all.len() <= 64 {
            lines.push(format!("  missing variants: {}", missing.join(" | ")));
        }
        let expected = expected_states(name);
        if !expected.is_empty() {
            let state_prop = props.keys().find(|k| ["state", "état", "etat", "status"].contains(&k.to_lowercase().as_str()));
            match state_prop {
                None => lines.push(format!("  no state prop: add a variant prop \"state\" with {}", expected.join(", "))),
                Some(k) => {
                    let have: Vec<String> = props[k].iter().map(|v| v.to_lowercase()).collect();
                    let lacking: Vec<&str> = expected.iter().filter(|s| !have.iter().any(|h| h.contains(*s))).copied().collect();
                    if !lacking.is_empty() {
                        lines.push(format!("  states to add ({k}): {}", lacking.join(", ")));
                    }
                }
            }
        }
        if !lines.is_empty() {
            out += &format!("{name}\n{}\n", lines.join("\n"));
        }
    }
    if out.is_empty() { "all components have their variants and states".into() } else { out }
}

/// Structure signature used to find repeated layers that should be components.
fn signature(v: &Value, depth: usize) -> String {
    let Some(o) = v.as_object() else { return String::new() };
    let ty = node_type(o);
    let mut s = format!("{ty}:{}", o.get("layout").and_then(Value::as_str).unwrap_or(""));
    if depth < 3 {
        if let Some(Value::Array(kids)) = o.get("children") {
            s += "(";
            s += &kids.iter().map(|k| signature(k, depth + 1)).collect::<Vec<_>>().join(",");
            s += ")";
        }
    }
    s
}

/// Symbols that read as icons: written as text, the glyph sits on the text's baseline, not in
/// the middle of its box (a ✓ in a checkbox looks off-center). The audit asks for icons.
const ICON_GLYPHS: &str = "✓✔✗✘×✕✖+−→←↑↓↗↘↖↙⇄⇆★☆♥♡⋯…≡☰⌘⏎↩⊕⊖●○◉▶◀▲▼▸◂▴▾›‹»«";

pub fn audit(p: &Project) -> String {
    let mut out = String::new();
    let mut glyphs: Vec<String> = vec![];
    let mut raw_colors: HashMap<String, usize> = HashMap::new();
    let mut raw_text = 0;
    let mut texts = 0;
    let mut instances = 0;
    let mut layers = 0;
    let mut repeated: HashMap<String, Vec<String>> = HashMap::new();

    fn walk(
        v: &Value,
        in_main: bool,
        colors: &mut HashMap<String, usize>,
        raw_text: &mut usize,
        texts: &mut usize,
        instances: &mut usize,
        layers: &mut usize,
        repeated: &mut HashMap<String, Vec<String>>,
        glyphs: &mut Vec<String>,
    ) {
        let Some(o) = v.as_object() else { return };
        *layers += 1;
        if o.contains_key("of") {
            *instances += 1;
        }
        for k in ["fill", "color", "stroke"] {
            // The dashed border of a component set is canvas chrome, not design.
            if k == "stroke" && o.contains_key("set") {
                continue;
            }
            let mut strings = vec![];
            collect_strings(o.get(k), &mut strings);
            for s in strings {
                let s = s.trim();
                if s.contains('#') || s.starts_with("rgb") || s.starts_with("hsl") {
                    if !s.contains('$') {
                        let key = s.split_whitespace().find(|w| w.starts_with('#') || w.starts_with("rgb") || w.starts_with("hsl")).unwrap_or(s);
                        *colors.entry(key.to_lowercase()).or_default() += 1;
                    }
                }
            }
        }
        if node_type(o) == "text" {
            *texts += 1;
            let text = o.get("text").and_then(Value::as_str).unwrap_or("").trim();
            if !text.is_empty() && text.chars().count() <= 2 && text.chars().all(|c| ICON_GLYPHS.contains(c)) {
                glyphs.push(format!("{text} {}", o.get("id").and_then(Value::as_str).unwrap_or("?")));
            }
            if !o.contains_key("textStyle") && o.contains_key("size") {
                *raw_text += 1;
            }
        }
        let is_main = in_main || o.contains_key("component");
        if !is_main && node_type(o) == "frame" && o.get("children").and_then(Value::as_array).map(|k| k.len() >= 2).unwrap_or(false) {
            let id = o.get("id").and_then(Value::as_str).unwrap_or("?");
            let name = o.get("name").and_then(Value::as_str).unwrap_or("");
            repeated.entry(signature(v, 0)).or_default().push(format!("{id} {name}").trim().to_string());
        }
        for k in o.get("children").and_then(Value::as_array).into_iter().flatten() {
            walk(k, is_main, colors, raw_text, texts, instances, layers, repeated, glyphs);
        }
    }
    fn collect_strings(v: Option<&Value>, out: &mut Vec<String>) {
        match v {
            Some(Value::String(s)) => out.push(s.clone()),
            Some(Value::Array(a)) => a.iter().for_each(|x| collect_strings(Some(x), out)),
            Some(Value::Object(o)) => o.values().for_each(|x| collect_strings(Some(x), out)),
            _ => {}
        }
    }

    let mut screens = vec![];
    for pg in p.pages.iter().filter(|pg| !pg.generated()) {
        for c in &pg.children {
            walk(c, false, &mut raw_colors, &mut raw_text, &mut texts, &mut instances, &mut layers, &mut repeated, &mut glyphs);
            if pg.is_device() {
                let mut kids = vec![];
                collect_screens(c, &mut kids);
                for s in kids {
                    let mut n = 0;
                    count_instances(s, &mut n);
                    let name = s.get("name").and_then(Value::as_str).unwrap_or("?");
                    if n == 0 {
                        screens.push(format!("{} ({}, page {})", name, s.get("id").and_then(Value::as_str).unwrap_or("?"), pg.name));
                    }
                }
            }
        }
    }
    /// Screens of a device page: frames, looking through sections and through the
    /// unfilled rows that only line screens up (as in Figma files).
    fn collect_screens<'v>(v: &'v Value, out: &mut Vec<&'v Value>) {
        let kids = v.get("children").and_then(Value::as_array);
        let is_section = v.get("type").and_then(Value::as_str) == Some("section");
        let is_row = v.get("fill").is_none()
            && kids.map(|k| !k.is_empty() && k.iter().all(|c| c.get("children").is_some())).unwrap_or(false);
        if is_section || (is_row && is_screen_candidate(v)) {
            kids.into_iter().flatten().for_each(|k| collect_screens(k, out));
        } else if is_screen_candidate(v) {
            out.push(v);
        }
    }
    fn count_instances(v: &Value, n: &mut usize) {
        if v.get("of").is_some() {
            *n += 1;
        }
        for k in v.get("children").and_then(Value::as_array).into_iter().flatten() {
            count_instances(k, n);
        }
    }

    let comps = p.components().iter().filter(|(k, m)| m[0].get("component").and_then(Value::as_str) == Some(k.as_str())).count();
    out += &format!("{layers} layers, {comps} components, {instances} instances\n");
    if !screens.is_empty() {
        out += &format!("\nScreens without any component instance ({}):\n- {}\n", screens.len(), screens.join("\n- "));
    }
    let mut reps: Vec<(&String, &Vec<String>)> = repeated.iter().filter(|(_, v)| v.len() >= 3).collect();
    reps.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    if !reps.is_empty() {
        out += "\nRepeated structures that should be components (same layout and children):\n";
        for (_, v) in reps.iter().take(8) {
            out += &format!("- {}× e.g. {}\n", v.len(), v.iter().take(4).cloned().collect::<Vec<_>>().join(", "));
        }
    }
    let mut colors: Vec<(&String, &usize)> = raw_colors.iter().collect();
    colors.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
    if !colors.is_empty() {
        out += &format!(
            "\nRaw colors instead of variables ({} uses): {}\n",
            colors.iter().map(|(_, n)| **n).sum::<usize>(),
            colors.iter().take(12).map(|(c, n)| format!("{c} ×{n}")).collect::<Vec<_>>().join(", ")
        );
    }
    if raw_text > 0 {
        out += &format!("\nTexts with a size but no textStyle: {raw_text} of {texts}\n");
    }
    if !glyphs.is_empty() {
        out += &format!(
            "\nSymbols written as text, not centered in their box: use an icon ({{\"icon\": \"check\"}}, x, plus, chevron-right…): {}\n",
            glyphs.iter().take(12).cloned().collect::<Vec<_>>().join(", ")
        );
    }
    out += &format!("\nComponent states:\n{}", states_report(p));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Page;

    #[test]
    fn audit_flags_symbols_written_as_text() {
        let mut p = Project::new("demo", "Demo");
        p.pages = vec![Page { kind: Some("mobile".into()), device: Some((390.0, 844.0)), ..Page::new("p1", "Mobile") }];
        p.pages[0].children = vec![json!({"id": "f1", "type": "frame", "name": "Settings", "children": [
            {"id": "t1", "type": "text", "text": "✓"},
            {"id": "t2", "type": "text", "text": " × "},
            {"id": "t3", "type": "text", "text": "Thin borders"},
            {"id": "t4", "type": "text", "text": "+ Add"},
            {"id": "t5", "type": "text", "text": "🛒"},
        ]})];
        let report = audit(&p);
        assert!(report.contains("Symbols written as text"), "{report}");
        assert!(report.contains("✓ t1, × t2"), "{report}");
        for kept in ["t3", "t4", "t5"] {
            assert!(!report.contains(&format!(" {kept}")), "{kept}: {report}");
        }
    }

    #[test]
    fn standard_pages_and_components_by_media() {
        // A Figma-like maquette: French page names prefixed with the maquette name, and a
        // "Components" section next to the screens of the mobile page.
        let mut p = Project::new("demo", "Demo");
        p.pages = vec![
            Page { kind: Some("mobile".into()), device: Some((390.0, 844.0)), ..Page::new("p1", "Demo · Mobile") },
            Page { kind: Some("tablet".into()), device: Some((768.0, 1024.0)), ..Page::new("p2", "Demo · Tablette") },
            Page { kind: Some("icons".into()), ..Page::new("p3", "Icônes") },
        ];
        p.pages[0].children = vec![
            json!({"id": "s1", "type": "section", "name": "Components", "children": [
                {"id": "b1", "type": "frame", "name": "Button", "component": "Button"},
            ]}),
            json!({"id": "s2", "type": "section", "name": "Onboarding", "children": [
                {"id": "f1", "type": "frame", "name": "Welcome"},
            ]}),
            json!({"id": "c2", "type": "frame", "name": "Tab bar", "component": "Tab bar"}),
        ];
        p.next_id = 10;
        let changes = p.ensure_standard_pages();
        assert!(changes.iter().any(|c| c.contains("\"Demo · Tablette\" to \"Tablet\"")), "{changes:?}");
        let names: Vec<&str> = p.pages.iter().map(|pg| pg.name.as_str()).collect();
        for n in ["Mobile", "Tablet", "Icons", "Components", "Design system", "Desktop"] {
            assert!(names.contains(&n), "{names:?}");
        }
        assert_eq!(consolidate_components(&mut p), 2);
        let mobile = p.pages.iter().find(|pg| pg.name == "Mobile").unwrap();
        assert_eq!(mobile.children.len(), 1, "only the screens stay");
        let comps = p.pages.iter().find(|pg| pg.kind.as_deref() == Some("components")).unwrap();
        let section = &comps.children[0];
        assert_eq!(section["name"], "Mobile");
        assert_eq!(section["children"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn nested_components_and_row_titles() {
        let mut p = Project::new("demo", "Demo");
        p.pages = vec![
            Page { kind: Some("components".into()), ..Page::new("p0", "Components") },
            Page { kind: Some("mobile".into()), device: Some((390.0, 844.0)), ..Page::new("p1", "Mobile") },
        ];
        p.pages[1].children = vec![json!({"id": "w", "type": "section", "name": "Screens", "x": 100, "y": 0, "children": [
            {"id": "t1", "type": "text", "name": "Row · Start", "text": "Start", "x": 0, "y": 0},
            {"id": "s1", "type": "frame", "name": "Welcome", "x": 0, "y": 70, "w": 390, "children": [
                {"id": "b1", "type": "frame", "name": "Button", "component": "Button", "x": 16, "y": 700, "w": 120}
            ]},
            {"id": "s2", "type": "frame", "name": "Sign in", "x": 470, "y": 70, "w": 390},
            {"id": "t2", "type": "text", "name": "Row · Home", "text": "Home", "x": 0, "y": 1000},
            {"id": "s3", "type": "frame", "name": "Home", "x": 0, "y": 1070, "w": 390}
        ]})];
        p.next_id = 100;
        assert_eq!(extract_nested_components(&mut p), 1);
        let screen = &p.pages[1].children[0]["children"][1];
        assert_eq!(screen["children"][0]["of"], "Button", "an instance replaces the main");
        assert_eq!(screen["children"][0]["x"], 16);
        let comps = &p.pages[0].children;
        assert_eq!(comps[0]["children"][0]["component"], "Button");
        assert!(comps[0]["children"][0].get("x").is_none());

        assert_eq!(sections_from_titles(&mut p), 2);
        let names: Vec<&str> = p.pages[1].children.iter().filter_map(|c| c["name"].as_str()).collect();
        assert_eq!(names, vec!["Start", "Home"], "the generic wrapper is gone, titles became sections");
        assert_eq!(p.pages[1].children[0]["children"].as_array().unwrap().len(), 2);
        assert_eq!(p.pages[1].children[0]["x"], 100.0);
        // A second pass changes nothing.
        let before = p.pages[1].children.clone();
        assert_eq!(sections_from_titles(&mut p), 0);
        assert_eq!(p.pages[1].children, before);
    }
}
