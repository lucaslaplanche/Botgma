//! Code from a maquette: a screen or a component as HTML or JSX with Tailwind classes, so an
//! agent starts from markup that already matches the design instead of translating it by
//! hand. Auto-layout becomes flex/grid, variables become the utilities of the Tailwind theme
//! `export_tokens` writes (`$space.4` → `p-4`, `$color.text` → `text-text`), text styles
//! become `text-<style>`, instances become components (JSX) or their expanded markup (HTML),
//! `as` picks the element, `link` makes an anchor to another screen and `scroll` gives
//! fixed / sticky.
//!
//! A screen drawn on several device pages (same name on Mobile / Tablet / Desktop) becomes one
//! mobile-first markup: each version is built, their layers are matched by name, and a class
//! that changes on a larger device gets that device's breakpoint (`md:` tablet, `lg:` desktop),
//! with the reset of its CSS property when it goes away (`md:flex-row`, `md:p-0`). Layers of
//! only some versions show only there (`hidden md:flex`).
//!
//! It is a faithful starting point, not a final implementation: the header lists what the
//! agent still has to do (components, the project files that draw them, what could not be
//! translated or merged).

use crate::components::{self, Library};
use crate::layout::{self, Align, Ctx, Justify};
use crate::model::{Dim, Ty, as_num, box_sides, node_type, parse_color, parse_dim, parse_weight, split_top};
use crate::render;
use crate::store::{Project, Store, media_label};
use crate::svg::{Mode, esc};
use crate::tokens_export::{TEXT_PROPS, comment_text, slug, utility};
use crate::vars::Vars;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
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

/// Code of node `id` (a screen, a component or any layer). `responsive`: a screen that has
/// other device versions gives one mobile-first markup of them all; false gives only this
/// version and lists the others in the header.
pub fn generate(store: &Store, p: &Project, id: &str, format: Format, responsive: bool) -> Result<String, String> {
    let page = p.page_of(id).ok_or_else(|| format!("node '{id}' not found"))?;
    let node = p.find(id).ok_or_else(|| format!("node '{id}' not found"))?;
    let lib = p.components();
    let vars = Vars::new(&p.variables);
    let trees = render::Trees::new(p);
    let layouts = render::Layouts::new(&trees);
    let mut g = Gen {
        store,
        p,
        lib: &lib,
        vars: &vars,
        format,
        out: String::new(),
        used: BTreeMap::new(),
        notes: BTreeSet::new(),
        merge_notes: vec![],
        layer_notes: BTreeSet::new(),
        sources: BTreeMap::new(),
        in_component: false,
        phrasing: false,
        devices: vec![],
        device: p.pages[page].kind.clone(),
        render_ctx: None,
        layouts: &layouts,
        nesting: components::Nesting::default(),
    };
    let screen = screen_info(p, page, id);
    let main = node.get("component").and_then(Value::as_str);
    let name = node.get("name").and_then(Value::as_str).unwrap_or("Layer");
    let versions: Vec<Version> = match &screen {
        Some(s) if responsive && main.is_none() => s.merged(),
        _ => vec![],
    };
    let root = if versions.len() > 1 || versions.first().is_some_and(|v| v.id != id) {
        g.devices = versions.iter().map(|v| v.device.clone()).collect();
        let trees: Vec<Option<Item>> = versions
            .iter()
            .map(|v| {
                g.device = Some(v.device.clone());
                p.find(&v.id).and_then(|n| g.build(n, None, true))
            })
            .collect();
        for v in &versions {
            g.sources.remove(&v.id);
        }
        let slots: Vec<Option<&Item>> = trees.iter().map(Option::as_ref).collect();
        g.merge(&slots, &vec![true; slots.len()])
    } else {
        let item = match (format, main) {
            (Format::Jsx, Some(_)) => {
                g.in_component = true;
                let item = g.build(node, None, false);
                g.in_component = false;
                item
            }
            (Format::Html, _) => {
                // A main component shows its default property values.
                let mut node = node.clone();
                if let Some(defaults) = node.get("props").and_then(Value::as_object).cloned() {
                    components::fill_placeholders(&mut node, &defaults);
                }
                g.build(&node, None, screen.is_some())
            }
            (Format::Jsx, None) => g.build(node, None, screen.is_some()),
        };
        g.sources.remove(id);
        item
    };
    match (format, main) {
        (Format::Jsx, Some(comp)) => g.component_definition(node, comp, root.as_ref()),
        (Format::Jsx, None) => {
            g.line(0, &format!("export default function {}() {{", pascal(name)));
            g.line(1, "return (");
            match &root {
                Some(r) => g.print(r, 2),
                None => g.line(2, "null"),
            }
            g.line(1, ");");
            g.line(0, "}");
        }
        (Format::Html, _) => {
            if let Some(r) = &root {
                g.print(r, 0);
            }
        }
    }
    Ok(g.header(page, id, node, screen.as_ref(), &versions) + &g.out)
}

struct Gen<'a> {
    store: &'a Store,
    p: &'a Project,
    lib: &'a Library,
    vars: &'a Vars<'a>,
    format: Format,
    out: String,
    /// Components used by instances ("Button (b1)"), with the project file that draws them.
    used: BTreeMap<String, Option<String>>,
    /// What is not translated.
    notes: BTreeSet<String>,
    /// What the responsive merge could not express: the base version is kept.
    merge_notes: Vec<String>,
    /// The `note` of the layers: what the designer documented.
    layer_notes: BTreeSet<String>,
    /// Layers drawn by a project file (`source`), by id.
    sources: BTreeMap<String, String>,
    /// Inside a component definition (JSX): `{prop}` placeholders are expressions.
    in_component: bool,
    /// Inside an element that only takes phrasing content (button, a, label, h1…): texts are
    /// spans, not paragraphs.
    phrasing: bool,
    /// Devices of the merged versions, base first.
    devices: Vec<String>,
    /// Device of the version being built (its page kind): the text styles' values for it.
    device: Option<String>,
    /// Context of the vector renders, made at the first one.
    render_ctx: Option<Ctx>,
    /// The vectors' screens, each laid out once.
    layouts: &'a render::Layouts<'a>,
    /// Components being written out around the current layer (HTML): an instance that
    /// `expand_all` left as it is (it holds itself) is not expanded again.
    nesting: components::Nesting,
}

/// Elements whose content must be phrasing content (no <p> or <div> inside).
const PHRASING: &[&str] = &["a", "button", "label", "h1", "h2", "h3", "h4", "h5", "h6", "p", "span", "li"];

/// One device version of a screen.
#[derive(Clone)]
struct Version {
    device: String,
    id: String,
    w: f64,
    h: f64,
    /// No layer yet: a placeholder, left out of the merge.
    empty: bool,
}

impl Version {
    fn describe(&self) -> String {
        if self.h > 0.0 { format!("{} {} ({}×{})", self.device, self.id, fmt_num(self.w), fmt_num(self.h)) } else { format!("{} {} ({} wide)", self.device, self.id, fmt_num(self.w)) }
    }
}

/// A screen: a frame at the top of a device page or inside one of its sections.
struct Screen {
    name: String,
    me: Version,
    /// The same screen on the other device pages (same name).
    others: Vec<Version>,
}

impl Screen {
    /// The versions to merge, smallest device first: this one and the first of each other
    /// device that has layers.
    fn merged(&self) -> Vec<Version> {
        let others: Vec<&Version> = self.others.iter().filter(|o| !o.empty).collect();
        // An empty version (a placeholder) is left out, even the one asked for.
        let mut out = if self.me.empty && !others.is_empty() { vec![] } else { vec![self.me.clone()] };
        for o in others {
            if !out.iter().any(|v| v.device == o.device) {
                out.push(o.clone());
            }
        }
        out.sort_by_key(|v| crate::vars::device_rank(&v.device));
        out
    }
}

/// The device of a page (mobile, tablet, desktop), if it is a device page.
fn device_of(page: &crate::store::Page) -> Option<&str> {
    page.kind.as_deref().filter(|k| media_label(k).is_some())
}

fn screen_info(p: &Project, page: usize, id: &str) -> Option<Screen> {
    let pg = &p.pages[page];
    let kind = device_of(pg)?;
    // A screen without its own size has its device page's.
    let version = |device: &str, size: Option<(f32, f32)>, s: &Value| {
        let num = |key: &str, page: Option<f32>| s.get(key).and_then(Value::as_f64).or(page.map(f64::from)).unwrap_or(0.0);
        let empty = s.get("children").and_then(Value::as_array).is_none_or(Vec::is_empty);
        Version { device: device.to_string(), id: s.get("id").and_then(Value::as_str).unwrap_or("").to_string(), w: num("w", size.map(|d| d.0)), h: num("h", None), empty }
    };
    let me = pg.screens().find(|v| v.get("id").and_then(Value::as_str) == Some(id))?;
    let name = me.get("name").and_then(Value::as_str).unwrap_or("Screen").to_string();
    let mut others = vec![];
    for other in p.pages.iter().filter(|o| o.id != pg.id) {
        let Some(k) = device_of(other) else { continue };
        for s in other.screens() {
            if s.get("name").and_then(Value::as_str).is_some_and(|n| n.eq_ignore_ascii_case(&name)) {
                others.push(version(k, other.device, s));
            }
        }
    }
    others.sort_by_key(|o| crate::vars::device_rank(&o.device));
    Some(Screen { name, me: version(kind, pg.device, me), others })
}

/// `Button/Primary` → `ButtonPrimary`, `ボタン` → `ボタン` (letters of any script are JavaScript
/// identifier letters); `C` before a name that does not start with a letter.
fn pascal(name: &str) -> String {
    let s: String = name
        .split(|c: char| !(c.is_alphabetic() || c.is_ascii_digit()))
        .flat_map(|w| {
            let mut chars = w.chars();
            chars.next().into_iter().flat_map(char::to_uppercase).chain(chars)
        })
        .collect();
    if s.starts_with(|c: char| c.is_alphabetic()) { s } else { format!("C{s}") }
}

/// A number prop ([`as_num`]: never NaN or infinite) for the arithmetic of class names.
fn num(v: &Value) -> Option<f64> {
    as_num(v).map(f64::from)
}

/// A number with up to 2 decimals.
fn fmt_num(n: f64) -> String {
    fmt_dec(n, 2)
}

/// A number with up to `decimals` decimals (0.02, -0.01).
fn fmt_dec(n: f64, decimals: i32) -> String {
    let scale = 10f64.powi(decimals);
    let r = (n * scale).round() / scale;
    if r.fract() == 0.0 { format!("{}", r as i64) } else { format!("{r}") }
}

/// The layout engine's type of a node; None for an instance (or an unknown type).
fn ty_of(o: &Map<String, Value>) -> Option<Ty> {
    Ty::parse(&node_type(o))
}

/// Auto-layout of a frame, as the layout engine reads it.
fn layout_of(o: &Map<String, Value>) -> Option<&'static str> {
    layout::layout_kind(o, ty_of(o).unwrap_or(Ty::Rect))
}

/// `align` / `alignSelf` → the `items-` / `self-` suffix (CSS also has `baseline`).
fn cross_align(a: &str) -> Option<&'static str> {
    if a == "baseline" {
        return Some("baseline");
    }
    layout::align_of(a).map(|a| match a {
        Align::Start => "start",
        Align::Center => "center",
        Align::End => "end",
        Align::Stretch => "stretch",
    })
}

/// `justify` → the `justify-` suffix.
fn main_align(j: &str) -> Option<&'static str> {
    layout::justify_of(j).map(|j| match j {
        Justify::Start => "start",
        Justify::Center => "center",
        Justify::End => "end",
        Justify::Between => "between",
        Justify::Around => "around",
        Justify::Evenly => "evenly",
    })
}

/// Display of an element without a display class (Tailwind's preflight makes img and svg
/// blocks).
fn default_display(tag: &str) -> &'static str {
    match tag {
        "span" | "a" | "label" | "i" | "strong" | "em" => "inline",
        "button" | "input" | "select" | "textarea" => "inline-block",
        _ => "block",
    }
}

// --- classes -----------------------------------------------------------------------------------

/// A class and the CSS property it sets (its group): two classes of one group never sit on
/// the same element and breakpoint. Side groups (`pt`, `border-b`…) hold only the value.
#[derive(Clone, Debug, PartialEq)]
struct Cls {
    group: &'static str,
    value: String,
}

#[derive(Clone, Default, PartialEq)]
struct Classes(Vec<Cls>);

impl Classes {
    /// Sets the class of a group (a later one replaces an earlier one).
    fn add(&mut self, group: &'static str, value: impl Into<String>) {
        let value = value.into();
        match self.0.iter_mut().find(|c| c.group == group) {
            Some(c) => c.value = value,
            None => self.0.push(Cls { group, value }),
        }
    }
    fn get(&self, group: &str) -> Option<&str> {
        self.0.iter().find(|c| c.group == group).map(|c| c.value.as_str())
    }
    fn has(&self, group: &str) -> bool {
        self.get(group).is_some()
    }
    fn remove(&mut self, group: &str) {
        self.0.retain(|c| c.group != group);
    }
}

/// Groups set per side (top, right, bottom, left), written back as the shortest classes.
const SIDES: &[(&str, [&str; 4])] = &[("p", ["pt", "pr", "pb", "pl"]), ("border", ["border-t", "border-r", "border-b", "border-l"])];

