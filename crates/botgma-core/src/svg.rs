//! Emits SVG from a laid-out tree. The same SVG feeds the browser viewer and the PNG
//! rasteriser, so what Claude sees and what the user sees match.

use crate::icons;
use crate::layout::{Ctx, Laid, N};
use crate::model::*;
use crate::text::TextLayout;
use serde_json::Value;
use std::fmt::Write;

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    /// Images referenced by URL (/assets/...), for the browser.
    Web,
    /// Images referenced by absolute file path, for resvg.
    Raster,
}

type M = [f32; 6];
const IDENTITY: M = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
/// Id kind of the blurs and shadows: zoomed out, the viewer drops the filters whose id holds it
/// (`#layer.lod-fx [filter*="fx"]`; an id prefix is hexadecimal, so has no "x").
const EFFECT: &str = "fx";

fn mul(a: M, b: M) -> M {
    [
        a[0] * b[0] + a[2] * b[1],
        a[1] * b[0] + a[3] * b[1],
        a[0] * b[2] + a[2] * b[3],
        a[1] * b[2] + a[3] * b[3],
        a[0] * b[4] + a[2] * b[5] + a[4],
        a[1] * b[4] + a[3] * b[5] + a[5],
    ]
}

fn translate(x: f32, y: f32) -> M {
    [1.0, 0.0, 0.0, 1.0, x, y]
}

fn apply(m: M, x: f32, y: f32) -> (f32, f32) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// Local -> parent transform of a node (position, rotation and flips around its center).
pub fn node_matrix(l: &Laid) -> M {
    let n = l.n;
    let (cx, cy) = (l.w / 2.0, l.h / 2.0);
    let mut m = translate(l.x + cx, l.y + cy);
    if let Some(r) = n.num("rotation").filter(|r| *r != 0.0) {
        let (s, c) = r.to_radians().sin_cos();
        m = mul(m, [c, s, -s, c, 0.0, 0.0]);
    }
    let fx = if n.bool("flipX") { -1.0 } else { 1.0 };
    let fy = if n.bool("flipY") { -1.0 } else { 1.0 };
    m = mul(m, [fx, 0.0, 0.0, fy, 0.0, 0.0]);
    mul(m, translate(-cx, -cy))
}

/// A coordinate as the SVG writes it: two decimals at most, none for a whole number. Written
/// straight into the markup (`{}`), without a string of its own per number.
fn f(v: f32) -> Num {
    Num(v)
}

#[derive(Clone, Copy)]
struct Num(f32);

impl std::fmt::Display for Num {
    fn fmt(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
        let r = (self.0 * 100.0).round() / 100.0;
        if r == r.trunc() { write!(out, "{}", r as i64) } else { write!(out, "{r}") }
    }
}

fn opacity(a: f32) -> String {
    format!("{}", (a.clamp(0.0, 1.0) * 1000.0).round() / 1000.0)
}

fn mat(m: M) -> String {
    if m == IDENTITY {
        return String::new();
    }
    if m[0] == 1.0 && m[1] == 0.0 && m[2] == 0.0 && m[3] == 1.0 {
        return format!(" transform=\"translate({} {})\"", f(m[4]), f(m[5]));
    }
    format!(
        " transform=\"matrix({} {} {} {} {} {})\"",
        f(m[0]),
        f(m[1]),
        f(m[2]),
        f(m[3]),
        f(m[4]),
        f(m[5])
    )
}

/// Text for SVG content and attributes (quoted either way). Characters XML forbids (control
/// characters from a paste or a .fig) are dropped: one would make the whole SVG unreadable to
/// the renderer, and every PNG, PDF or SVG export of it fail.
pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            '\t' | '\n' | '\r' => o.push(c),
            c if c < ' ' || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            _ => o.push(c),
        }
    }
    o
}

// --- shapes ----------------------------------------------------------------------------------

#[derive(Clone)]
pub struct Shape {
    pub d: String,
    pub evenodd: bool,
    pub closed: bool,
    /// Rounded box: (radii) — enables exact spread for shadows and per-side borders.
    pub rect: Option<[f32; 4]>,
    pub ellipse: bool,
    pub smooth: f32,
}

impl Shape {
    fn el(&self, attrs: &str) -> String {
        let rule = if self.evenodd {
            " fill-rule=\"evenodd\" clip-rule=\"evenodd\""
        } else {
            ""
        };
        format!("<path d=\"{}\"{rule}{attrs}/>", self.d)
    }
}

/// Rounded rectangle; `smooth` (0-1) gives continuous "squircle" corners like Figma's
/// corner smoothing (approximation: each corner spreads over (1 + smooth) × radius).
pub fn rounded(x: f32, y: f32, w: f32, h: f32, r: [f32; 4], smooth: f32) -> String {
    if smooth <= 0.0 || r.iter().all(|v| *v <= 0.0) {
        return rrect(x, y, w, h, r);
    }
    let max = (w.min(h) / 2.0).max(0.0);
    // (corner x, corner y, direction along first edge, direction along second edge)
    let corners = [
        (x + w, y, (-1.0, 0.0), (0.0, 1.0), r[1]),
        (x + w, y + h, (0.0, -1.0), (-1.0, 0.0), r[2]),
        (x, y + h, (1.0, 0.0), (0.0, -1.0), r[3]),
        (x, y, (0.0, 1.0), (1.0, 0.0), r[0]),
    ];
    let mut d = String::new();
    for (i, (cx, cy, a, b, radius)) in corners.iter().enumerate() {
        let radius = radius.clamp(0.0, max);
        let p = (radius * (1.0 + smooth)).min(max);
        let c = p * 0.4477 / (1.0 + smooth * 0.5);
        let start = (cx + a.0 * p, cy + a.1 * p);
        let end = (cx + b.0 * p, cy + b.1 * p);
        let _ = write!(
            d,
            "{}{} {}",
            if i == 0 { "M" } else { "L" },
            f(start.0),
            f(start.1)
        );
        if p > 0.0 {
            let _ = write!(
                d,
                "C{} {} {} {} {} {}",
                f(cx + a.0 * c),
                f(cy + a.1 * c),
                f(cx + b.0 * c),
                f(cy + b.1 * c),
                f(end.0),
                f(end.1)
            );
        }
    }
    d.push('Z');
    d
}

/// Arc / pie / donut inside a w×h ellipse. Angles in degrees, 0 = 3 o'clock, clockwise.
fn arc_d(w: f32, h: f32, start: f32, end: f32, inner: f32) -> String {
    let (cx, cy, rx, ry) = (w / 2.0, h / 2.0, w / 2.0, h / 2.0);
    let sweep = (end - start).clamp(-360.0, 360.0);
    let pt = |a: f32, k: f32| {
        let r = a.to_radians();
        (cx + rx * k * r.cos(), cy + ry * k * r.sin())
    };
    if sweep.abs() >= 359.99 {
        let mut d = ellipse_d(0.0, 0.0, w, h);
        if inner > 0.0 {
            d += &ellipse_d(cx - rx * inner, cy - ry * inner, w * inner, h * inner);
        }
        return d;
    }
    let large = if sweep.abs() > 180.0 { 1 } else { 0 };
    let dir = if sweep >= 0.0 { 1 } else { 0 };
    let (s0, e0) = (pt(start, 1.0), pt(start + sweep, 1.0));
    let mut d = format!(
        "M{} {}A{} {} 0 {large} {dir} {} {}",
        f(s0.0),
        f(s0.1),
        f(rx),
        f(ry),
        f(e0.0),
        f(e0.1)
    );
    if inner > 0.0 {
        let (e1, s1) = (pt(start + sweep, inner), pt(start, inner));
        let _ = write!(
            d,
            "L{} {}A{} {} 0 {large} {} {} {}",
            f(e1.0),
            f(e1.1),
            f(rx * inner),
            f(ry * inner),
            1 - dir,
            f(s1.0),
            f(s1.1)
        );
    } else {
        let _ = write!(d, "L{} {}", f(cx), f(cy));
    }
    d.push('Z');
    d
}

