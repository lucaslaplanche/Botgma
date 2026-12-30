//! Turns stored JSON nodes into a positioned tree: expands component instances, applies
//! typography styles, then runs the auto-layout (flex / grid / absolute) pass.

use crate::components::{self, Library};
use crate::model::*;
use crate::store::{Collection, Project};
use crate::text::{self, LineHeight, RunStyle, TextLayout};
use crate::vars::{Modes, Vars};
use serde_json::{Map, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

/// Warnings kept per render: past them, a render says nothing more.
const MAX_WARNINGS: usize = 50;

pub struct Ctx {
    /// Maquette id (images are served from its folder).
    pub project: String,
    pub variables: Vec<Collection>,
    pub text_styles: BTreeMap<String, Value>,
    pub components: Library,
    pub assets_dir: PathBuf,
    /// Where resized copies of the maquette's images are kept (`render::resized_file`), for
    /// raster renders; none, the originals.
    pub image_cache: Option<PathBuf>,
    pub warnings: RefCell<Vec<String>>,
    /// Text styles already checked for problems (`text_style_warnings`).
    checked_styles: RefCell<HashSet<String>>,
    /// Image files of the maquette and their size ([`image_size`]).
    image_sizes: RefCell<HashMap<String, Option<(f32, f32)>>>,
}

impl Ctx {
    pub fn new(p: &Project, assets_dir: PathBuf) -> Ctx {
        Ctx {
            project: p.id.clone(),
            variables: p.variables.clone(),
            text_styles: p.styles.text.clone(),
            components: p.components(),
            assets_dir,
            image_cache: None,
            warnings: RefCell::new(vec![]),
            checked_styles: RefCell::new(HashSet::new()),
            image_sizes: RefCell::default(),
        }
    }
    pub fn warn(&self, msg: String) {
        let mut w = self.warnings.borrow_mut();
        if !w.contains(&msg) && w.len() < MAX_WARNINGS {
            w.push(msg);
        }
    }

    /// [`Ctx::warn`] of a message made only when there is room for it (`msg` may search).
    pub fn warn_with(&self, msg: impl FnOnce() -> String) {
        if self.warnings.borrow().len() < MAX_WARNINGS {
            self.warn(msg());
        }
    }
    /// Warns about the problems of text style `name` the first time a text uses it.
    fn check_text_style(&self, name: &str) {
        let Some(style) = self.text_styles.get(name) else { return };
        if self.checked_styles.borrow().contains(name) {
            return;
        }
        self.checked_styles.borrow_mut().insert(name.to_string());
        for w in text_style_warnings(name, style) {
            self.warn(w);
        }
    }
}

/// A resolved node (instances expanded, styles merged).
pub struct N {
    pub id: String,
    pub ty: Ty,
    pub p: Props,
    pub children: Vec<N>,
}

impl N {
    pub fn str(&self, k: &str) -> Option<&str> {
        self.p.get(k).and_then(Value::as_str)
    }
    pub fn num(&self, k: &str) -> Option<f32> {
        self.p.get(k).and_then(as_num)
    }
    pub fn bool(&self, k: &str) -> bool {
        self.p.get(k).and_then(Value::as_bool).unwrap_or(false)
    }
    pub fn visible(&self) -> bool {
        self.p
            .get("visible")
            .and_then(Value::as_bool)
            .unwrap_or(true)
    }
    pub fn name(&self) -> &str {
        self.str("name").unwrap_or("")
    }
    pub fn layout_kind(&self) -> Option<&'static str> {
        layout_kind(&self.p, self.ty)
    }
    pub fn dim_w(&self) -> Dim {
        parse_dim(self.p.get("w")).unwrap_or_else(|| default_dim(self.ty, &self.p, true))
    }
    pub fn dim_h(&self) -> Dim {
        parse_dim(self.p.get("h")).unwrap_or_else(|| default_dim(self.ty, &self.p, false))
    }
}

/// Auto-layout of a node: "row", "column" or "grid", from `layout` and its aliases; a frame
/// with `columns` and no `layout` is a grid. None: children at fixed positions.
pub fn layout_kind(p: &Props, ty: Ty) -> Option<&'static str> {
    match p.get("layout") {
        Some(Value::String(s)) => match s.as_str() {
            "row" | "horizontal" | "h" | "x" => Some("row"),
            "column" | "col" | "vertical" | "v" | "y" => Some("column"),
            "grid" => Some("grid"),
            _ => None,
        },
        _ if p.contains_key("columns") && ty == Ty::Frame => Some("grid"),
        _ => None,
    }
}

/// Width (`horizontal`) or height of a node that does not set it: an icon its `size` (24),
/// a shape 100, a line 100 wide; anything else hugs its content.
pub fn default_dim(ty: Ty, p: &Props, horizontal: bool) -> Dim {
    match ty {
        Ty::Icon => Dim::Fixed(p.get("size").and_then(as_num).unwrap_or(24.0)),
        Ty::Rect | Ty::Ellipse | Ty::Polygon | Ty::Star => Dim::Fixed(100.0),
        Ty::Line if horizontal && !p.contains_key("x2") => Dim::Fixed(100.0),
        _ => Dim::Hug,
    }
}

// ---------------------------------------------------------------------------------------------
// Build: JSON -> N (instances expanded, styles merged, variables resolved for the modes in
// effect at each node)

/// Keys whose values are identifiers, never variable references.
const NO_VARS: &[&str] = &[
    "id",
    "name",
    "component",
    "note",
    "textStyle",
    "of",
    "overrides",
    "props",
    "variant",
    "modes",
];

