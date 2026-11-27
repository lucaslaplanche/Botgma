//! The desktop app's viewer: the page and its routes, served through the app's `botgma://`
//! protocol (each request is answered with a status, a content type and bytes). Live updates
//! (Tauri events) come from [`Changes`].

use crate::render;
use crate::store::Store;
use crate::svg::Mode;
use crate::text;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

pub const VIEWER_HTML: &str = include_str!("viewer.html");
/// The presentation window (desktop app): the screens one by one, at their format.
pub const PRESENT_HTML: &str = include_str!("present.html");

/// The viewer's own font (JetBrains Mono, SIL OFL 1.1), separate from the maquettes' fonts.
const UI_FONTS: &[(&str, &[u8])] = &[
    (
        "JetBrainsMono-Regular.woff2",
        include_bytes!("../assets/ui-fonts/JetBrainsMono-Regular.woff2"),
    ),
    (
        "JetBrainsMono-Medium.woff2",
        include_bytes!("../assets/ui-fonts/JetBrainsMono-Medium.woff2"),
    ),
    (
        "JetBrainsMono-SemiBold.woff2",
        include_bytes!("../assets/ui-fonts/JetBrainsMono-SemiBold.woff2"),
    ),
    (
        "JetBrainsMono-Bold.woff2",
        include_bytes!("../assets/ui-fonts/JetBrainsMono-Bold.woff2"),
    ),
];

pub struct Request<'a> {
    pub method: &'a str,
    /// Path without the query string, still percent-encoded (e.g. `/assets/kwitzy/logo%201.png`).
    pub path: &'a str,
    /// Query string without the leading `?`.
    pub query: &'a str,
}

pub struct Response {
    pub status: u16,
    /// Empty for a response without body.
    pub content_type: &'static str,
    /// Extra headers (cache control, content disposition).
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

impl Response {
    fn new(status: u16, content_type: &'static str, body: impl Into<Vec<u8>>) -> Response {
        Response {
            status,
            content_type,
            headers: vec![],
            body: body.into(),
        }
    }

    fn json(v: &Value) -> Response {
        Response::new(200, "application/json", v.to_string())
    }

    fn error(status: u16, msg: impl Into<String>) -> Response {
        Response::new(status, "text/plain; charset=utf-8", msg.into())
    }

    fn empty(status: u16) -> Response {
        Response::new(status, "", vec![])
    }

