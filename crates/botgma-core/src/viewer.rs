//! The desktop app's viewer: the page and its routes, served through the app's own scheme
//! (`app://main/`; each request is answered with a status, a content type and bytes). Live
//! updates (the app's events) come from [`Changes`].

use crate::model::is_section;
use crate::render;
use crate::store::{Project, Store, safe_name};
use crate::svg::Mode;
use crate::text;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::Duration;

pub const VIEWER_HTML: &str = include_str!("viewer.html");
/// `window.botgma`, the page's bridge to the desktop app: first in the page's script.
const BRIDGE: &str = include_str!("bridge.js");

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
/// markup. Commands and events go through the web view's messages, not requests.
fn app_page(html: &str) -> Response {
    use std::hash::{BuildHasher, RandomState};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let nonce = format!("{:016x}", RandomState::new().hash_one(COUNT.fetch_add(1, Ordering::Relaxed)));
    let csp = format!(
        "default-src 'self'; script-src 'nonce-{nonce}'; style-src 'self' 'unsafe-inline'; \
         img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self'; \
         object-src 'none'; frame-src 'none'; worker-src 'none'; base-uri 'none'; form-action 'none'"
    );
    // Every script of the page gets the nonce (the theme's in <head>, the page's at the end); the
    // bridge comes first, in the first one.
    let tag = format!("<script nonce=\"{nonce}\">");
    let body = html.replacen("<script>", &format!("{tag}\n{BRIDGE}"), 1).replace("<script>", &tag);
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
        ["api", "projects"] => projects(store),
        // The routes of one maquette (`?project=`).
        ["api", route @ ("page" | "search" | "thumb" | "start" | "versions" | "annotations")] => {
            let Some(project) = q("project") else {
                return Response::error(400, "missing field `project`");
            };
            match *route {
                "page" => page(store, &project, q("page").as_deref(), q("mode").as_deref(), &q("have").unwrap_or_default()),
                "search" => search(store, &project),
                "thumb" => thumb(store, &project, q("page")),
                // The start card: whether project.md says anything yet.
                "start" => match crate::project_docs::untouched(store, &project) {
                    Ok(untouched) => Response::json(&json!({"untouched": untouched})),
                    Err(e) => Response::error(404, &e),
                },
                // The version selector: the versions kept, the one the maquette is at, and
                // whether it changed since.
                "versions" => match crate::versions::list(store, &project) {
                    Ok(versions) => Response::json(&json!(versions)),
                    Err(e) => Response::error(404, &e),
                },
                // "annotations"
                _ => annotations(store, &project),
            }
        }
        ["assets", project, file] => match (safe_name(project), q("w")) {
            (Some(p), Some(w)) => serve_resized(store, p, file, &w),
            (Some(p), None) => serve_file(&store.project_assets(p), file),
            _ => Response::empty(400),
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

/// A project's folder for the Mockups dialog: its short label (parent/folder), and its git
/// branch and whether it is on GitHub when it is a repository.
fn folder_json(store: &Store, id: &str) -> Value {
    let folder = store.work_folder(id);
    let name = |p: Option<&Path>| p.and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
    let label = match (name(folder.parent()), name(Some(&folder))) {
        (Some(parent), Some(f)) => format!("{parent}/{f}"),
        (_, Some(f)) => f,
        _ => folder.display().to_string(),
    };
    json!({"path": folder, "label": label, "git": git_info(&folder)})
}

/// `git::info` of a folder, kept 30 s: the project list reloads after each of an agent's edits,
/// and asking git again (two processes per project) every time would slow it down.
fn git_info(folder: &Path) -> Option<Value> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::Instant;
    /// When each folder was asked, and its answer.
    type Seen = HashMap<std::path::PathBuf, (Instant, Option<Value>)>;
    static CACHE: Mutex<Option<Seen>> = Mutex::new(None);
    let fresh = |t: &Instant| t.elapsed() < Duration::from_secs(30);
    if let Ok(cache) = CACHE.lock()
        && let Some((_, info)) = cache.as_ref().and_then(|c| c.get(folder)).filter(|(t, _)| fresh(t))
    {
        return info.clone();
    }
    let info = crate::git::info(folder);
    if let Ok(mut cache) = CACHE.lock() {
        cache.get_or_insert_with(HashMap::new).insert(folder.to_path_buf(), (Instant::now(), info.clone()));
    }
    info
}

/// The parts of a view for the viewer: each with its fingerprint, and its markup unless the
/// viewer already shows it (`have`: the fingerprints it shows, comma-separated). A refresh
/// after an agent's edit then carries only the layers that changed.
fn parts_json(parts: &[render::Part], have: &str) -> Vec<Value> {
    let have: std::collections::HashSet<&str> = have.split(',').filter(|h| !h.is_empty()).collect();
    parts
        .iter()
        .map(|p| {
            let hash = p.hash();
            if have.contains(hash.as_str()) {
                json!({"id": p.id, "hash": hash})
            } else {
                json!({"id": p.id, "hash": hash, "svg": p.svg})
            }
        })
        .collect()
}

fn projects(store: &Store) -> Response {
    let all = store.list();
    // Each folder asks git in its own thread: one after the other, they would add up before the
    // app draws its first page.
    let folders: Vec<Value> = std::thread::scope(|s| {
        let asks: Vec<_> = all.iter().map(|(p, _)| s.spawn(|| folder_json(store, &p.id))).collect();
        asks.into_iter().map(|a| a.join().unwrap_or(Value::Null)).collect()
    });
    let list: Vec<Value> = all
        .into_iter()
        .zip(folders)
        .map(|((p, mtime), folder)| {
            json!({
                "id": p.id, "name": p.name, "updated": mtime, "folder": folder,
                "pages": p.pages.iter().map(|pg| json!({"id": pg.id, "name": pg.name, "kind": pg.kind, "empty": !pg.generated() && pg.children.is_empty()})).collect::<Vec<_>>(),
                "modes": modes(&p),
                // What a tokens export holds: its variables and text styles.
                "tokens": {"variables": p.variables.iter().map(|c| c.vars.len()).sum::<usize>(), "styles": p.styles.text.len()},
            })
        })
        .collect();
    Response::json(
        &json!({"projects": list, "state": store.state()}),
    )
}

/// One heavy render at a time: a burst of requests (thumbnails, refreshes while Claude works)
/// queues up instead of taking every core.
static RENDER: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn render_lock() -> std::sync::MutexGuard<'static, ()> {
    RENDER.lock().unwrap_or_else(|e| e.into_inner())
}

/// Variable modes of a maquette (from collections with several modes), e.g. ["light", "dark"].
/// A collection whose modes all hold the same values counts as one mode: switching would show
/// nothing new.
pub fn modes(p: &crate::store::Project) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for c in p.variables.iter().filter(|c| c.modes.len() > 1 && modes_differ(c)) {
        for m in &c.modes {
            if !out.iter().any(|o| o.eq_ignore_ascii_case(m)) {
                out.push(m.clone());
            }
        }
    }
    out
}

