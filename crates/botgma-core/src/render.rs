//! High-level rendering: page/node -> SVG, SVG -> PNG, outlines with computed geometry.

use crate::layout::{self, Ctx, Laid};
use crate::store::{Project, Store};
use crate::svg::{self, Emitter, Mode};
use crate::text;
use serde_json::{Value, json};
use std::fmt::Write;

pub const CANVAS_BG: &str = "#e8e9ea";

pub struct Rendered {
    pub svg: String,
    /// x, y, w, h in page coordinates.
    pub bounds: (f32, f32, f32, f32),
    pub warnings: Vec<String>,
}

pub fn ctx(store: &Store, p: &Project) -> Ctx {
    Ctx::new(p, store.project_assets(&p.id))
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
    page_view(store, p, page_idx, mode, pad, with_bg).0
}

/// A page's SVG and its viewer titles (see `frames`), from a single layout pass.
pub fn page_view(
    store: &Store,
    p: &Project,
    page_idx: usize,
    mode: Mode,
    pad: f32,
    with_bg: bool,
) -> (Rendered, Vec<Value>) {
    let ctx = ctx(store, p);
    let generated = layout::generated_nodes(p, page_idx);
    let nodes = generated.as_deref().unwrap_or(&p.pages[page_idx].children);
    let root = layout::page_root_from(p, page_idx, &ctx, nodes);
    let laid = layout::layout_page(&root, &ctx);
    let frames = frames_of(&laid, nodes, &p.pages[page_idx]);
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
    let rendered = Rendered {
        svg,
        bounds: vb,
        warnings: finish_warnings(&ctx),
    };
    (rendered, frames)
}

/// Several pages side by side in one view (the app's Screens › All): each page is laid out
/// once and its layers are emitted shifted right of the previous page's, into one SVG — no
/// combined page to lay out again. Returns the render, the frame labels (shifted) and, per
/// page, the ids of its top-level layers. Empty pages take no room.
pub fn side_by_side(store: &Store, p: &Project, pages: &[usize], gap: f32) -> (Rendered, Vec<Value>, Vec<Vec<String>>) {
    let ctx = ctx(store, p);
    let roots: Vec<layout::N> = pages.iter().map(|&i| layout::page_root(p, i, &ctx)).collect();
    let mut e = Emitter::new(&ctx, Mode::Web);
    let (mut frames, mut tops) = (vec![], vec![]);
    let (mut y0, mut y1, mut next) = (f32::MAX, f32::MIN, 0.0f32);
    for (root, &i) in roots.iter().zip(pages) {
        let laid = layout::layout_page(root, &ctx);
        if laid.children.is_empty() {
            tops.push(vec![]);
            continue;
        }
        let (bx, by, bw, bh) = layout::page_bounds(&laid);
        let dx = next - bx;
        // Group positions are relative to their parent: shift the whole page with one group
        // and emit it in its own coordinates.
        let _ = write!(e.out, "<g transform=\"translate({dx} 0)\">");
        for c in &laid.children {
            e.emit(c, &laid, 0.0, 0.0);
        }
        e.out.push_str("</g>");
        for mut f in frames_of(&laid, &p.pages[i].children, &p.pages[i]) {
            f["x"] = json!(f["x"].as_f64().unwrap_or(0.0) + dx as f64);
            frames.push(f);
        }
        tops.push(laid.children.iter().map(|c| c.n.id.clone()).collect());
        (y0, y1) = (y0.min(by), y1.max(by + bh));
        next += bw + gap;
    }
    let vb = if y0 > y1 { (0.0, 0.0, 1.0, 1.0) } else { (0.0, y0, (next - gap).max(1.0), (y1 - y0).max(1.0)) };
    let svg = svg::document(&e, vb, 1.0, None);
    (Rendered { svg, bounds: vb, warnings: finish_warnings(&ctx) }, frames, tops)
}

