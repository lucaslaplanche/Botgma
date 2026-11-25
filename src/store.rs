//! On-disk storage: one JSON file per project, undo/redo snapshots, imported assets and the
//! small shared state file (active project, "show" requests for the viewer).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_HISTORY: usize = 100;

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct TokenSet {
    #[serde(default)]
    pub colors: BTreeMap<String, String>,
    #[serde(default)]
    pub typography: BTreeMap<String, Value>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Page {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(default)]
    pub children: Vec<Value>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Project {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub tokens: TokenSet,
    pub pages: Vec<Page>,
    #[serde(default)]
    pub next_id: u64,
}

impl Project {
    pub fn new_id(&mut self, prefix: &str) -> String {
        self.next_id += 1;
        format!("{prefix}{}", self.next_id)
    }

    pub fn page(&self, id_or_name: Option<&str>) -> Result<&Page, String> {
        match id_or_name {
            None => self
                .pages
                .first()
                .ok_or_else(|| "project has no page".into()),
            Some(k) => self
                .pages
                .iter()
                .find(|p| p.id == k || p.name.eq_ignore_ascii_case(k))
                .ok_or_else(|| format!("page '{k}' not found")),
        }
    }

    pub fn page_index(&self, id_or_name: Option<&str>) -> Result<usize, String> {
        let id = self.page(id_or_name)?.id.clone();
        Ok(self.pages.iter().position(|p| p.id == id).unwrap())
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

    /// Main components: nodes with a "component" name, by name and id.
    pub fn components(&self) -> BTreeMap<String, Value> {
        fn walk(list: &[Value], out: &mut BTreeMap<String, Value>) {
            for v in list {
                if let Some(name) = v.get("component").and_then(Value::as_str) {
                    out.insert(name.to_string(), v.clone());
                    if let Some(id) = v.get("id").and_then(Value::as_str) {
                        out.insert(id.to_string(), v.clone());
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

#[derive(Clone)]
pub struct Store {
    pub root: PathBuf,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn slug(name: &str) -> String {
    let mut s: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    while s.contains("--") {
        s = s.replace("--", "-");
    }
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "project".into() } else { s }
}

fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    fs::write(&tmp, data).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

impl Store {
    pub fn open(root: PathBuf) -> Store {
        for d in ["projects", "history", "assets", "fonts", "trash", "exports"] {
            let _ = fs::create_dir_all(root.join(d));
        }
        Store { root }
    }

    pub fn projects_dir(&self) -> PathBuf {
        self.root.join("projects")
    }
    pub fn assets_dir(&self) -> PathBuf {
        self.root.join("assets")
    }
    pub fn fonts_dir(&self) -> PathBuf {
        self.root.join("fonts")
    }
    fn project_path(&self, id: &str) -> PathBuf {
        self.projects_dir().join(format!("{id}.json"))
    }

    pub fn list(&self) -> Vec<(Project, u64)> {
        let mut out = vec![];
        if let Ok(rd) = fs::read_dir(self.projects_dir()) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                let mtime = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                if let Ok(proj) = fs::read(&p)
                    .map_err(|e| e.to_string())
                    .and_then(|b| serde_json::from_slice::<Project>(&b).map_err(|e| e.to_string()))
                {
                    out.push((proj, mtime));
                }
            }
        }
        out.sort_by(|a, b| b.1.cmp(&a.1));
        out
    }

    pub fn exists(&self, id: &str) -> bool {
        self.project_path(id).exists()
    }

    pub fn load(&self, id: &str) -> Result<Project, String> {
        let path = self.project_path(id);
        if !path.exists() {
            // Accept a project name as well as an id.
            if let Some((p, _)) = self
                .list()
                .into_iter()
                .find(|(p, _)| p.name.eq_ignore_ascii_case(id))
            {
                return Ok(p);
            }
            return Err(format!(
                "project '{id}' not found (use projects action=list)"
            ));
        }
        let bytes = fs::read(&path).map_err(|e| e.to_string())?;
        serde_json::from_slice(&bytes).map_err(|e| format!("corrupt project file: {e}"))
    }

    /// Save, keeping the previous version for undo.
    pub fn save(&self, p: &Project) -> Result<(), String> {
        let path = self.project_path(&p.id);
        if let Ok(prev) = fs::read(&path) {
            self.push_history(&p.id, "undo", &prev)?;
            self.clear_history(&p.id, "redo");
        }
        self.write(p)
    }

    pub fn create(&self, name: &str) -> Result<Project, String> {
        let base = slug(name);
        let mut id = base.clone();
        let mut n = 2;
        while self.exists(&id) {
            id = format!("{base}-{n}");
            n += 1;
        }
        let p = Project {
            id: id.clone(),
            name: name.to_string(),
            tokens: TokenSet::default(),
            pages: vec![Page {
                id: "p1".into(),
                name: "Page 1".into(),
                background: None,
                children: vec![],
            }],
            next_id: 1,
        };
        self.write(&p)?;
        Ok(p)
    }

    pub fn write(&self, p: &Project) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(p).map_err(|e| e.to_string())?;
        write_atomic(&self.project_path(&p.id), &bytes)
    }

    pub fn trash(&self, id: &str) -> Result<PathBuf, String> {
        let dest = self
            .root
            .join("trash")
            .join(format!("{id}-{}.json", now_ms()));
        fs::rename(self.project_path(id), &dest).map_err(|e| e.to_string())?;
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

    fn push_history(&self, id: &str, kind: &str, data: &[u8]) -> Result<(), String> {
        let dir = self.history_dir(id, kind);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let stack = self.stack(id, kind);
        let next = stack
            .last()
            .and_then(|p| p.file_stem()?.to_str()?.parse::<u64>().ok())
            .map(|n| n + 1)
            .unwrap_or(1);
        fs::write(dir.join(format!("{next:08}.json")), data).map_err(|e| e.to_string())?;
        if stack.len() + 1 > MAX_HISTORY {
            for old in &stack[..stack.len() + 1 - MAX_HISTORY] {
                let _ = fs::remove_file(old);
            }
        }
        Ok(())
    }

    fn clear_history(&self, id: &str, kind: &str) {
        for p in self.stack(id, kind) {
            let _ = fs::remove_file(p);
        }
    }

    /// Move one step between the undo and redo stacks. Returns false when nothing to do.
    pub fn step(&self, id: &str, undo: bool) -> Result<bool, String> {
        let (from, to) = if undo {
            ("undo", "redo")
        } else {
            ("redo", "undo")
        };
        let Some(snapshot) = self.stack(id, from).pop() else {
            return Ok(false);
        };
        let path = self.project_path(id);
        let current = fs::read(&path).map_err(|e| e.to_string())?;
        self.push_history(id, to, &current)?;
        let data = fs::read(&snapshot).map_err(|e| e.to_string())?;
        write_atomic(&path, &data)?;
        let _ = fs::remove_file(snapshot);
        Ok(true)
    }

    // --- shared state (active project + viewer "show" requests) ---

    fn state_path(&self) -> PathBuf {
        self.root.join("state.json")
    }

    pub fn state(&self) -> Map<String, Value> {
        fs::read(self.state_path())
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default()
    }

    pub fn set_state(&self, key: &str, value: Value) {
        let mut s = self.state();
        s.insert(key.into(), value);
        let _ = write_atomic(
            &self.state_path(),
            &serde_json::to_vec_pretty(&Value::Object(s)).unwrap_or_default(),
        );
    }

    pub fn active_project(&self) -> Option<String> {
        self.state()
            .get("project")
            .and_then(Value::as_str)
            .map(str::to_string)
    }

    pub fn set_active(&self, project: &str, page: Option<&str>) {
        self.set_state("project", json!(project));
        if let Some(p) = page {
            self.set_state("page", json!(p));
        }
    }

    // --- assets ---

    /// Import an image (local path, http(s) URL or data URI) into the assets dir.
    /// Returns the stored reference "asset:<file>". Already imported refs are returned as is.
    pub fn import_asset(&self, src: &str) -> Result<String, String> {
        if src.starts_with("asset:") || src == "placeholder" {
            return Ok(src.to_string());
        }
        let bytes: Vec<u8> = if src.starts_with("http://") || src.starts_with("https://") {
            let resp = ureq::get(src)
                .call()
                .map_err(|e| format!("download failed: {e}"))?;
            resp.into_body()
                .with_config()
                .limit(30 * 1024 * 1024)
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
            fs::read(&path).map_err(|e| format!("cannot read image '{src}': {e}"))?
        };
        let ext = match imagesize::image_type(&bytes) {
            Ok(imagesize::ImageType::Png) => "png",
            Ok(imagesize::ImageType::Jpeg) => "jpg",
            Ok(imagesize::ImageType::Gif) => "gif",
            Ok(imagesize::ImageType::Webp) => "webp",
            _ if bytes.starts_with(b"<svg") || bytes.starts_with(b"<?xml") => "svg",
            _ => {
                return Err(format!(
                    "'{src}' is not a supported image (png, jpg, gif, webp, svg)"
                ));
            }
        };
        let name = format!("{:016x}.{ext}", fnv1a(&bytes));
        let dest = self.assets_dir().join(&name);
        if !dest.exists() {
            fs::write(&dest, &bytes).map_err(|e| e.to_string())?;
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

fn fnv1a(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in data {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}