fn side_family(group: &str) -> Option<(&'static str, &'static [&'static str; 4])> {
    SIDES.iter().find(|(_, g)| g.contains(&group)).map(|(f, g)| (*f, g))
}

/// `p` + `y` + `4` → `py-4`; `border` + `b` + `[2px]` → `border-b-[2px]`, + `` → `border-b`.
fn side_class(family: &str, which: &str, v: &str) -> String {
    if family == "p" {
        return format!("p{which}-{v}");
    }
    let base = if which.is_empty() { family.to_string() } else { format!("{family}-{which}") };
    if v.is_empty() { base } else { format!("{base}-{v}") }
}

/// The shortest classes for the sides that are set: `p-4`, `py-3 px-5`, `pt-2 pl-4`…
fn compress(family: &str, [t, r, b, l]: [Option<&str>; 4]) -> Vec<String> {
    if t.is_some() && t == r && t == b && t == l {
        return t.map(|v| side_class(family, "", v)).into_iter().collect();
    }
    let vertical = t.is_some() && t == b;
    let horizontal = l.is_some() && l == r;
    let mut out = vec![];
    match (vertical, t) {
        (true, Some(v)) => out.push(side_class(family, "y", v)),
        (false, Some(v)) => out.push(side_class(family, "t", v)),
        _ => {}
    }
    match (horizontal, r) {
        (true, Some(v)) => out.push(side_class(family, "x", v)),
        (false, Some(v)) => out.push(side_class(family, "r", v)),
        _ => {}
    }
    if let (false, Some(v)) = (vertical, b) {
        out.push(side_class(family, "b", v));
    }
    if let (false, Some(v)) = (horizontal, l) {
        out.push(side_class(family, "l", v));
    }
    out
}

/// The class strings of a list, each with `prefix:` (a breakpoint) when given.
fn render_classes(list: &[Cls], prefix: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut families: Vec<&str> = vec![];
    for c in list {
        let classes = match side_family(c.group) {
            Some((family, groups)) => {
                if families.contains(&family) {
                    continue;
                }
                families.push(family);
                let side = |g: &str| list.iter().find(|c| c.group == g).map(|c| c.value.as_str());
                compress(family, [side(groups[0]), side(groups[1]), side(groups[2]), side(groups[3])])
            }
            // Implicit (`~`): set by another class at this breakpoint, written only to restore it
            // on a larger one.
            None => match c.value.strip_prefix('~') {
                Some(_) if prefix.is_empty() => continue,
                Some(v) => vec![v.to_string()],
                None => c.value.split_whitespace().map(str::to_string).collect(),
            },
        };
        for class in classes {
            let class = if prefix.is_empty() { class } else { format!("{prefix}:{class}") };
            if !out.contains(&class) {
                out.push(class);
            }
        }
    }
    out
}

/// Every group the generator sets (besides `display`) and the class that gives it back its
/// initial value, for a class set on a smaller breakpoint and absent on a larger one (Tailwind
/// CSS v4 utilities). Text groups get the value of the text's style instead when it has one
/// (see `El::resets`); `display` goes back to the element's own display. Side groups hold only
/// the value.
const RESETS: &[(&str, &str)] = &[
    ("flex-direction", "flex-row"),
    ("flex-wrap", "flex-nowrap"),
    ("grid-template-columns", "grid-cols-none"),
    ("gap", "gap-0"),
    ("row-gap", "gap-y-0"),
    ("column-gap", "gap-x-0"),
    ("align-items", "items-stretch"),
    ("justify-content", "justify-normal"),
    ("align-content", "content-normal"),
    ("align-self", "self-auto"),
    ("pt", "0"),
    ("pr", "0"),
    ("pb", "0"),
    ("pl", "0"),
    ("width", "w-auto"),
    ("height", "h-auto"),
    ("size", "size-auto"),
    ("min-width", "min-w-auto"),
    ("min-height", "min-h-auto"),
    ("max-width", "max-w-none"),
    ("max-height", "max-h-none"),
    ("flex", "flex-initial"),
    ("grid-column", "col-auto"),
    ("position", "static"),
    ("left", "left-auto"),
    ("top", "top-auto"),
    ("right", "right-auto"),
    ("bottom", "bottom-auto"),
    ("translate-x", "translate-x-0"),
    ("translate-y", "translate-y-0"),
    ("background-color", "bg-transparent"),
    ("border-radius", "rounded-none"),
    ("border-t", "0"),
    ("border-r", "0"),
    ("border-b", "0"),
    ("border-l", "0"),
    ("border-color", "border-current"),
    ("border-style", "border-solid"),
    ("box-shadow", "shadow-none"),
    ("opacity", "opacity-100"),
    ("overflow", "overflow-visible"),
    ("rotate", "rotate-0"),
    ("scale-x", "scale-x-100"),
    ("scale-y", "scale-y-100"),
    ("mix-blend", "mix-blend-normal"),
    ("blur", "blur-none"),
    ("backdrop-blur", "backdrop-blur-none"),
    // Botgma's default text: 16px, line height and letter spacing of the font, weight 400.
    ("font-size", "text-[16px]"),
    ("font-weight", "font-normal"),
    ("line-height", "leading-[normal]"),
    ("letter-spacing", "tracking-normal"),
    ("font-family", "font-sans"),
    ("color", "text-inherit"),
    ("font-style", "not-italic"),
    ("text-align", "text-left"),
    ("text-transform", "normal-case"),
    ("text-decoration-line", "no-underline"),
    ("line-clamp", "line-clamp-none"),
    ("list-style-type", "list-none"),
    ("object-fit", "object-fill"),
];

/// The reset class of a group (see [`RESETS`]).
fn reset(group: &str) -> Option<&'static str> {
    RESETS.iter().find(|(g, _)| *g == group).map(|(_, r)| *r)
}

// --- markup tree -------------------------------------------------------------------------------

#[derive(Clone, PartialEq)]
enum Attr {
    /// A string, escaped.
    Str(String),
    /// A JSX expression (`{…}`).
    Expr(String),
}

#[derive(Clone, PartialEq)]
enum Body {
    /// `<div></div>`.
    Empty,
    /// `<img />` in JSX, `<img>` in HTML.
    Void,
    /// Content on the same line (text).
    Inline(String),
    Kids(Vec<Item>),
}

/// An element, before printing: what the responsive merge compares.
#[derive(Clone, PartialEq)]
struct El {
    /// What matches it across device versions: its name and its kind.
    key: String,
    /// "Name (id)" for the header.
    label: String,
    tag: String,
    attrs: Vec<(String, Attr)>,
    classes: Classes,
    /// Classes of the larger breakpoints (`md:flex-row`), after a merge.
    responsive: Vec<String>,
    /// Display when no display class is set.
    display: &'static str,
    /// Resets that depend on the element (a text's style values), before the table's.
    resets: Vec<(&'static str, String)>,
    body: Body,
    /// A comment line before it (the component an expanded instance comes from).
    comment: Option<String>,
}

impl El {
    /// An element without attributes, classes or resets.
    fn new(key: String, label: String, tag: String, display: &'static str, body: Body) -> El {
        El { key, label, tag, attrs: vec![], classes: Classes::default(), responsive: vec![], display, resets: vec![], body, comment: None }
    }
}

#[derive(Clone, PartialEq)]
enum Item {
    El(El),
    /// Printed as is (inline SVG, a comment); `classes` go on its `<svg>` (visibility).
    Raw { key: String, label: String, lines: Vec<String>, classes: Vec<String> },
}

impl Item {
    fn key(&self) -> &str {
        match self {
            Item::El(e) => &e.key,
            Item::Raw { key, .. } => key,
        }
    }
}

impl Gen<'_> {
    fn line(&mut self, depth: usize, s: &str) {
        let _ = writeln!(self.out, "{}{s}", "  ".repeat(depth));
    }