/// Whether some variable of the collection has another value in one of its modes.
fn modes_differ(c: &crate::store::Collection) -> bool {
    c.vars.values().any(|v| {
        let Some(by_mode) = v.as_object() else { return false };
        let first = by_mode.get(&c.modes[0]);
        c.modes.iter().skip(1).any(|m| by_mode.get(m) != first)
    })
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

fn page(store: &Store, project: &str, page: Option<&str>, mode: Option<&str>, have: &str) -> Response {
    let res = (|| -> Result<Value, String> {
        let p = store.load_shared(project)?;
        let mut idx = p.page_index(page)?;
        // The Design system and Components pages are one view, the Library: either of them
        // opens it, under the Components page (else the first of them).
        let library = p.pages[idx].kind.as_deref().is_some_and(|k| render::LIBRARY.contains(&k));
        if library {
            let of_kind = |kind: &str| p.pages.iter().position(|pg| pg.kind.as_deref() == Some(kind));
            idx = of_kind("components").or_else(|| render::LIBRARY.iter().find_map(|k| of_kind(k))).unwrap_or(idx);
        }
        // Parts drawn before are found without waiting for a render, nor copying the maquette.
        let fonts = crate::store::mtime(&store.fonts_dir());
        let drawn = Drawn { maquette: p.clone(), page: idx, mode: mode.unwrap_or_default().to_string(), fonts, assets: assets_stamp(store, &p.id) };
        let view = drawn_parts(drawn, || {
            let _render = render_lock();
            refresh_fonts(store);
            let p = themed(p.clone(), mode);
            if library { render::library_parts(store, &p) } else { render::page_parts(store, &p, idx) }
        });
        let (x, y, w, h) = view.bounds;
        let offsets: serde_json::Map<String, Value> = view.offsets.iter().map(|(id, (dx, dy))| (id.clone(), json!([dx, dy]))).collect();
        let empty = if library {
            view.parts.is_empty()
        } else {
            !p.pages[idx].generated() && p.pages[idx].children.is_empty()
        };
        Ok(json!({
            "project": p.id,
            "page": p.pages[idx].id,
            "parts": parts_json(&view.parts, have),
            "bounds": [x, y, w, h],
            "frames": view.frames,
            "offsets": offsets,
            "background": p.pages[idx].background.clone().unwrap_or_else(|| render::CANVAS_BG.to_string()),
            "empty": empty,
        }))
    })();
    match res {
        Ok(v) => Response::json(&v),
        Err(e) => Response::error(404, e),
    }
}

/// What a page's parts are drawn from: the maquette as loaded (the store keeps that copy until
/// its files change), the page, the variable mode, the fonts and the images.
struct Drawn {
    maquette: std::sync::Arc<Project>,
    page: usize,
    mode: String,
    fonts: u128,
    assets: u128,
}

impl PartialEq for Drawn {
    fn eq(&self, other: &Drawn) -> bool {
        std::sync::Arc::ptr_eq(&self.maquette, &other.maquette)
            && (self.page, &self.mode, self.fonts, self.assets) == (other.page, &other.mode, other.fonts, other.assets)
    }
}

/// When the maquette's images last changed: an image replaced under the same name changes no
/// maquette file.
fn assets_stamp(store: &Store, project: &str) -> u128 {
    let dir = store.project_assets(project);
    let files = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| crate::store::mtime(&e.path()));
    files.chain(std::iter::once(crate::store::mtime(&dir))).max().unwrap_or(0)
}

/// The parts of `drawn`, drawn by `draw` unless one of the last pages asked was the same: going
/// back to a page, or to a mode, draws nothing again.
fn drawn_parts(drawn: Drawn, draw: impl FnOnce() -> render::PageParts) -> std::sync::Arc<render::PageParts> {
    use std::sync::{Arc, Mutex};
    /// Pages kept: each holds its maquette's copy too.
    const KEPT: usize = 8;
    static LAST: Mutex<Vec<(Drawn, Arc<render::PageParts>)>> = Mutex::new(Vec::new());
    // A poisoned lock still holds whole entries.
    let last = || LAST.lock().unwrap_or_else(|e| e.into_inner());
    {
        let mut last = last();
        if let Some(at) = last.iter().position(|(d, _)| *d == drawn) {
            let hit = last.remove(at);
            let parts = hit.1.clone();
            last.push(hit);
            return parts;
        }
    }
    // Drawn without holding the list: meanwhile, other requests find the pages kept.
    let parts = Arc::new(draw());
    let mut last = last();
    // The same page drawn for another request meanwhile: kept once.
    last.retain(|(d, _)| *d != drawn);
    if last.len() >= KEPT {
        last.remove(0);
    }
    last.push((drawn, parts.clone()));
    parts
}

/// File name and content of a tokens export (`tokens_export::file`), named after the maquette.
pub fn token_file(p: &crate::store::Project, format: &str) -> Result<(String, String), String> {
    let (name, body) = crate::tokens_export::file(p, format)?;
    Ok((format!("{}-{name}", p.id), body))
}

/// A layer the viewer titles: a frame or a section (the type the renderer infers), shown.
fn is_frame(v: &Value) -> bool {
    v.as_object().is_some_and(|o| {
        o.get("visible") != Some(&Value::Bool(false)) && matches!(crate::model::node_type(o).as_str(), "frame" | "section")
    })
}

/// The maquette's notes, open (`annotations`) and resolved (`done`, newest first), each with the
/// name of the screen it is on (`screen`), so the app says where a note is without opening its
/// page.
fn annotations(store: &Store, project: &str) -> Response {
    let notes = crate::annotations::list(store, project);
    let done = crate::annotations::done(store, project);
    let Ok(p) = store.load_shared(project) else {
        return Response::json(&json!({"annotations": notes, "done": done}));
    };
    // A note about another version is on that version's layers, not on the ones loaded.
    let versioned = notes.iter().chain(done.iter().map(|d| &d.note)).any(|n| n.version.is_some());
    let current = versioned.then(|| crate::versions::list(store, project).ok().map(|v| v.index.current)).flatten();
    let mut screens = NoteScreens::default();
    let mut with_screen = |n: &crate::annotations::Annotation, mut v: Value| {
        let here = n.version.is_none() || n.version == current;
        if let Some(name) = here.then(|| screens.of(store, &p, n)).flatten() {
            v["screen"] = json!(name);
        }
        v
    };
    let notes: Vec<Value> = notes.iter().map(|n| with_screen(n, json!(n))).collect();
    let done: Vec<Value> = done.iter().map(|d| with_screen(&d.note, json!(d))).collect();
    Response::json(&json!({"annotations": notes, "done": done}))
}

/// The screens of the notes of one request: each page with a note at a spot laid out once.
#[derive(Default)]
struct NoteScreens {
    ctx: Option<crate::layout::Ctx>,
    boxes: HashMap<usize, Vec<render::Placed>>,
}

impl NoteScreens {
    /// The screen a note is on: the one holding its layer, else the one under its pin.
    fn of(&mut self, store: &Store, p: &Project, n: &crate::annotations::Annotation) -> Option<String> {
        let idx = p.pages.iter().position(|pg| !n.general && n.page.as_deref() == Some(pg.id.as_str()))?;
        let pg = &p.pages[idx];
        let name = |s: &Value| s.get("name").and_then(Value::as_str).map(str::to_string);
        if let Some(s) = n.node.as_deref().and_then(|id| pg.screen_holding(id)) {
            return name(s);
        }
        let ctx = self.ctx.get_or_insert_with(|| render::ctx(store, p));
        let boxes = self.boxes.entry(idx).or_insert_with(|| {
            let ids: Vec<&str> = pg.screens().filter_map(|s| s.get("id").and_then(Value::as_str)).collect();
            render::boxes(ctx, p, idx, &ids)
        });
        let (x, y) = (n.x as f32, n.y as f32);
        let (id, _) = boxes.iter().find(|(_, (bx, by, w, h))| (*bx..=bx + w).contains(&x) && (*by..=by + h).contains(&y))?;
        pg.screens().find(|s| s.get("id").and_then(Value::as_str) == Some(id)).and_then(name)
    }
}

/// The named frames of every page the agent draws (not the generated ones), for the viewer's
/// search: screens, sections, component sets and frames, with their page.
fn search(store: &Store, project: &str) -> Response {
    let p = match store.load_shared(project) {
        Ok(p) => p,
        Err(e) => return Response::error(404, e),
    };
    let mut frames = vec![];
    for pg in p.pages.iter().filter(|pg| !pg.generated()) {
        let mut push = |v: &Value, kind: &str| {
            if let (Some(id), Some(name)) = (v.get("id").and_then(Value::as_str), v.get("name").and_then(Value::as_str)) {
                let kind = if v.get("set").is_some() { "component" } else { kind };
                frames.push(json!({"id": id, "name": name, "kind": kind, "page": pg.id}));
            }
        };
        let top = if pg.is_device() { "screen" } else { "frame" };
        for c in pg.children.iter().filter(|c| is_frame(c)) {
            if is_section(c) {
                // An untitled section ("Screens") is not on the canvas either: only its screens.
                if !render::generic_section(c.get("name").and_then(Value::as_str).unwrap_or("")) {
                    push(c, "section");
                }
                let kids = c.get("children").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
                for k in kids.iter().filter(|k| is_frame(k)) {
                    push(k, "screen");
                }
            } else {
                push(c, top);
            }
        }
    }
    Response::json(&json!({ "frames": frames }))
}

/// The first screen of a page: its first frame, or the first frame of its first section.
fn first_screen(page: &crate::store::Page) -> Option<String> {
    let id = |v: &Value| v.get("id").and_then(Value::as_str).map(str::to_string);
    page.children.iter().filter(|c| is_frame(c)).find_map(|c| {
        if is_section(c) {
            c.get("children").and_then(Value::as_array)?.iter().find(|k| is_frame(k)).and_then(id)
        } else {
            id(c)
        }
    })
}

