//! Lenient parsing of authored node properties (colors, paints, strokes, shadows, sizes...).
//! Nodes are stored as raw JSON so Claude can write CSS-like shorthands; this module turns
//! those values into typed structures at render time.

use serde_json::{Map, Value};

pub type Props = Map<String, Value>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: f32,
}

impl Color {
    pub const BLACK: Color = Color {
        r: 0,
        g: 0,
        b: 0,
        a: 1.0,
    };
    pub fn hex(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
    /// The color in CSS: `#rrggbb`, or `#rrggbbaa` when it is not opaque (`#000/10` →
    /// `#0000001a`). The code and token exports and the Figma import write colors so.
    pub fn css(&self) -> String {
        match (self.a.clamp(0.0, 1.0) * 255.0).round() as u8 {
            255 => self.hex(),
            a => format!("{}{a:02x}", self.hex()),
        }
    }
    pub fn with_alpha(self, a: f32) -> Color {
        Color {
            a: (self.a * a).clamp(0.0, 1.0),
            ..self
        }
    }
}

const NAMED_COLORS: &[(&str, &str)] = &[
    ("black", "#000000"),
    ("white", "#ffffff"),
    ("red", "#ff0000"),
    ("green", "#008000"),
    ("lime", "#00ff00"),
    ("blue", "#0000ff"),
    ("yellow", "#ffff00"),
    ("orange", "#ffa500"),
    ("purple", "#800080"),
    ("pink", "#ffc0cb"),
    ("gray", "#808080"),
    ("grey", "#808080"),
    ("silver", "#c0c0c0"),
    ("navy", "#000080"),
    ("teal", "#008080"),
    ("aqua", "#00ffff"),
    ("cyan", "#00ffff"),
    ("magenta", "#ff00ff"),
    ("fuchsia", "#ff00ff"),
    ("maroon", "#800000"),
    ("olive", "#808000"),
    ("brown", "#a52a2a"),
    ("gold", "#ffd700"),
    ("indigo", "#4b0082"),
    ("violet", "#ee82ee"),
    ("coral", "#ff7f50"),
    ("salmon", "#fa8072"),
    ("tomato", "#ff6347"),
    ("crimson", "#dc143c"),
    ("beige", "#f5f5dc"),
    ("ivory", "#fffff0"),
    ("khaki", "#f0e68c"),
    ("lavender", "#e6e6fa"),
    ("turquoise", "#40e0d0"),
    ("tan", "#d2b48c"),
    ("skyblue", "#87ceeb"),
    ("whitesmoke", "#f5f5f5"),
    ("gainsboro", "#dcdcdc"),
    ("lightgray", "#d3d3d3"),
    ("lightgrey", "#d3d3d3"),
    ("darkgray", "#a9a9a9"),
    ("darkgrey", "#a9a9a9"),
    ("dimgray", "#696969"),
    ("slategray", "#708090"),
    ("royalblue", "#4169e1"),
    ("dodgerblue", "#1e90ff"),
    ("steelblue", "#4682b4"),
    ("seagreen", "#2e8b57"),
    ("forestgreen", "#228b22"),
    ("orchid", "#da70d6"),
    ("plum", "#dda0dd"),
    ("chocolate", "#d2691e"),
];

pub fn parse_color(s: &str) -> Result<Color, String> {
    parse_color_depth(s.trim(), 0)
}

fn parse_color_depth(s: &str, depth: u8) -> Result<Color, String> {
    if depth > 8 {
        return Err(format!("too many opacities in '{s}'"));
    }
    let lower = s.to_ascii_lowercase();
    if lower == "transparent" || lower == "none" {
        return Ok(Color {
            r: 0,
            g: 0,
            b: 0,
            a: 0.0,
        });
    }
    // "<color>/<opacity%>" shorthand, e.g. "$primary/50" or "#000/10".
    if !lower.contains('(')
        && let Some((base, pct)) = s.rsplit_once('/')
        && let Some(p) = finite(pct.trim_end_matches('%'))
    {
        return Ok(parse_color_depth(base, depth + 1)?.with_alpha(p / 100.0));
    }
    if let Some(name) = s.strip_prefix('$') {
        return Err(format!("unknown variable '${name}'"));
    }
    if let Some(hex) = s.strip_prefix('#') {
        return parse_hex(hex).ok_or_else(|| format!("bad hex color '{s}'"));
    }
    if lower.starts_with("rgb") || lower.starts_with("hsl") {
        return parse_color_fn(&lower).ok_or_else(|| format!("bad color '{s}'"));
    }
    if let Some((_, hex)) = NAMED_COLORS.iter().find(|(n, _)| *n == lower) {
        return parse_hex(&hex[1..]).ok_or_else(|| "bad named color".into());
    }
    Err(format!("unknown color '{s}'"))
}

fn parse_hex(h: &str) -> Option<Color> {
    let h = h.trim();
    if !h.is_ascii() {
        return None;
    }
    let v = |i: usize, n: usize| u8::from_str_radix(&h[i..i + n], 16).ok();
    let dbl = |x: u8| x * 17;
    match h.len() {
        3 => Some(Color {
            r: dbl(v(0, 1)?),
            g: dbl(v(1, 1)?),
            b: dbl(v(2, 1)?),
            a: 1.0,
        }),
        4 => Some(Color {
            r: dbl(v(0, 1)?),
            g: dbl(v(1, 1)?),
            b: dbl(v(2, 1)?),
            a: dbl(v(3, 1)?) as f32 / 255.0,
        }),
        6 => Some(Color {
            r: v(0, 2)?,
            g: v(2, 2)?,
            b: v(4, 2)?,
            a: 1.0,
        }),
        8 => Some(Color {
            r: v(0, 2)?,
            g: v(2, 2)?,
            b: v(4, 2)?,
            a: v(6, 2)? as f32 / 255.0,
        }),
        _ => None,
    }
}

fn parse_color_fn(s: &str) -> Option<Color> {
    let open = s.find('(')?;
    let close = s.rfind(')')?;
    let name = &s[..open];
    let parts: Vec<&str> = s
        .get(open + 1..close)?
        .split([',', ' ', '/'])
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() < 3 {
        return None;
    }
    let num = |p: &str, scale: f32| -> Option<f32> {
        if let Some(pc) = p.strip_suffix('%') {
            Some(finite(pc)? / 100.0 * scale)
        } else {
            finite(p.trim_end_matches("deg"))
        }
    };
    let alpha = match parts.get(3) {
        Some(p) => num(p, 1.0)?,
        None => 1.0,
    };
    if name.starts_with("rgb") {
        Some(Color {
            r: num(parts[0], 255.0)?.round().clamp(0.0, 255.0) as u8,
            g: num(parts[1], 255.0)?.round().clamp(0.0, 255.0) as u8,
            b: num(parts[2], 255.0)?.round().clamp(0.0, 255.0) as u8,
            a: alpha,
        })
    } else {
        let h = num(parts[0], 360.0)?;
        let sat = num(parts[1], 1.0)?;
        let l = num(parts[2], 1.0)?;
        let (r, g, b) = hsl_to_rgb(h, sat, l);
        Some(Color { r, g, b, a: alpha })
    }
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r1, g1, b1) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let f = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (f(r1), f(g1), f(b1))
}