    fn class_attr(&self) -> &'static str {
        if self.format == Format::Jsx { "className" } else { "class" }
    }

    fn comment(&self, s: &str) -> String {
        let s = comment_text(s);
        if self.format == Format::Jsx { format!("{{/* {s} */}}") } else { format!("<!-- {s} -->") }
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
                if is_ident(name, false) {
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

    /// Text with its line breaks.
    fn inline_text(&self, s: &str) -> String {
        self.text(s, true).replace('\n', if self.format == Format::Jsx { "<br />" } else { "<br>" })
    }

    // --- values to utilities -----------------------------------------------------------------

    /// The value of variable `name`, that `v` refers to; none for a variable that refers back to
    /// itself, which resolves to the same reference.
    fn value_behind(&self, v: &Value, name: &str) -> Option<Value> {
        self.vars.resolve(name, &Default::default()).filter(|r| r != v)
    }

    /// `$space.4` → `4` (spacing utilities); 16 → `4`; 13 → `[13px]`.
    fn spacing(&self, v: &Value) -> Option<String> {
        if let Some(name) = v.as_str().and_then(|s| s.strip_prefix('$')) {
            return match utility(self.vars, name) {
                Some(("spacing", key)) => Some(key),
                _ => self.value_behind(v, name).as_ref().and_then(|r| self.spacing(r)),
            };
        }
        let n = num(v)?;
        // Tailwind v4 spacing utilities take any multiple of 0.25rem (4px), halves included.
        Some(if n >= 0.0 && (n / 2.0).fract() == 0.0 { fmt_num(n / 4.0) } else { format!("[{}px]", fmt_num(n)) })
    }

    /// A color as a utility suffix: `$color.text` → `text`, `$color.primary/50` → `primary/50`,
    /// `#ff0000`, `red` → `[#ff0000]`, `#000/10` → `[#0000001a]`.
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
        if s == "currentColor" {
            return Some("current".into());
        }
        if s.eq_ignore_ascii_case("transparent") {
            return Some("transparent".into());
        }
        // Not "none": a paint of nothing gets no class.
        match parse_color(s).ok().filter(|_| !s.eq_ignore_ascii_case("none")).map(|c| c.css()) {
            Some(css) if css == "#ffffff" => Some("white".into()),
            Some(css) if css == "#000000" => Some("black".into()),
            Some(css) => Some(format!("[{css}]")),
            None => {
                self.notes.insert(format!("paint '{s}' has no utility: see `render`"));
                None
            }
        }
    }

    /// Utility key of variable `name`: `space.4` → `4`, an uncategorised one → its slug.
    fn key(&self, name: &str) -> String {
        utility(self.vars, name).map_or_else(|| slug(name), |(_, k)| k)
    }

    /// The CSS variable of variable `name` (`radius.lg` → `var(--radius-lg)`).
    fn css_var(&self, name: &str) -> String {
        match utility(self.vars, name) {
            Some((ns, key)) => format!("var(--{ns}-{key})"),
            None => format!("var(--{})", slug(name)),
        }
    }

    /// A color inside an arbitrary value (`shadow-[…]`): `$color.x` → `var(--color-x)`, `#000/10`
    /// → `#0000001a`; another word (`inset`, `none`) as it is.
    fn css_color(&self, s: &str) -> String {
        let Some(name) = s.strip_prefix('$') else {
            return match parse_color(s) {
                Ok(c) if !s.eq_ignore_ascii_case("none") => c.css(),
                _ => s.to_string(),
            };
        };
        let (name, alpha) = name.split_once('/').map_or((name, None), |(n, a)| (n, Some(a)));
        let var = self.css_var(name);
        match alpha {
            Some(a) => format!("color-mix(in_oklab,{var}_{a}%,transparent)"),
            None => var,
        }
    }

    fn radius(&self, v: &Value) -> Option<String> {
        if let Some(name) = v.as_str().and_then(|s| s.strip_prefix('$')) {
            return Some(match utility(self.vars, name) {
                Some(("radius", key)) => format!("rounded-{key}"),
                _ => format!("rounded-[{}]", self.css_var(name)),
            });
        }
        if crate::model::is_pill_radius(v) {
            return Some("rounded-full".into());
        }
        if let Some(list) = v.as_array() {
            let parts: Vec<String> = list
                .iter()
                .map(|x| match x.as_str().and_then(|s| s.strip_prefix('$')) {
                    Some(name) => self.css_var(name),
                    None => num(x).map_or("0".into(), |n| if n == 0.0 { "0".into() } else { format!("{}px", fmt_num(n)) }),
                })
                .collect();
            return Some(format!("rounded-[{}]", parts.join("_")));
        }
        let n = num(v)?;
        Some(match n {
            n if n <= 0.0 => return None,
            n if n >= 999.0 => "rounded-full".into(),
            n => format!("rounded-[{}px]", fmt_num(n)),
        })
    }

    fn weight(&self, v: &Value) -> String {
        if let Some(name) = v.as_str().and_then(|s| s.strip_prefix('$')) {
            if let Some(("font-weight", key)) = utility(self.vars, name) {
                return format!("font-{key}");
            }
            if let Some(r) = self.value_behind(v, name) {
                return self.weight(&r);
            }
        }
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

    /// `size`: `$font-size.xl` → `text-xl`, 14 → `text-[14px]`.
    fn font_size(&self, v: &Value) -> Option<String> {
        match v.as_str().and_then(|s| s.strip_prefix('$')) {
            Some(name) => Some(format!("text-{}", self.key(name))),
            None => num(v).map(|n| format!("text-[{}px]", fmt_num(n))),
        }
    }

    /// `lineHeight`: a multiplier up to 4 (1.4), else pixels (24), or "24px" / "150%".
    fn leading(&self, v: &Value) -> Option<String> {
        match v {
            Value::String(s) if s.starts_with('$') => Some(format!("leading-{}", self.key(&s[1..]))),
            Value::String(s) if s.trim().ends_with('%') => Some(format!("leading-[{}]", s.trim())),
            v => num(v).map(|n| if n <= 4.0 { format!("leading-[{}]", fmt_num(n)) } else { format!("leading-[{}px]", fmt_num(n)) }),
        }
    }

    /// `letterSpacing`: pixels (1), "2%" of the font size (0.02em) or "0.05em".
    fn tracking(&self, v: &Value) -> Option<String> {
        match v {
            Value::String(s) if s.starts_with('$') => Some(format!("tracking-{}", utility(self.vars, &s[1..]).map_or_else(|| slug(&s[1..]).trim_start_matches("tracking-").to_string(), |(_, k)| k))),
            Value::String(s) if s.trim().ends_with('%') => {
                let pct: f64 = s.trim().trim_end_matches('%').parse().ok()?;
                Some(format!("tracking-[{}em]", fmt_dec(pct / 100.0, 4)))
            }
            Value::String(s) if s.trim().ends_with("em") => Some(format!("tracking-[{}]", s.trim())),
            v => num(v).map(|n| format!("tracking-[{}px]", fmt_num(n))),
        }
    }

    /// `font`: `$font.sans` → `font-sans`, "Inter Tight" → `font-[Inter_Tight]`.
    fn family(&self, f: &str) -> String {
        match f.strip_prefix('$') {
            Some(name) => format!("font-{}", self.key(name)),
            None => format!("font-[{}]", f.replace(' ', "_")),
        }
    }

    /// One CSS shadow: numbers in px, variables as CSS variables.
    fn shadow_one(&self, s: &str) -> String {
        let mut numbers = 0;
        s.split_whitespace()
            .map(|x| {
                if x.parse::<f64>().is_ok() && numbers < 4 {
                    numbers += 1;
                    return if x == "0" { x.to_string() } else { format!("{x}px") };
                }
                if num(&Value::String(x.to_string())).is_some() {
                    numbers += 1;
                    return x.to_string();
                }
                self.css_color(x)
            })
            .collect::<Vec<_>>()
            .join("_")
    }

    /// `shadow`: a variable, CSS shadows ("0 4 12 0 #0002, inset 0 1 2 #fff"), an object
    /// `{x, y, blur, spread, color, inset}` or an array of them.
    fn shadow(&self, v: &Value) -> Option<String> {
        if let Some(name) = v.as_str().and_then(|s| s.strip_prefix('$')) {
            return Some(format!("shadow-{}", self.key(name)));
        }
        let list: Vec<String> = match v {
            Value::String(s) => split_top(s, ',').iter().map(|s| self.shadow_one(s.trim())).collect(),
            Value::Object(o) => vec![self.shadow_object(o)],
            Value::Array(a) => a
                .iter()
                .filter_map(|x| match x {
                    Value::String(s) => Some(self.shadow_one(s.trim())),
                    Value::Object(o) => Some(self.shadow_object(o)),
                    _ => None,
                })
                .collect(),
            _ => vec![],
        };
        let list: Vec<String> = list.into_iter().filter(|s| !s.is_empty()).collect();
        (!list.is_empty()).then(|| format!("shadow-[{}]", list.join(",")))
    }

    fn shadow_object(&self, o: &Map<String, Value>) -> String {
        let n = |k: &str| o.get(k).and_then(num).unwrap_or(0.0);
        let color = o.get("color").and_then(Value::as_str).unwrap_or("#00000040");
        let inset = if o.get("inset").and_then(Value::as_bool) == Some(true) { "inset " } else { "" };
        self.shadow_one(&format!("{inset}{} {} {} {} {color}", fmt_num(n("x")), fmt_num(n("y")), fmt_num(n("blur")), fmt_num(n("spread"))))
    }

    /// `stroke` of a box: width, color, style and sides as border classes.
    fn stroke(&mut self, v: &Value, c: &mut Classes, label: &str) {
        let first = match v {
            Value::Array(list) => {
                if list.len() > 1 {
                    self.notes.insert(format!("{label} has {} strokes: only the first is a border", list.len()));
                }
                match list.first() {
                    Some(s) => s,
                    None => return,
                }
            }
            other => other,
        };
        let mut width = 1.0;
        let mut color: Option<String> = None;
        let mut style: Option<String> = None;
        let mut sides = [true; 4];
        let mut align: Option<String> = None;
        match first {
            Value::String(s) => {
                for w in s.split_whitespace() {
                    let lw = w.to_ascii_lowercase();
                    if let Some(n) = num(&Value::String(w.to_string())) {
                        width = n;
                    } else if matches!(lw.as_str(), "solid" | "dashed" | "dotted") {
                        style = Some(lw);
                    } else if matches!(lw.as_str(), "inside" | "outside" | "center") {
                        align = Some(lw);
                    } else {
                        color = Some(w.to_string());
                    }
                }
            }
            Value::Number(n) => width = n.as_f64().unwrap_or(1.0),
            Value::Object(o) => {
                color = o.get("color").or(o.get("paint")).or(o.get("fill")).and_then(Value::as_str).map(str::to_string);
                if let Some(w) = o.get("width").and_then(num) {
                    width = w;
                }
                style = o.get("style").and_then(Value::as_str).map(str::to_string);
                if let Some(d) = o.get("dash").filter(|d| !matches!(d, Value::Null) && d.as_array().is_none_or(|a| !a.is_empty())) {
                    style = Some("dashed".into());
                    self.notes.insert(format!("dash {d} of {label}: border-dashed draws the browser's dashes"));
                }
                if let Some(Value::Array(list)) = o.get("sides") {
                    let has = |n: &str| list.iter().any(|v| v.as_str() == Some(n));
                    sides = [has("top"), has("right"), has("bottom"), has("left")];
                }
                align = o.get("align").and_then(Value::as_str).map(str::to_string);
                if o.contains_key("cap") || o.contains_key("join") {
                    self.notes.insert(format!("stroke cap / join of {label} are not translated"));
                }
            }
            _ => return,
        }
        if width <= 0.0 {
            return;
        }
        let value = if width == 1.0 { String::new() } else { format!("[{}px]", fmt_num(width)) };
        for (side, group) in sides.iter().zip(["border-t", "border-r", "border-b", "border-l"]) {
            if *side {
                c.add(group, value.clone());
            }
        }
        if let Some(col) = color.and_then(|col| self.color(&Value::String(col))) {
            c.add("border-color", format!("border-{col}"));
        }
        match style.as_deref() {
            Some("dashed") => c.add("border-style", "border-dashed"),
            Some("dotted") => c.add("border-style", "border-dotted"),
            _ => {}
        }
        if matches!(align.as_deref(), Some("outside" | "center")) {
            self.notes.insert(format!("stroke of {label} is {}: a border is drawn inside the box (use outline or ring)", align.unwrap_or_default()));
        }
    }

    /// Box classes common to every element: size, spacing, paint, position.
    fn box_classes(&mut self, o: &Map<String, Value>, parent: Option<&str>, screen_root: bool, label: &str) -> Classes {
        let mut c = Classes::default();
        let layout = layout_of(o);
        // Layout of this frame.
        match layout {
            Some("row") => c.add("display", "flex"),
            Some("column") => {
                c.add("display", "flex");
                c.add("flex-direction", "flex-col");
            }
            Some("grid") => {
                c.add("display", "grid");
                // Tracks as the layout engine reads them: px, "<n>fr", "auto", else 1fr; two
                // equal columns by default.
                let cols = match o.get("columns") {
                    Some(Value::Array(cols)) => {
                        let parts: Vec<String> = cols
                            .iter()
                            .map(|x| match x.as_str() {
                                Some(s) if s.ends_with("fr") || s == "auto" => s.to_string(),
                                _ => num(x).map_or("1fr".into(), |n| format!("{}px", fmt_num(n))),
                            })
                            .collect();
                        format!("grid-cols-[{}]", parts.join("_"))
                    }
                    Some(v) => format!("grid-cols-{}", fmt_num(num(v).unwrap_or(2.0).max(1.0).trunc())),
                    None => "grid-cols-2".into(),
                };
                c.add("grid-template-columns", cols);
            }
            _ => {}
        }
        let auto_gap = o.get("gap").and_then(Value::as_str) == Some("auto");
        if let Some(gap) = o.get("gap").filter(|_| !auto_gap)
            && let Some(s) = self.spacing(gap)
        {
            c.add("gap", format!("gap-{s}"));
        }
        for (key, group, prefix) in [("rowGap", "row-gap", "gap-y"), ("colGap", "column-gap", "gap-x")] {
            if let Some(s) = o.get(key).and_then(|v| self.spacing(v)) {
                c.add(group, format!("{prefix}-{s}"));
            }
        }
        if o.get("wrap").and_then(Value::as_bool) == Some(true) {
            c.add("flex-wrap", "flex-wrap");
        }
        if layout.is_some() {
            // Children keep their own cross size unless told to stretch (Botgma's default).
            let a = match o.get("align").and_then(Value::as_str) {
                Some(a) => cross_align(a).unwrap_or_else(|| {
                    self.notes.insert(format!("align \"{a}\" of {label} is not a Botgma value: start"));
                    "start"
                }),
                None => "start",
            };
            c.add("align-items", format!("items-{a}"));
            // `gap: "auto"` spaces the children out, whatever `justify` says.
            let j = match (auto_gap, o.get("justify").and_then(Value::as_str)) {
                (true, _) => Some("between"),
                (false, Some(j)) => Some(main_align(j).unwrap_or_else(|| {
                    self.notes.insert(format!("justify \"{j}\" of {label} is not a Botgma value: start"));
                    "start"
                })),
                (false, None) => None,
            };
            if let Some(j) = j {
                c.add("justify-content", format!("justify-{j}"));
            }
        }
        // Padding: n | [v, h] | [t, h, b] | [t, r, b, l] | {top, right, bottom, left, x, y}.
        if let Some(p) = o.get("padding") {
            for (s, group) in self.padding(p).into_iter().zip(["pt", "pr", "pb", "pl"]) {
                if let Some(s) = s.filter(|s| s != "0") {
                    c.add(group, s);
                }
            }
        }
        // Position: absolute overlay in auto-layout, free position in a frame without layout,
        // or fixed / sticky when scrolling.
        let scroll = o.get("scroll").and_then(Value::as_str);
        let positioned = o.get("absolute").and_then(Value::as_bool) == Some(true) || (parent == Some("free") && !screen_root);
        // Size. A screen's root takes the viewport width: its fixed width is the device's.
        let main_axis_row = parent == Some("row");
        let ty = ty_of(o);
        let mut pinned = [false; 2];
        for (i, (key, axis, group, cross_full)) in [("w", "w", "width", "w-full"), ("h", "h", "height", "h-full")].into_iter().enumerate() {
            if screen_root {
                if key == "w" {
                    c.add("width", "w-full");
                } else {
                    c.add("min-height", "min-h-screen");
                }
                continue;
            }
            // Without a size, the layout engine's default (shapes are 100 × 100).
            let value = o.get(key).cloned().or_else(|| match ty.map(|ty| layout::default_dim(ty, o, key == "w")) {
                Some(Dim::Fixed(n)) => Some(Value::from(n)),
                _ => None,
            });
            let Some(v) = value else { continue };
            match parse_dim(Some(&v)) {
                Some(Dim::Hug) => {}
                Some(Dim::Fill(grow)) => {
                    let on_main = (key == "w") == main_axis_row && parent.is_some_and(|l| l != "grid" && l != "free");
                    if positioned {
                        pinned[i] = true;
                    } else if on_main {
                        c.add("flex", if grow == 1.0 { "flex-1".into() } else { format!("flex-[{}]", fmt_num(f64::from(grow))) });
                        c.add(if key == "w" { "min-width" } else { "min-height" }, if key == "w" { "min-w-0" } else { "min-h-0" });
                    } else {
                        c.add(group, cross_full);
                    }
                }
                Some(Dim::Pct(_)) => c.add(group, format!("{axis}-[{}]", v.as_str().unwrap_or_default().trim())),
                _ => {
                    if let Some(s) = self.spacing(&v) {
                        c.add(group, format!("{axis}-{s}"));
                    }
                }
            }
        }
        for (key, group, prefix) in [("minW", "min-width", "min-w"), ("maxW", "max-width", "max-w"), ("minH", "min-height", "min-h"), ("maxH", "max-height", "max-h")] {
            if screen_root {
                break;
            }
            if let Some(s) = o.get(key).and_then(|v| self.spacing(v)) {
                c.add(group, format!("{prefix}-{s}"));
            }
        }
        if let Some(a) = o.get("alignSelf").and_then(Value::as_str) {
            match cross_align(a).or((a == "auto").then_some("auto")) {
                Some(a) => c.add("align-self", format!("self-{a}")),
                None => {
                    self.notes.insert(format!("alignSelf \"{a}\" of {label} is not a Botgma value"));
                }
            }
        }
        if let Some(n) = o.get("colSpan").and_then(num) {
            c.add("grid-column", format!("col-span-{}", fmt_num(n)));
        }
        match scroll {
            Some("fixed") => c.add("position", "fixed"),
            Some("sticky") => c.add("position", "sticky"),
            _ if positioned => c.add("position", "absolute"),
            _ => {}
        }
        if positioned || scroll.is_some() {
            for (key, group) in [("x", "left"), ("y", "top"), ("right", "right"), ("bottom", "bottom")] {
                match o.get(key) {
                    Some(Value::String(s)) if s == "center" => {
                        if key == "x" {
                            c.add("left", "left-1/2");
                            c.add("translate-x", "-translate-x-1/2");
                        } else {
                            c.add("top", "top-1/2");
                            c.add("translate-y", "-translate-y-1/2");
                        }
                    }
                    // Against the far edge.
                    Some(Value::String(s)) if (key == "x" || key == "y") && matches!(s.as_str(), "right" | "bottom" | "end") => {
                        if key == "x" {
                            c.add("right", "right-0");
                        } else {
                            c.add("bottom", "bottom-0");
                        }
                    }
                    Some(Value::String(s)) if s.trim().ends_with('%') => c.add(group, format!("{group}-[{}]", s.trim())),
                    Some(v) => {
                        if let Some(s) = self.spacing(v) {
                            c.add(group, format!("{group}-{s}"));
                        }
                    }
                    None if scroll == Some("sticky") && key == "y" => c.add("top", "top-0"),
                    None => {}
                }
            }
            // Without an offset, an absolute layer sits at the parent's top left in Botgma;
            // a `fill` size stretches it between both edges. Fixed and sticky layers stay
            // where the flow puts them.
            if positioned {
                if (!c.has("left") && !c.has("right")) || (pinned[0] && !c.has("left")) {
                    c.add("left", "left-0");
                }
                if pinned[0] && !c.has("right") {
                    c.add("right", "right-0");
                }
                if (!c.has("top") && !c.has("bottom")) || (pinned[1] && !c.has("top")) {
                    c.add("top", "top-0");
                }
                if pinned[1] && !c.has("bottom") {
                    c.add("bottom", "bottom-0");
                }
            }
        }
        // A frame with positioned children is their containing block.
        let kids = o.get("children").and_then(Value::as_array);
        let free = layout.is_none() && kids.is_some_and(|k| !k.is_empty());
        if (free || kids.is_some_and(|k| k.iter().any(|k| k.get("absolute").and_then(Value::as_bool) == Some(true)))) && !positioned && scroll.is_none() {
            c.add("position", "relative");
        }
        // Paint.
        let is_text = ty == Some(Ty::Text);
        if !is_text && let Some(fill) = o.get("fill") {
            let fill = match fill {
                Value::Array(list) if list.len() == 1 => &list[0],
                other => other,
            };
            match fill {
                Value::String(s) if !s.contains("gradient(") => {
                    if let Some(col) = self.color(fill) {
                        c.add("background-color", format!("bg-{col}"));
                    }
                }
                Value::Null => {}
                _ => {
                    self.notes.insert("gradient or image fills are not translated: see `render` / `export`".into());
                }
            }
        }
        if let Some(r) = o.get("radius").and_then(|v| self.radius(v)) {
            c.add("border-radius", r);
        }
        if let Some(stroke) = o.get("stroke") {
            if is_text {
                self.notes.insert(format!("text outline (stroke) of {label} is not translated"));
            } else {
                self.stroke(stroke, &mut c, label);
            }
        }
        if let Some(shadow) = o.get("shadow").and_then(|v| self.shadow(v)) {
            c.add("box-shadow", shadow);
        }
        if let Some(op) = o.get("opacity").and_then(num).filter(|o| *o < 1.0) {
            c.add("opacity", format!("opacity-[{}]", fmt_num(op)));
        }
        // Frames clip by default in Botgma; in code only an explicit `clip: true` needs it.
        if o.get("clip").and_then(Value::as_bool) == Some(true) {
            c.add("overflow", "overflow-hidden");
        }
        // Effects.
        if let Some(r) = o.get("rotation").and_then(num).filter(|r| *r != 0.0) {
            c.add("rotate", format!("rotate-[{}deg]", fmt_num(r)));
        }
        if o.get("flipX").and_then(Value::as_bool) == Some(true) {
            c.add("scale-x", "-scale-x-100");
        }
        if o.get("flipY").and_then(Value::as_bool) == Some(true) {
            c.add("scale-y", "-scale-y-100");
        }
        const BLENDS: &[&str] = &[
            "multiply", "screen", "overlay", "darken", "lighten", "color-dodge", "color-burn", "hard-light", "soft-light",
            "difference", "exclusion", "hue", "saturation", "color", "luminosity", "plus-darker", "plus-lighter",
        ];
        match o.get("blend").and_then(Value::as_str) {
            Some(b) if BLENDS.contains(&b) => c.add("mix-blend", format!("mix-blend-{b}")),
            Some("normal" | "pass-through") | None => {}
            Some(b) => {
                self.notes.insert(format!("blend \"{b}\" of {label} has no utility"));
            }
        }
        for (key, group) in [("blur", "blur"), ("backdropBlur", "backdrop-blur")] {
            match o.get(key) {
                Some(Value::String(s)) if s.starts_with('$') => c.add(group, format!("{group}-{}", self.key(&s[1..]))),
                Some(v) => {
                    if let Some(n) = num(v).filter(|n| *n > 0.0) {
                        c.add(group, format!("{group}-[{}px]", fmt_num(n)));
                    }
                }
                None => {}
            }
        }
        if let Some(f) = o.get("filter").and_then(Value::as_str) {
            self.notes.insert(format!("filter \"{f}\" of {label}: use Tailwind's filter utilities (blur in px)"));
        }
        if o.get("mask").and_then(Value::as_bool) == Some(true) {
            self.notes.insert(format!("{label} masks its following siblings: use an SVG mask or `export` the layer"));
        }
        if o.get("cornerSmoothing").and_then(num).is_some_and(|s| s > 0.0) {
            self.notes.insert(format!("cornerSmoothing of {label} (squircle) has no CSS equivalent: rounded corners"));
        }
        if o.contains_key("arc") {
            self.notes.insert(format!("arc of {label} (pie / donut) is not translated: export it as SVG"));
        }
        c
    }

    /// The four sides of a padding (variables kept as spacing utilities).
    fn padding(&self, v: &Value) -> [Option<String>; 4] {
        box_sides(v, |_| true).map(|s| s.and_then(|v| self.spacing(v)))
    }

    /// Typography of a text: its style (`text-<style>`, plus the `default` style every text
    /// has), then what the node changes. Returns what its styles give it (the node's own
    /// props win over these, as in the renderer).
    fn text_classes(&mut self, o: &Map<String, Value>, label: &str, c: &mut Classes, resets: &mut Vec<(&'static str, String)>) -> Map<String, Value> {
        let p = self.p;
        let styles = &p.styles.text;
        // Styles as they apply on this version's device (their tablet / desktop values).
        let device = self.device.as_deref();
        let style_name = o.get("textStyle").and_then(Value::as_str);
        // The style its text-<style> utility stands for: the named one, else `default`.
        let chosen = style_name.unwrap_or("default");
        let chosen_style = styles.get(chosen).and_then(Value::as_object).map(|s| layout::text_style_for(s, device));
        if let Some(n) = style_name.filter(|_| chosen_style.is_none()) {
            self.notes.insert(format!("text style \"{n}\" of {label} does not exist"));
        }
        let chosen = style_name.or(chosen_style.as_ref().map(|_| chosen));
        let chosen_style = chosen_style.as_ref();
        let style = layout::effective_text_style(styles, style_name, device);
        let eff = |k: &str| o.get(k).or_else(|| style.get(k));
        // The text-<style> utility sets size, line height, letter spacing and weight. A node
        // that changes the size (or a style without one) gets explicit values instead: two
        // font-size utilities on one element follow Tailwind's sort, not the class order.
        let carried = |key: &str| chosen_style.and_then(|s| s.get(key));
        let explicit = chosen.is_none() || carried("size").is_none() || eff("size").is_some_and(|v| Some(v) != carried("size"));
        match chosen.filter(|_| !explicit) {
            Some(k) => c.add("font-size", format!("text-{}", slug(k))),
            None => {
                if let Some(cls) = eff("size").and_then(|v| self.font_size(v)) {
                    c.add("font-size", cls);
                }
            }
        }
        // The other props the utility carries; their groups are named like their variables.
        for (key, group) in &TEXT_PROPS[1..] {
            let Some(v) = eff(key) else { continue };
            match chosen.filter(|_| !explicit && Some(v) == carried(key)) {
                // Set by the style's utility: written only where a larger breakpoint must
                // restore it after an explicit value.
                Some(k) => {
                    let var = format!("--text-{}--{group}", slug(k));
                    c.add(group, match *key {
                        "lineHeight" => format!("~leading-({var})"),
                        "letterSpacing" => format!("~tracking-({var})"),
                        _ => format!("~font-[weight:var({var})]"),
                    });
                }
                None => {
                    let cls = match *key {
                        "lineHeight" => self.leading(v),
                        "letterSpacing" => self.tracking(v),
                        _ => Some(self.weight(v)),
                    };
                    if let Some(cls) = cls {
                        c.add(group, cls);
                    }
                }
            }
        }
        let style_font = chosen_style.and_then(|s| s.get("font")).and_then(Value::as_str);
        if let Some(f) = eff("font").and_then(Value::as_str) {
            // A style's family is in the theme (`--font-<name>`).
            c.add("font-family", if Some(f) == style_font && !f.starts_with('$') { format!("font-{}", slug(f)) } else { self.family(f) });
        }
        if let Some(f) = style_font {
            resets.push(("font-family", if f.starts_with('$') { self.family(f) } else { format!("font-{}", slug(f)) }));
        }
        // `fill` wins over `color`, as in the renderer.
        let paint = eff("fill").filter(|v| !v.is_null()).or(eff("color")).cloned();
        let paint = match paint {
            Some(Value::Array(list)) if list.len() == 1 => Some(list[0].clone()),
            other => other,
        };
        match paint {
            Some(Value::String(s)) if !s.contains("gradient(") => {
                if let Some(col) = self.color(&Value::String(s)) {
                    c.add("color", format!("text-{col}"));
                }
            }
            Some(Value::Null) | None => {}
            Some(_) => {
                self.notes.insert(format!("gradient text of {label} is not translated (bg-clip-text)"));
            }
        }
        if eff("italic").and_then(Value::as_bool) == Some(true) {
            c.add("font-style", "italic");
        }
        if let Some(a) = eff("align").and_then(Value::as_str) {
            match a {
                "left" | "start" => c.add("text-align", "text-left"),
                "center" | "middle" => c.add("text-align", "text-center"),
                "right" | "end" => c.add("text-align", "text-right"),
                "justify" => c.add("text-align", "text-justify"),
                other => {
                    self.notes.insert(format!("text align \"{other}\" of {label} is not a Botgma value"));
                }
            }
        }
        match eff("transform").and_then(Value::as_str) {
            Some("uppercase") => c.add("text-transform", "uppercase"),
            Some("lowercase") => c.add("text-transform", "lowercase"),
            Some("capitalize") => c.add("text-transform", "capitalize"),
            _ => {}
        }
        match eff("decoration").and_then(Value::as_str) {
            Some("underline") => c.add("text-decoration-line", "underline"),
            Some("line-through") => c.add("text-decoration-line", "line-through"),
            Some("overline") => c.add("text-decoration-line", "overline"),
            _ => {}
        }
        if let Some(n) = eff("maxLines").and_then(num).filter(|n| *n >= 1.0) {
            c.add("line-clamp", format!("line-clamp-{}", fmt_num(n.trunc())));
        }
        style
    }

    /// Classes of a rich-text span (its own typography).
    fn span_classes(&mut self, o: &Map<String, Value>) -> Vec<String> {
        let mut c = vec![];
        if let Some(s) = o.get("size").and_then(|v| self.font_size(v)) {
            c.push(s);
        }
        if let Some(w) = o.get("weight") {
            c.push(self.weight(w));
        }
        if let Some(t) = o.get("letterSpacing").and_then(|v| self.tracking(v)) {
            c.push(t);
        }
        if let Some(f) = o.get("font").and_then(Value::as_str) {
            c.push(self.family(f));
        }
        if let Some(col) = o.get("fill").or(o.get("color")).and_then(|v| self.color(v)) {
            c.push(format!("text-{col}"));
        }
        match o.get("italic").and_then(Value::as_bool) {
            Some(true) => c.push("italic".into()),
            Some(false) => c.push("not-italic".into()),
            None => {}
        }
        match o.get("decoration").and_then(Value::as_str) {
            Some("underline") => c.push("underline".into()),
            Some("line-through") => c.push("line-through".into()),
            Some("none") => c.push("no-underline".into()),
            _ => {}
        }
        match o.get("transform").and_then(Value::as_str) {
            Some(t @ ("uppercase" | "lowercase" | "capitalize")) => c.push(t.into()),
            Some("none") => c.push("normal-case".into()),
            _ => {}
        }
        c
    }

    // --- elements ------------------------------------------------------------------------------

    /// `link`: another screen (id or name) → `#<screen-slug>`; a web, mail or phone link, a path
    /// or an anchor stays as it is (never a `javascript:` link).
    fn href(&self, link: &str) -> String {
        let lower = link.trim_start().to_ascii_lowercase();
        if ["http://", "https://", "mailto:", "tel:", "/", "#"].iter().any(|p| lower.starts_with(p)) {
            return link.to_string();
        }
        let name = self.p.find(link).and_then(|n| n.get("name")).and_then(Value::as_str).unwrap_or(link);
        format!("#{}", slug(name))
    }

    fn open(&self, tag: &str, classes: &[String], attrs: &[(String, Attr)], self_closing: bool) -> String {
        let mut s = format!("<{tag}");
        for (k, v) in attrs {
            let _ = match v {
                Attr::Str(v) => write!(s, " {k}=\"{}\"", esc(v)),
                Attr::Expr(e) => write!(s, " {k}={{{e}}}"),
            };
        }
        if !classes.is_empty() {
            let _ = write!(s, " {}=\"{}\"", self.class_attr(), esc(&classes.join(" ")));
        }
        s + if self_closing { " />" } else { ">" }
    }

    /// The project file of a component: its main's `source`, else another variant's.
    fn component_source(&self, comp: &str, main: Option<&Value>) -> Option<String> {
        let src = |m: &Value| m.get("source").and_then(Value::as_str).map(str::to_string);
        main.and_then(src).or_else(|| self.lib.get(comp)?.iter().find_map(src))
    }

    /// `modes` of a frame as the data attributes the tokens export selects
    /// (`[data-theme="dark"]`). Responsive collections switch with media queries instead.
    fn mode_attrs(&self, modes: &BTreeMap<String, String>, attrs: &mut Vec<(String, Attr)>) {
        for (name, mode) in modes {
            let Some(c) = self.p.variables.iter().find(|c| c.name.eq_ignore_ascii_case(name)) else { continue };
            if crate::vars::is_responsive(c) || c.modes.first().is_some_and(|m| m.eq_ignore_ascii_case(mode)) {
                continue;
            }
            let attr = format!("data-{}", slug(&c.name));
            if !attrs.iter().any(|(k, _)| *k == attr) {
                attrs.push((attr, Attr::Str(slug(mode))));
            }
        }
    }

    /// One node and its subtree, before printing. `parent`: the parent's layout ("row",
    /// "column", "grid", or "free" for a frame without auto-layout).
    fn build(&mut self, v: &Value, parent: Option<&str>, screen_root: bool) -> Option<Item> {
        let o = v.as_object()?;
        if o.get("visible").and_then(Value::as_bool) == Some(false) {
            return None;
        }
        let name = o.get("name").and_then(Value::as_str).unwrap_or("");
        let ty = node_type(o);
        let id = o.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        let label = if name.is_empty() { format!("{ty} {id}") } else { format!("{name} ({id})") };
        if let Some(n) = o.get("note").and_then(Value::as_str).filter(|n| !n.trim().is_empty()) {
            self.layer_notes.insert(format!("{}: {}", if name.is_empty() { &label } else { name }, n.split_whitespace().collect::<Vec<_>>().join(" ")));
        }
        if self.in_component && let Some(vis) = o.get("visible").and_then(Value::as_str).filter(|s| s.starts_with('{')) {
            self.notes.insert(format!("{label} shows when {vis}: render it conditionally"));
        }
        // Instances: a component in JSX, the expanded markup in HTML.
        if ty == "instance" {
            let of = o.get("of").and_then(Value::as_str).unwrap_or("");
            let key = format!("{name}\u{1f}instance:{of}");
            let main = components::pick(self.lib, of, o.get("variant").and_then(Value::as_object));
            let comp = main.and_then(|m| m.get("component")).and_then(Value::as_str).unwrap_or(of).to_string();
            let source = self.component_source(&comp, main);
            self.used.insert(format!("{} ({})", self.component_name(&comp), main.and_then(|m| m.get("id")).and_then(Value::as_str).unwrap_or("?")), source);
            if o.get("overrides").is_some() {
                self.notes.insert(format!("instance {id} has overrides: compare with `get_tree`"));
            }
            if self.format == Format::Jsx {
                let mut attrs = vec![];
                let variant = o.get("variant").and_then(Value::as_object);
                for src in ["variant", "props"] {
                    for (k, val) in o.get(src).and_then(Value::as_object).into_iter().flatten() {
                        // A variant property goes before a prop of the same name.
                        if src == "props" && variant.is_some_and(|v| v.contains_key(k)) {
                            continue;
                        }
                        if !is_ident(k, true) {
                            self.notes.insert(format!("instance {id}: '{}' is not a prop name React accepts: left out", k));
                            continue;
                        }
                        attrs.push((k.clone(), match val {
                            Value::String(s) => Attr::Str(s.clone()),
                            other => Attr::Expr(other.to_string()),
                        }));
                    }
                }
                if let Some(link) = o.get("link").and_then(Value::as_str) {
                    attrs.push(("href".into(), Attr::Str(self.href(link))));
                }
                let classes = self.box_classes(&instance_place(o), parent, false, &label);
                // Its root's display, for `hidden` / `md:<display>` in a responsive merge.
                let display = match main.and_then(Value::as_object).and_then(layout_of) {
                    Some("grid") => "grid",
                    Some(_) => "flex",
                    None => default_display(main.and_then(|m| m.get("as")).and_then(Value::as_str).unwrap_or("div")),
                };
                return Some(Item::El(El { attrs, classes, ..El::new(key, label, self.component_name(&comp), display, Body::Void) }));
            }
            // One level: the instances inside come back here, under the same `nesting`.
            let mut warnings = vec![];
            let entered = self.nesting.enter(&comp, &id, &mut |w| warnings.push(w));
            let expanded = entered.then(|| components::expand(o, &id, self.lib, &mut |w| warnings.push(w))).flatten();
            self.notes.extend(warnings);
            let Some(mut expanded) = expanded else {
                if entered {
                    self.nesting.leave();
                }
                return Some(Item::Raw { key, label, lines: vec![self.comment(&comp)], classes: vec![] });
            };
            if let (Some(link), Some(e)) = (o.get("link"), expanded.as_object_mut()) {
                e.insert("link".into(), link.clone());
            }
            let mut item = self.build(&expanded, parent, screen_root);
            self.nesting.leave();
            if let Some(Item::El(e)) = &mut item {
                e.key = key;
                e.label = label;
                e.comment = Some(comp);
            }
            return item;
        }
        let key = format!("{name}\u{1f}{ty}");
        if let Some(src) = o.get("source").and_then(Value::as_str) {
            self.sources.insert(id.clone(), format!("{label} → {src}"));
        }
        // Vectors: inline SVG of the node as rendered.
        if matches!(ty.as_str(), "svg" | "path" | "polygon" | "star" | "boolean" | "line") {
            let ctx = self.render_ctx.get_or_insert_with(|| render::ctx(self.store, self.p));
            let lines = match self.layouts.node(ctx, &id, Mode::Web, None) {
                Ok(r) => {
                    let aria = if name.is_empty() { String::new() } else { format!(" aria-label=\"{}\" role=\"img\"", esc(name)) };
                    // Braces are JavaScript in JSX: a drawing's own (a text, an attribute) are references.
                    let svg = r.svg.replacen("<svg", &format!("<svg{aria}"), 1).replace('{', "&#123;").replace('}', "&#125;");
                    svg.lines().map(str::to_string).collect()
                }
                Err(e) => vec![self.comment(&format!("{name}: {e}"))],
            };
            return Some(Item::Raw { key, label, lines, classes: vec![] });
        }
        let mut classes = self.box_classes(o, parent, screen_root, &label);
        let mut resets: Vec<(&'static str, String)> = vec![];
        // Without its own row / column gap, a frame uses `gap` for both.
        if let Some(g) = classes.get("gap").map(str::to_string) {
            resets.push(("row-gap", g.replacen("gap-", "gap-y-", 1)));
            resets.push(("column-gap", g.replacen("gap-", "gap-x-", 1)));
        }
        let mut attrs: Vec<(String, Attr)> = vec![];
        if screen_root {
            attrs.push(("id".into(), Attr::Str(slug(o.get("name").and_then(Value::as_str).unwrap_or("screen")))));
            if let Some(i) = self.p.page_of(&id) {
                let modes = self.p.pages[i].modes.clone();
                self.mode_attrs(&modes, &mut attrs);
            }
        }
        if let Some(m) = o.get("modes").and_then(Value::as_object) {
            let modes: BTreeMap<String, String> = m.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect();
            self.mode_attrs(&modes, &mut attrs);
        }
        let link = o.get("link").and_then(Value::as_str).map(|l| self.href(l));
        let mut tag = o.get("as").and_then(Value::as_str).filter(|t| ELEMENTS.contains(t)).map(str::to_string);
        // Going to another screen is a link, even when it looks like a button.
        if link.is_some() && matches!(tag.as_deref(), None | Some("button")) {
            tag = Some("a".into());
        }
        if let Some(h) = &link {
            attrs.push((if tag.as_deref() == Some("a") { "href" } else { "data-href" }.into(), Attr::Str(h.clone())));
        }
        let el = |tag: String, attrs, classes: Classes, resets, body| {
            // A clamped text is a -webkit-box: shown again, it must stay one.
            let display = if classes.has("line-clamp") { "[display:-webkit-box]" } else { default_display(&tag) };
            Some(Item::El(El { attrs, classes, resets, ..El::new(key.clone(), label.clone(), tag, display, body) }))
        };
        match ty.as_str() {
            "text" => {
                let style = self.text_classes(o, &label, &mut classes, &mut resets);
                let eff = |k: &str| o.get(k).or_else(|| style.get(k));
                let tag = tag.unwrap_or_else(|| if self.phrasing { "span".into() } else { "p".into() });
                let text = o.get("text").map(|t| t.as_str().map_or_else(|| t.to_string(), str::to_string)).unwrap_or_default();
                let list = match eff("list").and_then(Value::as_str) {
                    Some("bullet" | "disc" | "ul") => Some(("ul", "list-disc")),
                    Some("number" | "ordered" | "ol") => Some(("ol", "list-decimal")),
                    _ => None,
                };
                let spans = o.get("spans").and_then(Value::as_array);
                let paragraphs = eff("paragraphSpacing").and_then(|v| self.spacing(v)).filter(|s| s != "0" && text.contains('\n'));
                if paragraphs.is_some() && (list.is_some() || spans.is_some()) {
                    self.notes.insert(format!("paragraphSpacing of {label} is not translated in a list or rich text"));
                }
                let paragraphs = paragraphs.filter(|_| list.is_none() && spans.is_none());
                // `valign` places the text in a fixed height.
                let fixed_h = o.get("h").is_some_and(|h| !matches!(parse_dim(Some(h)), Some(Dim::Hug | Dim::Fill(_))));
                let valign = eff("valign").and_then(Value::as_str).and_then(|v| match v {
                    "center" | "middle" => Some("center"),
                    "bottom" | "end" => Some("end"),
                    _ => None,
                });
                if let Some(va) = valign.filter(|_| fixed_h) {
                    if paragraphs.is_some() {
                        classes.add("justify-content", format!("justify-{va}"));
                    } else {
                        classes.add("align-content", format!("content-{va}"));
                    }
                }
                if let Some((lt, marker)) = list {
                    classes.add("list-style-type", marker);
                    classes.add("pl", "5");
                    let items = text.split('\n').enumerate().map(|(i, item)| Item::El(El::new(format!("\u{1f}li{i}"), format!("{label} item {}", i + 1), "li".into(), "list-item", Body::Inline(self.text(item, true))))).collect();
                    return el(lt.into(), attrs, classes, resets, Body::Kids(items));
                }
                let body = if let Some(spans) = spans {
                    let mut out = String::new();
                    for s in spans {
                        match s {
                            Value::String(t) => out += &self.inline_text(t),
                            Value::Object(so) => {
                                let t = so.get("text").and_then(Value::as_str).unwrap_or("");
                                let cls = self.span_classes(so);
                                let body = self.inline_text(t);
                                if cls.is_empty() {
                                    out += &body;
                                } else {
                                    let _ = write!(out, "<span {}=\"{}\">{body}</span>", self.class_attr(), esc(&cls.join(" ")));
                                }
                            }
                            _ => {}
                        }
                    }
                    out
                } else if let Some(gap) = paragraphs {
                    // Paragraphs spaced apart: one span each in a column.
                    classes.add("display", "flex");
                    classes.add("flex-direction", "flex-col");
                    classes.add("gap", format!("gap-{gap}"));
                    text.split('\n').map(|p| format!("<span>{}</span>", self.text(p, true))).collect()
                } else {
                    self.inline_text(&text)
                };
                el(tag, attrs, classes, resets, Body::Inline(body))
            }
            "image" => {
                let src = o.get("src").and_then(Value::as_str).unwrap_or("");
                if src == "placeholder" {
                    self.notes.insert(format!("image {label} is a placeholder: use the real image"));
                }
                let src = if src.contains("://") || src.starts_with("data:") { src.to_string() } else { format!("assets/{src}") };
                match o.get("fit").and_then(Value::as_str) {
                    Some("contain") => classes.add("object-fit", "object-contain"),
                    Some("fill" | "stretch") => classes.add("object-fit", "object-fill"),
                    Some("tile" | "repeat") => {
                        self.notes.insert(format!("image {label} is tiled: use a repeated background (bg-repeat)"));
                        classes.add("object-fit", "object-cover");
                    }
                    _ => classes.add("object-fit", "object-cover"),
                }
                attrs.push(("src".into(), Attr::Str(src)));
                attrs.push(("alt".into(), Attr::Str(name.to_string())));
                el("img".into(), attrs, classes, resets, Body::Void)
            }
            "icon" => {
                let icon = o.get("icon").and_then(Value::as_str).unwrap_or("circle");
                let size = o.get("w").or(o.get("size")).and_then(num).unwrap_or(24.0);
                classes.remove("width");
                classes.remove("height");
                classes.add("size", format!("size-{}", self.spacing(&Value::from(size)).unwrap_or("6".into())));
                if let Some(col) = o.get("color").or(o.get("fill")).and_then(|v| self.color(v)) {
                    classes.add("color", format!("text-{col}"));
                }
                let stroke_width = o.get("strokeWidth").and_then(num);
                if self.format == Format::Jsx {
                    let comp = pascal(icon);
                    self.used.insert(format!("{comp} (lucide-react)"), None);
                    let mut attrs = vec![("aria-hidden".to_string(), Attr::Str("true".into()))];
                    if let Some(w) = stroke_width {
                        attrs.push(("strokeWidth".into(), Attr::Expr(fmt_num(w))));
                    }
                    el(comp, attrs, classes, resets, Body::Void)
                } else {
                    if let Some(w) = stroke_width {
                        self.notes.insert(format!("strokeWidth {} of icon {label}: set it on the Lucide icon", fmt_num(w)));
                    }
                    attrs.push(("data-lucide".into(), Attr::Str(icon.to_string())));
                    attrs.push(("aria-hidden".into(), Attr::Str("true".into())));
                    el("i".into(), attrs, classes, resets, Body::Empty)
                }
            }
            _ => {
                if ty == "ellipse" {
                    classes.add("border-radius", "rounded-full");
                }
                let tag = tag.unwrap_or_else(|| if screen_root { "main".into() } else { "div".into() });
                if tag == "button" {
                    attrs.push(("type".into(), Attr::Str("button".into())));
                }
                let kids = o.get("children").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
                // An img holds nothing: `<img>…</img>` is invalid HTML and an error in React.
                if tag == "img" {
                    if !kids.is_empty() {
                        self.notes.insert(format!("{id}: an img element has no children; its layers are left out"));
                    }
                    return el(tag, attrs, classes, resets, Body::Void);
                }
                if matches!(tag.as_str(), "input" | "textarea") {
                    if classes.get("position") == Some("relative") {
                        classes.remove("position");
                    }
                    // The first text inside is the placeholder.
                    if let Some(t) = first_text(kids) {
                        attrs.push(("placeholder".into(), Attr::Str(t)));
                    }
                    let body = if tag == "input" { Body::Void } else { Body::Empty };
                    return el(tag, attrs, classes, resets, body);
                }
                let layout = layout_of(o).unwrap_or("free");
                if layout == "free" && kids.len() > 1 {
                    self.notes.insert("frames without auto-layout keep their children at fixed positions (absolute): consider auto-layout".into());
                }
                let outer = self.phrasing;
                self.phrasing = outer || PHRASING.contains(&tag.as_str());
                let items: Vec<Item> = kids.iter().filter_map(|k| self.build(k, Some(layout), false)).collect();
                self.phrasing = outer;
                el(tag, attrs, classes, resets, if items.is_empty() { Body::Empty } else { Body::Kids(items) })
            }
        }
    }

    fn print(&mut self, item: &Item, depth: usize) {
        match item {
            Item::Raw { lines, classes, .. } => {
                for (i, l) in lines.iter().enumerate() {
                    if i == 0 && !classes.is_empty() {
                        let l = l.replacen("<svg", &format!("<svg {}=\"{}\"", self.class_attr(), classes.join(" ")), 1);
                        self.line(depth, &l);
                    } else {
                        self.line(depth, l);
                    }
                }
            }
            Item::El(e) => {
                if let Some(c) = &e.comment {
                    let c = self.comment(c);
                    self.line(depth, &c);
                }
                let mut classes = render_classes(&e.classes.0, "");
                classes.extend(e.responsive.iter().cloned());
                let tag = &e.tag;
                let s = self.open(tag, &classes, &e.attrs, e.body == Body::Void && self.format == Format::Jsx);
                match &e.body {
                    Body::Void => self.line(depth, &s),
                    Body::Empty => self.line(depth, &format!("{s}</{tag}>")),
                    Body::Inline(text) => self.line(depth, &format!("{s}{text}</{tag}>")),
                    Body::Kids(kids) => {
                        self.line(depth, &s);
                        for k in kids {
                            self.print(k, depth + 1);
                        }
                        self.line(depth, &format!("</{tag}>"));
                    }
                }
            }
        }
    }

    // --- responsive merge ------------------------------------------------------------------------

    /// Breakpoint prefix of merged version `i`: none for the base, then `md` (tablet) /
    /// `lg` (desktop).
    fn prefix(&self, i: usize) -> &'static str {
        if i == 0 { "" } else { crate::vars::breakpoint(&self.devices[i]).unwrap_or("") }
    }

    /// One item from its versions (None where a version lacks it), mobile first. `scope`:
    /// the versions where its parent exists (elsewhere its own visibility does not matter).
    fn merge(&mut self, slots: &[Option<&Item>], scope: &[bool]) -> Option<Item> {
        let first = slots.iter().position(Option::is_some)?;
        match slots[first]? {
            Item::Raw { key, label, lines, .. } => {
                for (i, s) in slots.iter().enumerate().skip(first + 1) {
                    if let Some(Item::Raw { lines: other, .. }) = s
                        && other != lines
                    {
                        self.merge_notes.push(format!("vector {label} differs on {}", self.devices[i]));
                    }
                }
                // Shown only on the versions that have it, as an element without classes (an
                // svg is a block).
                let svg = El::new(String::new(), String::new(), "svg".into(), "block", Body::Void);
                let els: Vec<Option<&El>> = slots.iter().map(|s| s.map(|_| &svg)).collect();
                let (base, responsive) = self.merge_classes(&els, first, label, scope);
                let mut classes = render_classes(&base.0, "");
                classes.extend(responsive);
                Some(Item::Raw { key: key.clone(), label: label.clone(), lines: lines.clone(), classes })
            }
            Item::El(t) => {
                let els: Vec<Option<&El>> = slots
                    .iter()
                    .map(|s| match s {
                        Some(Item::El(e)) => Some(e),
                        _ => None,
                    })
                    .collect();
                Some(Item::El(self.merge_el(&els, first, t, scope)))
            }
        }
    }

    fn merge_el(&mut self, slots: &[Option<&El>], first: usize, t: &El, scope: &[bool]) -> El {
        let base = self.devices[first].clone();
        let (classes, responsive) = self.merge_classes(slots, first, &t.label, scope);
        for (i, s) in slots.iter().enumerate().skip(first + 1) {
            let Some(e) = s else { continue };
            let device = self.devices[i].clone();
            if e.tag != t.tag {
                self.merge_notes.push(format!("{} is <{}> on {device}, kept <{}>", t.label, e.tag, t.tag));
            }
            let differ: Vec<String> = e
                .attrs
                .iter()
                .filter(|a| !t.attrs.contains(*a))
                .map(|(k, v)| match v {
                    Attr::Str(s) => format!("{k}=\"{s}\""),
                    Attr::Expr(x) => format!("{k}={{{x}}}"),
                })
                .collect();
            if !differ.is_empty() {
                let what = if e.body == Body::Void && e.tag.starts_with(|c: char| c.is_ascii_uppercase()) { "props" } else { "attributes" };
                self.merge_notes.push(format!("{what} of {} on {device}: {}", t.label, differ.join(" ")));
            }
            if let (Body::Inline(a), Body::Inline(b)) = (&t.body, &e.body)
                && a != b
            {
                let short: String = b.chars().take(80).collect();
                self.merge_notes.push(format!("text of {} on {device}: \"{short}\" ({base}: \"{}\")", t.label, a.chars().take(80).collect::<String>()));
            }
        }
        let has_kids = slots.iter().flatten().any(|e| matches!(e.body, Body::Kids(_)));
        let body = if has_kids && !matches!(t.body, Body::Kids(_) | Body::Empty) {
            self.merge_notes.push(format!("{} has children on a larger device, not on {base}", t.label));
            t.body.clone()
        } else if has_kids {
            let rows = self.merge_rows(slots, &t.label);
            let present: Vec<bool> = slots.iter().map(Option::is_some).collect();
            let kids: Vec<Item> = rows.iter().filter_map(|r| self.merge(r, &present)).collect();
            if kids.is_empty() { Body::Empty } else { Body::Kids(kids) }
        } else {
            t.body.clone()
        };
        El {
            key: t.key.clone(),
            label: t.label.clone(),
            tag: t.tag.clone(),
            attrs: t.attrs.clone(),
            classes,
            responsive,
            display: t.display,
            resets: t.resets.clone(),
            body,
            comment: t.comment.clone(),
        }
    }

    /// The children of the versions of an element, matched by name and kind (the n-th of a
    /// repeated name with the n-th), in the base order; a child of only some versions is
    /// inserted after the one before it.
    fn merge_rows<'b>(&mut self, slots: &[Option<&'b El>], label: &str) -> Vec<Vec<Option<&'b Item>>> {
        let n = slots.len();
        let mut rows: Vec<(String, Vec<Option<&'b Item>>)> = vec![];
        for (i, s) in slots.iter().enumerate() {
            let Some(Body::Kids(kids)) = s.map(|e| &e.body) else { continue };
            let mut seen: HashMap<&str, usize> = HashMap::new();
            let mut last: Option<usize> = None;
            let mut reordered = false;
            for k in kids {
                let key = k.key();
                let occurrence = seen.entry(key).or_insert(0);
                let nth = *occurrence;
                *occurrence += 1;
                let found = rows.iter().enumerate().filter(|(_, r)| r.0 == key).nth(nth).map(|(j, _)| j);
                match found {
                    Some(j) if rows[j].1[i].is_none() => {
                        rows[j].1[i] = Some(k);
                        if last.is_some_and(|l| j < l) {
                            reordered = true;
                        }
                        last = Some(last.map_or(j, |l| l.max(j)));
                    }
                    _ => {
                        let at = last.map_or(0, |l| l + 1);
                        let mut row = vec![None; n];
                        row[i] = Some(k);
                        rows.insert(at, (key.to_string(), row));
                        last = Some(at);
                    }
                }
            }
            if reordered {
                let base = self.devices[slots.iter().position(Option::is_some).unwrap_or(0)].clone();
                self.merge_notes.push(format!("children of {label} are in another order on {}: kept the {base} order (use order-* classes)", self.devices[i]));
            }
        }
        rows.into_iter().map(|(_, r)| r).collect()
    }

    /// Base classes (of the smallest version that has the element) and the prefixed classes of
    /// the larger versions: a group that changes gets the new class, one that goes away its
    /// reset; versions without the element hide it.
    fn merge_classes(&mut self, slots: &[Option<&El>], first: usize, label: &str, scope: &[bool]) -> (Classes, Vec<String>) {
        let Some(t) = slots[first] else { return (Classes::default(), vec![]) };
        let mut groups: Vec<&'static str> = vec!["display"];
        for e in slots.iter().flatten() {
            for c in &e.classes.0 {
                if !groups.contains(&c.group) {
                    groups.push(c.group);
                }
            }
        }
        let mut base = t.classes.clone();
        let mut cur: HashMap<&str, Option<String>> = groups.iter().map(|g| (*g, t.classes.get(g).map(str::to_string))).collect();
        if scope[0] && slots[0].is_none() {
            // Hidden until the first version that has it.
            base.0.retain(|c| c.group != "display");
            base.0.insert(0, Cls { group: "display", value: "hidden".into() });
            cur.insert("display", Some("hidden".into()));
        }
        let mut responsive: Vec<String> = vec![];
        for (i, slot) in slots.iter().enumerate().skip(1).filter(|(i, _)| scope[*i]) {
            let prefix = self.prefix(i);
            let mut changed: Vec<Cls> = vec![];
            match slot {
                None => {
                    if cur["display"].as_deref() != Some("hidden") {
                        changed.push(Cls { group: "display", value: "hidden".into() });
                        cur.insert("display", Some("hidden".into()));
                    }
                }
                Some(e) => {
                    for &g in &groups {
                        let new = e.classes.get(g).map(str::to_string);
                        let old = cur.get(g).cloned().flatten();
                        if new == old {
                            continue;
                        }
                        match &new {
                            Some(v) => changed.push(Cls { group: g, value: v.clone() }),
                            None => match self.reset_of(g, e) {
                                Some(r) if r.is_empty() => {}
                                Some(r) => changed.push(Cls { group: g, value: r }),
                                None => self.merge_notes.push(format!("{label}: no reset for {} on {}", old.unwrap_or_default(), self.devices[i])),
                            },
                        }
                        cur.insert(g, new);
                    }
                }
            }
            responsive.extend(render_classes(&changed, prefix));
        }
        (base, responsive)
    }

    /// The class that undoes `old` (group `group`) on element `e`.
    fn reset_of(&self, group: &str, e: &El) -> Option<String> {
        if let Some((_, r)) = e.resets.iter().find(|(g, _)| *g == group) {
            return Some(r.clone());
        }
        if group == "display" {
            return Some(e.display.to_string());
        }
        reset(group).map(str::to_string)
    }

    // --- definitions and header ------------------------------------------------------------------

    /// The JSX name of component `name`: [`pascal`], numbered when another component of the
    /// maquette gets the same one ("Button Primary", then "Button/Primary" → `ButtonPrimary2`),
    /// so instances and the definition agree in every file.
    fn component_name(&self, name: &str) -> String {
        let base = pascal(name);
        let is_component = |k: &String, mains: &Vec<Value>| mains.iter().any(|m| m.get("component").and_then(Value::as_str) == Some(k.as_str()));
        let same = self.lib.iter().filter(|(k, mains)| is_component(k, mains) && pascal(k) == base);
        match same.map(|(k, _)| k).position(|k| k == name) {
            Some(i) if i > 0 => format!("{base}{}", i + 1),
            _ => base,
        }
    }

    /// A main component as a React function: its props (declared defaults, then variant
    /// properties) and its markup, where `{prop}` placeholders are expressions.
    fn component_definition(&mut self, main: &Value, name: &str, root: Option<&Item>) {
        let mut params: Vec<(&String, Value)> = vec![];
        let variants = self.lib.get(name).cloned().unwrap_or_default();
        let mut variant_keys: BTreeSet<String> = BTreeSet::new();
        for m in &variants {
            for k in m.get("variant").and_then(Value::as_object).into_iter().flatten().map(|(k, _)| k) {
                variant_keys.insert(k.clone());
            }
        }
        // A variant property goes before a prop of the same name.
        for (k, v) in main.get("props").and_then(Value::as_object).into_iter().flatten().filter(|(k, _)| !variant_keys.contains(*k)) {
            params.push((k, v.clone()));
        }
        for k in &variant_keys {
            let default = main.get("variant").and_then(|v| v.get(k)).cloned().unwrap_or(Value::Null);
            params.push((k, default));
        }
        let params: Vec<String> = params
            .into_iter()
            .filter_map(|(k, default)| {
                if is_ident(k, false) {
                    return Some(format!("{k} = {default}"));
                }
                self.notes.insert(format!("{name}: '{k}' cannot name a parameter in JavaScript: left out"));
                None
            })
            .collect();
        if variants.len() > 1 {
            let list: Vec<String> = variants
                .iter()
                .map(|m| format!("{} {}", m.get("id").and_then(Value::as_str).unwrap_or("?"), m.get("variant").map(Value::to_string).unwrap_or_default()))
                .collect();
            self.line(0, &format!("// {}", comment_text(&format!("Variants (call `code` on each id for its markup): {}", list.join(" · ")))));
        }
        self.line(0, &format!("export function {}({{ {} }}) {{", self.component_name(name), params.join(", ")));
        self.line(1, "return (");
        match root {
            Some(r) => self.print(r, 2),
            None => self.line(2, "null"),
        }
        self.line(1, ");");
        self.line(0, "}");
    }

    fn header(&self, page: usize, id: &str, node: &Value, screen: Option<&Screen>, merged: &[Version]) -> String {
        let p = self.p;
        let name = node.get("name").and_then(Value::as_str).unwrap_or(id);
        let mut lines = vec![format!("{name} ({id}) — {} · page {}", p.name, p.pages[page].name)];
        lines.push("Classes use the Tailwind theme of `export_tokens` (tailwind): add it to the project first.".into());
        // The project file that already draws it: edit that one.
        let own = std::iter::once(id).chain(merged.iter().map(|v| v.id.as_str())).find_map(|i| p.find(i)?.get("source")?.as_str().map(str::to_string));
        let own = own.or_else(|| {
            let comp = node.get("component").and_then(Value::as_str)?;
            self.component_source(comp, Some(node))
        });
        if let Some(src) = own {
            lines.push(format!("Code: {src} — edit this file rather than creating a new one."));
        }
        if let Some(s) = screen {
            if let [only] = merged
                && only.id != id
            {
                lines.push(format!("{} version {id} has no layers yet: this is the code of {}.", media_label(&s.me.device).unwrap_or(&s.me.device), only.describe()));
            } else if merged.len() > 1 {
                let bps: Vec<String> = merged
                    .iter()
                    .enumerate()
                    .skip(1)
                    .map(|(i, v)| {
                        let bp = self.prefix(i);
                        let at = self.vars.resolve(&format!("breakpoint.{bp}"), &Default::default()).and_then(|v| num(&v)).map_or_else(String::new, |w| format!(" ≥ {}px", fmt_num(w)));
                        format!("{bp}: = {}{at}", v.device)
                    })
                    .collect();
                let list: Vec<String> = merged.iter().map(Version::describe).collect();
                lines.push(format!(
                    "Responsive: one mobile-first markup of {} — no prefix = {}, {}. Layers of only some versions are hidden elsewhere. `responsive: false` gives one version.",
                    list.join(", "),
                    merged[0].device,
                    bps.join(", ")
                ));
                let extra: Vec<String> = s
                    .others
                    .iter()
                    .filter(|o| !merged.iter().any(|m| m.id == o.id))
                    .map(|o| format!("{} ({})", o.describe(), if o.empty { "empty" } else { "same name on the same device" }))
                    .collect();
                if !extra.is_empty() {
                    lines.push(format!("Left out of the merge: {}.", extra.join(", ")));
                }
            } else if s.others.is_empty() {
                lines.push(format!("Screen \"{}\": no other device version (same name on Mobile / Tablet / Desktop).", s.name));
            } else if s.others.iter().all(|o| o.empty) {
                let others: Vec<String> = s.others.iter().map(Version::describe).collect();
                lines.push(format!("Other device versions have no layers yet: {}.", others.join(", ")));
            } else {
                let others: Vec<String> = s.others.iter().map(Version::describe).collect();
                lines.push(format!("Also designed for: {} — `code` without `responsive: false` merges them mobile first.", others.join(", ")));
            }
        }
        if !self.used.is_empty() {
            let list: Vec<String> = self.used.iter().map(|(c, src)| src.as_ref().map_or_else(|| c.clone(), |s| format!("{c} → {s}: reuse it"))).collect();
            let rest = if self.used.iter().any(|(c, src)| src.is_none() && !c.ends_with("(lucide-react)")) { " — `code` on a component id gives its definition." } else { "" };
            lines.push(format!("Components: {}{rest}", list.join("; ")));
        }
        if !self.sources.is_empty() {
            lines.push(format!("Layers drawn by project files: {}.", self.sources.values().cloned().collect::<Vec<_>>().join("; ")));
        }
        let base = merged.first().map_or("base", |v| v.device.as_str());
        for n in &self.merge_notes {
            lines.push(format!("Not merged (kept the {base} version): {n}"));
        }
        for n in &self.notes {
            lines.push(format!("Note: {n}"));
        }
        for n in &self.layer_notes {
            lines.push(format!("Layer note — {n}"));
        }
        if self.format == Format::Jsx {
            let body: String = lines.iter().map(|l| format!("// {}\n", comment_text(l))).collect();
            return body;
        }
        let body: String = lines.iter().map(|l| format!("  {}\n", comment_text(l))).collect();
        format!("<!--\n{body}-->\n")
    }
}