    fn header(mut self, name: &'static str, value: impl Into<String>) -> Response {
        self.headers.push((name, value.into()));
        self
    }
}

/// An app page with a Content Security Policy. Maquette SVG markup goes into the page as is (it
/// can come from an agent or from someone else's git repository): nothing is loaded from the
/// network, and only the page's own script runs (by nonce), not event handlers or scripts in the
/// markup. `ipc:` and `http://ipc.localhost` carry Tauri's commands and events.
fn app_page(html: &str) -> Response {
    use std::hash::{BuildHasher, RandomState};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let nonce = format!("{:016x}", RandomState::new().hash_one(COUNT.fetch_add(1, Ordering::Relaxed)));
    let csp = format!(
        "default-src 'self'; script-src 'nonce-{nonce}'; style-src 'self' 'unsafe-inline'; \
         img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self' ipc: http://ipc.localhost; \
         object-src 'none'; base-uri 'none'; form-action 'none'"
    );
    let body = html.replacen("<script>", &format!("<script nonce=\"{nonce}\">"), 1);
    Response::new(200, "text/html; charset=utf-8", body).header("content-security-policy", csp)
}

/// Answers a viewer request. Blocking (renders, reads files): call it off the async runtime.
pub fn handle(store: &Store, req: &Request) -> Response {
    let segments: Vec<String> = req
        .path
        .trim_start_matches('/')
        .split('/')
        .map(percent_decode)
        .collect();
    let segments: Vec<&str> = segments.iter().map(String::as_str).collect();
    let q = |key: &str| query_param(req.query, key);
    // The viewer only reads.
    if req.method != "GET" {
        return Response::empty(405);
    }
    match segments.as_slice() {
        [""] => app_page(VIEWER_HTML),
        ["present"] => app_page(PRESENT_HTML),
        ["api", "projects"] => projects(store),
        ["api", "page"] => match q("project") {
            Some(project) => page(store, &project, q("page").as_deref(), q("mode").as_deref()),
            None => Response::error(400, "missing field `project`"),
        },
        ["api", "thumb"] => match q("project") {
            Some(project) => thumb(store, &project, q("page")),
            None => Response::error(400, "missing field `project`"),
        },
        ["api", "workspace"] => Response::json(&workspace(store)),
        ["api", "node"] => match (q("project"), q("id")) {
            (Some(project), Some(id)) => node_info(store, &project, &id),
            _ => Response::error(400, "missing field `project` or `id`"),
        },
        ["api", "annotations"] => match q("project") {
            Some(project) => Response::json(&json!({"annotations": crate::annotations::list(store, &project)})),
            None => Response::error(400, "missing field `project`"),
        },
        ["assets", project, file] => match safe_name(project) {
            Some(p) => serve_file(&store.project_assets(p), file),
            None => Response::empty(400),
        },
        ["fonts", file] => {
            let dir = store
                .font_dirs()
                .into_iter()
                .find(|d| d.join(file).exists())
                .unwrap_or_else(|| store.fonts_dir());
            serve_file(&dir, file)
        }
        ["fonts.css"] => fonts_css(store),
        ["ui", "fonts", file] => match UI_FONTS.iter().find(|(name, _)| name == file) {
            Some((_, bytes)) => Response::new(200, "font/woff2", bytes.to_vec())
                .header("cache-control", "max-age=31536000"),
            None => Response::empty(404),
        },
        _ => Response::empty(404),
    }
}

/// The maquettes folder (short label: parent/folder) and whether it is in a git repository.
pub fn workspace(store: &Store) -> Value {
    let ws = store.workspace();
    let name = |p: Option<&Path>| {
        p.and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
    };
    let label = match (name(ws.parent()), name(Some(&ws))) {
        (Some(parent), Some(folder)) => format!("{parent}/{folder}"),
        (_, Some(folder)) => folder,
        _ => ws.display().to_string(),
    };
    json!({"path": ws, "label": label, "git": crate::git::info(&ws)})
}

fn all_screens_page(store: &Store, p: &crate::store::Project) -> Result<Value, String> {
    // Every device page side by side, in media order, 600 apart.
    let pages: Vec<usize> = ["mobile", "tablet", "desktop"]
        .iter()
        .filter_map(|kind| p.pages.iter().position(|pg| pg.kind.as_deref() == Some(kind)))
        .collect();
    let (r, mut frames, tops) = render::side_by_side(store, p, &pages, 600.0);
    // A title above each media column.
    for (&idx, ids) in pages.iter().zip(&tops) {
        let column: Vec<&Value> = frames.iter().filter(|f| f["id"].as_str().is_some_and(|id| ids.iter().any(|i| i == id))).collect();
        let num = |f: &Value, k: &str| f[k].as_f64().unwrap_or(0.0);
        let (Some(x0), Some(y0)) = (column.iter().map(|f| num(f, "x")).reduce(f64::min), column.iter().map(|f| num(f, "y")).reduce(f64::min)) else {
            continue;
        };
        let x1 = column.iter().map(|f| num(f, "x") + num(f, "w")).fold(x0, f64::max);
        let kind = p.pages[idx].kind.as_deref().unwrap_or("");
        let name = crate::store::media_label(kind).unwrap_or(kind);
        frames.push(json!({"id": format!("media:{name}"), "kind": "media", "name": name, "x": x0, "y": y0, "w": x1 - x0, "h": 0}));
    }
    Ok(json!({
        "project": p.id,
        "page": ALL_SCREENS,
        "svg": r.svg,
        "bounds": [r.bounds.0, r.bounds.1, r.bounds.2, r.bounds.3],
        "frames": frames,
        "background": render::CANVAS_BG,
        "empty": tops.iter().all(Vec::is_empty),
        "name": "All screens",
        "links": {},
    }))
}

fn projects(store: &Store) -> Response {
    let list: Vec<Value> = store
        .list()
        .into_iter()
        .map(|(p, mtime)| {
            json!({
                "id": p.id, "name": p.name, "updated": mtime,
                "pages": p.pages.iter().map(|pg| json!({"id": pg.id, "name": pg.name, "kind": pg.kind, "device": pg.device, "empty": !pg.generated() && pg.children.is_empty()})).collect::<Vec<_>>(),
                "variables": p.variables.iter().map(|c| c.vars.len()).sum::<usize>(),
                "components": p.component_count(),
                "modes": modes(&p),
            })
        })
        .collect();
    Response::json(
        &json!({"projects": list, "state": store.state(), "workspace": store.workspace()}),
    )
}

/// Page id of the Screens view showing every device page side by side.
const ALL_SCREENS: &str = "screens:all";

/// A copy of the maquette with one more page: the device pages side by side (Mobile, Tablet,
/// Desktop), each moved right of the previous one. Returns it with the media columns.
/// One heavy render at a time: a burst of requests (thumbnails, refreshes while Claude works)
/// queues up instead of taking every core.
static RENDER: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn render_lock() -> std::sync::MutexGuard<'static, ()> {
    RENDER.lock().unwrap_or_else(|e| e.into_inner())
}

