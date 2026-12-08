//! Figma-like variables: collections with modes, typed values (color, number, string,
//! boolean), aliases ("$other"). Nodes reference variables with "$name" anywhere in a prop
//! value; frames and pages pick a mode per collection with `"modes": {"Theme": "dark"}`.
//! A collection whose modes are screen sizes (mobile, tablet, desktop) is responsive: each
//! device page uses its own mode, and the export turns the modes into media queries.

use crate::model::parse_color;
use crate::store::{Collection, Page, STANDARD_PAGES};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};

/// Longest text a variable reference is replaced in, in bytes.
const MAX_VALUE_LEN: usize = 100_000;

/// One resolution: the variables being resolved around the current one (a reference back to
/// one of them has no value), and those already resolved (a variable referred to many times is
/// resolved once, not once per reference at each level).
#[derive(Default)]
struct Walk {
    chain: Vec<String>,
    done: HashMap<String, Option<Value>>,
}

/// Collection name (lowercase) -> selected mode.
pub type Modes = BTreeMap<String, String>;

/// Screen-size order of a device mode, smallest first: mobile, then Tailwind's breakpoints
/// (sm, tablet = md, desktop = lg, xl, 2xl). None for any other mode (light, dark…).
pub fn device_rank(mode: &str) -> Option<u8> {
    Some(match mode.to_ascii_lowercase().as_str() {
        "mobile" => 0,
        "sm" => 1,
        "tablet" | "md" => 2,
        "desktop" | "lg" => 3,
        "xl" => 4,
        "2xl" => 5,
        _ => return None,
    })
}

/// Device page kinds (the standard pages with a screen size: mobile, tablet, desktop),
/// smallest first.
pub fn devices() -> impl Iterator<Item = &'static str> {
    let mut kinds: Vec<&'static str> = STANDARD_PAGES.iter().filter(|(_, _, size)| size.is_some()).map(|(kind, _, _)| *kind).collect();
    kinds.sort_by_key(|k| device_rank(k));
    kinds.into_iter()
}

/// Tailwind breakpoint where a device mode starts (`$breakpoint.<name>`); None for mobile,
/// the base every other mode overrides.
pub fn breakpoint(mode: &str) -> Option<&'static str> {
    ["sm", "md", "lg", "xl", "2xl"]
        .get(usize::from(device_rank(mode)?).checked_sub(1)?)
        .copied()
}

/// A collection whose modes are all screen sizes, e.g. ["mobile", "tablet", "desktop"].
pub fn is_responsive(c: &Collection) -> bool {
    c.modes.len() > 1 && c.modes.iter().all(|m| device_rank(m).is_some())
}

/// Modes of a device (a page `kind`: mobile, tablet, desktop): in each responsive collection,
/// the largest mode that applies at that size, as a media query would.
pub fn device_modes(cols: &[Collection], device: Option<&str>) -> Modes {
    let Some(rank) = device.and_then(device_rank) else {
        return Modes::new();
    };
    cols.iter()
        .filter(|c| is_responsive(c))
        .filter_map(|c| {
            let mode = c
                .modes
                .iter()
                .filter(|m| device_rank(m).is_some_and(|r| r <= rank))
                .max_by_key(|m| device_rank(m))?;
            Some((c.name.to_ascii_lowercase(), mode.clone()))
        })
        .collect()
}

/// Modes in effect on a whole page: the ones it sets, and on a device page its device's mode
/// in the responsive collections it does not set.
pub fn page_modes(cols: &[Collection], page: &Page) -> Modes {
    let mut modes = device_modes(cols, page.kind.as_deref());
    for (c, m) in &page.modes {
        modes.insert(c.to_ascii_lowercase(), m.clone());
    }
    modes
}

pub struct Vars<'a> {
    cols: &'a [Collection],
    index: HashMap<String, (usize, String)>,
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-'
}

