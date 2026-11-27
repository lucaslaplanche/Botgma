//! Code from a maquette: a screen or a component as HTML or JSX with Tailwind classes, so an
//! agent starts from markup that already matches the design instead of translating it by
//! hand. Auto-layout becomes flex/grid, variables become the utilities of the Tailwind theme
//! `export_tokens` writes (`$space.4` → `p-4`, `$color.text` → `text-text`), text styles
//! become `text-<style>`, instances become components (JSX) or their expanded markup (HTML),
//! `as` picks the element, `link` makes an anchor to another screen and `scroll` gives
//! fixed / sticky. It is a faithful starting point, not a final implementation: the header
//! lists what the agent still has to do (other device versions, components, notes).

use crate::components::{self, Library};
use crate::model::{node_type, parse_weight};
use crate::render;
use crate::svg::Mode;
use crate::store::{Project, Store};
use crate::tokens_export::{slug, utility};
use crate::vars::Vars;
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::fmt::Write;

#[derive(Clone, Copy, PartialEq)]
pub enum Format {
    Html,
    Jsx,
}

impl Format {
    pub fn parse(s: Option<&str>) -> Result<Format, String> {
        match s.unwrap_or("jsx") {
            "jsx" | "react" | "tsx" => Ok(Format::Jsx),
            "html" => Ok(Format::Html),
            other => Err(format!("unknown format '{other}': use jsx or html")),
        }
    }
}

/// Elements `as` can name (semantic HTML).
pub const ELEMENTS: &[&str] = &[
    "a", "article", "aside", "button", "footer", "form", "h1", "h2", "h3", "h4", "h5", "h6",
    "header", "img", "input", "label", "li", "main", "nav", "ol", "p", "section", "select",
    "span", "textarea", "ul",
];

/// Device page kinds, in breakpoint order.
const DEVICES: &[&str] = &["mobile", "tablet", "desktop"];

/// Code of node `id` (a screen, a component or any layer).
pub fn generate(store: &Store, p: &Project, id: &str, format: Format) -> Result<String, String> {
    let page = p.page_of(id).ok_or_else(|| format!("node '{id}' not found"))?;
    let node = p.find(id).ok_or_else(|| format!("node '{id}' not found"))?;
    let lib = p.components();
    let vars = Vars::new(&p.variables);
    let mut g = Gen { store, p, lib: &lib, vars: &vars, format, out: String::new(), used: BTreeSet::new(), notes: BTreeSet::new(), in_component: false, phrasing: false };
    let screen = screen_info(p, page, id);
    let main = node.get("component").and_then(Value::as_str);
    let name = node.get("name").and_then(Value::as_str).unwrap_or("Layer");
    match (format, main) {
        (Format::Jsx, Some(comp)) => g.component_definition(node, comp),
        (Format::Jsx, None) => {
            g.line(0, &format!("export default function {}() {{", pascal(name)));
            g.line(1, "return (");
            g.node(node, None, 2, screen.is_some());
            g.line(1, ");");
            g.line(0, "}");
        }
        (Format::Html, _) => {
            // A main component shows its default property values.
            let mut node = node.clone();
            if let Some(defaults) = node.get("props").and_then(Value::as_object).cloned() {
                components::fill_placeholders(&mut node, &defaults);
            }
            g.node(&node, None, 0, screen.is_some());
        }
    }
    Ok(g.header(p, page, id, node, screen.as_ref()) + &g.out)
}

struct Gen<'a> {
    store: &'a Store,
    p: &'a Project,
    lib: &'a Library,
    vars: &'a Vars<'a>,
    format: Format,
    out: String,
    /// Components used by instances (JSX), for the header.
    used: BTreeSet<String>,
    notes: BTreeSet<String>,
    /// Inside a component definition (JSX): `{prop}` placeholders are expressions.
    in_component: bool,
    /// Inside an element that only takes phrasing content (button, a, label, h1…): texts are
    /// spans, not paragraphs.
    phrasing: bool,
}

/// Elements whose content must be phrasing content (no <p> or <div> inside).
const PHRASING: &[&str] = &["a", "button", "label", "h1", "h2", "h3", "h4", "h5", "h6", "p", "span", "li"];

/// A screen: a frame at the top of a device page or inside one of its sections.
struct Screen {
    name: String,
    /// The same screen on the other device pages (same name): (device, id, w, h).
    others: Vec<(String, String, f64, f64)>,
}

fn screen_info(p: &Project, page: usize, id: &str) -> Option<Screen> {
    let pg = &p.pages[page];
    let kind = pg.kind.as_deref()?;
    if !DEVICES.contains(&kind) {
        return None;
    }
    let screens = |list: &[Value]| -> Vec<Value> {
        list.iter()
            .flat_map(|v| if v.get("type").and_then(Value::as_str) == Some("section") { v.get("children").and_then(Value::as_array).cloned().unwrap_or_default() } else { vec![v.clone()] })
            .collect()
    };
    let me = screens(&pg.children).into_iter().find(|v| v.get("id").and_then(Value::as_str) == Some(id))?;
    let name = me.get("name").and_then(Value::as_str).unwrap_or("Screen").to_string();
    let mut others = vec![];
    for other in p.pages.iter().filter(|o| o.id != pg.id) {
        let Some(k) = other.kind.as_deref().filter(|k| DEVICES.contains(k)) else { continue };
        for s in screens(&other.children) {
            if s.get("name").and_then(Value::as_str).is_some_and(|n| n.eq_ignore_ascii_case(&name)) {
                let num = |key: &str| s.get(key).and_then(Value::as_f64).unwrap_or(0.0);
                others.push((k.to_string(), s.get("id").and_then(Value::as_str).unwrap_or("").to_string(), num("w"), num("h")));
            }
        }
    }
    others.sort_by_key(|o| DEVICES.iter().position(|d| *d == o.0));
    Some(Screen { name, others })
}