fn rrect(x: f32, y: f32, w: f32, h: f32, r: [f32; 4]) -> String {
    let max = (w.min(h) / 2.0).max(0.0);
    let [tl, tr, br, bl] = r.map(|v| v.clamp(0.0, max));
    if tl + tr + br + bl == 0.0 {
        return format!("M{} {}H{}V{}H{}Z", f(x), f(y), f(x + w), f(y + h), f(x));
    }
    let mut d = String::new();
    let _ = write!(d, "M{} {}H{}", f(x + tl), f(y), f(x + w - tr));
    if tr > 0.0 {
        let _ = write!(d, "A{} {} 0 0 1 {} {}", f(tr), f(tr), f(x + w), f(y + tr));
    }
    let _ = write!(d, "V{}", f(y + h - br));
    if br > 0.0 {
        let _ = write!(
            d,
            "A{} {} 0 0 1 {} {}",
            f(br),
            f(br),
            f(x + w - br),
            f(y + h)
        );
    }
    let _ = write!(d, "H{}", f(x + bl));
    if bl > 0.0 {
        let _ = write!(d, "A{} {} 0 0 1 {} {}", f(bl), f(bl), f(x), f(y + h - bl));
    }
    let _ = write!(d, "V{}", f(y + tl));
    if tl > 0.0 {
        let _ = write!(d, "A{} {} 0 0 1 {} {}", f(tl), f(tl), f(x + tl), f(y));
    }
    d.push('Z');
    d
}

fn ellipse_d(x: f32, y: f32, w: f32, h: f32) -> String {
    let (rx, ry) = (w / 2.0, h / 2.0);
    let cy = y + ry;
    format!(
        "M{} {}A{} {} 0 1 0 {} {}A{} {} 0 1 0 {} {}Z",
        f(x),
        f(cy),
        f(rx),
        f(ry),
        f(x + w),
        f(cy),
        f(rx),
        f(ry),
        f(x),
        f(cy)
    )
}

pub fn smoothing(n: &N) -> f32 {
    n.num("cornerSmoothing")
        .map(|v| if v > 1.0 { v / 100.0 } else { v })
        .unwrap_or(0.0)
        .clamp(0.0, 1.0)
}

/// The radius of a pill (`full`, `pill`, `round`, a percentage): larger than any box, so the
/// drawing rounds it to half the shorter side.
pub const FULL: f32 = 1e6;

pub fn radii(n: &N) -> [f32; 4] {
    match n.p.get("radius") {
        Some(v) if crate::model::is_pill_radius(v) => [FULL; 4],
        v => parse_box(v),
    }
}

/// Bake an affine transform into path data.
pub fn transform_d(d: &str, m: M) -> String {
    let mut o = String::new();
    for seg in svgtypes::SimplifyingPathParser::from(d).flatten() {
        use svgtypes::SimplePathSegment as S;
        let p = |x: f64, y: f64| {
            let (a, b) = apply(m, x as f32, y as f32);
            format!("{} {}", f(a), f(b))
        };
        match seg {
            S::MoveTo { x, y } => o += &format!("M{}", p(x, y)),
            S::LineTo { x, y } => o += &format!("L{}", p(x, y)),
            S::CurveTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => o += &format!("C{} {} {}", p(x1, y1), p(x2, y2), p(x, y)),
            S::Quadratic { x1, y1, x, y } => o += &format!("Q{} {}", p(x1, y1), p(x, y)),
            S::ClosePath => o.push('Z'),
        }
    }
    o
}

pub fn shape_of(l: &Laid) -> Option<Shape> {
    let n = l.n;
    let (w, h) = (l.w, l.h);
    let base = |d: String| Shape {
        d,
        evenodd: false,
        closed: true,
        rect: None,
        ellipse: false,
        smooth: 0.0,
    };
    Some(match n.ty {
        crate::model::Ty::Frame | crate::model::Ty::Rect | crate::model::Ty::Image => {
            let r = radii(n);
            Shape {
                rect: Some(r),
                smooth: smoothing(n),
                ..base(rounded(0.0, 0.0, w, h, r, smoothing(n)))
            }
        }
        crate::model::Ty::Ellipse => match n.p.get("arc") {
            Some(arc) if arc.is_object() => {
                let g = |k: &str, d: f32| arc.get(k).and_then(as_num).unwrap_or(d);
                let inner = g("inner", 0.0);
                Shape {
                    evenodd: inner > 0.0,
                    ..base(arc_d(
                        w,
                        h,
                        g("start", 0.0),
                        g("end", 360.0),
                        if inner > 1.0 { inner / 100.0 } else { inner },
                    ))
                }
            }
            _ => Shape {
                ellipse: true,
                ..base(ellipse_d(0.0, 0.0, w, h))
            },
        },
        crate::model::Ty::Polygon | crate::model::Ty::Star => {
            let star = n.ty == crate::model::Ty::Star;
            let count = n
                .num(if star { "points" } else { "sides" })
                .or(n.num("sides"))
                .unwrap_or(if star { 5.0 } else { 3.0 })
                .clamp(3.0, 1000.0) as usize;
            let inner = n.num("innerRadius").unwrap_or(0.5);
            let steps = if star { count * 2 } else { count };
            let mut d = String::new();
            for i in 0..steps {
                let a =
                    -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / steps as f32;
                let k = if star && i % 2 == 1 { inner } else { 1.0 };
                let (x, y) = (
                    w / 2.0 + a.cos() * w / 2.0 * k,
                    h / 2.0 + a.sin() * h / 2.0 * k,
                );
                let _ = write!(d, "{}{} {}", if i == 0 { "M" } else { "L" }, f(x), f(y));
            }
            d.push('Z');
            base(d)
        }
        crate::model::Ty::Path => {
            let d = n.str("d").unwrap_or("");
            let m = match n.p.get("viewBox").and_then(crate::layout::parse_viewbox) {
                Some(vb) if vb[2] > 0.0 && vb[3] > 0.0 => mul(
                    [w / vb[2], 0.0, 0.0, h / vb[3], 0.0, 0.0],
                    translate(-vb[0], -vb[1]),
                ),
                _ => {
                    let (_, _, bw, bh) = crate::layout::path_bbox(d);
                    let sx = if bw > 0.0 { w / bw } else { 1.0 };
                    let sy = if bh > 0.0 { h / bh } else { 1.0 };
                    [sx, 0.0, 0.0, sy, 0.0, 0.0]
                }
            };
            let closed = d.trim_end().ends_with(['z', 'Z']);
            Shape {
                evenodd: n.str("fillRule") == Some("evenodd"),
                closed,
                ..base(transform_d(d, m))
            }
        }
        crate::model::Ty::Line => {
            let (x1, y1, x2, y2) = l.line.unwrap_or((0.0, 0.0, w, 0.0));
            Shape {
                closed: false,
                ..base(format!("M{} {}L{} {}", f(x1), f(y1), f(x2), f(y2)))
            }
        }
        crate::model::Ty::Boolean => {
            let mut d = String::new();
            for c in l.children.iter().filter(|c| c.n.visible()) {
                if let Some(s) = shape_of(c) {
                    d += &transform_d(&s.d, node_matrix(c));
                }
            }
            Shape {
                evenodd: n.str("op") == Some("exclude"),
                ..base(d)
            }
        }
        _ => return None,
    })
}

// --- emitter ---------------------------------------------------------------------------------

/// Adds the nodes above `target` in `from` to `out`; false when `target` is not in it.
fn ancestors(from: &Laid, target: &N, out: &mut Vec<*const N>) -> bool {
    if std::ptr::eq(from.n, target) {
        return true;
    }
    let found = from.children.iter().any(|c| ancestors(c, target, out));
    if found {
        out.push(std::ptr::from_ref(from.n));
    }
    found
}