/// Small PNG of a page for the maquette picker, cached until the maquette changes. Without a
/// page: the first screen of the first device page that has one (a page of many screens is
/// unreadable that small), else the first page.
fn thumb(store: &Store, project: &str, page: Option<String>) -> Response {
    let res = (|| -> Result<Vec<u8>, String> {
        let id = safe_name(project).ok_or("bad project")?.to_string();
        let stamp = store.updated(&id).ok_or("not found")?;
        let page = page.unwrap_or_default();
        // A folder per maquette, as for resized images ("-f": the whole first screen; older
        // ones, of whole pages or of a screen's top, are made again).
        let dir = store.root.join("thumbs").join(&id);
        let prefix = format!("{}-", safe_name(&page).unwrap_or(""));
        let cache = dir.join(format!("{prefix}{stamp}-f.png"));
        if let Ok(bytes) = std::fs::read(&cache) {
            return Ok(bytes);
        }
        let _render = render_lock();
        refresh_fonts(store);
        let p = store.load_shared(&id)?;
        let screen = if page.is_empty() {
            p.pages.iter().filter(|pg| pg.is_device()).find_map(first_screen)
        } else {
            None
        };
        let png = match screen {
            // The whole screen, within 480 × 360 (the card's picture at 2×), which shows it whole.
            Some(screen) => {
                let r = render::node(store, &p, &screen, Mode::Raster, None)?;
                let scale = (480.0 / r.bounds.2.max(1.0)).min(360.0 / r.bounds.3.max(1.0)).min(1.0);
                render::png(&r.svg, scale)?
            }
            None => {
                let idx = p.page_index(if page.is_empty() {
                    None
                } else {
                    Some(page.as_str())
                })?;
                let r = render::page(store, &p, idx, Mode::Raster, 40.0, true);
                render::png(&r.svg, (480.0 / r.bounds.2.max(r.bounds.3 * 1.6).max(1.0)).min(1.0))?
            }
        };
        // Drop older thumbnails of this page ("p1-" is not a prefix of "p12-…").
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with(&prefix) {
                let _ = std::fs::remove_file(e.path());
            }
        }
        let _ = std::fs::create_dir_all(&dir).map_err(|e| e.to_string()).and_then(|_| crate::store::write_atomic(&cache, &png));
        Ok(png)
    })();
    match res {
        // The page asks with the maquette's change time (`v=`): a new one is a new address.
        Ok(png) => Response::new(200, "image/png", png).header("cache-control", "max-age=31536000, immutable"),
        Err(e) => Response::error(404, e),
    }
}

/// Import a .fig or Figma JSON file into a new maquette, named after the file unless `name`
/// is given.
pub fn import_file(store: &Store, file: &Path, name: Option<String>) -> Result<crate::figma::Report, String> {
    let name = name.or_else(|| {
        file.file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.trim_end_matches(" (1)").to_string())
    });
    let opts = crate::figma::Options { name, from_file: Some(file.to_path_buf()), ..Default::default() };
    crate::figma::import(store, "local", &opts)
}

/// Add image files to a maquette's brief as references (images dropped on the app). Returns
/// the Inspiration page (in the Library) and the new reference ids.
pub fn add_references(store: &Store, project: &str, paths: &[String]) -> Result<Value, String> {
    let id = store.load_shared(project)?.id.clone();
    let mut refs: Vec<crate::brief::Reference> = paths
        .iter()
        .map(|path| crate::brief::Reference { src: path.clone(), ..Default::default() })
        .collect();
    let warnings = crate::brief::import_references(store, &id, &mut refs);
    refs.retain(|r| !r.src.is_empty());
    if refs.is_empty() {
        return Err(warnings.join("; "));
    }
    store.edit(&id, |p| {
        let ids = p.brief.add_references(refs);
        p.ensure_page("inspiration");
        let page = p.pages.iter().find(|pg| pg.kind.as_deref() == Some("inspiration")).map(|pg| pg.id.clone());
        Ok(json!({"page": page, "ids": ids, "warnings": warnings}))
    })
}

/// File name and content of a layer's export: png, webp, svg or pdf.
pub fn export_file(store: &Store, project: &str, id: &str, format: &str, mode: Option<&str>) -> Result<(String, Vec<u8>), String> {
    let p = themed(store.load_shared(project)?, mode);
    let bytes = render::export(store, &p, Some(id), 0, format, render::EXPORT_SCALE)?;
    let base = node_name(&p, id).unwrap_or_else(|| id.to_string());
    // Maquette and layer names are free text: no `/` or `..` may reach the file name.
    let safe = |name: &str| -> String {
        let name: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == ' ' { c } else { '-' }).collect();
        name.trim().to_string()
    };
    Ok((format!("{} - {}.{format}", safe(&p.name), safe(&base)), bytes))
}

/// The clipboard's content for a layer copied as `format`: PNG or lossless WebP at the export
/// scale, or SVG (text as outlines) as an image and as its markup, which design tools and code
/// editors paste. Each entry is a MIME type and its data.
pub fn copy_export(
    store: &Store,
    project: &str,
    id: &str,
    format: &str,
    mode: Option<&str>,
) -> Result<Vec<(&'static str, Vec<u8>)>, String> {
    if !["png", "webp", "svg"].contains(&format) {
        return Err(format!("copy: unknown format '{format}' (png, webp or svg)"));
    }
    let (name, bytes) = export_file(store, project, id, format, mode)?;
    let mut out = vec![(render::mime(&name), bytes)];
    if format == "svg" {
        out.push(("text/plain", out[0].1.clone()));
    }
    Ok(out)
}

/// Name of a node (or of the instance layer "n12/n3"), for file names.
fn node_name(p: &crate::store::Project, id: &str) -> Option<String> {
    p.find(id)
        .or_else(|| p.find(id.split('/').next()?))?
        .get("name")?
        .as_str()
        .map(str::to_string)
}

/// One pass over the inbox (`Store::inbox_dir`, ~/.botgma/inbox): files are imported, then moved
/// to inbox/imported (or inbox/failed with an .error.txt). Call it every couple of seconds.
pub fn import_inbox(store: &Store) {
    let inbox = store.inbox_dir();
    let Ok(rd) = std::fs::read_dir(&inbox) else {
        return;
    };
    for e in rd.flatten() {
        let (path, name) = (e.path(), e.file_name());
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
        let claimed = inbox.join("importing").join(&name);
        let _ = std::fs::create_dir_all(inbox.join("importing"));
        if std::fs::rename(&path, &claimed).is_err() {
            continue;
        }
        let done = inbox.join("imported");
        let _ = std::fs::create_dir_all(&done);
        let result = import_file(store, &claimed, None);
        let target = match &result {
            Ok(r) => done.join(format!("{}-{}", r.project, name.to_string_lossy())),
            Err(_) => inbox.join("failed").join(&name),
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
            Response::new(200, render::mime(name), bytes).header("cache-control", "max-age=31536000")
        }
        Err(_) => Response::empty(404),
    }
}

/// The widths the app loads an image at (`?w=`, the size it draws it at, ×2 on a Retina screen):
/// a page of large pictures stays light zoomed out, and sharp zoomed in.
pub const IMAGE_WIDTHS: [u32; 4] = [256, 512, 1024, 2048];

/// An image of a maquette at one of [`IMAGE_WIDTHS`]: made once and cached on this machine (not
/// in the mockups folder); the original when it is not wider, or not a raster image.
fn serve_resized(store: &Store, project: &str, file: &str, width: &str) -> Response {
    let (Some(name), Some(width)) = (safe_name(file), width.parse::<u32>().ok().filter(|w| IMAGE_WIDTHS.contains(w))) else {
        return Response::empty(400);
    };
    let dir = store.project_assets(project);
    let path = dir.join(name);
    // Vectors and GIFs (animations), and files that are no image (a 404), as they are.
    if !render::resizable(name) || imagesize::size(&path).is_err() {
        return serve_file(&dir, file);
    }
    let png = match render::resized_file(&render::image_cache(store, project), &path, width) {
        // Not wider than asked: the original.
        Ok(copy) if copy == path => return serve_file(&dir, file),
        Ok(copy) => std::fs::read(copy).map_err(|e| e.to_string()),
        Err(e) => Err(e),
    };
    let png = match png {
        // A photo as PNG can weigh more than the original: the original then.
        Ok(png) if std::fs::metadata(&path).is_ok_and(|m| png.len() as u64 >= m.len()) => return serve_file(&dir, file),
        Ok(png) => png,
        Err(e) => return Response::error(500, e),
    };
    Response::new(200, "image/png", png).header("cache-control", "max-age=31536000")
}