// ---------------------------------------------------------------------------------------------
// Paints

#[derive(Clone, Debug)]
pub struct Stop {
    pub color: Color,
    pub pos: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    Cover,
    Contain,
    Fill,
    Tile,
}

#[derive(Clone, Debug)]
pub enum Paint {
    Solid(Color),
    /// CSS angle semantics: 0 = to top, 90 = to right.
    Linear {
        angle: f32,
        stops: Vec<Stop>,
    },
    /// Center and radius are fractions of the box.
    Radial {
        cx: f32,
        cy: f32,
        r: f32,
        stops: Vec<Stop>,
    },
    Image {
        src: String,
        fit: Fit,
        opacity: f32,
    },
}

pub fn parse_fit(s: Option<&str>) -> Fit {
    match s.unwrap_or("cover") {
        "contain" => Fit::Contain,
        "fill" | "stretch" => Fit::Fill,
        "tile" | "repeat" => Fit::Tile,
        _ => Fit::Cover,
    }
}

pub fn parse_paints(v: &Value) -> Result<Vec<Paint>, String> {
    match v {
        Value::Null => Ok(vec![]),
        Value::Array(items) => items.iter().map(parse_paint).collect(),
        _ => Ok(vec![parse_paint(v)?]),
    }
}

pub fn parse_paint(v: &Value) -> Result<Paint, String> {
    match v {
        Value::String(s) => parse_paint_str(s),
        Value::Object(o) => {
            let ty = o
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or(if o.contains_key("src") {
                    "image"
                } else if o.contains_key("stops") {
                    "linear"
                } else {
                    "solid"
                });
            let opacity = o.get("opacity").and_then(as_num).unwrap_or(1.0);
            match ty {
                "solid" | "color" => {
                    let c = o
                        .get("color")
                        .and_then(Value::as_str)
                        .ok_or("solid paint needs 'color'")?;
                    Ok(Paint::Solid(parse_color(c)?.with_alpha(opacity)))
                }
                "linear" | "radial" => {
                    let stops =
                        parse_stops(o.get("stops").ok_or("gradient needs 'stops'")?, opacity)?;
                    if ty == "linear" {
                        Ok(Paint::Linear {
                            angle: o.get("angle").and_then(as_num).unwrap_or(180.0),
                            stops,
                        })
                    } else {
                        Ok(Paint::Radial {
                            cx: o.get("cx").and_then(as_num).unwrap_or(0.5),
                            cy: o.get("cy").and_then(as_num).unwrap_or(0.5),
                            r: o.get("r").and_then(as_num).unwrap_or(0.5),
                            stops,
                        })
                    }
                }
                "image" => Ok(Paint::Image {
                    src: o
                        .get("src")
                        .and_then(Value::as_str)
                        .ok_or("image paint needs 'src'")?
                        .to_string(),
                    fit: parse_fit(o.get("fit").and_then(Value::as_str)),
                    opacity,
                }),
                other => Err(format!("unknown paint type '{other}'")),
            }
        }
        _ => Err(format!("bad paint {v}")),
    }
}