impl<'a> Vars<'a> {
    pub fn new(cols: &'a [Collection]) -> Self {
        let mut index = HashMap::new();
        for (i, c) in cols.iter().enumerate() {
            for name in c.vars.keys() {
                index.entry(name.clone()).or_insert((i, name.clone()));
                index
                    .entry(name.to_ascii_lowercase())
                    .or_insert((i, name.clone()));
            }
        }
        Vars { cols, index }
    }

    /// Defined in the maquette, or one of Tailwind's default values (`$space.4`).
    pub fn exists(&self, name: &str) -> bool {
        self.lookup(name).is_some() || crate::tailwind::default(name).is_some()
    }

    fn lookup(&self, name: &str) -> Option<(&'a Collection, &'a Value)> {
        let (i, key) = self
            .index
            .get(name)
            .or_else(|| self.index.get(&name.to_ascii_lowercase()))?;
        let c = &self.cols[*i];
        Some((c, c.vars.get(key)?))
    }

    pub fn mode_of<'m>(&self, c: &'m Collection, modes: &Modes) -> &'m str {
        modes
            .get(&c.name.to_ascii_lowercase())
            .and_then(|m| c.modes.iter().find(|x| x.eq_ignore_ascii_case(m)))
            .or(c.modes.first())
            .map(String::as_str)
            .unwrap_or("default")
    }

    /// Unresolved value of a definition for one mode (aliases kept).
    pub fn raw(def: &Value, c: &Collection, mode: &str) -> Value {
        let pick = |m: &Map<String, Value>| -> Value {
            m.get(mode)
                .or_else(|| c.modes.first().and_then(|f| m.get(f)))
                .or_else(|| m.values().next())
                .cloned()
                .unwrap_or(Value::Null)
        };
        match def {
            Value::Object(o) if o.contains_key("value") => o["value"].clone(),
            Value::Object(o) if o.contains_key("values") => match &o["values"] {
                Value::Object(m) => pick(m),
                other => other.clone(),
            },
            Value::Object(o) if o.keys().any(|k| c.modes.contains(k)) => pick(o),
            other => other.clone(),
        }
    }

    /// Fully resolved value of a variable for the given modes.
    pub fn resolve(&self, name: &str, modes: &Modes) -> Option<Value> {
        self.resolve_in(name, modes, &mut Walk::default())
    }

    /// A variable that refers back to itself has no value, and each variable is resolved once
    /// per walk (`Walk`).
    fn resolve_in(&self, name: &str, modes: &Modes, walk: &mut Walk) -> Option<Value> {
        if let Some(v) = walk.done.get(name) {
            return v.clone();
        }
        if walk.chain.len() > 16 || walk.chain.iter().any(|c| c == name) {
            return None;
        }
        let Some((c, def)) = self.lookup(name) else {
            return crate::tailwind::default(name);
        };
        // Only a value made of references is kept: a plain one costs nothing to read again.
        let v = match Self::raw(def, c, self.mode_of(c, modes)) {
            Value::String(s) if s.contains('$') => {
                walk.chain.push(name.to_string());
                let v = self.subst_in(&s, modes, walk);
                walk.chain.pop();
                v
            }
            other => return Some(other),
        };
        walk.done.insert(name.to_string(), Some(v.clone()));
        Some(v)
    }

    /// Replace variable references in a string. A string that is exactly "$name" takes the
    /// variable's type (number, boolean...); "$name/50" keeps the opacity suffix for colors.
    pub fn subst(&self, s: &str, modes: &Modes) -> Value {
        self.subst_in(s, modes, &mut Walk::default())
    }

    fn subst_in(&self, s: &str, modes: &Modes, walk: &mut Walk) -> Value {
        if let Some(rest) = s.strip_prefix('$').filter(|r| !r.starts_with('$')) {
            let (name, suffix) = match rest.find(|c: char| !is_name_char(c)) {
                Some(i) => (&rest[..i], &rest[i..]),
                None => (rest, ""),
            };
            let suffix_is_opacity =
                suffix.starts_with('/') && suffix[1..].trim_end_matches('%').parse::<f32>().is_ok();
            if (suffix.is_empty() || suffix_is_opacity)
                && let Some(v) = self.resolve_in(name, modes, walk)
            {
                return match (v, suffix.is_empty()) {
                    (v, true) => v,
                    (Value::String(c), false) => Value::String(format!("{c}{suffix}")),
                    (v, false) => v,
                };
            }
        }
        if !s.contains('$') {
            return Value::String(s.to_string());
        }
        let mut out = String::with_capacity(s.len());
        let mut rest = s;
        while let Some(i) = rest.find('$') {
            // Variables made of many references to others ("$a $a $a" at each level) would
            // grow without bound: the rest stays as written.
            if out.len() > MAX_VALUE_LEN {
                break;
            }
            out.push_str(&rest[..i]);
            let after = &rest[i + 1..];
            // "$$" is an escaped, literal "$".
            if let Some(tail) = after.strip_prefix('$') {
                out.push('$');
                rest = tail;
                continue;
            }
            let end = after
                .find(|c: char| !is_name_char(c))
                .unwrap_or(after.len());
            // Trailing dots belong to the sentence, not to the name.
            let mut name = &after[..end];
            while name.ends_with('.') || name.ends_with('-') {
                name = &name[..name.len() - 1];
            }
            match self
                .resolve_in(name, modes, walk)
                .filter(|_| !name.is_empty())
            {
                Some(v) => {
                    out.push_str(&match v {
                        Value::String(s) => s,
                        other => other.to_string(),
                    });
                    rest = &after[name.len()..];
                }
                None => {
                    out.push('$');
                    rest = after;
                }
            }
        }
        out.push_str(rest);
        Value::String(out)
    }

    /// Resolve every variable reference inside a value tree.
    pub fn apply(&self, v: &mut Value, modes: &Modes) {
        match v {
            Value::String(s) if s.contains('$') => *v = self.subst(s, modes),
            Value::Array(a) => a.iter_mut().for_each(|x| self.apply(x, modes)),
            Value::Object(o) => o.values_mut().for_each(|x| self.apply(x, modes)),
            _ => {}
        }
    }

    /// Lowercase names of the variables a value tree refers to, anywhere in its strings.
    pub fn referenced(v: &Value, out: &mut std::collections::HashSet<String>) {
        match v {
            Value::String(s) => {
                let mut rest = s.as_str();
                while let Some(i) = rest.find('$') {
                    let after = &rest[i + 1..];
                    // "$$" is an escaped, literal "$".
                    if let Some(tail) = after.strip_prefix('$') {
                        rest = tail;
                        continue;
                    }
                    let end = after.find(|c: char| !is_name_char(c)).unwrap_or(after.len());
                    let name = after[..end].trim_end_matches(['.', '-']);
                    if !name.is_empty() {
                        out.insert(name.to_ascii_lowercase());
                    }
                    rest = &after[end..];
                }
            }
            Value::Array(a) => a.iter().for_each(|x| Self::referenced(x, out)),
            Value::Object(o) => o.values().for_each(|x| Self::referenced(x, out)),
            _ => {}
        }
    }

    /// Names referenced as a whole value ("$name") that do not exist.
    pub fn unknown_refs(&self, v: &Value, out: &mut Vec<String>) {
        match v {
            Value::String(s) => {
                if let Some(rest) = s.strip_prefix('$').filter(|r| !r.starts_with('$')) {
                    let name: String = rest.chars().take_while(|c| is_name_char(*c)).collect();
                    let looks_like_var = name
                        .chars()
                        .next()
                        .map(|c| c.is_ascii_alphabetic())
                        .unwrap_or(false);
                    if looks_like_var && !self.exists(&name) && !out.contains(&name) {
                        out.push(name);
                    }
                }
            }
            Value::Array(a) => a.iter().for_each(|x| self.unknown_refs(x, out)),
            Value::Object(o) => o.values().for_each(|x| self.unknown_refs(x, out)),
            _ => {}
        }
    }

    /// Variable type: explicit "type", else inferred from the default-mode value.
    pub fn type_of(&self, name: &str) -> &'static str {
        let Some((_, def)) = self.lookup(name) else {
            return match crate::tailwind::default(name) {
                Some(Value::Number(_)) => "number",
                _ => "string",
            };
        };
        if let Some(t) = def.get("type").and_then(Value::as_str) {
            return match t {
                "color" => "color",
                "number" | "float" => "number",
                "boolean" | "bool" => "boolean",
                _ => "string",
            };
        }
        match self.resolve(name, &Modes::new()) {
            Some(Value::Bool(_)) => "boolean",
            Some(Value::Number(_)) => "number",
            Some(Value::String(s)) if parse_color(&s).is_ok() => "color",
            _ => "string",
        }
    }

    pub fn scope_of(&self, name: &str) -> Option<String> {
        self.lookup(name)?
            .1
            .get("scope")
            .and_then(Value::as_str)
            .map(str::to_string)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cols() -> Vec<Collection> {
        vec![
            Collection {
                name: "Primitives".into(),
                modes: vec!["default".into()],
                vars: serde_json::from_value(json!({
                    "gray.50": "#f9fafb", "gray.900": "#111827", "space.4": 16, "brand": "#4f46e5"
                }))
                .unwrap(),
            },
            Collection {
                name: "Theme".into(),
                modes: vec!["light".into(), "dark".into()],
                vars: serde_json::from_value(json!({
                    "color.bg": {"light": "$gray.50", "dark": "$gray.900"},
                    "color.primary": "$brand",
                    "show.badge": {"light": true, "dark": false}
                }))
                .unwrap(),
            },
        ]
    }

    #[test]
    fn a_variable_referring_to_itself_has_no_value() {
        let mut c = cols();
        c[0].vars
            .insert("loop.a".into(), json!("$loop.a $loop.a $loop.b"));
        c[0].vars.insert("loop.b".into(), json!("$loop.a"));
        let v = Vars::new(&c);
        let started = std::time::Instant::now();
        // Each reference back is left as it is, once: no 3^16 expansion.
        assert_eq!(
            v.resolve("loop.a", &Modes::new()),
            Some(json!("$loop.a $loop.a $loop.a"))
        );
        assert!(started.elapsed() < std::time::Duration::from_millis(100));

        // Different variables, each four references to the next: resolved once each, and the
        // text stops growing (4^15 copies otherwise).
        for i in 1..16 {
            let next = format!("$chain.v{}", i + 1);
            c[0].vars.insert(format!("chain.v{i}"), json!([next.as_str(); 4].join(" ")));
        }
        c[0].vars.insert("chain.v16".into(), json!("x"));
        let v = Vars::new(&c);
        let started = std::time::Instant::now();
        let Some(Value::String(text)) = v.resolve("chain.v1", &Modes::new()) else { panic!("no value") };
        assert!(text.starts_with("x x x x") && text.len() < 4 * MAX_VALUE_LEN, "{} bytes", text.len());
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn modes_and_aliases() {
        let c = cols();
        let v = Vars::new(&c);
        let light = Modes::new();
        let mut dark = Modes::new();
        dark.insert("theme".into(), "dark".into());
        assert_eq!(v.subst("$color.bg", &light), json!("#f9fafb"));
        assert_eq!(v.subst("$color.bg", &dark), json!("#111827"));
        assert_eq!(v.subst("$space.4", &light), json!(16));
        assert_eq!(v.subst("$show.badge", &dark), json!(false));
        assert_eq!(v.subst("$color.primary/50", &light), json!("#4f46e5/50"));
        assert_eq!(
            v.subst("0 4 12 $color.primary", &light),
            json!("0 4 12 #4f46e5")
        );
        assert_eq!(
            v.subst("Costs $20. See $space.4.", &light),
            json!("Costs $20. See 16.")
        );
        assert_eq!(v.subst("$$color.bg", &light), json!("$color.bg"));
        assert_eq!(
            v.subst("$$space.4 = $space.4", &light),
            json!("$space.4 = 16")
        );
        assert_eq!(v.type_of("color.bg"), "color");
        assert_eq!(v.type_of("space.4"), "number");
        assert_eq!(v.type_of("show.badge"), "boolean");
    }
}
