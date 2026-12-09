//! Components, like in Figma:
//! - a main component is any node with `"component": "Name"`; variants share a name and
//!   differ by `"variant": {"size": "lg", "state": "hover"}`;
//! - component properties are declared on the main with `"props": {"label": "Button",
//!   "showIcon": true}` and used inside it as placeholders: `"text": "{label}"`,
//!   `"visible": "{showIcon}"` (or `"{!showIcon}"`, its opposite), `"of": "{iconComponent}"`
//!   (instance swap), a nested instance's `"variant": {"size": "{size}"}`;
//! - an instance is `{"of": "Name", "variant": {...}, "props": {...}, "overrides": {...}}`.
//!   Overrides target descendants by name, "Parent/Child" path or id, and reach into nested
//!   instances.

use crate::model::Props;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub type Library = BTreeMap<String, Vec<Value>>;

const IDENTITY_KEYS: &[&str] = &[
    "type",
    "of",
    "overrides",
    "children",
    "id",
    "component",
    "variant",
    "props",
];

fn variant_of(v: &Value) -> Option<&Map<String, Value>> {
    v.get("variant").and_then(Value::as_object)
}

/// A copy of a node without its children: cloning them with every ancestor that is copied
/// would copy each layer once per level.
pub fn without_children(o: &Map<String, Value>) -> Map<String, Value> {
    o.iter().filter(|(k, _)| *k != "children").map(|(k, v)| (k.clone(), v.clone())).collect()
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::String(x), Value::String(y)) => x.eq_ignore_ascii_case(y),
        _ => a
            .to_string()
            .trim_matches('"')
            .eq_ignore_ascii_case(b.to_string().trim_matches('"')),
    }
}

/// Main component for an instance: `of` is a component name or a main's id; `variant`
/// picks among the mains sharing that name (best match, else the first one).
pub fn pick<'a>(
    lib: &'a Library,
    of: &str,
    variant: Option<&Map<String, Value>>,
) -> Option<&'a Value> {
    let direct = lib.get(of)?;
    // `of` was an id: consider every variant of that component.
    let mains = lib.get(component_of(of, lib)).unwrap_or(direct);
    let wanted = match variant {
        Some(v) if !v.is_empty() => v,
        _ => {
            return if direct.len() == 1 && mains.len() > 1 {
                direct.first()
            } else {
                mains.first()
            };
        }
    };
    // Start from the variant of the main named by id (if any), then apply the wanted keys.
    let mut target = match direct.as_slice() {
        [one] => variant_of(one).cloned().unwrap_or_default(),
        _ => Map::new(),
    };
    target.extend(wanted.clone());
    mains
        .iter()
        .enumerate()
        .max_by_key(|(i, m)| {
            let mv = variant_of(m);
            let score: i32 = target
                .iter()
                .map(|(k, v)| match mv.and_then(|mv| mv.get(k)) {
                    Some(x) if same(x, v) => 10,
                    Some(_) => -10,
                    None => 0,
                })
                .sum();
            // Prefer earlier mains on ties (max_by_key keeps the last max).
            (score, -(*i as i64))
        })
        .map(|(_, m)| m)
}

/// Raw JSON of an instance: the main component tree with props, root overrides and
/// overrides applied. Child ids become "<instance id>/<main child id>".
pub fn expand(obj: &Props, id: &str, lib: &Library, warn: &mut dyn FnMut(String)) -> Option<Value> {
    let of = obj.get("of").and_then(Value::as_str).unwrap_or("");
    let variant = obj.get("variant").and_then(Value::as_object);
    let main = pick(lib, of, variant)?;
    let mut root = main.clone();

    // Component properties: defaults from the main, values from the instance.
    let mut props: Map<String, Value> = main
        .get("props")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if let Some(Value::Object(given)) = obj.get("props") {
        for (k, v) in given {
            if !props.contains_key(k) {
                warn(format!(
                    "{id}: component '{of}' has no prop '{k}' (props: {})",
                    props.keys().cloned().collect::<Vec<_>>().join(", ")
                ));
            }
            props.insert(k.clone(), v.clone());
        }
    }
    if !props.is_empty() {
        fill_placeholders(&mut root, &props);
    }

    prefix_ids(&mut root, id);
    let o = root.as_object_mut()?;
    for k in ["component", "variant", "props"] {
        o.remove(k);
    }
    o.insert("id".into(), Value::String(id.to_string()));
    for (k, v) in obj {
        if !IDENTITY_KEYS.contains(&k.as_str()) {
            if v.is_null() {
                o.remove(k);
            } else {
                o.insert(k.clone(), v.clone());
            }
        }
    }
    if let Some(Value::Object(ov)) = obj.get("overrides") {
        for (path, val) in ov {
            if !apply_override(&mut root, path, val) {
                warn(format!(
                    "{id}: override target '{path}' not found in component '{of}'"
                ));
            }
        }
    }
    Some(root)
}