/// `styles`: the text styles as they apply on the page (its device's overrides); `nesting`: the
/// components being expanded around this node (`components::Nesting`).
fn build_node(
    v: &Value,
    ctx: &Ctx,
    vars: &Vars,
    modes: &Modes,
    styles: &PageStyles,
    nesting: &mut components::Nesting,
) -> Option<N> {
    let obj = v.as_object()?;
    let id = obj
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("?")
        .to_string();
    let ty_name = node_type(obj);
    if ty_name == "instance" {
        let of = obj.get("of").and_then(Value::as_str).unwrap_or("");
        if !nesting.enter(components::component_of(of, &ctx.components), &id, &mut |w| ctx.warn(w)) {
            return None;
        }
        let expanded = components::expand(obj, &id, &ctx.components, &mut |w| ctx.warn(w));
        let n = expanded.as_ref().map(|root| build_node(root, ctx, vars, modes, styles, nesting));
        nesting.leave();
        return match n {
            Some(n) => n,
            None => {
                ctx.warn(format!("{id}: component '{of}' not found"));
                let mut p = Map::new();
                for k in ["x", "y", "w", "h", "name"] {
                    if let Some(v) = obj.get(k) {
                        p.insert(k.into(), v.clone());
                    }
                }
                p.insert("fill".into(), "#ff00ff22".into());
                p.insert("stroke".into(), "1 dashed #ff00ff".into());
                Some(N {
                    id,
                    ty: Ty::Rect,
                    p,
                    children: vec![],
                })
            }
        };
    }
    // A main component shows its props' default values (its layers hold "{prop}" placeholders).
    if let Some(name) = obj.get("component").and_then(Value::as_str)
        && let Some(defaults) = obj.get("props").and_then(Value::as_object)
    {
        // Its own instances inside it are a cycle too.
        if !nesting.enter(name, &id, &mut |w| ctx.warn(w)) {
            return None;
        }
        let mut filled = v.clone();
        // Its own props too ("fill": "{bg}"), as an instance's (components::expand).
        if let Some(o) = filled.as_object_mut() {
            o.remove("props");
        }
        components::fill_placeholders(&mut filled, defaults);
        let n = build_node(&filled, ctx, vars, modes, styles, nesting);
        nesting.leave();
        return n;
    }
    // Copied without its children, built below.
    let mut p = components::without_children(obj);
    let ty = Ty::parse(&ty_name).unwrap_or_else(|| {
        ctx.warn(format!("{id}: unknown type '{ty_name}', drawn as rect"));
        Ty::Rect
    });
    match ty_name.as_str() {
        "triangle" if !p.contains_key("sides") => {
            p.insert("sides".into(), 3.into());
        }
        "arrow" if !p.contains_key("arrow") => {
            p.insert("arrow".into(), "end".into());
        }
        "section" => {
            // Sections group screens on the canvas: no background, the viewer shows their title.
            for k in ["fill", "stroke", "shadow"] {
                p.remove(k);
            }
            p.entry("clip").or_insert(false.into());
        }
        _ => {}
    }

    // Variable modes chosen on this node apply to its whole subtree.
    let mut local_modes;
    let modes = match p.get("modes").and_then(Value::as_object) {
        Some(m) if !m.is_empty() => {
            local_modes = modes.clone();
            for (c, mode) in m {
                if let Some(mode) = mode.as_str() {
                    local_modes.insert(c.to_ascii_lowercase(), mode.to_string());
                }
            }
            &local_modes
        }
        _ => modes,
    };

    if ty == Ty::Text {
        apply_text_style(&mut p, ctx, &id, styles);
    }
    for (k, v) in p.iter_mut() {
        if !NO_VARS.contains(&k.as_str()) {
            let mut unknown = vec![];
            vars.unknown_refs(v, &mut unknown);
            for u in unknown {
                if k != "text" && k != "spans" {
                    ctx.warn(format!("{id}: unknown variable '${u}' in {k}"));
                }
            }
            vars.apply(v, modes);
        }
    }
    let children = match obj.get("children") {
        Some(Value::Array(kids)) => kids
            .iter()
            .filter_map(|k| build_node(k, ctx, vars, modes, styles, nesting))
            .collect(),
        _ => vec![],
    };
    Some(N {
        id,
        ty,
        p,
        children,
    })
}

/// Keys of a text style that hold the props of a larger screen, smallest first: the device
/// pages above mobile (`{"size":28,"tablet":{"size":36},"desktop":{"size":48}}`).
pub fn style_devices() -> impl Iterator<Item = &'static str> {
    crate::vars::devices().filter(|d| crate::vars::breakpoint(d).is_some())
}

/// A text style as it applies on a page of `device`: its own props, then, mobile first as in
/// CSS media queries, the overrides of each device up to that one (Desktop gets tablet's too).
pub fn text_style_for(style: &Map<String, Value>, device: Option<&str>) -> Map<String, Value> {
    let mut out = Map::new();
    extend_text_style(&mut out, style, device);
    out
}

/// Adds `style` as it applies on a page of `device` to `out` (see [`text_style_for`]).
fn extend_text_style(out: &mut Map<String, Value>, style: &Map<String, Value>, device: Option<&str>) {
    let rank = device.and_then(crate::vars::device_rank).unwrap_or(0);
    let devices: Vec<&str> = style_devices().collect();
    for (k, v) in style.iter().filter(|(k, _)| !devices.contains(&k.as_str())) {
        out.insert(k.clone(), v.clone());
    }
    for d in devices.iter().filter(|d| crate::vars::device_rank(d).is_some_and(|r| r <= rank)) {
        if let Some(Value::Object(o)) = style.get(*d) {
            for (k, v) in o {
                out.insert(k.clone(), v.clone());
            }
        }
    }
}

/// What a text gets from its styles on a page of `device`: the `default` style, then style
/// `name`, each as it applies there. The text's own props win over these.
pub fn effective_text_style(styles: &BTreeMap<String, Value>, name: Option<&str>, device: Option<&str>) -> Map<String, Value> {
    let mut out = Map::new();
    for s in std::iter::once("default").chain(name) {
        if let Some(Value::Object(o)) = styles.get(s) {
            extend_text_style(&mut out, o, device);
        }
    }
    out
}

/// Problems in a text style: unknown props, and device overrides that are not objects of props.
pub fn text_style_warnings(name: &str, style: &Value) -> Vec<String> {
    let Some(o) = style.as_object() else {
        return vec![format!("text style '{name}' must be an object")];
    };
    let devices: Vec<&str> = style_devices().collect();
    let mut out = vec![];
    let unknown: Vec<String> = unknown_keys(o).into_iter().filter(|k| !devices.contains(&k.as_str())).collect();
    if !unknown.is_empty() {
        out.push(format!("text style '{name}': unknown props {} (ignored)", unknown.join(", ")));
    }
    for d in devices {
        match o.get(d) {
            None => {}
            Some(Value::Object(props)) => {
                let unknown = unknown_keys(props);
                if !unknown.is_empty() {
                    out.push(format!("text style '{name}': unknown props {} in {d} (ignored)", unknown.join(", ")));
                }
                // The exported text utility only carries the props its base sets: a value set
                // for one device alone would be lost in code.
                let unset: Vec<&str> = crate::tokens_export::TEXT_PROPS
                    .iter()
                    .map(|(k, _)| *k)
                    .filter(|k| props.contains_key(*k) && !o.contains_key(*k))
                    .collect();
                if !unset.is_empty() {
                    out.push(format!("text style '{name}': {} set in {d} only: give the style a base value too, or the exported class drops it", unset.join(", ")));
                }
            }
            Some(_) => out.push(format!("text style '{name}': {d} must be an object of props, e.g. {{\"size\":36}}")),
        }
    }
    out
}

/// The text styles as they apply on one page, resolved once for its device: the `default`
/// style alone, and each style over it (see [`effective_text_style`]).
struct PageStyles {
    default: Map<String, Value>,
    named: HashMap<String, Map<String, Value>>,
}

impl PageStyles {
    fn new(styles: &BTreeMap<String, Value>, device: Option<&str>) -> PageStyles {
        PageStyles {
            default: effective_text_style(styles, None, device),
            named: styles.keys().map(|n| (n.clone(), effective_text_style(styles, Some(n), device))).collect(),
        }
    }
}