/// Variable modes of a maquette (from collections with several modes), e.g. ["light", "dark"].
pub fn modes(p: &crate::store::Project) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for c in p.variables.iter().filter(|c| c.modes.len() > 1) {
        for m in &c.modes {
            if !out.iter().any(|o| o.eq_ignore_ascii_case(m)) {
                out.push(m.clone());
            }
        }
    }
    out
}

/// The maquette seen in one mode (the viewer's light / dark switch): every page uses `mode`
/// for each collection that has it. None keeps the maquette as it is.
pub fn themed(p: std::sync::Arc<crate::store::Project>, mode: Option<&str>) -> std::sync::Arc<crate::store::Project> {
    let Some(mode) = mode.filter(|m| !m.is_empty()) else { return p };
    let collections: Vec<(String, String)> = p
        .variables
        .iter()
        .filter_map(|c| c.modes.iter().find(|m| m.eq_ignore_ascii_case(mode)).map(|m| (c.name.clone(), m.clone())))
        .collect();
    if collections.is_empty() {
        return p;
    }
    let mut q = (*p).clone();
    for page in q.pages.iter_mut() {
        for (c, m) in &collections {
            page.modes.insert(c.clone(), m.clone());
        }
    }
    std::sync::Arc::new(q)
}

fn page(store: &Store, project: &str, page: Option<&str>, mode: Option<&str>) -> Response {
    let res = (|| -> Result<Value, String> {
        let _render = render_lock();
        refresh_fonts(store);
        let shared = themed(store.load_shared(project)?, mode);
        if page == Some(ALL_SCREENS) {
            return all_screens_page(store, &shared);
        }
        let p = shared;
        let idx = p.page_index(page)?;
        let (r, frames) = render::page_view(store, &p, idx, Mode::Web, 0.0, false);
        Ok(json!({
            "project": p.id,
            "page": p.pages[idx].id,
            "svg": r.svg,
            "bounds": [r.bounds.0, r.bounds.1, r.bounds.2, r.bounds.3],
            "frames": frames,
            "background": p.pages[idx].background.clone().unwrap_or_else(|| render::CANVAS_BG.to_string()),
            "empty": !p.pages[idx].generated() && p.pages[idx].children.is_empty(),
            "name": p.pages[idx].name,
            "links": links(&p, idx),
        }))
    })();
    match res {
        Ok(v) => Response::json(&v),
        Err(e) => Response::error(404, e),
    }
}

/// Prototype links of a page (`link` props), for the presentation window: {node id: {screen,
/// page} | {url}}. A screen target is an id or a screen name; by name, a screen of the same
/// device page wins, then any device page.
fn links(p: &crate::store::Project, idx: usize) -> Value {
    fn walk(list: &[Value], out: &mut Vec<(String, String)>) {
        for v in list {
            if let (Some(id), Some(link)) = (v.get("id").and_then(Value::as_str), v.get("link").and_then(Value::as_str)) {
                out.push((id.to_string(), link.to_string()));
            }
            if let Some(Value::Array(kids)) = v.get("children") {
                walk(kids, out);
            }
        }
    }
    // Screens: frames at the top of a device page or in one of its sections.
    let screens = |pi: usize| -> Vec<(String, String)> {
        p.pages[pi]
            .children
            .iter()
            .flat_map(|v| if v.get("type").and_then(Value::as_str) == Some("section") { v.get("children").and_then(Value::as_array).cloned().unwrap_or_default() } else { vec![v.clone()] })
            .filter_map(|v| Some((v.get("id")?.as_str()?.to_string(), v.get("name").and_then(Value::as_str).unwrap_or("").to_string())))
            .collect()
    };
    let devices: Vec<usize> = (0..p.pages.len()).filter(|&i| matches!(p.pages[i].kind.as_deref(), Some("mobile" | "tablet" | "desktop"))).collect();
    let mut found = vec![];
    walk(&p.pages[idx].children, &mut found);
    let mut out = serde_json::Map::new();
    for (id, link) in found {
        let target = if link.contains("://") || link.starts_with("mailto:") {
            Some(json!({"url": link}))
        } else {
            std::iter::once(idx).chain(devices.iter().copied().filter(|&i| i != idx)).find_map(|pi| {
                screens(pi)
                    .into_iter()
                    .find(|(sid, name)| *sid == link || name.eq_ignore_ascii_case(&link))
                    .map(|(sid, _)| json!({"screen": sid, "page": p.pages[pi].id}))
            })
        };
        if let Some(t) = target {
            out.insert(id, t);
        }
    }
    Value::Object(out)
}

