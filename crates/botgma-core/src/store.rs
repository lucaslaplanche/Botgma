//! On-disk storage: each project's maquette (`maquette.json` and `pages/<page>.json`), undo/redo
//! snapshots, imported assets and the small shared state file (active project, "show" requests
//! for the viewer).

use crate::brief::Brief;
use crate::history;
use crate::model::is_section;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::fs;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAX_HISTORY: usize = 100;
/// Largest image imported from a file or a URL.
const MAX_IMAGE: u64 = 30 * 1024 * 1024;

/// Legacy (v1) token format, migrated to variables + text styles on load.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct TokenSet {
    #[serde(default)]
    pub colors: BTreeMap<String, String>,
    #[serde(default)]
    pub typography: BTreeMap<String, Value>,
}

/// A variable collection, like in Figma: a set of variables sharing the same modes.
/// Each variable is `value` (same in every mode), `{"<mode>": value, ...}`, or
/// `{"value"|"values": ..., "type": ..., "scope": ..., "description": ...}`.
/// Values can alias other variables with "$name".
#[derive(Serialize, Deserialize, Clone, Default, PartialEq)]
pub struct Collection {
    pub name: String,
    pub modes: Vec<String>,
    #[serde(default)]
    pub vars: BTreeMap<String, Value>,
}

#[derive(Serialize, Deserialize, Clone, Default, PartialEq)]
pub struct Styles {
    /// Text styles: {name: {font, size, weight, lineHeight, letterSpacing, ...}}.
    #[serde(default)]
    pub text: BTreeMap<String, Value>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Page {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    /// Variable modes for the whole page: {collection: mode}.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub modes: BTreeMap<String, String>,
    /// Standard page role: components, design-system, icons, mobile, tablet, desktop, inspiration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Screen size (w, h) of a device page; every screen of the page gets this width.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<DeviceSize>,
    #[serde(default)]
    pub children: Vec<Value>,
}

/// The kind (and standard name) of the page that showed the whole brief in an older Botgma.
const OLDER_MOODBOARD: &str = "moodboard";

/// The section project.md gets for the brief fields an older Botgma kept in maquette.json, with
/// the versions of the maquette that held them ("the default version, alternative 1").
fn older_brief_section(versions: &str, fields: &str) -> String {
    format!("## Brief (former Moodboard: {versions})\n\nWhat the Moodboard of an older Botgma held: move it into the sections above, then delete this section.\n\n{fields}")
}

/// The screen size (w, h) of a device page.
pub type DeviceSize = (f32, f32);

/// Standard pages of a maquette: (kind, name, device size).
pub const STANDARD_PAGES: &[(&str, &str, Option<DeviceSize>)] = &[
    ("components", "Components", None),
    ("design-system", "Design system", None),
    ("icons", "Icons", None),
    ("mobile", "Mobile", Some((390.0, 844.0))),
    ("tablet", "Tablet", Some((768.0, 1024.0))),
    ("desktop", "Desktop", Some((1440.0, 900.0))),
    ("inspiration", "Inspiration", None),
];

/// Name and device size of the standard page of `kind`.
pub fn standard_page(kind: &str) -> Option<(&'static str, Option<DeviceSize>)> {
    STANDARD_PAGES.iter().find(|(k, ..)| *k == kind).map(|(_, name, device)| (*name, *device))
}

impl Page {
    pub fn new(id: &str, name: &str) -> Page {
        Page {
            id: id.into(),
            name: name.into(),
            background: None,
            modes: BTreeMap::new(),
            kind: None,
            device: None,
            children: vec![],
        }
    }

    /// Pages computed from the maquette's data (variables, icons, brief): not editable.
    pub fn generated(&self) -> bool {
        matches!(self.kind.as_deref(), Some("design-system") | Some("icons") | Some("inspiration"))
    }

    pub fn is_device(&self) -> bool {
        self.device.is_some()
    }

    /// The page's screens: its top-level layers, and the layers of its top-level sections.
    pub fn screens(&self) -> impl Iterator<Item = &Value> {
        self.children.iter().flat_map(|c| {
            if is_section(c) {
                c.get("children").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
            } else {
                std::slice::from_ref(c)
            }
        })
    }

    /// The screen holding layer `id`, or that is it; a layer of an instance ("n12/n3") is in the
    /// screen holding the instance.
    pub fn screen_holding(&self, id: &str) -> Option<&Value> {
        let id = id.split('/').next().unwrap_or(id);
        self.screens().find(|s| find_in(std::slice::from_ref(*s), id).is_some())
    }

    /// [`Page::screens`], to change them.
    pub fn screens_mut(&mut self) -> impl Iterator<Item = &mut Value> {
        self.children.iter_mut().flat_map(|c| {
            if is_section(c) {
                c.get_mut("children").and_then(Value::as_array_mut).map(Vec::as_mut_slice).unwrap_or_default()
            } else {
                std::slice::from_mut(c)
            }
        })
    }
}

/// Media label of a device kind ("mobile" → "Mobile").
pub fn media_label(kind: &str) -> Option<&'static str> {
    standard_page(kind).filter(|(_, device)| device.is_some()).map(|(name, _)| name)
}

/// A page name that only states its standard role, possibly in French or prefixed with the
/// maquette name ("Composants", "Kwitzy · Tablette"): returns that role.
fn plain_role_name(name: &str, project: &str) -> Option<&'static str> {
    let n = name.trim();
    let n = n
        .strip_prefix(project)
        .map(|rest| rest.trim_start_matches([' ', '·', '-', '—', '/']).trim())
        .filter(|rest| !rest.is_empty())
        .unwrap_or(n)
        .to_lowercase();
    const ROLES: &[(&str, &str)] = &[
        ("components", "components"),
        ("composants", "components"),
        ("design system", "design-system"),
        ("icons", "icons"),
        ("icônes", "icons"),
        ("icones", "icons"),
        ("mobile", "mobile"),
        ("tablet", "tablet"),
        ("tablette", "tablet"),
        ("desktop", "desktop"),
        ("ordinateur", "desktop"),
    ];
    ROLES.iter().find(|(label, _)| *label == n).map(|(_, kind)| *kind)
}

/// Most common width of the screens of a page (top-level frames and frames inside sections).
fn common_screen_width(pg: &Page) -> Option<f32> {
    let mut counts: Vec<(f32, usize)> = vec![];
    let mut count = |v: &Value| {
        let is_frame = v.get("children").is_some() || v.get("layout").is_some();
        if let Some(w) = v.get("w").and_then(Value::as_f64).filter(|_| is_frame) {
            let w = w as f32;
            match counts.iter_mut().find(|(cw, _)| (*cw - w).abs() < 0.5) {
                Some(c) => c.1 += 1,
                None => counts.push((w, 1)),
            }
        }
    };
    pg.screens().for_each(&mut count);
    counts.into_iter().max_by_key(|c| c.1).map(|c| c.0)
}