pub struct Emitter<'c> {
    ctx: &'c Ctx,
    mode: Mode,
    pub defs: String,
    pub out: String,
    counter: usize,
    prefix: String,
    stop_at: Option<String>,
    stopped: bool,
    depth: u8,
    /// Rotated or flipped nodes being emitted: below one, positions are not page positions.
    turned: u32,
    /// Area a backdrop blur reads (x0, y0, x1, y1, page coordinates): the content of clipping
    /// frames outside it is skipped, or each blurred layer would copy the whole page.
    cull: Option<(f32, f32, f32, f32)>,
    /// Ancestors of the blurred layer, never skipped: emitting stops when it is reached.
    keep: Vec<*const N>,
    /// For the app's viewer: each text also gets its lines as bars (`.mq-bars`), which the
    /// viewer shows instead of the text when it is too small to read.
    text_bars: bool,
}

impl<'c> Emitter<'c> {
    pub fn new(ctx: &'c Ctx, mode: Mode) -> Self {
        Emitter {
            ctx,
            mode,
            defs: String::new(),
            out: String::new(),
            counter: 0,
            prefix: "m".into(),
            stop_at: None,
            stopped: false,
            depth: 0,
            turned: 0,
            cull: None,
            keep: vec![],
            text_bars: false,
        }
    }

    /// Texts also emit their lines as bars, for the viewer's zoomed-out view.
    pub fn with_text_bars(mut self) -> Self {
        self.text_bars = true;
        self
    }

    /// Ids of the clips, gradients and filters this emitter defines start with `prefix`, so
    /// several emitters' output can share one document.
    pub fn with_prefix(mut self, prefix: String) -> Self {
        self.prefix = prefix;
        self
    }

    fn uid(&mut self, kind: &str) -> String {
        self.counter += 1;
        format!("{}{kind}{}", self.prefix, self.counter)
    }

    fn warn(&self, l: &Laid, e: String) {
        self.ctx.warn(format!("{}: {e}", l.n.id));
    }

    fn paints(&self, l: &Laid, key: &str) -> Vec<Paint> {
        match l.n.p.get(key) {
            Some(v) => parse_paints(v).unwrap_or_else(|e| {
                self.warn(l, e);
                vec![]
            }),
            None => vec![],
        }
    }

    pub fn asset_href(&self, src: &str) -> Option<String> {
        let file = crate::store::asset_file(src)?;
        let path = self.ctx.assets_dir.join(file);
        if !path.exists() {
            return None;
        }
        Some(match self.mode {
            Mode::Web => {
                use crate::viewer::percent_encode;
                format!("/assets/{}/{}", percent_encode(&self.ctx.project), percent_encode(file))
            }
            Mode::Raster => path.to_string_lossy().into_owned(),
        })
    }

    /// Returns ` fill="..."` (or stroke) attributes for a paint in a w×h box.
    fn paint_attr(&mut self, p: &Paint, w: f32, h: f32, attr: &str) -> String {
        match p {
            Paint::Solid(c) => {
                if c.a >= 1.0 {
                    format!(" {attr}=\"{}\"", c.hex())
                } else {
                    format!(
                        " {attr}=\"{}\" {attr}-opacity=\"{}\"",
                        c.hex(),
                        opacity(c.a)
                    )
                }
            }
            Paint::Linear { angle, stops } => {
                let id = self.uid("g");
                let a = angle.to_radians();
                let (dx, dy) = (a.sin(), -a.cos());
                let half = ((w * a.sin()).abs() + (h * a.cos()).abs()) / 2.0;
                let (cx, cy) = (w / 2.0, h / 2.0);
                let _ = write!(
                    self.defs,
                    "<linearGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">{}</linearGradient>",
                    f(cx - dx * half),
                    f(cy - dy * half),
                    f(cx + dx * half),
                    f(cy + dy * half),
                    stops_xml(stops)
                );
                format!(" {attr}=\"url(#{id})\"")
            }
            Paint::Radial { cx, cy, r, stops } => {
                let id = self.uid("g");
                let (px, py) = (cx * w, cy * h);
                let rx = (r * w).max(0.01);
                let ry = (r * h).max(0.01);
                let _ = write!(
                    self.defs,
                    "<radialGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" cx=\"{}\" cy=\"{}\" r=\"{}\" gradientTransform=\"translate({} {}) scale(1 {}) translate({} {})\">{}</radialGradient>",
                    f(px),
                    f(py),
                    f(rx),
                    f(px),
                    f(py),
                    ry / rx,
                    f(-px),
                    f(-py),
                    stops_xml(stops)
                );
                format!(" {attr}=\"url(#{id})\"")
            }
            Paint::Image { src, fit, opacity } => {
                let Some(href) = self.asset_href(src) else {
                    return format!(" {attr}=\"#e5e7eb\"");
                };
                let id = self.uid("p");
                let (pw, ph, iw, ih) = if *fit == Fit::Tile {
                    let (iw, ih) = crate::layout::image_size(src, self.ctx).unwrap_or((64.0, 64.0));
                    (iw, ih, iw, ih)
                } else {
                    (w, h, w, h)
                };
                let _ = write!(
                    self.defs,
                    "<pattern id=\"{id}\" patternUnits=\"userSpaceOnUse\" width=\"{}\" height=\"{}\"><image href=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"{}\" opacity=\"{}\"/></pattern>",
                    f(pw),
                    f(ph),
                    esc(&href),
                    f(iw),
                    f(ih),
                    aspect(*fit),
                    f(*opacity)
                );
                format!(" {attr}=\"url(#{id})\"")
            }
        }
    }

    fn clip(&mut self, s: &Shape) -> String {
        let id = self.uid("c");
        let el = s.el("");
        let _ = write!(self.defs, "<clipPath id=\"{id}\">{el}</clipPath>");
        id
    }

    fn blur_filter(&mut self, std: f32, w: f32, h: f32) -> String {
        let id = self.uid(EFFECT);
        let pad = std * 3.0 + 2.0;
        let _ = write!(
            self.defs,
            "<filter id=\"{id}\" filterUnits=\"userSpaceOnUse\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"><feGaussianBlur stdDeviation=\"{}\"/></filter>",
            f(-pad),
            f(-pad),
            f(w + pad * 2.0),
            f(h + pad * 2.0),
            f(std)
        );
        id
    }

    /// Drop shadows as a filter on arbitrary content (text, icons, groups...).
    fn shadow_filter(&mut self, shadows: &[&Shadow], w: f32, h: f32) -> String {
        let id = self.uid(EFFECT);
        let pad = shadows
            .iter()
            .map(|s| s.x.abs().max(s.y.abs()) + s.blur * 1.5 + s.spread.max(0.0) + 2.0)
            .fold(0.0, f32::max);
        let mut x = String::new();
        for (i, s) in shadows.iter().enumerate() {
            let src = if s.spread > 0.0 {
                let _ = write!(
                    x,
                    "<feMorphology in=\"SourceAlpha\" operator=\"dilate\" radius=\"{}\" result=\"m{i}\"/>",
                    f(s.spread)
                );
                format!("m{i}")
            } else {
                "SourceAlpha".into()
            };
            let _ = write!(
                x,
                "<feGaussianBlur in=\"{src}\" stdDeviation=\"{}\" result=\"b{i}\"/><feOffset in=\"b{i}\" dx=\"{}\" dy=\"{}\" result=\"o{i}\"/><feFlood flood-color=\"{}\" flood-opacity=\"{}\"/><feComposite in2=\"o{i}\" operator=\"in\" result=\"s{i}\"/>",
                f(s.blur / 2.0),
                f(s.x),
                f(s.y),
                s.color.hex(),
                f(s.color.a)
            );
        }
        x += "<feMerge>";
        for i in (0..shadows.len()).rev() {
            let _ = write!(x, "<feMergeNode in=\"s{i}\"/>");
        }
        x += "<feMergeNode in=\"SourceGraphic\"/></feMerge>";
        let _ = write!(
            self.defs,
            "<filter id=\"{id}\" filterUnits=\"userSpaceOnUse\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" color-interpolation-filters=\"sRGB\">{x}</filter>",
            f(-pad),
            f(-pad),
            f(w + pad * 2.0),
            f(h + pad * 2.0)
        );
        id
    }

