//! Structure rules of a maquette:
//! - device pages (Mobile / Tablet / Desktop): every screen has the page's width and at
//!   least its height; scenarios are sections laying their screens out in a row;
//! - new top-level nodes without a position are stacked below the page's content;
//! - top-level layers an edit made overlap are moved apart;
//! - all main components live on the Components page, in one section per media (Mobile,
//!   Tablet, Desktop) when they are specific to one; each component's variants are grouped
//!   in a "set" frame, its variants in a grid;
//! - audits: missing component states, structures repeated on several screens, components
//!   used once,
//!   raw colors, radii, shadows and text sizes that should be variables / text styles,
//!   restyled instances, what the laid-out screens cut or round twice, and screens out of
//!   order (a state, "Screen · state", right after its screen; `add` places it there).

use crate::layout::{self, Laid};
use crate::model::{Ty, is_section, node_type, parse_box, parse_shadows};
use crate::render;
use crate::store::{Project, Store, media_label, take_id};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const SCENARIO_GAP: f64 = 160.0;

pub fn is_screen_candidate(v: &Value) -> bool {
    v.as_object().map(|o| node_type(o) == "frame" && !o.contains_key("component") && !o.contains_key("set")).unwrap_or(false)
}

fn enforce_screen(v: &mut Value, size: (f32, f32), warnings: &mut Vec<String>) {
    let Some(o) = v.as_object_mut() else { return };
    let name = o.get("name").and_then(Value::as_str).unwrap_or("screen").to_string();
    if let Some(w) = o.get("w").and_then(Value::as_f64)
        && (w as f32 - size.0).abs() > 0.5
    {
        warnings.push(format!("screen '{name}': width {w} replaced by the page width {}", size.0));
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

/// A state of a screen is named "Screen · state"; its screen is the part before the first " · ".
fn base_name(name: &str) -> &str {
    name.split(" · ").next().unwrap_or(name)
}

fn name_of(v: &Value) -> &str {
    v.get("name").and_then(Value::as_str).unwrap_or("")
}

/// Where a new screen named "Screen · state", added without an index, goes on a device page:
/// right after its screen and that screen's other states, in their section (the section given
/// as parent, else the one holding the screen). None when it is not a state or its screen is
/// not there.
pub fn state_place(p: &Project, parent: &str, node: &Value) -> Option<(String, usize)> {
    let name = name_of(node);
    let base = base_name(name);
    if base == name || !is_screen_candidate(node) {
        return None;
    }
    let page = &p.pages[p.pages.iter().position(|pg| pg.id == parent).or_else(|| p.page_of(parent))?];
    if !page.is_device() {
        return None;
    }
    let after = |kids: &[Value]| kids.iter().rposition(|c| is_screen_candidate(c) && base_name(name_of(c)) == base).map(|i| i + 1);
    if parent != page.id {
        return after(p.find(parent)?.get("children")?.as_array()?).map(|i| (parent.to_string(), i));
    }
    page.children
        .iter()
        .filter(|c| is_section(c))
        .find_map(|s| Some((s.get("id")?.as_str()?.to_string(), after(s.get("children")?.as_array()?)?)))
        .or_else(|| after(&page.children).map(|i| (page.id.clone(), i)))
}

/// The screens holding layers `ids` (not the screens themselves: moving one changes none) that
/// are drawn elsewhere too: a screen on other device pages (the same name), with its states
/// ("Screen · state") for a screen, alone for a state. One line each, naming the drawings `ids`
/// leave as they were, so a change asked "everywhere" is not made on one screen only.
pub fn drawn_elsewhere(p: &Project, ids: &[String]) -> Vec<String> {
    let screens: Vec<(&str, &Value)> = p.pages.iter().filter(|pg| pg.is_device()).flat_map(|pg| page_screens(pg).into_iter().map(move |s| (pg.name.as_str(), s))).collect();
    fn id_of(s: &Value) -> &str {
        s.get("id").and_then(Value::as_str).unwrap_or_default()
    }
    let wanted: HashSet<&str> = ids.iter().map(|id| id.split('/').next().unwrap_or(id)).collect();
    // Each screen holding a layer of `ids`, found in one walk of each screen.
    let touched: Vec<&(&str, &Value)> = screens
        .iter()
        .filter(|(_, s)| !wanted.contains(id_of(s)) && !name_of(s).is_empty())
        .filter(|(_, s)| {
            let mut inside = HashSet::new();
            collect_ids(s, &mut inside);
            inside.iter().any(|id| wanted.contains(id))
        })
        .collect();
    let mut out = vec![];
    for (page, screen) in &touched {
        let name = name_of(screen);
        let state = base_name(name) != name;
        let others: Vec<String> = screens
            .iter()
            .filter(|(_, s)| if state { name_of(s) == name } else { base_name(name_of(s)) == name })
            .filter(|(_, s)| !touched.iter().any(|(_, t)| id_of(t) == id_of(s)))
            .map(|(pg, s)| format!("'{}' ({}, page {pg})", name_of(s), id_of(s)))
            .collect();
        if !others.is_empty() {
            out.push(format!("'{name}' ({}, page {page}) is also drawn as {}: make the same change there, unless it is meant for this one only", id_of(screen), others.join(", ")));
        }
    }
    out
}

/// The ids of `v` and of the layers inside it.
fn collect_ids<'v>(v: &'v Value, out: &mut HashSet<&'v str>) {
    if let Some(id) = v.get("id").and_then(Value::as_str) {
        out.insert(id);
    }
    for k in v.get("children").and_then(Value::as_array).into_iter().flatten() {
        collect_ids(k, out);
    }
}

/// How the device pages are organized, against the rule: one titled section per flow,
/// numbered 1, 2, 3… in the order of the journey, each state named "Screen · state" right
/// after its screen, no catch-all section of states.
fn organization(p: &Project) -> Vec<String> {
    let mut out = vec![];
    for pg in p.pages.iter().filter(|pg| pg.is_device()) {
        let page = &pg.name;
        let sections: Vec<&Value> = pg.children.iter().filter(|c| is_section(c)).collect();
        for c in pg.children.iter().filter(|c| is_screen_candidate(c)) {
            out.push(format!("'{}' (page {page}): outside a section; put it in the section of its flow", name_of(c)));
        }
        let numbers: Vec<u32> = sections.iter().filter_map(|s| name_of(s).split(" · ").next()?.trim().parse().ok()).collect();
        if !numbers.is_empty() && numbers.iter().copied().ne(1..=numbers.len() as u32) {
            let list = numbers.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
            out.push(format!("page {page}: sections numbered {list}; number them 1, 2, 3… in the order of the journey"));
        }
        // Each screen with the section holding it ("" for the page itself).
        let mut placed: Vec<(&str, Vec<&Value>)> = vec![("", pg.children.iter().filter(|c| is_screen_candidate(c)).collect())];
        for s in &sections {
            let title = name_of(s);
            let topic = title.split_once(" · ").filter(|(n, _)| n.trim().parse::<u32>().is_ok()).map_or(title, |(_, t)| t);
            if ["states", "misc", "other", "others"].contains(&topic.trim().to_lowercase().as_str()) {
                out.push(format!("section '{title}' (page {page}): a catch-all; put each state right after its screen, in that screen's flow"));
            }
            placed.push((title, s.get("children").and_then(Value::as_array).into_iter().flatten().filter(|c| is_screen_candidate(c)).collect()));
        }
        for (section, screens) in &placed {
            for (i, screen) in screens.iter().enumerate() {
                let name = name_of(screen);
                let base = base_name(name);
                if base == name {
                    continue;
                }
                let home = placed.iter().find_map(|(s, list)| list.iter().position(|c| name_of(c) == base).map(|at| (*s, at)));
                match home {
                    Some((s, _)) if s != *section => out.push(format!("'{name}' (page {page}) is in '{section}', its screen '{base}' in '{s}'; put it right after its screen")),
                    Some((_, at)) if at > i || screens[at..i].iter().any(|c| base_name(name_of(c)) != base) => {
                        out.push(format!("'{name}' (page {page}): not right after '{base}' and its other states"))
                    }
                    _ => {}
                }
            }
        }
    }
    out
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

/// After an edit, move apart the top-level layers it made overlap on each page (a screen grown
/// into the scenario below it): the layer it ran into moves down with everything below, or right
/// with everything beside, keeping the gap they had (`SCENARIO_GAP` for a new layer); the
/// Components page is arranged again instead. Layers that overlapped before the edit stay as
/// they are. Returns what moved.
pub fn keep_apart(store: &Store, before: &Project, p: &mut Project) -> Vec<String> {
    // Variables, styles and main components size the layers of every page; otherwise only the
    // pages whose layers changed can have moved.
    fn mains(q: &Project) -> Option<&Vec<Value>> {
        components_page(q).map(|i| &q.pages[i].children)
    }
    let shared = before.variables == p.variables && before.styles == p.styles && mains(before) == mains(p);
    let (mut ctx, mut old_ctx) = (None, None);
    let mut moved = vec![];
    for idx in 0..p.pages.len() {
        let old_idx = before.pages.iter().position(|pg| pg.id == p.pages[idx].id);
        if p.pages[idx].generated() || (shared && old_idx.is_some_and(|i| before.pages[i].children == p.pages[idx].children)) {
            continue;
        }
        let boxes = top_boxes(ctx.get_or_insert_with(|| render::ctx(store, p)), p, idx);
        if !boxes.iter().enumerate().any(|(i, a)| boxes[i + 1..].iter().any(|b| overlaps(a.1, b.1))) {
            continue;
        }
        let old: HashMap<String, Rect> =
            old_idx.map(|i| top_boxes(old_ctx.get_or_insert_with(|| render::ctx(store, before)), before, i)).unwrap_or_default().into_iter().collect();
        if !boxes.iter().enumerate().any(|(i, a)| boxes[i + 1..].iter().any(|b| overlaps_anew(&old, a, b))) {
            continue;
        }
        let page = p.pages[idx].name.clone();
        if p.pages[idx].kind.as_deref() == Some("components") {
            arrange_components(store, p, idx);
            moved.push(format!("arranged page {page} again so its sets no longer overlap"));
            continue;
        }
        let names = push_apart(&mut p.pages[idx].children, boxes, &old);
        if !names.is_empty() {
            moved.push(format!("moved {} on page {page} so they no longer overlap", names.join(", ")));
        }
    }
    moved
}

/// The boxes of a page's top-level layers placed by x/y (not anchored to the right or bottom).
fn top_boxes(ctx: &layout::Ctx, p: &Project, page_idx: usize) -> Vec<(String, Rect)> {
    let ids: Vec<&str> = p.pages[page_idx]
        .children
        .iter()
        .filter(|c| c.get("right").is_none() && c.get("bottom").is_none())
        .filter_map(|c| c.get("id").and_then(Value::as_str))
        .collect();
    render::boxes(ctx, p, page_idx, &ids).into_iter().map(|(id, (x, y, w, h))| (id, [x, y, x + w, y + h])).collect()
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// Whether two layers overlap and did not in `old` (a new layer did not).
fn overlaps_anew(old: &HashMap<String, Rect>, (ia, a): &(String, Rect), (ib, b): &(String, Rect)) -> bool {
    overlaps(*a, *b) && !old.get(ia).zip(old.get(ib)).is_some_and(|(oa, ob)| overlaps(*oa, *ob))
}

/// Resolve the overlaps between `boxes` (of top-level `layers`) that `old` did not have, the
/// highest first; returns the names of the layers moved.
fn push_apart(layers: &mut [Value], mut boxes: Vec<(String, Rect)>, old: &HashMap<String, Rect>) -> Vec<String> {
    let mut names: Vec<String> = vec![];
    let n = boxes.len();
    // How `boxes[j]` moves off `boxes[i]`: on which axis and how far, or None when it is `i`
    // that moves (or they do not overlap anew).
    let plan = |boxes: &[(String, Rect)], i: usize, j: usize| -> Option<(usize, f32)> {
        let ((ia, a), (ib, b)) = (&boxes[i], &boxes[j]);
        if i == j || !overlaps_anew(old, &boxes[i], &boxes[j]) {
            return None;
        }
        let before = (old.get(ia), old.get(ib));
        // The gap they had on that axis (none for a new layer).
        let gap = |axis: usize| match before {
            (Some(oa), Some(ob)) if ob[axis] >= oa[axis + 2] => ob[axis] - oa[axis + 2],
            _ => SCENARIO_GAP as f32,
        };
        let past = |axis: usize| (axis, a[axis + 2] + gap(axis) - b[axis]);
        let ahead = |axis: usize| (axis, a[axis] - gap(axis) - b[axis + 2]);
        let shortest = |ways: &[(usize, f32)]| ways.iter().copied().min_by(|x, y| x.1.abs().total_cmp(&y.1.abs()));
        match before {
            // Two layers already there: the one that was to the right moves right, the one that
            // was below moves down.
            (Some(oa), Some(ob)) => match (oa[2] <= ob[0], oa[3] <= ob[1]) {
                (true, true) => shortest(&[past(0), past(1)]),
                (true, false) => Some(past(0)),
                (false, true) => Some(past(1)),
                (false, false) => None,
            },
            // A new layer on one already there: the new one, the shortest way out.
            (Some(_), None) => shortest(&[past(0), past(1), ahead(0), ahead(1)]),
            (None, Some(_)) => None,
            // Two new layers: the lower (then the more to the right).
            (None, None) => ((a[1], a[0]) < (b[1], b[0])).then(|| shortest(&[past(0), past(1), ahead(0), ahead(1)])).flatten(),
        }
    };
    // The layers already there first, then the highest, then the leftmost.
    let key = |b: &(String, Rect)| (!old.contains_key(&b.0), b.1[1], b.1[0]);
    // The moves still to make, by pair (in order: the first of equal keys wins). A plan depends
    // on its two boxes only, so a move plans again just the pairs it changed.
    let mut plans: BTreeMap<(usize, usize), (usize, f32)> =
        (0..n).flat_map(|i| (0..n).map(move |j| (i, j))).filter_map(|(i, j)| Some(((i, j), plan(&boxes, i, j)?))).collect();
    let index: HashMap<String, usize> = layers.iter().enumerate().filter_map(|(at, c)| Some((c.get("id")?.as_str()?.to_string(), at))).collect();
    for _ in 0..4 * n * n {
        let Some((&(i, j), &(axis, d))) =
            plans.iter().min_by(|x, y| key(&boxes[x.0.1]).partial_cmp(&key(&boxes[y.0.1])).unwrap_or(std::cmp::Ordering::Equal))
        else {
            break;
        };
        let (a, b) = (boxes[i].1, boxes[j].1);
        // A new layer moves alone; one already there moves with what follows it (everything below
        // it, or everything level with the two and to its right), so rows and gaps stay.
        let block = old.contains_key(&boxes[j].0);
        let (top, bottom) = (a[1].min(b[1]), a[3].max(b[3]));
        let follows = |k: usize, r: &Rect| {
            k == j || (block && k != i && r[axis] >= b[axis] - 0.5 && (axis == 1 || (r[1] < bottom && r[3] > top)))
        };
        let mut moved = vec![false; n];
        for (k, (id, r)) in boxes.iter_mut().enumerate() {
            if !follows(k, r) {
                continue;
            }
            r[axis] += d;
            r[axis + 2] += d;
            moved[k] = true;
            let Some(o) = index.get(id.as_str()).and_then(|&at| layers[at].as_object_mut()) else {
                continue;
            };
            // A top-level layer's laid-out position is its x / y (written as a number).
            o.insert(["x", "y"][axis].into(), json!(r[axis]));
            let name = o.get("name").and_then(Value::as_str).unwrap_or(id).to_string();
            if !names.contains(&name) {
                names.push(name);
            }
        }
        // Two boxes that moved together keep their plan: it depends on how they lie relative to
        // each other.
        plans.retain(|&(a, b), _| moved[a] == moved[b]);
        for k in (0..n).filter(|&k| moved[k]) {
            for x in (0..n).filter(|&x| !moved[x]) {
                for (a, b) in [(k, x), (x, k)] {
                    if let Some(step) = plan(&boxes, a, b) {
                        plans.insert((a, b), step);
                    }
                }
            }
        }
    }
    names
}

/// Whether a layer is or holds a main component.
pub(crate) fn contains_component(v: &Value) -> bool {
    v.get("component").is_some() || v.get("children").and_then(Value::as_array).map(|k| k.iter().any(contains_component)).unwrap_or(false)
}

pub fn has_component(nodes: &[Value]) -> bool {
    nodes.iter().any(contains_component)
}

/// A section of a device page that only holds components (Figma files often keep a
/// "Components" section next to the screens).
fn is_component_section(v: &Value) -> bool {
    if !is_section(v) {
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
        is_section(c) && c.get("name").and_then(Value::as_str) == Some(media)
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
    const SIZE: &[&str] = &["w", "h", "minW", "maxW", "minH", "maxH"];
    fn take(v: &mut Value, next_id: &mut u64, out: &mut Vec<Value>, top: bool) {
        let Some(kids) = v.get_mut("children").and_then(Value::as_array_mut) else { return };
        for k in kids.iter_mut() {
            if !top && k.get("component").is_some() {
                let mut inst = serde_json::Map::new();
                inst.insert("id".into(), json!(take_id(next_id, "n")));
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
                    // The main keeps a set size: without it, a text that fills its width
                    // would stretch the main and every instance that gives no width.
                    o.retain(|key, v| !PLACE.contains(&key.as_str()) || (SIZE.contains(&key.as_str()) && v.is_number()));
                }
                out.push(main);
            } else {
                take(k, next_id, out, false);
            }
        }
    }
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
            take(&mut node, &mut p.next_id, &mut out, in_set);
            page.children.push(node);
        }
        if !out.is_empty() {
            moved.push((media, out));
        }
    }
    let count = moved.iter().map(|(_, n)| n.len()).sum();
    for (media, nodes) in moved {
        add_to_components(p, target, media, nodes);
    }
    count
}

/// The media sections of the Components page, in their standard order.
const MEDIA: [&str; 3] = ["Mobile", "Tablet", "Desktop"];

fn media_section(v: &Value) -> Option<&'static str> {
    if !is_section(v) {
        return None;
    }
    let name = v.get("name").and_then(Value::as_str)?;
    MEDIA.iter().find(|m| **m == name).copied()
}