/// Guess the role of an existing page from its name (imports, v1 maquettes).
fn kind_from_name(name: &str) -> Option<&'static str> {
    let n = name.to_lowercase();
    let has = |w: &str| n.contains(w);
    if has("component") || has("composant") {
        Some("components")
    } else if has("design system") || has("design-system") || has("tokens") {
        Some("design-system")
    } else if has("icon") || has("icône") {
        Some("icons")
    } else if has("tablet") || has("tablette") || has("ipad") {
        Some("tablet")
    } else if has("desktop") || has("web") || has("ordinateur") {
        Some("desktop")
    } else if has("mobile") || has("iphone") || has("phone") {
        Some("mobile")
    } else {
        None
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Project {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub variables: Vec<Collection>,
    #[serde(default)]
    pub styles: Styles,
    /// The inspiration images (the Inspiration page, the `brief` tool).
    #[serde(default, skip_serializing_if = "Brief::is_empty")]
    pub brief: Brief,
    #[serde(default, skip_serializing)]
    tokens: Option<TokenSet>,
    pub pages: Vec<Page>,
    #[serde(default)]
    pub next_id: u64,
}

impl Project {
    pub fn new(id: &str, name: &str) -> Project {
        Project {
            id: id.into(),
            name: name.into(),
            variables: vec![],
            styles: Styles::default(),
            brief: Brief::default(),
            tokens: None,
            pages: STANDARD_PAGES
                .iter()
                .enumerate()
                .map(|(i, (kind, name, device))| Page { kind: Some(kind.to_string()), device: *device, ..Page::new(&format!("p{}", i + 1), name) })
                .collect(),
            next_id: STANDARD_PAGES.len() as u64,
        }
    }

    /// Bring a maquette an older Botgma wrote up to date: v1 tokens (colors + typography) become
    /// a variable collection and text styles; component sets lose the purple dashed border Botgma
    /// drew around them (`rules::group_sets` no longer adds it); a stroke given to a set stays;
    /// the Moodboard page becomes the Inspiration page (same id: notes on the page stay;
    /// notes on its layers lose them, as those layers are drawn anew).
    pub fn migrate(&mut self) {
        for pg in self.pages.iter_mut().filter(|pg| pg.kind.as_deref() == Some(OLDER_MOODBOARD)) {
            pg.kind = Some("inspiration".into());
            if pg.name.eq_ignore_ascii_case(OLDER_MOODBOARD) {
                pg.name = "Inspiration".into();
            }
        }
        for set in self.pages.iter_mut().flat_map(Page::screens_mut).filter_map(Value::as_object_mut) {
            if set.contains_key("set") && set.get("stroke").is_some_and(|s| s["color"] == "#9747ff") {
                set.remove("stroke");
            }
        }
        if let Some(t) = self.tokens.take() {
            if !t.colors.is_empty() {
                self.variables.push(Collection {
                    name: "Tokens".into(),
                    modes: vec!["default".into()],
                    vars: t
                        .colors
                        .into_iter()
                        .map(|(k, v)| (k, Value::String(v)))
                        .collect(),
                });
            }
            for (k, v) in t.typography {
                self.styles.text.entry(k).or_insert(v);
            }
        }
    }

    /// Give roles to pages that look like standard ones, give standard pages their English
    /// name and add the missing standard pages. Returns the changes made.
    pub fn ensure_standard_pages(&mut self) -> Vec<String> {
        for pg in self.pages.iter_mut().filter(|pg| pg.kind.is_none()) {
            if let Some(kind) = kind_from_name(&pg.name) {
                pg.kind = Some(kind.to_string());
                let device = standard_page(kind).and_then(|(_, device)| device);
                // Existing screens keep their width: the page adopts the most common one.
                let device = match (device, common_screen_width(pg)) {
                    (Some((_, h)), Some(w)) => Some((w, h)),
                    (d, _) => d,
                };
                pg.device = pg.device.or(device);
            }
        }
        // Standard pages named in French or after the maquette get the English name.
        let mut added = vec![];
        let project = self.name.clone();
        for pg in self.pages.iter_mut() {
            let Some(kind) = pg.kind.clone() else { continue };
            let standard = standard_page(&kind).map(|(name, _)| name);
            if let Some(standard) = standard
                && pg.name != standard
                && plain_role_name(&pg.name, &project) == Some(kind.as_str())
            {
                added.push(format!("renamed \"{}\" to \"{standard}\"", pg.name));
                pg.name = standard.to_string();
            }
        }
        for (kind, ..) in STANDARD_PAGES {
            added.extend(self.ensure_page(kind));
        }
        added
    }

    /// Add the standard page of `kind` if the maquette has none. Returns the change made.
    pub fn ensure_page(&mut self, kind: &str) -> Option<String> {
        if self.pages.iter().any(|pg| pg.kind.as_deref() == Some(kind)) {
            return None;
        }
        let (name, device) = standard_page(kind)?;
        let id = self.new_id("p");
        let page = Page { kind: Some(kind.to_string()), device, ..Page::new(&id, name) };
        // Keep the standard order: insert after the last page of an earlier kind.
        let order = |k: Option<&str>| STANDARD_PAGES.iter().position(|(sk, ..)| Some(*sk) == k).unwrap_or(usize::MAX);
        let mine = order(Some(kind));
        let at = self.pages.iter().rposition(|pg| order(pg.kind.as_deref()) < mine).map(|i| i + 1).unwrap_or(0);
        self.pages.insert(at, page);
        Some(format!("added \"{name}\""))
    }

    pub fn collection_mut(&mut self, name: &str) -> Option<&mut Collection> {
        self.variables
            .iter_mut()
            .find(|c| c.name.eq_ignore_ascii_case(name))
    }

    /// The highest number of the ids `new_id` gives ("n12" layers, "p3" pages) in the maquette.
    fn highest_id(&self) -> u64 {
        fn walk(list: &[Value]) -> u64 {
            list.iter()
                .map(|v| {
                    let own = v.get("id").and_then(Value::as_str).and_then(|id| id.strip_prefix('n')?.parse().ok()).unwrap_or(0);
                    own.max(v.get("children").and_then(Value::as_array).map_or(0, |c| walk(c)))
                })
                .max()
                .unwrap_or(0)
        }
        let pages = self.pages.iter().filter_map(|pg| pg.id.strip_prefix('p')?.parse().ok());
        pages.chain(self.pages.iter().map(|pg| walk(&pg.children))).max().unwrap_or(0)
    }

    pub fn new_id(&mut self, prefix: &str) -> String {
        take_id(&mut self.next_id, prefix)
    }

    pub fn page(&self, id_or_name: Option<&str>) -> Result<&Page, String> {
        Ok(&self.pages[self.page_index(id_or_name)?])
    }

    /// The page by id, name or standard role; the first page without one.
    pub fn page_index(&self, id_or_name: Option<&str>) -> Result<usize, String> {
        match id_or_name {
            None if self.pages.is_empty() => Err("project has no page".into()),
            None => Ok(0),
            Some(k) => self
                .pages
                .iter()
                .position(|p| p.id == k || p.name.eq_ignore_ascii_case(k))
                // A standard page by its role, in English or French ("Composants", "Icônes").
                .or_else(|| {
                    let kind = plain_role_name(k, &self.name)?;
                    self.pages.iter().position(|p| p.kind.as_deref() == Some(kind))
                })
                .ok_or_else(|| format!("page '{k}' not found")),
        }
    }

    /// Page index containing the node.
    pub fn page_of(&self, node_id: &str) -> Option<usize> {
        self.pages
            .iter()
            .position(|p| find_in(&p.children, node_id).is_some())
    }

    pub fn find(&self, node_id: &str) -> Option<&Value> {
        self.pages
            .iter()
            .find_map(|p| find_in(&p.children, node_id))
    }

    pub fn find_mut(&mut self, node_id: &str) -> Option<&mut Value> {
        self.pages
            .iter_mut()
            .find_map(|p| find_in_mut(&mut p.children, node_id))
    }

    /// Children list of a parent: a node id, a page id/name, or None for the given page.
    pub fn children_mut(&mut self, parent: &str) -> Result<&mut Vec<Value>, String> {
        if let Some(i) = self
            .pages
            .iter()
            .position(|p| p.id == parent || p.name.eq_ignore_ascii_case(parent))
        {
            return Ok(&mut self.pages[i].children);
        }
        let node = self
            .find_mut(parent)
            .ok_or_else(|| format!("parent '{parent}' not found"))?;
        let obj = node.as_object_mut().ok_or("bad node")?;
        if obj.contains_key("of") {
            return Err(format!(
                "'{parent}' is a component instance; use overrides or detach it first"
            ));
        }
        let children = obj
            .entry("children")
            .or_insert_with(|| Value::Array(vec![]));
        children
            .as_array_mut()
            .ok_or_else(|| "children is not an array".into())
    }

    /// Remove a node and return it with its former parent id (page id for top level) and index.
    pub fn remove(&mut self, node_id: &str) -> Option<(Value, String, usize)> {
        for p in &mut self.pages {
            if let Some((v, parent, idx)) = remove_in(&mut p.children, node_id, &p.id) {
                return Some((v, parent, idx));
            }
        }
        None
    }

    /// Parent id (or page id) of a node.
    pub fn parent_of(&self, node_id: &str) -> Option<String> {
        fn walk(list: &[Value], parent: &str, id: &str) -> Option<String> {
            for v in list {
                if v.get("id").and_then(Value::as_str) == Some(id) {
                    return Some(parent.to_string());
                }
                if let Some(Value::Array(c)) = v.get("children") {
                    let pid = v.get("id").and_then(Value::as_str).unwrap_or("");
                    if let Some(r) = walk(c, pid, id) {
                        return Some(r);
                    }
                }
            }
            None
        }
        self.pages
            .iter()
            .find_map(|p| walk(&p.children, &p.id, node_id))
    }

    /// Main components grouped by name (variants share a name), plus an entry per id.
    pub fn components(&self) -> BTreeMap<String, Vec<Value>> {
        fn walk(list: &[Value], out: &mut BTreeMap<String, Vec<Value>>) {
            for v in list {
                if let Some(name) = v.get("component").and_then(Value::as_str) {
                    out.entry(name.to_string()).or_default().push(v.clone());
                    if let Some(id) = v.get("id").and_then(Value::as_str) {
                        out.entry(id.to_string()).or_default().push(v.clone());
                    }
                }
                if let Some(Value::Array(c)) = v.get("children") {
                    walk(c, out);
                }
            }
        }
        let mut out = BTreeMap::new();
        for p in &self.pages {
            walk(&p.children, &mut out);
        }
        out
    }

    /// Give fresh ids to a node subtree (used on insert and duplicate).
    pub fn assign_ids(&mut self, v: &mut Value, keep_existing: bool) {
        if let Some(o) = v.as_object_mut() {
            let has = o
                .get("id")
                .and_then(Value::as_str)
                .map(|s| !s.is_empty())
                .unwrap_or(false);
            if !keep_existing || !has {
                let id = self.new_id("n");
                o.insert("id".into(), Value::String(id));
            }
            if let Some(Value::Array(c)) = o.get_mut("children") {
                let mut kids = std::mem::take(c);
                for k in &mut kids {
                    self.assign_ids(k, keep_existing);
                }
                o.insert("children".into(), Value::Array(kids));
            }
        }
    }
}

pub fn find_in<'a>(list: &'a [Value], id: &str) -> Option<&'a Value> {
    for v in list {
        if v.get("id").and_then(Value::as_str) == Some(id) {
            return Some(v);
        }
        if let Some(Value::Array(c)) = v.get("children")
            && let Some(f) = find_in(c, id)
        {
            return Some(f);
        }
    }
    None
}

fn find_in_mut<'a>(list: &'a mut [Value], id: &str) -> Option<&'a mut Value> {
    for v in list.iter_mut() {
        if v.get("id").and_then(Value::as_str) == Some(id) {
            return Some(v);
        }
        if let Some(Value::Array(c)) = v.get_mut("children")
            && let Some(f) = find_in_mut(c, id)
        {
            return Some(f);
        }
    }
    None
}

fn remove_in(list: &mut Vec<Value>, id: &str, parent: &str) -> Option<(Value, String, usize)> {
    if let Some(i) = list
        .iter()
        .position(|v| v.get("id").and_then(Value::as_str) == Some(id))
    {
        return Some((list.remove(i), parent.to_string(), i));
    }
    for v in list.iter_mut() {
        let pid = v
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if let Some(Value::Array(c)) = v.get_mut("children")
            && let Some(r) = remove_in(c, id, &pid)
        {
            return Some(r);
        }
    }
    None
}

// ---------------------------------------------------------------------------------------------

/// Storage. Each project's maquette lives in its folder, `<project>/botgma/` (`maquette.json`,
/// `pages/<page>.json`, `assets/`, `exports/`), versioned with the project; `config.json` lists
/// the project folders. Machine state stays in `root` (~/.botgma): undo history, Figma cache and
/// token, viewer state, thumbnails, the shared `fonts/`, the `.fig` `inbox/` and the maquettes'
/// locks. Projects are cached in memory and re-read only when their files change.
#[derive(Clone)]
pub struct Store {
    pub root: PathBuf,
    /// Where new projects are made (`<workspace>/<name>/botgma/`), and where maquettes of the
    /// older layout (one folder of maquettes) are still found.
    workspace: Arc<RwLock<PathBuf>>,
    cache: Arc<Mutex<HashMap<String, Cached>>>,
    /// config.json with its mtime: every path lookup reads the registry in it.
    config: Arc<Mutex<(u128, Map<String, Value>)>>,
    /// The project this process last made active (an agent's session): it wins over the
    /// project of the folder the agent was started in.
    chosen: Arc<Mutex<Option<String>>>,
    /// The page of each maquette this process's session worked on last: its calls without a
    /// `page` go there, whatever the app shows.
    session_pages: Arc<Mutex<HashMap<String, String>>>,
}

/// A project as read, with the stamp of its files then.
type Cached = (Stamp, Arc<Project>);

/// On-disk project header (pages without their nodes).
#[derive(Serialize, Deserialize)]
struct Meta {
    id: String,
    name: String,
    #[serde(default)]
    variables: Vec<Collection>,
    #[serde(default)]
    styles: Styles,
    #[serde(default, skip_serializing_if = "Brief::is_empty")]
    brief: Brief,
    pages: Vec<PageMeta>,
    #[serde(default)]
    next_id: u64,
}

#[derive(Serialize, Deserialize)]
struct PageMeta {
    id: String,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    background: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    modes: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    device: Option<DeviceSize>,
}

#[derive(Serialize, Deserialize, Default)]
struct PageFile {
    #[serde(default)]
    children: Vec<Value>,
}

/// [`PageFile`] to write, without copying the layers.
#[derive(Serialize)]
struct PageFileRef<'a> {
    children: &'a [Value],
}

const META_FILE: &str = "maquette.json";
/// The maquette's folder in a project folder.
pub const MAQUETTE_DIR: &str = "botgma";

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// File-safe id of a name ("My App" → "my-app"), "project" when nothing is left.
pub fn slug(name: &str) -> String {
    let s = crate::tokens_export::slug(name);
    if s.is_empty() { "project".into() } else { s }
}

/// Writes a file whole, then renames it into place: a reader never sees half of it. The
/// temporary name is unique to this write, so two threads or processes never share one.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!(".{name}.{}-{n}.tmp", std::process::id()));
    let done = fs::write(&tmp, data).and_then(|()| fs::rename(&tmp, path));
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done.map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Most lists and objects one in the other in a layer, about two a level of layers: `serde_json`
/// reads back 127, those of the files that hold the layer included.
const MAX_NESTING: usize = 120;

/// How many lists and objects of `v` are one in the other.
fn nesting(v: &Value) -> usize {
    match v {
        Value::Array(list) => 1 + list.iter().map(nesting).max().unwrap_or(0),
        Value::Object(o) => 1 + o.values().map(nesting).max().unwrap_or(0),
        _ => 0,
    }
}

