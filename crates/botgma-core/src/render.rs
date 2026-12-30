//! High-level rendering: page/node -> SVG, SVG -> PNG, outlines with computed geometry.

use crate::layout::{self, Ctx, Laid, N};
use crate::model::Dim;
use crate::store::{Project, Store};
use crate::svg::{self, Emitter, Mode};
use crate::text;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fmt::Write;

pub const CANVAS_BG: &str = "#e8e9ea";

pub struct Rendered {
    pub svg: String,
    /// x, y, w, h in page coordinates.
    pub bounds: (f32, f32, f32, f32),
    pub warnings: Vec<String>,
}

pub fn ctx(store: &Store, p: &Project) -> Ctx {
    let mut ctx = Ctx::new(p, store.project_assets(&p.id));
    ctx.image_cache = Some(image_cache(store, &p.id));
    ctx
}

/// Where resized copies of maquette `project`'s images are kept on this machine (not in the
/// mockups folder), a folder per maquette: "a" + "b-c.png" and "a-b" + "c.png" never share a
/// name.
pub fn image_cache(store: &Store, project: &str) -> std::path::PathBuf {
    store.root.join("thumbs").join("images").join(project)
}

fn finish_warnings(ctx: &Ctx) -> Vec<String> {
    let mut w = ctx.warnings.borrow().clone();
    for f in text::take_missing() {
        w.push(format!(
            "font '{f}' is not installed (fallback used) — install it with fonts action=add"
        ));
    }
    w
}

/// Render a whole page. `pad` adds canvas space around the content.
pub fn page(
    store: &Store,
    p: &Project,
    page_idx: usize,
    mode: Mode,
    pad: f32,
    with_bg: bool,
) -> Rendered {
    // Those a layout before this one asked for (the export to code reports none).
    text::take_missing();
    let ctx = ctx(store, p);
    let generated = layout::generated_nodes(p, page_idx);
    let nodes = generated.as_deref().unwrap_or(&p.pages[page_idx].children);
    let root = layout::page_root_from(p, page_idx, &ctx, nodes);
    let laid = layout::layout_page(&root, &ctx);
    let mut e = Emitter::new(&ctx, mode);
    e.emit(&laid, &laid, 0.0, 0.0);
    let (x, y, w, h) = layout::page_bounds(&laid);
    let vb = (
        x - pad,
        y - pad,
        w.max(1.0) + pad * 2.0,
        h.max(1.0) + pad * 2.0,
    );
    let bg = with_bg.then(|| {
        p.pages[page_idx]
            .background
            .clone()
            .unwrap_or_else(|| CANVAS_BG.to_string())
    });
    let svg = svg::document(&e, vb, 1.0, bg.as_deref());
    Rendered { svg, bounds: vb, warnings: finish_warnings(&ctx) }
}

/// A top-level layer of a page as a self-contained SVG group: its own clips, gradients and
/// filters (ids prefixed from the layer id), so the viewer can replace only the layers that
/// changed. `svg` is `<g data-part="id">…</g>`.
pub struct Part {
    pub id: String,
    pub svg: String,
}

impl Part {
    /// A fingerprint of the drawing: equal when nothing visible changed.
    pub fn hash(&self) -> String {
        format!("{:016x}", crate::store::fnv1a(self.svg.as_bytes()))
    }
}

/// The part of top-level layer `c` of page `root`, moved by `(dx, dy)`.
fn part(ctx: &Ctx, c: &Laid, root: &Laid, (dx, dy): (f32, f32)) -> Part {
    let prefix = format!("p{:x}_", crate::store::fnv1a(c.n.id.as_bytes()));
    let mut e = Emitter::new(ctx, Mode::Web).with_prefix(prefix).with_text_bars();
    e.emit(c, root, 0.0, 0.0);
    // Group positions are relative to their parent: the shift is one group transform.
    let shift = if (dx, dy) == (0.0, 0.0) { String::new() } else { format!(" transform=\"translate({dx} {dy})\"") };
    let svg = format!("<g data-part=\"{}\"{shift}><defs>{}</defs>{}</g>", svg::esc(&c.n.id), e.defs, e.out);
    Part { id: c.n.id.clone(), svg }
}

/// The app's view of a page, from a single layout pass.
pub struct PageParts {
    pub bounds: (f32, f32, f32, f32),
    /// Viewer titles (see `frames_of`).
    pub frames: Vec<Value>,
    pub parts: Vec<Part>,
    /// The pages shown and how far each one moved (`(page id, (dx, dy))`): one page, unmoved,
    /// except in the Library (see `library_parts`).
    pub offsets: Vec<(String, (f32, f32))>,
}

/// A page split into parts (see [`Part`]), with its bounds and viewer titles.
pub fn page_parts(store: &Store, p: &Project, page_idx: usize) -> PageParts {
    let ctx = ctx(store, p);
    let (nodes, root) = page_tree(&ctx, p, page_idx);
    let laid = layout::layout_page(&root, &ctx);
    let frames = frames_of(&laid, &nodes, &p.pages[page_idx]);
    let parts = laid.children.iter().map(|c| part(&ctx, c, &laid, (0.0, 0.0))).collect();
    // The viewer shows no warnings: fonts found missing here must not be reported later by
    // another render.
    text::take_missing();
    let (x, y, w, h) = layout::page_bounds(&laid);
    PageParts { bounds: (x, y, w.max(1.0), h.max(1.0)), frames, parts, offsets: vec![(p.pages[page_idx].id.clone(), (0.0, 0.0))] }
}

/// A layer's id and its box: x, y, w, h in page coordinates.
pub type Placed = (String, Bounds);

/// x, y, w, h in page coordinates.
pub type Bounds = (f32, f32, f32, f32);

/// Boxes of the layers `ids` of a page, from one layout pass.
pub fn boxes(ctx: &Ctx, p: &Project, page_idx: usize, ids: &[&str]) -> Vec<Placed> {
    let (_, root) = page_tree(ctx, p, page_idx);
    let laid = layout::layout_page(&root, ctx);
    text::take_missing();
    let mut found: HashMap<&str, Option<Bounds>> = ids.iter().map(|id| (*id, None)).collect();
    place_all(&laid, 0.0, 0.0, &mut found);
    ids.iter().filter_map(|id| Some((id.to_string(), (*found.get(id)?)?))).collect()
}

/// Fills the boxes of the ids in `found` in one walk of the laid-out tree, the first layer of an
/// id in tree order winning (as with [`find_with_parent`]).
fn place_all(l: &Laid, px: f32, py: f32, found: &mut HashMap<&str, Option<Bounds>>) {
    let (x, y) = (px + l.x, py + l.y);
    if let Some(b @ None) = found.get_mut(l.n.id.as_str()) {
        *b = Some((x, y, l.w, l.h));
    }
    for c in l.children.iter() {
        place_all(c, x, y, found);
    }
}

/// A page's layers (its own, or the generated ones) and the tree to lay out.
fn page_tree<'a>(ctx: &Ctx, p: &'a Project, page_idx: usize) -> (std::borrow::Cow<'a, [Value]>, N) {
    let nodes = match layout::generated_nodes(p, page_idx) {
        Some(generated) => std::borrow::Cow::Owned(generated),
        None => std::borrow::Cow::Borrowed(p.pages[page_idx].children.as_slice()),
    };
    let root = layout::page_root_from(p, page_idx, ctx, &nodes);
    (nodes, root)
}

/// The pages the app shows together in its Library view, by kind.
pub const LIBRARY: [&str; 2] = ["design-system", "components"];

/// Space between the pages of the Library, in canvas units.
const LIBRARY_GAP: f32 = 240.0;