    /// Emit a page or a node subtree. `ax, ay` is the absolute position of `l`'s parent.
    pub fn emit(&mut self, l: &Laid, root: &Laid, ax: f32, ay: f32) {
        if self.stopped {
            return;
        }
        let n = l.n;
        if self.stop_at.as_deref() == Some(n.id.as_str()) {
            self.stopped = true;
            return;
        }
        if !n.visible() {
            return;
        }
        if n.ty == crate::model::Ty::Page {
            for c in l.children.iter() {
                self.emit(c, root, 0.0, 0.0);
            }
            return;
        }
        let (nx, ny) = (ax + l.x, ay + l.y);
        let (w, h) = (l.w, l.h);
        let turned = n.num("rotation").is_some_and(|r| r != 0.0) || n.bool("flipX") || n.bool("flipY");
        // A clipping frame drawing nothing past its box (no shadow, stroke or filter) is left
        // out entirely when outside the area a backdrop blur reads.
        if !turned
            && self.outside_cull(l, nx, ny)
            && !["shadow", "stroke", "blur", "filter"].iter().any(|k| n.p.contains_key(*k))
        {
            return;
        }
        self.turned += turned as u32;
        let shadows = match n.p.get("shadow") {
            Some(v) => parse_shadows(v).unwrap_or_else(|e| {
                self.warn(l, e);
                vec![]
            }),
            None => vec![],
        };
        let strokes = match n.p.get("stroke") {
            Some(v) => parse_strokes(v).unwrap_or_else(|e| {
                self.warn(l, e);
                vec![]
            }),
            None => vec![],
        };
        let mut fills = if n.ty == crate::model::Ty::Text || n.ty == crate::model::Ty::Icon {
            vec![]
        } else {
            self.paints(l, "fill")
        };
        if n.ty == crate::model::Ty::Line {
            fills.clear();
        }
        let shape = shape_of(l);

        // Outer group: transform, opacity, blend mode, layer blur.
        let mut g = format!("<g{}", mat(node_matrix(l)));
        let _ = write!(g, " data-id=\"{}\"", esc(&n.id));
        // The viewer shows the name of a selected layer.
        if !n.name().is_empty() {
            let _ = write!(g, " data-name=\"{}\"", esc(n.name()));
        }
        if let Some(o) = n.num("opacity").filter(|o| *o < 1.0) {
            let _ = write!(g, " opacity=\"{}\"", f(o.max(0.0)));
        }
        if let Some(b) = n
            .str("blend")
            .filter(|b| *b != "normal" && *b != "pass-through")
        {
            let _ = write!(g, " style=\"mix-blend-mode:{}\"", esc(b));
        }
        let blur = n.num("blur").filter(|b| *b > 0.0);
        match (n.str("filter"), blur) {
            (Some(spec), _) => {
                let spec = match blur {
                    Some(b) => format!("blur({b}) {spec}"),
                    None => spec.to_string(),
                };
                if let Some(id) = self.css_filter(l, &spec, w, h) {
                    let _ = write!(g, " filter=\"url(#{id})\"");
                }
            }
            (None, Some(b)) => {
                let id = self.blur_filter(b / 2.0, w, h);
                let _ = write!(g, " filter=\"url(#{id})\"");
            }
            _ => {}
        }
        g.push('>');
        self.out += &g;

        // Shadows cast by the filled shape itself, else by the whole group.
        let shadow_shape = shape.as_ref().filter(|_| !fills.is_empty() && n.ty != crate::model::Ty::Boolean);
        let drop: Vec<&Shadow> = shadows.iter().filter(|s| !s.inset).collect();
        let mut wrapped = false;
        if !drop.is_empty() {
            if let Some(s) = shadow_shape {
                for sh in drop.iter().rev() {
                    self.shape_shadow(s, sh, w, h);
                }
            } else {
                let id = self.shadow_filter(&drop, w, h);
                let _ = write!(self.out, "<g filter=\"url(#{id})\">");
                wrapped = true;
            }
        }

        // Backdrop blur: re-render what is below this node, blurred, clipped to its shape.
        if let (Some(b), Some(s)) = (n.num("backdropBlur").filter(|b| *b > 0.0), shape.as_ref())
            && self.depth < 2
        {
            self.backdrop(l, root, s, b, nx, ny);
        }

        // Fills.
        if let Some(s) = &shape {
            match n.ty {
                crate::model::Ty::Boolean => self.boolean(l, &fills),
                _ => {
                    for p in &fills {
                        let a = self.paint_attr(p, w, h, "fill");
                        self.out += &s.el(&a);
                    }
                }
            }
        }

        // Inner shadows.
        if let Some(s) = &shape {
            for sh in shadows.iter().filter(|s| s.inset) {
                self.inner_shadow(s, sh, w, h);
            }
        }

        // Content.
        match n.ty {
            crate::model::Ty::Text => {
                if let Some(tl) = &l.text {
                    self.text(l, tl, strokes.first());
                }
            }
            crate::model::Ty::Image => self.image(l, shape.as_ref()),
            crate::model::Ty::Icon => self.icon(l),
            crate::model::Ty::Svg => self.raw_svg(l),
            crate::model::Ty::Frame | crate::model::Ty::Group => {
                self.children(l, root, nx, ny, shape.as_ref())
            }
            _ => {}
        }

        // Strokes (boolean strokes are drawn with its combined path).
        if let Some(s) = &shape
            && (n.ty != crate::model::Ty::Boolean || matches!(n.str("op"), None | Some("union") | Some("exclude")))
        {
            for st in &strokes {
                self.stroke(l, s, st, w, h);
            }
        }
        if wrapped {
            self.out += "</g>";
        }
        self.out += "</g>";
        self.turned -= turned as u32;
    }

    /// CSS-like filter chain: blur() brightness() contrast() saturate() grayscale()
    /// sepia() hue-rotate() invert() opacity().
    fn css_filter(&mut self, l: &Laid, spec: &str, w: f32, h: f32) -> Option<String> {
        let mut prims = String::new();
        let mut pad: f32 = 2.0;
        let mut n = 0;
        for part in split_top(spec, ' ')
            .iter()
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
        {
            let Some((name, arg)) = part.strip_suffix(')').and_then(|p| p.split_once('(')) else {
                self.warn(l, format!("bad filter '{part}'"));
                continue;
            };
            let arg = arg.trim();
            let v = if let Some(p) = arg.strip_suffix('%') {
                p.parse::<f32>().unwrap_or(100.0) / 100.0
            } else {
                arg.trim_end_matches("px")
                    .trim_end_matches("deg")
                    .parse::<f32>()
                    .unwrap_or(1.0)
            };
            let input = if n == 0 {
                "SourceGraphic".to_string()
            } else {
                format!("f{}", n - 1)
            };
            let out = format!("f{n}");
            let lin = |slope: f32, icpt: f32| {
                format!(
                    "<feComponentTransfer in=\"{input}\" result=\"{out}\"><feFuncR type=\"linear\" slope=\"{slope}\" intercept=\"{icpt}\"/><feFuncG type=\"linear\" slope=\"{slope}\" intercept=\"{icpt}\"/><feFuncB type=\"linear\" slope=\"{slope}\" intercept=\"{icpt}\"/></feComponentTransfer>"
                )
            };
            let prim = match name.trim() {
                "blur" => {
                    pad = pad.max(v * 3.0);
                    format!(
                        "<feGaussianBlur in=\"{input}\" stdDeviation=\"{}\" result=\"{out}\"/>",
                        f(v / 2.0)
                    )
                }
                "brightness" => lin(v, 0.0),
                "contrast" => lin(v, 0.5 - 0.5 * v),
                "saturate" => format!(
                    "<feColorMatrix in=\"{input}\" type=\"saturate\" values=\"{v}\" result=\"{out}\"/>"
                ),
                "grayscale" => format!(
                    "<feColorMatrix in=\"{input}\" type=\"saturate\" values=\"{}\" result=\"{out}\"/>",
                    (1.0 - v).clamp(0.0, 1.0)
                ),
                "hue-rotate" => format!(
                    "<feColorMatrix in=\"{input}\" type=\"hueRotate\" values=\"{v}\" result=\"{out}\"/>"
                ),
                "invert" => format!(
                    "<feComponentTransfer in=\"{input}\" result=\"{out}\"><feFuncR type=\"table\" tableValues=\"{v} {i}\"/><feFuncG type=\"table\" tableValues=\"{v} {i}\"/><feFuncB type=\"table\" tableValues=\"{v} {i}\"/></feComponentTransfer>",
                    i = 1.0 - v
                ),
                "opacity" => format!(
                    "<feComponentTransfer in=\"{input}\" result=\"{out}\"><feFuncA type=\"linear\" slope=\"{v}\"/></feComponentTransfer>"
                ),
                "sepia" => {
                    let k = v.clamp(0.0, 1.0);
                    let m = |a: f32, b: f32| a * k + b * (1.0 - k);
                    format!(
                        "<feColorMatrix in=\"{input}\" type=\"matrix\" values=\"{} {} {} 0 0 {} {} {} 0 0 {} {} {} 0 0 0 0 0 1 0\" result=\"{out}\"/>",
                        m(0.393, 1.0),
                        m(0.769, 0.0),
                        m(0.189, 0.0),
                        m(0.349, 0.0),
                        m(0.686, 1.0),
                        m(0.168, 0.0),
                        m(0.272, 0.0),
                        m(0.534, 0.0),
                        m(0.131, 1.0)
                    )
                }
                other => {
                    self.warn(l, format!("unknown filter '{other}'"));
                    continue;
                }
            };
            prims += &prim;
            n += 1;
        }
        if n == 0 {
            return None;
        }
        // A filter that only changes colors (a dark screenshot by `invert`) stays when the viewer
        // drops effects.
        let id = self.uid(if prims.contains("feGaussianBlur") { EFFECT } else { "f" });
        let _ = write!(
            self.defs,
            "<filter id=\"{id}\" filterUnits=\"userSpaceOnUse\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" color-interpolation-filters=\"sRGB\">{prims}</filter>",
            f(-pad),
            f(-pad),
            f(w + pad * 2.0),
            f(h + pad * 2.0)
        );
        Some(id)
    }