/// File name, MIME type and content of a tokens export.
pub fn token_file(p: &crate::store::Project, format: &str) -> (String, &'static str, String) {
    use crate::tokens_export as t;
    match format {
        "tailwind" | "tailwind-v4" => {
            (format!("{}-theme.css", p.id), "text/css", t::tailwind_v4(p))
        }
        "tailwind-v3" => (
            format!("{}-tailwind.config.js", p.id),
            "text/javascript",
            t::tailwind_v3(p),
        ),
        "css" => (format!("{}-tokens.css", p.id), "text/css", t::css(p)),
        _ => (
            format!("{}-tokens.json", p.id),
            "application/json",
            t::dtcg_json(p),
        ),
    }
}

/// Small PNG of a page for the maquette picker, cached until the maquette changes.
fn thumb(store: &Store, project: &str, page: Option<String>) -> Response {
    let res = (|| -> Result<Vec<u8>, String> {
        let id = safe_name(project).ok_or("bad project")?.to_string();
        let stamp = store
            .ids()
            .into_iter()
            .find(|(p, _)| *p == id)
            .map(|(_, m)| m)
            .ok_or("not found")?;
        let page = page.unwrap_or_default();
        let cache = store.root.join("thumbs").join(format!(
            "{id}-{}-{stamp}.png",
            safe_name(&page).unwrap_or("")
        ));
        if let Ok(bytes) = std::fs::read(&cache) {
            return Ok(bytes);
        }
        let _render = render_lock();
        refresh_fonts(store);
        let p = store.load_shared(&id)?;
        let idx = p.page_index(if page.is_empty() {
            None
        } else {
            Some(page.as_str())
        })?;
        let r = render::page(store, &p, idx, Mode::Raster, 40.0, true);
        let scale = (480.0 / r.bounds.2.max(r.bounds.3 * 1.6).max(1.0)).min(1.0);
        let png = render::png(&r.svg, scale)?;
        // Drop older thumbnails of this page ("kwitzy-p1-" is not a prefix of "kwitzy-v2-…").
        let prefix = format!("{id}-{}-", safe_name(&page).unwrap_or(""));
        if let Ok(rd) = std::fs::read_dir(store.root.join("thumbs")) {
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().starts_with(&prefix) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        let _ = std::fs::write(&cache, &png);
        Ok(png)
    })();
    match res {
        Ok(png) => Response::new(200, "image/png", png).header("cache-control", "no-cache"),
        Err(e) => Response::error(404, e),
    }
}

/// Import a .fig or Figma JSON file into a new maquette named after the file.
pub fn import_file(store: &Store, file: &Path) -> Result<crate::figma::Report, String> {
    let name = file
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.trim_end_matches(" (1)").to_string());
    let opts = crate::figma::Options {
        name,
        pages: vec![],
        refresh: false,
        detach: false,
        from_file: Some(file.to_path_buf()),
    };
    crate::figma::import(store, "local", &opts)
}

/// Add image files to a maquette's brief as references (images dropped on the app). Returns
/// the Moodboard page and the new reference ids.
pub fn add_references(store: &Store, project: &str, paths: &[String]) -> Result<Value, String> {
    let mut p = store.load(project)?;
    let mut refs: Vec<crate::brief::Reference> = paths
        .iter()
        .map(|path| crate::brief::Reference { src: path.clone(), ..Default::default() })
        .collect();
    let warnings = crate::brief::import_references(store, &p.id, &mut refs);
    refs.retain(|r| !r.src.is_empty());
    if refs.is_empty() {
        return Err(warnings.join("; "));
    }
    let ids = p.brief.add_references(refs);
    p.ensure_page("moodboard");
    store.save(&p)?;
    let page = p.pages.iter().find(|pg| pg.kind.as_deref() == Some("moodboard")).map(|pg| pg.id.clone());
    Ok(json!({"page": page, "ids": ids, "warnings": warnings}))
}

/// File name, MIME type and content of a node (or page) export: png | svg | pdf.
pub fn export_file(
    store: &Store,
    project: &str,
    id: Option<&str>,
    page: Option<&str>,
    format: &str,
    mode: Option<&str>,
) -> Result<(String, &'static str, Vec<u8>), String> {
    let p = themed(store.load_shared(project)?, mode);
    let idx = match id {
        Some(_) => 0,
        None => p.page_index(page)?,
    };
    let (bytes, mime, ext) = render::export(store, &p, id, idx, format, 2.0)?;
    let base = match id {
        Some(id) => node_name(&p, id).unwrap_or_else(|| id.to_string()),
        None => p.pages[idx].name.clone(),
    };
    let base: String = base
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == ' ' {
                c
            } else {
                '-'
            }
        })
        .collect();
    Ok((format!("{} - {}.{ext}", p.name, base.trim()), mime, bytes))
}