/// The app's Library view: the Design system (as a bento, see `docs::library_design_system`) and
/// the Components on one row, tops aligned, each titled with its page's name; a page the maquette
/// lacks is left out. The Components page keeps its place, so that its layers, annotations and
/// `show` bounds need no change; `offsets` says how far the others moved.
pub fn library_parts(store: &Store, p: &Project) -> PageParts {
    let ctx = ctx(store, p);
    let is_bento = |i: usize| p.pages[i].kind.as_deref() == Some("design-system");
    let trees: Vec<(usize, std::borrow::Cow<[Value]>, N)> = LIBRARY
        .iter()
        .filter_map(|kind| p.pages.iter().position(|pg| pg.kind.as_deref() == Some(kind)))
        .map(|i| {
            let (nodes, root) = if is_bento(i) {
                let nodes = crate::docs::library_design_system(p);
                let root = layout::page_root_from(p, i, &ctx, &nodes);
                (std::borrow::Cow::Owned(nodes), root)
            } else {
                page_tree(&ctx, p, i)
            };
            (i, nodes, root)
        })
        .collect();
    let pages: Vec<(usize, Laid, Vec<Value>)> = trees
        .iter()
        .map(|(i, nodes, root)| {
            let laid = layout::layout_page(root, &ctx);
            // The bento's tiles carry their own titles: no canvas title for its frames.
            let frames = if is_bento(*i) { vec![] } else { frames_of(&laid, nodes, &p.pages[*i]) };
            (*i, laid, frames)
        })
        .collect();
    let components = crate::rules::components_page(p);
    // The others end one gap before the Components, at their top, laid from right to left.
    let (mut right, top) = pages.iter().find(|(i, ..)| Some(*i) == components).map_or((0.0, 0.0), |(_, laid, _)| {
        let (x, y, _, _) = layout::page_bounds(laid);
        (x - LIBRARY_GAP, y)
    });
    let mut moved: Vec<(f32, f32)> = vec![(0.0, 0.0); pages.len()];
    for (k, (i, laid, _)) in pages.iter().enumerate().rev() {
        if Some(*i) != components {
            let (bx, by, bw, _) = layout::page_bounds(laid);
            moved[k] = (right - bw - bx, top - by);
            right -= bw + LIBRARY_GAP;
        }
    }
    let (mut parts, mut frames, mut offsets) = (vec![], vec![], vec![]);
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for ((i, laid, page_frames), offset) in pages.iter().zip(moved) {
        let (bx, by, bw, bh) = layout::page_bounds(laid);
        let (dx, dy) = offset;
        parts.extend(laid.children.iter().map(|c| part(&ctx, c, laid, offset)));
        // The page's title, then its own (moved).
        let name = p.pages[*i].name.clone();
        frames.push(json!({"id": p.pages[*i].id, "kind": "section", "name": name, "x": bx + dx, "y": by + dy, "w": bw, "h": bh}));
        frames.extend(page_frames.iter().cloned().map(|mut f| {
            for (key, d) in [("x", dx), ("y", dy)] {
                if let Some(v) = f.get(key).and_then(Value::as_f64) {
                    f[key] = json!(v as f32 + d);
                }
            }
            f
        }));
        (x0, y0, x1, y1) = (x0.min(bx + dx), y0.min(by + dy), x1.max(bx + dx + bw), y1.max(by + dy + bh));
        offsets.push((p.pages[*i].id.clone(), offset));
    }
    text::take_missing();
    let bounds = if pages.is_empty() { (0.0, 0.0, 1.0, 1.0) } else { (x0, y0, (x1 - x0).max(1.0), (y1 - y0).max(1.0)) };
    PageParts { bounds, frames, parts, offsets }
}

/// Render one node (and its subtree), cropped to its box.
pub fn node(
    store: &Store,
    p: &Project,
    node_id: &str,
    mode: Mode,
    background: Option<&str>,
) -> Result<Rendered, String> {
    // Those a layout before this one asked for (the export to code reports none).
    text::take_missing();
    node_in(&ctx(store, p), p, node_id, mode, background)
}

/// [`node`] with the context of maquette `p`, for several renders of one maquette (its
/// warnings add up).
pub fn node_in(
    ctx: &Ctx,
    p: &Project,
    node_id: &str,
    mode: Mode,
    background: Option<&str>,
) -> Result<Rendered, String> {
    let page_idx = page_holding(p, node_id).ok_or_else(|| format!("node '{node_id}' not found"))?;
    let root = tree_for(p, page_idx, ctx, node_id);
    emit_node(ctx, &layout::layout_page(&root, ctx), node_id, mode, background)
}

/// The tree [`node_in`] lays out to draw layer `node_id` of page `page_idx` (see [`root_for`]).
fn tree_for(p: &Project, page_idx: usize, ctx: &Ctx, node_id: &str) -> N {
    let (root, alone) = root_for(p, page_idx, ctx, node_id);
    // A backdrop blur shows what is below the layer, other top-level layers included.
    if alone && has_backdrop(&root) { layout::page_root(p, page_idx, ctx) } else { root }
}

/// The top-level layers of a maquette's pages (not the generated ones), each built on first use
/// (see [`Layouts`]).
pub(crate) struct Trees<'p> {
    p: &'p Project,
    trees: HashMap<(usize, &'p str), std::cell::OnceCell<N>>,
}

impl<'p> Trees<'p> {
    pub(crate) fn new(p: &'p Project) -> Trees<'p> {
        let tops = p.pages.iter().enumerate().filter(|(_, pg)| !pg.generated()).flat_map(|(i, pg)| {
            pg.children.iter().filter_map(move |c| Some(((i, c.get("id")?.as_str()?), std::cell::OnceCell::new())))
        });
        Trees { p, trees: tops.collect() }
    }
}

/// Several layers of one maquette drawn as [`node_in`] draws each, with the tree holding each
/// top-level layer laid out once: the code export draws every vector of a screen this way.
pub(crate) struct Layouts<'t> {
    trees: &'t Trees<'t>,
    laid: HashMap<(usize, &'t str), std::cell::OnceCell<Laid<'t>>>,
}

impl<'t> Layouts<'t> {
    pub(crate) fn new(trees: &'t Trees<'t>) -> Layouts<'t> {
        Layouts { trees, laid: trees.trees.keys().map(|k| (*k, std::cell::OnceCell::new())).collect() }
    }

    /// [`node_in`] of layer `node_id`, with the same `ctx` at every call.
    pub(crate) fn node(&self, ctx: &Ctx, node_id: &str, mode: Mode, background: Option<&str>) -> Result<Rendered, String> {
        let p = self.trees.p;
        let page_idx = page_holding(p, node_id).ok_or_else(|| format!("node '{node_id}' not found"))?;
        // What `root_for` lays out depends only on the top-level layer holding the node.
        let root_id = node_id.split('/').next().unwrap_or(node_id);
        let top = p.pages[page_idx].children.iter().find(|c| crate::store::find_in(std::slice::from_ref(c), root_id).is_some());
        let key = top.and_then(|c| c.get("id")?.as_str()).map(|id| (page_idx, id));
        let cached = key.and_then(|k| Some((self.trees.trees.get(&k)?, self.laid.get(&k)?)));
        let Some((tree, laid)) = cached else { return node_in(ctx, p, node_id, mode, background) };
        let laid = laid.get_or_init(|| layout::layout_page(tree.get_or_init(|| tree_for(p, page_idx, ctx, node_id)), ctx));
        emit_node(ctx, laid, node_id, mode, background)
    }
}

/// Layer `node_id` drawn from the laid out tree holding it.
fn emit_node(ctx: &Ctx, laid: &Laid, node_id: &str, mode: Mode, background: Option<&str>) -> Result<Rendered, String> {
    let (target, ax, ay, px, py) = find_with_parent(laid, node_id, 0.0, 0.0).ok_or_else(|| {
        format!("node '{node_id}' is not rendered (hidden or inside a hidden parent?)")
    })?;
    let mut e = Emitter::new(ctx, mode);
    e.emit(target, laid, px, py);
    // The node is emitted relative to its parent: place it at the parent's absolute position.
    e.out = format!("<g transform=\"translate({px} {py})\">{}</g>", e.out);
    let vb = (ax, ay, target.w.max(1.0), target.h.max(1.0));
    let svg = svg::document(&e, vb, 1.0, background);
    Ok(Rendered {
        svg,
        bounds: vb,
        warnings: finish_warnings(ctx),
    })
}