/// Render one node (and its subtree), cropped to its box.
pub fn node(
    store: &Store,
    p: &Project,
    node_id: &str,
    mode: Mode,
    background: Option<&str>,
) -> Result<Rendered, String> {
    let page_idx = page_holding(p, node_id).ok_or_else(|| format!("node '{node_id}' not found"))?;
    let ctx = ctx(store, p);
    let root = layout::page_root(p, page_idx, &ctx);
    let laid = layout::layout_page(&root, &ctx);
    let (target, ax, ay, px, py) = find_with_parent(&laid, node_id, 0.0, 0.0).ok_or_else(|| {
        format!("node '{node_id}' is not rendered (hidden or inside a hidden parent?)")
    })?;
    let mut e = Emitter::new(&ctx, mode);
    e.emit(target, &laid, px, py);
    // The node is emitted relative to its parent: place it at the parent's absolute position.
    e.out = format!("<g transform=\"translate({px} {py})\">{}</g>", e.out);
    let vb = (ax, ay, target.w.max(1.0), target.h.max(1.0));
    let svg = svg::document(&e, vb, 1.0, background);
    Ok(Rendered {
        svg,
        bounds: vb,
        warnings: finish_warnings(&ctx),
    })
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
    let page_idx = p.page_of(node_id)?;
    let ctx = ctx(store, p);
    let root = layout::page_root(p, page_idx, &ctx);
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
    let mut out = std::collections::HashMap::new();
    let ctx = ctx(store, p);
    for page_idx in 0..p.pages.len() {
        let wanted: Vec<&String> = ids
            .iter()
            .filter(|id| crate::store::find_in(&p.pages[page_idx].children, id).is_some())
            .collect();
        if wanted.is_empty() {
            continue;
        }
        let root = layout::page_root(p, page_idx, &ctx);
        let laid = layout::layout_page(&root, &ctx);
        for id in wanted {
            if let Some((l, ..)) = find_with_parent(&laid, id, 0.0, 0.0) {
                out.insert(id.clone(), (l.w, l.h));
            }
        }
    }
    let _ = text::take_missing();
    out
}