    fn shape_shadow(&mut self, s: &Shape, sh: &Shadow, w: f32, h: f32) {
        let fid = if sh.blur > 0.0 {
            Some(self.blur_filter(
                sh.blur / 2.0,
                w + sh.spread.abs() * 2.0,
                h + sh.spread.abs() * 2.0,
            ))
        } else {
            None
        };
        let sp = sh.spread;
        let d = match (s.rect, s.ellipse) {
            (Some(r), _) => rounded(
                -sp,
                -sp,
                w + sp * 2.0,
                h + sp * 2.0,
                r.map(|v| if v > 0.0 { (v + sp).max(0.0) } else { 0.0 }),
                s.smooth,
            ),
            (_, true) => ellipse_d(-sp, -sp, w + sp * 2.0, h + sp * 2.0),
            _ => s.d.clone(),
        };
        let mut attrs = format!(
            " fill=\"{}\" fill-opacity=\"{}\"",
            sh.color.hex(),
            f(sh.color.a)
        );
        if s.rect.is_none() && !s.ellipse && sp > 0.0 {
            let _ = write!(
                attrs,
                " stroke=\"{}\" stroke-opacity=\"{}\" stroke-width=\"{}\" stroke-linejoin=\"round\"",
                sh.color.hex(),
                f(sh.color.a),
                f(sp * 2.0)
            );
        }
        // The filter region is expressed in the shadow's own (offset) space.
        let filter = fid
            .map(|id| format!(" filter=\"url(#{id})\""))
            .unwrap_or_default();
        let _ = write!(
            self.out,
            "<g transform=\"translate({} {})\"{filter}>{}</g>",
            f(sh.x),
            f(sh.y),
            Shape { d, ..s.clone() }.el(&attrs)
        );
    }

    fn inner_shadow(&mut self, s: &Shape, sh: &Shadow, w: f32, h: f32) {
        let cid = self.clip(s);
        let big =
            (w.max(h) + sh.blur * 3.0 + sh.x.abs() + sh.y.abs() + sh.spread.abs()) * 2.0 + 10.0;
        let fid = if sh.blur > 0.0 {
            Some(self.blur_filter(sh.blur / 2.0, w, h))
        } else {
            None
        };
        let hole = transform_d(&s.d, translate(sh.x, sh.y));
        let d = format!(
            "M{} {}H{}V{}H{}Z{}",
            f(-big),
            f(-big),
            f(w + big),
            f(h + big),
            f(-big),
            hole
        );
        let color = format!(
            " fill=\"{}\" fill-opacity=\"{}\"",
            sh.color.hex(),
            f(sh.color.a)
        );
        let spread = if sh.spread > 0.0 {
            format!(
                "<path d=\"{hole}\" fill=\"none\" stroke=\"{}\" stroke-opacity=\"{}\" stroke-width=\"{}\"/>",
                sh.color.hex(),
                f(sh.color.a),
                f(sh.spread * 2.0)
            )
        } else {
            String::new()
        };
        let filter = fid
            .map(|id| format!(" filter=\"url(#{id})\""))
            .unwrap_or_default();
        let _ = write!(
            self.out,
            "<g clip-path=\"url(#{cid})\"><g{filter}><path d=\"{d}\" fill-rule=\"evenodd\"{color}/>{spread}</g></g>"
        );
    }

    fn stroke(&mut self, l: &Laid, s: &Shape, st: &Stroke, w: f32, h: f32) {
        let sw = st.width;
        if sw <= 0.0 {
            return;
        }
        if let (Some(sides), Some(_)) = (st.sides, s.rect) {
            let rects = [
                (0.0, 0.0, w, sw),
                (w - sw, 0.0, sw, h),
                (0.0, h - sw, w, sw),
                (0.0, 0.0, sw, h),
            ];
            let paint = self.paint_attr(&st.paint, w, h, "fill");
            let cid = self.clip(s);
            let _ = write!(self.out, "<g clip-path=\"url(#{cid})\">");
            for (i, (x, y, rw, rh)) in rects.iter().enumerate() {
                if sides[i] {
                    let _ = write!(
                        self.out,
                        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"{paint}/>",
                        f(*x),
                        f(*y),
                        f(*rw),
                        f(*rh)
                    );
                }
            }
            self.out += "</g>";
            return;
        }
        let align = st.align.unwrap_or(if s.closed {
            StrokeAlign::Inside
        } else {
            StrokeAlign::Center
        });
        let align = if s.closed { align } else { StrokeAlign::Center };
        let width = if align == StrokeAlign::Center {
            sw
        } else {
            sw * 2.0
        };
        let mut a = self.paint_attr(&st.paint, w, h, "stroke");
        let _ = write!(
            a,
            " fill=\"none\" stroke-width=\"{}\" stroke-linecap=\"{}\" stroke-linejoin=\"{}\"",
            f(width),
            esc(&st.cap),
            esc(&st.join)
        );
        if !st.dash.is_empty() {
            let d: Vec<String> = st.dash.iter().map(|v| f(*v).to_string()).collect();
            let _ = write!(a, " stroke-dasharray=\"{}\"", d.join(" "));
        }
        if let Some(arrow) = l.n.str("arrow").filter(|_| !s.closed) {
            let color = match &st.paint {
                Paint::Solid(c) => *c,
                _ => Color::BLACK,
            };
            let mid = self.uid("a");
            let _ = write!(
                self.defs,
                "<marker id=\"{mid}\" viewBox=\"0 0 10 10\" refX=\"8\" refY=\"5\" markerWidth=\"{}\" markerHeight=\"{}\" orient=\"auto-start-reverse\" markerUnits=\"userSpaceOnUse\"><path d=\"M1 1L9 5L1 9\" fill=\"none\" stroke=\"{}\" stroke-opacity=\"{}\" stroke-width=\"1.6\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/></marker>",
                f((sw * 4.0).max(8.0)),
                f((sw * 4.0).max(8.0)),
                color.hex(),
                f(color.a)
            );
            if arrow == "end" || arrow == "both" {
                let _ = write!(a, " marker-end=\"url(#{mid})\"");
            }
            if arrow == "start" || arrow == "both" {
                let _ = write!(a, " marker-start=\"url(#{mid})\"");
            }
        }
        match align {
            StrokeAlign::Center => self.out += &s.el(&a),
            StrokeAlign::Inside => {
                let cid = self.clip(s);
                let el = s.el(&a);
                let _ = write!(self.out, "<g clip-path=\"url(#{cid})\">{el}</g>");
            }
            StrokeAlign::Outside => {
                let mid = self.uid("k");
                let pad = sw * 2.0 + 4.0;
                let hole = s.el(" fill=\"black\"");
                let _ = write!(
                    self.defs,
                    "<mask id=\"{mid}\" maskUnits=\"userSpaceOnUse\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"white\"/>{hole}</mask>",
                    f(-pad),
                    f(-pad),
                    f(w + pad * 2.0),
                    f(h + pad * 2.0),
                    f(-pad),
                    f(-pad),
                    f(w + pad * 2.0),
                    f(h + pad * 2.0)
                );
                let el = s.el(&a);
                let _ = write!(self.out, "<g mask=\"url(#{mid})\">{el}</g>");
            }
        }
    }