/// Tree to lay out to find a node, and whether it holds only the top-level layer holding the
/// node: alone when that layer's box does not depend on the rest of the page, else the whole
/// page. On a page of many screens, a render, an outline or the bounds of one layer then lays
/// out one screen, not all of them.
fn root_for(p: &Project, page_idx: usize, ctx: &Ctx, node_id: &str) -> (N, bool) {
    let root_id = node_id.split('/').next().unwrap_or(node_id);
    let top = p.pages[page_idx]
        .children
        .iter()
        .find(|c| crate::store::find_in(std::slice::from_ref(c), root_id).is_some());
    if let Some(top) = top {
        let root = layout::page_root_from(p, page_idx, ctx, std::slice::from_ref(top));
        // Decided on the built layer: an instance takes its size and position from its main
        // component when it sets none.
        if root.children.first().is_some_and(placed_alone) {
            return (root, true);
        }
    }
    match layout::generated_nodes_holding(p, page_idx, root_id) {
        Some(nodes) => (layout::page_root_from(p, page_idx, ctx, &nodes), false),
        None => (layout::page_root(p, page_idx, ctx), false),
    }
}

/// Whether a top-level layer gets the same box laid out alone. The page hugs its layers: a
/// layer anchored to its right or bottom edge or its center, or sized as a share of it,
/// depends on the others.
fn placed_alone(n: &N) -> bool {
    let plain_pos = |k: &str| n.p.get(k).is_none_or(Value::is_number);
    let plain_size = |d: Dim| matches!(d, Dim::Fixed(_) | Dim::Hug);
    plain_pos("x")
        && plain_pos("y")
        && !n.p.contains_key("right")
        && !n.p.contains_key("bottom")
        && plain_size(n.dim_w())
        && plain_size(n.dim_h())
}

fn has_backdrop(n: &N) -> bool {
    n.num("backdropBlur").is_some_and(|b| b > 0.0) || n.children.iter().any(has_backdrop)
}

/// Find a laid node: returns (node, abs x, abs y, parent abs x, parent abs y).
fn find_with_parent<'a, 'b>(
    l: &'b Laid<'a>,
    id: &str,
    px: f32,
    py: f32,
) -> Option<(&'b Laid<'a>, f32, f32, f32, f32)> {
    let (ax, ay) = (px + l.x, py + l.y);
    if l.n.id == id {
        return Some((l, ax, ay, px, py));
    }
    l.children
        .iter()
        .find_map(|c| find_with_parent(c, id, ax, ay))
}

/// Absolute bounds of a node.
pub fn bounds(store: &Store, p: &Project, node_id: &str) -> Option<(f32, f32, f32, f32)> {
    let page_idx = page_holding(p, node_id)?;
    let ctx = ctx(store, p);
    let (root, _) = root_for(p, page_idx, &ctx, node_id);
    let laid = layout::layout_page(&root, &ctx);
    let (l, ax, ay, _, _) = find_with_parent(&laid, node_id, 0.0, 0.0)?;
    Some((ax, ay, l.w, l.h))
}

/// Sizes of many nodes, laying out each page only once.
pub fn sizes(
    store: &Store,
    p: &Project,
    ids: &[String],
) -> std::collections::HashMap<String, (f32, f32)> {
    let ctx = ctx(store, p);
    (0..p.pages.len())
        .flat_map(|page_idx| {
            let on_page = index_by_id(&p.pages[page_idx].children);
            let wanted: Vec<&str> = ids.iter().map(String::as_str).filter(|id| on_page.contains_key(id)).collect();
            if wanted.is_empty() { vec![] } else { boxes(&ctx, p, page_idx, &wanted) }
        })
        .map(|(id, (.., w, h))| (id, (w, h)))
        .collect()
}

/// Authored nodes by id, the first one in tree order winning (as with `find_in`).
fn index_by_id(nodes: &[Value]) -> HashMap<&str, &Value> {
    fn walk<'v>(nodes: &'v [Value], out: &mut HashMap<&'v str, &'v Value>) {
        for n in nodes {
            if let Some(id) = n.get("id").and_then(Value::as_str) {
                out.entry(id).or_insert(n);
            }
            if let Some(kids) = n.get("children").and_then(Value::as_array) {
                walk(kids, out);
            }
        }
    }
    let mut out = HashMap::new();
    walk(nodes, &mut out);
    out
}

/// Titles for the viewer: scenarios (sections), screens, component sets and variants.
/// A section that only says what the view already says ("Screens") gets no title.
pub(crate) fn generic_section(name: &str) -> bool {
    ["", "screens", "écrans", "ecrans", "components", "composants"].contains(&name.trim().to_lowercase().as_str())
}

fn frames_of(laid: &Laid, raw: &[Value], page: &crate::store::Page) -> Vec<Value> {
    // Sets and variants are looked up for every label.
    let by_id = index_by_id(raw);
    let raw_of = |id: &str| by_id.get(id).copied();
    let label = |kind: &str, l: &Laid, x: f32, y: f32, name: String| json!({"id": l.n.id, "kind": kind, "name": name, "x": x, "y": y, "w": l.w, "h": l.h});
    let mut out = vec![];
    // Label of a component set and of its variants.
    let set_labels = |c: &Laid, x: f32, y: f32, out: &mut Vec<Value>| {
        out.push(label("set", c, x, y, c.n.name().to_string()));
        for k in c.children.iter().filter(|k| k.n.visible()) {
            let v = raw_of(&k.n.id);
            let name = v
                .and_then(|v| v.get("variant"))
                .and_then(Value::as_object)
                .filter(|m| !m.is_empty())
                .map(|m| m.iter().map(|(k, v)| format!("{k}={}", v.as_str().unwrap_or(""))).collect::<Vec<_>>().join(", "))
                .unwrap_or_else(|| k.n.name().to_string());
            out.push(label("variant", k, x + k.x, y + k.y, name));
        }
    };
    let is_set = |id: &str| raw_of(id).map(|v| v.get("set").is_some()).unwrap_or(false);
    for c in laid.children.iter().filter(|c| c.n.visible() && c.n.ty == crate::model::Ty::Frame) {
        let ty = raw_of(&c.n.id).and_then(|v| v.get("type")).and_then(Value::as_str);
        if is_set(&c.n.id) {
            set_labels(c, c.x, c.y, &mut out);
        } else if ty == Some("section") {
            if !generic_section(c.n.name()) {
                out.push(label("section", c, c.x, c.y, c.n.name().to_string()));
            }
            let first = out.len();
            for k in c.children.iter().filter(|k| k.n.visible() && k.n.ty == crate::model::Ty::Frame) {
                if is_set(&k.n.id) {
                    set_labels(k, c.x + k.x, c.y + k.y, &mut out);
                } else {
                    out.push(label("screen", k, c.x + k.x, c.y + k.y, k.n.name().to_string()));
                }
            }
            // The titles inside a section name it: the viewer shows them with its group.
            for f in &mut out[first..] {
                f["section"] = json!(c.n.id);
            }
        } else {
            let kind = if page.is_device() { "screen" } else { "frame" };
            out.push(label(kind, c, c.x, c.y, c.n.name().to_string()));
        }
    }
    out
}

/// Page showing a node: its own page, the page of the instance it belongs to ("n12/n3" is a
/// layer inside instance n12), or a generated page (Design system, Icons).
pub fn page_holding(p: &Project, node_id: &str) -> Option<usize> {
    let root_id = node_id.split('/').next().unwrap_or(node_id);
    p.page_of(node_id).or_else(|| p.page_of(root_id)).or_else(|| {
        (0..p.pages.len()).find(|&i| layout::generated_nodes_holding(p, i, root_id).is_some())
    })
}