/// A layer as authored (for the inspector): its props without its children, plus the
/// component it comes from when it is a layer inside an instance ("n12/n3").
fn node_info(store: &Store, project: &str, id: &str) -> Response {
    let Ok(p) = store.load_shared(project) else {
        return Response::error(404, "maquette not found");
    };
    let root = id.split('/').next().unwrap_or(id);
    let Some(node) = p.find(id).or_else(|| p.find(root)) else {
        return Response::error(404, format!("node '{id}' not found"));
    };
    let mut props = node.clone();
    if let Some(o) = props.as_object_mut() {
        let kids = o.remove("children").and_then(|c| c.as_array().map(Vec::len)).unwrap_or(0);
        if kids > 0 {
            o.insert("children".into(), json!(format!("{kids} layer(s)")));
        }
    }
    Response::json(&json!({"id": id, "inside": (root != id).then_some(root), "node": props}))
}

/// Name of a node (or of the instance layer "n12/n3"), for file names.
fn node_name(p: &crate::store::Project, id: &str) -> Option<String> {
    p.find(id)
        .or_else(|| p.find(id.split('/').next()?))?
        .get("name")?
        .as_str()
        .map(str::to_string)
}

/// One pass over <workspace>/inbox: files are imported, then moved to inbox/imported
/// (or inbox/failed with an .error.txt). Call it every couple of seconds.
pub fn import_inbox(store: &Store) {
    let inbox = store.inbox_dir();
    let Ok(rd) = std::fs::read_dir(&inbox) else {
        return;
    };
    for e in rd.flatten() {
        let path = e.path();
        let ext = path
            .extension()
            .and_then(|x| x.to_str())
            .map(str::to_ascii_lowercase);
        if !matches!(ext.as_deref(), Some("fig") | Some("json")) {
            continue;
        }
        // Skip files still being written.
        let age = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .unwrap_or_default();
        if age < Duration::from_secs(2) {
            continue;
        }
        // Claim the file first: when two app windows watch the inbox, only one imports it.
        let claimed = inbox.join("importing").join(path.file_name().unwrap());
        let _ = std::fs::create_dir_all(inbox.join("importing"));
        if std::fs::rename(&path, &claimed).is_err() {
            continue;
        }
        let done = inbox.join("imported");
        let _ = std::fs::create_dir_all(&done);
        let result = import_file(store, &claimed);
        let target = match &result {
            Ok(r) => done.join(format!(
                "{}-{}",
                r.project,
                path.file_name().unwrap().to_string_lossy()
            )),
            Err(_) => inbox.join("failed").join(path.file_name().unwrap()),
        };
        if let Err(err) = &result {
            let _ = std::fs::create_dir_all(inbox.join("failed"));
            let _ = std::fs::write(target.with_extension("error.txt"), err);
        }
        let _ = std::fs::rename(&claimed, &target);
    }
}

fn fonts_css(store: &Store) -> Response {
    use resvg::usvg::fontdb::{Source, Style};
    refresh_fonts(store);
    let dirs = store.font_dirs();
    let db = text::db();
    let mut css = String::new();
    for face in db.faces() {
        // Font files are mapped once loaded (`text::init`).
        let (Source::File(path) | Source::SharedFile(path, _)) = &face.source else {
            continue;
        };
        if !dirs.iter().any(|d| path.starts_with(d)) {
            continue;
        }
        let Some(file) = path.file_name().and_then(|f| f.to_str()) else {
            continue;
        };
        let Some((family, _)) = face.families.first() else {
            continue;
        };
        let style = if face.style == Style::Italic {
            "italic"
        } else {
            "normal"
        };
        css += &format!(
            "@font-face{{font-family:'{}';src:url('/fonts/{}');font-weight:{};font-style:{}}}\n",
            family.replace('\'', ""),
            file,
            face.weight.0,
            style
        );
    }
    Response::new(200, "text/css", css).header("cache-control", "no-cache")
}

fn serve_file(dir: &Path, file: &str) -> Response {
    let Some(name) = safe_name(file) else {
        return Response::empty(400);
    };
    match std::fs::read(dir.join(name)) {
        Ok(bytes) => {
            Response::new(200, mime(name), bytes).header("cache-control", "max-age=31536000")
        }
        Err(_) => Response::empty(404),
    }
}

fn safe_name(f: &str) -> Option<&str> {
    (!f.contains('/') && !f.contains("..") && !f.starts_with('.')).then_some(f)
}