/// Titles for the viewer: scenarios (sections), screens, component sets and variants.
fn frames_of(laid: &Laid, raw: &[Value], page: &crate::store::Page) -> Vec<Value> {
    // Raw nodes by id (sets and variants are looked up for every label).
    fn index<'v>(nodes: &'v [Value], out: &mut std::collections::HashMap<&'v str, &'v Value>) {
        for n in nodes {
            if let Some(id) = n.get("id").and_then(Value::as_str) {
                out.insert(id, n);
            }
            if let Some(kids) = n.get("children").and_then(Value::as_array) {
                index(kids, out);
            }
        }
    }
    let mut by_id = std::collections::HashMap::new();
    index(raw, &mut by_id);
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
            // A section that only says what the view already says ("Screens") gets no title.
            let generic = ["", "screens", "écrans", "ecrans", "components", "composants"].contains(&c.n.name().trim().to_lowercase().as_str());
            if !generic {
                out.push(label("section", c, c.x, c.y, c.n.name().to_string()));
            }
            for k in c.children.iter().filter(|k| k.n.visible() && k.n.ty == crate::model::Ty::Frame) {
                if is_set(&k.n.id) {
                    set_labels(k, c.x + k.x, c.y + k.y, &mut out);
                } else {
                    out.push(label("screen", k, c.x + k.x, c.y + k.y, k.n.name().to_string()));
                }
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
fn page_holding(p: &Project, node_id: &str) -> Option<usize> {
    let root_id = node_id.split('/').next().unwrap_or(node_id);
    p.page_of(node_id).or_else(|| p.page_of(root_id)).or_else(|| {
        (0..p.pages.len()).find(|&i| {
            layout::generated_nodes(p, i).is_some_and(|nodes| crate::store::find_in(&nodes, root_id).is_some())
        })
    })
}

pub fn png(svg: &str, scale: f32) -> Result<Vec<u8>, String> {
    pixmap(svg, scale)?.encode_png().map_err(|e| e.to_string())
}

/// An export of a node (or of a whole page): file content, MIME type and extension.
/// `format`: png | svg | pdf. PNG is rendered at `scale` (2 = retina); SVG and PDF are vectors.
pub fn export(store: &Store, p: &Project, node_id: Option<&str>, page_idx: usize, format: &str, scale: f32) -> Result<(Vec<u8>, &'static str, &'static str), String> {
    let r = match node_id {
        Some(id) => node(store, p, id, Mode::Raster, None)?,
        None => page(store, p, page_idx, Mode::Raster, 0.0, p.pages[page_idx].background.is_some()),
    };
    Ok(match format {
        "svg" => (standalone_svg(&r.svg).into_bytes(), "image/svg+xml", "svg"),
        "pdf" => (pdf(&r.svg)?, "application/pdf", "pdf"),
        _ => (png(&r.svg, scale)?, "image/png", "png"),
    })
}

/// SVG file that stands on its own: images are embedded as data URIs.
pub fn standalone_svg(svg: &str) -> String {
    use base64::Engine;
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(i) = rest.find("href=\"/") {
        out.push_str(&rest[..i + 6]);
        let after = &rest[i + 6..];
        let end = after.find('"').unwrap_or(after.len());
        let path = &after[..end];
        match std::fs::read(path) {
            Ok(bytes) => {
                let mime = match path.rsplit('.').next() {
                    Some("png") => "image/png",
                    Some("jpg") | Some("jpeg") => "image/jpeg",
                    Some("gif") => "image/gif",
                    Some("webp") => "image/webp",
                    Some("svg") => "image/svg+xml",
                    _ => "application/octet-stream",
                };
                out.push_str(&format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)));
            }
            Err(_) => out.push_str(path),
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

/// Vector PDF of an SVG (shapes and text stay vectors, fonts are embedded), at the design's
/// size (1px = 0.75pt).
pub fn pdf(svg: &str) -> Result<Vec<u8>, String> {
    let tree = parse(svg)?;
    let page = svg2pdf::PageOptions { dpi: 96.0 };
    svg2pdf::to_pdf(&tree, svg2pdf::ConversionOptions::default(), page).map_err(|e| format!("pdf error: {e}"))
}

/// SVG tree with the fonts already loaded for the renderer (no new font scan per export).
fn parse(svg: &str) -> Result<resvg::usvg::Tree, String> {
    let mut opts = resvg::usvg::Options::default();
    opts.font_family = text::DEFAULT_FONT.to_string();
    opts.fontdb = text::db();
    resvg::usvg::Tree::from_str(svg, &opts).map_err(|e| format!("svg parse error: {e}"))
}

fn pixmap(svg: &str, scale: f32) -> Result<resvg::tiny_skia::Pixmap, String> {
    let tree = parse(svg)?;
    let size = tree.size();
    let w = (size.width() * scale).ceil().max(1.0) as u32;
    let h = (size.height() * scale).ceil().max(1.0) as u32;
    if (w as u64) * (h as u64) > 120_000_000 {
        return Err(format!("image too large ({w}×{h}); lower the scale"));
    }
    let mut pix = resvg::tiny_skia::Pixmap::new(w, h).ok_or("cannot allocate image")?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pix.as_mut(),
    );
    Ok(pix)
}

// --- outline ---------------------------------------------------------------------------------

fn short(v: &Value, max: usize) -> String {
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
    let root = layout::page_root(p, page_idx, &ctx);
    let laid = layout::layout_page(&root, &ctx);
    let _ = text::take_missing();
    let mut out = String::new();
    let w = Writer { p, raw: &p.pages[page_idx].children, max_depth: depth, props };
    match from {
        Some(id) => {
            let (l, ax, ay, _, _) = find_with_parent(&laid, id, 0.0, 0.0)
                .ok_or_else(|| format!("node '{id}' not found"))?;
            w.node(&mut out, l, ax, ay, 0);
        }
        None => {
            for c in &laid.children {
                w.node(&mut out, c, c.x, c.y, 0);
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
    max_depth: usize,
    props: bool,
}

impl Writer<'_> {
    fn node(&self, out: &mut String, l: &Laid, ax: f32, ay: f32, level: usize) {
        let n = l.n;
        let indent = "  ".repeat(level);
        let raw_node = crate::store::find_in(self.raw, &n.id);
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
        let _ = write!(line, " {}×{} @{},{}", r(l.w), r(l.h), r(ax), r(ay));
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
        out.push_str(&line);
        out.push('\n');
        let is_instance = of.is_some();
        if level + 1 < self.max_depth && !is_instance {
            for c in &l.children {
                self.node(out, c, ax + c.x, ay + c.y, level + 1);
            }
        } else if !l.children.is_empty() && !is_instance {
            let _ = writeln!(out, "{indent}  … {} children", l.children.len());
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

fn r(v: f32) -> String {
    let x = (v * 10.0).round() / 10.0;
    if x == x.trunc() {
        format!("{}", x as i64)
    } else {
        format!("{x}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_values() {
        assert_eq!(compact(&json!({"gap": 16.0, "x": null, "padding": [8.0, 16.5]})), json!({"gap": 16, "padding": [8, 16.5]}));
    }
}