/// A raster image of a maquette scaled to `width` px (height in proportion), as PNG: the size
/// the app draws it at.
pub fn resized(path: &std::path::Path, width: u32) -> Result<Vec<u8>, String> {
    use base64::Engine;
    let size = imagesize::size(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let height = (size.height as f64 * f64::from(width) / size.width.max(1) as f64).round().max(1.0);
    // The header's size is the file's: checked before anything that size is allocated.
    if f64::from(width) * height > MAX_PIXELS as f64 {
        return Err(format!("{} is too large to draw at {width} px wide", path.display()));
    }
    let height = height as u32;
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}"><image width="{width}" height="{height}" preserveAspectRatio="none" href="data:{};base64,{}"/></svg>"#,
        mime(&path.to_string_lossy()),
        base64::engine::general_purpose::STANDARD.encode(bytes)
    );
    // An image needs no fonts: parsed without the font database.
    let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut pix = resvg::tiny_skia::Pixmap::new(width, height).ok_or("cannot allocate image")?;
    resvg::render(&tree, resvg::tiny_skia::Transform::identity(), &mut pix.as_mut());
    pix.encode_png().map_err(|e| e.to_string())
}

/// Image `path` at `width` px wide (one of the app's [`crate::viewer::IMAGE_WIDTHS`]), as a PNG
/// file cached in `dir` (the original when it is not wider). The first
/// size asked of an image makes every smaller one, each from the next larger: the original is
/// decoded once. One image is resized at a time (a large one takes hundreds of MB), apart
/// from the page renders.
pub fn resized_file(dir: &std::path::Path, path: &std::path::Path, width: u32) -> Result<std::path::PathBuf, String> {
    use std::sync::Mutex;
    static RESIZING: Mutex<()> = Mutex::new(());
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or("not a file")?;
    let stamp = crate::store::mtime(path);
    let file = |w: u32| dir.join(format!("{name}-{w}-{stamp}.png"));
    if file(width).exists() {
        return Ok(file(width));
    }
    let _one = RESIZING.lock().unwrap_or_else(|e| e.into_inner());
    let original = imagesize::size(path).map_err(|e| format!("{}: {e}", path.display()))?.width as u32;
    if width >= original {
        return Ok(path.to_path_buf());
    }
    // The sizes to make, largest first: each smaller one is resized from the one before.
    let mut sizes: Vec<u32> = crate::viewer::IMAGE_WIDTHS.iter().copied().filter(|w| *w >= width && *w < original).collect();
    sizes.reverse();
    if sizes.last() != Some(&width) {
        sizes.push(width);
    }
    let mut source = path.to_path_buf();
    for w in sizes {
        let out = file(w);
        if !out.exists() {
            let png = resized(&source, w)?;
            // An edited image replaces its older sizes ("a.png-256-" is not a prefix of "a.png-2560-").
            let prefix = format!("{name}-{w}-");
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                if e.file_name().to_string_lossy().starts_with(&prefix) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            crate::store::write_atomic(&out, &png)?;
        }
        source = out;
    }
    Ok(file(width))
}

/// An image of the drawing as its renderer loads it. A raster image of a maquette carries the
/// size of its box and its cache (`#w=<px>&h=<px>&c=<percent-encoded folder>`, svg.rs): at
/// `scale`, the smallest cached size sharp enough replaces the original, which can be many
/// times larger (a 9,000 px tall screenshot drawn 34 times on a page). Without a scale (SVG and
/// PDF exports), the original.
fn load_image(href: &str, scale: Option<f32>, opts: &resvg::usvg::Options) -> Option<resvg::usvg::ImageKind> {
    let load = resvg::usvg::ImageHrefResolver::default_string_resolver();
    // A file name may hold "#" too.
    let Some((file, tag)) = href.rsplit_once('#').filter(|(_, tag)| tag.starts_with("w=")) else {
        return load(href, opts);
    };
    let (Some(scale), Some((size, cache))) = (scale, tag["w=".len()..].split_once("&c=")) else {
        return load(file, opts);
    };
    let path = std::path::Path::new(file);
    let resized = (|| {
        let (w, h) = size.split_once("&h=")?;
        let (w, h) = (w.parse::<f32>().ok()?, h.parse::<f32>().ok()?);
        let image = imagesize::size(path).ok()?;
        let (wide, high) = (image.width as f32, image.height as f32);
        // Cover fills the box and crops: the image is drawn as wide as the box, or wider when
        // the box is taller than the image's proportions.
        let drawn = w.max(h * wide / high.max(1.0));
        let width = crate::viewer::IMAGE_WIDTHS.iter().find(|x| **x as f32 >= drawn * scale)?;
        resized_file(std::path::Path::new(&crate::viewer::percent_decode(cache)), path, *width).ok()
    })();
    match resized {
        Some(small) => load(&small.to_string_lossy(), opts),
        None => load(file, opts),
    }
}

pub fn png(svg: &str, scale: f32) -> Result<Vec<u8>, String> {
    pixmap(svg, scale)?.encode_png().map_err(|e| e.to_string())
}

/// The scale of the app's raster exports: sharp on any screen, and on a zoomed-in look.
pub const EXPORT_SCALE: f32 = 3.0;

/// An export of a node (or of a whole page): file content and extension.
/// `format`: png | webp (lossless) rendered at `scale`; svg (text as outlines, images
/// embedded: the same look without the fonts) | pdf (text kept as text, fonts embedded).
pub fn export(store: &Store, p: &Project, node_id: Option<&str>, page_idx: usize, format: &str, scale: f32) -> Result<Vec<u8>, String> {
    if !FORMATS.contains(&format) {
        return Err(unknown_format(format));
    }
    let r = match node_id {
        Some(id) => node(store, p, id, Mode::Raster, None)?,
        None => {
            let pg = p.pages.get(page_idx).ok_or("page not found")?;
            page(store, p, page_idx, Mode::Raster, 0.0, pg.background.is_some())
        }
    };
    encode(&r.svg, format, scale)
}

/// The export formats, also the file extensions.
const FORMATS: [&str; 4] = ["png", "webp", "svg", "pdf"];

fn unknown_format(format: &str) -> String {
    let (last, others) = FORMATS.split_last().unwrap_or((&"", &[]));
    format!("unknown format '{format}': {} or {last}", others.join(", "))
}

/// A drawing (`svg` in raster mode) in `format`, also its file extension.
pub fn encode(svg: &str, format: &str, scale: f32) -> Result<Vec<u8>, String> {
    match format {
        "svg" => Ok(parse(svg, None)?.to_string(&resvg::usvg::WriteOptions::default()).into_bytes()),
        "pdf" => pdf(svg),
        "webp" => webp(&pixmap(svg, scale)?),
        "png" => png(svg, scale),
        other => Err(unknown_format(other)),
    }
}

/// The export format a file path asks for: its extension, lowercase.
pub fn format_of(path: &str) -> Option<String> {
    std::path::Path::new(path).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase)
}

/// Lossless WebP of a rendered image (tiny-skia keeps its colors premultiplied by alpha).
fn webp(pix: &resvg::tiny_skia::Pixmap) -> Result<Vec<u8>, String> {
    let rgba: Vec<u8> = pix.pixels().iter().flat_map(|c| {
        let c = c.demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    }).collect();
    let mut out = vec![];
    image_webp::WebPEncoder::new(&mut out)
        .encode(&rgba, pix.width(), pix.height(), image_webp::ColorType::Rgba8)
        .map_err(|e| format!("webp error: {e}"))?;
    Ok(out)
}

/// Whether image `name` is drawn from smaller copies when it is drawn small: not a vector, nor
/// a GIF (its animation).
pub(crate) fn resizable(name: &str) -> bool {
    !matches!(mime(name), "image/svg+xml" | "image/gif")
}

/// MIME type of a file, from its extension.
pub(crate) fn mime(f: &str) -> &'static str {
    match f.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// Vector PDF of an SVG (shapes and text stay vectors, fonts are embedded), at the design's
/// size (1px = 0.75pt).
pub fn pdf(svg: &str) -> Result<Vec<u8>, String> {
    let tree = parse(svg, None)?;
    let page = svg2pdf::PageOptions { dpi: 96.0 };
    // Shadows and blurs are drawn as images: at 3× (default 1.5×) they stay sharp when zoomed.
    let options = svg2pdf::ConversionOptions { raster_scale: 3.0, ..Default::default() };
    svg2pdf::to_pdf(&tree, options, page).map_err(|e| format!("pdf error: {e}"))
}