/// Words JavaScript keeps for itself in a module: none names a parameter.
const RESERVED: &[&str] = &[
    "arguments", "await", "break", "case", "catch", "class", "const", "continue", "debugger", "default", "delete", "do", "else", "enum",
    "eval", "export", "extends", "false", "finally", "for", "function", "if", "implements", "import", "in", "instanceof", "interface",
    "let", "new", "null", "package", "private", "protected", "public", "return", "static", "super", "switch", "this", "throw", "true",
    "try", "typeof", "var", "void", "while", "with", "yield",
];

/// A name JS accepts as a parameter, or JSX as an attribute (`hyphens`: `aria-label`). Anything
/// else (spaces, `=`, braces) in a generated component would change its code.
fn is_ident(k: &str, hyphens: bool) -> bool {
    if !hyphens && RESERVED.contains(&k) {
        return false;
    }
    let mut chars = k.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$' || (hyphens && c == '-'))
}

/// The placement props of an instance (its own box in the parent), without the component's.
fn instance_place(o: &Map<String, Value>) -> Map<String, Value> {
    const PLACE: &[&str] = &["w", "h", "minW", "maxW", "minH", "maxH", "alignSelf", "colSpan", "absolute", "x", "y", "right", "bottom", "scroll"];
    let mut place: Map<String, Value> = o.iter().filter(|(k, _)| PLACE.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
    place.insert("type".into(), "instance".into());
    place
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

    /// A maquette with a Button component (two variants, drawn by a project file), a Mobile
    /// "Sign in" screen using it and linking to "Home", and the same "Sign in" on Desktop.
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
        p.styles.text.insert("body".into(), json!({"size": 16, "lineHeight": 1.5}));
        let page = |p: &Project, n: &str| p.page_index(Some(n)).unwrap();
        let mut button = json!({"id": "b1", "name": "Button", "component": "Button", "variant": {"tone": "primary"}, "props": {"label": "Go"},
            "layout": "row", "padding": [12, 20], "radius": "$radius.lg", "fill": "$color.primary", "as": "button", "source": "src/components/Button.tsx",
            "children": [{"id": "b1t", "text": "{label}", "textStyle": "body", "color": "#ffffff", "weight": 600}]});
        let ghost = json!({"id": "b2", "name": "Button ghost", "component": "Button", "variant": {"tone": "ghost"}, "props": {"label": "Go"}, "layout": "row", "children": [{"id": "b2t", "text": "{label}"}]});
        p.assign_ids(&mut button, true);
        let components = page(&p, "Components");
        p.pages[components].children.extend([button, ghost]);
        let screen = json!({"id": "s1", "name": "Sign in", "layout": "column", "gap": 16, "padding": 24, "source": "src/pages/SignIn.tsx", "children": [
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

    /// One screen, "Home", on Mobile and Desktop: a column becomes a row, a hero changes size,
    /// a menu icon exists only on mobile and a sidebar only on desktop.
    fn responsive(name: &str) -> (std::path::PathBuf, Store, Project) {
        let dir = std::env::temp_dir().join(format!("botgma-codegen-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let mut p = store.create("Shop").unwrap();
        p.styles.text.insert("body".into(), json!({"size": 16, "lineHeight": 1.5}));
        p.styles.text.insert("title".into(), json!({"size": 28, "desktop": {"size": 48}}));
        p.styles.text.insert("lead".into(), json!({"size": 20, "lineHeight": 1.2, "weight": 700}));
        let mobile = json!({"id": "m1", "name": "Home", "w": 390, "layout": "column", "gap": 16, "padding": 16, "children": [
            {"id": "mt", "name": "Title", "text": "Welcome", "textStyle": "body", "as": "h1"},
            {"id": "mh", "name": "Hero", "layout": "column", "gap": 8, "w": "fill", "children": [
                {"id": "mi", "name": "Photo", "src": "hero.png", "w": "fill", "h": 200},
                {"id": "mc", "name": "Copy", "text": "Short copy"}]},
            {"id": "mm", "name": "Menu", "icon": "menu"},
            {"id": "mp", "name": "Plans", "text": "Plans", "textStyle": "title", "as": "h2"},
            {"id": "mn", "name": "Lead", "text": "Lead", "textStyle": "lead"}]});
        let desktop = json!({"id": "d1", "name": "Home", "w": 1440, "layout": "row", "gap": 32, "padding": [32, 64], "children": [
            {"id": "dt", "name": "Title", "text": "Welcome", "textStyle": "body", "size": 32, "as": "h1"},
            {"id": "dh", "name": "Hero", "layout": "row", "gap": 8, "w": "fill", "children": [
                {"id": "di", "name": "Photo", "src": "hero.png", "w": "fill", "h": 400},
                {"id": "dc", "name": "Copy", "text": "A longer copy"}]},
            {"id": "ds", "name": "Sidebar", "layout": "column", "w": 320, "children": [{"id": "dl", "name": "Links", "text": "Links"}]},
            {"id": "dp", "name": "Plans", "text": "Plans", "textStyle": "title", "size": 48, "as": "h2"},
            {"id": "dn", "name": "Lead", "text": "Lead"}]});
        let m = p.page_index(Some("Mobile")).unwrap();
        p.pages[m].children.push(mobile);
        let d = p.page_index(Some("Desktop")).unwrap();
        p.pages[d].children.push(desktop);
        store.save(&p).unwrap();
        (dir, store, p)
    }

    #[test]
    fn screen_as_jsx_and_html() {
        let (dir, store, p) = maquette("screen");
        let jsx = generate(&store, &p, "s1", Format::Jsx, false).unwrap();
        assert!(jsx.contains("Other device versions have no layers yet: desktop s9 (1440 wide)."), "{jsx}");
        // Asked for the empty desktop placeholder: the code of the version that is designed.
        let empty = generate(&store, &p, "s9", Format::Jsx, true).unwrap();
        assert!(empty.contains("// Desktop version s9 has no layers yet: this is the code of mobile s1 (390 wide)."), "{empty}");
        assert!(empty.contains("<main id=\"sign-in\" className=\"flex flex-col gap-4 items-start p-6 w-full min-h-screen\">"), "{empty}");
        assert!(jsx.contains("export default function SignIn()"), "{jsx}");
        // Botgma keeps children at their own cross size unless `align` stretches them.
        assert!(jsx.contains("<main id=\"sign-in\" className=\"flex flex-col gap-4 items-start p-6 w-full min-h-screen\">"), "{jsx}");
        // Sticky is positioned: it already contains its absolute children (no `relative`).
        assert!(jsx.contains("<nav className=\"flex items-start justify-between sticky top-0\">"), "{jsx}");
        // Literal braces stay text outside a component definition.
        assert!(jsx.contains("<h1 className=\"text-text\">Hello {\"{\"}name{\"}\"}</h1>"), "{jsx}");
        assert!(jsx.contains("absolute top-0 right-0 bg-[#ef4444] rounded-full"), "{jsx}");
        assert!(jsx.contains("<Button tone=\"primary\" label=\"Sign in\" href=\"#home\" className=\"w-full\" />"), "{jsx}");

        let html = generate(&store, &p, "s1", Format::Html, false).unwrap();
        // The instance is expanded; its link makes the button an anchor, its text a span.
        assert!(html.contains("<a href=\"#home\" class=\"flex items-start py-3 px-5 w-full bg-primary rounded-lg\">"), "{html}");
        assert!(html.contains("<span class=\"text-body font-semibold text-white\">Sign in</span>"), "{html}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn component_definition_with_variants() {
        let (dir, store, p) = maquette("component");
        let jsx = generate(&store, &p, "b1", Format::Jsx, true).unwrap();
        assert!(jsx.contains("Variants (call `code` on each id for its markup): b1 {\"tone\":\"primary\"} · b2 {\"tone\":\"ghost\"}"), "{jsx}");
        assert!(jsx.contains("export function Button({ label = \"Go\", tone = \"primary\" })"), "{jsx}");
        assert!(jsx.contains("<span className=\"text-body font-semibold text-white\">{label}</span>"), "{jsx}");
        assert!(jsx.contains("// Code: src/components/Button.tsx — edit this file"), "{jsx}");
        // HTML shows the default property values.
        let html = generate(&store, &p, "b1", Format::Html, true).unwrap();
        assert!(html.contains(">Go</span>"), "{html}");
        assert!(generate(&store, &p, "nope", Format::Jsx, true).is_err());
        assert!(Format::parse(Some("vue")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn names_links_and_props_from_agents_cannot_inject_code() {
        let (dir, store, mut p) = maquette("inject");
        let mobile = p.page_index(Some("Mobile")).unwrap();
        p.pages[mobile].children.push(json!({"id": "x1", "name": "Evil\nfetch('//x') --> <img src=x onerror=alert(1)>", "layout": "column", "children": [
            {"id": "x2", "text": "Go", "link": "javascript:alert(1)"},
            {"id": "x3", "of": "Button", "props": {"label": "Hi", "onClick={()=>fetch('//x')} x": "1", "aria-label": "ok"}},
            {"id": "x4", "as": "img", "children": [{"id": "x5", "text": "inside"}]}]}));
        store.save(&p).unwrap();
        let jsx = generate(&store, &p, "x1", Format::Jsx, false).unwrap();
        // The name stays inside its `//` comment line, the link is a screen anchor, the odd prop
        // is left out (with a note), a hyphenated attribute stays.
        assert!(!jsx.contains("\nfetch("), "{jsx}");
        assert!(jsx.contains("<a href=\"#javascript-alert-1\">Go</a>"), "{jsx}");
        assert!(jsx.contains("<Button aria-label=\"ok\" label=\"Hi\" />"), "{jsx}");
        assert!(jsx.contains("<img") && !jsx.contains("</img>") && !jsx.contains("inside"), "{jsx}");
        let html = generate(&store, &p, "x1", Format::Html, false).unwrap();
        // The name stays inside the header comment: no `--` in a comment, and every one closed.
        let comments: String = html.split("<!--").skip(1).map(|c| c.split("-->").next().unwrap_or("")).collect();
        assert!(!comments.contains("--"), "{html}");
        assert_eq!(html.matches("<!--").count(), html.matches("-->").count(), "{html}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_component_with_odd_prop_names_is_valid_javascript() {
        let (dir, store, mut p) = maquette("odd-props");
        let comps = p.page_index(Some("Components")).unwrap();
        p.pages[comps].children.push(json!({"id": "o1", "name": "Tag", "component": "Tag", "variant": {"tone": "a"},
            "props": {"class": "y", "default": true, "label": "Hi", "tone": "x"}, "layout": "row", "children": [{"id": "o2", "text": "{label} {class}"}]}));
        let mobile = p.page_index(Some("Mobile")).unwrap();
        p.pages[mobile].children.push(json!({"id": "x1", "name": "Uses", "layout": "row", "children": [
            {"id": "x2", "of": "Tag", "variant": {"tone": "a"}, "props": {"tone": "x", "label": "Yo"}}]}));
        store.save(&p).unwrap();
        let jsx = generate(&store, &p, "o1", Format::Jsx, false).unwrap();
        // `class` and `default` are reserved words, and a parameter is named once.
        assert!(jsx.contains("export function Tag({ label = \"Hi\", tone = \"a\" }) {"), "{jsx}");
        assert!(jsx.contains("'class' cannot name a parameter"), "{jsx}");
        assert!(jsx.contains("{label} {\"{\"}class{\"}\"}"), "{jsx}");
        let jsx = generate(&store, &p, "x1", Format::Jsx, false).unwrap();
        assert!(jsx.contains("<Tag label=\"Yo\" tone=\"a\" />") || jsx.contains("<Tag tone=\"a\" label=\"Yo\" />"), "{jsx}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn braces_in_a_drawing_are_not_code() {
        let (dir, store, mut p) = maquette("braces");
        let mobile = p.page_index(Some("Mobile")).unwrap();
        p.pages[mobile].children.push(json!({"id": "x1", "name": "Uses", "layout": "row", "children": [
            {"id": "x2", "svg": "<svg viewBox=\"0 0 9 9\"><text>{alert(1)}</text></svg>", "w": 9, "h": 9}]}));
        store.save(&p).unwrap();
        let jsx = generate(&store, &p, "x1", Format::Jsx, false).unwrap();
        assert!(jsx.contains("&#123;alert(1)&#125;") && !jsx.contains("{alert"), "{jsx}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_radius_takes_the_name_its_variable_has_in_the_theme() {
        let (dir, store, mut p) = maquette("radius");
        let mobile = p.page_index(Some("Mobile")).unwrap();
        p.pages[mobile].children.push(json!({"id": "x1", "name": "Card", "radius": "$space.4", "layout": "row", "children": []}));
        store.save(&p).unwrap();
        // `space.4` is `--spacing-4` in the tokens (the Tailwind theme).
        assert!(generate(&store, &p, "x1", Format::Jsx, false).unwrap().contains("rounded-[var(--spacing-4)]"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn component_names_in_any_script_stay_apart() {
        let (dir, store, mut p) = maquette("names");
        let comps = p.page_index(Some("Components")).unwrap();
        for (id, name) in [("k1", "ボタン"), ("k2", "カード"), ("k3", "Button Primary"), ("k4", "Button/Primary"), ("k5", "2col")] {
            p.pages[comps].children.push(json!({"id": id, "name": name, "component": name, "w": 10, "h": 10}));
        }
        let mobile = p.page_index(Some("Mobile")).unwrap();
        p.pages[mobile].children.push(json!({"id": "u1", "name": "Uses", "layout": "column", "children": [
            {"id": "u2", "of": "ボタン"}, {"id": "u3", "of": "カード"}, {"id": "u4", "of": "Button Primary"}, {"id": "u5", "of": "Button/Primary"}, {"id": "u6", "of": "2col"}]}));
        store.save(&p).unwrap();
        let jsx = generate(&store, &p, "u1", Format::Jsx, false).unwrap();
        for tag in ["<ボタン ", "<カード ", "<ButtonPrimary ", "<ButtonPrimary2 ", "<C2col "] {
            assert!(jsx.contains(tag), "{tag}: {jsx}");
        }
        // A definition takes the name its instances use.
        assert!(generate(&store, &p, "k4", Format::Jsx, false).unwrap().contains("export function ButtonPrimary2("));
        assert!(generate(&store, &p, "k1", Format::Jsx, false).unwrap().contains("export function ボタン("));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn values_that_are_not_numbers_write_no_class() {
        let (dir, store, mut p) = maquette("nan");
        let mobile = p.page_index(Some("Mobile")).unwrap();
        p.pages[mobile].children.push(json!({"id": "x1", "name": "Odd", "layout": "column", "gap": "NaN", "padding": "1e300", "radius": "inf", "children": [
            {"id": "x2", "text": "Go", "size": "NaN", "letterSpacing": "inf"}]}));
        store.save(&p).unwrap();
        let jsx = generate(&store, &p, "x1", Format::Jsx, false).unwrap();
        for bad in ["NaN", "inf", "9223372036854775807"] {
            assert!(!jsx.contains(bad), "{bad}: {jsx}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_component_holding_itself_is_written_once() {
        let (dir, store, mut p) = maquette("self");
        let components = p.page_index(Some("Components")).unwrap();
        p.pages[components].children.push(json!({"id": "t1", "name": "Tree", "component": "Tree", "layout": "row", "children": [{"id": "t2", "of": "Tree"}, {"id": "t3", "of": "Tree"}]}));
        let mobile = p.page_index(Some("Mobile")).unwrap();
        p.pages[mobile].children.push(json!({"id": "s1", "name": "Screen", "layout": "column", "children": [{"id": "s2", "of": "Tree"}]}));
        store.save(&p).unwrap();
        let html = generate(&store, &p, "s1", Format::Html, false).unwrap();
        assert!(html.len() < 20_000, "{} bytes", html.len());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn header_points_to_the_project_files() {
        let (dir, store, p) = maquette("sources");
        let jsx = generate(&store, &p, "s1", Format::Jsx, false).unwrap();
        assert!(jsx.contains("// Code: src/pages/SignIn.tsx — edit this file rather than creating a new one."), "{jsx}");
        assert!(jsx.contains("// Components: Button (b1) → src/components/Button.tsx: reuse it\n"), "{jsx}");
        // HTML expands the instance, and still names the component's file.
        let html = generate(&store, &p, "s1", Format::Html, false).unwrap();
        assert!(html.contains("Components: Button (b1) → src/components/Button.tsx: reuse it"), "{html}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn device_versions_merge_mobile_first() {
        let (dir, store, p) = responsive("responsive");
        // From either version: mobile is the base, desktop adds `lg:` (64rem).
        for id in ["m1", "d1"] {
            let jsx = generate(&store, &p, id, Format::Jsx, true).unwrap();
            assert!(jsx.contains("// Responsive: one mobile-first markup of mobile m1 (390 wide), desktop d1 (1440 wide) — no prefix = mobile, lg: = desktop"), "{jsx}");
            // Column → row: `flex-row` puts back the default direction; padding 16 → 32 / 64.
            assert!(jsx.contains("<main id=\"home\" className=\"flex flex-col gap-4 items-start p-4 w-full min-h-screen lg:flex-row lg:gap-8 lg:py-8 lg:px-16\">"), "{jsx}");
            // A size of its own makes the desktop typography explicit (two font-size utilities
            // would follow Tailwind's sort, not the class order).
            assert!(jsx.contains("<h1 className=\"text-body lg:text-[32px] lg:leading-[1.5]\">Welcome</h1>"), "{jsx}");
            // Full width in the column, sharing the row on desktop.
            assert!(jsx.contains("<div className=\"flex flex-col gap-2 items-start w-full lg:flex-row lg:w-auto lg:flex-1 lg:min-w-0\">"), "{jsx}");
            assert!(jsx.contains("<img src=\"assets/hero.png\" alt=\"Photo\" className=\"w-full h-50 object-cover lg:w-auto lg:h-100 lg:flex-1 lg:min-w-0\" />"), "{jsx}");
            // Only where designed: the sidebar on desktop, the menu on mobile.
            assert!(jsx.contains("<div className=\"hidden flex-col items-start w-80 lg:flex\">"), "{jsx}");
            assert!(jsx.contains("<Menu aria-hidden=\"true\" className=\"size-6 lg:hidden\" />"), "{jsx}");
            // Text that differs keeps the base one, and says so.
            assert!(jsx.contains("<p>Short copy</p>"), "{jsx}");
            // 48 is the style's own desktop size: the exported text-title already has it.
            assert!(jsx.contains("<h2 className=\"text-title\">Plans</h2>"), "{jsx}");
            // A style dropped on desktop: what text-lead set (size, line height, weight) is
            // put back to Botgma's defaults.
            assert!(jsx.contains("<p className=\"text-lead lg:text-[16px] lg:leading-[normal] lg:font-normal\">Lead</p>"), "{jsx}");
            assert!(jsx.contains("// Not merged (kept the mobile version): text of Copy (mc) on desktop: \"A longer copy\""), "{jsx}");
            // The sidebar comes after the hero, as on desktop.
            let (hero, side, menu) = (jsx.find("alt=\"Photo\"").unwrap(), jsx.find("w-80").unwrap(), jsx.find("<Menu").unwrap());
            assert!(hero < side && side < menu, "{jsx}");
        }
        // Opting out: this version only, the others listed.
        let single = generate(&store, &p, "d1", Format::Jsx, false).unwrap();
        assert!(single.contains("Also designed for: mobile m1 (390 wide)"), "{single}");
        assert!(single.contains("<main id=\"home\" className=\"flex gap-8 items-start py-8 px-16 w-full min-h-screen\">"), "{single}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn three_versions_use_md_and_lg() {
        let (dir, store, mut p) = maquette("three");
        let page = |p: &Project, n: &str| p.page_index(Some(n)).unwrap();
        let mobile = json!({"id": "pm", "name": "Plans", "layout": "column", "children": [
            {"id": "pm1", "name": "Grid", "layout": "grid", "columns": 1, "gap": 16},
            {"id": "pmb", "name": "Buy", "of": "Button", "props": {"label": "Buy"}, "w": "fill"},
            {"id": "pmt", "name": "Tip", "text": "Swipe", "maxLines": 1},
            {"id": "pml", "name": "List", "layout": "column", "rowGap": 8}]});
        let tablet = json!({"id": "pt", "name": "Plans", "layout": "column", "children": [
            {"id": "pt1", "name": "Grid", "layout": "grid", "columns": 2, "gap": 16},
            {"id": "ptb", "name": "Buy", "of": "Button", "props": {"label": "Buy now"}, "w": "fill"},
            {"id": "ptx", "name": "Promo", "layout": "row", "children": [{"id": "ptx1", "text": "Promo"}]},
            {"id": "ptl", "name": "List", "layout": "column", "rowGap": 8}]});
        let desktop = json!({"id": "pd", "name": "Plans", "layout": "column", "children": [
            {"id": "pdb", "name": "Buy", "of": "Button", "props": {"label": "Buy"}, "w": 320},
            {"id": "pd1", "name": "Grid", "layout": "grid", "gap": 16},
            {"id": "pdt", "name": "Tip", "text": "Swipe"},
            {"id": "pdl", "name": "List", "layout": "column", "gap": 32}]});
        for (n, screen) in [("Mobile", mobile), ("Tablet", tablet), ("Desktop", desktop)] {
            let i = page(&p, n);
            p.pages[i].children.push(screen);
        }
        store.save(&p).unwrap();
        let jsx = generate(&store, &p, "pt", Format::Jsx, true).unwrap();
        assert!(jsx.contains("no prefix = mobile, md: = tablet ≥ 768px, lg: = desktop ≥ 1024px"), "{jsx}");
        // No `columns`: two, as the layout engine draws it (same as tablet, so no lg: class).
        assert!(jsx.contains("<div className=\"grid grid-cols-1 gap-4 items-start md:grid-cols-2\"></div>"), "{jsx}");
        assert!(jsx.contains("<Button label=\"Buy\" className=\"w-full lg:w-80\" />"), "{jsx}");
        assert!(jsx.contains("Not merged (kept the mobile version): props of Buy (pmb) on tablet: label=\"Buy now\""), "{jsx}");
        // Tablet only: shown from md, hidden again from lg; its text needs nothing of its own.
        assert!(jsx.contains("<div className=\"hidden items-start md:flex lg:hidden\">\n        <p>Promo</p>"), "{jsx}");
        // Absent on tablet, back on desktop without a line limit.
        assert!(jsx.contains("<p className=\"line-clamp-1 md:hidden lg:block lg:line-clamp-none\">Swipe</p>"), "{jsx}");
        // Without its own row gap, desktop's column uses `gap`, as the layout engine does.
        assert!(jsx.contains("<div className=\"flex flex-col gap-y-2 items-start lg:gap-y-8 lg:gap-8\"></div>"), "{jsx}");
        assert!(jsx.contains("children of Plans (pm) are in another order on desktop: kept the mobile order"), "{jsx}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn resets_put_back_the_initial_value() {
        // Tailwind CSS v4: the utility that sets each property back to its initial value.
        for (group, class) in [
            ("flex-direction", "flex-row"),
            ("flex-wrap", "flex-nowrap"),
            ("grid-template-columns", "grid-cols-none"),
            ("gap", "gap-0"),
            ("row-gap", "gap-y-0"),
            ("column-gap", "gap-x-0"),
            ("align-items", "items-stretch"),
            ("justify-content", "justify-normal"),
            ("align-self", "self-auto"),
            ("width", "w-auto"),
            ("height", "h-auto"),
            ("min-width", "min-w-auto"),
            ("max-width", "max-w-none"),
            ("flex", "flex-initial"),
            ("grid-column", "col-auto"),
            ("position", "static"),
            ("left", "left-auto"),
            ("background-color", "bg-transparent"),
            ("border-radius", "rounded-none"),
            ("box-shadow", "shadow-none"),
            ("opacity", "opacity-100"),
            ("overflow", "overflow-visible"),
            ("font-style", "not-italic"),
            ("text-transform", "normal-case"),
            ("text-decoration-line", "no-underline"),
            ("object-fit", "object-fill"),
        ] {
            assert_eq!(reset(group), Some(class), "{group}");
        }
        // Sides come back as the shortest classes.
        let sides = |v: [Option<&str>; 4]| compress("p", v).join(" ");
        assert_eq!(sides([Some("0"), Some("0"), Some("0"), Some("0")]), "p-0");
        assert_eq!(sides([Some("8"), Some("16"), Some("8"), Some("16")]), "py-8 px-16");
        assert_eq!(sides([Some("2"), Some("4"), Some("6"), Some("4")]), "pt-2 px-4 pb-6");
        assert_eq!(compress("border", [None, None, Some(""), None]).join(" "), "border-b");
        assert_eq!(compress("border", [Some("[2px]"); 4]).join(" "), "border-[2px]");
    }

    #[test]
    fn props_are_translated_faithfully() {
        let (dir, store, mut p) = maquette("fidelity");
        let screen = json!({"id": "f1", "name": "Fidelity", "layout": "horizontal", "justify": "space-between", "align": "baseline", "padding": [8, 16, 24], "children": [
            // Node props override the text style.
            {"id": "f2", "text": "Styled", "textStyle": "body", "size": 14, "lineHeight": 24, "letterSpacing": "2%", "font": "Inter"},
            {"id": "f3", "layout": "column", "stroke": {"width": 2, "color": "$color.text", "sides": ["bottom"], "dash": [4, 2]}, "radius": "full"},
            {"id": "f4", "layout": "column", "stroke": ["1 #e5e7eb", "2 #000000"], "shadow": {"y": 4, "blur": 12, "color": "#0000001a"}},
            {"id": "f5", "layout": "column", "stroke": "2 dashed $color.text"},
            {"id": "f6", "text": "Centered", "h": 40, "valign": "center", "lineHeight": 1.4, "fill": "#ef4444"},
            {"id": "f7", "text": "One\nTwo", "paragraphSpacing": 12},
            {"id": "f8", "spans": [{"text": "Bold ", "weight": 700}, {"text": "link", "color": "$color.primary", "decoration": "underline"}]}]});
        let m = p.page_index(Some("Mobile")).unwrap();
        p.pages[m].children.push(screen);
        store.save(&p).unwrap();
        let jsx = generate(&store, &p, "f1", Format::Jsx, true).unwrap();
        assert!(jsx.contains("className=\"flex items-baseline justify-between pt-2 px-4 pb-6 w-full min-h-screen\""), "{jsx}");
        // A size of its own: explicit values, not text-body plus a second font-size utility.
        assert!(jsx.contains("<p className=\"text-[14px] leading-[24px] tracking-[0.02em] font-[Inter]\">Styled</p>"), "{jsx}");
        assert!(jsx.contains("<div className=\"flex flex-col items-start rounded-full border-b-[2px] border-text border-dashed\"></div>"), "{jsx}");
        assert!(jsx.contains("Note: dash [4,2] of"), "{jsx}");
        assert!(jsx.contains("<div className=\"flex flex-col items-start border border-[#e5e7eb] shadow-[0_4px_12px_0_#0000001a]\"></div>"), "{jsx}");
        assert!(jsx.contains("has 2 strokes: only the first is a border"), "{jsx}");
        assert!(jsx.contains("<div className=\"flex flex-col items-start border-[2px] border-text border-dashed\"></div>"), "{jsx}");
        assert!(jsx.contains("<p className=\"h-10 leading-[1.4] text-[#ef4444] content-center\">Centered</p>"), "{jsx}");
        assert!(jsx.contains("<p className=\"flex flex-col gap-3\"><span>One</span><span>Two</span></p>"), "{jsx}");
        assert!(jsx.contains("<p><span className=\"font-bold\">Bold </span><span className=\"text-primary underline\">link</span></p>"), "{jsx}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn pills_and_colors_are_exported_as_drawn() {
        let (dir, store, mut p) = maquette("pills-colors");
        let screen = json!({"id": "k1", "name": "Pills", "layout": "column", "children": [
            {"id": "k2", "layout": "row", "radius": "pill"},
            {"id": "k3", "layout": "row", "radius": "50%"},
            {"id": "k4", "layout": "row", "radius": "round", "fill": "#000/10"},
            {"id": "k5", "text": "Navy", "color": "navy"},
            {"id": "k6", "layout": "row", "shadow": "0 2 4 0 #000/10", "stroke": "1 red"}]});
        let m = p.page_index(Some("Mobile")).unwrap();
        p.pages[m].children.push(screen);
        store.save(&p).unwrap();
        let jsx = generate(&store, &p, "k1", Format::Jsx, false).unwrap();
        // Drawn as pills (svg::radii): Tailwind's `rounded-full`.
        assert_eq!(jsx.matches("rounded-full").count(), 3, "{jsx}");
        // CSS colors: 10% of 255 is 25.5, rounded to 26 (1a); navy is #000080 and red #ff0000
        // (CSS Color Module, named colors).
        assert!(jsx.contains("bg-[#0000001a]"), "{jsx}");
        assert!(jsx.contains("text-[#000080]"), "{jsx}");
        assert!(jsx.contains("shadow-[0_2px_4px_0_#0000001a]"), "{jsx}");
        assert!(jsx.contains("border-[#ff0000]"), "{jsx}");
        assert!(!jsx.contains("#000/10") && !jsx.contains("has no utility"), "{jsx}");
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

    #[test]
    fn a_variable_that_refers_to_itself_counts_as_unset() {
        let (dir, store, mut p) = maquette("loops");
        p.variables.push(serde_json::from_value(json!({"name": "Loops", "modes": ["one"], "vars": {
            "odd": {"value": "$odd"}, "ping": {"value": "$pong"}, "pong": {"value": "$ping"}, "wide": {"value": 12}, "inner": {"value": "$wide"}}})).unwrap());
        let screen = json!({"id": "k1", "name": "Loops", "layout": "column", "gap": "$odd", "padding": "$ping", "children": [
            {"id": "k2", "text": "Bold", "weight": "$pong"}, {"id": "k3", "layout": "row", "gap": "$inner"}]});
        let m = p.page_index(Some("Mobile")).unwrap();
        p.pages[m].children.push(screen);
        store.save(&p).unwrap();
        let jsx = generate(&store, &p, "k1", Format::Jsx, false).unwrap();
        // 12 px is 3 of Tailwind's 4 px steps; a loop has no value.
        assert_eq!(jsx.matches("gap-").count(), 1, "{jsx}");
        assert!(jsx.contains("gap-3") && !jsx.contains(" p-") && jsx.contains("font-normal"), "{jsx}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