/// `Button/Primary` → `ButtonPrimary`.
fn pascal(name: &str) -> String {
    let s: String = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w[..1].to_ascii_uppercase() + &w[1..])
        .collect();
    if s.starts_with(|c: char| c.is_ascii_digit()) || s.is_empty() { format!("C{s}") } else { s }
}

fn esc_attr(s: &str) -> String {
    s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().trim_end_matches("px").parse().ok(),
        _ => None,
    }
}

fn fmt_num(n: f64) -> String {
    let r = (n * 100.0).round() / 100.0;
    if r.fract() == 0.0 { format!("{}", r as i64) } else { format!("{r}") }
}

impl Gen<'_> {
    fn line(&mut self, depth: usize, s: &str) {
        let _ = writeln!(self.out, "{}{s}", "  ".repeat(depth));
    }

    fn class_attr(&self) -> &'static str {
        if self.format == Format::Jsx { "className" } else { "class" }
    }

    /// Text content: HTML-escaped, and braces kept literal in JSX. `{prop}` placeholders of a
    /// component definition stay expressions.
    fn text(&self, s: &str, placeholders: bool) -> String {
        let html = s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        if self.format == Format::Html {
            return html;
        }
        let mut out = String::new();
        let mut rest = html.as_str();
        while let Some(i) = rest.find(['{', '}']) {
            out += &rest[..i];
            let c = &rest[i..i + 1];
            if c == "{" && placeholders && self.in_component && let Some(end) = rest[i..].find('}') {
                let name = &rest[i + 1..i + end];
                if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    out += &format!("{{{name}}}");
                    rest = &rest[i + end + 1..];
                    continue;
                }
            }
            out += &format!("{{\"{c}\"}}");
            rest = &rest[i + 1..];
        }
        out + rest
    }

    // --- values to utilities -----------------------------------------------------------------

    /// `$space.4` → `4` (spacing utilities); 16 → `4`; 13 → `[13px]`.
    fn spacing(&self, v: &Value) -> Option<String> {
        if let Some(name) = v.as_str().and_then(|s| s.strip_prefix('$')) {
            return match utility(self.vars, name) {
                Some(("spacing", key)) => Some(key),
                _ => self.vars.resolve(name, &Default::default()).as_ref().and_then(|r| self.spacing(r)),
            };
        }
        let n = num(v)?;
        // Tailwind v4 spacing utilities take any multiple of 0.25rem (4px), halves included.
        Some(if n >= 0.0 && (n / 2.0).fract() == 0.0 { fmt_num(n / 4.0) } else { format!("[{}px]", fmt_num(n)) })
    }

    /// A color as a utility suffix: `$color.text` → `text`, `$color.primary/50` → `primary/50`,
    /// `#ff0000` → `[#ff0000]`.
    fn color(&mut self, v: &Value) -> Option<String> {
        let s = v.as_str()?.trim();
        if let Some(name) = s.strip_prefix('$') {
            let (name, alpha) = name.split_once('/').map_or((name, None), |(n, a)| (n, Some(a)));
            let key = match utility(self.vars, name) {
                Some(("color", key)) => key,
                _ => slug(name),
            };
            return Some(alpha.map_or(key.clone(), |a| format!("{key}/{a}")));
        }
        match s.to_ascii_lowercase().as_str() {
            "#fff" | "#ffffff" => return Some("white".into()),
            "#000" | "#000000" => return Some("black".into()),
            _ => {}
        }
        match s {
            "white" | "black" | "transparent" | "currentColor" => Some(if s == "currentColor" { "current".into() } else { s.into() }),
            _ if s.starts_with('#') || s.starts_with("rgb") || s.starts_with("hsl") => Some(format!("[{}]", s.replace(' ', "_"))),
            _ => {
                self.notes.insert(format!("paint '{s}' has no utility: see `render`"));
                None
            }
        }
    }

    fn radius(&self, v: &Value) -> Option<String> {
        if let Some(name) = v.as_str().and_then(|s| s.strip_prefix('$')) {
            return Some(match utility(self.vars, name) {
                Some(("radius", key)) => format!("rounded-{key}"),
                _ => format!("rounded-[var(--{})]", slug(name)),
            });
        }
        if let Some(list) = v.as_array() {
            let parts: Vec<String> = list.iter().map(|x| num(x).map_or("0".into(), |n| format!("{}px", fmt_num(n)))).collect();
            return Some(format!("rounded-[{}]", parts.join("_")));
        }
        let n = num(v)?;
        Some(match n {
            n if n <= 0.0 => return None,
            n if n >= 999.0 => "rounded-full".into(),
            n => format!("rounded-[{}px]", fmt_num(n)),
        })
    }

    fn weight(v: &Value) -> String {
        match parse_weight(Some(v)) {
            100 => "font-thin".into(),
            200 => "font-extralight".into(),
            300 => "font-light".into(),
            400 => "font-normal".into(),
            500 => "font-medium".into(),
            600 => "font-semibold".into(),
            700 => "font-bold".into(),
            800 => "font-extrabold".into(),
            900 => "font-black".into(),
            w => format!("font-[{w}]"),
        }
    }

    /// Box classes common to every element: size, spacing, paint, position.
    fn box_classes(&mut self, o: &Map<String, Value>, parent: Option<&str>, screen_root: bool) -> Vec<String> {
        let mut c: Vec<String> = vec![];
        // Layout of this frame.
        match o.get("layout").and_then(Value::as_str) {
            Some("row") => c.push("flex".into()),
            Some("column") => c.extend(["flex".into(), "flex-col".into()]),
            Some("grid") => {
                c.push("grid".into());
                match o.get("columns") {
                    Some(Value::Array(cols)) => {
                        let parts: Vec<String> = cols.iter().map(|x| num(x).map_or_else(|| x.as_str().unwrap_or("1fr").to_string(), |n| format!("{}px", fmt_num(n)))).collect();
                        c.push(format!("grid-cols-[{}]", parts.join("_")));
                    }
                    Some(v) => c.push(format!("grid-cols-{}", num(v).map_or("1".into(), fmt_num))),
                    None => {}
                }
            }
            _ => {}
        }
        if let Some(gap) = o.get("gap") {
            if gap.as_str() == Some("auto") {
                c.push("justify-between".into());
            } else if let Some(s) = self.spacing(gap) {
                c.push(format!("gap-{s}"));
            }
        }
        for (key, prefix) in [("rowGap", "gap-y"), ("colGap", "gap-x")] {
            if let Some(s) = o.get(key).and_then(|v| self.spacing(v)) {
                c.push(format!("{prefix}-{s}"));
            }
        }
        if o.get("wrap").and_then(Value::as_bool) == Some(true) {
            c.push("flex-wrap".into());
        }
        if let Some(a) = o.get("align").and_then(Value::as_str).filter(|_| o.contains_key("layout")) {
            c.push(format!("items-{}", a));
        }
        if let Some(j) = o.get("justify").and_then(Value::as_str) {
            c.push(format!("justify-{j}"));
        }
        // Padding: n | [v, h] | [t, r, b, l].
        match o.get("padding") {
            Some(Value::Array(p)) if p.len() == 2 => {
                for (v, prefix) in p.iter().zip(["py", "px"]) {
                    if let Some(s) = self.spacing(v).filter(|s| s != "0") {
                        c.push(format!("{prefix}-{s}"));
                    }
                }
            }
            Some(Value::Array(p)) if p.len() == 4 => {
                for (v, prefix) in p.iter().zip(["pt", "pr", "pb", "pl"]) {
                    if let Some(s) = self.spacing(v).filter(|s| s != "0") {
                        c.push(format!("{prefix}-{s}"));
                    }
                }
            }
            Some(v) => {
                if let Some(s) = self.spacing(v).filter(|s| s != "0") {
                    c.push(format!("p-{s}"));
                }
            }
            None => {}
        }
        // Size. A screen's root takes the viewport width: its fixed width is the device's.
        let main_axis_row = parent == Some("row");
        for (key, axis, cross_full) in [("w", "w", "w-full"), ("h", "h", "h-full")] {
            if screen_root && key == "w" {
                c.push("w-full".into());
                continue;
            }
            if screen_root && key == "h" {
                c.push("min-h-screen".into());
                continue;
            }
            let Some(v) = o.get(key) else { continue };
            match v.as_str() {
                Some("hug") => {}
                Some(s) if s.starts_with("fill") => {
                    let grow = s.strip_prefix("fill:").and_then(|g| g.parse::<f64>().ok());
                    let on_main = (key == "w") == main_axis_row && parent.is_some_and(|l| l != "grid");
                    if on_main {
                        c.push(grow.map_or("flex-1".into(), |g| format!("flex-[{}]", fmt_num(g))));
                        c.push(if key == "w" { "min-w-0" } else { "min-h-0" }.into());
                    } else {
                        c.push(cross_full.into());
                    }
                }
                Some(s) if s.ends_with('%') => c.push(format!("{axis}-[{s}]")),
                _ => {
                    if let Some(s) = self.spacing(v) {
                        c.push(format!("{axis}-{s}"));
                    }
                }
            }
        }
        for (key, prefix) in [("minW", "min-w"), ("maxW", "max-w"), ("minH", "min-h"), ("maxH", "max-h")] {
            if screen_root {
                break;
            }
            if let Some(s) = o.get(key).and_then(|v| self.spacing(v)) {
                c.push(format!("{prefix}-{s}"));
            }
        }
        if let Some(a) = o.get("alignSelf").and_then(Value::as_str) {
            c.push(format!("self-{a}"));
        }
        if let Some(n) = o.get("colSpan").and_then(num) {
            c.push(format!("col-span-{}", fmt_num(n)));
        }
        // Position: absolute overlay in auto-layout, free position in a frame without layout,
        // or fixed / sticky when scrolling.
        let scroll = o.get("scroll").and_then(Value::as_str);
        let positioned = o.get("absolute").and_then(Value::as_bool) == Some(true) || (parent == Some("free") && !screen_root);
        match scroll {
            Some("fixed") => c.push("fixed".into()),
            Some("sticky") => c.push("sticky".into()),
            _ if positioned => c.push("absolute".into()),
            _ => {}
        }
        if positioned || scroll.is_some() {
            for (key, prefix) in [("x", "left"), ("y", "top"), ("right", "right"), ("bottom", "bottom")] {
                match o.get(key) {
                    Some(Value::String(s)) if s == "center" => {
                        let t = if key == "x" { "left-1/2 -translate-x-1/2" } else { "top-1/2 -translate-y-1/2" };
                        c.push(t.into());
                    }
                    Some(v) => {
                        if let Some(s) = self.spacing(v) {
                            c.push(format!("{prefix}-{s}"));
                        }
                    }
                    None if scroll == Some("sticky") && key == "y" => c.push("top-0".into()),
                    None => {}
                }
            }
        }
        // A frame with positioned children is their containing block.
        let kids = o.get("children").and_then(Value::as_array);
        let free = !o.contains_key("layout") && kids.is_some_and(|k| !k.is_empty());
        if (free || kids.is_some_and(|k| k.iter().any(|k| k.get("absolute").and_then(Value::as_bool) == Some(true)))) && !positioned && scroll.is_none() {
            c.push("relative".into());
        }
        // Paint.
        let is_text = node_type(o) == "text";
        if !is_text && let Some(fill) = o.get("fill") {
            match fill {
                Value::String(_) => {
                    if let Some(col) = self.color(fill) {
                        c.push(format!("bg-{col}"));
                    }
                }
                Value::Null => {}
                _ => {
                    self.notes.insert("gradient or image fills are not translated: see `render` / `export`".into());
                }
            }
        }
        if let Some(r) = o.get("radius").and_then(|v| self.radius(v)) {
            c.push(r);
        }
        if let Some(stroke) = o.get("stroke").and_then(Value::as_str) {
            let mut parts = stroke.split_whitespace();
            let width = parts.next().and_then(|w| w.parse::<f64>().ok()).unwrap_or(1.0);
            c.push(if width == 1.0 { "border".into() } else { format!("border-[{}px]", fmt_num(width)) });
            if let Some(col) = parts.next().and_then(|col| self.color(&Value::String(col.to_string()))) {
                c.push(format!("border-{col}"));
            }
        }
        if let Some(shadow) = o.get("shadow").and_then(Value::as_str) {
            if let Some(name) = shadow.strip_prefix('$') {
                let key = utility(self.vars, name).map_or_else(|| slug(name), |(_, k)| k);
                c.push(format!("shadow-{key}"));
            } else {
                let parts: Vec<String> = shadow.split_whitespace().enumerate().map(|(i, x)| if i < 4 && x.parse::<f64>().is_ok() { format!("{x}px") } else { x.to_string() }).collect();
                c.push(format!("shadow-[{}]", parts.join("_")));
            }
        }
        if let Some(op) = o.get("opacity").and_then(num).filter(|o| *o < 1.0) {
            c.push(format!("opacity-[{}]", fmt_num(op)));
        }
        // Frames clip by default in Botgma; in code only an explicit `clip: true` needs it.
        if o.get("clip").and_then(Value::as_bool) == Some(true) {
            c.push("overflow-hidden".into());
        }
        c
    }

    fn text_classes(&mut self, o: &Map<String, Value>) -> Vec<String> {
        let mut c = vec![];
        if let Some(style) = o.get("textStyle").and_then(Value::as_str) {
            c.push(format!("text-{}", slug(style)));
            if let Some(f) = self.p.styles.text.get(style).and_then(|s| s.get("font")).and_then(Value::as_str) {
                c.push(format!("font-{}", slug(f)));
            }
            // Props set on the text override its style.
            if let Some(w) = o.get("weight") {
                c.push(Self::weight(w));
            }
        } else {
            if let Some(size) = o.get("size") {
                match size.as_str().and_then(|s| s.strip_prefix('$')) {
                    Some(name) => c.push(format!("text-{}", utility(self.vars, name).map_or_else(|| slug(name), |(_, k)| k))),
                    None => {
                        if let Some(n) = num(size) {
                            c.push(format!("text-[{}px]", fmt_num(n)));
                        }
                    }
                }
            }
            if let Some(w) = o.get("weight") {
                c.push(Self::weight(w));
            }
            match o.get("lineHeight") {
                Some(Value::String(s)) if s.starts_with('$') => {
                    let name = &s[1..];
                    c.push(format!("leading-{}", utility(self.vars, name).map_or_else(|| slug(name), |(_, k)| k)));
                }
                Some(Value::String(s)) => c.push(format!("leading-[{s}]")),
                Some(v) => {
                    if let Some(n) = num(v) {
                        c.push(format!("leading-[{}]", fmt_num(n)));
                    }
                }
                None => {}
            }
            if let Some(ls) = o.get("letterSpacing") {
                match ls {
                    Value::String(s) if s.starts_with('$') => c.push(format!("tracking-{}", slug(&s[1..]).trim_start_matches("tracking-"))),
                    Value::String(s) => c.push(format!("tracking-[{s}]")),
                    v => {
                        if let Some(n) = num(v) {
                            c.push(format!("tracking-[{}px]", fmt_num(n)));
                        }
                    }
                }
            }
            if let Some(f) = o.get("font").and_then(Value::as_str) {
                c.push(format!("font-[{}]", f.replace(' ', "_")));
            }
        }
        if let Some(col) = o.get("color").and_then(|v| self.color(v)) {
            c.push(format!("text-{col}"));
        }
        if o.get("italic").and_then(Value::as_bool) == Some(true) {
            c.push("italic".into());
        }
        if let Some(a) = o.get("align").and_then(Value::as_str) {
            c.push(format!("text-{a}"));
        }
        match o.get("transform").and_then(Value::as_str) {
            Some("uppercase") => c.push("uppercase".into()),
            Some("lowercase") => c.push("lowercase".into()),
            Some("capitalize") => c.push("capitalize".into()),
            _ => {}
        }
        match o.get("decoration").and_then(Value::as_str) {
            Some("underline") => c.push("underline".into()),
            Some("line-through") => c.push("line-through".into()),
            _ => {}
        }
        match o.get("maxLines").and_then(num) {
            Some(1.0) => c.push("truncate".into()),
            Some(n) => c.push(format!("line-clamp-{}", fmt_num(n))),
            None => {}
        }
        c
    }

    // --- elements ------------------------------------------------------------------------------

    /// `link`: another screen (id or name) → `#<screen-slug>`; a URL stays a URL.
    fn href(&self, link: &str) -> String {
        if link.contains("://") || link.starts_with("mailto:") || link.starts_with('/') || link.starts_with('#') {
            return link.to_string();
        }
        let name = self.p.find(link).and_then(|n| n.get("name")).and_then(Value::as_str).unwrap_or(link);
        format!("#{}", slug(name))
    }

    fn open(&self, tag: &str, classes: &[String], attrs: &[(String, String)], self_closing: bool) -> String {
        let mut s = format!("<{tag}");
        for (k, v) in attrs {
            let _ = write!(s, " {k}=\"{}\"", esc_attr(v));
        }
        if !classes.is_empty() {
            let _ = write!(s, " {}=\"{}\"", self.class_attr(), esc_attr(&classes.join(" ")));
        }
        s + if self_closing { " />" } else { ">" }
    }

    /// One node and its subtree. `parent`: the parent's layout ("row", "column", "grid", or
    /// "free" for a frame without auto-layout).
    fn node(&mut self, v: &Value, parent: Option<&str>, depth: usize, screen_root: bool) {
        let Some(o) = v.as_object() else { return };
        if o.get("visible").and_then(Value::as_bool) == Some(false) {
            return;
        }
        let name = o.get("name").and_then(Value::as_str).unwrap_or("");
        let ty = node_type(o);
        let id = o.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        // Instances: a component in JSX, the expanded markup in HTML.
        if ty == "instance" {
            let of = o.get("of").and_then(Value::as_str).unwrap_or("");
            let main = components::pick(self.lib, of, o.get("variant").and_then(Value::as_object));
            let comp = main.and_then(|m| m.get("component")).and_then(Value::as_str).unwrap_or(of).to_string();
            if self.format == Format::Jsx {
                self.used.insert(format!("{} ({})", pascal(&comp), main.and_then(|m| m.get("id")).and_then(Value::as_str).unwrap_or("?")));
                let mut attrs = String::new();
                for src in ["variant", "props"] {
                    for (k, val) in o.get(src).and_then(Value::as_object).into_iter().flatten() {
                        let _ = match val {
                            Value::String(s) => write!(attrs, " {k}=\"{}\"", esc_attr(s)),
                            other => write!(attrs, " {k}={{{other}}}"),
                        };
                    }
                }
                if let Some(link) = o.get("link").and_then(Value::as_str) {
                    let _ = write!(attrs, " href=\"{}\"", esc_attr(&self.href(link)));
                }
                let wrap = self.box_classes(&instance_place(o), parent, false);
                if !wrap.is_empty() {
                    let _ = write!(attrs, " className=\"{}\"", wrap.join(" "));
                }
                if o.get("overrides").is_some() {
                    self.notes.insert(format!("instance {id} has overrides: compare with `get_tree`"));
                }
                self.line(depth, &format!("<{}{attrs} />", pascal(&comp)));
            } else {
                let mut warn = |_: String| {};
                let mut expanded = components::expand_all(v, self.lib, 0, &mut warn);
                if let (Some(link), Some(e)) = (o.get("link"), expanded.as_object_mut()) {
                    e.insert("link".into(), link.clone());
                }
                self.line(depth, &format!("<!-- {comp} -->"));
                if expanded.get("of").is_none() {
                    self.node(&expanded, parent, depth, screen_root);
                }
            }
            return;
        }
        // Vectors: inline SVG of the node as rendered.
        if matches!(ty.as_str(), "svg" | "path" | "polygon" | "star" | "boolean" | "line") {
            match render::node(self.store, self.p, &id, Mode::Web, None) {
                Ok(r) => {
                    let label = if name.is_empty() { String::new() } else { format!(" aria-label=\"{}\" role=\"img\"", esc_attr(name)) };
                    let svg = r.svg.replacen("<svg", &format!("<svg{label}"), 1);
                    for l in svg.lines() {
                        self.line(depth, l);
                    }
                }
                Err(e) => self.line(depth, &format!("<!-- {name}: {e} -->")),
            }
            return;
        }
        let mut classes = self.box_classes(o, parent, screen_root);
        let mut attrs: Vec<(String, String)> = vec![];
        if screen_root {
            attrs.push(("id".into(), slug(o.get("name").and_then(Value::as_str).unwrap_or("screen"))));
        }
        let link = o.get("link").and_then(Value::as_str).map(|l| self.href(l));
        let mut tag = o.get("as").and_then(Value::as_str).filter(|t| ELEMENTS.contains(t)).map(str::to_string);
        // Going to another screen is a link, even when it looks like a button.
        if link.is_some() && matches!(tag.as_deref(), None | Some("button")) {
            tag = Some("a".into());
        }
        if let Some(h) = &link {
            if tag.as_deref() == Some("a") {
                attrs.push(("href".into(), h.clone()));
            } else {
                attrs.push(("data-href".into(), h.clone()));
            }
        }
        match ty.as_str() {
            "text" => {
                classes.extend(self.text_classes(o));
                let tag = tag.unwrap_or_else(|| if self.phrasing { "span".into() } else { "p".into() });
                let text = o.get("text").map(|t| t.as_str().map_or_else(|| t.to_string(), str::to_string)).unwrap_or_default();
                let list = o.get("list").and_then(Value::as_str);
                if let Some(kind) = list {
                    let lt = if kind == "number" { "ol" } else { "ul" };
                    classes.push(if kind == "number" { "list-decimal" } else { "list-disc" }.into());
                    classes.push("pl-5".into());
                    let open = self.open(lt, &classes, &attrs, false);
                    self.line(depth, &open);
                    for item in text.split('\n') {
                        let item = self.text(item, true);
                        self.line(depth + 1, &format!("<li>{item}</li>"));
                    }
                    self.line(depth, &format!("</{lt}>"));
                } else {
                    let body = self.text(&text, true).replace('\n', if self.format == Format::Jsx { "<br />" } else { "<br>" });
                    let open = self.open(&tag, &classes, &attrs, false);
                    self.line(depth, &format!("{open}{body}</{tag}>"));
                }
            }
            "image" => {
                let src = o.get("src").and_then(Value::as_str).unwrap_or("");
                let src = if src.contains("://") || src.starts_with("data:") { src.to_string() } else { format!("assets/{src}") };
                if o.get("fit").and_then(Value::as_str) != Some("contain") {
                    classes.push("object-cover".into());
                } else {
                    classes.push("object-contain".into());
                }
                attrs.push(("src".into(), src));
                attrs.push(("alt".into(), name.to_string()));
                let img = self.open("img", &classes, &attrs, self.format == Format::Jsx);
                self.line(depth, &img);
            }
            "icon" => {
                let icon = o.get("icon").and_then(Value::as_str).unwrap_or("circle");
                let size = o.get("w").or(o.get("size")).and_then(num).unwrap_or(24.0);
                classes.retain(|c| !c.starts_with("w-") && !c.starts_with("h-"));
                classes.push(format!("size-{}", self.spacing(&Value::from(size)).unwrap_or("6".into())));
                if let Some(col) = o.get("color").or(o.get("fill")).and_then(|v| self.color(v)) {
                    classes.push(format!("text-{col}"));
                }
                if self.format == Format::Jsx {
                    let comp = pascal(icon);
                    self.used.insert(format!("{comp} (lucide-react)"));
                    let cls = classes.join(" ");
                    self.line(depth, &format!("<{comp} aria-hidden=\"true\" className=\"{cls}\" />"));
                } else {
                    attrs.push(("data-lucide".into(), icon.to_string()));
                    attrs.push(("aria-hidden".into(), "true".into()));
                    let i = self.open("i", &classes, &attrs, false);
                    self.line(depth, &format!("{i}</i>"));
                }
            }
            _ => {
                if ty == "ellipse" {
                    classes.push("rounded-full".into());
                }
                let tag = tag.unwrap_or_else(|| if screen_root { "main".into() } else { "div".into() });
                if tag == "button" {
                    attrs.push(("type".into(), "button".into()));
                }
                let kids: Vec<Value> = o.get("children").and_then(Value::as_array).cloned().unwrap_or_default();
                if matches!(tag.as_str(), "input" | "textarea") {
                    classes.retain(|c| c != "relative");
                    // The first text inside is the placeholder.
                    if let Some(t) = first_text(&kids) {
                        attrs.push(("placeholder".into(), t));
                    }
                    let el = if tag == "input" { self.open("input", &classes, &attrs, self.format == Format::Jsx) } else { format!("{}</textarea>", self.open("textarea", &classes, &attrs, false)) };
                    self.line(depth, &el);
                    return;
                }
                let layout = match o.get("layout").and_then(Value::as_str) {
                    Some(l) => l.to_string(),
                    None => "free".to_string(),
                };
                let open = self.open(&tag, &classes, &attrs, false);
                if kids.is_empty() {
                    self.line(depth, &format!("{open}</{tag}>"));
                    return;
                }
                if layout == "free" && kids.len() > 1 {
                    self.notes.insert("frames without auto-layout keep their children at fixed positions (absolute): consider auto-layout".into());
                }
                self.line(depth, &open);
                let outer = self.phrasing;
                self.phrasing = outer || PHRASING.contains(&tag.as_str());
                for k in &kids {
                    self.node(k, Some(&layout), depth + 1, false);
                }
                self.phrasing = outer;
                self.line(depth, &format!("</{tag}>"));
            }
        }
    }

    /// A main component as a React function: its props (declared defaults, then variant
    /// properties) and its markup, where `{prop}` placeholders are expressions.
    fn component_definition(&mut self, main: &Value, name: &str) {
        let mut params: Vec<String> = vec![];
        for (k, v) in main.get("props").and_then(Value::as_object).into_iter().flatten() {
            params.push(format!("{k} = {v}"));
        }
        let variants = self.lib.get(name).cloned().unwrap_or_default();
        let mut variant_keys: BTreeSet<String> = BTreeSet::new();
        for m in &variants {
            for k in m.get("variant").and_then(Value::as_object).into_iter().flatten().map(|(k, _)| k) {
                variant_keys.insert(k.clone());
            }
        }
        for k in &variant_keys {
            let default = main.get("variant").and_then(|v| v.get(k)).cloned().unwrap_or(Value::Null);
            params.push(format!("{k} = {default}"));
        }
        if variants.len() > 1 {
            let list: Vec<String> = variants
                .iter()
                .map(|m| format!("{} {}", m.get("id").and_then(Value::as_str).unwrap_or("?"), m.get("variant").map(Value::to_string).unwrap_or_default()))
                .collect();
            self.line(0, &format!("// Variants (call `code` on each id for its markup): {}", list.join(" · ")));
        }
        self.line(0, &format!("export function {}({{ {} }}) {{", pascal(name), params.join(", ")));
        self.line(1, "return (");
        self.in_component = true;
        self.node(main, None, 2, false);
        self.in_component = false;
        self.line(1, ");");
        self.line(0, "}");
    }

    fn header(&self, p: &Project, page: usize, id: &str, node: &Value, screen: Option<&Screen>) -> String {
        let name = node.get("name").and_then(Value::as_str).unwrap_or(id);
        let mut lines = vec![format!("{name} ({id}) — {} · page {}", p.name, p.pages[page].name)];
        lines.push("Classes use the Tailwind theme of `export_tokens` (tailwind): add it to the project first.".into());
        if let Some(s) = screen {
            if s.others.is_empty() {
                lines.push(format!("Screen \"{}\": no other device version (same name on Mobile / Tablet / Desktop).", s.name));
            } else {
                let others: Vec<String> = s.others.iter().map(|(d, oid, w, h)| if *h > 0.0 { format!("{d} {oid} ({}×{})", fmt_num(*w), fmt_num(*h)) } else { format!("{d} {oid} ({} wide)", fmt_num(*w)) }).collect();
                lines.push(format!("Also designed for: {} — get their code and merge them mobile first with md: / lg: breakpoints.", others.join(", ")));
            }
        }
        if !self.used.is_empty() {
            lines.push(format!("Components: {} — `code` on a component id gives its definition.", self.used.iter().cloned().collect::<Vec<_>>().join(", ")));
        }
        for n in &self.notes {
            lines.push(format!("Note: {n}"));
        }
        if self.format == Format::Jsx {
            let body: String = lines.iter().map(|l| format!("// {l}\n")).collect();
            return body;
        }
        let body: String = lines.iter().map(|l| format!("  {l}\n")).collect();
        format!("<!--\n{body}-->\n")
    }
}

