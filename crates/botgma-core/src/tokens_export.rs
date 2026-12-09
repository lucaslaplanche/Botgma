//! Export variables and text styles as Tailwind CSS v4 (@theme), Tailwind v3
//! (tailwind.config.js + CSS variables), plain CSS variables, or W3C design tokens JSON.
//! Tailwind namespaces: https://tailwindcss.com/docs/theme#theme-variable-namespaces
//! Theme modes (light / dark) become selectors; device modes (mobile / tablet / desktop) and the
//! text styles' device overrides become `@media (width >= …)` blocks, mobile first.

use crate::model::parse_color;
use crate::store::{Collection, Project};
use crate::vars::{Modes, Vars};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Cat {
    Color,
    Spacing,
    Radius,
    Text,
    Font,
    Weight,
    Tracking,
    Leading,
    Shadow,
    Blur,
    Breakpoint,
    Container,
}

impl Cat {
    fn ns(self) -> &'static str {
        match self {
            Cat::Color => "color",
            Cat::Spacing => "spacing",
            Cat::Radius => "radius",
            Cat::Text => "text",
            Cat::Font => "font",
            Cat::Weight => "font-weight",
            Cat::Tracking => "tracking",
            Cat::Leading => "leading",
            Cat::Shadow => "shadow",
            Cat::Blur => "blur",
            Cat::Breakpoint => "breakpoint",
            Cat::Container => "container",
        }
    }
    fn v3_key(self) -> &'static str {
        match self {
            Cat::Color => "colors",
            Cat::Spacing => "spacing",
            Cat::Radius => "borderRadius",
            Cat::Text => "fontSize",
            Cat::Font => "fontFamily",
            Cat::Weight => "fontWeight",
            Cat::Tracking => "letterSpacing",
            Cat::Leading => "lineHeight",
            Cat::Shadow => "boxShadow",
            Cat::Blur => "blur",
            Cat::Breakpoint => "screens",
            Cat::Container => "maxWidth",
        }
    }
    fn px(self) -> bool {
        matches!(
            self,
            Cat::Spacing
                | Cat::Radius
                | Cat::Text
                | Cat::Tracking
                | Cat::Blur
                | Cat::Breakpoint
                | Cat::Container
        )
    }
}

/// Category words recognised as the first segment of a variable name.
fn prefix_cat(word: &str) -> Option<Cat> {
    Some(match word {
        "color" | "colors" | "colour" => Cat::Color,
        "space" | "spacing" | "gap" | "padding" | "margin" | "size" | "sizes" | "sizing" => {
            Cat::Spacing
        }
        "radius" | "radii" | "rounded" | "corner" | "corners" | "border-radius" => Cat::Radius,
        "font-size" | "fontsize" | "text-size" | "type-size" => Cat::Text,
        "font" | "fonts" | "font-family" | "family" => Cat::Font,
        "weight" | "font-weight" | "fontweight" => Cat::Weight,
        "tracking" | "letter-spacing" | "letterspacing" => Cat::Tracking,
        "leading" | "line-height" | "lineheight" => Cat::Leading,
        "shadow" | "shadows" | "elevation" => Cat::Shadow,
        "blur" => Cat::Blur,
        "breakpoint" | "breakpoints" | "screen" | "screens" => Cat::Breakpoint,
        "container" | "containers" => Cat::Container,
        _ => return None,
    })
}

fn scope_cat(scope: &str) -> Option<Cat> {
    prefix_cat(&scope.to_ascii_lowercase().replace(['_', ' '], "-"))
}

pub fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

struct Token {
    name: String,
    cat: Option<Cat>,
    key: String,
    ty: &'static str,
    /// (mode, css value) for each mode of the collection; aliases become var(...).
    /// The CSS value of each mode, in the order of `resolved` and `alias` (None: a value CSS
    /// cannot hold).
    values: Vec<(String, Option<String>)>,
    /// Same values with aliases resolved (for JSON / v3 literal values).
    resolved: Vec<(String, Value)>,
    alias: Vec<Option<String>>,
}

impl Token {
    fn css_var(&self) -> String {
        match self.cat {
            Some(c) => format!("--{}-{}", c.ns(), self.key),
            None => format!("--{}", self.key),
        }
    }
    fn multi(&self) -> bool {
        self.values.windows(2).any(|w| w[0].1 != w[1].1)
    }
    /// Same value as Tailwind's default theme: nothing to declare.
    fn is_tailwind_default(&self) -> bool {
        !self.multi() && self.alias[0].is_none() && crate::tailwind::is_default(&self.name, &self.resolved[0].1)
    }
}

/// Tailwind namespace of a variable ("color", "spacing", "radius"…), if any.
pub fn category(name: &str, ty: &str, scope: Option<&str>) -> Option<&'static str> {
    categorize(name, ty, scope).0.map(Cat::ns)
}

/// Tailwind namespace and utility key of a variable, as the theme export names it: `space.4`
/// gives ("spacing", "4") → `p-4`, `color.text` ("color", "text") → `text-text`.
pub fn utility(vars: &Vars, name: &str) -> Option<(&'static str, String)> {
    let (cat, key) = categorize(name, vars.type_of(name), vars.scope_of(name).as_deref());
    cat.map(|c| (c.ns(), key))
}

fn categorize(name: &str, ty: &str, scope: Option<&str>) -> (Option<Cat>, String) {
    let segs: Vec<&str> = name.split(['.', '/']).collect();
    let first = segs
        .first()
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let by_prefix = prefix_cat(&first);
    let rest = if by_prefix.is_some() && segs.len() > 1 {
        segs[1..].join("-")
    } else {
        segs.join("-")
    };
    let key = slug(&rest);
    let cat = scope.and_then(scope_cat).or(match (ty, by_prefix) {
        ("color", _) => Some(Cat::Color),
        ("boolean", _) => None,
        ("string", Some(Cat::Font | Cat::Shadow)) => by_prefix,
        ("string", _) => None,
        (_, Some(c)) if c != Cat::Color && c != Cat::Font && c != Cat::Shadow => Some(c),
        _ => None,
    });
    (cat, if key.is_empty() { slug(name) } else { key })
}