/// The file of page `id` in a maquette's `pages/` folder; an error for an id that would leave it.
fn page_file(pages_dir: &Path, id: &str) -> Result<PathBuf, String> {
    safe_name(id).map(|id| pages_dir.join(format!("{id}.json"))).ok_or_else(|| format!("bad page id '{id}'"))
}

/// A new id from a maquette's counter ([`Project::new_id`]), for code that holds its pages
/// mutably while it makes layers: `take_id(&mut p.next_id, "n")`.
pub(crate) fn take_id(next_id: &mut u64, prefix: &str) -> String {
    *next_id += 1;
    format!("{prefix}{next_id}")
}

/// The next free id with this prefix after the `used` ones: "a3", "r2"…
pub(crate) fn next_id<'a>(prefix: char, used: impl Iterator<Item = &'a str>) -> String {
    let max = used.filter_map(|id| id.strip_prefix(prefix)?.parse::<u64>().ok()).max().unwrap_or(0);
    format!("{prefix}{}", max + 1)
}

/// A file or folder name that stays inside its folder (ids of projects and pages, asset files).
pub(crate) fn safe_name(f: &str) -> Option<&str> {
    (!f.is_empty() && !f.contains(['/', '\\']) && !f.contains("..") && !f.starts_with('.')).then_some(f)
}

/// The file name of an image reference "asset:<file>", None when it would leave the assets folder.
pub(crate) fn asset_file(src: &str) -> Option<&str> {
    src.strip_prefix("asset:").and_then(safe_name)
}

/// Moves a folder, copying it when `to` is on another volume (a rename cannot cross one). The
/// original is removed only once the whole copy is made.
fn move_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    match fs::rename(from, to) {
        Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {}
        done => return done,
    }
    if let Err(e) = copy_dir(from, to) {
        let _ = fs::remove_dir_all(to);
        return Err(e);
    }
    fs::remove_dir_all(from)
}

/// Copies files and folders; a link or anything else stops the copy rather than be lost.
fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)? {
        let e = e?;
        let ty = e.file_type()?;
        if ty.is_dir() {
            copy_dir(&e.path(), &to.join(e.file_name()))?;
        } else if ty.is_file() {
            fs::copy(e.path(), to.join(e.file_name()))?;
        } else {
            return Err(std::io::Error::other(format!("{} is not a file or a folder", e.path().display())));
        }
    }
    Ok(())
}

/// The modification time (ns) and size of a file; zeros when it is missing.
type FileStat = (u128, u64);

fn file_stat(path: &Path) -> FileStat {
    let Ok(m) = fs::metadata(path) else { return (0, 0) };
    let at = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
    (at, m.len())
}

/// What a maquette's files look like on disk, to tell when they change (a default stamp without
/// maquette.json): maquette.json and each page file, by time and size, and the pages folder,
/// whose time moves when a page file is added or removed. A page file written over in place (an
/// editor, a script) moves only its own time; the size tells apart two writes within one tick of
/// a coarse clock (a second on some file systems).
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub(crate) struct Stamp {
    meta: FileStat,
    pages_dir: u128,
    /// Page id → its file.
    pages: BTreeMap<String, FileStat>,
}

impl Stamp {
    fn of(meta: &Path) -> Stamp {
        let stat = file_stat(meta);
        if stat == (0, 0) {
            return Stamp::default();
        }
        let dir = meta.with_file_name("pages");
        let pages = fs::read_dir(&dir).into_iter().flatten().flatten().filter_map(|e| {
            let name = e.file_name();
            // Not the temporary files of `write_atomic` (".p1.json.….tmp").
            let id = name.to_str()?.strip_suffix(".json").filter(|id| !id.starts_with('.'))?.to_string();
            Some((id, file_stat(&e.path())))
        });
        Stamp { meta: stat, pages_dir: mtime(&dir), pages: pages.collect() }
    }

    /// The last change (ns since the epoch), 0 without maquette.json.
    fn newest(&self) -> u128 {
        self.pages.values().map(|(at, _)| *at).chain([self.meta.0, self.pages_dir]).max().unwrap_or(0)
    }

    /// Whether page `id`'s file is the same in both stamps (and there).
    fn same_page(&self, other: &Stamp, id: &str) -> bool {
        self.pages.get(id).is_some_and(|f| other.pages.get(id) == Some(f))
    }
}

/// How long a change of a maquette or of config.json waits for another process to finish its own.
const LOCK_WAIT: Duration = Duration::from_secs(10);

/// How long a change of state.json waits: the app's main thread writes it (the selection), and
/// it goes on without the lock rather than freeze the window.
const STATE_LOCK_WAIT: Duration = Duration::from_millis(200);

thread_local! {
    /// The locks this thread holds (maquettes, machine files), with how many guards share each:
    /// a save inside [`Store::edit`] takes the lock its caller holds.
    static HELD: RefCell<HashMap<PathBuf, usize>> = RefCell::default();
}

/// An advisory lock on a maquette ([`Store::lock`]) or a machine file, held until dropped.
pub struct Lock {
    path: PathBuf,
    /// The locked file, kept by the outermost guard of the thread: closing it releases the lock.
    _file: Option<fs::File>,
    /// A lock belongs to the thread that took it.
    _thread: PhantomData<*const ()>,
}

impl Drop for Lock {
    fn drop(&mut self) {
        HELD.with_borrow_mut(|held| {
            if let Some(n) = held.get_mut(&self.path) {
                *n -= 1;
                if *n == 0 {
                    held.remove(&self.path);
                }
            }
        });
    }
}

pub(crate) fn mtime(path: &Path) -> u128 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

pub(crate) fn pretty<T: Serialize + ?Sized>(v: &T) -> Result<Vec<u8>, String> {
    let mut out = serde_json::to_vec_pretty(v).map_err(|e| e.to_string())?;
    out.push(b'\n');
    Ok(out)
}