fn apply_text_style(p: &mut Props, ctx: &Ctx, id: &str, styles: &PageStyles) {
    let name = p.get("textStyle").and_then(Value::as_str);
    if let Some(n) = name.filter(|n| !ctx.text_styles.contains_key(*n)) {
        ctx.warn(format!("{id}: unknown textStyle '{n}'"));
    }
    ctx.check_text_style("default");
    if let Some(n) = name {
        ctx.check_text_style(n);
    }
    // Later styles win, node props win over all.
    let merged = name.and_then(|n| styles.named.get(n)).unwrap_or(&styles.default);
    for (k, v) in merged {
        if !p.contains_key(k) {
            p.insert(k.clone(), v.clone());
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Layout: N -> Laid

/// Cheap to clone: children and text are shared (see [`Pass`]).
#[derive(Clone)]
pub struct Laid<'a> {
    pub n: &'a N,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub children: Rc<[Laid<'a>]>,
    pub text: Option<Rc<TextLayout>>,
    /// Start/end points for lines, relative to the box.
    pub line: Option<(f32, f32, f32, f32)>,
}

fn fixed(d: Dim, parent: Option<f32>) -> Option<f32> {
    match d {
        Dim::Fixed(v) => Some(v),
        Dim::Pct(p) => parent.map(|v| v * p),
        _ => None,
    }
}

fn clamp_dim(n: &N, v: f32, horizontal: bool) -> f32 {
    let (min, max) = if horizontal {
        ("minW", "maxW")
    } else {
        ("minH", "maxH")
    };
    let mut v = v.max(0.0);
    if let Some(m) = n.num(max) {
        v = v.min(m);
    }
    if let Some(m) = n.num(min) {
        v = v.max(m);
    }
    v
}

/// One layout pass over a tree: the context and every box computed so far. A box depends
/// only on its node and the size imposed on it, and parents lay a child out more than once
/// (a hug group measures its children then places them, a grid measures its tracks): without
/// reuse, nested groups and grids cost 2^depth.
struct Pass<'a, 'c> {
    ctx: &'c Ctx,
    done: RefCell<HashMap<BoxKey, Laid<'a>>>,
}

/// A node and the width and height imposed on it (f32 bits).
type BoxKey = (*const N, Option<u32>, Option<u32>);

fn compute<'a>(n: &'a N, iw: Option<f32>, ih: Option<f32>, pass: &Pass<'a, '_>) -> Laid<'a> {
    let key = (std::ptr::from_ref(n), iw.map(f32::to_bits), ih.map(f32::to_bits));
    if let Some(l) = pass.done.borrow().get(&key) {
        return l.clone();
    }
    let l = compute_new(n, iw, ih, pass);
    pass.done.borrow_mut().insert(key, l.clone());
    l
}

fn compute_new<'a>(n: &'a N, iw: Option<f32>, ih: Option<f32>, pass: &Pass<'a, '_>) -> Laid<'a> {
    let ctx = pass.ctx;
    let w0 = iw
        .or_else(|| fixed(n.dim_w(), None))
        .map(|v| clamp_dim(n, v, true));
    let h0 = ih
        .or_else(|| fixed(n.dim_h(), None))
        .map(|v| clamp_dim(n, v, false));
    let mut laid = Laid {
        n,
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
        children: Rc::from([]),
        text: None,
        line: None,
    };
    match n.ty {
        Ty::Text => {
            let tl = text_layout(n, w0, ctx);
            laid.w = w0.unwrap_or(tl.width);
            laid.h = h0.unwrap_or(tl.height);
            laid.text = Some(Rc::new(tl));
        }
        Ty::Frame if n.layout_kind().is_some() => {
            let grid = n.layout_kind() == Some("grid");
            let run = |w: Option<f32>, h: Option<f32>| {
                if grid {
                    grid_layout(n, w, pass)
                } else {
                    flex_layout(n, w, h, pass)
                }
            };
            let (mut kids, mut cw, mut ch) = run(w0, h0);
            laid.w = w0.unwrap_or(clamp_dim(n, cw, true));
            // A hug frame narrowed by maxW lays its content out again at that width: its texts
            // wrap there and its height follows their lines.
            if w0.is_none() && laid.w < cw - 0.01 {
                (kids, cw, ch) = run(Some(laid.w), h0);
            }
            laid.h = h0.unwrap_or(clamp_dim(n, ch, false));
            // A hug frame grown by minW/minH lays its content out again in the
            // larger box, so justify/align and fill children use that space.
            let grown_w = w0.is_none() && laid.w > cw + 0.01;
            let grown_h = h0.is_none() && laid.h > ch + 0.01;
            if grown_w || grown_h {
                kids = run(Some(laid.w), Some(laid.h)).0;
            }
            // Absolute children inside an auto-layout frame.
            let (w, h) = (laid.w, laid.h);
            kids.extend(
                n.children
                    .iter()
                    .filter(|c| c.visible() && c.bool("absolute"))
                    .map(|c| place_abs(c, w, h, pass)),
            );
            // Keep the authored z-order.
            let order: HashMap<*const N, usize> =
                n.children.iter().enumerate().map(|(i, c)| (std::ptr::from_ref(c), i)).collect();
            kids.sort_by_key(|l| order.get(&std::ptr::from_ref(l.n)).copied().unwrap_or(0));
            laid.children = kids.into();
        }
        Ty::Frame | Ty::Group | Ty::Boolean | Ty::Page => {
            let (kids, cw, ch) = abs_layout(n, w0, h0, pass);
            let empty_default = if n.children.is_empty() && n.ty == Ty::Frame {
                100.0
            } else {
                0.0
            };
            laid.w = w0.unwrap_or(if kids.is_empty() { empty_default } else { cw });
            laid.h = h0.unwrap_or(if kids.is_empty() { empty_default } else { ch });
            laid.children = kids.into();
        }
        _ => {
            // The natural size only when a side is not set: it can open an image file.
            let (w, h) = match (w0, h0) {
                (Some(w), Some(h)) => (w, h),
                (w0, h0) => {
                    let (nw, nh) = natural_size(n, ctx);
                    match (w0, h0) {
                        (Some(w), None) if nw > 0.0 && keeps_ratio(n) => (w, w * nh / nw),
                        (None, Some(h)) if nh > 0.0 && keeps_ratio(n) => (h * nw / nh, h),
                        (w, h) => (w.unwrap_or(nw), h.unwrap_or(nh)),
                    }
                }
            };
            laid.w = w;
            laid.h = h;
            if n.ty == Ty::Line {
                laid.line = Some(line_points(n, w, h));
            }
        }
    }
    laid
}

fn keeps_ratio(n: &N) -> bool {
    matches!(n.ty, Ty::Image | Ty::Svg | Ty::Icon | Ty::Path)
}

fn line_points(n: &N, w: f32, h: f32) -> (f32, f32, f32, f32) {
    match (n.num("x2"), n.num("y2")) {
        (None, None) => (0.0, h / 2.0, w, h / 2.0),
        (x2, y2) => {
            let x1 = n.num("x").unwrap_or(0.0);
            let y1 = n.num("y").unwrap_or(0.0);
            let x2 = x2.unwrap_or(x1);
            let y2 = y2.unwrap_or(y1);
            let (mx, my) = (x1.min(x2), y1.min(y2));
            (x1 - mx, y1 - my, x2 - mx, y2 - my)
        }
    }
}

/// Intrinsic size of leaf nodes.
fn natural_size(n: &N, ctx: &Ctx) -> (f32, f32) {
    match n.ty {
        Ty::Image => match n.str("src") {
            Some(src) => image_size(src, ctx).unwrap_or((200.0, 150.0)),
            None => (200.0, 150.0),
        },
        Ty::Svg => n.str("svg").and_then(svg_size).unwrap_or((24.0, 24.0)),
        Ty::Path => {
            if let Some(vb) = n.p.get("viewBox").and_then(parse_viewbox) {
                return (vb[2], vb[3]);
            }
            let (_, _, maxx, maxy) = n.str("d").map(path_bbox).unwrap_or((0.0, 0.0, 24.0, 24.0));
            (maxx.max(1.0), maxy.max(1.0))
        }
        Ty::Line => {
            let (x1, y1, x2, y2) = line_points(n, 100.0, 0.0);
            ((x2 - x1).abs(), (y2 - y1).abs())
        }
        Ty::Icon => {
            let s = n.num("size").unwrap_or(24.0);
            (s, s)
        }
        _ => (100.0, 100.0),
    }
}