/// The component a layer of the Components page holds: a set, a main, or a frame of variants
/// (never a section, even one holding only the variants of a component).
fn component_of(v: &Value) -> Option<&str> {
    if is_section(v) {
        return None;
    }
    v.get("set")
        .and_then(Value::as_str)
        .or_else(|| v.get("component").and_then(Value::as_str))
        .or_else(|| variant_group(v))
}

/// Where each main component belongs on the Components page: the section of the only media
/// it appears on, or `None` (Shared, outside the sections) when it appears on several media,
/// a shared component uses it or nothing does. A component appears on a media through its
/// instances on that device page, the values of instance-swap props (`"of":"{icon}"` in the
/// main) that name it, and the components that use it (a component inside a Desktop sidebar
/// appears on Desktop).
pub fn component_media(p: &Project) -> BTreeMap<String, Option<&'static str>> {
    let lib = p.components();
    // Instances name a component by its name or by the id of one of its mains.
    let name_of: HashMap<&str, &str> = lib
        .iter()
        .filter_map(|(key, mains)| Some((key.as_str(), mains.first()?.get("component")?.as_str()?)))
        .collect();
    let names: BTreeSet<&str> = name_of.values().copied().collect();
    // The instance-swap props of each component: the `{prop}` placeholders of `of` in its mains,
    // and those passed on to a nested instance's props (it may swap with them).
    fn swaps<'v>(v: &'v Value, out: &mut BTreeSet<&'v str>) {
        let nested = v.get("props").filter(|_| v.get("of").is_some()).and_then(Value::as_object).into_iter().flat_map(|o| o.values());
        for s in v.get("of").into_iter().chain(nested).filter_map(Value::as_str) {
            if let Some(prop) = s.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                out.insert(prop);
            }
        }
        v.get("children").and_then(Value::as_array).into_iter().flatten().for_each(|k| swaps(k, out));
    }
    let mut swap_props: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    for (key, mains) in &lib {
        if name_of.get(key.as_str()) == Some(&key.as_str()) {
            let props = swap_props.entry(key.as_str()).or_default();
            mains.iter().for_each(|m| swaps(m, props));
        }
    }
    let mut direct: HashMap<&str, BTreeSet<&'static str>> = HashMap::new();
    let mut users: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    struct Walk<'a, 'p> {
        name_of: &'a HashMap<&'p str, &'p str>,
        swap_props: &'a HashMap<&'p str, BTreeSet<&'p str>>,
        direct: &'a mut HashMap<&'p str, BTreeSet<&'static str>>,
        users: &'a mut HashMap<&'p str, BTreeSet<&'p str>>,
    }
    impl<'p> Walk<'_, 'p> {
        fn node(&mut self, v: &'p Value, owner: Option<&'p str>, media: Option<&'static str>) {
            let main = v.get("component").and_then(Value::as_str);
            let owner = main.or(owner);
            let of = v.get("of").and_then(Value::as_str).and_then(|s| self.name_of.get(s).copied());
            // An instance's props, or a main's defaults, that swap in another component.
            let swapped = of.or(main).and_then(|c| self.swap_props.get(c)).map(|props| {
                v.get("props").and_then(Value::as_object).into_iter().flatten().filter(|(k, _)| props.contains(k.as_str())).map(|(_, v)| v)
            });
            let swapped = swapped.into_iter().flatten().filter_map(Value::as_str).filter_map(|s| self.name_of.get(s).copied());
            let refs: Vec<&'p str> = of.into_iter().chain(swapped).collect();
            for used in refs {
                match (owner, media) {
                    (Some(o), _) if o != used => {
                        self.users.entry(used).or_default().insert(o);
                    }
                    (None, Some(m)) => {
                        self.direct.entry(used).or_default().insert(m);
                    }
                    _ => {}
                }
            }
            for k in v.get("children").and_then(Value::as_array).into_iter().flatten() {
                self.node(k, owner, media);
            }
        }
    }
    let mut walk = Walk { name_of: &name_of, swap_props: &swap_props, direct: &mut direct, users: &mut users };
    for pg in p.pages.iter().filter(|pg| !pg.generated()) {
        let media = pg.kind.as_deref().and_then(media_label);
        for c in &pg.children {
            walk.node(c, None, media);
        }
    }
    let no_users = BTreeSet::new();
    let users_of = |n: &str| users.get(n).unwrap_or(&no_users);
    // The media each component appears on: its own instances, and those of its users.
    let mut reach: HashMap<&str, BTreeSet<&'static str>> = names.iter().map(|n| (*n, direct.get(n).cloned().unwrap_or_default())).collect();
    loop {
        let mut changed = false;
        for n in names.iter() {
            let from: BTreeSet<&'static str> = users_of(n).iter().flat_map(|u| reach.get(u).into_iter().flatten().copied()).collect();
            let mine = reach.entry(n).or_default();
            if !from.is_subset(mine) {
                mine.extend(from);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut place: BTreeMap<&str, Option<&'static str>> = names
        .iter()
        .map(|n| {
            let mut media = reach.remove(n).unwrap_or_default();
            (*n, if media.len() == 1 { media.pop_first() } else { None })
        })
        .collect();
    // What a shared component uses is shared too.
    loop {
        let shared: Vec<&str> = names
            .iter()
            .filter(|n| place[*n].is_some() && users_of(n).iter().any(|u| place.get(u).is_some_and(Option::is_none)))
            .copied()
            .collect();
        if shared.is_empty() {
            break;
        }
        for n in shared {
            place.insert(n, None);
        }
    }
    place.into_iter().map(|(n, m)| (n.to_string(), m)).collect()
}

/// Move the component sets (and loose mains) of the Components page to the group where they
/// belong (see [`component_media`]): the section of their media, or outside the sections for
/// the shared ones. Layers of other sections and layers that hold no component stay where
/// they are; a media section this leaves empty goes. Returns the number of layers moved.
pub fn classify_components(p: &mut Project) -> usize {
    let Some(target) = components_page(p) else {
        return 0;
    };
    let place = component_media(p);
    let belongs = |v: &Value| component_of(v).and_then(|c| place.get(c)).copied();
    let mut moved: Vec<(Option<&'static str>, Value)> = vec![];
    // Each layer kept, with the media of the section when this empties it.
    let mut kept: Vec<(Value, Option<&'static str>)> = vec![];
    for mut node in std::mem::take(&mut p.pages[target].children) {
        if let Some(media) = media_section(&node) {
            let kids = node.get_mut("children").and_then(Value::as_array_mut).map(std::mem::take).unwrap_or_default();
            let before = kids.len();
            let mut stay = vec![];
            for k in kids {
                match belongs(&k) {
                    Some(to) if to != Some(media) => moved.push((to, k)),
                    _ => stay.push(k),
                }
            }
            let emptied = (stay.is_empty() && before > 0).then_some(media);
            node["children"] = Value::Array(stay);
            kept.push((node, emptied));
        } else if let Some(Some(to)) = belongs(&node) {
            moved.push((Some(to), node));
        } else {
            kept.push((node, None));
        }
    }
    // A section emptied here goes, unless it receives components (it keeps its id and place).
    let receives = |m: &str| moved.iter().any(|(to, _)| *to == Some(m));
    p.pages[target].children = kept.into_iter().filter(|(_, emptied)| emptied.is_none_or(receives)).map(|(n, _)| n).collect();
    let count = moved.len();
    for (media, node) in moved {
        add_to_components(p, target, media, vec![node]);
    }
    count
}

/// On a device page, Figma files often label rows of screens with a loose text ("Onboarding").
/// Each such title becomes a scenario section holding the screens of its row (the title text
/// is the section's name). Nothing else changes; titles without screens stay as they are.
pub fn sections_from_titles(p: &mut Project) -> usize {
    let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64);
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
            sections.push(json!({"id": take_id(next_id, "n"), "type": "section", "name": text, "x": ox + tx, "y": oy + ty,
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
            if is_section(&node) && node.get("layout").is_none() {
                let (ox, oy) = (num(&node, "x").unwrap_or(0.0), num(&node, "y").unwrap_or(0.0));
                let kids = node.get("children").and_then(Value::as_array).cloned().unwrap_or_default();
                let (sections, rest) = group(kids, ox, oy, &mut p.next_id);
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
        let (sections, rest) = group(loose, 0.0, 0.0, &mut p.next_id);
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
    made
}

/// Put a maquette in order without removing anything: standard pages, every main component
/// on the Components page (an instance stays where a nested main was) in the group of the
/// media that use it, scenario sections from the row titles of device pages, component sets
/// arranged (always with `arrange`, else only when components moved). Returns what changed.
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
    let classified = classify_components(p);
    if classified > 0 {
        changes.push(format!(
            "moved {classified} component sets to the group of the media they appear on (Shared when several media, a shared component or nothing uses them)"
        ));
    }
    let sections = sections_from_titles(p);
    if sections > 0 {
        changes.push(format!("made {sections} scenario sections from the row titles of the device pages"));
    }
    if let Some(i) = components_page(p).filter(|_| arrange || moved + nested + classified > 0) {
        let before = p.pages[i].children.clone();
        let sets = arrange_components(store, p, i);
        if p.pages[i].children != before {
            changes.push(format!("arranged {sets} component sets on the Components page"));
        }
    }
    changes
}

/// Group main components into sets: one frame per component, its variants in a grid (one
/// column per value of the last variant prop). Other layers are returned untouched.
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
                let v = written(v);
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
                    let v = m.get("variant").and_then(|v| v.get(k)).map(written);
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
        let id = set_ids.remove(&name).unwrap_or_else(|| json!(take_id(next_id, "n")));
        sets.push(json!({
            "id": id, "type": "frame", "name": name, "set": name,
            "layout": "grid", "columns": columns, "gap": 40, "padding": 40,
            "radius": 16, "clip": false, "children": mains,
        }));
    }
    (sets, others)
}

/// Room around the sets of a Components page section.
const SECTION_PADDING: f64 = 80.0;
/// The shared sets fill rows up to this width (a wider set has a row of its own).
const SHARED_ROW_WIDTH: f64 = 2400.0;
const SET_GAP: f64 = 120.0;
/// Between the shared sets and the sections, and between sections.
const GROUP_GAP: f64 = 200.0;

/// Arrange the Components page: sets of the shared components in rows on the left, then one
/// column per media section (its sets flowing in rows inside, the section at least as wide as
/// its widest set). Returns the number of sets.
pub fn arrange_components(store: &Store, p: &mut Project, page_idx: usize) -> usize {
    let mut count = 0;
    let mut loose = vec![];
    let mut sections = vec![];
    for node in std::mem::take(&mut p.pages[page_idx].children) {
        if is_section(&node) {
            sections.push(node);
        } else {
            loose.push(node);
        }
    }
    for sec in sections.iter_mut() {
        let kids = sec.get("children").and_then(Value::as_array).cloned().unwrap_or_default();
        let (sets, others) = group_sets(kids, &mut p.next_id);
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
        o.insert("padding".into(), json!(SECTION_PADDING));
        o.insert("align".into(), json!("start"));
        o.insert("children".into(), Value::Array(sets.into_iter().chain(others).collect()));
    }
    // Media sections in the standard order (Mobile, Tablet, Desktop), others after.
    let order = |s: &Value| {
        let name = s.get("name").and_then(Value::as_str).unwrap_or("");
        MEDIA.iter().position(|m| *m == name).unwrap_or(usize::MAX)
    };
    sections.sort_by_key(order);
    let (sets, others) = group_sets(loose, &mut p.next_id);
    count += sets.len();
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
    // Real sizes: a media section is at least as wide as its widest layer, the shared sets
    // fill rows, and the sections line up to their right.
    let id_of = |c: &Value| c.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    let mut ids: Vec<String> = vec![];
    for c in &p.pages[page_idx].children {
        if c.get("set").is_some() {
            ids.push(id_of(c));
        } else if is_section(c) {
            ids.extend(c.get("children").and_then(Value::as_array).into_iter().flatten().map(id_of));
        }
    }
    let sizes = render::sizes(store, p, &ids);
    let size = |c: &Value| sizes.get(&id_of(c)).map(|s| (s.0 as f64, s.1 as f64)).unwrap_or((400.0, 200.0));
    let (mut x, mut y, mut row_h, mut right) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for c in p.pages[page_idx].children.iter_mut().filter(|c| c.get("set").is_some()) {
        let (w, h) = size(c);
        if x > 0.0 && x + w > SHARED_ROW_WIDTH {
            (x, y, row_h) = (0.0, y + row_h + SET_GAP, 0.0);
        }
        c["x"] = json!(x);
        c["y"] = json!(y);
        right = right.max(x + w);
        row_h = row_h.max(h);
        x += w + SET_GAP;
    }
    let mut x = if right > 0.0 { right + GROUP_GAP } else { 0.0 };
    for c in p.pages[page_idx].children.iter_mut().filter(|c| is_section(c)) {
        let widest = c.get("children").and_then(Value::as_array).into_iter().flatten().map(|k| size(k).0).fold(0.0, f64::max);
        let w = c.get("w").and_then(Value::as_f64).unwrap_or(0.0).max((widest + 2.0 * SECTION_PADDING).ceil());
        c["w"] = json!(w);
        c["x"] = json!(x);
        c["y"] = json!(0);
        x += w + GROUP_GAP;
    }
    count
}

/// A component name as lowercase words between spaces ("IconButton/md" → " icon button md "),
/// so a control's name matches whole words: a table is no tab, research no search.
fn name_words(name: &str) -> String {
    let mut out = String::from(" ");
    let mut prev_lower = false;
    for c in name.chars() {
        if !c.is_alphanumeric() || (c.is_uppercase() && prev_lower) {
            out.push(' ');
        }
        prev_lower = c.is_lowercase();
        out.extend(c.to_lowercase());
    }
    out + " "
}

/// Whether the words of `name` (`name_words`) hold one of `words`, singular or plural.
fn names_one_of(name: &str, words: &[&str]) -> bool {
    words.iter().any(|w| ["", "s", "es"].iter().any(|plural| name.contains(&format!(" {w}{plural} "))))
}

/// Whether a word of `name` (`name_words`) is a compound ending with one of `words`
/// ("iconbutton", "textfield").
fn compound_of(name: &str, words: &[&str]) -> bool {
    name.split(' ').any(|word| words.iter().any(|w| word.len() > w.len() && word.ends_with(w)))
}

/// States expected for common interactive components.
fn expected_states(name: &str) -> &'static [&'static str] {
    let n = name_words(name);
    if names_one_of(&n, &["button", "bouton", "btn", "cta", "link", "lien", "tab", "onglet", "chip", "nav item", "menu item"]) || compound_of(&n, &["button", "btn"]) {
        &["default", "hover", "pressed", "focus", "disabled"]
    } else if names_one_of(&n, &["input", "field", "champ", "textarea", "select", "search", "searchbar", "dropdown"]) || compound_of(&n, &["field", "input"]) {
        &["default", "hover", "focus", "filled", "error", "disabled"]
    } else if names_one_of(&n, &["checkbox", "radio", "switch", "toggle"]) {
        &["off", "on", "disabled"]
    } else {
        &[]
    }
}

/// Whether a layer holds an instance of a component that `wanted` accepts.
fn holds_instance(v: &Value, wanted: &dyn Fn(&str) -> bool) -> bool {
    v.get("children").and_then(Value::as_array).into_iter().flatten().any(|c| c.get("of").and_then(Value::as_str).is_some_and(wanted) || holds_instance(c, wanted))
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
                let v = written(v);
                let vals = props.entry(k.clone()).or_default();
                if !vals.contains(&v) {
                    vals.push(v.clone());
                }
                c.insert(k.clone(), v);
            }
            combos.push(c);
        }
        let mut lines = vec![];
        // Cartesian product of the variant values, listed only when it stays short (counted
        // first: a few props with many values would make millions of combinations).
        let total = props.values().try_fold(1usize, |n, vals| n.checked_mul(vals.len()));
        if total.is_some_and(|n| n <= 64) {
            let mut all: Vec<BTreeMap<String, String>> = vec![BTreeMap::new()];
            for (k, vals) in &props {
                all = all
                    .into_iter()
                    .flat_map(|c| {
                        vals.iter().map(move |v| {
                            let mut c = c.clone();
                            c.insert(k.clone(), v.clone());
                            c
                        })
                    })
                    .collect();
            }
            let missing: Vec<String> = all
                .iter()
                .filter(|c| !combos.contains(c))
                .map(|c| c.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(", "))
                .collect();
            if !missing.is_empty() {
                lines.push(format!("  missing variants: {}", missing.join(" | ")));
            }
        }
        // A row of buttons or fields is not one: its controls have the states.
        let holds_controls = mains.iter().any(|m| holds_instance(m, &|of| !expected_states(of).is_empty()));
        let expected = if holds_controls { &[][..] } else { expected_states(name) };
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
    if depth < 3
        && let Some(Value::Array(kids)) = o.get("children")
    {
        s += "(";
        s += &kids.iter().map(|k| signature(k, depth + 1)).collect::<Vec<_>>().join(",");
        s += ")";
    }
    s
}

/// Symbols that read as icons: written as text, the glyph sits on the text's baseline, not in
/// the middle of its box (a ✓ in a checkbox looks off-center). The audit asks for icons.
const ICON_GLYPHS: &str = "✓✔✗✘×✕✖+−→←↑↓↗↘↖↙⇄⇆★☆♥♡⋯…≡☰⌘⏎↩⊕⊖●○◉▶◀▲▼▸◂▴▾›‹»«";

/// What the raw maquette shows: counts, repeated structures, values written by hand instead of
/// variables, symbols written as text and instances restyled instead of using a variant.
#[derive(Default)]
struct Tally {
    layers: usize,
    instances: usize,
    texts: usize,
    raw_text: usize,
    /// Raw value → uses.
    colors: HashMap<String, usize>,
    radii: HashMap<String, usize>,
    shadows: HashMap<String, usize>,
    /// Structure → its place in `drawings`.
    repeated: HashMap<String, usize>,
    /// For each structure, in the order of the maquette, each frame drawn with it ("id name")
    /// and the screen it is on.
    drawings: Vec<Vec<(String, String)>>,
    /// The screen being walked (none outside the device pages' screens).
    screen: String,
    glyphs: Vec<String>,
    restyled: Vec<String>,
    /// Main components set to a width around a text prop as wide as its words: name → the
    /// first of its mains.
    fixed: BTreeMap<String, String>,
    /// Id of each instance of a control (`is_control`) → its component.
    controls: HashMap<String, String>,
    /// Screens of the device pages: alike by design, never "repeated structures".
    screens: HashSet<String>,
    /// Component → how many instances use it.
    uses: HashMap<String, usize>,
    /// Containers whose layers are placed by x/y instead of an auto-layout.
    free: Vec<String>,
    /// The maquette's spacing variables (name, px), nearest first in the report.
    space: Vec<(String, f64)>,
    /// Raw spacing (gap, padding) off the scale or instead of a variable → uses.
    spacing: HashMap<String, usize>,
}

/// Layers that draw a shape: a container of only these is an illustration, placed by x/y.
const SHAPES: [&str; 8] = ["rect", "ellipse", "path", "line", "svg", "image", "icon", "vector"];

/// The maquette's spacing variables (`space.*`, `spacing.*`) with their value in px.
fn space_scale(p: &Project) -> Vec<(String, f64)> {
    let number = |v: &Value| v.as_f64().or_else(|| v.as_object()?.values().find_map(Value::as_f64));
    p.variables
        .iter()
        .flat_map(|c| c.vars.iter())
        .filter(|(name, _)| name.starts_with("space.") || name.starts_with("spacing."))
        .filter_map(|(name, v)| Some((name.clone(), number(v)?)))
        .collect()
}

/// Props that set how a component looks: an instance changing them is another look of the
/// component, which belongs in a variant of the main.
const LOOK: [&str; 5] = ["fill", "stroke", "radius", "shadow", "color"];

/// How many items of a list the audit names.
const SHOWN: usize = 12;

fn collect_strings(v: Option<&Value>, out: &mut Vec<String>) {
    match v {
        Some(Value::String(s)) => out.push(s.clone()),
        Some(Value::Array(a)) => a.iter().for_each(|x| collect_strings(Some(x), out)),
        Some(Value::Object(o)) => o.values().for_each(|x| collect_strings(Some(x), out)),
        _ => {}
    }
}

/// A value typed by hand: none of its texts names a variable (`$`) or a component prop
/// (`{label}`).
fn is_raw(v: &Value) -> bool {
    let mut strings = vec![];
    collect_strings(Some(v), &mut strings);
    !strings.iter().any(|s| s.contains('$') || s.contains('{'))
}

/// An image paint (or a list of them): an instance showing another image changes its content.
fn is_image(v: &Value) -> bool {
    match v {
        Value::Array(a) => !a.is_empty() && a.iter().all(is_image),
        _ => v.get("type").and_then(Value::as_str) == Some("image"),
    }
}

/// A button or a field: controls side by side share one height (a size variant). Links and
/// checkboxes are smaller by design.
fn is_control(component: &str) -> bool {
    expected_states(component).contains(&"hover") && !names_one_of(&name_words(component), &["link", "lien"])
}

/// A text inside `v` showing a component's prop ("{label}") on one line, as wide as its words:
/// in a box set to a width, a longer text runs out of it. A text set to a width, or stretched
/// across a column, wraps.
fn hugs_text_prop(v: &Value) -> bool {
    let stretched = v.get("layout").and_then(Value::as_str) == Some("column") && v.get("align").and_then(Value::as_str) == Some("stretch");
    v.get("children").and_then(Value::as_array).into_iter().flatten().any(|c| {
        let one_line = !stretched && c.get("w").is_none_or(|w| w == "hug");
        (one_line && c.get("text").and_then(Value::as_str).is_some_and(|t| t.contains('{'))) || hugs_text_prop(c)
    })
}

/// A prop value as written: a string without its quotes.
fn written(v: &Value) -> String {
    v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())
}