    /// Whether a clipping frame at (nx, ny) is outside the area a backdrop blur reads: none of
    /// its content shows there (and a layer it hides entirely needs no backdrop).
    fn outside_cull(&self, l: &Laid, nx: f32, ny: f32) -> bool {
        match self.cull {
            Some((x0, y0, x1, y1))
                if clips(l) && self.turned == 0 && !self.keep.contains(&std::ptr::from_ref(l.n)) =>
            {
                nx > x1 || ny > y1 || nx + l.w < x0 || ny + l.h < y0
            }
            _ => false,
        }
    }

    fn children(&mut self, l: &Laid, root: &Laid, nx: f32, ny: f32, shape: Option<&Shape>) {
        let clip = clips(l);
        if self.outside_cull(l, nx, ny) {
            return;
        }
        let mut closes = 0;
        if let (true, Some(s)) = (clip, shape) {
            let cid = self.clip(s);
            let _ = write!(self.out, "<g clip-path=\"url(#{cid})\">");
            closes += 1;
        }
        for c in l.children.iter() {
            if c.n.bool("mask") && c.n.visible() {
                // A mask node hides itself and masks the following siblings (by alpha).
                let saved = std::mem::take(&mut self.out);
                self.emit(c, root, nx, ny);
                let content = std::mem::replace(&mut self.out, saved);
                let mid = self.uid("k");
                let _ = write!(
                    self.defs,
                    "<mask id=\"{mid}\" mask-type=\"alpha\" maskUnits=\"userSpaceOnUse\" x=\"-100000\" y=\"-100000\" width=\"200000\" height=\"200000\">{content}</mask>"
                );
                let _ = write!(self.out, "<g mask=\"url(#{mid})\">");
                closes += 1;
                continue;
            }
            self.emit(c, root, nx, ny);
        }
        for _ in 0..closes {
            self.out += "</g>";
        }
    }

    fn boolean(&mut self, l: &Laid, fills: &[Paint]) {
        let shapes: Vec<String> = l
            .children
            .iter()
            .filter(|c| c.n.visible())
            .filter_map(|c| shape_of(c).map(|s| transform_d(&s.d, node_matrix(c))))
            .collect();
        if shapes.is_empty() {
            return;
        }
        let (w, h) = (l.w, l.h);
        let op = l.n.str("op").unwrap_or("union");
        for p in fills {
            let a = self.paint_attr(p, w, h, "fill");
            match op {
                "subtract" | "difference" => {
                    let mid = self.uid("k");
                    let rest: String = shapes[1..].concat();
                    let _ = write!(
                        self.defs,
                        "<mask id=\"{mid}\" maskUnits=\"userSpaceOnUse\" x=\"-100000\" y=\"-100000\" width=\"200000\" height=\"200000\"><path d=\"{}\" fill=\"white\"/><path d=\"{rest}\" fill=\"black\"/></mask>",
                        shapes[0]
                    );
                    let _ = write!(
                        self.out,
                        "<path d=\"{}\"{a} mask=\"url(#{mid})\"/>",
                        shapes[0]
                    );
                }
                "intersect" => {
                    let mut opened = 0;
                    for d in &shapes[1..] {
                        let cid = self.uid("c");
                        let _ = write!(
                            self.defs,
                            "<clipPath id=\"{cid}\"><path d=\"{d}\"/></clipPath>"
                        );
                        let _ = write!(self.out, "<g clip-path=\"url(#{cid})\">");
                        opened += 1;
                    }
                    let _ = write!(self.out, "<path d=\"{}\"{a}/>", shapes[0]);
                    for _ in 0..opened {
                        self.out += "</g>";
                    }
                }
                "exclude" | "xor" => {
                    let _ = write!(
                        self.out,
                        "<path d=\"{}\" fill-rule=\"evenodd\"{a}/>",
                        shapes.concat()
                    );
                }
                _ => {
                    let _ = write!(self.out, "<path d=\"{}\"{a}/>", shapes.concat());
                }
            }
        }
    }

    fn backdrop(&mut self, l: &Laid, root: &Laid, s: &Shape, amount: f32, nx: f32, ny: f32) {
        let mut sub = Emitter::new(self.ctx, self.mode);
        sub.prefix = format!("{}b{}_", self.prefix, self.counter + 1);
        self.counter += 1;
        sub.stop_at = Some(l.n.id.clone());
        sub.depth = self.depth + 1;
        let std = amount / 2.0;
        // The blur reads up to 3 deviations around the layer (its filter region below).
        let reach = std * 3.0;
        sub.cull = (self.turned == 0).then_some((nx - reach, ny - reach, nx + l.w + reach, ny + l.h + reach));
        ancestors(root, l.n, &mut sub.keep);
        sub.emit(root, root, 0.0, 0.0);
        self.defs += &sub.defs;
        let cid = self.clip(s);
        let fid = self.uid(EFFECT);
        let _ = write!(
            self.defs,
            "<filter id=\"{fid}\" filterUnits=\"userSpaceOnUse\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"><feGaussianBlur stdDeviation=\"{}\" edgeMode=\"duplicate\"/></filter>",
            f(-std * 3.0),
            f(-std * 3.0),
            f(l.w + std * 6.0),
            f(l.h + std * 6.0),
            f(std)
        );
        let _ = write!(
            self.out,
            "<g clip-path=\"url(#{cid})\"><g filter=\"url(#{fid})\"><g transform=\"translate({} {})\">{}</g></g></g>",
            f(-nx),
            f(-ny),
            sub.out
        );
    }