/// The size of an image of the maquette, read once per file and render.
pub fn image_size(src: &str, ctx: &Ctx) -> Option<(f32, f32)> {
    let file = crate::store::asset_file(src)?;
    if let Some(size) = ctx.image_sizes.borrow().get(file) {
        return *size;
    }
    let path = ctx.assets_dir.join(file);
    let size = if crate::render::mime(file) == "image/svg+xml" {
        std::fs::read_to_string(path).ok().and_then(|s| svg_size(&s))
    } else {
        imagesize::size(path).ok().map(|size| (size.width as f32, size.height as f32))
    };
    ctx.image_sizes.borrow_mut().insert(file.to_string(), size);
    size
}

pub fn parse_viewbox(v: &Value) -> Option<[f32; 4]> {
    let nums: Vec<f32> = match v {
        Value::Array(a) => a.iter().filter_map(as_num).collect(),
        Value::String(s) => s
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter_map(finite)
            .collect(),
        _ => return None,
    };
    (nums.len() == 4).then(|| [nums[0], nums[1], nums[2], nums[3]])
}

/// Size of a raw SVG document from its width/height or viewBox.
pub fn svg_size(svg: &str) -> Option<(f32, f32)> {
    let doc = resvg::usvg::roxmltree::Document::parse(svg).ok()?;
    let root = doc.root_element();
    let num = |a: &str| root.attribute(a).and_then(as_num_str);
    if let (Some(w), Some(h)) = (num("width"), num("height")) {
        return Some((w, h));
    }
    let vb = parse_viewbox(&Value::String(root.attribute("viewBox")?.to_string()))?;
    Some((vb[2], vb[3]))
}

/// Bounding box of path data (control points included, good enough for layout).
pub fn path_bbox(d: &str) -> (f32, f32, f32, f32) {
    let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let mut add = |x: f64, y: f64| {
        b.0 = b.0.min(x as f32);
        b.1 = b.1.min(y as f32);
        b.2 = b.2.max(x as f32);
        b.3 = b.3.max(y as f32);
    };
    for seg in svgtypes::SimplifyingPathParser::from(d).flatten() {
        use svgtypes::SimplePathSegment as S;
        match seg {
            S::MoveTo { x, y } | S::LineTo { x, y } => add(x, y),
            S::CurveTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => {
                add(x1, y1);
                add(x2, y2);
                add(x, y)
            }
            S::Quadratic { x1, y1, x, y } => {
                add(x1, y1);
                add(x, y)
            }
            S::ClosePath => {}
        }
    }
    if b.0 > b.2 { (0.0, 0.0, 0.0, 0.0) } else { b }
}

// --- absolute containers ---------------------------------------------------------------------

fn abs_layout<'a>(
    n: &'a N,
    w0: Option<f32>,
    h0: Option<f32>,
    pass: &Pass<'a, '_>,
) -> (Vec<Laid<'a>>, f32, f32) {
    let kids: Vec<&N> = n.children.iter().filter(|c| c.visible()).collect();
    // Hug size comes from children that are not anchored to the right/bottom/center.
    let (mut cw, mut ch): (f32, f32) = (0.0, 0.0);
    if w0.is_none() || h0.is_none() {
        for c in &kids {
            let l = place_abs(c, w0.unwrap_or(0.0), h0.unwrap_or(0.0), pass);
            if c.p
                .get("x")
                .map(|v| v.is_number())
                .unwrap_or(!c.p.contains_key("right"))
            {
                cw = cw.max(l.x + l.w);
            }
            if c.p
                .get("y")
                .map(|v| v.is_number())
                .unwrap_or(!c.p.contains_key("bottom"))
            {
                ch = ch.max(l.y + l.h);
            }
        }
    }
    let pw = w0.unwrap_or(cw);
    let ph = h0.unwrap_or(ch);
    let laid = kids.iter().map(|c| place_abs(c, pw, ph, pass)).collect();
    (laid, cw, ch)
}

fn place_abs<'a>(c: &'a N, pw: f32, ph: f32, pass: &Pass<'a, '_>) -> Laid<'a> {
    let left = c
        .num("x")
        .filter(|_| c.p.get("x").map(|v| v.is_number()).unwrap_or(false));
    let top = c
        .num("y")
        .filter(|_| c.p.get("y").map(|v| v.is_number()).unwrap_or(false));
    let right = c.num("right");
    let bottom = c.num("bottom");
    let iw = match c.dim_w() {
        Dim::Fill(_) => Some((pw - left.unwrap_or(0.0) - right.unwrap_or(0.0)).max(0.0)),
        d => fixed(d, Some(pw)),
    };
    let ih = match c.dim_h() {
        Dim::Fill(_) => Some((ph - top.unwrap_or(0.0) - bottom.unwrap_or(0.0)).max(0.0)),
        d => fixed(d, Some(ph)),
    };
    let mut l = compute(c, iw, ih, pass);
    l.x = anchor(c.p.get("x"), right, pw, l.w);
    l.y = anchor(c.p.get("y"), bottom, ph, l.h);
    if c.ty == Ty::Line && (c.p.contains_key("x2") || c.p.contains_key("y2")) {
        let x1 = c.num("x").unwrap_or(0.0);
        let y1 = c.num("y").unwrap_or(0.0);
        l.x = x1.min(c.num("x2").unwrap_or(x1));
        l.y = y1.min(c.num("y2").unwrap_or(y1));
    }
    l
}

fn anchor(v: Option<&Value>, end: Option<f32>, parent: f32, size: f32) -> f32 {
    match v {
        Some(v @ Value::Number(_)) => as_num(v).unwrap_or(0.0),
        Some(Value::String(s)) if s == "center" => (parent - size) / 2.0,
        Some(Value::String(s)) if s == "right" || s == "bottom" || s == "end" => parent - size,
        Some(Value::String(s)) if s.ends_with('%') => {
            finite(s.trim_end_matches('%')).unwrap_or(0.0) / 100.0 * parent
        }
        Some(Value::String(s)) => as_num_str(s).unwrap_or(0.0),
        _ => match end {
            Some(r) => parent - size - r,
            None => 0.0,
        },
    }
}

// --- flex ------------------------------------------------------------------------------------

/// Where auto-layout children sit on the cross axis (`align`, `alignSelf`).
#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Start,
    Center,
    End,
    Stretch,
}

/// `align` / `alignSelf` and their aliases; None for another value (drawn as start).
pub fn align_of(s: &str) -> Option<Align> {
    Some(match s {
        "start" | "top" | "left" | "flex-start" => Align::Start,
        "center" | "middle" => Align::Center,
        "end" | "bottom" | "right" | "flex-end" => Align::End,
        "stretch" | "fill" => Align::Stretch,
        _ => return None,
    })
}

fn parse_align_items(s: Option<&str>) -> Align {
    s.and_then(align_of).unwrap_or(Align::Start)
}

/// How auto-layout children share the main axis (`justify`).
#[derive(Clone, Copy, PartialEq)]
pub enum Justify {
    Start,
    Center,
    End,
    Between,
    Around,
    Evenly,
}

