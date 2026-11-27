//! Export variables and text styles as Tailwind CSS v4 (@theme), Tailwind v3
//! (tailwind.config.js + CSS variables), plain CSS variables, or W3C design tokens JSON.
//! Tailwind namespaces: https://tailwindcss.com/docs/theme#theme-variable-namespaces

use crate::model::{Tokens, parse_color};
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
    values: Vec<(String, String)>,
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

fn format_value(v: &Value, cat: Option<Cat>) -> Option<String> {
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
                let c = parse_color(s, &Tokens::default()).ok()?;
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
            Some(Cat::Font) if crate::text::system_stack(s).is_some() => crate::text::system_stack(s).unwrap().to_string(),
            Some(Cat::Font) => s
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

fn collect(p: &Project) -> Vec<Token> {
    let vars = Vars::new(&p.variables);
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
        for mode in &c.modes {
            let mut modes = Modes::new();
            modes.insert(c.name.to_ascii_lowercase(), mode.clone());
            let raw = Vars::raw(def, c, mode);
            let resolved = match &raw {
                Value::String(s) if s.contains('$') => vars.subst(s, &modes, 0),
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
            if let Some(css) = css {
                t.values.push((mode.clone(), css));
            }
            t.resolved.push((mode.clone(), resolved));
            t.alias.push(alias);
        }
        if !t.values.is_empty() {
            tokens.push(t);
        }
    }
    tokens
}

/// Text styles: (key, size, line-height, letter-spacing, weight, family).
fn text_styles(p: &Project) -> Vec<(String, BTreeMap<&'static str, String>, Option<String>)> {
    let vars = Vars::new(&p.variables);
    let mut out = vec![];
    for (name, style) in &p.styles.text {
        let mut s = style.clone();
        vars.apply(&mut s, &Modes::new());
        let mut props = BTreeMap::new();
        if let Some(v) = s.get("size").and_then(|v| format_value(v, Some(Cat::Text))) {
            props.insert("size", v);
        }
        match s.get("lineHeight") {
            Some(Value::String(x)) => {
                props.insert(
                    "line-height",
                    if x.ends_with('%') {
                        format!(
                            "{}",
                            x.trim_end_matches('%').parse::<f64>().unwrap_or(100.0) / 100.0
                        )
                    } else {
                        x.clone()
                    },
                );
            }
            Some(v) => {
                if let Some(x) = format_value(v, Some(Cat::Leading)) {
                    props.insert("line-height", x);
                }
            }
            None => {}
        }
        if let Some(v) = s.get("letterSpacing").and_then(|v| match v {
            Value::String(x) if x.ends_with("em") => Some(x.clone()),
            other => format_value(other, Some(Cat::Tracking)),
        }) {
            props.insert("letter-spacing", v);
        }
        if let Some(w) = s.get("weight") {
            props.insert(
                "font-weight",
                crate::model::parse_weight(Some(w)).to_string(),
            );
        }
        let family = s.get("font").and_then(Value::as_str).map(str::to_string);
        out.push((slug(name), props, family));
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
        p.name
    )
}

/// File name and content of a tokens export: `tailwind` (v4, also `tailwind-v4`, `tw`),
/// `tailwind-v3` (`tw3`), `css` or `json` (W3C design tokens, also `dtcg`).
pub fn export(p: &Project, format: &str) -> Result<(&'static str, String), String> {
    Ok(match format {
        "tailwind" | "tailwind-v4" | "tw" => ("theme.css", tailwind_v4(p)),
        "tailwind-v3" | "tw3" => ("tailwind.config.js", tailwind_v3(p)),
        "css" => ("tokens.css", css(p)),
        "json" | "dtcg" => ("tokens.json", dtcg_json(p)),
        other => return Err(format!("unknown format '{other}' (tailwind, tailwind-v3, css, json)")),
    })
}

/// Files of a tokens export: the file of [`export`], plus, for Tailwind v3, the CSS variables its
/// config points to.
pub fn files(p: &Project, format: &str) -> Result<Vec<(&'static str, String)>, String> {
    let file = export(p, format)?;
    let v3 = file.0 == "tailwind.config.js";
    let mut out = vec![file];
    if v3 {
        out.push(("tokens.css", css(p)));
    }
    Ok(out)
}

pub fn tailwind_v4(p: &Project) -> String {
    let tokens = collect(p);
    let styles = text_styles(p);
    let mut s = header(p, "Tailwind CSS v4 theme");
    s += "@import \"tailwindcss\";\n";
    let has_dark = p
        .variables
        .iter()
        .any(|c| c.modes.len() > 1 && c.modes.iter().any(|m| m.eq_ignore_ascii_case("dark")));
    if has_dark {
        s += "@custom-variant dark (&:where(.dark, .dark *, [data-theme=\"dark\"], [data-theme=\"dark\"] *));\n";
    }
    s += "\n@theme {\n";
    // Values equal to Tailwind's defaults are left out: the theme lists only the changes.
    for t in tokens.iter().filter(|t| t.cat.is_some() && !t.multi() && !t.is_tailwind_default()) {
        let _ = writeln!(s, "  {}: {};", t.css_var(), t.values[0].1);
    }
    let mut families: BTreeMap<String, String> = BTreeMap::new();
    for (key, props, family) in &styles {
        if let Some(size) = props.get("size") {
            let _ = writeln!(s, "  --text-{key}: {size};");
        }
        for sub in ["line-height", "letter-spacing", "font-weight"] {
            if let Some(v) = props.get(sub) {
                let _ = writeln!(s, "  --text-{key}--{sub}: {v};");
            }
        }
        if let Some(f) = family {
            families.insert(slug(f), f.clone());
        }
    }
    for (k, f) in &families {
        let fam = format_value(&json!(f), Some(Cat::Font)).unwrap_or_default();
        if !tokens.iter().any(|t| {
            t.cat == Some(Cat::Font) && (&t.key == k || t.values.iter().any(|(_, v)| *v == fam))
        }) {
            let _ = writeln!(
                s,
                "  --font-{k}: {};",
                format_value(&json!(f), Some(Cat::Font)).unwrap_or_default()
            );
        }
    }
    s += "}\n";

    let multi: Vec<&Token> = tokens.iter().filter(|t| t.multi()).collect();
    if !multi.is_empty() {
        s +=
            "\n/* Variables that change with the mode (light/dark, brand...) */\n@theme inline {\n";
        for t in multi.iter().filter(|t| t.cat.is_some()) {
            let _ = writeln!(s, "  {}: var(--v-{});", t.css_var(), &t.css_var()[2..]);
        }
        s += "}\n";
    }
    s += &mode_blocks(p, &tokens, true);
    s
}

/// :root + one block per extra mode. `only_dynamic`: in v4, single-mode themed tokens already
/// live in @theme, so only multi-mode and uncategorised ones are needed here.
fn mode_blocks(p: &Project, tokens: &[Token], v4: bool) -> String {
    let mut s = String::new();
    let mut root = String::new();
    let mut per_mode: BTreeMap<String, String> = BTreeMap::new();
    for c in &p.variables {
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
            let _ = writeln!(root, "  {name}: {};", t.values[0].1);
            if t.multi() {
                for (mode, v) in t.values.iter().skip(1) {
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

pub fn css(p: &Project) -> String {
    let tokens = collect(p);
    let mut s = header(p, "CSS variables");
    s += &mode_blocks(p, &tokens, false);
    let styles = text_styles(p);
    if !styles.is_empty() {
        s += "\n/* Text styles */\n:root {\n";
        for (key, props, family) in &styles {
            let mut ordered: Vec<(&&str, &String)> = props.iter().collect();
            ordered.sort_by_key(|(k, _)| **k != "size");
            for (sub, v) in ordered {
                let name = if *sub == "size" {
                    format!("--text-{key}")
                } else {
                    format!("--text-{key}--{sub}")
                };
                let _ = writeln!(s, "  {name}: {v};");
            }
            if let Some(f) = family {
                let _ = writeln!(
                    s,
                    "  --text-{key}--font-family: {};",
                    format_value(&json!(f), Some(Cat::Font)).unwrap_or_default()
                );
            }
        }
        s += "}\n";
    }
    s
}

pub fn tailwind_v3(p: &Project) -> String {
    let tokens = collect(p);
    let styles = text_styles(p);
    let mut groups: BTreeMap<&'static str, Map<String, Value>> = BTreeMap::new();
    for t in tokens.iter().filter(|t| t.cat.is_some()) {
        let cat = t.cat.unwrap();
        // Mode-dependent values point to the CSS variables of tokens.css.
        let v = if t.multi() || t.alias[0].is_some() {
            format!("var({})", t.css_var())
        } else {
            t.values[0].1.clone()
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
    for (key, props, family) in &styles {
        if let Some(size) = props.get("size") {
            let mut extra = Map::new();
            for (sub, js) in [
                ("line-height", "lineHeight"),
                ("letter-spacing", "letterSpacing"),
                ("font-weight", "fontWeight"),
            ] {
                if let Some(v) = props.get(sub) {
                    extra.insert(js.into(), Value::String(v.clone()));
                }
            }
            groups
                .entry("fontSize")
                .or_default()
                .insert(key.clone(), json!([size, extra]));
        }
        if let Some(f) = family {
            groups
                .entry("fontFamily")
                .or_default()
                .entry(slug(f))
                .or_insert(json!([f, "sans-serif"]));
        }
    }
    let extend = serde_json::to_string_pretty(&groups).unwrap_or_default();
    let has_modes = tokens.iter().any(|t| t.multi());
    let mut s = String::from("/** Tailwind CSS v3 config — generated by Botgma");
    let _ = write!(s, " from project \"{}\".", p.name);
    if has_modes {
        s += " Mode-dependent tokens use CSS variables: import tokens.css (export format \"css\") in your global stylesheet.";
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

/// W3C Design Tokens (DTCG) JSON. Modes go in $extensions.modes, aliases use {name}.
pub fn dtcg_json(p: &Project) -> String {
    let tokens = collect(p);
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
            leaf.insert("$extensions".into(), json!({"modes": modes}));
        }
        let path: Vec<&str> = t.name.split(['.', '/']).collect();
        insert(&mut root, &path, Value::Object(leaf));
    }
    let vars = Vars::new(&p.variables);
    for (name, style) in &p.styles.text {
        let mut s = style.clone();
        vars.apply(&mut s, &Modes::new());
        let mut v = Map::new();
        for (k, out) in [
            ("font", "fontFamily"),
            ("size", "fontSize"),
            ("weight", "fontWeight"),
            ("lineHeight", "lineHeight"),
            ("letterSpacing", "letterSpacing"),
        ] {
            if let Some(x) = s.get(k) {
                let x = match (k, x) {
                    ("size" | "letterSpacing", Value::Number(n)) => Value::String(format!("{n}px")),
                    _ => x.clone(),
                };
                v.insert(out.into(), x);
            }
        }
        let path: Vec<String> = std::iter::once("typography".to_string())
            .chain(name.split(['.', '/']).map(str::to_string))
            .collect();
        let refs: Vec<&str> = path.iter().map(String::as_str).collect();
        insert(
            &mut root,
            &refs,
            json!({"$type": "typography", "$value": v}),
        );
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
    fn export_by_format() {
        let p = project();
        for (format, file) in [("tailwind", "theme.css"), ("tailwind-v3", "tailwind.config.js"), ("css", "tokens.css"), ("json", "tokens.json")] {
            assert_eq!(export(&p, format).unwrap().0, file);
        }
        assert_eq!(export(&p, "css").unwrap().1, css(&p));
        let v3: Vec<&str> = files(&p, "tailwind-v3").unwrap().into_iter().map(|f| f.0).collect();
        assert_eq!(v3, ["tailwind.config.js", "tokens.css"]);
        assert_eq!(files(&p, "json").unwrap().len(), 1);
        assert!(export(&p, "scss").unwrap_err().contains("unknown format 'scss'"));
    }
}