/// Reloads the font database when another process installed fonts; returns when the fonts
/// folder last changed.
fn refresh_fonts(store: &Store) -> u128 {
    use std::sync::Mutex;
    static LAST: Mutex<u128> = Mutex::new(0);
    let m = crate::store::mtime(&store.fonts_dir());
    // A poisoned lock still holds a usable timestamp.
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if *last != 0 && *last != m {
        text::reload();
    }
    *last = m;
    m
}

/// A live update for the viewer: `change` (a maquette was modified, added or removed, with the
/// page that changed), `show` (the agent asked to show a page or node), `agent` (an agent used
/// a tool: name and time), `annotations` (a maquette's annotations changed) or `project_doc` (its
/// project.md changed).
pub struct Event {
    pub name: &'static str,
    pub data: Value,
}

/// Detects changes between two polls (every ~250 ms).
pub struct Changes {
    snapshot: BTreeMap<String, crate::store::Stamp>,
    notes: BTreeMap<String, u128>,
    project_docs: BTreeMap<String, u128>,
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
        let stamps = store.stamps();
        let state = store.state();
        Changes {
            notes: stamps.iter().map(|(id, dir, _)| (id.clone(), crate::annotations::stamp(dir))).collect(),
            project_docs: stamps.iter().map(|(id, dir, _)| (id.clone(), crate::project_docs::stamp(dir))).collect(),
            snapshot: stamps.into_iter().map(|(id, _, s)| (id, s)).collect(),
            shown: stamp_of(&state, "show"),
            agent: stamp_of(&state, "agent"),
        }
    }

    /// Events since the previous poll, in the order to send them.
    pub fn poll(&mut self, store: &Store) -> Vec<Event> {
        let mut events = vec![];
        // Each maquette's folder found once per poll: finding it reads the project list.
        let stamps = store.stamps();
        let dirs: BTreeMap<&str, &std::path::Path> = stamps.iter().map(|(id, dir, _)| (id.as_str(), dir.as_path())).collect();
        let now: BTreeMap<String, crate::store::Stamp> = stamps.iter().map(|(id, _, s)| (id.clone(), s.clone())).collect();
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
        // Files beside the maquette's own: its annotations, and its project.md (the start card
        // reads it; changed by the agent or in the user's editor).
        for id in self.snapshot.keys() {
            let Some(dir) = dirs.get(id.as_str()) else { continue };
            for (name, stamps, stamp) in [
                ("annotations", &mut self.notes, crate::annotations::stamp(dir)),
                ("project_doc", &mut self.project_docs, crate::project_docs::stamp(dir)),
            ] {
                if stamps.get(id) != Some(&stamp) {
                    stamps.insert(id.clone(), stamp);
                    events.push(Event { name, data: json!({"project": id}) });
                }
            }
        }
        // Read on each poll: its stamps keep its size, and two writes within one tick of a coarse
        // clock would look the same by time and size.
        let state = store.state();
        for (name, last) in [("show", &mut self.shown), ("agent", &mut self.agent)] {
            let t = stamp_of(&state, name);
            if t != *last {
                *last = t;
                if let Some(data) = state.get(name) {
                    events.push(Event { name, data: data.clone() });
                }
            }
        }
        events
    }
}

/// When the request in shared state `key` ("show", "agent") was made: its `t`.
fn stamp_of(state: &serde_json::Map<String, Value>, key: &str) -> u64 {
    state.get(key).and_then(|v| v.get("t")).and_then(Value::as_u64).unwrap_or(0)
}

/// Value of a query string parameter (`a=1&b=x%20y`), percent-decoded.
fn query_param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        (percent_decode(&k.replace('+', " ")) == key).then(|| percent_decode(&v.replace('+', " ")))
    })
}