/// `justify` and its aliases; None for another value (drawn as start).
pub fn justify_of(s: &str) -> Option<Justify> {
    Some(match s {
        "start" | "left" | "top" | "flex-start" => Justify::Start,
        "center" | "middle" => Justify::Center,
        "end" | "right" | "bottom" | "flex-end" => Justify::End,
        "between" | "space-between" => Justify::Between,
        "around" | "space-around" => Justify::Around,
        "evenly" | "space-evenly" => Justify::Evenly,
        _ => return None,
    })
}

fn flex_layout<'a>(
    n: &'a N,
    w0: Option<f32>,
    h0: Option<f32>,
    pass: &Pass<'a, '_>,
) -> (Vec<Laid<'a>>, f32, f32) {
    let row = n.layout_kind() == Some("row");
    let pad = parse_box(n.p.get("padding"));
    let (ps, pe, cs, ce) = if row {
        (pad[3], pad[1], pad[0], pad[2])
    } else {
        (pad[0], pad[2], pad[3], pad[1])
    };
    let main0 = if row { w0 } else { h0 };
    let cross0 = if row { h0 } else { w0 };
    let inner_main = main0.map(|m| (m - ps - pe).max(0.0));
    let inner_cross = cross0.map(|c| (c - cs - ce).max(0.0));
    let auto_gap = n.str("gap") == Some("auto");
    let gap = n
        .num(if row { "colGap" } else { "rowGap" })
        .or(n.num("gap"))
        .unwrap_or(0.0);
    let cross_gap = n
        .num(if row { "rowGap" } else { "colGap" })
        .or(n.num("gap"))
        .unwrap_or(0.0);
    let wrap = n.bool("wrap") && inner_main.is_some();
    let align = parse_align_items(n.str("align"));
    let justify = if auto_gap {
        Justify::Between
    } else {
        n.str("justify").and_then(justify_of).unwrap_or(Justify::Start)
    };

    let items: Vec<&N> = n
        .children
        .iter()
        .filter(|c| c.visible() && !c.bool("absolute"))
        .collect();
    let main_dim = |c: &N| if row { c.dim_w() } else { c.dim_h() };
    let cross_dim = |c: &N| if row { c.dim_h() } else { c.dim_w() };
    let item_align = |c: &N| match c.str("alignSelf") {
        Some(s) => parse_align_items(Some(s)),
        None => align,
    };
    let cross_imposed = |c: &N| match cross_dim(c) {
        Dim::Fixed(v) => Some(v),
        Dim::Pct(p) => inner_cross.map(|ic| ic * p),
        Dim::Fill(_) => inner_cross,
        Dim::Hug if item_align(c) == Align::Stretch && !wrap => inner_cross,
        Dim::Hug => None,
    };
    let to_wh =
        |main: Option<f32>, cross: Option<f32>| if row { (main, cross) } else { (cross, main) };
    let main_of = |l: &Laid| if row { l.w } else { l.h };
    let cross_of = |l: &Laid| if row { l.h } else { l.w };

    let mut laid: Vec<Option<Laid<'a>>> = items.iter().map(|_| None).collect();
    let grows: Vec<Option<f32>> = items
        .iter()
        .map(|c| match main_dim(c) {
            Dim::Fill(g) if inner_main.is_some() && !wrap => Some(g.max(0.0)),
            _ => None,
        })
        .collect();
    for (i, c) in items.iter().enumerate() {
        if grows[i].is_none() {
            let main_imp = fixed(main_dim(c), inner_main);
            let (w, h) = to_wh(main_imp, cross_imposed(c));
            laid[i] = Some(compute(c, w, h, pass));
        }
    }
    let used: f32 =
        laid.iter().flatten().map(&main_of).sum::<f32>() + gap * (items.len().max(1) - 1) as f32;
    let total_grow: f32 = grows.iter().flatten().sum();
    let remaining = (inner_main.unwrap_or(0.0) - used).max(0.0);
    let mut laid: Vec<Laid<'a>> = items
        .iter()
        .zip(laid)
        .zip(&grows)
        .map(|((c, l), g)| match (l, g) {
            (Some(l), _) => l,
            // A fill child: its share of the room left (none when every grow is 0, "fill:0").
            (None, g) => {
                let share = if total_grow > 0.0 { remaining * g.unwrap_or(0.0) / total_grow } else { 0.0 };
                let (w, h) = to_wh(Some(share), cross_imposed(c));
                compute(c, w, h, pass)
            }
        })
        .collect();

    // Break into lines.
    let mut lines: Vec<Vec<usize>> = vec![vec![]];
    let mut line_main = 0.0;
    for (i, item) in laid.iter().enumerate() {
        let m = main_of(item);
        let cur = lines.last_mut().unwrap();
        if wrap && !cur.is_empty() && line_main + gap + m > inner_main.unwrap() + 0.01 {
            lines.push(vec![i]);
            line_main = m;
        } else {
            line_main += if cur.is_empty() { m } else { gap + m };
            cur.push(i);
        }
    }

    let single = lines.len() == 1;
    let mut cross_cursor = 0.0;
    let mut content_main: f32 = 0.0;
    for line in &lines {
        let mut line_cross = line.iter().map(|&i| cross_of(&laid[i])).fold(0.0, f32::max);
        if single
            && !wrap
            && let Some(ic) = inner_cross
        {
            line_cross = ic;
        }
        // Stretch items whose cross size was unknown during the first pass.
        for &i in line {
            let c = items[i];
            let stretch = matches!(cross_dim(c), Dim::Fill(_))
                || (matches!(cross_dim(c), Dim::Hug) && item_align(c) == Align::Stretch);
            if stretch && (cross_of(&laid[i]) - line_cross).abs() > 0.01 {
                let (w, h) = to_wh(Some(main_of(&laid[i])), Some(line_cross));
                laid[i] = compute(c, w, h, pass);
            }
        }
        let k = line.len() as f32;
        let used: f32 =
            line.iter().map(|&i| main_of(&laid[i])).sum::<f32>() + gap * (k - 1.0).max(0.0);
        let free = inner_main.map(|m| m - used).unwrap_or(0.0);
        let (mut pos, spacing) = match justify {
            Justify::Center => (free / 2.0, gap),
            Justify::End => (free, gap),
            Justify::Between if k > 1.0 => (0.0, gap + free / (k - 1.0)),
            Justify::Around => (free / k / 2.0, gap + free / k),
            Justify::Evenly => (free / (k + 1.0), gap + free / (k + 1.0)),
            Justify::Start | Justify::Between => (0.0, gap),
        };
        content_main = content_main.max(used);
        for &i in line {
            let ic = cross_of(&laid[i]);
            let off = match item_align(items[i]) {
                Align::Center => (line_cross - ic) / 2.0,
                Align::End => line_cross - ic,
                _ => 0.0,
            };
            let (mx, cy) = (ps + pos, cs + cross_cursor + off);
            if row {
                laid[i].x = mx;
                laid[i].y = cy;
            } else {
                laid[i].x = cy;
                laid[i].y = mx;
            }
            pos += main_of(&laid[i]) + spacing;
        }
        cross_cursor += line_cross + cross_gap;
    }
    let content_cross = (cross_cursor - cross_gap).max(0.0);
    let (cm, cc) = (content_main + ps + pe, content_cross + cs + ce);
    if row { (laid, cm, cc) } else { (laid, cc, cm) }
}

// --- grid ------------------------------------------------------------------------------------

enum Track {
    Px(f32),
    Fr(f32),
    Auto,
}