fn parse_stops(v: &Value, opacity: f32) -> Result<Vec<Stop>, String> {
    let arr = v.as_array().ok_or("'stops' must be an array")?;
    let n = arr.len().max(2) as f32 - 1.0;
    arr.iter()
        .enumerate()
        .map(|(i, s)| {
            let default_pos = i as f32 / n;
            let (c, pos) = match s {
                Value::String(c) => {
                    return parse_stop_str(c, default_pos).map(|s| fade(s, opacity));
                }
                Value::Array(a) => (
                    a.first()
                        .and_then(Value::as_str)
                        .ok_or("stop needs a color")?,
                    a.get(1).and_then(as_num).unwrap_or(default_pos),
                ),
                Value::Object(o) => (
                    o.get("color")
                        .and_then(Value::as_str)
                        .ok_or("stop needs a color")?,
                    o.get("pos")
                        .or(o.get("offset"))
                        .and_then(as_num)
                        .unwrap_or(default_pos),
                ),
                _ => return Err("bad gradient stop".into()),
            };
            let pos = if pos > 1.0 { pos / 100.0 } else { pos };
            Ok(Stop {
                color: parse_color(c)?.with_alpha(opacity),
                pos,
            })
        })
        .collect()
}

fn fade(mut s: Stop, opacity: f32) -> Stop {
    s.color = s.color.with_alpha(opacity);
    s
}

fn parse_stop_str(s: &str, default_pos: f32) -> Result<Stop, String> {
    let words = split_ws(s);
    if words.len() >= 2
        && let Some(p) = words
            .last()
            .unwrap()
            .strip_suffix('%')
            .and_then(finite)
    {
        let color = words[..words.len() - 1].join(" ");
        return Ok(Stop {
            color: parse_color(&color)?,
            pos: p / 100.0,
        });
    }
    Ok(Stop {
        color: parse_color(s)?,
        pos: default_pos,
    })
}