/// SVG tree with the fonts already loaded for the renderer (no new font scan per export); its
/// images sized for `scale` ([`load_image`]).
fn parse(svg: &str, scale: Option<f32>) -> Result<resvg::usvg::Tree, String> {
    parse_with(svg, None, scale)
}

/// `parse` with a CSS `style_sheet` applied over the markup's own styles.
pub(crate) fn parse_with(svg: &str, style_sheet: Option<String>, scale: Option<f32>) -> Result<resvg::usvg::Tree, String> {
    let image_href_resolver = resvg::usvg::ImageHrefResolver {
        resolve_string: Box::new(move |href: &str, opts: &resvg::usvg::Options| load_image(href, scale, opts)),
        ..Default::default()
    };
    let opts = resvg::usvg::Options { font_family: text::DEFAULT_FONT.to_string(), fontdb: text::db(), style_sheet, image_href_resolver, ..Default::default() };
    resvg::usvg::Tree::from_str(svg, &opts).map_err(|e| format!("svg parse error: {e}"))
}

/// Most pixels of an image drawn (120 Mpx, 480 MB of RGBA).
const MAX_PIXELS: f32 = 120_000_000.0;

fn pixmap(svg: &str, scale: f32) -> Result<resvg::tiny_skia::Pixmap, String> {
    let tree = parse(svg, Some(scale))?;
    let size = tree.size();
    // A large page at a high scale takes the largest scale that fits in MAX_PIXELS, rather
    // than failing.
    let scale = scale.min((MAX_PIXELS / (size.width() * size.height()).max(1.0)).sqrt());
    let (w, h) = ((size.width() * scale).ceil().max(1.0), (size.height() * scale).ceil().max(1.0));
    // A drawing far longer than wide: a pixel across is already too many (`resvg` panics on some).
    if w * h > MAX_PIXELS * 1.01 {
        return Err(format!("too large to draw: {}×{}", size.width(), size.height()));
    }
    let mut pix = resvg::tiny_skia::Pixmap::new(w as u32, h as u32).ok_or("cannot allocate image")?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pix.as_mut(),
    );
    Ok(pix)
}

// --- outline ---------------------------------------------------------------------------------

/// `v` on one line, cut at `max` characters.
pub fn short(v: &Value, max: usize) -> String {
    let s = match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let s = s.replace('\n', "⏎");
    if s.chars().count() > max {
        format!("{}…", s.chars().take(max).collect::<String>())
    } else {
        s
    }
}

/// Indented outline with computed geometry and authored props (compact: no nulls, whole
/// numbers without decimals, instance overrides keyed by layer name).
pub fn outline(
    store: &Store,
    p: &Project,
    page_idx: usize,
    from: Option<&str>,
    depth: usize,
    props: bool,
) -> Result<String, String> {
    let ctx = ctx(store, p);
    let root = match from {
        Some(id) => root_for(p, page_idx, &ctx, id).0,
        None => layout::page_root(p, page_idx, &ctx),
    };
    let laid = layout::layout_page(&root, &ctx);
    let _ = text::take_missing();
    let mut out = String::new();
    let raw = &p.pages[page_idx].children;
    let w = Writer { p, raw, index: index_by_id(raw), max_depth: depth, props };
    match from {
        Some(id) => {
            let (l, ax, ay, _, _) = find_with_parent(&laid, id, 0.0, 0.0)
                .ok_or_else(|| format!("node '{id}' not found"))?;
            w.node(&mut out, l, ax, ay, 0, false);
        }
        None => {
            for c in laid.children.iter() {
                w.node(&mut out, c, c.x, c.y, 0, false);
            }
            // Hidden top-level nodes are not laid out; list them too.
            for v in w.raw {
                if v.get("visible") == Some(&Value::Bool(false)) {
                    let _ = writeln!(
                        out,
                        "{} (hidden) {}",
                        v.get("id").and_then(Value::as_str).unwrap_or("?"),
                        short(v.get("name").unwrap_or(&Value::Null), 40)
                    );
                }
            }
        }
    }
    if out.is_empty() {
        out = "(empty page)\n".into();
    }
    Ok(out)
}

struct Writer<'p> {
    p: &'p Project,
    raw: &'p [Value],
    /// `raw` by id, built once (not a search of the page for every layer).
    index: HashMap<&'p str, &'p Value>,
    max_depth: usize,
    props: bool,
}

impl Writer<'_> {
    /// The outline of `l` at `ax`, `ay` on the page; `flowed`: placed by its parent's
    /// auto-layout, so its position says nothing the agent sets.
    fn node(&self, out: &mut String, l: &Laid, ax: f32, ay: f32, level: usize, flowed: bool) {
        let n = l.n;
        let indent = "  ".repeat(level);
        let raw_node = self.index.get(n.id.as_str()).copied();
        let ty = raw_node
            .and_then(|v| v.as_object())
            .map(crate::model::node_type)
            .unwrap_or_else(|| n.ty.name().to_string());
        let of = raw_node.and_then(|v| v.get("of")).and_then(Value::as_str);
        let text = (n.ty == crate::model::Ty::Text).then(|| match (n.p.get("text"), n.p.get("spans")) {
            (Some(t), _) => short(t, 60),
            (None, Some(Value::Array(spans))) => short(
                &Value::String(
                    spans
                        .iter()
                        .map(|s| s.as_str().or(s.get("text").and_then(Value::as_str)).unwrap_or(""))
                        .collect(),
                ),
                60,
            ),
            _ => String::new(),
        });
        let mut line = format!("{indent}{} {ty}", n.id);
        // A name that only repeats the text or the component says nothing more.
        if let Some(name) = n.str("name") {
            let repeats = of == Some(name) || text.as_deref().is_some_and(|t| t.trim_end_matches('…') == short(&Value::String(name.into()), 60).trim_end_matches('…'));
            if !repeats {
                let _ = write!(line, " \"{name}\"");
            }
        }
        let _ = write!(line, " {}×{}", r(l.w), r(l.h));
        if !flowed {
            let _ = write!(line, " @{},{}", r(ax), r(ay));
        }
        if let Some(c) = n.str("component") {
            let _ = write!(line, " [component {c}]");
        }
        if let Some(of) = of {
            let mut extra = String::new();
            for k in ["variant", "props"] {
                if let Some(v) = raw_node
                    .and_then(|v| v.get(k))
                    .filter(|v| v.as_object().map(|o| !o.is_empty()).unwrap_or(false))
                {
                    let _ = write!(extra, " {k} {}", compact(v));
                }
            }
            let _ = write!(line, " [instance of {of}{extra}]");
        }
        if let Some(t) = &text {
            let _ = write!(line, " \"{t}\"");
        }
        if self.props && let Some(Value::Object(o)) = raw_node {
            let mut shown = serde_json::Map::new();
            for (k, v) in o {
                let skip = ["id", "type", "name", "children", "text", "component", "of", "variant", "props"].contains(&k.as_str())
                    // Positions are in "@x,y"; only constraints ("center", "50%") add something.
                    || (["x", "y"].contains(&k.as_str()) && !v.is_string())
                    || v.is_null();
                if skip {
                    continue;
                }
                let v = if k == "overrides" { self.named_overrides(v) } else { compact(v) };
                shown.insert(k.clone(), v);
            }
            if !shown.is_empty() {
                let _ = write!(line, " {}", short(&Value::Object(shown), 400));
            }
        }
        let is_instance = of.is_some();
        let deeper = level + 1 < self.max_depth && !is_instance;
        if !deeper && !l.children.is_empty() && !is_instance {
            let _ = write!(line, " … {} children", l.children.len());
        }
        out.push_str(&line);
        out.push('\n');
        if deeper {
            let laid_out = l.n.layout_kind().is_some();
            for c in l.children.iter() {
                self.node(out, c, ax + c.x, ay + c.y, level + 1, laid_out && !c.n.bool("absolute"));
            }
        }
    }

    /// Override keys that are layer ids of the component ("n525") shown by layer name.
    fn named_overrides(&self, v: &Value) -> Value {
        let Some(o) = v.as_object() else { return compact(v) };
        let named = o.iter().map(|(k, x)| {
            let name = self.p.find(k).and_then(|n| n.get("name")).and_then(Value::as_str);
            (name.map(str::to_string).unwrap_or_else(|| k.clone()), compact(x))
        });
        Value::Object(named.collect())
    }
}