/// Replace "{prop}" placeholders in every string of the tree.
pub fn fill_placeholders(v: &mut Value, props: &Map<String, Value>) {
    match v {
        Value::String(s) if s.contains('{') => {
            let t = s.trim();
            if let Some(name) = t.strip_prefix('{').and_then(|r| r.strip_suffix('}')) {
                // `{!flag}`: the opposite of a boolean prop, so one state shows one layer and
                // hides another.
                let not = name.strip_prefix('!').and_then(|n| props.get(n)).and_then(Value::as_bool);
                if let Some(val) = not.map(|b| Value::Bool(!b)).or_else(|| props.get(name).cloned()) {
                    *v = val;
                    return;
                }
            }
            // One pass over the text as written: a prop's value is never read for placeholders.
            let mut out = String::with_capacity(s.len());
            let mut rest = s.as_str();
            while let Some(open) = rest.find('{') {
                out.push_str(&rest[..open]);
                let after = &rest[open + 1..];
                match after.find('}').and_then(|close| Some((close, props.get(&after[..close])?))) {
                    Some((close, Value::String(text))) => {
                        out.push_str(text);
                        rest = &after[close + 1..];
                    }
                    Some((close, other)) => {
                        out.push_str(&other.to_string());
                        rest = &after[close + 1..];
                    }
                    None => {
                        out.push('{');
                        rest = after;
                    }
                }
            }
            out.push_str(rest);
            *v = Value::String(out);
        }
        Value::Array(a) => a.iter_mut().for_each(|x| fill_placeholders(x, props)),
        Value::Object(o) => {
            for (k, x) in o.iter_mut() {
                if k != "id" {
                    fill_placeholders(x, props);
                }
            }
        }
        _ => {}
    }
}

fn prefix_ids(v: &mut Value, prefix: &str) {
    if let Some(Value::Array(kids)) = v.get_mut("children") {
        for k in kids {
            if let Some(o) = k.as_object_mut() {
                let id = o
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("?")
                    .to_string();
                o.insert("id".into(), Value::String(format!("{prefix}/{id}")));
            }
            prefix_ids(k, prefix);
        }
    }
}

/// Descendant (not crossing nested instances) matching a name or an original id.
fn find_desc<'a>(v: &'a mut Value, key: &str) -> Option<&'a mut Value> {
    let kids = v.get_mut("children")?.as_array_mut()?;
    let suffix = format!("/{key}");
    let idx = kids.iter().position(|k| {
        k.get("name").and_then(Value::as_str) == Some(key)
            || k.get("id")
                .and_then(Value::as_str)
                .map(|i| i.ends_with(&suffix))
                .unwrap_or(false)
    });
    if let Some(i) = idx {
        return kids.get_mut(i);
    }
    kids.iter_mut().find_map(|k| find_desc(k, key))
}