    /// A text's stroke outlines its glyphs, drawn under the fill.
    fn text(&mut self, l: &Laid, tl: &TextLayout, stroke: Option<&Stroke>) {
        let n = l.n;
        let align = n.str("align").unwrap_or("left");
        let (anchor, x) = match align {
            "center" | "middle" => ("middle", l.w / 2.0),
            "right" | "end" => ("end", l.w),
            _ => ("start", 0.0),
        };
        let dy = match n.str("valign") {
            Some("center") | Some("middle") => (l.h - tl.height) / 2.0,
            Some("bottom") | Some("end") => l.h - tl.height,
            _ => 0.0,
        };
        let Some(first) = tl.styles.first() else {
            return;
        };
        let mut stroke_attr = String::new();
        if let Some(st) = stroke {
            stroke_attr = self.paint_attr(&st.paint, l.w, l.h, "stroke");
            let _ = write!(
                stroke_attr,
                " stroke-width=\"{}\" paint-order=\"stroke\" stroke-linejoin=\"round\"",
                f(st.width)
            );
        }
        let _ = write!(
            self.out,
            "<text xml:space=\"preserve\" font-family=\"{}\" font-size=\"{}\"{stroke_attr}>",
            family_list(&first.family),
            f(first.size)
        );
        let mut paint_cache: Vec<Option<String>> = vec![None; tl.styles.len()];
        for line in &tl.lines {
            if line.runs.is_empty() {
                continue;
            }
            let _ = write!(
                self.out,
                "<tspan x=\"{}\" y=\"{}\" text-anchor=\"{anchor}\">",
                f(x),
                f(line.baseline + dy)
            );
            for (i, t) in &line.runs {
                let st = &tl.styles[*i];
                if paint_cache[*i].is_none() {
                    let p = st
                        .fill
                        .first()
                        .cloned()
                        .unwrap_or(Paint::Solid(Color::BLACK));
                    paint_cache[*i] = Some(self.paint_attr(&p, l.w, l.h, "fill"));
                }
                let mut a = format!(
                    " font-family=\"{}\" font-size=\"{}\" font-weight=\"{}\"",
                    family_list(&st.family),
                    f(st.size),
                    st.weight
                );
                if st.italic {
                    a += " font-style=\"italic\"";
                }
                if st.letter_spacing != 0.0 {
                    let _ = write!(a, " letter-spacing=\"{}\"", f(st.letter_spacing));
                }
                if let Some(d) = &st.decoration {
                    let d = if d == "strikethrough" || d == "strike" {
                        "line-through"
                    } else {
                        d.as_str()
                    };
                    let _ = write!(a, " text-decoration=\"{}\"", esc(d));
                }
                a += paint_cache[*i].as_deref().unwrap_or("");
                let _ = write!(self.out, "<tspan{a}>{}</tspan>", esc(t));
            }
            self.out += "</tspan>";
        }
        self.out += "</text>";
        if self.text_bars {
            self.text_bars(tl, anchor, x, dy, paint_cache.iter().flatten().next().map_or("", String::as_str));
        }
    }

    /// One rounded bar per line of a text, as wide as the line and about as high as its
    /// lowercase letters, in the text's color: what a text looks like from afar.
    fn text_bars(&mut self, tl: &TextLayout, anchor: &str, x: f32, dy: f32, fill: &str) {
        self.out += "<g class=\"mq-bars\" opacity=\".45\">";
        for line in tl.lines.iter().filter(|l| !l.runs.is_empty() && l.width > 0.0) {
            let size = line.runs.iter().map(|(i, _)| tl.styles[*i].size).fold(0.0, f32::max);
            let h = size * 0.5;
            let left = match anchor {
                "middle" => x - line.width / 2.0,
                "end" => x - line.width,
                _ => x,
            };
            let _ = write!(
                self.out,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\"{fill}/>",
                f(left),
                f(line.baseline + dy - size * 0.55),
                f(line.width),
                f(h),
                f(h / 2.0)
            );
        }
        self.out += "</g>";
    }

    fn image(&mut self, l: &Laid, shape: Option<&Shape>) {
        let src = l.n.str("src").unwrap_or("placeholder");
        let fit = parse_fit(l.n.str("fit"));
        let (w, h) = (l.w, l.h);
        let Some(href) = self.asset_href(src) else {
            if src != "placeholder" {
                self.warn(l, format!("image '{src}' not found, showing a placeholder"));
            }
            self.placeholder(w, h, shape);
            return;
        };
        let cid = shape.map(|s| self.clip(s));
        let clip = cid
            .map(|c| format!(" clip-path=\"url(#{c})\""))
            .unwrap_or_default();
        if fit == Fit::Tile {
            let a = self.paint_attr(
                &Paint::Image {
                    src: src.into(),
                    fit,
                    opacity: 1.0,
                },
                w,
                h,
                "fill",
            );
            let _ = write!(
                self.out,
                "<rect width=\"{}\" height=\"{}\"{a}{clip}/>",
                f(w),
                f(h)
            );
            return;
        }
        // In the app, a raster image starts at the smallest width; the page asks for a bigger one
        // as it zooms in (viewer.html, sizeImages).
        let href = if self.mode == Mode::Web && crate::render::mime(&href) != "image/svg+xml" {
            format!("{href}?w={}", crate::viewer::IMAGE_WIDTHS[0])
        } else if let (Mode::Raster, true, Some(cache)) = (self.mode, crate::render::resizable(&href), &self.ctx.image_cache) {
            // The renderer picks a copy of the image as wide as it draws it (render::load_image).
            let cache = crate::viewer::percent_encode(&cache.to_string_lossy());
            format!("{href}#w={}&h={}&c={cache}", w.ceil(), h.ceil())
        } else {
            href
        };
        let _ = write!(
            self.out,
            "<g{clip}><image href=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"{}\"/></g>",
            esc(&href),
            f(w),
            f(h),
            aspect(fit)
        );
    }

    fn placeholder(&mut self, w: f32, h: f32, shape: Option<&Shape>) {
        let bg = shape.map(|s| s.el(" fill=\"#e5e7eb\"")).unwrap_or_default();
        let s = (w.min(h) * 0.3).clamp(12.0, 64.0);
        let icon = icons::get("image").unwrap_or("");
        let _ = write!(
            self.out,
            "{bg}<svg x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"#9ca3af\" stroke-width=\"1.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\">{icon}</svg>",
            f((w - s) / 2.0),
            f((h - s) / 2.0),
            f(s),
            f(s)
        );
    }

    fn icon(&mut self, l: &Laid) {
        let name = l.n.str("icon").unwrap_or("");
        let Some(inner) = icons::get(name) else {
            self.ctx.warn_with(|| {
                let sugg = icons::search(name.replace('-', " ").as_str(), 5).join(", ");
                format!("{}: unknown icon '{name}' (try: {sugg})", l.n.id)
            });
            self.placeholder(l.w, l.h, None);
            return;
        };
        let color_v =
            l.n.p
                .get("color")
                .or(l.n.p.get("fill"))
                .cloned()
                .unwrap_or(Value::String("#000".into()));
        let paint = parse_paint(&color_v).unwrap_or_else(|e| {
            self.warn(l, e);
            Paint::Solid(Color::BLACK)
        });
        let stroke = self.paint_attr(&paint, 24.0, 24.0, "stroke");
        let sw = l.n.num("strokeWidth").unwrap_or(2.0);
        let _ = write!(
            self.out,
            "<svg width=\"{}\" height=\"{}\" viewBox=\"0 0 24 24\" fill=\"none\"{stroke} stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\" overflow=\"visible\">{inner}</svg>",
            f(l.w),
            f(l.h),
            f(sw)
        );
    }

    fn raw_svg(&mut self, l: &Laid) {
        let src = l.n.str("svg").unwrap_or("");
        let color = l.n.str("color").and_then(|c| parse_color(c).ok()).map(|c| c.hex());
        // Style sheets would apply to the whole page around the drawing: their rules are made
        // attributes first (usvg), then the sheet is dropped with the rest (`clean_svg`).
        let styled = if src.as_bytes().windows(6).any(|w| w.eq_ignore_ascii_case(b"<style")) {
            inline_styles(src, color.as_deref())
        } else {
            None
        };
        let src = styled.as_deref().unwrap_or(src);
        let Ok(doc) = resvg::usvg::roxmltree::Document::parse(src) else {
            self.warn(l, "invalid svg markup".into());
            self.placeholder(l.w, l.h, None);
            return;
        };
        let root = doc.root_element();
        let prefix = self.uid("s");
        let mut attrs = String::new();
        // The box is the layer's; the layer's color replaces the drawing's.
        let replaced = |name: &str| {
            ["width", "height", "x", "y", "class"].iter().any(|n| name.eq_ignore_ascii_case(n))
                || (color.is_some() && name.eq_ignore_ascii_case("color"))
        };
        for a in root.attributes().filter(|a| !replaced(a.name())) {
            if let Some((name, value)) = clean_attr(&a, &prefix) {
                let _ = write!(attrs, " {name}=\"{}\"", esc(&value));
            }
        }
        if !attrs.contains("viewBox")
            && let Some((w, h)) = crate::layout::svg_size(src)
        {
            let _ = write!(attrs, " viewBox=\"0 0 {} {}\"", f(w), f(h));
        }
        if let Some(c) = &color {
            let _ = write!(attrs, " color=\"{c}\"");
        }
        let mut inner = String::new();
        clean_svg(root, &prefix, &mut inner);
        let _ = write!(
            self.out,
            "<svg xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{}\" height=\"{}\"{attrs}>{inner}</svg>",
            f(l.w),
            f(l.h)
        );
    }
}