/// The value without nulls, whole numbers without decimals (16.0 → 16).
fn compact(v: &Value) -> Value {
    match v {
        Value::Number(n) => match n.as_f64() {
            Some(f) if n.is_f64() && f.fract() == 0.0 && f.abs() < 1e15 => json!(f as i64),
            _ => v.clone(),
        },
        Value::Array(a) => Value::Array(a.iter().map(compact).collect()),
        Value::Object(o) => Value::Object(o.iter().filter(|(_, x)| !x.is_null()).map(|(k, x)| (k.clone(), compact(x))).collect()),
        _ => v.clone(),
    }
}

/// A size or position in whole pixels: a tenth says nothing an agent acts on.
fn r(v: f32) -> String {
    format!("{}", v.round() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_types_ignore_the_case_of_their_extension() {
        assert_eq!(mime("PHOTO.JPG"), "image/jpeg");
        assert_eq!(mime("anim.Gif"), "image/gif");
        assert_eq!(mime("logo.SVG"), "image/svg+xml");
        assert_eq!(mime("notes"), "application/octet-stream");
    }

    #[test]
    fn an_image_too_large_to_draw_is_refused_before_it_is_allocated() {
        // A PNG header (signature, then the IHDR chunk) for 1 × 2 000 000 000 px: at 256 px wide,
        // 512 billion pixels.
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend(1u32.to_be_bytes());
        png.extend(2_000_000_000u32.to_be_bytes());
        png.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
        let path = std::env::temp_dir().join(format!("botgma-tall-{}.png", std::process::id()));
        std::fs::write(&path, png).unwrap();
        let resized = resized(&path, 256);
        let _ = std::fs::remove_file(&path);
        assert!(resized.unwrap_err().contains("too large"));
    }

    #[test]
    fn a_drawing_too_long_to_draw_is_an_error() {
        crate::text::init(&[]);
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="1e30"><rect width="100" height="1e30"/></svg>"#;
        for format in ["png", "webp"] {
            assert_eq!(encode(svg, format, 1.0).unwrap_err(), "too large to draw: 100×1000000000000000000000000000000", "{format}");
        }
    }

    #[test]
    fn a_render_reports_the_missing_fonts_of_its_own_layers_only() {
        crate::text::init(&[]);
        let dir = std::env::temp_dir().join(format!("botgma-own-fonts-{}", std::process::id()));
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let (p, idx) = project(vec![
            json!({"type": "text", "name": "T", "text": "Hi", "font": "Nope Font"}),
            json!({"type": "rect", "name": "R", "w": 10, "h": 10}),
        ]);
        let [text, rect] = [0, 1].map(|i| p.pages[idx].children[i]["id"].as_str().unwrap().to_string());
        assert!(node(&store, &p, &text, Mode::Raster, None).unwrap().warnings.iter().any(|w| w.contains("Nope Font")));
        // A layout nobody reports: what the export to code asks.
        let ctx = ctx(&store, &p);
        layout::layout_page(&layout::page_root(&p, idx, &ctx), &ctx);
        assert_eq!(node(&store, &p, &rect, Mode::Raster, None).unwrap().warnings, Vec::<String>::new());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn compact_values() {
        assert_eq!(compact(&json!({"gap": 16.0, "x": null, "padding": [8.0, 16.5]})), json!({"gap": 16, "padding": [8, 16.5]}));
    }

    /// A maquette whose Mobile page holds `layers`.
    fn project(layers: Vec<Value>) -> (Project, usize) {
        let mut p = Project::new("demo", "Demo");
        let idx = p.page_index(Some("Mobile")).unwrap();
        for mut l in layers {
            p.assign_ids(&mut l, false);
            p.pages[idx].children.push(l);
        }
        (p, idx)
    }

    fn laid_size(p: &Project, idx: usize, id: &str) -> (f32, f32, f32, f32) {
        let ctx = Ctx::new(p, std::env::temp_dir());
        let root = layout::page_root(p, idx, &ctx);
        let laid = layout::layout_page(&root, &ctx);
        let (l, x, y, ..) = find_with_parent(&laid, id, 0.0, 0.0).unwrap();
        (x, y, l.w, l.h)
    }

    #[test]
    fn deep_nesting_lays_out_each_layer_once() {
        // Each hug group measures its child then places it, each grid measures its tracks:
        // recomputed at every level, 40 levels would take 2^40 layouts.
        let mut group = json!({"type": "rect", "w": 10, "h": 10});
        let mut grid = group.clone();
        for _ in 0..40 {
            group = json!({"type": "group", "x": 1, "y": 1, "children": [group]});
            grid = json!({"type": "frame", "layout": "grid", "columns": ["auto", "1fr"], "children": [grid]});
        }
        let (p, idx) = project(vec![group, grid]);
        let id = |i: usize| p.pages[idx].children[i]["id"].as_str().unwrap().to_string();
        assert_eq!(laid_size(&p, idx, &id(0)), (1.0, 1.0, 49.0, 49.0));
        assert_eq!(laid_size(&p, idx, &id(1)).2, 10.0);
    }

    #[test]
    fn the_outline_gives_positions_only_where_the_agent_sets_them() {
        crate::text::init(&[]);
        let (p, idx) = project(vec![json!({"type": "frame", "name": "Card", "x": 10.4, "y": 20, "w": 200.6, "layout": "column", "padding": 8, "children": [
            {"type": "rect", "name": "Top", "w": 50, "h": 10},
            {"type": "rect", "name": "Badge", "absolute": true, "x": 150, "y": 4, "w": 20, "h": 20},
            {"type": "frame", "name": "Row", "w": 40, "h": 10, "children": [{"type": "rect", "name": "Dot", "x": 3, "y": 2, "w": 4, "h": 4}]},
        ]})]);
        let dir = std::env::temp_dir().join(format!("botgma-render-outline-{}", std::process::id()));
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let line = |out: &str, name: &str| out.lines().find(|l| l.contains(&format!("\"{name}\""))).unwrap_or_default().trim().to_string();
        let all = outline(&store, &p, idx, None, 9, false).unwrap();
        // Whole pixels; the auto-layout places Top and Row, not the overlay Badge, nor Dot in a
        // frame without layout.
        assert!(line(&all, "Card").ends_with("\"Card\" 201×36 @10,20"), "{all}");
        assert!(line(&all, "Top").ends_with("\"Top\" 50×10"), "{all}");
        assert!(line(&all, "Badge").contains("@160,24"), "{all}");
        assert!(line(&all, "Row").ends_with("\"Row\" 40×10"), "{all}");
        assert!(line(&all, "Dot").contains("@21,40"), "{all}");
        // Cut short: the layers left out are counted on their holder's line.
        let short = outline(&store, &p, idx, None, 1, false).unwrap();
        assert_eq!(short.lines().count(), 1, "{short}");
        assert!(short.trim_end().ends_with("@10,20 … 3 children"), "{short}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_tile_of_the_library_design_system_renders_like_any_layer() {
        crate::text::init(&[]);
        let (p, _) = project(vec![]);
        let dir = std::env::temp_dir().join(format!("botgma-render-library-tile-{}", std::process::id()));
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        // A layer of the bento, as the user selects it in the Library (an export, a note on it).
        let bento = crate::docs::library_design_system(&p);
        let id = bento[0]["id"].as_str().unwrap();
        assert!(id.starts_with("gl"), "{id}");
        let r = node(&store, &p, id, Mode::Raster, None).unwrap();
        assert!(r.bounds.2 > 0.0 && r.bounds.3 > 0.0, "{:?}", r.bounds);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn every_render_reports_a_font_that_is_not_installed() {
        crate::text::init(&[]);
        let (p, idx) = project(vec![json!({"type": "text", "text": "Hi", "font": "Botgma Missing Sans"})]);
        let dir = std::env::temp_dir().join(format!("botgma-render-missing-font-{}", std::process::id()));
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let warned = |r: Rendered| r.warnings.iter().any(|w| w.contains("font 'Botgma Missing Sans' is not installed"));
        // The viewer draws the page first (and shows no warnings), then an agent renders it twice.
        page_parts(&store, &p, idx);
        assert!(warned(page(&store, &p, idx, Mode::Raster, 0.0, false)));
        assert!(warned(page(&store, &p, idx, Mode::Raster, 0.0, false)));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The SVG of a Mobile page holding `layers` (texts of the page warnings appended).
    /// As in CSS: `arial` is Arial, in the page and in the exports (whose font search is exact).
    #[test]
    fn a_font_named_in_another_case_is_that_font() {
        crate::text::init(&[]);
        let family = crate::text::families().into_iter().find(|f| *f != f.to_ascii_lowercase() && !f.starts_with("Helvetica")).expect("a font is installed");
        let of = |font: &str| page_svg(vec![json!({"id": "t", "text": "Wide or illicit", "font": font, "size": 40, "fill": "#000"})], vec![]);
        let other_case = of(&family.to_ascii_lowercase());
        assert_eq!(other_case, of(&family));
        assert!(other_case.0.contains(&family), "{}", other_case.0);
    }

    fn page_svg(layers: Vec<Value>, components: Vec<Value>) -> (String, Vec<String>) {
        crate::text::init(&[]);
        let (mut p, idx) = project(layers);
        let comp = p.page_index(Some("Components")).unwrap();
        p.pages[comp].children.extend(components);
        let ctx = Ctx::new(&p, std::env::temp_dir());
        let root = layout::page_root(&p, idx, &ctx);
        let laid = layout::layout_page(&root, &ctx);
        let mut e = Emitter::new(&ctx, Mode::Web);
        e.emit(&laid, &laid, 0.0, 0.0);
        (e.out, ctx.warnings.borrow().clone())
    }

    #[test]
    fn zoomed_out_the_viewer_drops_blurs_but_keeps_color_filters() {
        // The viewer's lighter drawing removes filters whose id holds "fx" (viewer.html lod-fx):
        // a dark screenshot made by `invert` must stay dark.
        let (svg, _) = page_svg(
            vec![
                json!({"type": "rect", "name": "Blurred", "w": 10, "h": 10, "fill": "#000", "blur": 4}),
                json!({"type": "rect", "name": "Dark", "w": 10, "h": 10, "fill": "#fff", "filter": "invert(0.9) hue-rotate(180deg)"}),
                json!({"type": "rect", "name": "Soft", "w": 10, "h": 10, "fill": "#fff", "filter": "blur(2) invert(1)"}),
            ],
            vec![],
        );
        let filter_of = |name: &str| {
            let at = svg.find(&format!("data-name=\"{name}\"")).unwrap();
            let rest = &svg[at..];
            rest[rest.find("filter=\"url(#").unwrap() + 13..].split(')').next().unwrap().to_string()
        };
        assert!(filter_of("Blurred").contains("fx"), "{svg}");
        assert!(!filter_of("Dark").contains("fx"), "{svg}");
        assert!(filter_of("Soft").contains("fx"), "{svg}");
    }

    #[test]
    fn a_component_holding_itself_is_drawn_once() {
        // Two instances of itself: without a guard, 2^24 copies.
        let tree = json!({"id": "t1", "name": "Tree", "component": "Tree", "layout": "row", "children": [{"of": "Tree"}, {"of": "Tree"}]});
        let (svg, warnings) = page_svg(vec![json!({"of": "Tree"})], vec![tree]);
        assert!(svg.len() < 20_000, "{} bytes", svg.len());
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("holds an instance of itself")),
            "{warnings:?}"
        );
    }

    #[test]
    fn components_that_multiply_stay_bounded() {
        // Variants by id, each holding two of the next: no name repeats, 2^20 copies unbounded.
        let mains: Vec<Value> = (1..=20)
            .map(|i| {
                let next = if i < 20 { vec![json!({"of": format!("t{}", i + 1)}), json!({"of": format!("t{}", i + 1)})] } else { vec![] };
                json!({"id": format!("t{i}"), "component": format!("Level{i}"), "layout": "row", "w": 2, "h": 2, "children": next})
            })
            .collect();
        let (svg, warnings) = page_svg(vec![json!({"of": "t1"})], mains);
        assert!(warnings.iter().any(|w| w.contains("more than 20000 instances")), "{warnings:?}");
        assert_eq!(warnings.iter().filter(|w| w.contains("instances in one drawing")).count(), 1);
        assert!(svg.len() < 50_000_000, "{} bytes", svg.len());
        // A variant holding another variant of its own component is a cycle.
        let a = json!({"id": "v1", "component": "Card", "variant": {"size": "s"}, "layout": "row", "children": [{"of": "v2"}]});
        let b = json!({"id": "v2", "component": "Card", "variant": {"size": "l"}, "layout": "row", "children": [{"of": "v1"}]});
        let (_, warnings) = page_svg(vec![json!({"of": "v1"})], vec![a, b]);
        assert!(warnings.iter().any(|w| w.contains("'Card' holds an instance of itself")), "{warnings:?}");
    }

    #[test]
    fn extreme_values_from_an_agent_stay_bounded() {
        let (svg, _) = page_svg(
            vec![
                json!({"type": "star", "w": 20, "h": 20, "points": 1e300}),
                json!({"type": "star", "w": 20, "h": 20, "points": "inf"}),
                json!({"type": "frame", "columns": 1e9, "w": 100, "children": [{"type": "rect", "w": 10, "h": 10}]}),
                json!({"type": "text", "text": "bell\u{0007} and 'quotes'"}),
            ],
            vec![],
        );
        assert!(svg.len() < 200_000, "{} bytes", svg.len());
        assert!(!svg.contains('\u{0007}'));
    }

    #[test]
    fn agent_svg_markup_is_rebuilt_clean() {
        let markup = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" onload="alert(1)"><style>.a{fill:red} #nav{display:none}</style><script>alert(2)</script><foreignObject><div>x</div></foreignObject><defs><linearGradient id="g"/></defs><a href="https://evil"><rect class="a" id="r" width="10" height="10" fill="url(#g)" onclick="alert(3)"/></a><use href="#r"/><image href="https://evil/x.png"/></svg>"##;
        let (svg, _) = page_svg(
            vec![json!({"type": "svg", "w": 10, "h": 10, "svg": markup})],
            vec![],
        );
        for bad in [
            "alert",
            "<style",
            "<script",
            "foreignObject",
            "#nav",
            "https://evil",
        ] {
            assert!(!svg.contains(bad), "{bad} in {svg}");
        }
        // The class rule became an attribute.
        assert!(svg.contains("fill=\"#ff0000\""), "{svg}");
        // Without a style sheet the markup is kept, ids and references with the drawing's prefix.
        let markup = r##"<svg viewBox="0 0 10 10"><defs><linearGradient id="g"><stop offset="0" stop-color="red"/></linearGradient></defs><rect id="r" width="10" height="10" fill="url(#g)"/><use href="#r"/></svg>"##;
        let (svg, _) = page_svg(
            vec![json!({"type": "svg", "w": 10, "h": 10, "svg": markup})],
            vec![],
        );
        let prefix = svg
            .split("<linearGradient id=\"")
            .nth(1)
            .and_then(|s| s.split("_g\"").next())
            .unwrap_or("?")
            .to_string();
        assert!(
            svg.contains(&format!("fill=\"url(#{prefix}_g)\""))
                && svg.contains(&format!("href=\"#{prefix}_r\"")),
            "{svg}"
        );
        // The page's HTML parser lowercases names: other spellings are no way around.
        let markup = r##"<svg xmlns="http://www.w3.org/2000/svg"><STYLE>body{display:none}</STYLE><A HREF="https://evil"><rect width="4" height="4"/></A><Script>alert(1)</Script><set attributeName="fill" to="red"/><image HREF="https://evil/x.png"/></svg>"##;
        let (svg, _) = page_svg(vec![json!({"type": "svg", "w": 10, "h": 10, "svg": markup})], vec![]);
        for bad in ["body{", "evil", "alert", "<set", "STYLE", "Script"] {
            assert!(!svg.to_lowercase().contains(&bad.to_lowercase()), "{bad} in {svg}");
        }
        // Without a style sheet, a link in capitals still keeps only its content.
        let markup = r##"<svg xmlns="http://www.w3.org/2000/svg"><A HREF="https://evil"><rect width="4" height="4"/></A></svg>"##;
        let (svg, _) = page_svg(vec![json!({"type": "svg", "w": 10, "h": 10, "svg": markup})], vec![]);
        assert!(svg.contains("<rect width=\"4\" height=\"4\">") && !svg.contains("evil"), "{svg}");
        // A styled icon keeps the layer's color for currentColor.
        let markup = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 4"><style>.a{fill:currentColor}</style><rect class="a" width="4" height="4"/></svg>"##;
        let (svg, _) = page_svg(vec![json!({"type": "svg", "w": 4, "h": 4, "color": "#3366ff", "svg": markup})], vec![]);
        assert!(svg.contains("fill=\"#3366ff\""), "{svg}");
    }

    #[test]
    fn backdrop_blur_reads_only_what_is_below_it() {
        // Every screen has a frosted bar: each bar must not copy the screens before it.
        let screens = |frosted: bool| -> Vec<Value> {
            (0..40)
                .map(|i| {
                    let mut bar = json!({"type": "frame", "w": 390, "h": 80, "fill": "#fff8"});
                    if frosted {
                        bar["backdropBlur"] = json!(20);
                    }
                    let rows: Vec<Value> = (0..30).map(|_| json!({"type": "rect", "w": "fill", "h": 20, "fill": "#abc"})).collect();
                    json!({"type": "frame", "x": i * 490, "w": 390, "h": 844, "fill": "#fff", "layout": "column", "children": [bar, {"type": "frame", "layout": "column", "w": "fill", "children": rows}]})
                })
                .collect()
        };
        let svg_len = |frosted: bool| {
            let (p, idx) = project(screens(frosted));
            let ctx = Ctx::new(&p, std::env::temp_dir());
            let root = layout::page_root(&p, idx, &ctx);
            let laid = layout::layout_page(&root, &ctx);
            let mut e = Emitter::new(&ctx, Mode::Web);
            e.emit(&laid, &laid, 0.0, 0.0);
            e.out.len() + e.defs.len()
        };
        let (plain, frosted) = (svg_len(false), svg_len(true));
        assert!(frosted < plain * 3, "{frosted} bytes with backdrop blurs, {plain} without");
    }

    #[test]
    fn backdrop_blur_never_shows_layers_above_it() {
        // The frosted bar lies outside its clipping card: the card must still be walked to
        // reach the bar, where the copy of what is below it stops.
        let (p, idx) = project(vec![
            json!({"type": "frame", "x": 0, "y": 0, "w": 100, "h": 100, "children": [
                {"type": "frame", "x": -500, "y": 0, "w": 50, "h": 50, "backdropBlur": 10}
            ]}),
            json!({"type": "rect", "x": -600, "y": 0, "w": 300, "h": 300, "fill": "#f00"}),
        ]);
        let above = p.pages[idx].children[1]["id"].as_str().unwrap().to_string();
        let ctx = Ctx::new(&p, std::env::temp_dir());
        let root = layout::page_root(&p, idx, &ctx);
        let laid = layout::layout_page(&root, &ctx);
        let mut e = Emitter::new(&ctx, Mode::Web);
        e.emit(&laid, &laid, 0.0, 0.0);
        assert_eq!((e.out + &e.defs).matches(&format!("data-id=\"{above}\"")).count(), 1);
    }

    #[test]
    fn one_layer_is_laid_out_alone_only_when_that_changes_nothing() {
        let (mut p, idx) = project(vec![
            json!({"type": "rect", "x": 0, "y": 0, "w": 500, "h": 50}),
            json!({"type": "frame", "x": 40, "y": 100, "w": 100, "h": 100, "children": [{"type": "rect", "x": 10, "y": 20, "w": 5, "h": 5}]}),
            // Pinned to the right edge of the page, which the other layers size.
            json!({"type": "rect", "right": 0, "y": 300, "w": 100, "h": 10}),
            // As wide as the page, from its main component.
            json!({"of": "Banner", "x": 0, "y": 400}),
        ]);
        let components = p.page_index(Some("Components")).unwrap();
        p.pages[components].children.push(json!({"id": "banner", "type": "frame", "component": "Banner", "w": "fill", "h": 40}));
        let ctx = Ctx::new(&p, std::env::temp_dir());
        let top = |i: usize| p.pages[idx].children[i]["id"].as_str().unwrap().to_string();
        let inner = p.pages[idx].children[1]["children"][0]["id"].as_str().unwrap().to_string();
        assert!(root_for(&p, idx, &ctx, &inner).1);
        assert!(!root_for(&p, idx, &ctx, &top(2)).1);
        assert!(!root_for(&p, idx, &ctx, &top(3)).1);
        for id in [top(0), top(1), inner, top(2), top(3)] {
            let (root, _) = root_for(&p, idx, &ctx, &id);
            let laid = layout::layout_page(&root, &ctx);
            let (l, x, y, ..) = find_with_parent(&laid, &id, 0.0, 0.0).unwrap();
            assert_eq!((x, y, l.w, l.h), laid_size(&p, idx, &id), "{id}");
        }
        assert_eq!(laid_size(&p, idx, &top(2)).0, 400.0);
        assert_eq!(laid_size(&p, idx, &top(3)).2, 500.0);
    }

    #[test]
    fn layers_drawn_from_shared_layouts_are_drawn_as_one_at_a_time() {
        let (mut p, idx) = project(vec![
            json!({"type": "frame", "x": 0, "y": 0, "w": 200, "h": 100, "layout": "row", "children": [
                {"type": "path", "d": "M0 0L10 10L0 10Z", "w": 10, "h": 10, "fill": "#000"},
                {"type": "path", "d": "M0 0L8 8", "w": 8, "h": 8, "stroke": "1 red"}]}),
            // Pinned to the right edge of the page: laid out with the whole page.
            json!({"type": "frame", "right": 0, "y": 200, "w": 50, "h": 50, "children": [{"type": "star", "w": 20, "h": 20}]}),
            // A backdrop blur shows what is below it: laid out with the whole page too.
            json!({"type": "frame", "x": 0, "y": 300, "w": 100, "h": 40, "backdropBlur": 10, "children": [{"type": "line", "w": 30}]}),
            json!({"of": "Icon", "x": 0, "y": 400}),
        ]);
        let components = p.page_index(Some("Components")).unwrap();
        p.pages[components].children.push(json!({"id": "icon", "type": "frame", "component": "Icon", "w": 24, "h": 24, "children": [{"id": "glyph", "type": "path", "d": "M0 0L24 24", "w": 24, "h": 24}]}));
        let kids = |i: usize| -> Vec<String> {
            p.pages[idx].children[i]["children"].as_array().into_iter().flatten().map(|c| c["id"].as_str().unwrap().to_string()).collect()
        };
        let instance = p.pages[idx].children[3]["id"].as_str().unwrap().to_string();
        let mut ids: Vec<String> = (0..3).flat_map(kids).collect();
        ids.extend([format!("{instance}/glyph"), "glyph".into(), "missing".into()]);
        let ctx = Ctx::new(&p, std::env::temp_dir());
        let trees = Trees::new(&p);
        let layouts = Layouts::new(&trees);
        // Twice: the second time from the layouts already made.
        for id in ids.iter().chain(&ids) {
            let alone = node_in(&ctx, &p, id, Mode::Web, None).map(|r| (r.svg, r.bounds));
            let shared = layouts.node(&ctx, id, Mode::Web, None).map(|r| (r.svg, r.bounds));
            assert_eq!(shared, alone, "{id}");
        }
        assert!(layouts.node(&ctx, "missing", Mode::Web, None).is_err());
    }
}