fn merge_into(target: &mut Value, val: &Value) {
    let Some(t) = target.as_object_mut() else {
        return;
    };
    // On an instance, null must stay so the prop is removed from its main component.
    let is_instance = t.contains_key("of");
    match val {
        Value::Object(props) => {
            for (k, v) in props {
                match (k.as_str(), v, t.get_mut(k)) {
                    (
                        "props" | "variant" | "overrides",
                        Value::Object(new),
                        Some(Value::Object(old)),
                    ) => {
                        for (kk, vv) in new {
                            old.insert(kk.clone(), vv.clone());
                        }
                    }
                    (_, Value::Null, _) if !is_instance => {
                        t.remove(k);
                    }
                    _ => {
                        t.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        Value::String(s) if t.contains_key("icon") => {
            t.insert("icon".into(), Value::String(s.clone()));
        }
        Value::String(s) if t.contains_key("src") => {
            t.insert("src".into(), Value::String(s.clone()));
        }
        Value::String(s) => {
            t.insert("text".into(), Value::String(s.clone()));
            t.remove("spans");
        }
        Value::Bool(b) => {
            t.insert("visible".into(), Value::Bool(*b));
        }
        _ => {}
    }
}

/// Apply one override. Paths going through a nested instance are handed to that instance.
pub fn apply_override(root: &mut Value, path: &str, val: &Value) -> bool {
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let mut cur = root;
    for (i, seg) in segs.iter().enumerate() {
        let Some(next) = find_desc(cur, seg) else {
            return false;
        };
        cur = next;
        let last = i + 1 == segs.len();
        if !last && cur.get("of").is_some() {
            let rest = segs[i + 1..].join("/");
            let Some(o) = cur.as_object_mut() else {
                return false;
            };
            let ov = o
                .entry("overrides")
                .or_insert_with(|| Value::Object(Map::new()));
            if let Some(map) = ov.as_object_mut() {
                match (map.get_mut(&rest), val) {
                    (Some(Value::Object(old)), Value::Object(new)) => {
                        for (k, v) in new {
                            old.insert(k.clone(), v.clone());
                        }
                    }
                    _ => {
                        map.insert(rest, val.clone());
                    }
                }
            }
            return true;
        }
    }
    merge_into(cur, val);
    true
}

/// Most components an instance can sit inside (a main holding an instance of another…).
const MAX_NESTING: usize = 24;
/// Most instances drawn in one page or one expanded tree: components that each hold several of
/// the next would otherwise multiply at each level.
const MAX_INSTANCES: usize = 20_000;

/// The components being expanded around a layer (outermost first, by component name), and the
/// instances expanded so far in the whole tree.
#[derive(Default)]
pub struct Nesting {
    chain: Vec<String>,
    expanded: usize,
    capped: bool,
}

impl Nesting {
    /// Enters component `name` for layer `id`; false, with a warning, when it is not drawn: a
    /// component inside itself (it would expand without end), nested past MAX_NESTING, or past
    /// MAX_INSTANCES in the tree. Each `true` is followed by `leave`.
    pub fn enter(&mut self, name: &str, id: &str, warn: &mut dyn FnMut(String)) -> bool {
        if self.chain.iter().any(|c| c == name) {
            warn(format!("{id}: component '{name}' holds an instance of itself: not drawn inside it"));
            false
        } else if self.chain.len() >= MAX_NESTING {
            warn(format!("{id}: components nested more than {MAX_NESTING} deep"));
            false
        } else if self.expanded >= MAX_INSTANCES {
            // Once: every instance after it would say the same.
            if !std::mem::replace(&mut self.capped, true) {
                warn(format!("{id}: more than {MAX_INSTANCES} instances in one drawing: the rest is not drawn"));
            }
            false
        } else {
            self.chain.push(name.to_string());
            self.expanded += 1;
            true
        }
    }

    pub fn leave(&mut self) {
        self.chain.pop();
    }
}

/// The component an instance's `of` (a component name or the id of one of its variants)
/// stands for: its name, so a variant holding another variant of itself is a cycle too.
pub fn component_of<'a>(of: &'a str, lib: &'a Library) -> &'a str {
    lib.get(of).and_then(|m| m.first()).and_then(|m| m.get("component")).and_then(Value::as_str).unwrap_or(of)
}

/// Expand every instance of a tree into plain nodes (used to detach and to verify imports).
pub fn expand_all(v: &Value, lib: &Library, warn: &mut dyn FnMut(String)) -> Value {
    expand_within(v, lib, &mut Nesting::default(), warn)
}

fn expand_within(
    v: &Value,
    lib: &Library,
    nesting: &mut Nesting,
    warn: &mut dyn FnMut(String),
) -> Value {
    let Some(o) = v.as_object() else {
        return v.clone();
    };
    let id = o.get("id").and_then(Value::as_str).unwrap_or("?");
    let Some(of) = o.get("of").and_then(Value::as_str) else {
        // Copied without its children, which come back expanded.
        let mut node = without_children(o);
        if let Some(Value::Array(kids)) = o.get("children") {
            node.insert("children".into(), Value::Array(kids.iter().map(|k| expand_within(k, lib, nesting, warn)).collect()));
        }
        return Value::Object(node);
    };
    if !nesting.enter(component_of(of, lib), id, warn) {
        return v.clone();
    }
    let node = expand(o, id, lib, warn).map(|mut e| {
        if let Some(Value::Array(kids)) = e.get_mut("children") {
            for k in kids.iter_mut() {
                *k = expand_within(k, lib, nesting, warn);
            }
        }
        e
    });
    nesting.leave();
    node.unwrap_or_else(|| v.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lib() -> Library {
        let mains = vec![
            json!({"id": "n1", "component": "Button", "variant": {"size": "md", "kind": "primary"},
                   "props": {"label": "Button", "showIcon": true}, "fill": "#4f46e5",
                   "children": [{"id": "n2", "name": "Icon", "icon": "plus", "visible": "{showIcon}"},
                                {"id": "n3", "name": "Label", "text": "{label}", "size": 14}]}),
            json!({"id": "n4", "component": "Button", "variant": {"size": "lg", "kind": "primary"},
                   "props": {"label": "Button", "showIcon": true}, "fill": "#4f46e5",
                   "children": [{"id": "n5", "name": "Label", "text": "{label}", "size": 18}]}),
            json!({"id": "n6", "component": "Card",
                   "children": [{"id": "n7", "name": "Title", "text": "Card"},
                                {"id": "n8", "name": "Action", "of": "Button", "props": {"label": "Go"}}]}),
        ];
        let mut l = Library::new();
        for m in mains {
            let name = m["component"].as_str().unwrap().to_string();
            l.entry(m["id"].as_str().unwrap().to_string())
                .or_default()
                .push(m.clone());
            l.entry(name).or_default().push(m);
        }
        l
    }

    #[test]
    fn a_prop_value_is_never_read_as_a_placeholder() {
        let props = json!({"a": "{b}", "b": "X", "n": 3}).as_object().cloned().unwrap();
        let mut v = json!({"text": "{a} and {b}, {n} {missing} {", "label": "{b}"});
        fill_placeholders(&mut v, &props);
        assert_eq!(v, json!({"text": "{b} and X, 3 {missing} {", "label": "X"}));
    }

    #[test]
    fn variants_props_and_nested_overrides() {
        let lib = lib();
        let mut warn = |w: String| panic!("{w}");
        let inst = json!({"id": "i1", "of": "Button", "variant": {"size": "lg"}, "props": {"label": "Sign in"}});
        let e = expand(inst.as_object().unwrap(), "i1", &lib, &mut warn).unwrap();
        assert_eq!(e["children"][0]["text"], "Sign in");
        assert_eq!(e["children"][0]["size"], 18);

        let inst = json!({"id": "i2", "of": "Button", "props": {"showIcon": false}});
        let e = expand(inst.as_object().unwrap(), "i2", &lib, &mut warn).unwrap();
        assert_eq!(e["children"][0]["visible"], false);
        assert_eq!(e["children"][1]["text"], "Button");

        // Override reaching into the nested Button of a Card.
        let inst = json!({"id": "i3", "of": "Card", "overrides": {"Title": "Hello", "Action/Label": {"color": "#fff"}, "Action": {"props": {"label": "Open"}}}});
        let e = expand_all(&inst, &lib, &mut warn);
        assert_eq!(e["children"][0]["text"], "Hello");
        let label = &e["children"][1]["children"][1];
        assert_eq!(label["text"], "Open");
        // Removing a prop on a nested instance removes it from its main.
        let inst = json!({"id": "i4", "of": "Card", "overrides": {"Action": {"fill": null}}});
        let e = expand_all(&inst, &lib, &mut warn);
        assert!(e["children"][1].get("fill").is_none());
        assert_eq!(label["color"], "#fff");
        assert_eq!(label["id"], "i3/n8/n3");
    }

    /// One prop is a state: `{!prop}` shows a layer while `{prop}` hides another, and a prop
    /// picks the variant of an instance inside the component.
    #[test]
    fn a_prop_switches_layers_and_nested_variants() {
        let mut lib = lib();
        let reply = json!({"id": "n9", "component": "Reply", "props": {"editing": false, "size": "md", "action": "Edit"},
            "children": [{"id": "n10", "name": "Bubble", "text": "Yes", "visible": "{!editing}"},
                         {"id": "n11", "name": "Field", "text": "Yes", "visible": "{editing}"},
                         {"id": "n12", "name": "Action", "of": "Button", "variant": {"size": "{size}"}, "props": {"label": "{action}"}}]});
        lib.entry("Reply".into()).or_default().push(reply.clone());
        lib.entry("n9".into()).or_default().push(reply);
        let mut warn = |w: String| panic!("{w}");
        let shown = |e: &Value| -> Vec<bool> { e["children"].as_array().unwrap()[..2].iter().map(|c| c["visible"] == true).collect() };

        let e = expand_all(&json!({"id": "i5", "of": "Reply"}), &lib, &mut warn);
        assert_eq!(shown(&e), [true, false]);
        assert_eq!(e["children"][2]["children"][1]["size"], 14);
        let e = expand_all(&json!({"id": "i6", "of": "Reply", "props": {"editing": true, "size": "lg", "action": "Save"}}), &lib, &mut warn);
        assert_eq!(shown(&e), [false, true]);
        let label = &e["children"][2]["children"][0];
        assert_eq!((label["text"].as_str(), label["size"].as_i64()), (Some("Save"), Some(18)));
        // `{!prop}` of a prop that is no boolean stays as written, like any unknown placeholder.
        let mut props = Map::new();
        props.insert("size".into(), json!("lg"));
        let mut v = json!({"visible": "{!size}"});
        fill_placeholders(&mut v, &props);
        assert_eq!(v["visible"], "{!size}");
    }
}