fn mime(f: &str) -> &'static str {
    match f.rsplit('.').next().unwrap_or("") {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// Reload the font database when fonts were installed by another process.
fn refresh_fonts(store: &Store) {
    use std::sync::Mutex;
    static LAST: Mutex<u128> = Mutex::new(0);
    let m = crate::store::mtime(&store.fonts_dir());
    let mut last = LAST.lock().unwrap();
    if *last != 0 && *last != m {
        text::reload();
    }
    *last = m;
}

/// A live update for the viewer: `change` (a maquette was modified, added or removed, with the
/// page that changed), `show` (the agent asked to show a page or node), `agent` (an agent used
/// a tool: name and time) or `annotations` (a maquette's annotations changed).
pub struct Event {
    pub name: &'static str,
    pub data: Value,
}

/// Detects changes between two polls (every ~250 ms).
pub struct Changes {
    snapshot: BTreeMap<String, u64>,
    notes: BTreeMap<String, u128>,
    shown: u64,
    agent: u64,
}

/// Page of a maquette whose file changed last: what the agent just edited.
fn edited_page(store: &Store, project: &str) -> Option<String> {
    std::fs::read_dir(store.project_dir(project).join("pages"))
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().strip_suffix(".json")?.to_string();
            Some((crate::store::mtime(&e.path()), name))
        })
        .max()
        .map(|(_, page)| page)
}

impl Changes {
    pub fn new(store: &Store) -> Changes {
        let snapshot: BTreeMap<String, u64> = store.ids().into_iter().collect();
        let state = store.state();
        Changes {
            notes: snapshot.keys().map(|id| (id.clone(), crate::annotations::stamp(store, id))).collect(),
            snapshot,
            shown: show_t(&state),
            agent: agent_t(&state),
        }
    }

    /// Events since the previous poll, in the order to send them.
    pub fn poll(&mut self, store: &Store) -> Vec<Event> {
        let mut events = vec![];
        let now: BTreeMap<String, u64> = store.ids().into_iter().collect();
        let state = store.state();
        let mut changed: Vec<String> = now
            .iter()
            .filter(|(k, v)| self.snapshot.get(*k) != Some(v))
            .map(|(k, _)| k.clone())
            .collect();
        changed.extend(self.snapshot.keys().filter(|k| !now.contains_key(*k)).cloned());
        // The most recently listed change goes last so the viewer ends up following it.
        for c in changed.iter().rev() {
            events.push(Event {
                name: "change",
                data: json!({"project": c, "page": edited_page(store, c)}),
            });
        }
        if !changed.is_empty() {
            self.snapshot = now;
        }
        for id in self.snapshot.keys() {
            let stamp = crate::annotations::stamp(store, id);
            if self.notes.get(id) != Some(&stamp) {
                self.notes.insert(id.clone(), stamp);
                events.push(Event { name: "annotations", data: json!({"project": id}) });
            }
        }
        let t = show_t(&state);
        if t != self.shown {
            self.shown = t;
            if let Some(show) = state.get("show") {
                events.push(Event { name: "show", data: show.clone() });
            }
        }
        let t = agent_t(&state);
        if t != self.agent {
            self.agent = t;
            if let Some(agent) = state.get("agent") {
                events.push(Event { name: "agent", data: agent.clone() });
            }
        }
        events
    }
}

fn agent_t(state: &serde_json::Map<String, Value>) -> u64 {
    state.get("agent").and_then(|a| a.get("t")).and_then(Value::as_u64).unwrap_or(0)
}

fn show_t(state: &serde_json::Map<String, Value>) -> u64 {
    state
        .get("show")
        .and_then(|s| s.get("t"))
        .and_then(Value::as_u64)
        .unwrap_or(0)
}