fn parse_paint_str(s: &str) -> Result<Paint, String> {
    let lower = s.trim().to_ascii_lowercase();
    let is_linear = lower.starts_with("linear-gradient");
    if !is_linear && !lower.starts_with("radial-gradient") {
        return Ok(Paint::Solid(parse_color(s)?));
    }
    let open = s.find('(').ok_or("bad gradient")?;
    let close = s.rfind(')').ok_or("bad gradient")?;
    let mut args = split_top(s.get(open + 1..close).ok_or("bad gradient")?, ',');
    let first = args
        .first()
        .map(|a| a.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let mut angle = 180.0;
    let (mut cx, mut cy) = (0.5, 0.5);
    let mut has_head = false;
    if is_linear {
        if let Some(a) = first.strip_suffix("deg") {
            angle = finite(a.trim()).ok_or("bad gradient angle")?;
            has_head = true;
        } else if let Some(a) = first.strip_suffix("turn") {
            angle = finite(a.trim()).ok_or("bad gradient angle")? * 360.0;
            has_head = true;
        } else if let Some(dir) = first.strip_prefix("to ") {
            let has = |w: &str| dir.contains(w);
            angle = match (has("top"), has("bottom"), has("left"), has("right")) {
                (true, _, true, _) => 315.0,
                (true, _, _, true) => 45.0,
                (_, true, true, _) => 225.0,
                (_, true, _, true) => 135.0,
                (true, ..) => 0.0,
                (_, _, true, _) => 270.0,
                (_, _, _, true) => 90.0,
                _ => 180.0,
            };
            has_head = true;
        }
    } else if first.contains("circle") || first.contains("ellipse") || first.starts_with("at ") {
        if let Some(pos) = first.split("at ").nth(1) {
            let p: Vec<f32> = pos
                .split_whitespace()
                .filter_map(|w| match w {
                    "center" => Some(50.0),
                    "left" | "top" => Some(0.0),
                    "right" | "bottom" => Some(100.0),
                    _ => finite(w.trim_end_matches('%')),
                })
                .collect();
            cx = p.first().copied().unwrap_or(50.0) / 100.0;
            cy = p.get(1).copied().unwrap_or(50.0) / 100.0;
        }
        has_head = true;
    }
    if has_head {
        args.remove(0);
    }
    let n = args.len().max(2) as f32 - 1.0;
    let stops = args
        .iter()
        .enumerate()
        .map(|(i, a)| parse_stop_str(a.trim(), i as f32 / n))
        .collect::<Result<Vec<_>, _>>()?;
    if is_linear {
        Ok(Paint::Linear { angle, stops })
    } else {
        Ok(Paint::Radial {
            cx,
            cy,
            r: 0.5,
            stops,
        })
    }
}

/// Split on a separator, ignoring separators nested in parentheses.
pub fn split_top(s: &str, sep: char) -> Vec<String> {
    let mut out = vec![];
    let mut depth = 0;
    let mut cur = String::new();
    for c in s.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if c == sep && depth == 0 {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

/// Split on whitespace, keeping `fn(a, b)` groups together.
pub fn split_ws(s: &str) -> Vec<String> {
    split_top(s, ' ')
        .into_iter()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Strokes

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StrokeAlign {
    Inside,
    Center,
    Outside,
}

#[derive(Clone, Debug)]
pub struct Stroke {
    pub paint: Paint,
    pub width: f32,
    pub align: Option<StrokeAlign>,
    pub dash: Vec<f32>,
    pub cap: String,
    pub join: String,
    /// top, right, bottom, left — only for box shapes.
    pub sides: Option<[bool; 4]>,
}

pub fn parse_strokes(v: &Value) -> Result<Vec<Stroke>, String> {
    match v {
        Value::Null => Ok(vec![]),
        Value::Array(a) => a.iter().map(parse_stroke).collect(),
        _ => Ok(vec![parse_stroke(v)?]),
    }
}

fn parse_stroke(v: &Value) -> Result<Stroke, String> {
    let mut s = Stroke {
        paint: Paint::Solid(Color::BLACK),
        width: 1.0,
        align: None,
        dash: vec![],
        cap: "butt".into(),
        join: "miter".into(),
        sides: None,
    };
    let mut style = "solid".to_string();
    match v {
        Value::String(text) => {
            for w in split_ws(text) {
                let lw = w.to_ascii_lowercase();
                if let Some(n) = as_num_str(&w) {
                    s.width = n;
                } else if ["solid", "dashed", "dotted"].contains(&lw.as_str()) {
                    style = lw;
                } else if ["inside", "outside", "center"].contains(&lw.as_str()) {
                    s.align = Some(parse_align(&lw));
                } else {
                    s.paint = parse_paint_str(&w)?;
                }
            }
        }
        Value::Number(n) => s.width = n.as_f64().unwrap_or(1.0) as f32,
        Value::Object(o) => {
            if let Some(p) = o.get("color").or(o.get("paint")).or(o.get("fill")) {
                s.paint = parse_paint(p)?;
            }
            if let Some(w) = o.get("width").and_then(as_num) {
                s.width = w;
            }
            if let Some(a) = o.get("align").and_then(Value::as_str) {
                s.align = Some(parse_align(a));
            }
            if let Some(st) = o.get("style").and_then(Value::as_str) {
                style = st.to_string();
            }
            if let Some(d) = o.get("dash") {
                s.dash = match d {
                    Value::Array(a) => a.iter().filter_map(as_num).collect(),
                    other => as_num(other).map(|n| vec![n, n]).unwrap_or_default(),
                };
            }
            if let Some(c) = o.get("cap").and_then(Value::as_str) {
                s.cap = c.into();
            }
            if let Some(j) = o.get("join").and_then(Value::as_str) {
                s.join = j.into();
            }
            if let Some(Value::Array(sides)) = o.get("sides") {
                let has = |n: &str| sides.iter().any(|v| v.as_str() == Some(n));
                s.sides = Some([has("top"), has("right"), has("bottom"), has("left")]);
            }
        }
        _ => return Err(format!("bad stroke {v}")),
    }
    if s.dash.is_empty() {
        match style.as_str() {
            "dashed" => s.dash = vec![(s.width * 3.0).max(4.0), (s.width * 2.0).max(3.0)],
            "dotted" => {
                s.dash = vec![0.01, s.width * 2.0];
                s.cap = "round".into();
            }
            _ => {}
        }
    }
    Ok(s)
}

fn parse_align(s: &str) -> StrokeAlign {
    match s {
        "outside" => StrokeAlign::Outside,
        "center" => StrokeAlign::Center,
        _ => StrokeAlign::Inside,
    }
}

// ---------------------------------------------------------------------------------------------
// Shadows

#[derive(Clone, Debug)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Color,
    pub inset: bool,
}

pub fn parse_shadows(v: &Value) -> Result<Vec<Shadow>, String> {
    match v {
        Value::Null => Ok(vec![]),
        Value::Array(a) => a.iter().map(parse_shadow).collect(),
        Value::String(s) => split_top(s, ',')
            .iter()
            .map(|p| parse_shadow_str(p))
            .collect(),
        _ => Ok(vec![parse_shadow(v)?]),
    }
}

fn parse_shadow(v: &Value) -> Result<Shadow, String> {
    match v {
        Value::String(s) => parse_shadow_str(s),
        Value::Object(o) => Ok(Shadow {
            x: o.get("x").and_then(as_num).unwrap_or(0.0),
            y: o.get("y").and_then(as_num).unwrap_or(4.0),
            blur: o.get("blur").and_then(as_num).unwrap_or(8.0),
            spread: o.get("spread").and_then(as_num).unwrap_or(0.0),
            color: parse_color(
                o.get("color")
                    .and_then(Value::as_str)
                    .unwrap_or("#00000040"),
            )?,
            inset: o.get("inset").and_then(Value::as_bool).unwrap_or(false),
        }),
        _ => Err(format!("bad shadow {v}")),
    }
}

fn parse_shadow_str(s: &str) -> Result<Shadow, String> {
    let mut nums = vec![];
    let mut color = Color {
        r: 0,
        g: 0,
        b: 0,
        a: 0.25,
    };
    let mut inset = false;
    for w in split_ws(s) {
        if w == "inset" {
            inset = true;
        } else if let Some(n) = as_num_str(&w) {
            nums.push(n);
        } else {
            color = parse_color(&w)?;
        }
    }
    Ok(Shadow {
        x: nums.first().copied().unwrap_or(0.0),
        y: nums.get(1).copied().unwrap_or(0.0),
        blur: nums.get(2).copied().unwrap_or(0.0),
        spread: nums.get(3).copied().unwrap_or(0.0),
        color,
        inset,
    })
}

// ---------------------------------------------------------------------------------------------
// Numbers, sizes, boxes

/// A number prop, or "12px". Never NaN or infinite ("inf", 1e300): sizes and counts made from
/// those would loop or allocate without end.
pub fn as_num(v: &Value) -> Option<f32> {
    match v {
        Value::Number(n) => n.as_f64().map(|f| f as f32).filter(|f| f.is_finite()),
        Value::String(s) => as_num_str(s),
        _ => None,
    }
}

pub fn as_num_str(s: &str) -> Option<f32> {
    finite(s.trim().trim_end_matches("px"))
}

/// Whether a layer is a section (a group of screens on a page, as in Figma).
pub(crate) fn is_section(v: &Value) -> bool {
    v.get("type").and_then(Value::as_str) == Some("section")
}

/// A number written in text, never NaN or infinite ("inf", "NaN", "1e99").
pub(crate) fn finite(s: &str) -> Option<f32> {
    s.parse::<f32>().ok().filter(|f| f.is_finite())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dim {
    Fixed(f32),
    Hug,
    /// Grow weight.
    Fill(f32),
    /// Fraction of the parent's inner size.
    Pct(f32),
}

pub fn parse_dim(v: Option<&Value>) -> Option<Dim> {
    match v? {
        Value::Number(_) => as_num(v?).map(Dim::Fixed),
        Value::String(s) => {
            let s = s.trim();
            match s {
                "hug" | "auto" | "fit" => Some(Dim::Hug),
                "fill" | "stretch" => Some(Dim::Fill(1.0)),
                _ => {
                    if let Some(p) = s.strip_suffix('%') {
                        finite(p).map(|p| Dim::Pct(p / 100.0))
                    } else if let Some(g) = s.strip_prefix("fill:") {
                        finite(g).map(Dim::Fill)
                    } else {
                        as_num_str(s).map(Dim::Fixed)
                    }
                }
            }
        }
        _ => None,
    }
}

/// Values of a CSS-like box shorthand, top, right, bottom, left: n | [v, h] | [t, h, b] |
/// [t, r, b, l] | {top, right, bottom, left, x, y}. In an object, a side whose value is not
/// `usable` takes `y` (top, bottom) or `x` (right, left) instead. A string is one value.
pub fn box_sides(v: &Value, usable: impl Fn(&Value) -> bool) -> [Option<&Value>; 4] {
    match v {
        Value::Array(a) => match a.len() {
            0 => [None; 4],
            1 => [Some(&a[0]); 4],
            2 => [Some(&a[0]), Some(&a[1]), Some(&a[0]), Some(&a[1])],
            3 => [Some(&a[0]), Some(&a[1]), Some(&a[2]), Some(&a[1])],
            _ => [Some(&a[0]), Some(&a[1]), Some(&a[2]), Some(&a[3])],
        },
        Value::Object(o) => {
            let side = |k: &str| o.get(k).filter(|v| usable(v));
            let (x, y) = (side("x"), side("y"));
            [side("top").or(y), side("right").or(x), side("bottom").or(y), side("left").or(x)]
        }
        other => [Some(other); 4],
    }
}

/// CSS-like box shorthand in pixels (see [`box_sides`]); a string lists the sides ("8 16").
/// A radius that makes a pill (`full`, `pill`, `round`, a percentage): every corner rounded to
/// half the shorter side. The drawing, the code export and the audit read it the same way.
pub fn is_pill_radius(v: &Value) -> bool {
    v.as_str().map(str::trim).is_some_and(|s| matches!(s, "full" | "pill" | "round") || s.ends_with('%'))
}

pub fn parse_box(v: Option<&Value>) -> [f32; 4] {
    match v {
        Some(Value::String(s)) => {
            let parts: Vec<Value> = s
                .split_whitespace()
                .filter_map(as_num_str)
                .map(Value::from)
                .collect();
            parse_box(Some(&Value::Array(parts)))
        }
        Some(v) => box_sides(v, |x| as_num(x).is_some()).map(|s| s.and_then(as_num).unwrap_or(0.0)),
        None => [0.0; 4],
    }
}

pub fn parse_weight(v: Option<&Value>) -> u16 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(400.0) as u16,
        Some(Value::String(s)) => {
            match s.to_ascii_lowercase().replace(['-', ' ', '_'], "").as_str() {
                "thin" | "hairline" => 100,
                "extralight" | "ultralight" => 200,
                "light" => 300,
                "medium" => 500,
                "semibold" | "demibold" => 600,
                "bold" => 700,
                "extrabold" | "ultrabold" => 800,
                "black" | "heavy" => 900,
                other => other.parse().unwrap_or(400),
            }
        }
        _ => 400,
    }
}

// ---------------------------------------------------------------------------------------------
// Node types and known keys

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ty {
    Page,
    Frame,
    Group,
    Rect,
    Ellipse,
    Text,
    Image,
    Icon,
    Svg,
    Path,
    Line,
    Polygon,
    Star,
    Boolean,
}

impl Ty {
    pub fn parse(s: &str) -> Option<Ty> {
        Some(match s {
            "frame" | "component" | "board" | "artboard" | "section" => Ty::Frame,
            "group" => Ty::Group,
            "rect" | "rectangle" => Ty::Rect,
            "ellipse" | "circle" => Ty::Ellipse,
            "text" => Ty::Text,
            "image" | "img" => Ty::Image,
            "icon" => Ty::Icon,
            "svg" => Ty::Svg,
            "path" | "vector" => Ty::Path,
            "line" | "arrow" => Ty::Line,
            "polygon" | "triangle" => Ty::Polygon,
            "star" => Ty::Star,
            "boolean" | "bool" => Ty::Boolean,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Ty::Page => "page",
            Ty::Frame => "frame",
            Ty::Group => "group",
            Ty::Rect => "rect",
            Ty::Ellipse => "ellipse",
            Ty::Text => "text",
            Ty::Image => "image",
            Ty::Icon => "icon",
            Ty::Svg => "svg",
            Ty::Path => "path",
            Ty::Line => "line",
            Ty::Polygon => "polygon",
            Ty::Star => "star",
            Ty::Boolean => "boolean",
        }
    }
}

/// Infer the type from the keys when "type" is omitted.
pub fn infer_type(p: &Props) -> &'static str {
    if p.contains_key("of") {
        "instance"
    } else if p.contains_key("text") || p.contains_key("spans") {
        "text"
    } else if p.contains_key("icon") {
        "icon"
    } else if p.contains_key("src") {
        "image"
    } else if p.contains_key("svg") {
        "svg"
    } else if p.contains_key("d") {
        "path"
    } else if p.contains_key("x2") || p.contains_key("y2") {
        "line"
    } else if p.contains_key("children") || p.contains_key("layout") {
        "frame"
    } else {
        "rect"
    }
}

pub fn node_type(p: &Props) -> String {
    p.get("type")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| infer_type(p).to_string())
}

pub const KNOWN_KEYS: &[&str] = &[
    // common
    "id",
    "type",
    "name",
    "x",
    "y",
    "w",
    "h",
    "right",
    "bottom",
    "minW",
    "maxW",
    "minH",
    "maxH",
    "rotation",
    "flipX",
    "flipY",
    "opacity",
    "blend",
    "visible",
    "fill",
    "stroke",
    "radius",
    "shadow",
    "blur",
    "backdropBlur",
    "absolute",
    "alignSelf",
    "colSpan",
    "mask",
    "component",
    "note",
    "children",
    "of",
    "overrides",
    "size",
    // containers
    "layout",
    "gap",
    "rowGap",
    "colGap",
    "padding",
    "align",
    "justify",
    "wrap",
    "columns",
    "clip",
    "op",
    // text
    "text",
    "spans",
    "font",
    "weight",
    "italic",
    "color",
    "lineHeight",
    "letterSpacing",
    "valign",
    "decoration",
    "transform",
    "maxLines",
    "textStyle",
    // others
    "src",
    "fit",
    "icon",
    "strokeWidth",
    "svg",
    "d",
    "viewBox",
    "fillRule",
    "arrow",
    "x2",
    "y2",
    "sides",
    "points",
    "innerRadius",
    // components, variables, extra design features
    "variant",
    "props",
    "modes",
    "cornerSmoothing",
    "arc",
    "filter",
    "paragraphSpacing",
    "list",
    "set",
    // code handoff: element, link (anchor), behaviour when the screen scrolls, the project
    // file that draws the layer
    "as",
    "link",
    "scroll",
    "source",
];

/// Values of the code-handoff props that are not understood (`as`, `scroll`, `source`).
pub fn bad_values(p: &Props) -> Vec<String> {
    let mut out = vec![];
    if let Some(v) = p.get("source") {
        let ok = v.as_str().is_some_and(crate::sync::is_relative_source);
        if !ok {
            out.push(format!("source {v} (a path in the project, e.g. src/components/Button.tsx)"));
        }
    }
    if let Some(v) = p.get("as").and_then(Value::as_str).filter(|v| !crate::codegen::ELEMENTS.contains(v)) {
        out.push(format!("as \"{v}\" (one of {})", crate::codegen::ELEMENTS.join(", ")));
    }
    if let Some(v) = p.get("scroll").and_then(Value::as_str).filter(|v| !matches!(*v, "fixed" | "sticky")) {
        out.push(format!("scroll \"{v}\" (fixed or sticky)"));
    }
    out
}

pub fn unknown_keys(p: &Props) -> Vec<String> {
    p.keys()
        .filter(|k| !KNOWN_KEYS.contains(&k.as_str()))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rgba(s: &str) -> (String, f32) {
        let c = parse_color(s).unwrap();
        (c.hex(), c.a)
    }

    fn linear(s: &str) -> Result<(f32, Vec<f32>), String> {
        match parse_paint(&json!(s))? {
            Paint::Linear { angle, stops } => Ok((angle, stops.iter().map(|s| s.pos).collect())),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn colors() {
        // CSS Color 4: hsl(120 100% 50%) and hsl(120deg, 100%, 50%) are lime, #00ff00.
        assert_eq!(rgba("hsl(120 100% 50%)"), ("#00ff00".into(), 1.0));
        assert_eq!(rgba("hsl(120deg, 100%, 50%)"), ("#00ff00".into(), 1.0));
        assert_eq!(rgba("hsl(0 100% 50% / 50%)"), ("#ff0000".into(), 0.5));
        assert_eq!(rgba("rgba(0, 0, 255, 0.25)"), ("#0000ff".into(), 0.25));
        assert_eq!(rgba("#0f08"), ("#00ff00".into(), 136.0 / 255.0));
        // "<color>/<opacity>": a variable resolves to a color first, then the opacity applies.
        assert_eq!(rgba("red/50"), ("#ff0000".into(), 0.5));
        assert_eq!(rgba("#000/10%"), ("#000000".into(), 0.1));
        assert!(parse_color("$brand/50").unwrap_err().contains("unknown variable '$brand'"));
        // Never an opacity or a channel that is not a number.
        for bad in ["red/inf", "red/NaN", "rgb(NaN, 0, 0)", "hsl(inf 100% 50%)"] {
            assert!(parse_color(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn gradients() {
        // CSS Images 3: "to top" is 0deg, "to right" 90deg, the default "to bottom" 180deg, and
        // 1turn is 360deg.
        assert_eq!(linear("linear-gradient(to top, red, blue)").unwrap(), (0.0, vec![0.0, 1.0]));
        assert_eq!(linear("linear-gradient(to right, red, blue)").unwrap().0, 90.0);
        assert_eq!(linear("linear-gradient(red, blue)").unwrap().0, 180.0);
        assert_eq!(linear("linear-gradient(0.25turn, red, blue)").unwrap().0, 90.0);
        assert_eq!(linear("linear-gradient(45deg, red 20%, blue 80%)").unwrap(), (45.0, vec![0.2, 0.8]));
        for bad in ["linear-gradient(infdeg, red, blue)", "linear-gradient(NaNturn, red, blue)", "linear-gradient(red inf%, blue)"] {
            assert!(linear(bad).is_err(), "{bad}");
        }
        let Paint::Radial { cx, cy, .. } = parse_paint(&json!("radial-gradient(circle at 25% 75%, red, blue)")).unwrap() else { panic!() };
        assert_eq!((cx, cy), (0.25, 0.75));
        let Paint::Radial { cx, cy, .. } = parse_paint(&json!("radial-gradient(circle at inf% NaN%, red, blue)")).unwrap() else { panic!() };
        assert_eq!((cx, cy), (0.5, 0.5), "positions that are not numbers stay centered");
    }

    #[test]
    fn boxes_and_dimensions() {
        // CSS box shorthand: 1 value all sides; 2 vertical, horizontal; 3 top, horizontal,
        // bottom; 4 top, right, bottom, left.
        assert_eq!(parse_box(Some(&json!(8))), [8.0; 4]);
        assert_eq!(parse_box(Some(&json!("8 16"))), [8.0, 16.0, 8.0, 16.0]);
        assert_eq!(parse_box(Some(&json!([1, 2, 3]))), [1.0, 2.0, 3.0, 2.0]);
        assert_eq!(parse_box(Some(&json!([1, 2, 3, 4]))), [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(parse_box(Some(&json!({"x": 4, "top": 1}))), [1.0, 4.0, 0.0, 4.0]);
        assert_eq!(parse_dim(Some(&json!("50%"))), Some(Dim::Pct(0.5)));
        assert_eq!(parse_dim(Some(&json!("fill:2"))), Some(Dim::Fill(2.0)));
        assert_eq!(parse_dim(Some(&json!("inf%"))), None);
    }

    #[test]
    fn shadows() {
        let s = &parse_shadows(&json!("0 4px 8px rgba(0,0,0,0.25), inset 1 2 red")).unwrap();
        assert_eq!((s[0].x, s[0].y, s[0].blur, s[0].spread, s[0].inset), (0.0, 4.0, 8.0, 0.0, false));
        assert_eq!((s[0].color.hex(), s[0].color.a), ("#000000".into(), 0.25));
        assert_eq!((s[1].x, s[1].y, s[1].blur, s[1].inset, s[1].color.hex()), (1.0, 2.0, 0.0, true, "#ff0000".into()));
    }
}