impl Tally {
    /// Gap and padding values: with spacing variables, each raw one (named with the nearest
    /// variable); without, those off Tailwind's scale (1 px and multiples of 2), which code can only
    /// write as arbitrary values.
    fn tally_spacing(&mut self, o: &serde_json::Map<String, Value>) {
        for key in ["gap", "rowGap", "colGap", "padding"] {
            let values: Vec<f64> = match o.get(key) {
                Some(Value::Number(n)) => n.as_f64().into_iter().collect(),
                Some(Value::Array(a)) => a.iter().filter_map(Value::as_f64).collect(),
                _ => vec![],
            };
            for n in values.into_iter().filter(|n| *n > 0.0) {
                let entry = if self.space.is_empty() {
                    // 1 px is on the scale too (`p-px`).
                    (n != 1.0 && (n / 2.0).fract() != 0.0).then(|| format!("{n} (nearest {})", (n / 4.0).round().max(1.0) * 4.0))
                } else {
                    let nearest = self.space.iter().min_by(|a, b| (a.1 - n).abs().total_cmp(&(b.1 - n).abs()));
                    nearest.map(|(name, v)| format!("{n} (${name} = {v})"))
                };
                if let Some(e) = entry {
                    *self.spacing.entry(e).or_default() += 1;
                }
            }
        }
    }

