//! Layers of a maquette found by name, text, component, type or source file, with the screen
//! and page holding each: what an agent needs to patch them without reading whole trees.

use crate::components::{Library, component_of};
use crate::model::{is_section, node_type};
use crate::store::{Page, Project};
use serde_json::{Map, Value};

/// What to look for: each given field must match, ignoring case, as part of the value.
#[derive(Default)]
pub struct Query {
    /// The layer's name.
    pub name: Option<String>,
    /// A text layer's text, or a prop an instance gives (a button's label…).
    pub text: Option<String>,
    /// The component an instance is of.
    pub of: Option<String>,
    /// The layer's type: frame, text, instance, icon…; `component` for main components.
    pub ty: Option<String>,
    /// The project file that draws it (`source`).
    pub source: Option<String>,
}

impl Query {
    /// No field to match (a blank one matches everything, so it counts as none).
    pub fn is_empty(&self) -> bool {
        [&self.name, &self.text, &self.of, &self.ty, &self.source].iter().all(|f| f.as_deref().is_none_or(|v| v.trim().is_empty()))
    }

    fn lowered(&self) -> Query {
        let low = |v: &Option<String>| v.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_lowercase);
        Query { name: low(&self.name), text: low(&self.text), of: low(&self.of), ty: low(&self.ty), source: low(&self.source) }
    }
}

pub struct Hit {
    pub id: String,
    pub name: String,
    pub ty: String,
    /// Its text, or the instance's prop that matched `text`.
    pub text: Option<String>,
    /// The component of an instance.
    pub of: Option<String>,
    /// The screen holding it (id, name), itself for a screen; none for a section or outside
    /// device pages.
    pub screen: Option<(String, String)>,
    pub page: String,
}

/// Layers of the pages `pages` (indexes into `p.pages`) matching `q`, in page order; with
/// `within` (a layer id), only that layer and the layers inside it. Instances are not expanded:
/// a layer of a component is found once, on its main.
pub fn find(p: &Project, pages: &[usize], within: Option<&str>, q: &Query) -> Vec<Hit> {
    let search = Search { q: q.lowered(), lib: p.components(), within };
    let mut hits = vec![];
    for page in pages.iter().filter_map(|&i| p.pages.get(i)) {
        for top in &page.children {
            let inside = within.is_none();
            if !is_section(top) {
                search.walk(top, &screen_of(page, top), &page.name, inside, &mut hits);
                continue;
            }
            // A section's layers are screens; the section itself is in none.
            let inside = search.visit(top, None, &page.name, inside, &mut hits);
            for screen in top.get("children").and_then(Value::as_array).into_iter().flatten() {
                search.walk(screen, &screen_of(page, screen), &page.name, inside, &mut hits);
            }
        }
    }
    hits
}

/// A layer of a device page outside sections, or of one of its sections, is a screen; other
/// pages (Components…) have none.
fn screen_of(page: &Page, v: &Value) -> Option<(String, String)> {
    page.is_device().then(|| (str_of(v, "id"), str_of(v, "name")))
}

fn str_of(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

struct Search<'a> {
    q: Query,
    lib: Library,
    within: Option<&'a str>,
}

impl Search<'_> {
    /// `v` and the layers inside it.
    fn walk(&self, v: &Value, screen: &Option<(String, String)>, page: &str, inside: bool, hits: &mut Vec<Hit>) {
        let inside = self.visit(v, screen.clone(), page, inside, hits);
        for k in v.get("children").and_then(Value::as_array).into_iter().flatten() {
            self.walk(k, screen, page, inside, hits);
        }
    }

    /// Adds `v` to `hits` when it is inside `within` and matches. Returns whether the layers in
    /// `v` are inside `within`.
    fn visit(&self, v: &Value, screen: Option<(String, String)>, page: &str, inside: bool, hits: &mut Vec<Hit>) -> bool {
        let Some(o) = v.as_object() else { return inside };
        let inside = inside || self.within.is_some_and(|w| o.get("id").and_then(Value::as_str) == Some(w));
        if inside && let Some(hit) = self.matching(o, screen, page) {
            hits.push(hit);
        }
        inside
    }

    fn matching(&self, o: &Map<String, Value>, screen: Option<(String, String)>, page: &str) -> Option<Hit> {
        let q = &self.q;
        let has = |field: &Option<String>, value: Option<&str>| {
            field.as_ref().is_none_or(|f| value.is_some_and(|v| v.to_lowercase().contains(f.as_str())))
        };
        let ty = node_type(o);
        let of = o.get("of").and_then(Value::as_str).map(|of| component_of(of, &self.lib).to_string());
        // An instance's props say its text only when one is what was looked for (others are
        // icon names, variants…).
        let text = match q.text {
            Some(_) => texts(o).find(|t| has(&q.text, Some(t))),
            None => o.get("text").and_then(Value::as_str),
        };
        let is_type = q.ty.as_ref().is_none_or(|t| *t == ty || (t == "component" && o.contains_key("component")));
        let matches = is_type
            && has(&q.name, o.get("name").and_then(Value::as_str))
            && (q.text.is_none() || text.is_some())
            && has(&q.of, of.as_deref())
            && has(&q.source, o.get("source").and_then(Value::as_str));
        matches.then(|| Hit {
            id: o.get("id").and_then(Value::as_str).unwrap_or_default().to_string(),
            name: o.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
            ty,
            text: text.map(str::to_string),
            of,
            screen,
            page: page.to_string(),
        })
    }
}