/// An advisory lock on `path` (`what` names it in errors): it waits for another process to let
/// it go (up to `wait`); a thread already holding it gets it again.
fn lock_file(path: PathBuf, what: &str, wait: Duration) -> Result<Lock, String> {
    let lock = |file| Lock { path: path.clone(), _file: file, _thread: PhantomData };
    if HELD.with_borrow_mut(|held| held.get_mut(&path).map(|n| *n += 1).is_some()) {
        return Ok(lock(None));
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    let file = fs::OpenOptions::new().create(true).truncate(false).write(true).open(&path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let (start, mut nap) = (Instant::now(), Duration::from_millis(5));
    loop {
        match file.try_lock() {
            Ok(()) => break,
            Err(fs::TryLockError::WouldBlock) if start.elapsed() < wait => {
                std::thread::sleep(nap);
                nap = (nap * 2).min(Duration::from_millis(80));
            }
            Err(fs::TryLockError::WouldBlock) => {
                return Err(format!("{what} is busy: another Botgma process has been changing it for {} s, try again", wait.as_secs_f32()));
            }
            Err(fs::TryLockError::Error(e)) => return Err(format!("cannot lock {}: {e}", path.display())),
        }
    }
    HELD.with_borrow_mut(|held| held.insert(path.clone(), 1));
    Ok(lock(Some(file)))
}

/// The project folders of config.json (id → folder).
fn registry_in(cfg: &Map<String, Value>) -> BTreeMap<String, PathBuf> {
    cfg.get("projects")
        .and_then(Value::as_object)
        .map(|o| o.iter().filter_map(|(id, path)| Some((id.clone(), PathBuf::from(path.as_str()?)))).collect())
        .unwrap_or_default()
}

/// A JSON object file of machine state; empty when it is missing or not an object.
fn read_object(path: &Path) -> Map<String, Value> {
    read_object_to_change(path).unwrap_or_default()
}

/// A JSON object file about to be changed: empty only when it is missing. A file that cannot be
/// read or is not a JSON object is an error, so it is never replaced by one of a single key.
fn read_object_to_change(path: &Path) -> Result<Map<String, Value>, String> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    match serde_json::from_slice(&bytes) {
        Ok(Value::Object(m)) => Ok(m),
        _ => Err(format!("{} is not a JSON object: fix or delete it (left as is)", path.display())),
    }
}

impl Store {
    /// `root`: machine state. The workspace comes from BOTGMA_WORKSPACE, then
    /// <root>/config.json, then a default.
    pub fn open(root: PathBuf) -> Store {
        let configured = crate::env_var("WORKSPACE")
            .map(PathBuf::from)
            .or_else(|| {
                read_object(&root.join("config.json")).get("workspace").and_then(Value::as_str).map(shellexpand)
            });
        let workspace = configured.unwrap_or_else(|| {
            if crate::env_var("DATA").is_some() {
                root.join("workspace")
            } else {
                shellexpand("~/Maquettes")
            }
        });
        let store = Store::open_at(root, workspace);
        store.migrate_legacy();
        store
    }

    /// Explicit machine dir and workspace (tests, tools).
    pub fn open_at(root: PathBuf, workspace: PathBuf) -> Store {
        for d in ["history", "trash", "figma-cache", "thumbs", "fonts", "inbox"] {
            let _ = fs::create_dir_all(root.join(d));
        }
        let store = Store {
            root,
            workspace: Arc::new(RwLock::new(workspace)),
            cache: Arc::new(Mutex::new(HashMap::new())),
            config: Arc::new(Mutex::new((0, Map::new()))),
            chosen: Arc::new(Mutex::new(None)),
            session_pages: Arc::new(Mutex::new(HashMap::new())),
        };
        store.prepare_workspace();
        store
    }

    pub fn workspace(&self) -> PathBuf {
        self.workspace.read().unwrap().clone()
    }

    /// Machine settings (<root>/config.json): `workspace`, `projects`.
    pub fn config(&self) -> Map<String, Value> {
        self.with_config(Map::clone)
    }

    /// `f` of config.json, read again only when it changed: path lookups read it many times.
    fn with_config<T>(&self, f: impl FnOnce(&Map<String, Value>) -> T) -> T {
        let path = self.root.join("config.json");
        let m = mtime(&path);
        let mut cached = self.config.lock().unwrap();
        if m == 0 || cached.0 != m {
            *cached = (m, read_object(&path));
        }
        f(&cached.1)
    }

    pub fn set_config(&self, key: &str, value: Value) -> Result<(), String> {
        self.change_config(|cfg| {
            cfg.insert(key.into(), value);
        })
    }

    /// Change config.json as one step no other process interleaves with: under its lock, from
    /// the file as it is on disk. A config.json that is not a JSON object is left as is.
    fn change_config<T>(&self, f: impl FnOnce(&mut Map<String, Value>) -> T) -> Result<T, String> {
        let _lock = self.machine_lock("config.json", LOCK_WAIT)?;
        let path = self.root.join("config.json");
        let mut cfg = read_object_to_change(&path)?;
        let out = f(&mut cfg);
        write_atomic(&path, &pretty(&cfg)?)?;
        *self.config.lock().unwrap() = (mtime(&path), cfg);
        Ok(out)
    }

    /// Change the folder where new projects are made (created if needed) and remember it.
    pub fn set_workspace(&self, path: &Path) -> Result<(), String> {
        fs::create_dir_all(path).map_err(|e| format!("cannot create {}: {e}", path.display()))?;
        let path = path.canonicalize().map_err(|e| e.to_string())?;
        self.set_config("workspace", Value::String(path.to_string_lossy().into_owned()))?;
        *self.workspace.write().unwrap() = path;
        self.cache.lock().unwrap().clear();
        self.prepare_workspace();
        Ok(())
    }

    fn prepare_workspace(&self) {
        let _ = fs::create_dir_all(self.workspace());
    }

    /// v1 stored projects as <data dir>/projects/<id>.json with shared assets.
    fn migrate_legacy(&self) {
        let legacy = self.root.join("projects");
        let Ok(rd) = fs::read_dir(&legacy) else {
            return;
        };
        for e in rd.flatten() {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            let Ok(mut p) = fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|b| serde_json::from_slice::<Project>(&b).map_err(|e| e.to_string()))
            else {
                continue;
            };
            p.migrate();
            if !self.exists(&p.id) && self.write(&p).is_ok() {
                // Copy the images this project uses.
                let json = serde_json::to_string(&p.pages).unwrap_or_default();
                for part in json.split("asset:").skip(1) {
                    let file: String = part
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '.')
                        .collect();
                    let from = self.root.join("assets").join(&file);
                    if from.exists() {
                        let _ = fs::create_dir_all(self.project_assets(&p.id));
                        let _ = fs::copy(&from, self.project_assets(&p.id).join(&file));
                    }
                }
            }
            let done = self.root.join("legacy-projects");
            let _ = fs::create_dir_all(&done);
            let _ = fs::rename(&path, done.join(path.file_name().unwrap()));
        }
        // Fonts installed in the folder of maquettes are shared by every project now.
        if let Ok(rd) = fs::read_dir(self.workspace().join("fonts")) {
            for e in rd.flatten() {
                let dest = self.fonts_dir().join(e.file_name());
                if !dest.exists() {
                    let _ = fs::copy(e.path(), dest);
                }
            }
        }
    }

    /// The project folders Botgma knows (id → folder), from <root>/config.json `projects`.
    fn registry(&self) -> BTreeMap<String, PathBuf> {
        self.with_config(registry_in)
    }

    /// The folder registered for project `id`, without copying the registry.
    fn registered(&self, id: &str) -> Option<PathBuf> {
        self.with_config(|c| c.get("projects")?.get(id)?.as_str().map(PathBuf::from))
    }

    /// Change the project list as one step (`change_config`): another process adding or
    /// forgetting a project at the same time keeps its change.
    fn change_registry<T>(&self, f: impl FnOnce(&mut BTreeMap<String, PathBuf>) -> T) -> Result<T, String> {
        self.change_config(|cfg| {
            let mut reg = registry_in(cfg);
            let out = f(&mut reg);
            let map: Map<String, Value> = reg.into_iter().map(|(id, p)| (id, Value::String(p.to_string_lossy().into_owned()))).collect();
            cfg.insert("projects".into(), Value::Object(map));
            out
        })
    }

    /// The folder of a project (its code, its README…), holding the maquette in `botgma/`. None
    /// for a maquette of the older layout (a folder of its own among other maquettes).
    pub fn project_folder(&self, id: &str) -> Option<PathBuf> {
        let folder = self.registered(id)?;
        (!folder.join(META_FILE).exists() || folder.join(MAQUETTE_DIR).join(META_FILE).exists()).then_some(folder)
    }

    /// Where the project's work happens (agents start there, the app lists it): its project
    /// folder, or for a maquette of the older layout, the maquette's own folder.
    pub fn work_folder(&self, id: &str) -> PathBuf {
        self.project_folder(id).unwrap_or_else(|| self.project_dir(id))
    }

    /// The maquette's folder: `<project>/botgma/` (or, older layout, the maquette's own folder).
    /// An id that would leave the folder of maquettes (`safe_name`) gets a folder that is never
    /// made: nothing is read or written outside.
    pub fn project_dir(&self, id: &str) -> PathBuf {
        if safe_name(id).is_none() {
            return self.root.join("invalid-maquette-id");
        }
        match self.registered(id) {
            Some(folder) if folder.join(META_FILE).exists() && !folder.join(MAQUETTE_DIR).join(META_FILE).exists() => folder,
            Some(folder) => folder.join(MAQUETTE_DIR),
            None => self.workspace().join(id),
        }
    }
    fn meta_path(&self, id: &str) -> PathBuf {
        self.project_dir(id).join(META_FILE)
    }
    pub fn project_assets(&self, id: &str) -> PathBuf {
        self.project_dir(id).join("assets")
    }
    pub fn exports_dir(&self, id: &str) -> PathBuf {
        self.project_dir(id).join("exports")
    }
    /// Where fonts are installed (shared by every project).
    pub fn fonts_dir(&self) -> PathBuf {
        self.root.join("fonts")
    }
    /// Font folders: the shared one, then the older folder of maquettes'.
    pub fn font_dirs(&self) -> Vec<PathBuf> {
        vec![self.fonts_dir(), self.workspace().join("fonts")]
    }

    /// Where `.fig` files dropped while the app runs are imported from.
    pub fn inbox_dir(&self) -> PathBuf {
        self.root.join("inbox")
    }

    /// What Botgma keeps about agents' sessions (when each last heard of the user's notes).
    pub fn sessions_dir(&self) -> PathBuf {
        self.root.join("sessions")
    }

    /// Maquette ids with their last modification time (ms), most recent first: the project
    /// folders Botgma knows, and the maquettes of the older layout in the workspace folder.
    pub fn ids(&self) -> Vec<(String, u64)> {
        let mut out: Vec<(String, u64)> = self.stamps().into_iter().map(|(id, _, s)| (id, (s.newest() / 1_000_000) as u64)).collect();
        out.sort_by_key(|(_, m)| std::cmp::Reverse(*m));
        out
    }

    /// When the files of maquette `id` last changed (ms, as [`Store::ids`] gives it); None when
    /// it has none.
    pub fn updated(&self, id: &str) -> Option<u64> {
        Some(Stamp::of(&self.meta_path(id))).filter(|s| *s != Stamp::default()).map(|s| (s.newest() / 1_000_000) as u64)
    }

    /// [`Store::ids`]' maquettes with their folder and the stamp of their files, to tell which
    /// changed.
    pub(crate) fn stamps(&self) -> Vec<(String, PathBuf, Stamp)> {
        let registry = self.registry();
        let stamped = |id: String, dir: PathBuf| Some(Stamp::of(&dir.join(META_FILE))).filter(|s| *s != Stamp::default()).map(|s| (id, dir, s));
        let mut out: Vec<(String, PathBuf, Stamp)> = registry.keys().filter_map(|id| stamped(id.clone(), self.project_dir(id))).collect();
        for e in fs::read_dir(self.workspace()).into_iter().flatten().flatten() {
            let id = e.file_name().to_string_lossy().into_owned();
            if !registry.contains_key(&id)
                && let Some(found) = stamped(id, e.path())
            {
                out.push(found);
            }
        }
        out
    }

    /// The project whose folder holds `dir` (the deepest one): an agent started in a project's
    /// folder, or in a worktree of its repository, works on its maquette.
    pub fn project_at(&self, dir: &Path) -> Option<String> {
        let dir = dir.canonicalize().ok()?;
        let holding = |dir: &Path| {
            self.registry()
                .into_iter()
                .filter(|(id, folder)| dir.starts_with(folder) && self.exists(id))
                .max_by_key(|(_, folder)| folder.components().count())
                .map(|(id, _)| id)
        };
        // A worktree's folder, there or not in the main checkout (made on its branch), is in the
        // main checkout's project.
        holding(&dir).or_else(|| holding(&crate::git::main_checkout_path(&dir)?))
    }

    /// A free id for a new maquette: its name as a slug, numbered when taken.
    fn free_id(&self, name: &str, registry: &BTreeMap<String, PathBuf>) -> String {
        let base = slug(name);
        let mut id = base.clone();
        let mut n = 2;
        // Taken by a project, or by a maquette of the older layout.
        while registry.contains_key(&id) || self.workspace().join(&id).join(META_FILE).exists() {
            id = format!("{base}-{n}");
            n += 1;
        }
        id
    }

    /// Opens a project folder, new or existing (a code repository, an empty folder): its
    /// maquette is `<folder>/botgma/`, made with the brief templates when missing; a worktree of a
    /// repository opens the main checkout's. The folder's own files are never changed. Returns
    /// the project.
    pub fn open_folder(&self, folder: &Path) -> Result<Project, String> {
        fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
        let mut folder = folder.canonicalize().map_err(|e| format!("{}: {e}", folder.display()))?;
        // A worktree of a repository shares the main checkout's maquette: one per project (a
        // worktree opened as a project of its own before keeps it).
        if !self.registry().values().any(|f| *f == folder)
            && let Some(main) = crate::git::in_main_checkout(&folder)
        {
            folder = main;
        }
        // A project's botgma/ folder stands for the project.
        if folder.file_name().is_some_and(|n| n == MAQUETTE_DIR)
            && folder.join(META_FILE).exists()
            && let Some(parent) = folder.parent()
        {
            folder = parent.to_path_buf();
        }
        // The older layout: the folder of maquettes itself, or one of its maquettes (already
        // listed under its folder name, so a second id would show the same files twice).
        let workspace = self.workspace().canonicalize().unwrap_or_else(|_| self.workspace());
        if folder == workspace {
            return Err(format!(
                "{} is Botgma's folder of maquettes: open one of its maquettes, or a project's folder",
                folder.display()
            ));
        }
        if folder.parent() == Some(workspace.as_path())
            && folder.join(META_FILE).exists()
            && let Some(id) = folder.file_name().map(|n| n.to_string_lossy().into_owned())
            && !self.registry().contains_key(&id)
        {
            return self.load(&id);
        }
        let opened = |store: &Self| store.registry().into_iter().find(|(_, p)| *p == folder).map(|(id, _)| id).filter(|id| store.exists(id));
        if let Some(id) = opened(self) {
            return self.load(&id);
        }
        // Registering the folder and making its maquette is one step: the app and an agent that
        // open it together get one maquette.
        let _registering = self.machine_lock("config.json", LOCK_WAIT)?;
        if let Some(id) = opened(self) {
            return self.load(&id);
        }
        let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Project".into());
        let (id, dropped) = self.change_registry(|reg| {
            // A new id, never the one of a maquette gone from this folder (its undo history).
            let id = self.free_id(&name, reg);
            let dropped: BTreeMap<String, PathBuf> = reg.iter().filter(|(_, p)| **p == folder).map(|(id, p)| (id.clone(), p.clone())).collect();
            reg.retain(|_, p| *p != folder);
            reg.insert(id.clone(), folder.clone());
            (id, dropped)
        })?;
        if self.exists(&id) {
            // A maquette that does not load stays out of the list.
            return self.load(&id).map_err(|e| {
                let undone = self.change_registry(|reg| {
                    reg.remove(&id);
                    reg.extend(dropped);
                });
                match undone {
                    Err(err) => format!("{e} (and it stays in the list of mockups: {err})"),
                    Ok(()) => e,
                }
            });
        }
        let p = Project::new(&id, &name);
        self.write(&p)?;
        crate::project_docs::seed(self, &p.id)?;
        Ok(p)
    }

    pub fn list(&self) -> Vec<(Arc<Project>, u64)> {
        self.ids()
            .into_iter()
            .filter_map(|(id, m)| self.load_shared(&id).ok().map(|p| (p, m)))
            .collect()
    }

    pub fn exists(&self, id: &str) -> bool {
        self.meta_path(id).exists()
    }

    /// Read-only access without copying the project.
    pub fn load_shared(&self, id: &str) -> Result<Arc<Project>, String> {
        let meta_path = self.meta_path(id);
        if !meta_path.exists() {
            // Accept a maquette name as well as an id.
            let by_name = self.ids().into_iter().find_map(|(pid, _)| {
                self.load_shared(&pid)
                    .ok()
                    .filter(|p| p.name.eq_ignore_ascii_case(id))
            });
            return by_name
                .ok_or_else(|| format!("maquette '{id}' not found (use projects action=list)"));
        }
        let m = Stamp::of(&meta_path);
        let previous = self.cache.lock().unwrap().get(id).cloned();
        if let Some((cm, p)) = &previous
            && *cm == m
        {
            return Ok(p.clone());
        }
        let bytes = fs::read(&meta_path).map_err(|e| e.to_string())?;
        let meta: Meta = serde_json::from_slice(&bytes)
            .map_err(|e| format!("corrupt {}: {e}", meta_path.display()))?;
        let mut pages = vec![];
        let pages_dir = meta_path.with_file_name("pages");
        for pm in meta.pages {
            let file = page_file(&pages_dir, &pm.id).map_err(|e| format!("corrupt {}: {e}", meta_path.display()))?;
            // A page whose file did not change keeps its layers from the copy in memory: one
            // page changed does not parse all the others again.
            let unchanged = previous
                .as_ref()
                .filter(|(cm, _)| cm.same_page(&m, &pm.id))
                .and_then(|(_, p)| p.pages.iter().find(|pg| pg.id == pm.id))
                .map(|pg| pg.children.clone());
            let children = match unchanged {
                Some(children) => children,
                None => match fs::read(&file) {
                    Ok(b) => serde_json::from_slice::<PageFile>(&b).map_err(|e| format!("corrupt {}: {e}", file.display()))?.children,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
                    // Not an empty page: saving it so would lose its layers.
                    Err(e) => return Err(format!("cannot read {}: {e}", file.display())),
                },
            };
            pages.push(Page {
                id: pm.id,
                name: pm.name,
                background: pm.background,
                modes: pm.modes,
                kind: pm.kind,
                device: pm.device,
                children,
            });
        }
        let mut p = Project {
            id: id.to_string(),
            name: meta.name,
            variables: meta.variables,
            styles: meta.styles,
            brief: meta.brief,
            tokens: None,
            pages,
            next_id: meta.next_id,
        };
        p.migrate();
        // A git merge brings layers made elsewhere, or maquette.json lost its counter.
        p.next_id = p.next_id.max(p.highest_id());
        let m = if self.move_older_brief(&mut p, &m) { Stamp::of(&meta_path) } else { m };
        let p = Arc::new(p);
        self.cache
            .lock()
            .unwrap()
            .insert(id.to_string(), (m, p.clone()));
        Ok(p)
    }

    /// The brief fields an older Botgma kept in maquette.json (goal, flows, mood, colors…) go to
    /// the end of project.md, once, then leave maquette.json and the saved alternatives (so that
    /// switching to one later brings none back). When project.md cannot be written, they stay
    /// where they are: nothing is lost; when the maquette changed since it was read (`read_at`),
    /// nothing is written: the next load moves them. Returns whether maquette.json was
    /// rewritten.
    fn move_older_brief(&self, p: &mut Project, read_at: &Stamp) -> bool {
        use crate::project_docs::{self, Edit, FILE};
        if p.brief.older_text().is_none() {
            return false;
        }
        // Under the maquette's lock, from the maquette as read: another process saving
        // meanwhile would otherwise lose its change, or get the section twice. Not waited for:
        // a read never waits on another process's edit, the next load moves them.
        let Ok(_lock) = self.lock_waiting(&p.id, Duration::ZERO) else { return false };
        if Stamp::of(&self.meta_path(&p.id)) != *read_at {
            return false;
        }
        let (current, mut saved) = crate::versions::saved(self, &p.id);
        let doc = project_docs::file(self, &p.id, FILE).and_then(|f| std::fs::read_to_string(f).map_err(|e| e.to_string()));
        let doc = doc.unwrap_or_default().replace("\r\n", "\n");
        // One section per distinct brief (alternatives often hold a copy of the default's).
        let mut briefs: Vec<(String, Vec<String>)> = vec![];
        for (id, v) in std::iter::once((current, &*p)).chain(saved.iter().map(|(id, v)| (*id, v))) {
            let Some(text) = v.brief.older_text() else { continue };
            match briefs.iter_mut().find(|(t, _)| *t == text) {
                Some((_, versions)) => versions.push(crate::versions::label(id)),
                None => briefs.push((text, vec![crate::versions::label(id)])),
            }
        }
        let sections: Vec<String> = briefs
            .iter()
            .map(|(text, versions)| older_brief_section(&versions.join(", "), text))
            // Already there: another app moved it.
            .filter(|section| !doc.contains(section))
            .collect();
        if !sections.is_empty() && project_docs::edit(self, &p.id, FILE, &sections.join("\n\n"), Edit::Append).is_err() {
            return false;
        }
        for (id, v) in &mut saved {
            if v.brief.older_text().is_some() {
                v.brief.clear_older();
                // A version that cannot be written keeps them: its next opening adds them again.
                let _ = crate::versions::resave(self, &p.id, *id, v);
            }
        }
        p.brief.clear_older();
        // Only maquette.json: a page this load could not read must not be written over empty.
        self.write_meta(p).is_ok()
    }

    /// Editable copy of a project.
    pub fn load(&self, id: &str) -> Result<Project, String> {
        Ok((*self.load_shared(id)?).clone())
    }

    /// The maquette's advisory lock, held until the guard is dropped: the app and the agents'
    /// MCP servers are separate processes changing the same files, so each read → change →
    /// write of a maquette, its notes or its versions happens under it. It waits for another
    /// process to finish its change (up to [`LOCK_WAIT`]); a thread already holding it gets it
    /// again. The file is in Botgma's machine folder (`locks/<id>.lock`), never in the
    /// project's repository. `id` may be the maquette's name: one lock per maquette.
    pub fn lock(&self, id: &str) -> Result<Lock, String> {
        self.lock_waiting(id, LOCK_WAIT)
    }

    /// [`Store::lock`], waiting `wait` at most for another process to let it go.
    fn lock_waiting(&self, id: &str, wait: Duration) -> Result<Lock, String> {
        // A name locks its maquette's id; a maquette being created has no file to resolve yet.
        let resolved = if self.meta_path(id).exists() { None } else { self.load_shared(id).ok().map(|p| p.id.clone()) };
        let id = resolved.as_deref().unwrap_or(id);
        let name = safe_name(id).ok_or_else(|| format!("bad maquette id '{id}'"))?;
        lock_file(self.root.join("locks").join(format!("{name}.lock")), &format!("maquette '{id}'"), wait)
    }

    /// The lock of a machine file (`config.json`, `state.json`) that the app and every MCP server
    /// change: a name with a leading dot, which no maquette's lock can have (`safe_name`).
    fn machine_lock(&self, file: &str, wait: Duration) -> Result<Lock, String> {
        lock_file(self.root.join("locks").join(format!(".{file}.lock")), &format!("Botgma's {file}"), wait)
    }

    /// Change a maquette as one step no other process interleaves with: under its [`Lock`], read
    /// it as it is on disk, apply `f`, save (with an undo step). Nothing is saved when `f` fails.
    pub fn edit<T>(&self, id: &str, f: impl FnOnce(&mut Project) -> Result<T, String>) -> Result<T, String> {
        let _lock = self.lock(id)?;
        let mut p = self.load(id)?;
        let out = f(&mut p)?;
        self.save_owned(p)?;
        Ok(out)
    }

    /// Save, recording an undo step (a patch of what changed, not a full copy).
    pub fn save(&self, p: &Project) -> Result<(), String> {
        self.save_owned(p.clone())
    }

    /// [`Store::save`] of a maquette the store keeps as it is, without copying it.
    fn save_owned(&self, p: Project) -> Result<(), String> {
        let _lock = self.lock(&p.id)?;
        if let Ok(prev) = self.load_shared(&p.id)
            && let Some(patch) = history::diff(&prev, &p)
        {
            self.push_history(&p.id, "undo", &patch)?;
            self.clear_history(&p.id, "redo");
        }
        self.write_owned(p)
    }

    /// A new project: the folder `<workspace>/<name>/` (numbered when taken) with its maquette,
    /// named `name`.
    pub fn create(&self, name: &str) -> Result<Project, String> {
        let base = slug(name);
        let mut folder = self.workspace().join(&base);
        let mut n = 2;
        while folder.exists() {
            folder = self.workspace().join(format!("{base}-{n}"));
            n += 1;
        }
        let mut p = self.open_folder(&folder)?;
        if p.name != name {
            p.name = name.to_string();
            self.write(&p)?;
        }
        Ok(p)
    }

    /// Copy a maquette (layers, variables, styles and images) under a new name.
    pub fn duplicate(&self, id: &str, name: &str) -> Result<Project, String> {
        let src = self.load(id)?;
        let mut copy = self.create(name)?;
        let new_id = copy.id.clone();
        copy = Project {
            id: new_id.clone(),
            name: name.to_string(),
            ..src
        };
        self.write(&copy)?;
        for folder in crate::project_docs::folders(self, id)? {
            crate::project_docs::create_folder(self, &new_id, &folder)?;
        }
        for doc in crate::project_docs::list(self, id)? {
            crate::project_docs::write(self, &new_id, &doc.name, &doc.text)?;
        }
        if let Ok(rd) = fs::read_dir(self.project_assets(id)) {
            let _ = fs::create_dir_all(self.project_assets(&new_id));
            for e in rd.flatten() {
                let _ = fs::copy(e.path(), self.project_assets(&new_id).join(e.file_name()));
            }
        }
        Ok(copy)
    }

    /// Write without recording history. Only pages that changed are rewritten; the meta
    /// file is written last and acts as the version stamp.
    pub fn write(&self, p: &Project) -> Result<(), String> {
        self.write_owned(p.clone())
    }

    /// [`Store::write`] of a maquette the store keeps as it is, without copying it.
    fn write_owned(&self, p: Project) -> Result<(), String> {
        let _lock = self.lock(&p.id)?;
        let dir = self.project_dir(&p.id);
        let pages_dir = dir.join("pages");
        fs::create_dir_all(&pages_dir).map_err(|e| e.to_string())?;
        let previous = self
            .cache
            .lock()
            .unwrap()
            .get(&p.id)
            .map(|(_, p)| p.clone());
        let changed = |pg: &Page| {
            !previous.as_ref().and_then(|prev| prev.pages.iter().find(|x| x.id == pg.id)).is_some_and(|x| x.children == pg.children)
        };
        let changed: Vec<bool> = p.pages.iter().map(changed).collect();
        for (pg, _) in p.pages.iter().zip(&changed).filter(|(_, changed)| **changed) {
            if pg.children.iter().any(|c| nesting(c) > MAX_NESTING) {
                return Err(format!("page \"{}\": too many layers one in the other (about {} at most), nothing written", pg.name, MAX_NESTING / 2));
            }
        }
        for (pg, changed) in p.pages.iter().zip(changed) {
            let file = page_file(&pages_dir, &pg.id)?;
            if changed || !file.exists() {
                write_atomic(&file, &pretty(&PageFileRef { children: &pg.children })?)?;
            }
        }
        // Remove files of deleted pages.
        if let Ok(rd) = fs::read_dir(&pages_dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if let Some(page) = name.strip_suffix(".json")
                    && !p.pages.iter().any(|pg| pg.id == page)
                {
                    let _ = fs::remove_file(e.path());
                }
            }
        }
        let meta_path = self.write_meta(&p)?;
        self.cache.lock().unwrap().insert(p.id.clone(), (Stamp::of(&meta_path), Arc::new(p)));
        Ok(())
    }

    /// Write maquette.json (everything but the pages' layers); returns its path.
    fn write_meta(&self, p: &Project) -> Result<PathBuf, String> {
        let meta = Meta {
            id: p.id.clone(),
            name: p.name.clone(),
            variables: p.variables.clone(),
            styles: p.styles.clone(),
            brief: p.brief.clone(),
            pages: p
                .pages
                .iter()
                .map(|pg| PageMeta {
                    id: pg.id.clone(),
                    name: pg.name.clone(),
                    background: pg.background.clone(),
                    modes: pg.modes.clone(),
                    kind: pg.kind.clone(),
                    device: pg.device,
                })
                .collect(),
            next_id: p.next_id,
        };
        let meta_path = self.meta_path(&p.id);
        write_atomic(&meta_path, &pretty(&meta)?)?;
        Ok(meta_path)
    }

    /// A new folder of Botgma's trash for `name`, named after it and the time.
    pub fn trash_dir(&self, name: &str) -> PathBuf {
        self.root.join("trash").join(format!("{name}-{}", now_ms()))
    }

    /// Move a maquette (`<project>/botgma/`, never the project's other files) to
    /// ~/.botgma/trash, and forget the project.
    pub fn trash(&self, id: &str) -> Result<PathBuf, String> {
        // Only a maquette: never a folder of maquettes, nor anything above it (`exists`).
        if !self.exists(id) {
            return Err(format!("no maquette \"{id}\""));
        }
        let dest = self.trash_dir(id);
        move_dir(&self.project_dir(id), &dest).map_err(|e| format!("cannot move the maquette to the trash: {e}"))?;
        // The maquette is gone already: an entry left in the list shows nothing (`ids`).
        if self.registry().contains_key(id) {
            let _ = self.change_registry(|reg| reg.remove(id));
        }
        self.cache.lock().unwrap().remove(id);
        let _ = fs::remove_dir_all(self.root.join("history").join(id));
        Ok(dest)
    }

    fn history_dir(&self, id: &str, kind: &str) -> PathBuf {
        self.root.join("history").join(id).join(kind)
    }

    fn stack(&self, id: &str, kind: &str) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = fs::read_dir(self.history_dir(id, kind))
            .map(|rd| rd.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        v.sort();
        v
    }

    fn push_history(&self, id: &str, kind: &str, patch: &Value) -> Result<(), String> {
        let dir = self.history_dir(id, kind);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let stack = self.stack(id, kind);
        let next = stack
            .last()
            .and_then(|p| p.file_stem()?.to_str()?.parse::<u64>().ok())
            .map(|n| n + 1)
            .unwrap_or(1);
        let data = serde_json::to_vec(patch).map_err(|e| e.to_string())?;
        write_atomic(&dir.join(format!("{next:08}.json")), &data)?;
        if stack.len() + 1 > MAX_HISTORY {
            for old in &stack[..stack.len() + 1 - MAX_HISTORY] {
                let _ = fs::remove_file(old);
            }
        }
        Ok(())
    }

    /// Drop the undo and redo steps (they belong to another version of the maquette).
    pub(crate) fn forget_history(&self, id: &str) {
        self.clear_history(id, "undo");
        self.clear_history(id, "redo");
    }

    fn clear_history(&self, id: &str, kind: &str) {
        for p in self.stack(id, kind) {
            let _ = fs::remove_file(p);
        }
    }

    /// Move one step between the undo and redo stacks. Returns false when nothing to do. Under
    /// the maquette's lock, as [`Store::edit`]: another process's save never comes between the
    /// maquette read here and the one written.
    pub fn step(&self, id: &str, undo: bool) -> Result<bool, String> {
        let _lock = self.lock(id)?;
        let (from, to) = if undo {
            ("undo", "redo")
        } else {
            ("redo", "undo")
        };
        let Some(file) = self.stack(id, from).pop() else {
            return Ok(false);
        };
        let bytes = fs::read(&file).map_err(|e| format!("cannot read the history step: {e}"))?;
        let patch: Value = match serde_json::from_slice(&bytes) {
            Ok(v) => v,
            Err(e) => {
                // A corrupt step would block every step behind it.
                let _ = fs::remove_file(&file);
                return Err(format!("history step dropped, it is corrupt: {e}"));
            }
        };
        let current = self.load_shared(id)?;
        // v1 history files are full project snapshots.
        let mut restored = if patch.get("pages").map(Value::is_array).unwrap_or(false) {
            serde_json::from_value(patch.clone()).map_err(|e| e.to_string())?
        } else {
            history::apply(&current, &patch)
        };
        // A step an older Botgma recorded brings back neither its Moodboard page nor the brief
        // fields that moved to project.md when the maquette was opened.
        restored.migrate();
        restored.brief.clear_older();
        if let Some(inverse) = history::diff(&current, &restored) {
            self.push_history(id, to, &inverse)?;
        }
        self.write_owned(restored)?;
        let _ = fs::remove_file(file);
        Ok(true)
    }

    // --- shared state (active project + viewer "show" requests) ---

    fn state_path(&self) -> PathBuf {
        self.root.join("state.json")
    }

    pub fn state(&self) -> Map<String, Value> {
        read_object(&self.state_path())
    }

    pub fn set_state(&self, key: &str, value: Value) {
        self.change_state(|s| {
            s.insert(key.into(), value);
        });
    }

    /// Change state.json as one step: the app (the selection) and every MCP server (`show`,
    /// `agent`) each change their keys, and none loses another's. A lock that cannot be taken
    /// soon does not stop the change: this state is only what is shown and worked on now.
    fn change_state(&self, f: impl FnOnce(&mut Map<String, Value>)) {
        let _lock = self.machine_lock("state.json", STATE_LOCK_WAIT).ok();
        let mut s = self.state();
        f(&mut s);
        if let Ok(data) = pretty(&s) {
            let _ = write_atomic(&self.state_path(), &data);
        }
    }

    /// The project this process made active, if it still exists (see `chosen`).
    pub fn chosen_project(&self) -> Option<String> {
        self.chosen.lock().unwrap().clone().filter(|id| self.exists(id))
    }

    pub fn active_project(&self) -> Option<String> {
        self.state()
            .get("project")
            .and_then(Value::as_str)
            .map(str::to_string)
    }

    /// Makes `project` this process's (an agent's session), without changing the app's.
    pub fn choose(&self, project: &str) {
        *self.chosen.lock().unwrap() = Some(project.to_string());
    }

    /// The session works on `page` of `project` from now on, without changing what the app
    /// shows (its maquette is the user's choice).
    pub fn work_on(&self, project: &str, page: &str) {
        self.choose(project);
        self.session_pages.lock().unwrap_or_else(|e| e.into_inner()).insert(project.to_string(), page.to_string());
    }

    /// The page of `project` this process's session worked on last.
    pub fn session_page(&self, project: &str) -> Option<String> {
        self.session_pages.lock().unwrap_or_else(|e| e.into_inner()).get(project).cloned()
    }

    /// The maquette and page the app shows (no page: none recorded, so another maquette's page
    /// id is never taken for one of this one), made this process's too.
    pub fn set_active(&self, project: &str, page: Option<&str>) {
        self.choose(project);
        self.change_state(|s| {
            s.insert("project".into(), json!(project));
            s.insert("page".into(), json!(page));
        });
    }

    // --- assets ---

    /// Store image bytes in the assets dir; returns "asset:<file>".
    pub fn import_bytes(&self, project: &str, bytes: &[u8]) -> Result<String, String> {
        self.store_asset(project, bytes.to_vec(), "image")
    }

    /// Import an image (local path, http(s) URL or data URI) into the assets dir.
    /// Returns the stored reference "asset:<file>". Already imported refs are returned as is.
    pub fn import_asset(&self, project: &str, src: &str) -> Result<String, String> {
        if src == "placeholder" {
            return Ok(src.to_string());
        }
        if src.starts_with("asset:") {
            return asset_file(src).map(|_| src.to_string()).ok_or_else(|| format!("bad image reference '{src}'"));
        }
        let bytes: Vec<u8> = if src.starts_with("http://") || src.starts_with("https://") {
            let resp = crate::http_get(src, 60)
                .call()
                .map_err(|e| format!("download failed: {e}"))?;
            resp.into_body()
                .with_config()
                .limit(MAX_IMAGE)
                .read_to_vec()
                .map_err(|e| format!("download failed: {e}"))?
        } else if let Some(rest) = src.strip_prefix("data:") {
            let (_, b64) = rest
                .split_once(";base64,")
                .ok_or("only base64 data URIs are supported")?;
            use base64::Engine;
            base64::engine::general_purpose::STANDARD
                .decode(b64.trim())
                .map_err(|e| e.to_string())?
        } else {
            let path = shellexpand(src);
            // Only a regular file of image size: never a device, a pipe or a folder.
            let meta = fs::metadata(&path).map_err(|e| format!("cannot read image '{src}': {e}"))?;
            if !meta.is_file() || meta.len() > MAX_IMAGE {
                return Err(format!("'{src}' is not an image file under {} MB", MAX_IMAGE >> 20));
            }
            fs::read(&path).map_err(|e| format!("cannot read image '{src}': {e}"))?
        };
        self.store_asset(project, bytes, src)
    }

    fn store_asset(&self, project: &str, bytes: Vec<u8>, src: &str) -> Result<String, String> {
        // SVG: the root element is <svg>, after a byte order mark, the XML declaration, comments
        // and a doctype. Any other XML file (a settings file…) is no image.
        let svg = || {
            let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]);
            let mut rest = head.trim_start_matches('\u{feff}').trim_start();
            loop {
                let end = if rest.starts_with("<?") {
                    "?>"
                } else if rest.starts_with("<!--") {
                    "-->"
                } else if rest.starts_with("<!") {
                    ">"
                } else {
                    break;
                };
                let Some(at) = rest.find(end) else { return false };
                rest = rest[at + end.len()..].trim_start();
            }
            rest.strip_prefix("<svg").is_some_and(|r| r.starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/'))
        };
        let ext = match imagesize::image_type(&bytes) {
            Ok(imagesize::ImageType::Png) => "png",
            Ok(imagesize::ImageType::Jpeg) => "jpg",
            Ok(imagesize::ImageType::Gif) => "gif",
            Ok(imagesize::ImageType::Webp) => "webp",
            _ if svg() => "svg",
            _ => {
                return Err(format!(
                    "'{src}' is not a supported image (png, jpg, gif, webp, svg)"
                ));
            }
        };
        let name = format!("{:016x}.{ext}", fnv1a(&bytes));
        let dir = self.project_assets(project);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let dest = dir.join(&name);
        if !dest.exists() {
            write_atomic(&dest, &bytes)?;
        }
        Ok(format!("asset:{name}"))
    }
}