    fn walk(&mut self, v: &Value, in_main: bool) {
        let Some(o) = v.as_object() else { return };
        let id = o.get("id").and_then(Value::as_str).unwrap_or("?");
        self.layers += 1;
        if o.contains_key("of") {
            self.instances += 1;
        }
        // Inside a main component, an instance set to a look is how a variant is made.
        if let Some(of) = o.get("of").and_then(Value::as_str).filter(|_| !in_main) {
            // The instance's own props, then each override ("Action/Label color"); a null
            // removes the prop, so the main's look stays.
            let overrides = o.get("overrides").and_then(Value::as_object).into_iter().flatten();
            let changed: Vec<String> = std::iter::once((String::new(), o))
                .chain(overrides.filter_map(|(path, ov)| Some((format!("{path} "), ov.as_object()?))))
                .flat_map(|(path, m)| {
                    LOOK.iter().filter(|k| m.get(**k).is_some_and(|v| !v.is_null() && !(**k == "fill" && is_image(v)))).map(move |k| format!("{path}{k}"))
                })
                .collect();
            if !changed.is_empty() {
                self.restyled.push(format!("{of} {id} ({})", changed.join(", ")));
            }
        }
        if let Some(of) = o.get("of").and_then(Value::as_str) {
            *self.uses.entry(of.to_string()).or_default() += 1;
            if is_control(of) {
                self.controls.insert(id.to_string(), of.to_string());
            }
        }
        self.tally_spacing(o);
        let kids = o.get("children").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        if node_type(o) == "frame"
            && !o.contains_key("layout")
            && !o.contains_key("set")
            && kids.len() >= 2
            && !kids.iter().all(|k| k.as_object().is_some_and(|k| SHAPES.contains(&node_type(k).as_str())))
        {
            let name = o.get("name").or(o.get("component")).and_then(Value::as_str).unwrap_or("");
            self.free.push(format!("{name} {id}").trim().to_string());
        }
        // A square keeps its size whatever its text (an avatar's initials).
        if let Some(name) = o.get("component").and_then(Value::as_str)
            && let Some(w) = o.get("w").and_then(Value::as_f64)
            && o.get("h").and_then(Value::as_f64) != Some(w)
            && !self.fixed.contains_key(name)
            && hugs_text_prop(v)
        {
            self.fixed.insert(name.to_string(), format!("{name} {id} (w {w})"));
        }
        for k in ["fill", "color", "stroke"] {
            let mut strings = vec![];
            collect_strings(o.get(k), &mut strings);
            for s in strings {
                let s = s.trim();
                if (s.contains('#') || s.starts_with("rgb") || s.starts_with("hsl")) && !s.contains('$') {
                    let key = s.split_whitespace().find(|w| w.starts_with('#') || w.starts_with("rgb") || w.starts_with("hsl")).unwrap_or(s);
                    *self.colors.entry(key.to_lowercase()).or_default() += 1;
                }
            }
        }
        // A component set's frame is Botgma's own, not the designer's. Only what draws something
        // counts: a pill ("full", "50%") is a shape and 0 no radius, an empty list no shadow.
        if !o.contains_key("set") {
            let draws_radius = |r: &Value| !crate::model::is_pill_radius(r) && parse_box(Some(r)).iter().any(|v| *v > 0.0);
            if let Some(r) = o.get("radius").filter(|r| is_raw(r) && draws_radius(r)) {
                *self.radii.entry(written(r)).or_default() += 1;
            }
            let draws = |s: &Value| s.as_str() != Some("none") && parse_shadows(s).is_ok_and(|v| !v.is_empty());
            if let Some(s) = o.get("shadow").filter(|s| is_raw(s) && draws(s)) {
                *self.shadows.entry(written(s)).or_default() += 1;
            }
        }
        if node_type(o) == "text" {
            self.texts += 1;
            let text = o.get("text").and_then(Value::as_str).unwrap_or("").trim();
            if !text.is_empty() && text.chars().count() <= 2 && text.chars().all(|c| ICON_GLYPHS.contains(c)) {
                self.glyphs.push(format!("{text} {id}"));
            }
            if !o.contains_key("textStyle") && o.contains_key("size") {
                self.raw_text += 1;
            }
        }
        let is_main = in_main || o.contains_key("component");
        let is_screen = self.screens.contains(id);
        // A row or grid of instances only arranges them: it stays a frame.
        let arranges = kids.iter().all(|k| k.get("of").is_some());
        if !is_main && node_type(o) == "frame" && !is_screen && kids.len() >= 2 && !arranges && !self.screen.is_empty() {
            let name = o.get("name").and_then(Value::as_str).unwrap_or("");
            let at = *self.repeated.entry(signature(v, 0)).or_insert(self.drawings.len());
            if at == self.drawings.len() {
                self.drawings.push(vec![]);
            }
            self.drawings[at].push((format!("{id} {name}").trim().to_string(), self.screen.clone()));
        }
        let outer = if is_screen { std::mem::replace(&mut self.screen, id.to_string()) } else { String::new() };
        for k in kids {
            self.walk(k, is_main);
        }
        if is_screen {
            self.screen = outer;
        }
    }
}

/// The first items of a list, one per line, then how many more.
fn bullets(items: &[String]) -> String {
    let more = items.len().saturating_sub(SHOWN);
    let list = items.iter().take(SHOWN).cloned().collect::<Vec<_>>().join("\n- ");
    if more > 0 { format!("- {list}\n- … and {more} more") } else { format!("- {list}") }
}

/// Box (x0, y0, x1, y1) in page coordinates.
type Rect = [f32; 4];

/// How far `r` goes past `c`, in px (0 when inside).
fn overflow(r: Rect, c: Rect) -> f32 {
    [c[0] - r[0], c[1] - r[1], r[2] - c[2], r[3] - c[3]].into_iter().fold(0.0, f32::max)
}

/// How far `r` goes past the left or right side of `c`.
fn sideways(r: Rect, c: Rect) -> f32 {
    (c[0] - r[0]).max(r[2] - c[2]).max(0.0)
}

/// The box a layer's drop shadows paint, None without one.
fn shadow_box(n: &layout::N, r: Rect) -> Option<Rect> {
    let shadows = n.p.get("shadow").and_then(|v| parse_shadows(v).ok())?;
    shadows.iter().filter(|s| !s.inset).map(|s| {
        let reach = s.blur + s.spread;
        [r[0] + s.x - reach, r[1] + s.y - reach, r[2] + s.x + reach, r[3] + s.y + reach]
    }).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
}

/// Corner radii as drawn (top-left, top-right, bottom-right, bottom-left): never more than half
/// the shorter side. None for a pill, which keeps its shape whatever the corner around it.
fn corners(l: &Laid) -> Option<[f32; 4]> {
    let radii = crate::svg::radii(l.n);
    if radii.contains(&crate::svg::FULL) {
        return None;
    }
    let half = (l.w.min(l.h) / 2.0).max(0.0);
    Some(radii.map(|r| r.clamp(0.0, half)))
}

/// A layer whose corners can be seen: a fill, a border, a shadow or an image.
fn shows_corners(l: &Laid) -> bool {
    l.n.ty == Ty::Image || ["fill", "stroke", "shadow", "src"].iter().any(|k| l.n.p.get(*k).is_some_and(|v| !v.is_null()))
}

/// A layer's name and id; a layer drawn by an instance ("n12/n3") goes by the id in its main
/// component ("n3"), where it is fixed once for every instance.
fn label(l: &Laid) -> String {
    format!("{} {}", l.n.name(), main_id(l)).trim().to_string()
}

/// A layer's id in its main component ("n12/n3" → "n3"), its own id outside instances.
fn main_id<'l>(l: &'l Laid) -> &'l str {
    l.n.id.rsplit('/').next().unwrap_or(&l.n.id)
}

/// Adds a finding once (every instance of a main repeats it), up to 200.
fn note(found: &mut Vec<String>, line: String) {
    if found.len() < 200 && !found.contains(&line) {
        found.push(line);
    }
}

/// What the laid-out screens show: layers and shadows cut by a container, and rounded layers
/// as round as the corner around them.
#[derive(Default)]
struct Drawn {
    /// Ids of the device pages' screens (`collect_screens`).
    screens: HashSet<String>,
    cut: Vec<String>,
    shadows: Vec<String>,
    corners: Vec<String>,
    /// Texts larger than their box or running past their auto-layout parent.
    overflow: Vec<String>,
    /// Rows of controls of different heights.
    heights: Vec<String>,
    /// `Tally::controls`.
    controls: HashMap<String, String>,
}