/// SVG elements that only draw. Names compare exactly: the page's HTML parser reads `STYLE` as
/// `style`, so any other spelling is dropped too. No script, style sheet, foreignObject, link or
/// animation (which can rewrite attributes).
const DRAWING_ELEMENTS: &[&str] = &[
    "svg", "g", "defs", "symbol", "use", "switch", "title", "desc", "path", "rect", "circle", "ellipse", "line",
    "polyline", "polygon", "text", "tspan", "textPath", "image", "linearGradient", "radialGradient", "stop",
    "pattern", "clipPath", "mask", "marker", "filter", "feBlend", "feColorMatrix", "feComponentTransfer",
    "feComposite", "feConvolveMatrix", "feDiffuseLighting", "feDisplacementMap", "feDistantLight", "feDropShadow",
    "feFlood", "feFuncA", "feFuncB", "feFuncG", "feFuncR", "feGaussianBlur", "feImage", "feMerge", "feMergeNode",
    "feMorphology", "feOffset", "fePointLight", "feSpecularLighting", "feSpotLight", "feTile", "feTurbulence",
];

/// The children of `node`, written back as plain SVG: only drawing elements of SVG (a link keeps
/// its content), no event handler, links only to the drawing's own ids or embedded images, and
/// ids prefixed so two drawings on a page never share one. Markup an agent wrote, or a cloned
/// repository holds, sits in the viewer's page: copied as it is, it could break out of the SVG
/// or restyle the app.
fn clean_svg(node: resvg::usvg::roxmltree::Node, prefix: &str, out: &mut String) {
    const SVG: &str = "http://www.w3.org/2000/svg";
    for c in node.children() {
        if c.is_text() {
            out.push_str(&esc(c.text().unwrap_or("")));
            continue;
        }
        let tag = c.tag_name();
        if !c.is_element() || !matches!(tag.namespace(), None | Some(SVG)) {
            continue;
        }
        if tag.name().eq_ignore_ascii_case("a") {
            clean_svg(c, prefix, out);
            continue;
        }
        if !DRAWING_ELEMENTS.contains(&tag.name()) {
            continue;
        }
        let _ = write!(out, "<{}", tag.name());
        for a in c.attributes() {
            if let Some((name, value)) = clean_attr(&a, prefix) {
                let _ = write!(out, " {name}=\"{}\"", esc(&value));
            }
        }
        out.push('>');
        clean_svg(c, prefix, out);
        let _ = write!(out, "</{}>", tag.name());
    }
}

/// An attribute of agent markup as it may reach the page, None when it may not: no event
/// handler or other namespace, links only to the drawing's own ids (prefixed) or embedded
/// images, ids and `url(#…)` references prefixed. Names reach the page lowercased: `HREF` is a
/// link, `ONLOAD` a handler.
fn clean_attr<'a>(a: &resvg::usvg::roxmltree::Attribute<'a, 'a>, prefix: &str) -> Option<(&'a str, std::borrow::Cow<'a, str>)> {
    use std::borrow::Cow;
    const XLINK: &str = "http://www.w3.org/1999/xlink";
    let (name, value) = (a.name(), a.value());
    let link = name.eq_ignore_ascii_case("href") && matches!(a.namespace(), None | Some(XLINK));
    if name.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("on")) || (a.namespace().is_some() && !link) {
        return None;
    }
    if link {
        let name = if a.namespace().is_some() { "xlink:href" } else { "href" };
        return match value.strip_prefix('#') {
            Some(id) => Some((name, Cow::Owned(format!("#{prefix}_{id}")))),
            None if value.starts_with("data:image/") => Some((name, Cow::Borrowed(value))),
            None => None,
        };
    }
    if name.eq_ignore_ascii_case("id") {
        return Some((name, Cow::Owned(format!("{prefix}_{value}"))));
    }
    if !value.contains("url(") {
        return Some((name, Cow::Borrowed(value)));
    }
    let value = ["url(#", "url('#", "url(\"#"].iter().fold(value.to_string(), |v, u| v.replace(u, &format!("{u}{prefix}_")));
    Some((name, Cow::Owned(value)))
}

/// SVG markup with its style sheets turned into attributes (usvg also draws texts as paths).
/// usvg resolves `currentColor` while it reads: to the layer's `color`, given as the drawing's.
/// Kept per markup and color: the same icon is drawn many times.
fn inline_styles(src: &str, color: Option<&str>) -> Option<String> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    // By hash: the markup is not copied for every drawing that finds it here.
    type Done = HashMap<(u64, Option<String>), Option<String>>;
    static DONE: OnceLock<Mutex<Done>> = OnceLock::new();
    let done = DONE.get_or_init(Default::default);
    let key = (crate::store::fnv1a(src.as_bytes()), color.map(str::to_string));
    if let Some(hit) = done.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return hit.clone();
    }
    let out = crate::render::parse_with(src, color.map(|c| format!("svg {{ color: {c} }}")), None)
        .ok()
        .map(|t| t.to_string(&resvg::usvg::WriteOptions::default()));
    let mut done = done.lock().unwrap_or_else(|e| e.into_inner());
    if done.len() > 256 {
        done.clear();
    }
    done.insert(key, out.clone());
    out
}

fn aspect(fit: Fit) -> &'static str {
    match fit {
        Fit::Cover => "xMidYMid slice",
        Fit::Contain => "xMidYMid meet",
        Fit::Fill | Fit::Tile => "none",
    }
}

fn stops_xml(stops: &[Stop]) -> String {
    let mut s = String::new();
    for st in stops {
        let _ = write!(
            s,
            "<stop offset=\"{}\" stop-color=\"{}\"{}/>",
            f(st.pos.clamp(0.0, 1.0)),
            st.color.hex(),
            if st.color.a < 1.0 {
                format!(" stop-opacity=\"{}\"", f(st.color.a))
            } else {
                String::new()
            }
        );
    }
    s
}

pub fn family_list(family: &str) -> String {
    // System fonts: the installed name for the renderer, the CSS generic names for browsers.
    if let Some(names) = crate::text::system_alias(family) {
        let mut fams: Vec<String> = names.iter().map(|n| format!("'{}'", esc(n))).collect();
        fams.push(esc(crate::text::system_stack(family).unwrap_or("sans-serif")).replace("&quot;", "'"));
        return fams.join(", ");
    }
    let mut fams = vec![format!("'{}'", esc(family))];
    for fb in ["Helvetica Neue", "Arial"] {
        if !family.eq_ignore_ascii_case(fb) {
            fams.push(format!("'{fb}'"));
        }
    }
    fams.push("sans-serif".into());
    fams.join(", ")
}

/// Wrap emitted content in a standalone SVG document.
pub fn document(
    e: &Emitter,
    vb: (f32, f32, f32, f32),
    scale: f32,
    background: Option<&str>,
) -> String {
    let (x, y, w, h) = vb;
    let bg = background
        .map(|c| {
            format!(
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>",
                f(x),
                f(y),
                f(w),
                f(h),
                esc(c)
            )
        })
        .unwrap_or_default();
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{}\" height=\"{}\" viewBox=\"{} {} {} {}\"><defs>{}</defs>{bg}{}</svg>",
        f(w * scale),
        f(h * scale),
        f(x),
        f(y),
        f(w),
        f(h),
        e.defs,
        e.out
    )
}
/// Whether a layer clips its content: frames do unless `clip` is false.
pub(crate) fn clips(l: &Laid) -> bool {
    l.n.ty == crate::model::Ty::Frame && l.n.p.get("clip").and_then(Value::as_bool).unwrap_or(true)
}