fn grid_layout<'a>(n: &'a N, w0: Option<f32>, pass: &Pass<'a, '_>) -> (Vec<Laid<'a>>, f32, f32) {
    let pad = parse_box(n.p.get("padding"));
    let col_gap = n.num("colGap").or(n.num("gap")).unwrap_or(0.0);
    let row_gap = n.num("rowGap").or(n.num("gap")).unwrap_or(0.0);
    let tracks: Vec<Track> = match n.p.get("columns") {
        // An empty list falls back to the default two columns below.
        Some(Value::Array(a)) if !a.is_empty() => a
            .iter()
            .map(|t| match t {
                Value::String(s) if s.ends_with("fr") => {
                    Track::Fr(finite(s.trim_end_matches("fr")).filter(|fr| *fr > 0.0).unwrap_or(1.0))
                }
                Value::String(s) if s == "auto" => Track::Auto,
                other => as_num(other).map(Track::Px).unwrap_or(Track::Fr(1.0)),
            })
            .collect(),
        Some(v) => (0..as_num(v).unwrap_or(2.0).clamp(1.0, 1000.0) as usize)
            .map(|_| Track::Fr(1.0))
            .collect(),
        None => vec![Track::Fr(1.0), Track::Fr(1.0)],
    };
    let ncols = tracks.len();
    let items: Vec<&N> = n
        .children
        .iter()
        .filter(|c| c.visible() && !c.bool("absolute"))
        .collect();

    // Place items row-major with spans.
    let mut cells = vec![]; // (item, row, col, span)
    let (mut r, mut col) = (0, 0);
    for (i, c) in items.iter().enumerate() {
        let span = (c.num("colSpan").unwrap_or(1.0).max(1.0) as usize).min(ncols);
        if col + span > ncols {
            r += 1;
            col = 0;
        }
        cells.push((i, r, col, span));
        col += span;
        if col >= ncols {
            r += 1;
            col = 0;
        }
    }
    let nrows = cells.iter().map(|c| c.1 + 1).max().unwrap_or(0);

    // Track widths.
    let inner_w = w0.map(|w| (w - pad[1] - pad[3]).max(0.0));
    let mut widths = vec![0.0f32; ncols];
    let hug_w = |i: usize| compute(items[i], fixed(items[i].dim_w(), None), None, pass).w;
    for (ci, t) in tracks.iter().enumerate() {
        widths[ci] = match t {
            Track::Px(p) => *p,
            Track::Auto => cells
                .iter()
                .filter(|c| c.2 == ci && c.3 == 1)
                .map(|c| hug_w(c.0))
                .fold(0.0, f32::max),
            Track::Fr(_) if inner_w.is_none() => cells
                .iter()
                .filter(|c| c.2 == ci && c.3 == 1)
                .map(|c| hug_w(c.0))
                .fold(0.0, f32::max),
            Track::Fr(_) => 0.0,
        };
    }
    if let Some(iw) = inner_w {
        let fixed_sum: f32 = tracks
            .iter()
            .zip(&widths)
            .filter(|(t, _)| !matches!(t, Track::Fr(_)))
            .map(|(_, w)| w)
            .sum::<f32>()
            + col_gap * (ncols - 1) as f32;
        let fr_total: f32 = tracks
            .iter()
            .map(|t| if let Track::Fr(f) = t { *f } else { 0.0 })
            .sum();
        let free = (iw - fixed_sum).max(0.0);
        for (ci, t) in tracks.iter().enumerate() {
            if let Track::Fr(f) = t {
                widths[ci] = free * f / fr_total.max(0.0001);
            }
        }
    }
    let col_x = starts(&widths, col_gap);

    let mut laid: Vec<Option<Laid<'a>>> = items.iter().map(|_| None).collect();
    let mut row_h = vec![0.0f32; nrows];
    for &(i, r, c, span) in &cells {
        let cell_w = widths[c..c + span].iter().sum::<f32>() + col_gap * (span - 1) as f32;
        let child = items[i];
        let w = match child.dim_w() {
            Dim::Fixed(v) => v,
            Dim::Pct(p) => cell_w * p,
            Dim::Hug if matches!(child.ty, Ty::Icon | Ty::Image) => hug_w(i).min(cell_w),
            _ => cell_w,
        };
        let h = fixed(child.dim_h(), None);
        let l = compute(child, Some(w), h, pass);
        row_h[r] = row_h[r].max(l.h);
        laid[i] = Some(l);
    }
    let row_y = starts(&row_h, row_gap);
    let mut out = vec![];
    for &(i, r, c, _) in &cells {
        let mut l = laid[i].take().unwrap();
        if matches!(items[i].dim_h(), Dim::Fill(_)) && (l.h - row_h[r]).abs() > 0.01 {
            l = compute(items[i], Some(l.w), Some(row_h[r]), pass);
        }
        l.x = pad[3] + col_x[c];
        l.y = pad[0] + row_y[r];
        out.push(l);
    }
    let cw = widths.iter().sum::<f32>() + col_gap * (ncols - 1) as f32 + pad[1] + pad[3];
    let ch = row_h.iter().sum::<f32>() + row_gap * nrows.saturating_sub(1) as f32 + pad[0] + pad[2];
    (out, cw, ch)
}

// --- text ------------------------------------------------------------------------------------

pub fn run_style(p: &Props, base: Option<&RunStyle>, ctx: &Ctx, id: &str) -> RunStyle {
    let size = p
        .get("size")
        .and_then(as_num)
        .or(base.map(|b| b.size))
        .unwrap_or(16.0);
    let fill = match p.get("fill").or(p.get("color")) {
        Some(v) => parse_paints(v).unwrap_or_else(|e| {
            ctx.warn(format!("{id}: {e}"));
            vec![Paint::Solid(Color::BLACK)]
        }),
        None => base
            .map(|b| b.fill.clone())
            .unwrap_or_else(|| vec![Paint::Solid(Color::BLACK)]),
    };
    let letter_spacing = match p.get("letterSpacing") {
        Some(Value::String(s)) if s.ends_with('%') => {
            finite(s.trim_end_matches('%')).unwrap_or(0.0) / 100.0 * size
        }
        Some(Value::String(s)) if s.ends_with("em") => {
            finite(s.trim_end_matches("em")).unwrap_or(0.0) * size
        }
        Some(v) => as_num(v).unwrap_or(0.0),
        None => base.map(|b| b.letter_spacing).unwrap_or(0.0),
    };
    RunStyle {
        family: p
            .get("font")
            .and_then(Value::as_str)
            .map(text::family_name)
            .or(base.map(|b| b.family.clone()))
            .unwrap_or_else(|| text::DEFAULT_FONT.to_string()),
        size,
        weight: if p.contains_key("weight") {
            parse_weight(p.get("weight"))
        } else {
            base.map(|b| b.weight).unwrap_or(400)
        },
        italic: p
            .get("italic")
            .and_then(Value::as_bool)
            .or(base.map(|b| b.italic))
            .unwrap_or(false),
        letter_spacing,
        decoration: p
            .get("decoration")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or(base.and_then(|b| b.decoration.clone())),
        fill,
    }
}