/// A layer's text, then the text props an instance gives.
fn texts(o: &Map<String, Value>) -> impl Iterator<Item = &str> {
    let props = o.get("props").and_then(Value::as_object).into_iter().flat_map(|m| m.values());
    o.get("text").into_iter().chain(props).filter_map(Value::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn project() -> Project {
        let mut components = Page::new("p1", "Components");
        components.children = vec![json!({"id": "n1", "name": "Button", "component": "Button", "children": [{"id": "n2", "name": "Label", "text": "{label}"}]})];
        let mut mobile = Page::new("p2", "Mobile");
        mobile.device = Some((390.0, 844.0));
        mobile.children = vec![json!({"id": "n10", "type": "section", "name": "Onboarding", "children": [
            {"id": "n11", "name": "Welcome", "source": "src/Welcome.tsx", "children": [
                {"id": "n12", "name": "Title", "text": "Welcome back"},
                {"id": "n13", "name": "Cta", "of": "Button", "props": {"label": "Sign in"}},
                {"id": "n14", "name": "Footer", "children": [{"id": "n15", "name": "Help", "of": "n1", "props": {"label": "Get help"}}]}
            ]}
        ]})];
        let mut p = Project::new("demo", "Demo");
        p.pages = vec![components, mobile];
        p
    }

    fn ids(hits: &[Hit]) -> Vec<&str> {
        hits.iter().map(|h| h.id.as_str()).collect()
    }

    #[test]
    fn finds_layers_by_each_field_with_their_screen() {
        let p = project();
        let by = |q: Query| find(&p, &[0, 1], None, &q);
        let hits = by(Query { text: Some("SIGN".into()), ..Default::default() });
        assert_eq!(ids(&hits), ["n13"]);
        assert_eq!((hits[0].text.as_deref(), hits[0].of.as_deref(), hits[0].ty.as_str()), (Some("Sign in"), Some("Button"), "instance"));
        assert_eq!((hits[0].screen.clone(), hits[0].page.as_str()), (Some(("n11".into(), "Welcome".into())), "Mobile"));
        // An instance that names its component by id is of that component.
        let instances = by(Query { of: Some("button".into()), ..Default::default() });
        assert_eq!((ids(&instances), instances[0].text.as_deref()), (vec!["n13", "n15"], None));
        let main = by(Query { ty: Some("component".into()), ..Default::default() });
        assert_eq!((ids(&main), main[0].screen.is_none()), (vec!["n1"], true));
        assert_eq!(ids(&by(Query { name: Some("welcome".into()), ..Default::default() })), ["n11"]);
        assert_eq!(ids(&by(Query { source: Some("Welcome.tsx".into()), ..Default::default() })), ["n11"]);
        // Every field given must match.
        assert_eq!(ids(&by(Query { of: Some("Button".into()), text: Some("help".into()), ..Default::default() })), ["n15"]);
        assert!(by(Query { name: Some("nothing".into()), ..Default::default() }).is_empty());
        // A section is in no screen.
        let section = by(Query { name: Some("onboarding".into()), ..Default::default() });
        assert_eq!((ids(&section), section[0].screen.is_none()), (vec!["n10"], true));
    }

    #[test]
    fn within_a_layer_and_pages_narrow_the_search() {
        let p = project();
        let q = Query { of: Some("Button".into()), ..Default::default() };
        assert_eq!(ids(&find(&p, &[0, 1], Some("n14"), &q)), ["n15"]);
        assert_eq!(ids(&find(&p, &[0, 1], Some("n10"), &q)), ["n13", "n15"]);
        assert!(find(&p, &[0], None, &q).is_empty());
        let label = Query { name: Some("label".into()), ..Default::default() };
        assert_eq!(ids(&find(&p, &[0], None, &label)), ["n2"]);
    }
}