/// A path segment with every byte but letters, digits and `-._~` percent-encoded: a file name
/// with `#`, `?`, `%` or a space reaches [`handle`] whole.
pub(crate) fn percent_encode(segment: &str) -> String {
    segment
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub(crate) fn percent_decode(s: &str) -> String {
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

    /// The `--name: value;` pairs of the CSS block that starts at `start` in the viewer page.
    fn css_vars(start: &str) -> std::collections::HashMap<String, String> {
        let at = VIEWER_HTML.find(start).unwrap_or_else(|| panic!("no `{start}` in viewer.html")) + start.len();
        let block = &VIEWER_HTML[at..at + VIEWER_HTML[at..].find('}').unwrap()];
        block
            .split(';')
            .filter_map(|decl| {
                // A comment before a declaration is not part of it.
                let decl = decl.rsplit("*/").next()?.trim();
                let (name, value) = decl.strip_prefix("--")?.split_once(':')?;
                Some((name.trim().to_string(), value.trim().to_string()))
            })
            .collect()
    }

    #[test]
    fn the_viewer_page_draws_the_maquettes_colors_and_corners() {
        // The app's own maquette (botgma/, Theme) says what the page looks like: its variables
        // and the page's CSS variables must not drift apart.
        let maquette: Value = serde_json::from_str(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../botgma/maquette.json")).unwrap()).unwrap();
        let theme = maquette["variables"].as_array().unwrap().iter().find(|c| c["name"] == "Theme").unwrap()["vars"].clone();
        let (light, dark) = (css_vars(":root {"), css_vars("@media (prefers-color-scheme: dark) {\n    :root {"));
        // `var(--x)` is the value of --x in that mode; #fff is #ffffff.
        fn resolve(name: &str, mode: &std::collections::HashMap<String, String>, light: &std::collections::HashMap<String, String>) -> String {
            let v = mode.get(name).or_else(|| light.get(name)).unwrap_or_else(|| panic!("no --{name} in viewer.html"));
            match v.strip_prefix("var(--").and_then(|r| r.strip_suffix(')')) {
                Some(other) => resolve(other, mode, light),
                None if v.len() == 4 && v.starts_with('#') => v.chars().flat_map(|c| if c == '#' { vec![c] } else { vec![c, c] }).collect(),
                None => v.to_lowercase(),
            }
        }
        let in_maquette = |var: &str, mode: &str| -> Value {
            let v = &theme[var];
            if v.is_object() { v[mode].clone() } else { v.clone() }
        };
        let colors = ["ui", "ink", "muted", "line", "subtle", "button", "button-hover", "fixed-ink", "on-bad", "orange", "lavender", "lime", "lime-hover", "blue", "pink", "handle", "void", "label", "focus", "ok", "bad"];
        for (mode, css) in [("light", &light), ("dark", &dark)] {
            for c in colors {
                assert_eq!(Value::String(resolve(c, css, &light)), in_maquette(&format!("color.{c}"), mode), "--{c} ({mode}) and the maquette's color.{c}");
            }
        }
        for (var, css) in [("radius.container", "r-tile"), ("radius.element", "r-control"), ("radius.small", "r-small")] {
            assert_eq!(light[css], format!("{}px", theme[var]), "--{css} and the maquette's {var}");
        }
        // A bar: its controls (size.bar) and the container's padding on both sides.
        let bar = theme["size.bar"].as_u64().unwrap() + 2 * theme["space.container"].as_u64().unwrap();
        assert_eq!(light["bar-h"], format!("{bar}px"), "--bar-h and the maquette's size.bar + 2 × space.container");
    }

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
    fn images_at_the_width_drawn() {
        // A "#" in the data folder's path: the renderer still finds the cached copies.
        let dir = std::env::temp_dir().join(format!("botgma-viewer-images-#{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let p = store.create("Demo").unwrap();
        let assets = store.project_assets(&p.id);
        std::fs::create_dir_all(&assets).unwrap();
        // A 1200×600 picture of one color.
        let picture = |color: &str| {
            let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="600"><rect width="1200" height="600" fill="{color}"/></svg>"#);
            let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).unwrap();
            let mut pix = resvg::tiny_skia::Pixmap::new(1200, 600).unwrap();
            resvg::render(&tree, resvg::tiny_skia::Transform::identity(), &mut pix.as_mut());
            pix.encode_png().unwrap()
        };
        let png = picture("#f00");
        std::fs::write(assets.join("photo.png"), &png).unwrap();
        let get = |query: &str| handle(&store, &Request { method: "GET", path: &format!("/assets/{}/photo.png", p.id), query });
        let small = get("w=256");
        assert_eq!((small.status, small.content_type), (200, "image/png"));
        let size = imagesize::blob_size(&small.body).unwrap();
        assert_eq!((size.width, size.height), (256, 128));
        // Made once: the same bytes from the cache.
        assert_eq!(get("w=256").body, small.body);
        // Not wider than the original: the original.
        assert_eq!(get("w=2048").body, png);
        assert_eq!(get("").body, png);
        // Only the widths the app uses.
        assert_eq!(get("w=300").status, 400);
        assert_eq!(get("w=x").status, 400);

        // "demo" + "photo-x.png" and "demo-photo" + "x.png" keep their own small copies.
        let other = store.create("Demo photo").unwrap();
        assert_eq!(other.id, "demo-photo");
        std::fs::write(assets.join("photo-x.png"), picture("#00f")).unwrap();
        std::fs::create_dir_all(store.project_assets(&other.id)).unwrap();
        std::fs::write(store.project_assets(&other.id).join("x.png"), picture("#0f0")).unwrap();
        let small = |project: &str, file: &str| handle(&store, &Request { method: "GET", path: &format!("/assets/{project}/{file}"), query: "w=256" }).body;
        let (blue, green) = (small("demo", "photo-x.png"), small("demo-photo", "x.png"));
        assert_ne!(blue, green);
        assert_eq!(small("demo", "photo-x.png"), blue);
        let cached: usize = ["demo", "demo-photo"].iter().map(|id| std::fs::read_dir(store.root.join("thumbs/images").join(id)).unwrap().count()).sum();
        // Each at 1024, then 512 from it, then 256 from that: the original is decoded once.
        assert_eq!(cached, 9, "photo.png, photo-x.png and x.png at 1024, 512 and 256");

        // A raster render (an agent's, an export) draws a copy as wide as it needs: 300 px at 1×
        // takes the 512 px copy, made again here; at 4× (1,200 px), the original.
        crate::text::init(&store.font_dirs());
        let mut demo = store.load(&p.id).unwrap();
        let idx = demo.page_index(Some("Mobile")).unwrap();
        let mut photo = json!({"type": "image", "name": "Photo", "src": "asset:photo.png", "w": 300, "h": 150});
        demo.assign_ids(&mut photo, false);
        demo.pages[idx].children.push(photo);
        let cache = store.root.join("thumbs/images").join(&p.id);
        let _ = std::fs::remove_dir_all(&cache);
        let r = render::page(&store, &demo, idx, Mode::Raster, 0.0, false);
        let copies = || -> Vec<String> { std::fs::read_dir(&cache).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect() };
        let at_4x = imagesize::blob_size(&render::png(&r.svg, 4.0).unwrap()).unwrap();
        assert_eq!(((at_4x.width, at_4x.height), copies().len()), ((1200, 600), 0));
        let at_1x = imagesize::blob_size(&render::png(&r.svg, 1.0).unwrap()).unwrap();
        assert_eq!((at_1x.width, at_1x.height), (300, 150));
        let mut made = copies();
        made.sort();
        assert!(made.len() == 2 && made[0].starts_with("photo.png-1024-") && made[1].starts_with("photo.png-512-"), "{made:?}");

        // Cover in a 100×300 box draws the 2:1 picture 600 px wide: the 1024 px copy, no smaller.
        let page = &mut demo.pages[idx].children;
        let photo = page.last_mut().unwrap();
        (photo["w"], photo["h"], photo["fit"]) = (json!(100), json!(300), json!("cover"));
        let _ = std::fs::remove_dir_all(&cache);
        let r = render::page(&store, &demo, idx, Mode::Raster, 0.0, false);
        render::png(&r.svg, 1.0).unwrap();
        assert!(matches!(copies().as_slice(), [one] if one.starts_with("photo.png-1024-")), "{:?}", copies());
        let _ = std::fs::remove_dir_all(dir);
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
        // Only the page's script runs: its nonce is in the policy, and nothing else is allowed.
        let csp = &home.headers.iter().find(|(n, _)| *n == "content-security-policy").unwrap().1;
        let html = std::str::from_utf8(&home.body).unwrap();
        let nonce = csp.split("'nonce-").nth(1).unwrap().split('\'').next().unwrap();
        assert!(html.contains(&format!("<script nonce=\"{nonce}\">\n{BRIDGE}")), "the bridge comes first in the page's first script");
        assert_eq!(html.matches(&format!("<script nonce=\"{nonce}\">")).count(), VIEWER_HTML.matches("<script>").count(), "every script has the nonce");
        assert!(VIEWER_HTML.matches("<script>").count() > 1 && !html.contains("<script>"));
        // No frames, workers or plugins: the page embeds nothing that could run on its own.
        for directive in ["frame-src 'none'", "worker-src 'none'", "object-src 'none'"] {
            assert!(csp.contains(directive), "{directive}");
        }
        let script_src = csp.split(';').find(|d| d.trim().starts_with("script-src")).unwrap();
        assert_eq!(script_src.trim(), format!("script-src 'nonce-{nonce}'"));
        assert!(csp.contains("img-src 'self' data: blob:;"));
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

    #[test]
    fn the_library_shows_the_design_system_bento_and_the_components_on_one_canvas() {
        let (dir, store, _) = demo("viewer-library");
        crate::text::init(&store.font_dirs());
        let mut p = store.load("demo").unwrap();
        let comps = p.page_index(Some("Components")).unwrap();
        let comps_id = p.pages[comps].id.clone();
        p.pages[comps].children = vec![json!({"id": "b1", "type": "frame", "name": "Button", "component": "Button", "x": 100, "y": 50, "w": 120, "h": 40})];
        store.save(&p).unwrap();
        let title = |page: &Value, name: &str| page["frames"].as_array().unwrap().iter().find(|f| f["kind"] == "section" && f["name"] == name).cloned();

        // The Design system and the Components open the Library, under the Components page.
        for asked in ["Components", "Design%20system"] {
            let (status, page) = get(&store, "/api/page", &format!("project=demo&page={asked}"));
            assert_eq!((status, page["page"].as_str()), (200, Some(comps_id.as_str())), "{asked}");
        }
        let (_, page) = get(&store, "/api/page", "project=demo&page=Components");
        // The Components keep their place; the Design system ends 240 to their left, tops aligned.
        assert_eq!(page["offsets"][&comps_id], json!([0.0, 0.0]));
        assert_eq!(page["offsets"].as_object().unwrap().len(), 2);
        assert!(page["parts"].as_array().unwrap().iter().any(|part| part["id"] == "b1"));
        let ds = title(&page, "Design system").unwrap();
        let n = |f: &Value, k: &str| f[k].as_f64().unwrap();
        assert!((n(&ds, "x") + n(&ds, "w") - (100.0 - 240.0)).abs() < 0.5, "{ds}");
        assert!((n(&ds, "y") - 50.0).abs() < 0.5, "{ds}");
        assert!(title(&page, "Icons").is_none() && title(&page, "Inspiration").is_none());
        // Its bento: the demo's $bg in both modes, and no token name.
        let svg: String = page["parts"].as_array().unwrap().iter().filter_map(|part| part["svg"].as_str()).collect();
        assert!(svg.contains("#ffffff") && svg.contains("#123456"), "both modes of $bg");
        assert!(!svg.contains("$bg") && !svg.contains(">bg<"), "no names");
        assert!(page.get("groups").is_none(), "no device groups any more");

        // The Icons, the Inspiration and another page show alone, unmoved.
        for asked in ["Icons", "Inspiration", "Mobile"] {
            let (_, alone) = get(&store, "/api/page", &format!("project=demo&page={asked}"));
            assert_eq!(alone["page"].as_str(), Some(p.page(Some(asked)).unwrap().id.as_str()), "{asked}");
            assert_eq!(alone["offsets"].as_object().unwrap().len(), 1, "{asked}");
        }

        // An older maquette without a Components page: the Library of its Design system.
        p.pages.remove(comps);
        store.save(&p).unwrap();
        let (status, page) = get(&store, "/api/page", "project=demo&page=Design%20system");
        let first = p.page(Some("Design system")).unwrap().id.clone();
        assert_eq!((status, page["page"].as_str()), (200, Some(first.as_str())));
        assert_eq!(page["offsets"].as_object().unwrap().len(), 1);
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

    fn get(store: &Store, path: &str, query: &str) -> (u16, Value) {
        let r = handle(store, &Request { method: "GET", path, query });
        (r.status, serde_json::from_slice(&r.body).unwrap_or(Value::Null))
    }

    #[test]
    fn a_dark_mode_equal_to_light_is_no_mode() {
        let (dir, store, _) = demo("viewer-same-modes");
        let mut p = store.load(&store.list()[0].0.id).unwrap();
        p.variables[0].vars = [
            ("bg".to_string(), json!({"Light": "#ffffff", "Dark": "#ffffff"})),
            ("radius".to_string(), json!(8)),
        ]
        .into();
        store.save(&p).unwrap();
        let (_, list) = get(&store, "/api/projects", "");
        assert_eq!(list["projects"][0]["modes"], json!([]));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn theme_and_annotations() {
        let (dir, store, screen) = demo("viewer-views");
        let (_, list) = get(&store, "/api/projects", "");
        assert_eq!(list["projects"][0]["modes"], json!(["Light", "Dark"]));
        // The demo's one variable ($bg) and no text style.
        assert_eq!(list["projects"][0]["tokens"], json!({"variables": 1, "styles": 0}));

        // ⌘C: the screen as PNG, WebP (RIFF…WEBP) or SVG, the SVG also as text.
        crate::text::init(&store.font_dirs());
        let png = copy_export(&store, "demo", &screen, "png", None).unwrap();
        assert_eq!((png.len(), png[0].0, &png[0].1[..4]), (1, "image/png", &b"\x89PNG"[..]));
        let webp = copy_export(&store, "demo", &screen, "webp", None).unwrap();
        assert_eq!((webp[0].0, &webp[0].1[..4], &webp[0].1[8..12]), ("image/webp", &b"RIFF"[..], &b"WEBP"[..]));
        let svg = copy_export(&store, "demo", &screen, "svg", None).unwrap();
        assert_eq!((svg[0].0, svg[1].0), ("image/svg+xml", "text/plain"));
        assert!(String::from_utf8_lossy(&svg[1].1).contains("<svg"));
        assert!(copy_export(&store, "demo", &screen, "pdf", None).is_err());

        // Light / dark switch: the same page rendered with the other mode's values.
        let (status, light) = get(&store, "/api/page", "project=demo&page=Mobile");
        assert_eq!(status, 200);
        let (_, dark) = get(&store, "/api/page", "project=demo&page=Mobile&mode=dark");
        let (light, dark) = (light["parts"][0]["svg"].as_str().unwrap(), dark["parts"][0]["svg"].as_str().unwrap());
        assert!(light.contains("#ffffff") && !light.contains("#123456"));
        assert!(dark.contains("#123456"));

        // The start card: a new maquette's project.md is still the template.
        assert_eq!(get(&store, "/api/start", "project=demo"), (200, json!({"untouched": true})));
        assert_eq!(get(&store, "/api/start", "project=nope").0, 404);
        assert_eq!(get(&store, "/api/start", "").0, 400);
        // The version selector: the maquette is its default version, then an alternative of it.
        let default = json!({"id": 0, "description": "", "created": 0});
        assert_eq!(get(&store, "/api/versions", "project=demo"), (200, json!({"versions": [default], "current": 0, "next": 1})));
        let v1 = crate::versions::create(&store, "demo", crate::versions::DEFAULT, "Darker").unwrap();
        let alternative = json!({"id": 1, "description": "Darker", "created": v1.created});
        assert_eq!(get(&store, "/api/versions", "project=demo"), (200, json!({"versions": [default, alternative], "current": 1, "next": 2})));
        assert_eq!(get(&store, "/api/versions", "project=nope").0, 404);
        assert_eq!(get(&store, "/api/versions", "").0, 400);

        // The notes' screens come from the laid-out pages.
        crate::text::init(&store.font_dirs());
        let mobile = store.load("demo").unwrap().page(Some("Mobile")).unwrap().id.clone();
        crate::annotations::add(&store, "demo", crate::annotations::Author::User, Some(&mobile), Some((screen.clone(), "Home".into())), "Bigger title", (Some(390.0), Some(0.0))).unwrap();
        let (_, notes) = get(&store, "/api/annotations", "project=demo");
        assert_eq!(notes["annotations"][0]["text"], "Bigger title");
        assert_eq!((notes["annotations"][0]["author"].as_str(), notes["annotations"][0]["page"].as_str()), (Some("user"), Some(mobile.as_str())));
        // The agent's notes come with their author and the user's replies (the page lists them apart).
        crate::annotations::add(&store, "demo", crate::annotations::Author::Agent, None, None, "Proposal: a bolder title", (None, None)).unwrap();
        crate::annotations::reply(&store, "demo", "a2", crate::annotations::Author::User, "Go").unwrap();
        let (_, notes) = get(&store, "/api/annotations", "project=demo");
        let agent = &notes["annotations"][1];
        assert_eq!((agent["author"].as_str(), agent["general"].as_bool(), agent["page"].as_str()), (Some("agent"), Some(true), Some("")));
        // Each note says the screen it is on: the one holding its layer, else the one under its
        // pin; none for a note on the whole maquette or off every screen.
        let mut p = store.load("demo").unwrap();
        let mut settings = json!({"type": "frame", "name": "Settings", "x": 500, "w": 390, "h": 844, "children": [{"type": "text", "name": "Title", "text": "Settings"}]});
        p.assign_ids(&mut settings, false);
        let title = settings["children"][0]["id"].as_str().unwrap().to_string();
        let at = p.page_index(Some("Mobile")).unwrap();
        p.pages[at].children.push(settings);
        store.save(&p).unwrap();
        let note = |node: Option<(String, String)>, x: f64, y: f64| crate::annotations::add(&store, "demo", crate::annotations::Author::User, Some(&mobile), node, "Note", (Some(x), Some(y))).unwrap();
        // A layer of Settings whose pin was left over Home: its layer wins.
        note(Some((title, "Title".into())), 100.0, 100.0);
        note(None, 600.0, 10.0);
        note(None, 450.0, 10.0);
        let (_, notes) = get(&store, "/api/annotations", "project=demo");
        let screens: Vec<Option<&str>> = notes["annotations"].as_array().unwrap().iter().map(|n| n["screen"].as_str()).collect();
        assert_eq!(screens, [Some("Home"), None, Some("Settings"), Some("Settings"), None]);
        // A resolved note leaves the open ones for `done`, newest first, its screen still named.
        crate::annotations::resolve(&store, "demo", &["a1".into()], Some("Claude Code")).unwrap();
        let (_, notes) = get(&store, "/api/annotations", "project=demo");
        assert_eq!(notes["annotations"].as_array().unwrap().len(), 4);
        let done = &notes["done"][0];
        assert_eq!((done["id"].as_str(), done["by"].as_str(), done["screen"].as_str()), (Some("a1"), Some("Claude Code"), Some("Home")));
        assert_eq!((agent["replies"][0]["author"].as_str(), agent["replies"][0]["text"].as_str()), (Some("user"), Some("Go")));
        // Each project with its folder.
        let (_, list) = get(&store, "/api/projects", "");
        assert_eq!(list["projects"][0]["folder"]["label"], "workspace/demo");

        // Exports of the selection, in the theme shown.
        for (format, magic) in [("png", &b"\x89PNG"[..]), ("webp", b"RIFF"), ("pdf", b"%PDF"), ("svg", b"<svg")] {
            let (name, bytes) = export_file(&store, "demo", &screen, format, Some("dark")).unwrap();
            assert_eq!(name, format!("Demo - Home.{format}"));
            assert!(bytes.starts_with(magic), "{format}");
        }
        // Images at 3×: the 390×844 screen gives 1170×2532, in PNG and in a WebP that decodes.
        let (_, png) = export_file(&store, "demo", &screen, "png", None).unwrap();
        let size = imagesize::blob_size(&png).unwrap();
        assert_eq!((size.width, size.height), (1170, 2532));
        let (_, webp) = export_file(&store, "demo", &screen, "webp", Some("dark")).unwrap();
        let mut decoder = image_webp::WebPDecoder::new(std::io::Cursor::new(&webp)).unwrap();
        assert_eq!(decoder.dimensions(), (1170, 2532));
        let mut pixels = vec![0; decoder.output_buffer_size().unwrap()];
        decoder.read_image(&mut pixels).unwrap();
        assert_eq!(&pixels[..4], &[0x12, 0x34, 0x56, 0xff]);
        assert_eq!(export_file(&store, "demo", &screen, "gif", None).unwrap_err(), "unknown format 'gif': png, webp, svg or pdf");
        let (_, svg) = export_file(&store, "demo", &screen, "svg", Some("dark")).unwrap();
        assert!(String::from_utf8(svg).unwrap().contains("#123456"));
        // Free-text maquette names never put a folder in the file name.
        let mut p = store.load("demo").unwrap();
        p.name = "Web / ../x".into();
        store.save(&p).unwrap();
        let (name, _) = export_file(&store, "demo", &screen, "svg", None).unwrap();
        assert_eq!(name, "Web - ---x - Home.svg");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn search_lists_every_page_and_thumbnails_show_a_screen() {
        let (dir, store, home) = demo("viewer-search");
        let mut p = store.load("demo").unwrap();
        let mut section = json!({"type": "section", "name": "Onboarding", "children": [
            {"type": "frame", "name": "Welcome", "w": 390, "h": 844, "fill": "#eeeeee"},
            {"type": "frame", "name": "Hidden", "w": 390, "h": 844, "visible": false}
        ]});
        p.assign_ids(&mut section, false);
        let welcome = section["children"][0]["id"].as_str().unwrap().to_string();
        // A section named like the view has no title on the canvas: only its screens are found.
        let mut untitled = json!({"type": "section", "name": "Screens", "children": [
            {"type": "frame", "name": "Settings", "w": 390, "h": 844}
        ]});
        p.assign_ids(&mut untitled, false);
        let settings = untitled["children"][0]["id"].as_str().unwrap().to_string();
        let mobile = p.page_index(Some("Mobile")).unwrap();
        p.pages[mobile].children.push(section);
        p.pages[mobile].children.push(untitled);
        store.save(&p).unwrap();
        let mobile = p.pages[mobile].id.clone();

        // Every titled frame of the pages the agent draws, with its page and kind.
        let (status, found) = get(&store, "/api/search", "project=demo");
        assert_eq!(status, 200);
        let found: Vec<(String, String, String)> = found["frames"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| (f["id"].as_str().unwrap().to_string(), f["kind"].as_str().unwrap().to_string(), f["page"].as_str().unwrap().to_string()))
            .collect();
        assert!(found.contains(&(home.clone(), "screen".into(), mobile.clone())), "{found:?}");
        assert!(found.contains(&(welcome, "screen".into(), mobile.clone())), "{found:?}");
        assert!(found.contains(&(settings, "screen".into(), mobile.clone())), "{found:?}");
        assert_eq!(found.iter().filter(|(_, kind, _)| kind == "section").count(), 1, "{found:?}");
        assert_eq!(found.len(), 4, "hidden layers, untitled sections and generated pages are left out: {found:?}");
        assert_eq!(get(&store, "/api/search", "").0, 400);
        assert_eq!(get(&store, "/api/search", "project=nope").0, 404);

        // The picker's thumbnail: the whole first screen (390 × 844) within 480 × 360, its
        // proportions kept (360 high, 390 × 360 / 844 ≈ 166 wide), not the page of screens.
        crate::text::init(&store.font_dirs());
        let thumb = handle(&store, &Request { method: "GET", path: "/api/thumb", query: "project=demo" });
        assert_eq!(thumb.status, 200);
        let size = imagesize::blob_size(&thumb.body).unwrap();
        assert!((166..=167).contains(&size.width) && (360..=361).contains(&size.height), "{size:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_page_asked_again_is_not_drawn_again() {
        let (dir, store, _) = demo("viewer-drawn");
        let loaded = store.load_shared("demo").unwrap();
        let draws = std::cell::Cell::new(0);
        let ask = |maquette: &std::sync::Arc<Project>, mode: &str| {
            let drawn = Drawn { maquette: maquette.clone(), page: 0, mode: mode.into(), fonts: 1, assets: 1 };
            drawn_parts(drawn, || {
                draws.set(draws.get() + 1);
                render::page_parts(&store, maquette, 0)
            })
        };
        // Asked right after: other tests' pages cannot push it out of the cache meanwhile.
        ask(&loaded, "");
        ask(&loaded, "");
        assert_eq!(draws.get(), 1);
        ask(&loaded, "dark");
        ask(&loaded, "dark");
        assert_eq!(draws.get(), 2, "each mode drawn once");
        // Changed on disk, the maquette is another copy: drawn again.
        let mut p = store.load("demo").unwrap();
        p.name = "Demo 2".into();
        store.save(&p).unwrap();
        let reloaded = store.load_shared("demo").unwrap();
        assert!(!std::sync::Arc::ptr_eq(&loaded, &reloaded));
        ask(&reloaded, "");
        assert_eq!(draws.get(), 3);
        // An image replaced under the same name: its folder's stamp changes.
        let assets = store.project_assets("demo");
        std::fs::create_dir_all(&assets).unwrap();
        let before = assets_stamp(&store, "demo");
        std::thread::sleep(std::time::Duration::from_millis(5));
        std::fs::write(assets.join("hero.png"), b"new").unwrap();
        assert!(assets_stamp(&store, "demo") > before);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_refresh_carries_only_the_layers_that_changed() {
        let (dir, store, home) = demo("viewer-parts");
        let mut p = store.load("demo").unwrap();
        let mobile = p.page_index(Some("Mobile")).unwrap();
        p.pages[mobile].children.push(json!({"id": "cart", "name": "Cart", "w": 390, "h": 844, "radius": 24, "fill": "$bg"}));
        store.save(&p).unwrap();
        let parts = |have: &str| {
            let (status, page) = get(&store, "/api/page", &format!("project=demo&page=Mobile&have={have}"));
            assert_eq!(status, 200);
            page["parts"].as_array().unwrap().clone()
        };
        let first = parts("");
        assert_eq!(first.iter().map(|x| x["id"].as_str().unwrap()).collect::<Vec<_>>(), [home.as_str(), "cart"]);
        assert!(first.iter().all(|x| x["svg"].as_str().unwrap().starts_with("<g data-part=")));
        // Each part defines its own clips: no id is defined twice in the page.
        let ids: Vec<String> = first
            .iter()
            .flat_map(|x| x["svg"].as_str().unwrap().split(" id=\"").skip(1).map(|r| r.split('"').next().unwrap().to_string()).collect::<Vec<_>>())
            .collect();
        assert!(!ids.is_empty());
        assert_eq!(ids.iter().collect::<std::collections::HashSet<_>>().len(), ids.len(), "{ids:?}");

        // The agent edits Cart: Home comes back without its markup, Cart with its new one.
        let have = first.iter().map(|x| x["hash"].as_str().unwrap()).collect::<Vec<_>>().join(",");
        let mut p = store.load("demo").unwrap();
        p.find_mut("cart").unwrap()["name"] = json!("Basket");
        p.find_mut("cart").unwrap()["opacity"] = json!(0.5);
        store.save(&p).unwrap();
        let next = parts(&have);
        assert_eq!(next[0]["hash"], first[0]["hash"]);
        assert!(next[0].get("svg").is_none());
        assert_ne!(next[1]["hash"], first[1]["hash"]);
        assert!(next[1]["svg"].as_str().unwrap().contains("opacity"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn texts_come_with_bars_for_the_zoomed_out_view() {
        let (dir, store, home) = demo("viewer-bars");
        crate::text::init(&store.font_dirs());
        let mut p = store.load("demo").unwrap();
        p.find_mut(&home).unwrap()["children"] = json!([{"id": "t1", "text": "Hello\nworld, again", "size": 20, "color": "#ff0000"}]);
        store.save(&p).unwrap();
        let (_, page) = get(&store, "/api/page", "project=demo&page=Mobile");
        let svg = page["parts"][0]["svg"].as_str().unwrap().to_string();
        let bars = svg.split("class=\"mq-bars\"").nth(1).expect("bars").split("</g>").next().unwrap().to_string();
        let widths: Vec<f32> = bars.split("width=\"").skip(1).map(|r| r.split('"').next().unwrap().parse().unwrap()).collect();
        assert_eq!(widths.len(), 2, "one bar per line: {bars}");
        assert!(widths[0] > 20.0 && widths[1] > widths[0], "as wide as the lines: {widths:?}");
        assert!(bars.contains("#ff0000"), "in the text's color: {bars}");
        // Exports, renders and code have no bars.
        let p = store.load("demo").unwrap();
        let mobile = p.page_index(Some("Mobile")).unwrap();
        for mode in [Mode::Web, Mode::Raster] {
            assert!(!render::page(&store, &p, mobile, mode, 0.0, false).svg.contains("mq-bars"));
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_page_bounds_hold_screens_past_their_section_width() {
        // A section given the width of one screen, holding two side by side: the view's bounds
        // reach the second one (1440 + 80 + 1440), or the canvas could never scroll to it.
        let (dir, store, _) = demo("viewer-section-overflow");
        crate::text::init(&store.font_dirs());
        let mut p = store.load("demo").unwrap();
        let screen = |name: &str| json!({"type": "frame", "name": name, "w": 1440, "h": 900});
        let mut section = json!({"type": "section", "name": "Annotate", "x": 0, "y": 0, "w": 1440, "h": 900,
                                 "layout": "row", "gap": 80, "children": [screen("Notes"), screen("Note")]});
        p.assign_ids(&mut section, false);
        let desktop = p.page_index(Some("Desktop")).unwrap();
        p.pages[desktop].children = vec![section];
        store.save(&p).unwrap();
        let (_, page) = get(&store, "/api/page", "project=demo&page=Desktop");
        assert_eq!(page["bounds"], json!([0.0, 0.0, 2960.0, 900.0]));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_image_whose_name_needs_escaping_is_served() {
        let (dir, store, home) = demo("viewer-image-href");
        crate::text::init(&store.font_dirs());
        let mut p = store.load("demo").unwrap();
        let png = crate::render::png("<svg xmlns='http://www.w3.org/2000/svg' width='4' height='3'/>", 1.0).unwrap();
        let assets = store.project_assets("demo");
        std::fs::create_dir_all(&assets).unwrap();
        std::fs::write(assets.join("logo #2 é%.png"), &png).unwrap();
        p.find_mut(&home).unwrap()["children"] = json!([{"id": "i1", "type": "image", "src": "asset:logo #2 é%.png", "w": 40, "h": 30}]);
        store.save(&p).unwrap();
        let (_, page) = get(&store, "/api/page", "project=demo&page=Mobile");
        let svg = page["parts"][0]["svg"].as_str().unwrap();
        let href = svg.split("<image href=\"").nth(1).unwrap().split('"').next().unwrap();
        let (path, query) = href.split_once('?').unwrap_or((href, ""));
        assert_eq!(path, "/assets/demo/logo%20%232%20%C3%A9%25.png");
        let served = handle(&store, &Request { method: "GET", path, query });
        assert_eq!((served.status, served.body), (200, png));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn inbox_files_are_imported_once_and_failures_kept_with_their_error() {
        let dir = std::env::temp_dir().join(format!("botgma-viewer-inbox-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        crate::text::init(&store.font_dirs());
        let inbox = store.inbox_dir();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/figma-components.json");
        std::fs::copy(&fixture, inbox.join("Kit.json")).unwrap();
        std::fs::write(inbox.join("broken.json"), "{").unwrap();
        std::fs::write(inbox.join("notes.txt"), "not a Figma file").unwrap();
        // Written long enough ago to be whole; a file just written may still be copying.
        let old = std::time::SystemTime::now() - Duration::from_secs(10);
        for f in ["Kit.json", "broken.json", "notes.txt"] {
            std::fs::File::options().write(true).open(inbox.join(f)).unwrap().set_modified(old).unwrap();
        }
        std::fs::write(inbox.join("fresh.json"), std::fs::read(&fixture).unwrap()).unwrap();

        // Two app windows watch the inbox: each file is claimed, and imported, once.
        let windows: Vec<_> = (0..2)
            .map(|_| {
                let dir = dir.clone();
                std::thread::spawn(move || import_inbox(&Store::open_at(dir.join("machine"), dir.join("workspace"))))
            })
            .collect();
        for w in windows {
            w.join().unwrap();
        }
        let names = |d: &str| -> Vec<String> {
            let mut v: Vec<String> = std::fs::read_dir(inbox.join(d)).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
            v.sort();
            v
        };
        let projects: Vec<String> = store.ids().into_iter().map(|(id, _)| id).collect();
        assert_eq!(projects, ["kit"]);
        assert_eq!(store.load("kit").unwrap().name, "Kit");
        assert_eq!(names("imported"), ["kit-Kit.json"]);
        assert_eq!(names("failed"), ["broken.error.txt", "broken.json"]);
        assert!(!std::fs::read_to_string(inbox.join("failed/broken.error.txt")).unwrap().is_empty());
        assert!(names("importing").is_empty());
        // Files that are not Figma files, and a file still being written, stay where they are.
        assert!(inbox.join("notes.txt").exists() && inbox.join("fresh.json").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn fonts_are_served_and_listed_in_fonts_css() {
        let dir = std::env::temp_dir().join(format!("botgma-viewer-fonts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let get = |path: &str| handle(&store, &Request { method: "GET", path, query: "" });
        // An installed font file (any font of this machine, copied in Botgma's fonts folder).
        crate::text::init(&[]);
        let system = text::db().faces().find_map(|f| match &f.source {
            resvg::usvg::fontdb::Source::File(p) | resvg::usvg::fontdb::Source::SharedFile(p, _) if p.extension().is_some_and(|e| e == "ttf") => Some(p.to_path_buf()),
            _ => None,
        });
        let system = system.expect("a .ttf font on this machine");
        let bytes = std::fs::read(&system).unwrap();
        std::fs::write(store.fonts_dir().join("Brand Sans.ttf"), &bytes).unwrap();
        // A font left in the older folder of maquettes is served too.
        std::fs::create_dir_all(store.workspace().join("fonts")).unwrap();
        std::fs::write(store.workspace().join("fonts/old.ttf"), b"old").unwrap();

        let font = get("/fonts/Brand%20Sans.ttf");
        assert_eq!((font.status, font.content_type, font.body.len()), (200, "font/ttf", bytes.len()));
        assert_eq!(get("/fonts/old.ttf").body, b"old");
        assert_eq!(get("/fonts/missing.ttf").status, 404);
        assert_eq!(get("/fonts/..%2Fconfig.json").status, 400);

        // fonts.css declares the installed fonts, and only them. Every test shares the font
        // database, and others may load their own fonts in between, many times: try again until it holds.
        let listed = (0..100).any(|_| {
            text::init(&store.font_dirs());
            let css = get("/fonts.css");
            let body = String::from_utf8(css.body).unwrap();
            css.content_type == "text/css" && body.contains("src:url('/fonts/Brand Sans.ttf')") && !body.contains(&system.display().to_string())
        });
        assert!(listed);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn dropped_images_go_to_the_inspiration_page() {
        let (dir, store, _) = demo("viewer-inspiration");
        crate::text::init(&store.font_dirs());
        // A maquette without an Inspiration page.
        let mut p = store.load("demo").unwrap();
        p.pages.retain(|pg| pg.kind.as_deref() != Some("inspiration"));
        store.save(&p).unwrap();
        let png = dir.join("shot.png");
        std::fs::write(&png, crate::render::png("<svg xmlns='http://www.w3.org/2000/svg' width='4' height='3'/>", 1.0).unwrap()).unwrap();
        let files = [png.display().to_string(), dir.join("missing.png").display().to_string()];

        let added = add_references(&store, "demo", &files).unwrap();
        assert_eq!(added["ids"], json!(["r1"]));
        assert_eq!(added["warnings"].as_array().unwrap().len(), 1, "the missing file is reported");
        let p = store.load("demo").unwrap();
        assert!(p.brief.references[0].src.starts_with("asset:"));
        let page = p.page(Some("Inspiration")).unwrap();
        assert_eq!(added["page"], page.id.as_str());

        // A generated page showing the reference.
        let (_, list) = get(&store, "/api/projects", "");
        assert!(list["projects"][0]["pages"].as_array().unwrap().iter().any(|pg| pg["kind"] == "inspiration"));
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

        crate::annotations::add(&store, "demo", crate::annotations::Author::User, Some(&mobile), None, "Note", (Some(0.0), Some(0.0))).unwrap();
        store.set_state("agent", json!({"name": "Codex", "tool": "add", "t": 1}));
        store.set_state("show", json!({"project": "demo", "page": mobile, "t": 2}));
        let events: Vec<&str> = changes.poll(&store).iter().map(|e| e.name).collect();
        assert_eq!(events, vec!["annotations", "show", "agent"]);
        assert!(changes.poll(&store).is_empty());
        // project.md changes (the agent writes it, or the user in their editor): the start card
        // checks it again. Another document does not.
        std::thread::sleep(std::time::Duration::from_millis(20));
        crate::project_docs::write(&store, "demo", "research", "# Research\n").unwrap();
        assert!(changes.poll(&store).is_empty());
        crate::project_docs::write(&store, "demo", "project.md", "# Project\n\nSplit expenses.\n").unwrap();
        assert_eq!(names(changes.poll(&store)), vec![("project_doc", json!({"project": "demo"}))]);

        // A page file written over in place (an editor, a script): its folder keeps its time.
        std::thread::sleep(std::time::Duration::from_millis(20));
        let file = store.project_dir("demo").join("pages").join(format!("{mobile}.json"));
        std::fs::write(&file, r#"{"children": []}"#).unwrap();
        assert_eq!(names(changes.poll(&store)), vec![("change", json!({"project": "demo", "page": mobile}))]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