impl Drawn {
    /// `clips`: the clipping frames around `l`, outermost first. The outermost is the screen (or
    /// a main component on its own): what it cuts is off screen. A frame inside it that clips
    /// cuts a shadow, or the cards of a row that should run to the screen's edge (a carousel):
    /// only layers of a row (`in_row`) count as cut, and only sideways, since a frame cutting a
    /// column (a list in a sheet) or a layer placed by hand usually does it on purpose.
    fn walk<'b, 'a>(&mut self, l: &'b Laid<'a>, origin: (f32, f32), in_row: bool, clips: &mut Vec<(&'b Laid<'a>, Rect)>) {
        if !l.n.visible() {
            return;
        }
        // A screen inside a frame that lines screens up starts over: only the screen cuts.
        if !clips.is_empty() && self.screens.contains(&l.n.id) {
            return self.walk(l, origin, in_row, &mut vec![]);
        }
        let (x, y) = (origin.0 + l.x, origin.1 + l.y);
        let past = |r: Rect, measure: fn(Rect, Rect) -> f32| {
            let screen = clips.first()?.1;
            // Only the part the screen would show counts.
            let shown = [r[0].max(screen[0]), r[1].max(screen[1]), r[2].min(screen[2]), r[3].min(screen[3])];
            if shown[0] >= shown[2] || shown[1] >= shown[3] {
                return None;
            }
            clips[1..].iter().rev().map(|(by, c)| (label(by), measure(shown, *c))).find(|(_, o)| *o > 1.0)
        };
        let rect = [x, y, x + l.w, y + l.h];
        if in_row && let Some((by, px)) = past(rect, sideways) {
            note(&mut self.cut, format!("{} by {by}, {} px", label(l), px.round()));
            return;
        }
        if let Some((by, px)) = shadow_box(l.n, rect).and_then(|r| past(r, overflow)) {
            note(&mut self.shadows, format!("{} by {by}, {} px", label(l), px.round()));
        }
        self.nested_corners(l);
        self.texts_fit(l);
        let clipping = crate::svg::clips(l);
        if clipping {
            clips.push((l, rect));
        }
        let row = l.n.layout_kind() == Some("row");
        if row {
            self.row_heights(l);
        }
        for c in l.children.iter() {
            self.walk(c, (x, y), row && !c.n.bool("absolute"), clips);
        }
        if clipping {
            clips.pop();
        }
    }

    /// A text larger than its box (a fixed size, or a word longer than the width) or running past
    /// the side of the auto-layout frame holding it: a longer text would break the layout.
    fn texts_fit(&mut self, l: &Laid) {
        if let Some(t) = &l.text {
            let past = (t.width - l.w).max(t.height - l.h);
            if past > 2.0 {
                note(&mut self.overflow, format!("{} {} px larger than its box", label(l), past.round()));
            }
        }
        if l.n.layout_kind().is_none() {
            return;
        }
        for c in l.children.iter().filter(|c| c.text.is_some() && c.n.visible() && !c.n.bool("absolute")) {
            let past = (c.x + c.w - l.w).max(-c.x);
            if past > 2.0 {
                note(&mut self.overflow, format!("{} past {} by {} px", label(c), label(l), past.round()));
            }
        }
    }

    /// Controls side by side in a row drawn at different heights.
    fn row_heights(&mut self, l: &Laid) {
        let controls: Vec<(&String, f32)> = l
            .children
            .iter()
            .filter(|c| c.n.visible() && !c.n.bool("absolute"))
            .filter_map(|c| Some((self.controls.get(main_id(c))?, c.h)))
            .collect();
        let (low, high) = controls.iter().fold((f32::MAX, 0.0f32), |(lo, hi), (_, h)| (lo.min(*h), hi.max(*h)));
        if controls.len() >= 2 && high - low > 1.0 {
            let list = controls.iter().map(|(name, h)| format!("{name} {}", h.round())).collect::<Vec<_>>().join(", ");
            note(&mut self.heights, format!("{}: {list}", label(l)));
        }
    }

    /// A rounded child near a rounded corner of `p` draws concentric corners when its radius is
    /// the outer one minus the space between them; as round as the outer one (or more), the
    /// band between them is thicker at the corner.
    fn nested_corners(&mut self, p: &Laid) {
        let Some(outer) = corners(p).filter(|o| o.iter().any(|r| *r >= 0.5) && shows_corners(p)) else { return };
        for c in p.children.iter().filter(|c| c.n.visible() && shows_corners(c)) {
            let Some(inner) = corners(c) else { continue };
            let (left, top, right, bottom) = (c.x, c.y, p.w - c.x - c.w, p.h - c.y - c.h);
            let gaps = [(left, top), (right, top), (right, bottom), (left, bottom)];
            let too_round = (0..4).find_map(|i| {
                let (gx, gy) = gaps[i];
                let gap = gx.max(gy);
                // Concentric only when it is in from both sides of the corner.
                (gx.min(gy) > 0.5 && gap < outer[i] && inner[i] > outer[i] - gap + 1.0).then_some((i, gap))
            });
            if let Some((i, gap)) = too_round {
                let line = format!(
                    "{} radius {} in {} radius {}, {} px in: use {}",
                    label(c), inner[i].round(), label(p), outer[i].round(), gap.round(), (outer[i] - gap).round()
                );
                note(&mut self.corners, line);
            }
        }
    }
}

/// The screens of a page (`collect_screens`).
fn page_screens(page: &crate::store::Page) -> Vec<&Value> {
    let mut out = vec![];
    for c in &page.children {
        collect_screens(c, &mut out);
    }
    out
}