fn text_layout(n: &N, wrap: Option<f32>, ctx: &Ctx) -> TextLayout {
    let base = run_style(&n.p, None, ctx, &n.id);
    let transform = n.str("transform");
    let mut runs = vec![];
    match n.p.get("spans") {
        Some(Value::Array(spans)) => {
            for s in spans {
                match s {
                    Value::String(t) => {
                        runs.push((base.clone(), text::apply_transform(t, transform)))
                    }
                    Value::Object(o) => {
                        let st = run_style(o, Some(&base), ctx, &n.id);
                        let t = o.get("text").and_then(Value::as_str).unwrap_or("");
                        let tr = o.get("transform").and_then(Value::as_str).or(transform);
                        runs.push((st, text::apply_transform(t, tr)));
                    }
                    _ => {}
                }
            }
        }
        _ => {
            let t = match n.p.get("text") {
                Some(Value::String(s)) => s.clone(),
                Some(v) => v.to_string(),
                None => String::new(),
            };
            let t = list_prefix(&t, n.str("list"));
            runs.push((base.clone(), text::apply_transform(&t, transform)));
        }
    }
    if runs.is_empty() {
        runs.push((base, String::new()));
    }
    let lh = match n.p.get("lineHeight") {
        Some(Value::String(s)) if s.ends_with('%') => {
            LineHeight::Mult(finite(s.trim_end_matches('%')).unwrap_or(120.0) / 100.0)
        }
        Some(Value::String(s)) if s.ends_with("px") => {
            LineHeight::Px(as_num_str(s).unwrap_or(20.0))
        }
        Some(v) => match as_num(v) {
            Some(x) if x <= 4.0 => LineHeight::Mult(x),
            Some(x) => LineHeight::Px(x),
            None => LineHeight::Auto,
        },
        None => LineHeight::Auto,
    };
    let max_lines = n.num("maxLines").map(|m| m as usize);
    let paragraph = n.num("paragraphSpacing").unwrap_or(0.0);
    text::layout_text(runs, wrap, lh, max_lines, paragraph)
}

/// Bulleted ("bullet") or numbered ("number") list: one item per line.
fn list_prefix(text: &str, list: Option<&str>) -> String {
    match list {
        Some("bullet") | Some("disc") | Some("ul") => text
            .lines()
            .map(|l| format!("•  {l}"))
            .collect::<Vec<_>>()
            .join("\n"),
        Some("number") | Some("ordered") | Some("ol") => text
            .lines()
            .enumerate()
            .map(|(i, l)| format!("{}.  {l}", i + 1))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => text.to_string(),
    }
}

// ---------------------------------------------------------------------------------------------

/// Where each track starts: the sizes before it and their gaps (one pass, for long grids).
fn starts(sizes: &[f32], gap: f32) -> Vec<f32> {
    let mut at = 0.0;
    sizes
        .iter()
        .map(|s| {
            let start = at;
            at += s + gap;
            start
        })
        .collect()
}

/// Layers of a generated page (Inspiration, Design system, Icons), built from the maquette's data at
/// render time; None for a page with its own layers.
pub fn generated_nodes(p: &Project, page_idx: usize) -> Option<Vec<Value>> {
    match p.pages[page_idx].kind.as_deref() {
        Some("design-system") => Some(crate::docs::design_system(p)),
        Some("icons") => Some(crate::docs::icons(p)),
        Some("inspiration") => Some(crate::docs::inspiration(p)),
        _ => None,
    }
}

/// The generated layers of page `page_idx` that hold layer `id`: the page's own, or for the
/// Design system, the Library's bento of it (`docs::library_design_system`), whose layers the
/// user selects and annotates in the app.
pub fn generated_nodes_holding(p: &Project, page_idx: usize, id: &str) -> Option<Vec<Value>> {
    let holds = |nodes: &Vec<Value>| crate::store::find_in(nodes, id).is_some();
    generated_nodes(p, page_idx).filter(holds).or_else(|| {
        (p.pages[page_idx].kind.as_deref() == Some("design-system"))
            .then(|| crate::docs::library_design_system(p))
            .filter(holds)
    })
}

pub fn page_root(p: &Project, page_idx: usize, ctx: &Ctx) -> N {
    let generated = generated_nodes(p, page_idx);
    page_root_from(p, page_idx, ctx, generated.as_deref().unwrap_or(&p.pages[page_idx].children))
}

/// Page tree built from `nodes` (the page's layers, or its generated ones).
pub fn page_root_from(p: &Project, page_idx: usize, ctx: &Ctx, nodes: &[Value]) -> N {
    let page = &p.pages[page_idx];
    let vars = Vars::new(&ctx.variables);
    let modes = crate::vars::page_modes(&ctx.variables, page);
    let styles = PageStyles::new(&ctx.text_styles, page.kind.as_deref());
    // One count of instances for the whole page (`components::MAX_INSTANCES`).
    let mut nesting = components::Nesting::default();
    let children = nodes.iter().filter_map(|c| build_node(c, ctx, &vars, &modes, &styles, &mut nesting)).collect();
    let mut props = Map::new();
    props.insert("name".into(), Value::String(page.name.clone()));
    N {
        id: page.id.clone(),
        ty: Ty::Page,
        p: props,
        children,
    }
}

/// Lay out a page tree (from `page_root`), which the caller keeps alive as long as the result.
pub fn layout_page<'a>(root: &'a N, ctx: &Ctx) -> Laid<'a> {
    let pass = Pass { ctx, done: RefCell::new(HashMap::new()) };
    let mut l = compute(root, None, None, &pass);
    // A page has no size of its own: it reaches the right and bottom edges of its children.
    let (x0, y0, w, h) = page_bounds(&l);
    (l.x, l.y, l.w, l.h) = (0.0, 0.0, x0 + w, y0 + h);
    l.text = None;
    l
}