/// The placement props of an instance (its own box in the parent), without the component's.
fn instance_place(o: &Map<String, Value>) -> Map<String, Value> {
    const PLACE: &[&str] = &["w", "h", "minW", "maxW", "minH", "maxH", "alignSelf", "colSpan", "absolute", "x", "y", "right", "bottom", "scroll"];
    o.iter().filter(|(k, _)| PLACE.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect()
}

fn first_text(kids: &[Value]) -> Option<String> {
    for k in kids {
        if let Some(t) = k.get("text").and_then(Value::as_str) {
            return Some(t.to_string());
        }
        if let Some(t) = k.get("children").and_then(Value::as_array).and_then(|c| first_text(c)) {
            return Some(t);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A maquette with a Button component (two variants), a Mobile "Sign in" screen using it
    /// and linking to "Home", and the same "Sign in" on Desktop.
    fn maquette(name: &str) -> (std::path::PathBuf, Store, Project) {
        let dir = std::env::temp_dir().join(format!("botgma-codegen-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let mut p = store.create("Shop").unwrap();
        p.variables.push(crate::store::Collection {
            name: "Theme".into(),
            modes: vec!["light".into()],
            vars: [("color.primary".to_string(), json!("#6366f1")), ("color.text".to_string(), json!("#111827"))].into(),
        });
        p.styles.text.insert("body".into(), json!({"size": 16}));
        let page = |p: &Project, n: &str| p.page_index(Some(n)).unwrap();
        let mut button = json!({"id": "b1", "name": "Button", "component": "Button", "variant": {"tone": "primary"}, "props": {"label": "Go"},
            "layout": "row", "padding": [12, 20], "radius": "$radius.lg", "fill": "$color.primary", "as": "button",
            "children": [{"id": "b1t", "text": "{label}", "textStyle": "body", "color": "#ffffff", "weight": 600}]});
        let ghost = json!({"id": "b2", "name": "Button ghost", "component": "Button", "variant": {"tone": "ghost"}, "props": {"label": "Go"}, "layout": "row", "children": [{"id": "b2t", "text": "{label}"}]});
        p.assign_ids(&mut button, true);
        let components = page(&p, "Components");
        p.pages[components].children.extend([button, ghost]);
        let screen = json!({"id": "s1", "name": "Sign in", "layout": "column", "gap": 16, "padding": 24, "children": [
            {"id": "h", "as": "nav", "scroll": "sticky", "layout": "row", "justify": "between", "children": [
                {"id": "t", "text": "Hello {name}", "as": "h1", "color": "$color.text"},
                {"id": "dot", "type": "ellipse", "w": 8, "h": 8, "absolute": true, "right": 0, "y": 0, "fill": "#ef4444"}]},
            {"id": "cta", "of": "Button", "variant": {"tone": "primary"}, "props": {"label": "Sign in"}, "w": "fill", "link": "Home"}]});
        let home = json!({"id": "s2", "name": "Home", "layout": "column", "children": []});
        let mobile = page(&p, "Mobile");
        p.pages[mobile].children.push(json!({"id": "sec", "type": "section", "name": "Auth", "children": [screen, home]}));
        let desktop = page(&p, "Desktop");
        p.pages[desktop].children.push(json!({"id": "s9", "name": "Sign in", "w": 1440, "layout": "row", "children": []}));
        store.save(&p).unwrap();
        (dir, store, p)
    }

    #[test]
    fn screen_as_jsx_and_html() {
        let (dir, store, p) = maquette("screen");
        let jsx = generate(&store, &p, "s1", Format::Jsx).unwrap();
        assert!(jsx.contains("Also designed for: desktop s9 (1440 wide)"), "{jsx}");
        assert!(jsx.contains("export default function SignIn()"), "{jsx}");
        assert!(jsx.contains("<main id=\"sign-in\" className=\"flex flex-col gap-4 p-6 w-full min-h-screen\">"), "{jsx}");
        // Sticky is positioned: it already contains its absolute children (no `relative`).
        assert!(jsx.contains("<nav className=\"flex justify-between sticky top-0\">"), "{jsx}");
        // Literal braces stay text outside a component definition.
        assert!(jsx.contains("<h1 className=\"text-text\">Hello {\"{\"}name{\"}\"}</h1>"), "{jsx}");
        assert!(jsx.contains("absolute top-0 right-0 bg-[#ef4444] rounded-full"), "{jsx}");
        assert!(jsx.contains("<Button tone=\"primary\" label=\"Sign in\" href=\"#home\" className=\"w-full\" />"), "{jsx}");

        let html = generate(&store, &p, "s1", Format::Html).unwrap();
        // The instance is expanded; its link makes the button an anchor, its text a span.
        assert!(html.contains("<a href=\"#home\" class=\"flex py-3 px-5 w-full bg-primary rounded-lg\">"), "{html}");
        assert!(html.contains("<span class=\"text-body font-semibold text-white\">Sign in</span>"), "{html}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn component_definition_with_variants() {
        let (dir, store, p) = maquette("component");
        let jsx = generate(&store, &p, "b1", Format::Jsx).unwrap();
        assert!(jsx.contains("Variants (call `code` on each id for its markup): b1 {\"tone\":\"primary\"} · b2 {\"tone\":\"ghost\"}"), "{jsx}");
        assert!(jsx.contains("export function Button({ label = \"Go\", tone = \"primary\" })"), "{jsx}");
        assert!(jsx.contains("<span className=\"text-body font-semibold text-white\">{label}</span>"), "{jsx}");
        // HTML shows the default property values.
        let html = generate(&store, &p, "b1", Format::Html).unwrap();
        assert!(html.contains(">Go</span>"), "{html}");
        assert!(generate(&store, &p, "nope", Format::Jsx).is_err());
        assert!(Format::parse(Some("vue")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn code_props_are_checked() {
        let bad = json!({"as": "marquee", "scroll": "floaty"});
        let warnings = crate::model::bad_values(bad.as_object().unwrap());
        assert_eq!(warnings.len(), 2);
        let good = json!({"as": "button", "scroll": "sticky", "link": "Home"});
        assert!(crate::model::bad_values(good.as_object().unwrap()).is_empty());
        assert!(crate::model::unknown_keys(good.as_object().unwrap()).is_empty());
    }
}