/// Screens of a device page: frames, looking through sections and through the unfilled rows
/// that only line screens up (as in Figma files).
fn collect_screens<'v>(v: &'v Value, out: &mut Vec<&'v Value>) {
    let kids = v.get("children").and_then(Value::as_array);
    let section = is_section(v);
    let is_row = v.get("fill").is_none()
        && kids.map(|k| !k.is_empty() && k.iter().all(|c| c.get("children").is_some())).unwrap_or(false);
    if section || (is_row && is_screen_candidate(v)) {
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

/// Components drawn alike (same layers, same radius, a fill and a border or not) under
/// different names: one component with a variant or a boolean prop, each group on a line.
fn look_alikes(lib: &crate::components::Library) -> Vec<String> {
    let mut groups: BTreeMap<String, Vec<&String>> = BTreeMap::new();
    for (name, mains) in lib {
        let m = &mains[0];
        let layers = m.get("children").and_then(Value::as_array).map_or(0, Vec::len);
        if m.get("component").and_then(Value::as_str) != Some(name.as_str()) || layers < 2 {
            continue;
        }
        let radius = m.get("radius").map(written).unwrap_or_default();
        let look = format!("{} {radius} {} {}", signature(m, 0), m.get("fill").is_some(), m.get("stroke").is_some());
        groups.entry(look).or_default().push(name);
    }
    groups.into_values().filter(|names| names.len() >= 2).map(|names| names.iter().map(|n| n.as_str()).collect::<Vec<_>>().join(", ")).collect()
}

/// Variables no layer, page, text style or other variable refers to.
fn unused_variables(p: &Project) -> Vec<String> {
    let mut used = HashSet::new();
    for pg in p.pages.iter().filter(|pg| !pg.generated()) {
        pg.children.iter().for_each(|c| crate::vars::Vars::referenced(c, &mut used));
        if let Some(bg) = &pg.background {
            crate::vars::Vars::referenced(&json!(bg), &mut used);
        }
    }
    let styles = p.styles.text.values();
    let values = p.variables.iter().flat_map(|c| c.vars.values());
    styles.chain(values).for_each(|v| crate::vars::Vars::referenced(v, &mut used));
    p.variables.iter().flat_map(|c| c.vars.keys()).filter(|n| !used.contains(&n.to_ascii_lowercase())).cloned().collect()
}

/// Main components no layer is an instance of.
/// The components used `wanted` times: none (unused), or once and drawn as one main, without
/// variants (a part of one screen; a control with its states stays a component).
fn components_used(lib: &crate::components::Library, uses: &HashMap<String, usize>, wanted: usize) -> Vec<String> {
    let mut out: Vec<String> = lib
        .iter()
        .filter(|(k, m)| m[0].get("component").and_then(Value::as_str) == Some(k.as_str()))
        .filter(|(k, m)| uses.get(k.as_str()).copied().unwrap_or(0) == wanted && (wanted == 0 || m.len() == 1))
        .map(|(k, m)| format!("{k} {}", m[0].get("id").and_then(Value::as_str).unwrap_or("?")))
        .collect();
    out.sort();
    out
}

/// Up to `SHOWN` raw values, most used first (then by name), with the number of uses.
fn most_used(values: &HashMap<String, usize>) -> String {
    let mut values: Vec<(&String, &usize)> = values.iter().collect();
    values.sort_by_key(|(value, n)| (std::cmp::Reverse(**n), *value));
    let uses: usize = values.iter().map(|(_, n)| **n).sum();
    let list = values.iter().take(SHOWN).map(|(c, n)| format!("{c} ×{n}")).collect::<Vec<_>>().join(", ");
    format!("({uses} uses): {list}")
}

pub fn audit(store: &Store, p: &Project) -> String {
    let mut out = String::new();
    let mut t = Tally { space: space_scale(p), ..Tally::default() };
    for pg in p.pages.iter().filter(|pg| pg.is_device()) {
        t.screens.extend(page_screens(pg).into_iter().filter_map(|s| s.get("id").and_then(Value::as_str).map(str::to_string)));
    }
    let mut drawn = Drawn::default();
    let mut screens = vec![];
    for pg in p.pages.iter().filter(|pg| !pg.generated()) {
        for c in &pg.children {
            t.walk(c, false);
        }
        for s in page_screens(pg).into_iter().filter(|_| pg.is_device()) {
            let mut n = 0;
            count_instances(s, &mut n);
            let id = s.get("id").and_then(Value::as_str).unwrap_or("?");
            drawn.screens.insert(id.to_string());
            if n == 0 {
                let name = s.get("name").and_then(Value::as_str).unwrap_or("?");
                screens.push(format!("{name} ({id}, page {})", pg.name));
            }
        }
    }

    let ctx = render::ctx(store, p);
    let comps = ctx.components.iter().filter(|(k, m)| m[0].get("component").and_then(Value::as_str) == Some(k.as_str())).count();
    out += &format!("{} layers, {comps} components, {} instances\n", t.layers, t.instances);
    if !screens.is_empty() {
        out += &format!("\nScreens without any component instance ({}):\n- {}\n", screens.len(), screens.join("\n- "));
    }
    // Three frames alike on two screens or more: alike on one screen only (a list, an
    // illustration) is no reason for a component.
    let screens_of = |v: &[(String, String)]| v.iter().map(|(_, s)| s.as_str()).collect::<HashSet<_>>().len();
    let mut reps: Vec<&Vec<(String, String)>> = t.drawings.iter().filter(|v| v.len() >= 3 && screens_of(v) >= 2).collect();
    reps.sort_by_key(|v| std::cmp::Reverse(v.len()));
    if !reps.is_empty() {
        out += "\nStructures repeated on several screens (one component would draw them all; a row or grid that only arranges instances stays a frame):\n";
        for v in reps.iter().take(8) {
            let some = v.iter().take(4).map(|(l, _)| l.as_str()).collect::<Vec<_>>().join(", ");
            out += &format!("- {}× on {} screens, e.g. {some}\n", v.len(), screens_of(v));
        }
    }
    for (values, title) in [(&t.colors, "colors instead of variables"), (&t.radii, "radii instead of $radius.* variables"), (&t.shadows, "shadows instead of $shadow.* variables")] {
        if !values.is_empty() {
            out += &format!("\nRaw {title} {}\n", most_used(values));
        }
    }
    if !t.spacing.is_empty() {
        let what = if t.space.is_empty() { "off the spacing scale (1 px or multiples of 2 px, preferably of 4: code writes the others as arbitrary values)" } else { "instead of $space.* variables" };
        out += &format!("\nRaw spacing {what} {}\n", most_used(&t.spacing));
    }
    if t.raw_text > 0 {
        out += &format!("\nTexts with a size but no textStyle: {} of {}\n", t.raw_text, t.texts);
    }
    if !t.glyphs.is_empty() {
        out += &format!(
            "\nSymbols written as text, not centered in their box: use an icon ({{\"icon\": \"check\"}}, x, plus, chevron-right…): {}\n",
            t.glyphs.iter().take(SHOWN).cloned().collect::<Vec<_>>().join(", ")
        );
    }

    drawn.controls = std::mem::take(&mut t.controls);
    for i in (0..p.pages.len()).filter(|&i| !p.pages[i].generated()) {
        let root = layout::page_root(p, i, &ctx);
        drawn.walk(&layout::layout_page(&root, &ctx), (0.0, 0.0), false, &mut vec![]);
    }
    let _ = crate::text::take_missing();
    for (found, title) in [
        (&t.fixed.values().cloned().collect(), "Components set to a width around a text as wide as its words (a longer text overflows: let the component hug its text with padding and minW, or give the text w fill and maxLines)"),
        (&drawn.overflow, "Texts that do not fit (a longer text breaks the layout: let the box hug its text, or w fill with maxLines)"),
        (&drawn.heights, "Controls of different heights in one row (one height per size: give them the same size variant)"),
        (&look_alikes(&ctx.components), "Components drawn alike under different names (one component with a variant or a boolean prop)"),
        (&unused_variables(p), "Variables nothing uses (use them in place of raw values, or delete them)"),
        (&t.restyled, "Instances restyled instead of using a variant (a component looks the same everywhere: change the main, or add a variant for another look, e.g. kind=danger)"),
        (&drawn.cut, "Layers cut by a container inside the screen (a carousel or a row runs to the screen's edge: clip:false on that container and its parents up to the screen)"),
        (&drawn.shadows, "Shadows cut by a container (give it padding as wide as the shadow, offset + blur + spread, or clip:false)"),
        (&drawn.corners, "Nested corners as round as the corner around them (inner radius = outer radius − the space between them)"),
        (&t.free, "Containers placed by x/y instead of an auto-layout (row, column or grid with gap and padding, children hug or fill; only an overlay is absolute, anchored by right, bottom or center)"),
        (&components_used(&ctx.components, &t.uses, 0), "Components nothing uses (use them, or delete them)"),
        (&components_used(&ctx.components, &t.uses, 1), "Components used once (a part of one screen: draw it in its screen unless another screen will use it)"),
        (&organization(p), "Screens out of order (one titled section per flow, numbered 1, 2, 3… in the order of the journey; each state named \"Screen · state\", right after its screen)"),
    ] {
        if !found.is_empty() {
            out += &format!("\n{title}:\n{}\n", bullets(found));
        }
    }
    out += &format!("\nComponent states:\n{}", states_report(p));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Collection, Page};

    #[test]
    fn states_report_lists_missing_variants_only_when_few() {
        let mut p = Project::new("demo", "Demo");
        // Two of the four size × tone combinations exist.
        let chip = |size: &str, tone: &str| json!({"component": "Chip", "variant": {"size": size, "tone": tone}});
        // 20 mains, each with its own value of 6 props: 20^6 combinations, never listed.
        let wide: Vec<Value> = (0..20).map(|i| json!({"component": "Wide", "variant": (0..6).map(|k| (format!("p{k}"), json!(format!("v{i}")))).collect::<serde_json::Map<String, Value>>()})).collect();
        p.pages[0].children = [vec![chip("s", "a"), chip("l", "b")], wide].concat();
        let report = states_report(&p);
        assert!(report.contains("Chip\n  missing variants: size=s, tone=b | size=l, tone=a"), "{report}");
        assert!(!report.contains("Wide"), "{report}");
    }

    #[test]
    fn audit_flags_what_a_longer_text_or_another_component_would_break() {
        let text = |t: &str| json!({"type": "text", "text": t});
        let mains = vec![
            // A fixed width around a label: a longer one overflows.
            json!({"id": "b1", "type": "frame", "component": "Button", "w": 120, "h": 44, "layout": "row", "children": [text("{label}")], "props": {"label": "Save"}}),
            // A square keeps its size, and a field hugs its text.
            json!({"id": "a1", "type": "frame", "component": "Avatar", "w": 40, "h": 40, "layout": "row", "children": [text("{initials}")], "props": {"initials": "AB"}}),
            json!({"id": "f1", "type": "frame", "component": "Search field", "h": 48, "padding": 12, "layout": "row", "children": [text("{value}")], "props": {"value": "Find"}}),
            // A row set to a width whose text wraps inside it, and a column stretching its text.
            json!({"id": "w1", "type": "frame", "component": "Row", "w": 320, "layout": "row", "children": [{"type": "text", "text": "{name}", "w": "fill"}], "props": {"name": "Alice"}}),
            json!({"id": "w2", "type": "frame", "component": "Card", "w": 320, "layout": "column", "align": "stretch", "children": [text("{body}")], "props": {"body": "Hello"}}),
            // Another component whose name starts with the first one's is still listed.
            json!({"id": "b2", "type": "frame", "component": "Button Large", "w": 160, "h": 56, "layout": "row", "children": [text("{label}")], "props": {"label": "Save"}}),
            // The same layers and look under two names; a third one without a fill differs.
            json!({"id": "t1", "type": "frame", "component": "Tag", "radius": 8, "fill": "#eee", "layout": "row", "children": [text("{a}"), text("{b}")], "props": {"a": "x", "b": "y"}}),
            json!({"id": "c1", "type": "frame", "component": "Badge", "radius": 8, "fill": "#ddd", "layout": "row", "children": [text("{a}"), text("{b}")], "props": {"a": "x", "b": "y"}}),
            json!({"id": "o1", "type": "frame", "component": "Outline", "radius": 8, "layout": "row", "children": [text("{a}"), text("{b}")], "props": {"a": "x", "b": "y"}}),
        ];
        let screen = json!({"id": "s1", "type": "frame", "name": "Home", "w": 390, "h": 844, "fill": "$color.bg", "layout": "column", "children": [
            // A button next to a taller field; two buttons share their height.
            {"id": "r1", "type": "frame", "name": "Toolbar", "layout": "row", "children": [{"id": "i1", "of": "Search field"}, {"id": "i2", "of": "Button"}]},
            {"id": "r2", "type": "frame", "name": "Actions", "layout": "row", "children": [{"id": "i3", "of": "Button"}, {"id": "i4", "of": "Button"}]},
            // Three words in a 40 × 16 box, and a label wider than its 100 px row.
            {"id": "x1", "type": "text", "name": "Caption", "text": "Hello wonderful world", "w": 40, "h": 16},
            {"id": "r3", "type": "frame", "name": "Narrow", "w": 100, "layout": "row", "children": [{"id": "x2", "type": "text", "name": "Long", "text": "A much longer label than its box"}]},
            {"id": "x3", "type": "text", "name": "Fits", "text": "Hi", "w": "fill"},
        ]});
        let mut p = Project::new("demo", "Demo");
        p.pages = vec![device("p1", "mobile", "Mobile", (390.0, 844.0), [vec![screen], mains].concat())];
        p.styles.text.insert("body".into(), json!({"font": "$font.body", "size": 16}));
        let vars = [("color.bg", "#fff"), ("color.base", "#000"), ("color.alias", "$color.base"), ("font.body", "Inter"), ("space.unused", "8")];
        p.variables = vec![crate::store::Collection {
            name: "Tokens".into(),
            modes: vec!["default".into()],
            vars: vars.iter().map(|(k, v)| (k.to_string(), json!(v))).collect(),
        }];
        let (dir, store) = temp_store("longer-text");
        let report = audit(&store, &p);
        let section = |title: &str| report.split("\n\n").find(|s| s.starts_with(title)).unwrap_or_default().to_string();
        assert_eq!(section("Components set to a width"), "Components set to a width around a text as wide as its words (a longer text overflows: let the component hug its text with padding and minW, or give the text w fill and maxLines):\n- Button b1 (w 120)\n- Button Large b2 (w 160)", "{report}");
        let texts = section("Texts that do not fit");
        assert!(texts.contains("- Caption x1 ") && texts.contains("- Long x2 past Narrow r3 by "), "{report}");
        assert!(!texts.contains("x3") && !texts.contains("Save"), "{report}");
        assert_eq!(section("Controls of different heights"), "Controls of different heights in one row (one height per size: give them the same size variant):\n- Toolbar r1: Search field 48, Button 44", "{report}");
        assert!(section("Components drawn alike").ends_with(":\n- Badge, Tag"), "{report}");
        // A table is no tab, a selection no select.
        for name in ["Table cell", "Tablet", "Selection", "Research", "Fieldset", "Text link"] {
            assert!(!is_control(name), "{name}");
        }
        for name in ["Tabs", "Select", "IconButton/md", "Search field", "btn-primary", "CTA", "iconbutton", "submitbtn", "textfield", "Searchbar"] {
            assert!(is_control(name), "{name}");
        }
        for name in ["Checkboxes", "Switches", "Radio"] {
            assert_eq!(expected_states(name), ["off", "on", "disabled"], "{name}");
        }
        assert!(section("Variables nothing uses").ends_with(":\n- color.alias\n- space.unused"), "{report}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn audit_flags_free_layouts_raw_spacing_and_unused_components() {
        let text = |t: &str| json!({"type": "text", "text": t});
        let mut p = Project::new("demo", "Demo");
        let comps = vec![
            json!({"id": "b", "type": "frame", "component": "Button", "layout": "row", "padding": [6, 12], "children": [text("{label}")], "props": {"label": "Save"}}),
            // A row of buttons: the buttons have the states, not the row.
            json!({"id": "a", "type": "frame", "component": "Dialog buttons", "layout": "row", "gap": 8, "children": [{"id": "a1", "of": "Button"}, {"id": "a2", "of": "Button"}]}),
            // An illustration: shapes placed by x/y.
            json!({"id": "l", "type": "frame", "component": "Logo", "children": [
                {"id": "l1", "type": "rect", "x": 0, "y": 0, "w": 8, "h": 8}, {"id": "l2", "type": "ellipse", "x": 8, "y": 0, "w": 8, "h": 8}]}),
            json!({"id": "o", "type": "frame", "component": "Old card", "layout": "column", "children": [text("Old")]}),
        ];
        // Three screens alike, each with a badge whose texts are placed by x/y.
        let screen = |i: u32| json!({"id": format!("s{i}"), "type": "frame", "name": format!("Screen {i}"), "layout": "column", "gap": 13, "padding": [16, 1], "children": [
            {"id": format!("b{i}"), "type": "frame", "name": "Badge", "children": [{"type": "text", "text": "New", "x": 0, "y": 0}, {"type": "text", "text": "3", "x": 30, "y": 0}]},
            {"of": "Button"}, {"of": "Logo"}]});
        p.pages = vec![
            Page { kind: Some("components".into()), children: comps, ..Page::new("p0", "Components") },
            device("p1", "mobile", "Mobile", (390.0, 844.0), vec![json!({"id": "sec", "type": "section", "name": "1 · Home", "children": [screen(1), screen(2), screen(3)]})]),
        ];
        let (dir, store) = temp_store("free");
        let report = audit(&store, &p);
        assert!(report.contains("Containers placed by x/y instead of an auto-layout") && report.contains("- Badge b1\n- Badge b2"), "{report}");
        assert!(!report.contains("Logo l") && !report.contains("Screen 1"), "{report}");
        assert!(report.contains("Raw spacing off the spacing scale") && report.contains("13 (nearest 12) ×3") && !report.contains("1 (nearest"), "{report}");
        assert!(report.contains("Components nothing uses (use them, or delete them):\n- Dialog buttons a\n- Old card o\n"), "{report}");
        assert!(report.contains("Button\n  no state prop") && !report.contains("Dialog buttons\n"), "{report}");
        // With spacing variables, every raw gap or padding names the nearest one.
        p.variables = vec![Collection { name: "Spacing".into(), modes: vec![], vars: [("space.3".to_string(), json!(12)), ("space.4".to_string(), json!(16))].into_iter().collect() }];
        let report = audit(&store, &p);
        assert!(report.contains("instead of $space.* variables") && report.contains("13 ($space.3 = 12) ×3") && report.contains("16 ($space.4 = 16) ×3"), "{report}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn audit_asks_for_components_only_where_they_save_work() {
        let label = |t: &str| json!({"type": "text", "text": t});
        let text = |id: String, t: &str| json!({"id": id, "type": "text", "text": t});
        let card = |id: &str| json!({"id": id, "type": "frame", "name": "Card", "layout": "column", "children": [text(format!("{id}t"), "Title"), text(format!("{id}b"), "Body")]});
        let swatch = |id: &str| json!({"id": id, "type": "frame", "name": "Swatch", "layout": "row", "children": [{"id": format!("{id}r"), "type": "rect", "w": 8, "h": 8}, text(format!("{id}t"), "#fff")]});
        let actions = |id: &str| json!({"id": id, "type": "frame", "name": "Actions", "layout": "row", "children": [{"id": format!("{id}1"), "of": "Button"}, {"id": format!("{id}2"), "of": "Button"}]});
        let comps = vec![
            // A control with its states, used once: it stays a component.
            json!({"id": "b1", "type": "frame", "component": "Button", "variant": {"state": "default"}, "layout": "row", "children": [label("Go")]}),
            json!({"id": "b2", "type": "frame", "component": "Button", "variant": {"state": "hover"}, "layout": "row", "children": [label("Go")]}),
            // A part of one screen made a component: it is used once.
            json!({"id": "h1", "type": "frame", "component": "Home header", "layout": "row", "children": [label("Home")]}),
        ];
        // Cards on two screens, swatches and rows of instances three times on one screen.
        let home = json!({"id": "s1", "type": "frame", "name": "Home", "w": 390, "h": 844, "fill": "#fff", "layout": "column", "children": [
            {"id": "i1", "of": "Home header"}, card("c1"), card("c2"), swatch("w1"), swatch("w2"), swatch("w3"), actions("a1"), actions("a2"), actions("a3")]});
        let list = json!({"id": "s2", "type": "frame", "name": "List", "w": 390, "h": 844, "fill": "#fff", "layout": "column", "children": [card("c3"), actions("a4")]});
        let mut p = Project::new("demo", "Demo");
        p.pages = vec![
            Page { kind: Some("components".into()), children: comps, ..Page::new("p0", "Components") },
            device("p1", "mobile", "Mobile", (390.0, 844.0), vec![json!({"id": "sec", "type": "section", "name": "1 · Home", "children": [home, list]})]),
        ];
        let (dir, store) = temp_store("components-worth");
        let report = audit(&store, &p);
        let section = |title: &str| report.split("\n\n").find(|s| s.starts_with(title)).unwrap_or_default().to_string();
        assert_eq!(section("Structures repeated on several screens"), "Structures repeated on several screens (one component would draw them all; a row or grid that only arranges instances stays a frame):\n- 3× on 2 screens, e.g. c1 Card, c2 Card, c3 Card", "{report}");
        assert_eq!(section("Components used once"), "Components used once (a part of one screen: draw it in its screen unless another screen will use it):\n- Home header h1", "{report}");
        let _ = std::fs::remove_dir_all(dir);
    }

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
        let (dir, store) = temp_store("glyphs");
        let report = audit(&store, &p);
        assert!(report.contains("Symbols written as text"), "{report}");
        assert!(report.contains("✓ t1, × t2"), "{report}");
        for kept in ["t3", "t4", "t5"] {
            assert!(!report.contains(&format!(" {kept}")), "{kept}: {report}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn audit_flags_restyled_instances_and_raw_radii_and_shadows() {
        let mut p = Project::new("demo", "Demo");
        p.pages = vec![device("p1", "mobile", "Mobile", (390.0, 844.0), vec![json!({"id": "f1", "type": "frame", "name": "Home", "children": [
            {"id": "i1", "of": "Button", "fill": "$color.danger"},
            {"id": "i2", "of": "Card", "overrides": {"Action/Label": {"color": "$color.danger"}, "Title": "Hi"}},
            {"id": "i3", "of": "Button", "props": {"label": "Save"}, "variant": {"kind": "danger"}, "w": "fill"},
            {"id": "r1", "type": "rect", "radius": 12, "shadow": "0 4 12 0 #0002"},
            {"id": "r2", "type": "rect", "radius": "$radius.md", "shadow": "$shadow.md"},
            {"id": "r3", "type": "rect", "radius": "full"},
            {"id": "r4", "type": "rect", "radius": "50%"},
            {"id": "r5", "type": "rect", "radius": "0", "shadow": []},
            {"id": "r6", "type": "rect", "radius": "8 8 0 0"},
            {"id": "i4", "of": "Card", "shadow": null, "overrides": {"Icon": {"color": null}}},
            // A variant made of an instance set to a look.
            {"id": "m1", "type": "frame", "component": "Delete", "children": [{"id": "i5", "of": "Button", "fill": "$color.danger"}]},
            // Another photo is content, not a look.
            {"id": "i6", "of": "Card", "fill": {"type": "image", "src": "photo2.jpg"}},
            // Shadows written as objects: raw, and from a variable.
            {"id": "r7", "type": "rect", "shadow": {"x": 0, "y": 4, "blur": 12, "color": "#0002"}},
            {"id": "r8", "type": "rect", "shadow": [{"x": 0, "y": 4, "blur": 12, "color": "$color.shadow"}]},
        ]})])];
        let (dir, store) = temp_store("restyled");
        let report = audit(&store, &p);
        assert!(report.contains("Instances restyled instead of using a variant"), "{report}");
        assert!(report.contains("- Button i1 (fill)\n- Card i2 (Action/Label color)\n"), "{report}");
        assert!(!report.contains("i3"), "{report}");
        assert!(!report.contains("i4") && !report.contains("i5") && !report.contains("i6"), "{report}");
        assert!(report.contains("Raw radii instead of $radius.* variables (2 uses): "), "{report}");
        assert!(report.contains("12 ×1") && report.contains("8 8 0 0 ×1"), "{report}");
        assert!(report.contains("Raw shadows instead of $shadow.* variables (2 uses): "), "{report}");
        assert!(report.contains("0 4 12 0 #0002 ×1") && report.contains("\"blur\":12") && !report.contains("$color.shadow"), "{report}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn audit_flags_what_containers_cut_and_nested_corners() {
        let card = |id: &str| json!({"id": id, "type": "rect", "name": "Card", "w": 200, "h": 120, "fill": "#fff"});
        let screen = json!({"id": "s1", "type": "frame", "name": "Home", "w": 390, "h": 844, "fill": "#fff", "layout": "column", "padding": 16, "gap": 16, "children": [
            // A carousel stopping at the screen's padding: its row clips.
            // c8 is off the screen, which cuts it anyway.
            {"id": "row", "type": "frame", "name": "Carousel", "w": "fill", "layout": "row", "gap": 12, "children": [card("c1"), card("c2"), card("c8")]},
            // The same carousel running to the screen's edge, cut by the screen only.
            {"id": "row2", "type": "frame", "name": "Free", "w": "fill", "layout": "row", "gap": 12, "clip": false, "children": [card("c3"), card("c4")]},
            // A list without room for its card's shadow (blur 24, y 8): 24 px past each side, 32 below.
            {"id": "list", "type": "frame", "name": "List", "layout": "column", "children": [
                {"id": "c5", "type": "rect", "name": "Raised", "w": 100, "h": 50, "fill": "#fff", "shadow": "0 8 24 0 #0002"}]},
            // 8 px between the corners: an inner radius of 16 should be 16 - 8 = 8.
            {"id": "panel", "type": "frame", "name": "Panel", "layout": "column", "padding": 8, "radius": 16, "fill": "#eee", "children": [
                {"id": "c6", "type": "rect", "name": "Photo", "w": 100, "h": 60, "radius": 16, "fill": "#ccc"}]},
            {"id": "panel2", "type": "frame", "name": "Panel", "layout": "column", "padding": 8, "radius": 16, "fill": "#eee", "children": [
                {"id": "c7", "type": "rect", "name": "Photo", "w": 100, "h": 60, "radius": 8, "fill": "#ccc"},
                // A pill keeps its shape.
                {"id": "c9", "type": "rect", "name": "Chip", "w": 80, "h": 40, "radius": "full", "fill": "#ccc"}]},
            // Flush against the sides, 8 px from the top: its corners are not concentric anyway.
            {"id": "panel3", "type": "frame", "name": "Panel", "layout": "column", "padding": [8, 0], "radius": 16, "fill": "#eee", "children": [
                {"id": "c15", "type": "rect", "name": "Photo", "w": 100, "h": 60, "radius": 16, "fill": "#ccc"}]},
            // A sheet cutting its list on purpose (it scrolls).
            {"id": "sheet", "type": "frame", "name": "Sheet", "h": 60, "layout": "column", "children": [card("c10"), card("c11")]},
        ]});
        let mut p = Project::new("demo", "Demo");
        // An unfilled row lining screens up, as in Figma files: the screen inside it is the one
        // that cuts its free carousel.
        let lined_up = json!({"id": "w1", "type": "frame", "name": "Flow", "layout": "row", "children": [
            {"id": "s2", "type": "frame", "name": "Home 2", "w": 390, "h": 844, "fill": "#fff", "layout": "column", "padding": 16, "children": [
                {"id": "row3", "type": "frame", "name": "Free", "w": "fill", "layout": "row", "gap": 12, "clip": false, "children": [card("c12"), card("c13")]}]},
            {"id": "s3", "type": "frame", "name": "Settings", "w": 390, "h": 844, "fill": "#fff", "children": [card("c14")]}]});
        p.pages = vec![device("p1", "mobile", "Mobile", (390.0, 844.0), vec![screen, lined_up])];
        let (dir, store) = temp_store("cut");
        let report = audit(&store, &p);
        // c2 runs from 16 + 200 + 12 = 228 to 428; the screen shows it to 390, the row to 374.
        assert!(report.contains("- Card c2 by Carousel row, 16 px"), "{report}");
        assert!(report.contains("- Raised c5 by List list, 32 px"), "{report}");
        assert!(report.contains("- Photo c6 radius 16 in Panel panel radius 16, 8 px in: use 8"), "{report}");
        for kept in ["c1", "c3", "c4", "c7", "c8", "c9", "c10", "c11", "c12", "c13", "c15"] {
            assert!(!report.contains(&format!(" {kept} ")), "{kept}: {report}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn edits_move_apart_the_layers_they_make_overlap() {
        let section = |id: &str, y: f64, screen: &str| {
            json!({"id": id, "type": "section", "name": id, "x": 0, "y": y, "layout": "row", "padding": 0, "children": [
                {"id": screen, "type": "frame", "name": screen, "w": 1440, "h": 900}]})
        };
        let frame = |id: &str, x: f64| json!({"id": id, "type": "frame", "name": id, "x": x, "y": 0, "w": 300, "h": 200});
        let set = |id: &str, x: f64| {
            json!({"id": format!("set{id}"), "type": "frame", "name": id, "set": id, "x": x, "y": 0, "children": [
                {"id": id, "type": "frame", "name": id, "component": id, "w": 300, "h": 200}]})
        };
        let mut p = Project::new("demo", "Demo");
        p.pages = vec![
            device("p1", "desktop", "Desktop", (1440.0, 900.0), vec![
                section("Mockups", 0.0, "s1"),
                section("Views", 1060.0, "s2"),
                section("Annotate", 2120.0, "s3"),
                // Over the first scenario on purpose before the edit: it stays there.
                json!({"id": "note", "type": "frame", "name": "Note", "x": 1000, "y": 100, "w": 200, "h": 100}),
                // Placed with a string: moved with the rest all the same.
                json!({"id": "far", "type": "frame", "name": "Far", "x": 0, "y": "3500", "w": 100, "h": 100}),
            ]),
            // B touches A (no gap), D is 120 px beside B.
            device("p2", "tablet", "Tablet", (300.0, 200.0), vec![frame("A", 0.0), frame("B", 300.0), frame("C", 0.0), frame("D", 720.0)]),
            Page { kind: Some("components".into()), children: vec![set("Card", 0.0), set("Chip", 420.0)], ..Page::new("p3", "Components") },
        ];
        // A a little lower than B: B is still the one beside it, so B moves right.
        p.pages[1].children[0]["y"] = json!(40);
        p.pages[1].children[2]["y"] = json!(320);
        let (dir, store) = temp_store("apart");
        let before = p.clone();
        // A screen 300 px taller, another 200 px wider, a component too, and a new screen dropped
        // on another.
        p.find_mut("s1").unwrap()["h"] = json!(1200);
        p.find_mut("A").unwrap()["w"] = json!(500);
        p.find_mut("Card").unwrap()["w"] = json!(500);
        p.pages[0].children.push(json!({"id": "new", "type": "frame", "name": "New", "x": 1000, "y": 2120, "w": 1440, "h": 900}));
        // A new title over the top of the first scenario goes up out of it, alone.
        p.pages[0].children.push(json!({"id": "title", "type": "text", "name": "Title", "x": 0, "y": -40, "w": 300, "h": 48, "text": "Flows"}));
        let moved = keep_apart(&store, &before, &mut p);
        let at = |id: &str| (p.find(id).unwrap()["x"].as_f64().unwrap(), p.find(id).unwrap()["y"].as_f64().unwrap());
        // Each keeps the gap it had: 160 below the scenarios, none between the sets that touched,
        // 120 to the next one; the new screen goes 160 px to the right of the one it covered, the
        // shortest way.
        assert_eq!(
            [at("Mockups"), at("Views"), at("Annotate"), at("note"), at("far"), at("new"), at("title")],
            [(0.0, 0.0), (0.0, 1360.0), (0.0, 2420.0), (1000.0, 100.0), (0.0, 3800.0), (1600.0, 2420.0), (0.0, -208.0)]
        );
        assert_eq!([at("A"), at("B"), at("C"), at("D")], [(0.0, 40.0), (500.0, 0.0), (0.0, 320.0), (920.0, 0.0)]);
        assert_eq!(moved, [
            "moved Views, Annotate, Far, New, Title on page Desktop so they no longer overlap",
            "moved B, D on page Tablet so they no longer overlap",
            "arranged page Components again so its sets no longer overlap",
        ]);
        // The Components page in its own order: sets side by side, none over another.
        let sets = top_boxes(&render::ctx(&store, &p), &p, 2);
        assert!(sets[0].1[2] < sets[1].1[0], "{sets:?}");
        // Nothing overlapping: nothing moves.
        let again = p.clone();
        assert!(keep_apart(&store, &again, &mut p).is_empty());
        let _ = std::fs::remove_dir_all(dir);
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

    /// A store in a fresh temporary folder, its fonts loaded (`render::sizes` lays text out).
    fn temp_store(name: &str) -> (std::path::PathBuf, Store) {
        let dir = std::env::temp_dir().join(format!("botgma-rules-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        crate::text::init(&store.font_dirs());
        (dir, store)
    }

    fn device(id: &str, kind: &str, name: &str, size: (f32, f32), children: Vec<Value>) -> Page {
        Page { kind: Some(kind.into()), device: Some(size), children, ..Page::new(id, name) }
    }

    /// Component name → group on the Components page ("Shared" outside the sections), and
    /// the id of each set.
    fn groups(p: &Project) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
        let page = &p.pages[components_page(p).unwrap()];
        let (mut group, mut ids) = (BTreeMap::new(), BTreeMap::new());
        let mut note = |v: &Value, g: &str| {
            if let Some(c) = component_of(v) {
                group.insert(c.to_string(), g.to_string());
                ids.insert(c.to_string(), v["id"].as_str().unwrap_or("").to_string());
            }
        };
        for c in &page.children {
            match media_section(c) {
                Some(m) => c["children"].as_array().unwrap().iter().for_each(|k| note(k, m)),
                None => note(c, "Shared"),
            }
        }
        (group, ids)
    }

    #[test]
    fn components_go_to_the_group_of_the_media_that_use_them() {
        // Every component was drawn on the Mobile page, so a Figma import puts them all in the
        // Mobile section, whatever uses them.
        let set = |id: &str, name: &str, kids: Value| json!({"id": id, "type": "frame", "name": name, "set": name, "children": kids});
        let main = |id: &str, name: &str, kids: Value| json!({"id": id, "type": "frame", "name": name, "component": name, "w": 100, "h": 40, "children": kids});
        let inst = |name: &str| json!({"name": name, "of": name});
        let mut p = Project::new("demo", "Demo");
        p.pages = vec![
            Page { kind: Some("components".into()), ..Page::new("p0", "Components") },
            device("p1", "mobile", "Mobile", (390.0, 844.0), vec![json!({"id": "m1", "type": "frame", "name": "Home", "children": [
                inst("Button"), inst("Card"), inst("Tab bar"), inst("FAB"), inst("Logo"), inst("Status bar"),
            ]})]),
            device("p2", "tablet", "Tablet", (768.0, 1024.0), vec![json!({"id": "t1", "type": "frame", "name": "Home", "children": [
                inst("Button"), inst("Tab bar"), inst("FAB"), inst("Split view"),
                {"name": "Tab", "of": "Tab", "props": {"glyph": "Glyph"}},
            ]})]),
            device("p3", "desktop", "Desktop", (1440.0, 900.0), vec![json!({"id": "d1", "type": "frame", "name": "Home", "children": [
                inst("Button"), inst("Card"), inst("Sidebar"), inst("Logo"),
            ]})]),
        ];
        p.pages[0].children = vec![json!({"id": "sd", "type": "section", "name": "Desktop", "children": [
            set("s11", "Logo", json!([main("c11", "Logo", json!([]))])),
        ]}), json!({"id": "sm", "type": "section", "name": "Mobile", "children": [
            set("s1", "Button", json!([main("c1", "Button", json!([]))])),
            set("s2", "Card", json!([main("c2", "Card", json!([inst("Badge")]))])),
            set("s3", "Badge", json!([main("c3", "Badge", json!([]))])),
            set("s4", "Tab bar", json!([main("c4", "Tab bar", json!([]))])),
            set("s5", "FAB", json!([main("c5", "FAB", json!([]))])),
            set("s6", "Sidebar", json!([main("c6", "Sidebar", json!([inst("FAB"),
                {"name": "Nav item", "of": "c7", "props": {"Icon": "Nav icon/Home", "Label": "Status tag"}}]))])),
            set("s7", "Nav item", json!([main("c7", "Nav item", json!([{"name": "Icon", "of": "{Icon}"}, {"name": "Label", "text": "{Label}"}]))])),
            set("s8", "Nav icon/Home", json!([main("c8", "Nav icon/Home", json!([]))])),
            set("s9", "Status tag", json!([main("c9", "Status tag", json!([]))])),
            set("s10", "Split view", json!([main("c10", "Split view", json!([]))])),
            // Tab passes its swap prop on to the Slot inside it.
            set("s12", "Tab", json!([main("c12", "Tab", json!([{"name": "Slot", "of": "Slot", "props": {"Icon": "{glyph}"}}]))])),
            set("s15", "Slot", json!([main("c15", "Slot", json!([{"name": "Icon", "of": "{Icon}"}]))])),
            set("s13", "Glyph", json!([main("c13", "Glyph", json!([]))])),
            set("s14", "Status bar", json!([main("c14", "Status bar", json!([]))])),
        ]})];
        p.next_id = 100;
        let (_, ids_before) = groups(&p);
        let (dir, store) = temp_store("classify");
        let changes = reorganize(&store, &mut p, false);
        // All but Status bar leave Mobile, and Logo leaves Desktop.
        assert!(changes.iter().any(|c| c.contains("moved 14 component sets")), "{changes:?}");
        let desktop: Vec<&Value> = p.pages[0].children.iter().filter(|c| c["name"] == "Desktop").collect();
        assert_eq!(desktop.len(), 1);
        assert_eq!(desktop[0]["id"], "sd", "the emptied Desktop section receives Sidebar: it stays");
        let (group, ids) = groups(&p);
        let expected: BTreeMap<String, String> = [
            // On Mobile and Desktop screens.
            ("Button", "Shared"), ("Card", "Shared"), ("Logo", "Shared"),
            // Only inside Card, which is shared.
            ("Badge", "Shared"),
            // Used nowhere (a text prop of the same value is not a use).
            ("Status tag", "Shared"),
            // Mobile and Tablet screens: two media.
            ("Tab bar", "Shared"),
            // Mobile and Tablet screens, and on Desktop inside Sidebar.
            ("FAB", "Shared"),
            // Mobile screens only.
            ("Status bar", "Mobile"),
            // Desktop screens, or only inside Sidebar (by id, and as an instance-swap value).
            ("Sidebar", "Desktop"), ("Nav item", "Desktop"), ("Nav icon/Home", "Desktop"),
            ("Split view", "Tablet"), ("Tab", "Tablet"), ("Slot", "Tablet"), ("Glyph", "Tablet"),
        ]
        .into_iter()
        .map(|(c, g)| (c.to_string(), g.to_string()))
        .collect();
        assert_eq!(group, expected);
        assert_eq!(ids, ids_before, "every set is kept, with its id");
        // In order again: nothing moves.
        let before = p.pages[0].children.clone();
        assert_eq!(classify_components(&mut p), 0);
        assert_eq!(p.pages[0].children, before);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_media_section_left_empty_goes() {
        let mut p = Project::new("demo", "Demo");
        let screen = |id: &str| vec![json!({"id": id, "type": "frame", "name": "Home", "children": [{"name": "Button", "of": "Button"}]})];
        p.pages = vec![
            Page { kind: Some("components".into()), ..Page::new("p0", "Components") },
            device("p1", "mobile", "Mobile", (390.0, 844.0), screen("m1")),
            device("p3", "desktop", "Desktop", (1440.0, 900.0), screen("d1")),
        ];
        p.pages[0].children = vec![json!({"id": "st", "type": "section", "name": "Tablet", "children": [
            {"id": "b1", "type": "frame", "name": "Button", "component": "Button"},
        ]})];
        assert_eq!(classify_components(&mut p), 1);
        assert_eq!(p.pages[0].children.len(), 1);
        assert_eq!(p.pages[0].children[0]["id"], "b1", "Button is shared, the empty Tablet section is gone");

        // Two Tablet sections, one emptied: the other one stays with its layers. A section of
        // the user's that only holds Button variants stays a section, where it is.
        p.pages[0].children = vec![
            json!({"id": "st1", "type": "section", "name": "Tablet", "children": [{"id": "b1", "type": "frame", "name": "Button", "component": "Button"}]}),
            json!({"id": "st2", "type": "section", "name": "Tablet", "children": [{"id": "n1", "type": "text", "name": "Note", "text": "Tablet only"}]}),
            json!({"id": "sb", "type": "section", "name": "Buttons", "children": [{"id": "b2", "type": "frame", "name": "Button", "component": "Button", "variant": {"Size": "lg"}}]}),
        ];
        assert_eq!(classify_components(&mut p), 1);
        let ids: Vec<&str> = p.pages[0].children.iter().filter_map(|c| c["id"].as_str()).collect();
        assert_eq!(ids, ["st2", "sb", "b1"]);
    }

    #[test]
    fn arranged_sections_hold_their_sets_and_shared_sets_fill_rows() {
        let mut p = Project::new("demo", "Demo");
        p.pages = vec![Page { kind: Some("components".into()), ..Page::new("p0", "Components") }];
        // Two variants side by side, 1200 wide each: a set of 40 + 1200 + 40 + 1200 + 40.
        let wide = json!({"id": "wide", "type": "frame", "name": "Wide card", "set": "Wide card", "children": [
            {"id": "w1", "type": "frame", "name": "a", "component": "Wide card", "variant": {"Size": "a"}, "w": 1200, "h": 300},
            {"id": "w2", "type": "frame", "name": "b", "component": "Wide card", "variant": {"Size": "b"}, "w": 1200, "h": 300},
        ]});
        p.pages[0].children = vec![json!({"id": "sm", "type": "section", "name": "Mobile", "children": [wide]})];
        // Twelve shared components of 400 × 100: sets of 480 × 180.
        for i in 0..12 {
            p.pages[0].children.push(json!({"id": format!("c{i}"), "type": "frame", "name": format!("Shared {i}"), "component": format!("Shared {i}"), "w": 400, "h": 100}));
        }
        p.next_id = 100;
        let (dir, store) = temp_store("arrange");
        assert_eq!(arrange_components(&store, &mut p, 0), 13);
        let page = &p.pages[0].children;
        let section = page.iter().find(|c| c["type"] == "section").unwrap();
        assert_eq!(section["w"], 2520.0 + 2.0 * SECTION_PADDING, "the section is as wide as its widest set");
        let sizes = render::sizes(&store, &p, &["wide".to_string()]);
        assert_eq!(sizes["wide"].0, 2520.0);
        // 480 + 120 + 480 + 120 + 480 + 120 + 480 = 2280: four sets per row of 2400, three rows.
        let shared: Vec<(f64, f64)> = page.iter().filter(|c| c.get("set").is_some()).map(|c| (c["x"].as_f64().unwrap(), c["y"].as_f64().unwrap())).collect();
        assert_eq!(shared.len(), 12);
        let xs: BTreeSet<i64> = shared.iter().map(|s| s.0 as i64).collect();
        let ys: BTreeSet<i64> = shared.iter().map(|s| s.1 as i64).collect();
        assert_eq!(xs, [0, 600, 1200, 1800].into());
        assert_eq!(ys, [0, 300, 600].into());
        assert_eq!(section["x"], 2280.0 + GROUP_GAP, "the section starts right of the shared sets");
        let _ = std::fs::remove_dir_all(dir);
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
        assert_eq!(comps[0]["children"][0]["w"], 120, "the main keeps its width");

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