/// Union of what a page draws (can start at negative coordinates): its children's boxes, and
/// what overflows a layer that does not clip (screens past the width a section was given).
pub fn page_bounds(l: &Laid) -> (f32, f32, f32, f32) {
    fn grow(l: &Laid, ox: f32, oy: f32, b: &mut (f32, f32, f32, f32)) {
        for c in l.children.iter() {
            let (x, y) = (ox + c.x, oy + c.y);
            *b = (b.0.min(x), b.1.min(y), b.2.max(x + c.w), b.3.max(y + c.h));
            if !crate::svg::clips(c) {
                grow(c, x, y, b);
            }
        }
    }
    let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    grow(l, 0.0, 0.0, &mut b);
    let (x0, y0, x1, y1) = b;
    if x0 > x1 {
        (0.0, 0.0, 0.0, 0.0)
    } else {
        (x0, y0, x1 - x0, y1 - y0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A maquette with a device-mode collection, a text style with device overrides, and
    /// `layers` on each device page and on the Components page.
    fn project(layers: &[Value]) -> Project {
        let mut p = Project::new("demo", "Demo");
        p.variables = vec![Collection {
            name: "Responsive".into(),
            modes: vec!["mobile".into(), "tablet".into(), "desktop".into()],
            vars: serde_json::from_value(json!({"font-size.title": {"mobile": 28, "tablet": 36, "desktop": 48}})).unwrap(),
        }];
        p.styles.text.insert(
            "lead".into(),
            json!({"size": 18, "lineHeight": 1.5, "tablet": {"size": 20}, "desktop": {"size": 22, "lineHeight": 1.4}}),
        );
        for page in ["Mobile", "Tablet", "Desktop", "Components"] {
            let idx = p.page_index(Some(page)).unwrap();
            p.pages[idx].children = layers.to_vec();
        }
        p
    }

    /// Props of the first layer on `page` after styles and variables are resolved.
    fn built(p: &Project, page: &str) -> (Props, Vec<String>) {
        let ctx = Ctx::new(p, std::env::temp_dir());
        let root = page_root(p, p.page_index(Some(page)).unwrap(), &ctx);
        let props = root.children[0].p.clone();
        let warnings = ctx.warnings.borrow().clone();
        (props, warnings)
    }

    fn sizes(p: &Project) -> Vec<Value> {
        ["Mobile", "Tablet", "Desktop", "Components"].iter().map(|pg| built(p, pg).0["size"].clone()).collect()
    }

    #[test]
    fn odd_values_from_an_agent_lay_out_without_panicking() {
        // A fill child with no grow, an empty grid, colors and gradients with their parentheses
        // reversed: laid out (the colors refused with a warning), never a panic.
        let row = json!({"id": "r", "type": "frame", "layout": "row", "w": 200, "h": 40, "children": [
            {"id": "a", "type": "frame", "w": "fill:0", "h": 10}, {"id": "b", "type": "frame", "w": 50, "h": 10}]});
        let grid = json!({"id": "g", "type": "frame", "layout": "grid", "columns": [], "gap": 8, "w": 208, "children": [
            {"id": "c", "type": "frame", "h": 10}, {"id": "d", "type": "frame", "h": 10}]});
        let colors = json!({"id": "k", "type": "frame", "w": 10, "h": 10, "fill": "rgb)(", "stroke": "linear-gradient)("});
        let p = project(&[row, grid, colors]);
        let ctx = Ctx::new(&p, std::env::temp_dir());
        let root = page_root(&p, p.page_index(Some("Mobile")).unwrap(), &ctx);
        let laid = layout_page(&root, &ctx);
        // The fill child gets no room; the empty grid has the default two columns of 100.
        assert_eq!((laid.children[0].children[0].w, laid.children[1].children[1].x), (0.0, 108.0));
    }

    #[test]
    fn values_that_are_not_numbers_lay_out_as_their_defaults() {
        // "inffr", "NaNfr", "-1fr" and "0fr" columns take 1fr; "inf%" and "NaNem" sizes are 0.
        let grid = |columns: Value| json!({"id": "g", "type": "frame", "layout": "grid", "columns": columns, "w": 300, "children": [
            {"id": "c", "type": "frame", "h": 10}, {"id": "d", "type": "frame", "h": 10}]});
        let text = json!({"id": "t", "type": "text", "text": "Hi", "x": "inf%", "letterSpacing": "NaNem", "lineHeight": "inf%"});
        let p = project(&[grid(json!(["inffr", "1fr"])), grid(json!(["NaNfr", "-1fr"])), grid(json!(["0fr", "1fr"])), text]);
        crate::text::init(&[]);
        let ctx = Ctx::new(&p, std::env::temp_dir());
        let root = page_root(&p, p.page_index(Some("Mobile")).unwrap(), &ctx);
        let laid = layout_page(&root, &ctx);
        for g in &laid.children[..3] {
            let widths: Vec<f32> = g.children.iter().map(|c| c.w).collect();
            assert_eq!(widths, [150.0, 150.0], "{}", g.n.p["columns"]);
        }
        let t = &laid.children[3];
        assert!([t.x, t.y, t.w, t.h].iter().all(|v| v.is_finite()), "{:?}", (t.x, t.y, t.w, t.h));
        assert_eq!(t.x, 0.0);
    }

    #[test]
    fn a_hug_frame_narrowed_by_max_w_wraps_its_text() {
        // A dialog as wide as its content, 120 at most: its long text wraps at that width and
        // the frame grows to hold every line, as a frame of that fixed width does.
        let words = "Its folder moves to the trash; the project's other files stay.";
        let text = json!({"id": "t", "type": "text", "text": words, "size": 10, "w": "fill"});
        let hug = json!({"id": "h", "type": "frame", "layout": "column", "maxW": 120, "children": [text.clone()]});
        let fixed = json!({"id": "f", "type": "frame", "layout": "column", "w": 120, "children": [text]});
        let p = project(&[hug, fixed]);
        crate::text::init(&[]);
        let ctx = Ctx::new(&p, std::env::temp_dir());
        let root = page_root(&p, p.page_index(Some("Mobile")).unwrap(), &ctx);
        let laid = layout_page(&root, &ctx);
        let (hug, fixed) = (&laid.children[0], &laid.children[1]);
        assert!(fixed.children[0].text.as_ref().is_some_and(|t| t.lines.len() > 1), "the text wraps at 120");
        assert_eq!((hug.w, hug.h, hug.children[0].w), (fixed.w, fixed.h, fixed.children[0].w));
    }

    #[test]
    fn device_pages_use_their_mode_of_responsive_collections() {
        let p = project(&[json!({"id": "t", "type": "text", "text": "Title", "size": "$font-size.title"})]);
        // The Components page is no device: the collection's first mode.
        assert_eq!(sizes(&p), [json!(28), json!(36), json!(48), json!(28)]);
    }

    #[test]
    fn modes_set_on_the_page_or_a_frame_win_over_the_device() {
        let text = json!({"id": "t", "type": "text", "text": "Title", "size": "$font-size.title"});
        let mut p = project(std::slice::from_ref(&text));
        let tablet = p.page_index(Some("Tablet")).unwrap();
        p.pages[tablet].modes.insert("Responsive".into(), "desktop".into());
        assert_eq!(built(&p, "Tablet").0["size"], 48);

        let p = project(&[json!({"id": "f", "type": "frame", "modes": {"Responsive": "mobile"}, "children": [text]})]);
        let ctx = Ctx::new(&p, std::env::temp_dir());
        let root = page_root(&p, p.page_index(Some("Desktop")).unwrap(), &ctx);
        assert_eq!(root.children[0].children[0].p["size"], 28);
    }

    #[test]
    fn text_style_device_overrides_cascade_mobile_first() {
        let p = project(&[json!({"id": "t", "type": "text", "text": "Lead", "textStyle": "lead"})]);
        assert_eq!(sizes(&p), [json!(18), json!(20), json!(22), json!(18)]);
        let (desktop, warnings) = built(&p, "Desktop");
        assert_eq!(desktop["lineHeight"], 1.4);
        assert_eq!(built(&p, "Tablet").0["lineHeight"], 1.5);
        assert!(!desktop.contains_key("tablet") && !desktop.contains_key("desktop"));
        assert!(warnings.is_empty(), "{warnings:?}");
        // The node's own props still win.
        let p = project(&[json!({"id": "t", "type": "text", "text": "Lead", "textStyle": "lead", "size": 30})]);
        assert_eq!(built(&p, "Desktop").0["size"], 30);
    }

    #[test]
    fn bad_device_overrides_warn() {
        let mut p = project(&[json!({"id": "t", "type": "text", "text": "Lead", "textStyle": "lead"})]);
        p.styles.text.insert("lead".into(), json!({"size": 18, "tablet": {"sise": 20}, "desktop": 22}));
        let (props, warnings) = built(&p, "Tablet");
        assert_eq!(props["size"], 18);
        assert_eq!(
            warnings,
            [
                "text style 'lead': unknown props sise in tablet (ignored)",
                "text style 'lead': desktop must be an object of props, e.g. {\"size\":36}",
            ]
        );
        p.styles.text.insert("lead".into(), json!({"size": 18, "desktop": {"lineHeight": 1.4}}));
        let (_, warnings) = built(&p, "Desktop");
        assert_eq!(warnings, ["text style 'lead': lineHeight set in desktop only: give the style a base value too, or the exported class drops it"]);
    }
}