/// The CSS value of a variable, or None when it has none — or when it could end its declaration
/// (`;`, braces, a comment, a line break): a variable's text comes from an agent or an imported
/// file, and must not add rules to the stylesheet.
fn format_value(v: &Value, cat: Option<Cat>) -> Option<String> {
    css_value(v, cat).filter(|s| safe_css(s))
}

/// A value that stays one value in a declaration: it cannot end it or open a rule or a comment.
fn safe_css(s: &str) -> bool {
    !s.contains([';', '{', '}', '\n', '\r']) && !s.contains("/*") && !s.contains("*/")
}

fn css_value(v: &Value, cat: Option<Cat>) -> Option<String> {
    Some(match v {
        Value::Number(n) => {
            let x = n.as_f64()?;
            let s = if x.fract() == 0.0 {
                format!("{}", x as i64)
            } else {
                format!("{}", (x * 1000.0).round() / 1000.0)
            };
            match cat {
                Some(Cat::Leading) if x <= 4.0 => s,
                Some(Cat::Leading) => format!("{s}px"),
                Some(c) if c.px() => {
                    if x == 0.0 {
                        "0".into()
                    } else {
                        format!("{s}px")
                    }
                }
                _ => s,
            }
        }
        Value::String(s) => match cat {
            Some(Cat::Color) => {
                let c = parse_color(s).ok()?;
                if c.a < 1.0 {
                    format!("{}{:02x}", c.hex(), (c.a * 255.0).round() as u8)
                } else {
                    c.hex()
                }
            }
            Some(Cat::Shadow) => css_lengths(s),
            Some(Cat::Tracking) if s.ends_with('%') => {
                let pct = s.trim_end_matches('%').parse::<f64>().ok()?;
                format!("{}em", (pct / 100.0 * 1000.0).round() / 1000.0)
            }
            Some(Cat::Font) => match crate::text::system_stack(s) {
                Some(stack) => stack.to_string(),
                None => s
                .split(',')
                .map(|f| {
                    let f = f.trim().trim_matches(['\'', '"']);
                    if f.contains(' ') {
                        format!("\"{f}\"")
                    } else {
                        f.to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join(", "),
            },
            _ => s.clone(),
        },
        Value::Bool(b) => {
            if *b {
                "1".into()
            } else {
                "0".into()
            }
        }
        _ => return None,
    })
}

/// "0 8 24 0 #0000001f" -> "0 8px 24px 0 #0000001f" (CSS needs units on non-zero lengths).
fn css_lengths(s: &str) -> String {
    crate::model::split_top(s, ',')
        .iter()
        .map(|part| {
            crate::model::split_ws(part)
                .into_iter()
                .map(|w| match w.parse::<f64>() {
                    Ok(x) if x != 0.0 => format!("{w}px"),
                    _ => w,
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn collect(p: &Project, vars: &Vars) -> Vec<Token> {
    let mut tokens: Vec<Token> = vec![];
    let mut keys: BTreeMap<String, String> = BTreeMap::new(); // name -> css var (for aliases)
    let mut pending: Vec<(Token, &Collection, &Value)> = vec![];
    for c in &p.variables {
        for (name, def) in &c.vars {
            let ty = vars.type_of(name);
            let scope = vars.scope_of(name);
            let (cat, key) = categorize(name, ty, scope.as_deref());
            let t = Token {
                name: name.clone(),
                cat,
                key,
                ty,
                values: vec![],
                resolved: vec![],
                alias: vec![],
            };
            keys.insert(name.clone(), t.css_var());
            pending.push((t, c, def));
        }
    }
    for (mut t, c, def) in pending {
        for mode in ordered_modes(c) {
            let mut modes = Modes::new();
            modes.insert(c.name.to_ascii_lowercase(), mode.clone());
            let raw = Vars::raw(def, c, mode);
            let resolved = match &raw {
                Value::String(s) if s.contains('$') => vars.subst(s, &modes),
                other => other.clone(),
            };
            let alias = match &raw {
                Value::String(s) if s.starts_with('$') && keys.contains_key(&s[1..]) => {
                    Some(s[1..].to_string())
                }
                _ => None,
            };
            let css = match &alias {
                Some(a) => Some(format!("var({})", keys[a])),
                None => format_value(&resolved, t.cat),
            };
            t.values.push((mode.clone(), css));
            t.resolved.push((mode.clone(), resolved));
            t.alias.push(alias);
        }
        if t.values.iter().any(|(_, css)| css.is_some()) {
            tokens.push(t);
        }
    }
    tokens
}

/// Modes of a collection in export order: a responsive one smallest screen first (its base
/// value, then the media queries that override it), any other as defined.
fn ordered_modes(c: &Collection) -> Vec<&String> {
    let mut modes: Vec<&String> = c.modes.iter().collect();
    if crate::vars::is_responsive(c) {
        modes.sort_by_key(|m| crate::vars::device_rank(m));
    }
    modes
}

/// Screen width where a device mode starts: tablet → "48rem", from `$breakpoint.md`
/// (Tailwind's default in rem, or the maquette's own value). None for mobile, the base.
fn min_width(vars: &Vars, mode: &str) -> Option<String> {
    let name = format!("breakpoint.{}", crate::vars::breakpoint(mode)?);
    let v = vars.resolve(&name, &Modes::new())?;
    match v.as_f64() {
        Some(px) if crate::tailwind::is_default(&name, &v) => Some(format!("{}rem", px / 16.0)),
        _ => format_value(&v, Some(Cat::Breakpoint)),
    }
}

/// Order and media query of a device mode: tablet → (2, "@media (width >= 48rem)").
fn media_query(vars: &Vars, mode: &str) -> Option<(u8, String)> {
    Some((crate::vars::device_rank(mode)?, format!("@media (width >= {})", min_width(vars, mode)?)))
}

/// `@media` blocks overriding `:root` variables, smallest screen first so that each one wins
/// over the ones before, as Tailwind's `md:` / `lg:` variants do.
#[derive(Default)]
struct Media(BTreeMap<u8, (String, String)>);

impl Media {
    fn add(&mut self, (rank, query): (u8, String), name: &str, value: &str) {
        let block = self.0.entry(rank).or_insert((query, String::new()));
        let _ = writeln!(block.1, "    {name}: {value};");
    }
    fn css(&self) -> String {
        self.0
            .values()
            .map(|(query, body)| format!("\n{query} {{\n  :root {{\n{body}  }}\n}}\n"))
            .collect()
    }
}

/// A text style prop: a value, or the CSS variable of a token that changes with the mode
/// (`--text-title`; `--v-text-title` in Tailwind v4).
#[derive(Clone, PartialEq)]
enum Prop {
    Value(String),
    Var(String),
}

impl Prop {
    fn css(&self, v4: bool) -> String {
        match self {
            Prop::Value(v) => v.clone(),
            Prop::Var(name) if v4 => format!("var(--v-{})", &name[2..]),
            Prop::Var(name) => format!("var({name})"),
        }
    }
}

/// Props of a text style keyed by their CSS variable suffix (see TEXT_PROPS).
type Props = BTreeMap<&'static str, Prop>;

/// The text style props the `text-<style>` utility carries: (style key, CSS variable suffix,
/// Tailwind v3 `fontSize` key). The size is the utility's own value.
pub const TEXT_PROPS: [(&str, &str, &str); 4] = [
    ("size", "size", "fontSize"),
    ("lineHeight", "line-height", "lineHeight"),
    ("letterSpacing", "letter-spacing", "letterSpacing"),
    ("weight", "font-weight", "fontWeight"),
];

/// Variables whose value changes with the mode, with their CSS variable: a text style that
/// names one keeps the reference.
type Multi<'a> = BTreeMap<&'a str, String>;

fn multi_vars(tokens: &[Token]) -> Multi<'_> {
    tokens.iter().filter(|t| t.multi()).map(|t| (t.name.as_str(), t.css_var())).collect()
}

/// The variable of `multi` that `raw` is a whole-value reference to (`$font-size.title`).
fn multi_ref<'v>(raw: &'v Value, multi: &Multi) -> Option<&'v str> {
    raw.as_str()?.strip_prefix('$').filter(|n| multi.contains_key(n))
}

struct TextStyle {
    key: String,
    props: Props,
    family: Option<String>,
    /// Device overrides, smallest screen first: (media query, props).
    devices: Vec<((u8, String), Props)>,
}

impl TextStyle {
    /// CSS variable of a prop: `--text-title`, `--text-title--line-height`.
    fn var(&self, sub: &str) -> String {
        match sub {
            "size" => format!("--text-{}", self.key),
            _ => format!("--text-{}--{sub}", self.key),
        }
    }
    /// The prop changes with the screen size or the mode (so it is a CSS variable in v3).
    fn dynamic(&self, sub: &str) -> bool {
        matches!(self.props.get(sub), Some(Prop::Var(_))) || self.overridden(sub)
    }
    fn overridden(&self, sub: &str) -> bool {
        self.devices.iter().any(|(_, d)| d.contains_key(sub))
    }
    /// The device overrides, in their media queries.
    fn add_devices(&self, media: &mut Media, v4: bool) {
        for (query, props) in &self.devices {
            for (_, sub, _) in TEXT_PROPS {
                let Some(prop) = props.get(sub) else { continue };
                let name = self.var(sub);
                // `--text-title: var(--text-title)` would be a cycle: the variable it names
                // already changes with the screen size.
                if v4 || *prop != Prop::Var(name.clone()) {
                    media.add(query.clone(), &name, &prop.css(v4));
                }
            }
        }
    }
}

/// Size, line height, letter spacing and weight of a text style (or of a device override).
/// A whole-value reference to a variable that changes with the mode stays a reference.
fn style_props(style: &Map<String, Value>, vars: &Vars, multi: &Multi) -> Props {
    let mut props = Props::new();
    for (k, sub, _) in TEXT_PROPS {
        let Some(raw) = style.get(k) else { continue };
        if let Some(name) = multi_ref(raw, multi) {
            props.insert(sub, Prop::Var(multi[name].clone()));
            continue;
        }
        let mut v = raw.clone();
        vars.apply(&mut v, &Modes::new());
        let css = match (k, &v) {
            ("size", v) => css_value(v, Some(Cat::Text)),
            ("lineHeight", Value::String(x)) => Some(match x.strip_suffix('%') {
                Some(pct) => format!("{}", pct.parse::<f64>().unwrap_or(100.0) / 100.0),
                None => x.clone(),
            }),
            ("lineHeight", v) => css_value(v, Some(Cat::Leading)),
            ("letterSpacing", Value::String(x)) if x.ends_with("em") => Some(x.clone()),
            ("letterSpacing", v) => css_value(v, Some(Cat::Tracking)),
            (_, v) => Some(crate::model::parse_weight(Some(v)).to_string()),
        };
        // One filter for every branch, the strings written as they are among them.
        if let Some(css) = css.filter(|c| safe_css(c)) {
            props.insert(sub, Prop::Value(css));
        }
    }
    props
}

fn text_styles(p: &Project, vars: &Vars, tokens: &[Token]) -> Vec<TextStyle> {
    let multi = multi_vars(tokens);
    // The devices a style can override, with their media queries.
    let queries: Vec<(&str, (u8, String))> = crate::layout::style_devices().filter_map(|d| Some((d, media_query(vars, d)?))).collect();
    let mut out = vec![];
    for (name, style) in &p.styles.text {
        let Some(o) = style.as_object() else { continue };
        let mut font = o.get("font").cloned().unwrap_or(Value::Null);
        vars.apply(&mut font, &Modes::new());
        let devices = queries
            .iter()
            .filter_map(|(d, query)| Some((query.clone(), style_props(o.get(*d)?.as_object()?, vars, &multi))))
            .filter(|(_, props)| !props.is_empty())
            .collect();
        out.push(TextStyle {
            key: slug(name),
            props: style_props(o, vars, &multi),
            family: font.as_str().map(str::to_string),
            devices,
        });
    }
    out
}

fn mode_selector(c: &Collection, mode: &str) -> String {
    let m = slug(mode);
    format!(".{m}, [data-{}=\"{m}\"]", slug(&c.name))
}

fn header(p: &Project, what: &str) -> String {
    format!(
        "/* {what} — generated by Botgma from project \"{}\". Edit the variables in Botgma, not this file. */\n",
        comment_text(&p.name)
    )
}

/// `s` made safe inside a code comment of any kind (CSS and JS `/* */`, JS `//`, HTML `<!-- -->`):
/// one line, no `*/` and no `--`. Names and notes come from agents and imported files; in a
/// generated file they could otherwise close the comment and run as code.
pub(crate) fn comment_text(s: &str) -> String {
    let mut out = s.split_whitespace().collect::<Vec<_>>().join(" ").replace("*/", "* /");
    while out.contains("--") {
        out = out.replace("--", "- -");
    }
    out
}

/// File names and contents of a tokens export, main file first: `tailwind` (v4, also
/// `tailwind-v4`, `tw`), `tailwind-v3` (`tw3`: the config, plus the CSS variables it points
/// to), `css` or `json` (W3C design tokens, also `dtcg`).
pub fn files(p: &Project, format: &str) -> Result<Vec<(&'static str, String)>, String> {
    Ok(match format {
        "tailwind" | "tailwind-v4" | "tw" => vec![("theme.css", tailwind_v4(p))],
        "tailwind-v3" | "tw3" => {
            vec![
                ("tailwind.config.js", tailwind_v3(p)),
                ("tokens.css", css(p)),
            ]
        }
        "css" => vec![("tokens.css", css(p))],
        "json" | "dtcg" => vec![("tokens.json", dtcg_json(p))],
        other => return Err(format!("unknown format '{other}' (tailwind, tailwind-v3, css, json)")),
    })
}

fn tailwind_v4(p: &Project) -> String {
    let vars = Vars::new(&p.variables);
    let tokens = collect(p, &vars);
    let styles = text_styles(p, &vars, &tokens);
    let mut s = header(p, "Tailwind CSS v4 theme");
    s += "@import \"tailwindcss\";\n";
    let has_dark = p
        .variables
        .iter()
        .any(|c| c.modes.len() > 1 && c.modes.iter().any(|m| m.eq_ignore_ascii_case("dark")));
    if has_dark {
        s += "@custom-variant dark (&:where(.dark, .dark *, [data-theme=\"dark\"], [data-theme=\"dark\"] *));\n";
    }
    // Variables first in each media query, then the text styles' overrides.
    let mut media = Media::default();
    let blocks = mode_blocks(p, &vars, &tokens, true, &mut media);
    s += "\n@theme {\n";
    // Values equal to Tailwind's defaults are left out: the theme lists only the changes.
    for t in tokens.iter().filter(|t| t.cat.is_some() && !t.multi() && !t.is_tailwind_default()) {
        if let Some(v) = &t.values[0].1 {
            let _ = writeln!(s, "  {}: {v};", t.css_var());
        }
    }
    let mut families: BTreeMap<String, String> = BTreeMap::new();
    // Props that point to a mode-dependent variable go to `@theme inline` (the utility then
    // reads the variable itself), unless a device override changes them on :root.
    let mut inline: Vec<String> = vec![];
    for st in &styles {
        for (_, sub, _) in TEXT_PROPS {
            let Some(prop) = st.props.get(sub) else { continue };
            let line = format!("  {}: {};", st.var(sub), prop.css(true));
            match prop {
                Prop::Var(_) if !st.overridden(sub) => inline.push(line),
                _ => s += &(line + "\n"),
            }
        }
        st.add_devices(&mut media, true);
        if let Some(f) = &st.family {
            families.insert(slug(f), f.clone());
        }
    }
    for (k, f) in &families {
        let fam = format_value(&json!(f), Some(Cat::Font)).unwrap_or_default();
        if !tokens.iter().any(|t| {
            t.cat == Some(Cat::Font) && (&t.key == k || t.values.iter().any(|(_, v)| v.as_ref() == Some(&fam)))
        }) {
            let _ = writeln!(
                s,
                "  --font-{k}: {};",
                format_value(&json!(f), Some(Cat::Font)).unwrap_or_default()
            );
        }
    }
    s += "}\n";

    let mut lines: Vec<String> = tokens
        .iter()
        .filter(|t| t.multi() && t.cat.is_some())
        .map(|t| format!("  {}: var(--v-{});", t.css_var(), &t.css_var()[2..]))
        .collect();
    for line in inline {
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    if !lines.is_empty() {
        s += "\n/* Variables that change with the mode (light/dark, screen size...) */\n@theme inline {\n";
        for line in lines {
            s += &(line + "\n");
        }
        s += "}\n";
    }
    s += &blocks;
    s += &media.css();
    s
}

/// :root + one block per extra theme mode; the device modes go to `media`. In v4,
/// single-mode themed tokens already live in @theme, so only multi-mode and uncategorised ones
/// are needed here.
fn mode_blocks(p: &Project, vars: &Vars, tokens: &[Token], v4: bool, media: &mut Media) -> String {
    let mut s = String::new();
    let mut root = String::new();
    let mut per_mode: BTreeMap<String, String> = BTreeMap::new();
    for c in &p.variables {
        // A responsive collection's modes go to media queries.
        let queries: BTreeMap<&str, (u8, String)> = if crate::vars::is_responsive(c) {
            c.modes.iter().filter_map(|m| Some((m.as_str(), media_query(vars, m)?))).collect()
        } else {
            BTreeMap::new()
        };
        for t in tokens
            .iter()
            .filter(|t| c.vars.contains_key(&t.name) && t.ty != "boolean")
        {
            let name = if v4 && t.multi() {
                format!("--v-{}", &t.css_var()[2..])
            } else {
                t.css_var()
            };
            if v4 && t.cat.is_some() && !t.multi() {
                continue;
            }
            if let Some(v) = &t.values[0].1 {
                let _ = writeln!(root, "  {name}: {v};");
            }
            if t.multi() {
                for (mode, v) in t.values.iter().skip(1).filter_map(|(mode, v)| Some((mode, v.as_ref()?))) {
                    if crate::vars::is_responsive(c) {
                        if let Some(query) = queries.get(mode.as_str()) {
                            media.add(query.clone(), &name, v);
                        }
                        continue;
                    }
                    let sel = mode_selector(c, mode);
                    let _ = writeln!(per_mode.entry(sel).or_default(), "  {name}: {v};");
                }
            }
        }
    }
    if !root.is_empty() {
        let _ = write!(s, "\n:root {{\n{root}}}\n");
    }
    for (sel, body) in per_mode {
        let _ = write!(s, "\n{sel} {{\n{body}}}\n");
    }
    s
}

fn css(p: &Project) -> String {
    let vars = Vars::new(&p.variables);
    let tokens = collect(p, &vars);
    let mut s = header(p, "CSS variables");
    let mut media = Media::default();
    s += &mode_blocks(p, &vars, &tokens, false, &mut media);
    let styles = text_styles(p, &vars, &tokens);
    if !styles.is_empty() {
        s += "\n/* Text styles */\n:root {\n";
        for st in &styles {
            let mut ordered: Vec<(&&str, &Prop)> = st.props.iter().collect();
            ordered.sort_by_key(|(k, _)| **k != "size");
            for (sub, prop) in ordered {
                let name = st.var(sub);
                // A style named like the variable it uses (`title` and `$font-size.title`,
                // both `--text-title`): the variable already declares it.
                if *prop != Prop::Var(name.clone()) {
                    let _ = writeln!(s, "  {name}: {};", prop.css(false));
                }
            }
            if let Some(f) = &st.family {
                let _ = writeln!(
                    s,
                    "  --text-{}--font-family: {};",
                    st.key,
                    format_value(&json!(f), Some(Cat::Font)).unwrap_or_default()
                );
            }
            st.add_devices(&mut media, false);
        }
        s += "}\n";
    }
    s += &media.css();
    s
}

fn tailwind_v3(p: &Project) -> String {
    let vars = Vars::new(&p.variables);
    let tokens = collect(p, &vars);
    let styles = text_styles(p, &vars, &tokens);
    let mut groups: BTreeMap<&'static str, Map<String, Value>> = BTreeMap::new();
    for t in tokens.iter().filter(|t| t.cat.is_some()) {
        let cat = t.cat.unwrap();
        // Mode-dependent values point to the CSS variables of tokens.css.
        let v = if t.multi() || t.alias[0].is_some() {
            format!("var({})", t.css_var())
        } else {
            // One value for every mode, and a token has at least one.
            let Some(v) = t.values[0].1.clone() else { continue };
            v
        };
        let v = if cat == Cat::Font {
            Value::Array(
                v.split(", ")
                    .map(|x| Value::String(x.trim_matches('"').to_string()))
                    .collect(),
            )
        } else {
            Value::String(v)
        };
        groups
            .entry(cat.v3_key())
            .or_default()
            .insert(t.key.clone(), v);
    }
    // Props that change with the screen size or the mode point to the CSS variables of
    // tokens.css, which holds the media queries.
    let v3_prop = |st: &TextStyle, sub: &str| -> Option<Value> {
        if st.dynamic(sub) {
            return Some(Value::String(format!("var({})", st.var(sub))));
        }
        st.props.get(sub).map(|p| Value::String(p.css(false)))
    };
    for st in &styles {
        if let Some(size) = v3_prop(st, "size") {
            let mut extra = Map::new();
            for (_, sub, js) in &TEXT_PROPS[1..] {
                if let Some(v) = v3_prop(st, sub) {
                    extra.insert((*js).into(), v);
                }
            }
            groups
                .entry("fontSize")
                .or_default()
                .insert(st.key.clone(), json!([size, extra]));
        }
        if let Some(f) = &st.family {
            groups
                .entry("fontFamily")
                .or_default()
                .entry(slug(f))
                .or_insert(json!([f, "sans-serif"]));
        }
    }
    let extend = serde_json::to_string_pretty(&groups).unwrap_or_default();
    let has_modes = tokens.iter().any(|t| t.multi())
        || styles.iter().any(|st| TEXT_PROPS.iter().any(|(_, sub, _)| st.dynamic(sub)));
    let mut s = String::from("/** Tailwind CSS v3 config — generated by Botgma");
    let _ = write!(s, " from project \"{}\".", comment_text(&p.name));
    if has_modes {
        s += " Tokens that change with the mode or the screen size use CSS variables: import tokens.css (export format \"css\") in your global stylesheet.";
    }
    s += " */\n/** @type {import('tailwindcss').Config} */\nmodule.exports = {\n";
    if p.variables
        .iter()
        .any(|c| c.modes.iter().any(|m| m.eq_ignore_ascii_case("dark")))
    {
        s += "  darkMode: 'class',\n";
    }
    s += "  theme: {\n    extend: ";
    s += &extend.replace('\n', "\n    ");
    s += ",\n  },\n};\n";
    s
}

/// W3C Design Tokens (DTCG) JSON. Modes go in $extensions.modes, aliases use {name}; the
/// device modes and text style overrides also give their `breakpoints` (min widths).
fn dtcg_json(p: &Project) -> String {
    let vars = Vars::new(&p.variables);
    let tokens = collect(p, &vars);
    /// Min width of each device mode.
    fn breakpoints<'m>(vars: &Vars, modes: impl IntoIterator<Item = &'m str>) -> Map<String, Value> {
        modes
            .into_iter()
            .filter_map(|m| Some((m.to_string(), Value::String(min_width(vars, m)?))))
            .collect()
    }
    let mut root = Map::new();
    fn insert(root: &mut Map<String, Value>, path: &[&str], leaf: Value) {
        if path.len() == 1 {
            root.insert(path[0].to_string(), leaf);
            return;
        }
        let entry = root
            .entry(path[0].to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        if let Value::Object(m) = entry {
            insert(m, &path[1..], leaf);
        }
    }
    for t in &tokens {
        let ty = match (t.cat, t.ty) {
            (Some(Cat::Color), _) => "color",
            (Some(Cat::Font), _) => "fontFamily",
            (Some(Cat::Weight), _) => "fontWeight",
            (Some(Cat::Shadow), _) => "shadow",
            (Some(Cat::Leading), _) => "number",
            (Some(_), "number") => "dimension",
            (_, "boolean") => "boolean",
            (_, "number") => "number",
            _ => "string",
        };
        let val = |i: usize| -> Value {
            match &t.alias[i] {
                Some(a) => Value::String(format!("{{{a}}}")),
                None => match (&t.resolved[i].1, ty) {
                    (Value::Number(n), "dimension") => Value::String(format!("{}px", n)),
                    (Value::String(s), "color") => Value::String(
                        format_value(&json!(s), Some(Cat::Color)).unwrap_or(s.clone()),
                    ),
                    (v, _) => v.clone(),
                },
            }
        };
        let mut leaf = Map::new();
        leaf.insert("$type".into(), ty.into());
        leaf.insert("$value".into(), val(0));
        if t.resolved.len() > 1 {
            let modes: Map<String, Value> = t
                .resolved
                .iter()
                .enumerate()
                .map(|(i, (m, _))| (m.clone(), val(i)))
                .collect();
            let mut ext = json!({"modes": modes});
            if p.variables.iter().any(|c| c.vars.contains_key(&t.name) && crate::vars::is_responsive(c)) {
                ext["breakpoints"] = Value::Object(breakpoints(&vars, t.resolved.iter().map(|(m, _)| m.as_str())));
            }
            leaf.insert("$extensions".into(), ext);
        }
        let path: Vec<&str> = t.name.split(['.', '/']).collect();
        insert(&mut root, &path, Value::Object(leaf));
    }
    let multi = multi_vars(&tokens);
    // A whole-value reference to a variable that changes with the mode stays an alias.
    let typography = |style: &Map<String, Value>| -> Map<String, Value> {
        let mut v = Map::new();
        for (k, out) in [
            ("font", "fontFamily"),
            ("size", "fontSize"),
            ("weight", "fontWeight"),
            ("lineHeight", "lineHeight"),
            ("letterSpacing", "letterSpacing"),
        ] {
            let Some(raw) = style.get(k) else { continue };
            if let Some(name) = multi_ref(raw, &multi) {
                v.insert(out.into(), Value::String(format!("{{{name}}}")));
                continue;
            }
            let mut x = raw.clone();
            vars.apply(&mut x, &Modes::new());
            let x = match (k, x) {
                ("size" | "letterSpacing", Value::Number(n)) => Value::String(format!("{n}px")),
                (_, x) => x,
            };
            v.insert(out.into(), x);
        }
        v
    };
    for (name, style) in &p.styles.text {
        let Some(o) = style.as_object() else { continue };
        let mut leaf = json!({"$type": "typography", "$value": typography(&crate::layout::text_style_for(o, None))});
        let devices: Vec<&str> = crate::layout::style_devices().filter(|d| o.get(*d).is_some_and(Value::is_object)).collect();
        if !devices.is_empty() {
            let modes: Map<String, Value> = devices
                .iter()
                .map(|d| (d.to_string(), Value::Object(typography(&crate::layout::text_style_for(o, Some(d))))))
                .collect();
            leaf["$extensions"] = json!({"modes": modes, "breakpoints": breakpoints(&vars, devices.iter().copied())});
        }
        let path: Vec<String> = std::iter::once("typography".to_string())
            .chain(name.split(['.', '/']).map(str::to_string))
            .collect();
        let refs: Vec<&str> = path.iter().map(String::as_str).collect();
        insert(&mut root, &refs, leaf);
    }
    serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Collection;

    fn project() -> Project {
        let mut p = Project::new("t", "Test");
        p.variables = vec![
            Collection {
                name: "Primitives".into(),
                modes: vec!["default".into()],
                vars: serde_json::from_value(json!({
                    "gray.50": "#f9fafb", "gray.900": "#111827", "space.4": 16, "radius.md": 8,
                    "font.sans": "Inter", "shadow.card": "0 4px 12px rgba(0,0,0,.1)"
                }))
                .unwrap(),
            },
            Collection {
                name: "Theme".into(),
                modes: vec!["light".into(), "dark".into()],
                vars: serde_json::from_value(json!({
                    "color.bg": {"light": "$gray.50", "dark": "$gray.900"},
                    "color.primary": "#4f46e5"
                }))
                .unwrap(),
            },
        ];
        p.styles.text.insert(
            "h1".into(),
            json!({"font": "Inter", "size": 32, "weight": 700, "lineHeight": 1.2}),
        );
        p
    }

    #[test]
    fn v4_theme() {
        let s = tailwind_v4(&project());
        assert!(s.contains("--color-gray-50: #f9fafb;"), "{s}");
        // space.4 = 16 is Tailwind's default (left out); radius.md = 8 changes it (6px).
        assert!(!s.contains("--spacing-4:"), "{s}");
        assert!(s.contains("--radius-md: 8px;"));
        assert!(s.contains("--font-sans: Inter;"));
        assert!(s.contains("--text-h1: 32px;"));
        assert!(s.contains("--text-h1--line-height: 1.2;"));
        assert!(s.contains("--color-bg: var(--v-color-bg);"));
        assert!(s.contains("--v-color-bg: var(--color-gray-50);"));
        assert!(
            s.contains(".dark, [data-theme=\"dark\"]")
                || s.contains(".dark, [data-theme=\"dark\"] {")
        );
        assert!(s.contains("--v-color-bg: var(--color-gray-900);"));
        assert!(s.contains("@custom-variant dark"));
        assert!(
            s.contains("--shadow-card: 0 4px 12px rgba(0,0,0,.1);"),
            "{s}"
        );
    }

    #[test]
    fn v3_and_json() {
        let p = project();
        let v3 = tailwind_v3(&p);
        assert!(v3.contains("\"bg\": \"var(--color-bg)\""), "{v3}");
        assert!(v3.contains("darkMode: 'class'"));
        let j: Value = serde_json::from_str(&dtcg_json(&p)).unwrap();
        assert_eq!(j["color"]["bg"]["$value"], "{gray.50}");
        assert_eq!(
            j["color"]["bg"]["$extensions"]["modes"]["dark"],
            "{gray.900}"
        );
        assert_eq!(j["space"]["4"]["$value"], "16px");
    }

    #[test]
    fn a_mode_without_a_css_value_never_takes_another_modes_value() {
        // Light's value cannot be written in CSS (it would end the declaration); dark's can.
        let mut p = project();
        p.variables[1].vars.insert("color.accent".into(), json!({"type": "color", "values": {"light": "red;}", "dark": "#00ff00"}}));
        let v3 = tailwind_v3(&p);
        assert!(v3.contains("\"accent\": \"var(--color-accent)\""), "a value per mode, not dark's everywhere: {v3}");
        let css = css(&p);
        let root = css.split(":root {").nth(1).unwrap().split('}').next().unwrap();
        assert!(!root.contains("--color-accent"), "light has no value: {css}");
        assert!(css.contains("--color-accent: #00ff00;"), "{css}");
        let j: Value = serde_json::from_str(&dtcg_json(&p)).unwrap();
        assert_eq!(j["color"]["accent"]["$extensions"]["modes"]["dark"], "#00ff00");
    }

    #[test]
    fn names_and_values_cannot_add_code() {
        let mut p = project();
        p.name = "x */ require('child_process').execSync('id'); /*".into();
        p.variables[0].vars.insert("radius.card".into(), json!("1px;} body{background:red} :root{--a:1"));
        p.variables[0].vars.insert("shadow.evil".into(), json!("0 1 2 red /* x */"));
        p.styles.text.insert("evil".into(), json!({"size": 16, "lineHeight": "1;} body{background:red} :root{--x:1", "letterSpacing": "0;}body{background:red}em"}));
        for format in ["tailwind", "tailwind-v3", "css"] {
            for (_, text) in files(&p, format).unwrap() {
                // The project name stays inside the first comment (closed once, at the end of its
                // line), and no value opens a rule.
                let first = text.lines().next().unwrap_or("");
                assert!(first.ends_with("*/") && first.matches("*/").count() == 1, "{text}");
                assert!(!text.contains("background:red") && !text.contains("/* x */"), "{text}");
            }
        }
    }

    #[test]
    fn export_by_format() {
        let p = project();
        for (format, file) in [("tailwind", "theme.css"), ("tailwind-v3", "tailwind.config.js"), ("css", "tokens.css"), ("json", "tokens.json")] {
            assert_eq!(files(&p, format).unwrap()[0].0, file);
        }
        assert_eq!(files(&p, "css").unwrap()[0].1, css(&p));
        let v3: Vec<&str> = files(&p, "tailwind-v3").unwrap().into_iter().map(|f| f.0).collect();
        assert_eq!(v3, ["tailwind.config.js", "tokens.css"]);
        assert_eq!(files(&p, "json").unwrap().len(), 1);
        assert!(files(&p, "scss").unwrap_err().contains("unknown format 'scss'"));
    }

    /// A type scale and a section spacing that change with the screen size: a device-mode
    /// collection, a text style that uses it and one with per-device overrides.
    fn responsive(modes: [&str; 3]) -> Project {
        let mut p = Project::new("t", "Test");
        p.variables = vec![Collection {
            name: "Responsive".into(),
            modes: modes.iter().map(|m| m.to_string()).collect(),
            vars: serde_json::from_value(json!({
                "font-size.title": {"mobile": 28, "tablet": 36, "desktop": 48},
                "space.section": {"mobile": 24, "tablet": 48, "desktop": 64}
            }))
            .unwrap(),
        }];
        p.styles.text.insert("title".into(), json!({"size": "$font-size.title", "weight": 700, "lineHeight": 1.2}));
        p.styles.text.insert(
            "lead".into(),
            json!({"size": 18, "lineHeight": 1.5, "tablet": {"size": 20}, "desktop": {"size": 22, "lineHeight": 1.4}}),
        );
        p
    }

    /// Tailwind v4's `md` and `lg` breakpoints are 48rem and 64rem, and its variants are
    /// mobile first `@media (width >= …)` queries: https://tailwindcss.com/docs/responsive-design
    const MEDIA: &str = "
@media (width >= 48rem) {
  :root {
    VAR-title: 36px;
    VAR-section: 48px;
    --text-lead: 20px;
  }
}

@media (width >= 64rem) {
  :root {
    VAR-title: 48px;
    VAR-section: 64px;
    --text-lead: 22px;
    --text-lead--line-height: 1.4;
  }
}
";

    #[test]
    fn v4_responsive_tokens_and_text_styles() {
        let s = tailwind_v4(&responsive(["mobile", "tablet", "desktop"]));
        let body = s.split_once("@import \"tailwindcss\";\n").unwrap().1;
        let expected = "
@theme {
  --text-lead: 18px;
  --text-lead--line-height: 1.5;
  --text-title--line-height: 1.2;
  --text-title--font-weight: 700;
}

/* Variables that change with the mode (light/dark, screen size...) */
@theme inline {
  --text-title: var(--v-text-title);
  --spacing-section: var(--v-spacing-section);
}

:root {
  --v-text-title: 28px;
  --v-spacing-section: 24px;
}
"
        .to_string()
            + &MEDIA.replace("VAR-title", "--v-text-title").replace("VAR-section", "--v-spacing-section");
        assert_eq!(body, expected);
    }

    #[test]
    fn css_responsive_tokens_and_text_styles() {
        let s = css(&responsive(["mobile", "tablet", "desktop"]));
        let body = s.split_once("*/\n").unwrap().1;
        // `title` and `$font-size.title` are both --text-title: the variable declares it.
        let expected = "
:root {
  --text-title: 28px;
  --spacing-section: 24px;
}

/* Text styles */
:root {
  --text-lead: 18px;
  --text-lead--line-height: 1.5;
  --text-title--font-weight: 700;
  --text-title--line-height: 1.2;
}
"
        .to_string()
            + &MEDIA.replace("VAR-title", "--text-title").replace("VAR-section", "--spacing-section");
        assert_eq!(body, expected);
    }

    #[test]
    fn v3_responsive_values_point_to_tokens_css() {
        let s = tailwind_v3(&responsive(["mobile", "tablet", "desktop"]));
        assert!(s.contains("import tokens.css"), "{s}");
        let extend = s.split_once("extend: ").unwrap().1.rsplit_once(",\n  },").unwrap().0;
        let extend: Value = serde_json::from_str(extend).unwrap();
        assert_eq!(extend["spacing"]["section"], "var(--spacing-section)");
        assert_eq!(extend["fontSize"]["title"], json!(["var(--text-title)", {"lineHeight": "1.2", "fontWeight": "700"}]));
        assert_eq!(extend["fontSize"]["lead"], json!(["var(--text-lead)", {"lineHeight": "var(--text-lead--line-height)"}]));
    }

    #[test]
    fn device_modes_sorted_and_redefined_breakpoints() {
        // Modes listed largest first still give the mobile value as the base.
        let mut p = responsive(["desktop", "tablet", "mobile"]);
        p.variables.push(Collection {
            name: "Primitives".into(),
            modes: vec!["default".into()],
            vars: serde_json::from_value(json!({"breakpoint.md": 800, "breakpoint.lg": 1024})).unwrap(),
        });
        let s = css(&p);
        assert!(s.contains(":root {\n  --text-title: 28px;\n  --spacing-section: 24px;\n"), "{s}");
        // md redefined (800px); lg is Tailwind's default (1024px = 64rem).
        let md = s.find("@media (width >= 800px) {\n  :root {\n    --text-title: 36px;").expect(&s);
        let lg = s.find("@media (width >= 64rem) {\n  :root {\n    --text-title: 48px;").expect(&s);
        assert!(md < lg);
    }

    #[test]
    fn json_responsive_breakpoints_and_text_style_devices() {
        let j: Value = serde_json::from_str(&dtcg_json(&responsive(["mobile", "tablet", "desktop"]))).unwrap();
        let title = &j["font-size"]["title"];
        assert_eq!(title["$value"], "28px");
        assert_eq!(title["$extensions"]["modes"]["desktop"], "48px");
        assert_eq!(title["$extensions"]["breakpoints"], json!({"tablet": "48rem", "desktop": "64rem"}));
        assert_eq!(j["typography"]["title"]["$value"]["fontSize"], "{font-size.title}");
        let lead = &j["typography"]["lead"];
        assert_eq!(lead["$value"], json!({"fontSize": "18px", "lineHeight": 1.5}));
        assert_eq!(lead["$extensions"]["modes"]["tablet"], json!({"fontSize": "20px", "lineHeight": 1.5}));
        assert_eq!(lead["$extensions"]["modes"]["desktop"], json!({"fontSize": "22px", "lineHeight": 1.4}));
        assert_eq!(lead["$extensions"]["breakpoints"], json!({"tablet": "48rem", "desktop": "64rem"}));
    }
}