/// Value of a query string parameter (`a=1&b=x%20y`), percent-decoded.
fn query_param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        (percent_decode(&k.replace('+', " ")) == key).then(|| percent_decode(&v.replace('+', " ")))
    })
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < bytes.len() {
        // Decoded on bytes: "%" may be followed by a multi-byte character.
        if bytes[i] == b'%'
            && let Some(b) = bytes
                .get(i + 1..i + 3)
                .and_then(|h| std::str::from_utf8(h).ok())
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_and_paths() {
        assert_eq!(
            query_param("project=a%20b&page=p1", "project").as_deref(),
            Some("a b")
        );
        assert_eq!(
            query_param("project=a+b", "project").as_deref(),
            Some("a b")
        );
        assert_eq!(query_param("page=p1", "project"), None);
        assert_eq!(safe_name("../x"), None);
        assert_eq!(safe_name("logo.png"), Some("logo.png"));
    }

    #[test]
    fn routes() {
        let dir = std::env::temp_dir().join(format!("botgma-viewer-test-{}", std::process::id()));
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let get = |path: &str, query: &str| {
            handle(
                &store,
                &Request {
                    method: "GET",
                    path,
                    query,
                },
            )
        };
        let home = get("/", "");
        assert_eq!(
            (home.status, home.content_type),
            (200, "text/html; charset=utf-8")
        );
        let present = get("/present", "project=x&page=p4");
        assert_eq!(
            (present.status, present.content_type),
            (200, "text/html; charset=utf-8")
        );
        assert!(std::str::from_utf8(&present.body).unwrap().contains("id=\"screens\""));
        // Only the page's script runs: its nonce is in the policy, and nothing else is allowed.
        for page in [&home, &present] {
            let csp = &page.headers.iter().find(|(n, _)| *n == "content-security-policy").unwrap().1;
            let html = std::str::from_utf8(&page.body).unwrap();
            let nonce = csp.split("'nonce-").nth(1).unwrap().split('\'').next().unwrap();
            assert!(html.contains(&format!("<script nonce=\"{nonce}\">")));
            let script_src = csp.split(';').find(|d| d.trim().starts_with("script-src")).unwrap();
            assert_eq!(script_src.trim(), format!("script-src 'nonce-{nonce}'"));
            assert!(csp.contains("img-src 'self' data: blob:;"));
        }
        let list = get("/api/projects", "");
        assert_eq!(list.status, 200);
        let v: Value = serde_json::from_slice(&list.body).unwrap();
        assert!(v["projects"].is_array());
        assert_eq!(get("/api/page", "project=nope").status, 404);
        assert_eq!(get("/api/page", "").status, 400);
        assert_eq!(get("/assets/x/..%2Fsecret", "").status, 400);
        assert_eq!(get("/nope", "").status, 404);
        let post = handle(
            &store,
            &Request {
                method: "POST",
                path: "/api/projects",
                query: "",
            },
        );
        assert_eq!(post.status, 405);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A maquette with light/dark variables and one Mobile screen "Home" filled with $bg.
    fn demo(name: &str) -> (std::path::PathBuf, Store, String) {
        let dir = std::env::temp_dir().join(format!("botgma-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let mut p = store.create("Demo").unwrap();
        p.variables.push(crate::store::Collection {
            name: "Colors".into(),
            modes: vec!["Light".into(), "Dark".into()],
            vars: [("bg".to_string(), json!({"Light": "#ffffff", "Dark": "#123456"}))].into(),
        });
        let mut screen = json!({"type": "frame", "name": "Home", "w": 390, "h": 844, "fill": "$bg"});
        p.assign_ids(&mut screen, false);
        let id = screen["id"].as_str().unwrap().to_string();
        let mobile = p.page_index(Some("Mobile")).unwrap();
        p.pages[mobile].children.push(screen);
        store.save(&p).unwrap();
        (dir, store, id)
    }

    #[test]
    fn prototype_links() {
        let (dir, store, screen) = demo("viewer-links");
        let mut p = store.load("demo").unwrap();
        let mobile = p.page_index(Some("Mobile")).unwrap();
        let desktop = p.page_index(Some("Desktop")).unwrap();
        p.pages[desktop].children.push(json!({"id": "d1", "name": "Checkout", "w": 1440, "h": 900}));
        p.pages[mobile].children.push(json!({"id": "m2", "name": "Cart", "w": 390, "h": 844, "children": [
            {"id": "go-home", "w": 10, "h": 10, "link": "home"},
            {"id": "go-pay", "w": 10, "h": 10, "link": "Checkout"},
            {"id": "help", "w": 10, "h": 10, "link": "https://example.com/help"},
            {"id": "lost", "w": 10, "h": 10, "link": "Nowhere"}]}));
        store.save(&p).unwrap();
        let (_, page) = get(&store, "/api/page", "project=demo&page=Mobile");
        let links = &page["links"];
        // By name, case-insensitive, on the same page first, then on another device page.
        assert_eq!(links["go-home"], json!({"screen": screen, "page": p.pages[mobile].id}));
        assert_eq!(links["go-pay"], json!({"screen": "d1", "page": p.pages[desktop].id}));
        assert_eq!(links["help"], json!({"url": "https://example.com/help"}));
        assert!(links.get("lost").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    fn get(store: &Store, path: &str, query: &str) -> (u16, Value) {
        let r = handle(store, &Request { method: "GET", path, query });
        (r.status, serde_json::from_slice(&r.body).unwrap_or(Value::Null))
    }

    #[test]
    fn theme_all_screens_node_and_annotations() {
        let (dir, store, screen) = demo("viewer-views");
        let (_, list) = get(&store, "/api/projects", "");
        assert_eq!(list["projects"][0]["modes"], json!(["Light", "Dark"]));

        // Light / dark switch: the same page rendered with the other mode's values.
        let (status, light) = get(&store, "/api/page", "project=demo&page=Mobile");
        assert_eq!(status, 200);
        let (_, dark) = get(&store, "/api/page", "project=demo&page=Mobile&mode=dark");
        let (light, dark) = (light["svg"].as_str().unwrap(), dark["svg"].as_str().unwrap());
        assert!(light.contains("#ffffff") && !light.contains("#123456"));
        assert!(dark.contains("#123456"));

        // Every device page side by side, labelled by media.
        let (status, all) = get(&store, "/api/page", "project=demo&page=screens:all");
        assert_eq!(status, 200);
        assert_eq!(all["page"], "screens:all");
        assert!(all["frames"].as_array().unwrap().iter().any(|f| f["id"] == screen.as_str()));

        let (status, node) = get(&store, "/api/node", &format!("project=demo&id={screen}"));
        assert_eq!((status, node["node"]["name"].as_str()), (200, Some("Home")));
        assert_eq!(get(&store, "/api/node", "project=demo&id=nope").0, 404);

        let mobile = store.load("demo").unwrap().page(Some("Mobile")).unwrap().id.clone();
        crate::annotations::add(&store, "demo", &mobile, Some((screen.clone(), "Home".into())), "Bigger title", (390.0, 0.0)).unwrap();
        let (_, notes) = get(&store, "/api/annotations", "project=demo");
        assert_eq!(notes["annotations"][0]["text"], "Bigger title");
        assert_eq!(get(&store, "/api/workspace", "").0, 200);

        // Exports of the selection, in the theme shown.
        crate::text::init(&store.font_dirs());
        for (format, magic) in [("png", &b"\x89PNG"[..]), ("pdf", b"%PDF"), ("svg", b"<svg")] {
            let (name, _, bytes) = export_file(&store, "demo", Some(&screen), None, format, Some("dark")).unwrap();
            assert_eq!(name, format!("Demo - Home.{format}"));
            assert!(bytes.starts_with(magic), "{format}");
        }
        let (_, _, svg) = export_file(&store, "demo", Some(&screen), None, "svg", Some("dark")).unwrap();
        assert!(String::from_utf8(svg).unwrap().contains("#123456"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn dropped_images_go_to_the_moodboard() {
        let (dir, store, _) = demo("viewer-moodboard");
        crate::text::init(&store.font_dirs());
        // A maquette made before the Moodboard page.
        let mut p = store.load("demo").unwrap();
        p.pages.retain(|pg| pg.kind.as_deref() != Some("moodboard"));
        store.save(&p).unwrap();
        let png = dir.join("shot.png");
        std::fs::write(&png, crate::render::png("<svg xmlns='http://www.w3.org/2000/svg' width='4' height='3'/>", 1.0).unwrap()).unwrap();
        let files = [png.display().to_string(), dir.join("missing.png").display().to_string()];

        let added = add_references(&store, "demo", &files).unwrap();
        assert_eq!(added["ids"], json!(["r1"]));
        assert_eq!(added["warnings"].as_array().unwrap().len(), 1, "the missing file is reported");
        let p = store.load("demo").unwrap();
        assert!(p.brief.references[0].src.starts_with("asset:"));
        let page = p.page(Some("Moodboard")).unwrap();
        assert_eq!(added["page"], page.id.as_str());

        // The Moodboard view: a generated page showing the reference.
        let (_, list) = get(&store, "/api/projects", "");
        assert!(list["projects"][0]["pages"].as_array().unwrap().iter().any(|pg| pg["kind"] == "moodboard"));
        let (status, view) = get(&store, "/api/page", &format!("project=demo&page={}", page.id));
        assert_eq!((status, view["empty"].as_bool()), (200, Some(false)));
        assert!(view["frames"].as_array().unwrap().iter().any(|f| f["name"] == "References"), "{view}");
        assert!(add_references(&store, "demo", &files[1..]).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn live_events() {
        let (dir, store, screen) = demo("viewer-events");
        let mut changes = Changes::new(&store);
        assert!(changes.poll(&store).is_empty());
        let names = |events: Vec<Event>| events.into_iter().map(|e| (e.name, e.data)).collect::<Vec<_>>();

        // An edit names the page it touched, so the viewer refreshes only that view.
        std::thread::sleep(std::time::Duration::from_millis(20));
        let mut p = store.load("demo").unwrap();
        p.find_mut(&screen).unwrap()["name"] = json!("Welcome");
        store.save(&p).unwrap();
        let mobile = p.page(Some("Mobile")).unwrap().id.clone();
        let events = names(changes.poll(&store));
        assert_eq!(events, vec![("change", json!({"project": "demo", "page": mobile}))]);

        crate::annotations::add(&store, "demo", &mobile, None, "Note", (0.0, 0.0)).unwrap();
        store.set_state("agent", json!({"name": "Codex", "tool": "add", "t": 1}));
        store.set_state("show", json!({"project": "demo", "page": mobile, "t": 2}));
        let events: Vec<&str> = changes.poll(&store).iter().map(|e| e.name).collect();
        assert_eq!(events, vec!["annotations", "show", "agent"]);
        assert!(changes.poll(&store).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