pub fn shellexpand(p: &str) -> PathBuf {
    if let Some(rest) = p.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(p)
}

/// FNV-1a: a fast, stable hash (asset names, viewer part fingerprints), not for security.
pub(crate) fn fnv1a(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in data {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_too_deep_to_be_read_back_are_not_written() {
        let dir = std::env::temp_dir().join(format!("botgma-store-deep-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let open = || Store::open_at(dir.join("machine"), dir.join("workspace"));
        let nested = |levels: usize| (1..levels).fold(json!({"id": "n0", "w": 1}), |inner, i| json!({"id": format!("n{i}"), "children": [inner]}));
        let mut p = open().create("Deep").unwrap();
        for levels in [50, 60] {
            p.pages[0].children = vec![nested(levels)];
            open().save(&p).unwrap();
            assert_eq!(open().load(&p.id).unwrap().pages[0].children.len(), 1, "{levels}");
        }
        p.pages[0].children = vec![nested(70)];
        assert!(open().save(&p).is_err());
        assert_eq!(open().load(&p.id).unwrap().pages[0].children, vec![nested(60)]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn names_from_files_and_agents_stay_in_their_folders() {
        let dir = std::env::temp_dir().join(format!("botgma-store-names-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let p = store.create("Demo").unwrap();

        // Ids that would leave the folder of maquettes are no maquette.
        fs::write(store.workspace().join(META_FILE), b"{}").unwrap();
        for id in ["..", "../demo", "demo/..", ".hidden", ""] {
            assert!(!store.exists(id), "{id}");
            assert!(store.load_shared(id).is_err(), "{id}");
            assert!(store.trash(id).is_err(), "{id}");
        }
        // Image references and paths that are not image files are refused.
        for src in ["asset:../maquette.json", "asset:sub/x.png", "asset:.x"] {
            assert!(store.import_asset(&p.id, src).is_err(), "{src}");
        }
        assert_eq!(store.import_asset(&p.id, "asset:0123.png").unwrap(), "asset:0123.png");
        assert!(store.import_asset(&p.id, dir.to_str().unwrap()).is_err());

        // Saving leaves no temporary file and keeps files other than stale pages.
        let pages = store.project_dir(&p.id).join("pages");
        fs::write(pages.join("notes.txt"), "keep").unwrap();
        fs::write(pages.join("gone.json"), "[]").unwrap();
        store.save(&store.load(&p.id).unwrap()).unwrap();
        let mut left: Vec<String> = fs::read_dir(&pages).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        let mut expected: Vec<String> = p.pages.iter().map(|pg| format!("{}.json", pg.id)).collect();
        expected.push("notes.txt".into());
        expected.sort();
        assert_eq!(left, expected);

        // A page id in the meta file that would leave pages/ makes the maquette corrupt.
        let meta = store.meta_path(&p.id);
        let text = fs::read_to_string(&meta).unwrap().replacen(&format!("\"{}\"", p.pages[0].id), "\"../../x\"", 1);
        fs::write(&meta, text).unwrap();
        store.cache.lock().unwrap().clear();
        assert!(store.load_shared(&p.id).err().is_some_and(|e| e.contains("bad page id")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_copied_folder_is_whole_or_not_made() {
        let dir = std::env::temp_dir().join(format!("botgma-store-copy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let from = dir.join("from");
        fs::create_dir_all(from.join("pages")).unwrap();
        fs::write(from.join("pages/p1.json"), "[]").unwrap();
        copy_dir(&from, &dir.join("copy")).unwrap();
        assert_eq!(fs::read_to_string(dir.join("copy/pages/p1.json")).unwrap(), "[]");
        // A link is not silently left out of the copy.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("pages", from.join("link")).unwrap();
            assert!(copy_dir(&from, &dir.join("other")).is_err());
        }
        // On one volume, a move is a rename.
        move_dir(&from, &dir.join("moved")).unwrap();
        assert!(!from.exists() && dir.join("moved/pages/p1.json").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unreadable_history_step_is_dropped() {
        let dir = std::env::temp_dir().join(format!("botgma-store-step-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let mut p = store.create("Demo").unwrap();
        p.name = "Renamed".into();
        store.save(&p).unwrap();
        let undo = store.stack(&p.id, "undo");
        fs::write(undo.last().unwrap(), "not json").unwrap();
        assert!(store.step(&p.id, true).unwrap_err().contains("dropped"));
        assert!(store.stack(&p.id, "undo").len() < undo.len());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_undo_recorded_by_an_older_botgma_brings_back_no_moodboard() {
        let dir = std::env::temp_dir().join(format!("botgma-store-older-step-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let mut p = store.create("Demo").unwrap();
        let page = p.pages.iter().find(|pg| pg.kind.as_deref() == Some("inspiration")).unwrap().id.clone();
        p.name = "Renamed".into();
        store.save(&p).unwrap();
        // The step as an older Botgma recorded it: its Moodboard page and the whole brief.
        let step = json!({
            "meta": {"name": "Demo", "brief": {"goal": "Split bills", "references": [{"id": "r1", "note": "Calm"}]}},
            "page_order": p.pages.iter().map(|pg| pg.id.clone()).collect::<Vec<_>>(),
            "pages": {page.clone(): {"header": {"name": "Moodboard", "background": null, "modes": null, "kind": "moodboard", "device": null}}},
        });
        fs::write(store.stack(&p.id, "undo").last().unwrap(), step.to_string()).unwrap();
        assert!(store.step(&p.id, true).unwrap());
        let back = store.load(&p.id).unwrap();
        assert_eq!(back.name, "Demo");
        let pg = back.pages.iter().find(|pg| pg.id == page).unwrap();
        assert_eq!((pg.kind.as_deref(), pg.name.as_str()), (Some("inspiration"), "Inspiration"));
        assert_eq!(back.brief.references.len(), 1);
        assert!(back.brief.older.is_empty(), "{:?}", back.brief.older);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_maquette_in_each_project_folder() {
        let dir = std::env::temp_dir().join(format!("botgma-store-folders-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));

        // An existing code project: its maquette goes in botgma/, its own files stay as they are.
        let app = dir.join("code").join("kwitzy");
        fs::create_dir_all(app.join("src")).unwrap();
        fs::write(app.join("README.md"), "# Kwitzy\n").unwrap();
        let p = store.open_folder(&app).unwrap();
        assert_eq!(p.id, "kwitzy");
        assert!(app.join(MAQUETTE_DIR).join(META_FILE).exists());
        assert!(app.join(MAQUETTE_DIR).join("project.md").exists());
        assert_eq!(fs::read_to_string(app.join("README.md")).unwrap(), "# Kwitzy\n");
        assert_eq!(store.project_folder("kwitzy").unwrap(), app.canonicalize().unwrap());
        // Opened again: the same project; an agent started in it (or below) works on it.
        assert_eq!(store.open_folder(&app).unwrap().id, "kwitzy");
        assert_eq!(store.project_at(&app.join("src")).as_deref(), Some("kwitzy"));
        assert_eq!(store.project_at(&dir), None);

        // Another folder of the same name gets another id; a new project gets its own folder.
        let other = store.open_folder(&dir.join("other").join("kwitzy")).unwrap();
        assert_eq!(other.id, "kwitzy-2");
        let fresh = store.create("Fresh idea").unwrap();
        assert!(store.workspace().join("fresh-idea").join(MAQUETTE_DIR).join(META_FILE).exists());
        assert_eq!(fresh.name, "Fresh idea");

        // A maquette of the older layout (its own folder among others) is still there.
        let legacy = Project::new("old", "Old");
        let legacy_dir = store.workspace().join("old");
        fs::create_dir_all(&legacy_dir).unwrap();
        fs::write(legacy_dir.join(META_FILE), serde_json::to_vec(&json!({"id": "old", "name": "Old", "pages": []})).unwrap()).unwrap();
        let ids: Vec<String> = store.ids().into_iter().map(|(id, _)| id).collect();
        for id in ["kwitzy", "kwitzy-2", "fresh-idea", "old"] {
            assert!(ids.contains(&id.to_string()), "{id}: {ids:?}");
        }
        assert!(store.project_folder("old").is_none() && store.exists(&legacy.id));
        // Opening a maquette of the older layout, a project's botgma/ folder or the folder of
        // maquettes itself never makes a second id for the same files.
        assert_eq!(store.open_folder(&legacy_dir).unwrap().id, "old");
        assert_eq!(store.open_folder(&app.join(MAQUETTE_DIR)).unwrap().id, "kwitzy");
        assert!(store.open_folder(&store.workspace()).is_err());
        assert_eq!(store.ids().len(), 4, "{:?}", store.ids());

        // A nested project that is gone leaves the folder to the project around it.
        let nested = store.open_folder(&app.join("src")).unwrap();
        assert_eq!(store.project_at(&app.join("src")), Some(nested.id.clone()));
        fs::remove_dir_all(app.join("src").join(MAQUETTE_DIR)).unwrap();
        assert_eq!(store.project_at(&app.join("src")).as_deref(), Some("kwitzy"));

        // The project this process made active wins over the folder's.
        assert_eq!(store.chosen_project(), None);
        store.set_active("fresh-idea", None);
        assert_eq!(store.chosen_project().as_deref(), Some("fresh-idea"));

        // Deleting a maquette moves botgma/ to the trash, never the project's code.
        store.trash("kwitzy").unwrap();
        assert!(!app.join(MAQUETTE_DIR).exists() && app.join("README.md").exists() && app.join("src").exists());
        assert!(!store.ids().iter().any(|(id, _)| id == "kwitzy"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn older_component_sets_lose_their_dashed_border() {
        let dir = std::env::temp_dir().join(format!("botgma-set-borders-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let mut p = store.create("Sets").unwrap();
        let comps = p.page_index(Some("Components")).unwrap();
        let old = json!({"width": 1.5, "color": "#9747ff", "dash": [6, 4], "align": "inside"});
        p.pages[comps].children = vec![
            json!({"id": "s1", "type": "frame", "set": "Button", "stroke": old}),
            json!({"id": "m", "type": "section", "name": "Mobile", "children": [{"id": "s2", "type": "frame", "set": "Tab", "stroke": old}]}),
            json!({"id": "f1", "type": "frame", "stroke": old}),
            json!({"id": "s3", "type": "frame", "set": "Card", "stroke": "1 $color.line"}),
        ];
        store.write(&p).unwrap();
        // As an app opening the maquette later reads it.
        let p = Store::open_at(dir.join("machine"), dir.join("workspace")).load(&p.id).unwrap();
        let sets = &p.pages[comps].children;
        assert!(sets[0].get("stroke").is_none() && sets[1]["children"][0].get("stroke").is_none(), "{sets:?}");
        assert_eq!(sets[2]["stroke"], old, "only sets lose it");
        assert_eq!(sets[3]["stroke"], "1 $color.line", "a stroke given to a set stays");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn an_older_moodboard_becomes_inspiration_and_its_brief_moves_to_project_md() {
        let dir = std::env::temp_dir().join(format!("botgma-older-brief-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let p = store.create("Kwitzy").unwrap();
        // maquette.json as an older Botgma wrote it: its Moodboard page and the whole brief.
        let meta = store.meta_path(&p.id);
        let mut older: Value = serde_json::from_slice(&fs::read(&meta).unwrap()).unwrap();
        let page = older["pages"].as_array_mut().unwrap().iter_mut().find(|pg| pg["kind"] == "inspiration").unwrap();
        (page["kind"], page["name"]) = (json!("moodboard"), json!("Moodboard"));
        let page_id = page["id"].clone();
        older["brief"] = json!({"goal": "Split bills with friends", "keywords": ["warm", "fair"], "references": [{"id": "r1", "note": "Calm"}]});
        fs::write(&meta, serde_json::to_vec(&older).unwrap()).unwrap();
        let project_md = store.project_dir(&p.id).join("project.md");
        fs::write(&project_md, "# Kwitzy\n\n## Goal\n\nFair splits.\n").unwrap();
        // An alternative an older Botgma saved, with a brief of its own.
        let mut alternative = older.clone();
        alternative["brief"] = json!({"goal": "Split rent"});
        let versions = store.project_dir(&p.id).join("versions");
        fs::create_dir_all(&versions).unwrap();
        fs::write(versions.join("1.json"), serde_json::to_vec(&alternative).unwrap()).unwrap();

        // As an app opening the maquette later reads it.
        let open = || Store::open_at(dir.join("machine"), dir.join("workspace")).load(&p.id).unwrap();
        let loaded = open();
        let page = loaded.pages.iter().find(|pg| pg.id == page_id).unwrap();
        assert_eq!((page.kind.as_deref(), page.name.as_str()), (Some("inspiration"), "Inspiration"));
        assert!(page.generated());
        assert_eq!(loaded.brief.references.len(), 1);
        assert!(loaded.brief.older.is_empty());
        let text = fs::read_to_string(&project_md).unwrap();
        let intro = "What the Moodboard of an older Botgma held: move it into the sections above, then delete this section.\n\n";
        assert_eq!(
            text,
            format!("# Kwitzy\n\n## Goal\n\nFair splits.\n\n## Brief (former Moodboard: the default version)\n\n{intro}- Goal: Split bills with friends\n- Keywords:\n  - warm\n  - fair\n\n## Brief (former Moodboard: alternative 1)\n\n{intro}- Goal: Split rent\n")
        );
        // The alternative lost them too: switching to it later adds nothing.
        let saved: Value = serde_json::from_slice(&fs::read(versions.join("1.json")).unwrap()).unwrap();
        assert!(saved["brief"].get("goal").is_none(), "{}", saved["brief"]);
        // maquette.json keeps only what the Inspiration page shows; a second opening adds nothing.
        let written: Value = serde_json::from_slice(&fs::read(&meta).unwrap()).unwrap();
        assert_eq!(written["brief"], json!({"references": [{"id": "r1", "note": "Calm"}]}));
        open();
        assert_eq!(fs::read_to_string(&project_md).unwrap(), text);

        // project.md that cannot be written: the fields stay in maquette.json.
        fs::remove_dir_all(&versions).unwrap();
        fs::write(&meta, serde_json::to_vec(&older).unwrap()).unwrap();
        fs::write(&project_md, [0xff, 0xfe]).unwrap();
        assert_eq!(open().brief.older["goal"], "Split bills with friends");
        let kept: Value = serde_json::from_slice(&fs::read(&meta).unwrap()).unwrap();
        assert_eq!(kept["brief"]["goal"], "Split bills with friends");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_page_changed_on_disk_alone_is_read_again() {
        let dir = std::env::temp_dir().join(format!("botgma-store-page-stamp-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let app = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let p = app.create("Demo").unwrap();
        let before = app.ids()[0].1;
        assert!(app.load_shared(&p.id).unwrap().pages[3].children.is_empty());
        // A git pull that changes one page file only (maquette.json stays as it was): git
        // removes the file and writes a new one.
        std::thread::sleep(std::time::Duration::from_millis(5));
        let page = app.project_dir(&p.id).join("pages").join(format!("{}.json", p.pages[3].id));
        fs::remove_file(&page).unwrap();
        fs::write(&page, r#"{"children": [{"id": "n40", "type": "frame"}]}"#).unwrap();
        assert_eq!(app.load_shared(&p.id).unwrap().pages[3].children, vec![json!({"id": "n40", "type": "frame"})]);
        // Another process reading the maquette sees it too, and the list counts it as a change.
        let agent = Store::open_at(dir.join("machine"), dir.join("workspace"));
        assert_eq!(agent.load_shared(&p.id).unwrap().pages[3].children.len(), 1);
        assert!(app.ids()[0].1 > before, "{} > {before}", app.ids()[0].1);

        // An editor or a script writing over the file in place: the pages folder keeps its time.
        let folder = mtime(&page.with_file_name(""));
        std::thread::sleep(std::time::Duration::from_millis(5));
        fs::write(&page, r#"{"children": [{"id": "n41", "type": "frame"}]}"#).unwrap();
        assert_eq!(mtime(&page.with_file_name("")), folder);
        assert_eq!(app.load_shared(&p.id).unwrap().pages[3].children, vec![json!({"id": "n41", "type": "frame"})]);
        // Written again within one tick of a coarse clock (same time): its size tells.
        let at = fs::metadata(&page).unwrap().modified().unwrap();
        fs::write(&page, r#"{"children": [{"id": "n42", "type": "frame", "name": "Hero"}]}"#).unwrap();
        fs::File::options().write(true).open(&page).unwrap().set_modified(at).unwrap();
        assert_eq!(app.load_shared(&p.id).unwrap().pages[3].children[0]["id"], "n42");
        // The other pages, unchanged, are as they were.
        assert_eq!(app.load_shared(&p.id).unwrap().pages[0].children, agent.load_shared(&p.id).unwrap().pages[0].children);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn new_ids_never_take_one_already_in_the_maquette() {
        let dir = std::env::temp_dir().join(format!("botgma-store-next-id-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let p = store.create("Demo").unwrap();
        // A git merge brings layers made on another machine; maquette.json lost next_id.
        let pages = store.project_dir(&p.id).join("pages");
        fs::write(pages.join(format!("{}.json", p.pages[3].id)), r#"{"children": [{"id": "n41", "children": [{"id": "n57"}]}]}"#).unwrap();
        let meta = store.meta_path(&p.id);
        let mut m: Value = serde_json::from_slice(&fs::read(&meta).unwrap()).unwrap();
        m.as_object_mut().unwrap().remove("next_id");
        fs::write(&meta, serde_json::to_vec(&m).unwrap()).unwrap();
        let mut p = store.load(&p.id).unwrap();
        assert_eq!(p.new_id("n"), "n58");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_page_that_cannot_be_read_is_an_error_not_an_empty_page() {
        let dir = std::env::temp_dir().join(format!("botgma-store-unreadable-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let p = store.create("Demo").unwrap();
        let page = store.project_dir(&p.id).join("pages").join(format!("{}.json", p.pages[0].id));
        // A read that fails (here a folder in its place) is not a missing page.
        fs::remove_file(&page).unwrap();
        fs::create_dir(&page).unwrap();
        assert!(Store::open_at(dir.join("machine"), dir.join("workspace")).load_shared(&p.id).is_err());
        // A page file that is missing is an empty page.
        fs::remove_dir(&page).unwrap();
        assert!(Store::open_at(dir.join("machine"), dir.join("workspace")).load_shared(&p.id).unwrap().pages[0].children.is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn processes_editing_one_maquette_keep_each_others_changes() {
        let dir = std::env::temp_dir().join(format!("botgma-store-edit-lock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let id = Store::open_at(dir.join("machine"), dir.join("workspace")).create("Demo").unwrap().id;
        // The app and two agents' MCP servers: a store each, like separate processes.
        let writers: Vec<_> = (0..3)
            .map(|w| {
                let (dir, id) = (dir.clone(), id.clone());
                std::thread::spawn(move || {
                    let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
                    for i in 0..10 {
                        store
                            .edit(&id, |p| {
                                let mut node = json!({"name": format!("w{w}-{i}")});
                                p.assign_ids(&mut node, false);
                                p.pages[3].children.push(node);
                                Ok(())
                            })
                            .unwrap();
                    }
                })
            })
            .collect();
        for w in writers {
            w.join().unwrap();
        }
        let p = Store::open_at(dir.join("machine"), dir.join("workspace")).load(&id).unwrap();
        let mut ids: Vec<&str> = p.pages[3].children.iter().filter_map(|n| n["id"].as_str()).collect();
        assert_eq!(ids.len(), 30);
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 30, "every layer has its own id");
        // The lock lives in Botgma's machine folder, never in the project's repository.
        let maquette = Store::open_at(dir.join("machine"), dir.join("workspace")).project_dir(&id);
        assert!(!fs::read_dir(maquette).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().contains("lock")));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn an_undo_waits_for_another_process_changing_the_maquette() {
        let dir = std::env::temp_dir().join(format!("botgma-store-step-lock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let app = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let id = app.create("Demo").unwrap().id;
        fn add(store: &Store, id: &str, layer: &str) {
            store
                .edit(id, |p| {
                    p.pages[3].children.push(json!({ "id": layer }));
                    Ok(())
                })
                .unwrap();
        }
        add(&app, &id, "a");
        // An agent's MCP server (another process) is changing the maquette when the user undoes.
        let (held, wait) = std::sync::mpsc::channel();
        let agent = {
            let (dir, id) = (dir.clone(), id.clone());
            std::thread::spawn(move || {
                let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
                let _lock = store.lock(&id).unwrap();
                held.send(()).unwrap();
                std::thread::sleep(Duration::from_millis(100));
                add(&store, &id, "b");
            })
        };
        wait.recv().unwrap();
        // The undo comes after the agent's change, and takes it back: the user's own stays.
        assert!(app.step(&id, true).unwrap());
        agent.join().unwrap();
        assert_eq!(app.load_shared(&id).unwrap().pages[3].children, vec![json!({"id": "a"})]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn processes_opening_folders_and_showing_things_keep_each_others_changes() {
        let dir = std::env::temp_dir().join(format!("botgma-store-machine-lock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        // The app and agents' MCP servers: a store each, like separate processes, each opening
        // its folders and recording what it shows or works on (its own key of state.json).
        let writers: Vec<_> = (0..4)
            .map(|w| {
                let dir = dir.clone();
                std::thread::spawn(move || {
                    let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
                    for i in 0..3 {
                        store.open_folder(&dir.join("code").join(format!("app-{w}-{i}"))).unwrap();
                        store.open_folder(&dir.join("code").join("shared")).unwrap();
                        store.set_state(&format!("writer-{w}"), json!(i));
                    }
                })
            })
            .collect();
        for w in writers {
            w.join().unwrap();
        }
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        assert_eq!(store.list().len(), 13, "every folder opened is in the list, once");
        let state = store.state();
        assert!((0..4).all(|w| state[&format!("writer-{w}")] == 2), "{state:?}");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_config_that_cannot_be_read_is_never_replaced() {
        let dir = std::env::temp_dir().join(format!("botgma-store-bad-config-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        store.open_folder(&dir.join("code").join("kwitzy")).unwrap();
        // Cut while being edited by hand: opening another folder says so, and loses nothing.
        let config = dir.join("machine").join("config.json");
        let cut = fs::read_to_string(&config).unwrap()[..20].to_string();
        fs::write(&config, &cut).unwrap();
        let Err(err) = store.open_folder(&dir.join("code").join("spokr")) else { panic!("opened") };
        assert!(err.contains("config.json is not a JSON object"), "{err}");
        assert_eq!(fs::read_to_string(&config).unwrap(), cut);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_folder_whose_maquette_was_deleted_gets_a_new_id() {
        let dir = std::env::temp_dir().join(format!("botgma-store-gone-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let app = dir.join("code").join("kwitzy");
        assert_eq!(store.open_folder(&app).unwrap().id, "kwitzy");
        // Its botgma/ deleted by hand: opened again, a new maquette that never takes the old
        // one's undo history.
        fs::remove_dir_all(app.join(MAQUETTE_DIR)).unwrap();
        assert_eq!(store.open_folder(&app).unwrap().id, "kwitzy-2");
        assert_eq!(store.list().len(), 1);
        let _ = fs::remove_dir_all(dir);
    }
}
