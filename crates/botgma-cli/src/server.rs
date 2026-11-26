//! Read-only web viewer: serves the page SVGs and pushes live updates (SSE).

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::http::{StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use botgma_core::render;
use botgma_core::store::Store;
use botgma_core::svg::Mode;
use botgma_core::text;
use futures_util::stream::{self, Stream};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::convert::Infallible;
use std::time::{Duration, UNIX_EPOCH};

const VIEWER: &str = include_str!("viewer.html");

/// Bind the port; returns None when another instance already serves the viewer.
pub fn bind(port: u16) -> Option<std::net::TcpListener> {
    let l = std::net::TcpListener::bind(("127.0.0.1", port)).ok()?;
    l.set_nonblocking(true).ok()?;
    Some(l)
}

pub fn serve(store: Store, listener: std::net::TcpListener) {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("tokio runtime");
    rt.block_on(async move {
        let app = Router::new()
            .route("/", get(|| async { Html(VIEWER) }))
            .route("/api/projects", get(projects))
            .route("/api/page", get(page))
            .route("/api/events", get(events))
            .route("/api/thumb", get(thumb))
            .route("/api/tokens", get(tokens))
            .route(
                "/api/import",
                post(import).layer(DefaultBodyLimit::max(1024 * 1024 * 1024)),
            )
            .route("/assets/{project}/{file}", get(asset))
            .route("/fonts/{file}", get(font_file))
            .route("/fonts.css", get(fonts_css))
            .with_state(store.clone());
        tokio::spawn(watch_inbox(store));
        let listener = tokio::net::TcpListener::from_std(listener).expect("listener");
        let _ = axum::serve(listener, app).await;
    });
}

async fn projects(State(store): State<Store>) -> Response {
    let out = tokio::task::spawn_blocking(move || {
        let list: Vec<Value> = store
            .list()
            .into_iter()
            .map(|(p, mtime)| {
                json!({
                    "id": p.id, "name": p.name, "updated": mtime,
                    "pages": p.pages.iter().map(|pg| json!({"id": pg.id, "name": pg.name, "kind": pg.kind, "device": pg.device, "empty": !pg.generated() && pg.children.is_empty()})).collect::<Vec<_>>(),
                    "variables": p.variables.iter().map(|c| c.vars.len()).sum::<usize>(),
                    "components": p.components().values().map(|v| v.len()).sum::<usize>() / 2,
                })
            })
            .collect();
        json!({"projects": list, "state": store.state(), "workspace": store.workspace()})
    })
    .await
    .unwrap_or(json!({}));
    axum::Json(out).into_response()
}

#[derive(Deserialize)]
struct PageQuery {
    project: String,
    page: Option<String>,
}

async fn page(State(store): State<Store>, Query(q): Query<PageQuery>) -> Response {
    let res = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        refresh_fonts(&store);
        let p = store.load(&q.project)?;
        let idx = p.page_index(q.page.as_deref())?;
        let r = render::page(&store, &p, idx, Mode::Web, 0.0, false);
        Ok(json!({
            "project": p.id,
            "page": p.pages[idx].id,
            "svg": r.svg,
            "bounds": [r.bounds.0, r.bounds.1, r.bounds.2, r.bounds.3],
            // A generated page carries its own title: no canvas label.
            "frames": if p.pages[idx].generated() { vec![] } else { render::frames(&store, &p, idx) },
            "background": p.pages[idx].background.clone().unwrap_or_else(|| render::CANVAS_BG.to_string()),
            "empty": !p.pages[idx].generated() && p.pages[idx].children.is_empty(),
            "name": p.pages[idx].name,
        }))
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    match res {
        Ok(v) => axum::Json(v).into_response(),
        Err(e) => (StatusCode::NOT_FOUND, e).into_response(),
    }
}

fn mtime(path: &std::path::Path) -> u128 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// Reload the font database when fonts were installed by another process.
fn refresh_fonts(store: &Store) {
    use std::sync::Mutex;
    static LAST: Mutex<u128> = Mutex::new(0);
    let m = mtime(&store.fonts_dir());
    let mut last = LAST.lock().unwrap();
    if *last != 0 && *last != m {
        text::reload();
    }
    *last = m;
}

fn snapshot(store: &Store) -> BTreeMap<String, u128> {
    store
        .ids()
        .into_iter()
        .map(|(id, m)| (id, m as u128))
        .collect()
}

async fn events(State(store): State<Store>) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let init = (snapshot(&store), show_t(&store), Vec::<Event>::new());
    let s = stream::unfold(
        (store, init),
        |(store, (mut snap, mut shown, mut queue))| async move {
            loop {
                if let Some(ev) = queue.pop() {
                    return Some((Ok(ev), (store, (snap, shown, queue))));
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
                let now = snapshot(&store);
                let state = store.state();
                let mut changed: Vec<String> = now
                    .iter()
                    .filter(|(k, v)| snap.get(*k) != Some(v))
                    .map(|(k, _)| k.clone())
                    .collect();
                changed.extend(snap.keys().filter(|k| !now.contains_key(*k)).cloned());
                if !changed.is_empty() {
                    let active_page = if state.get("project").and_then(Value::as_str)
                        == changed.first().map(String::as_str)
                    {
                        state.get("page").cloned()
                    } else {
                        None
                    };
                    for c in changed {
                        let data = json!({"project": c, "page": active_page});
                        queue.push(Event::default().event("change").data(data.to_string()));
                    }
                    snap = now;
                }
                let t = show_t(&store);
                if t != shown {
                    shown = t;
                    if let Some(show) = state.get("show") {
                        queue.insert(0, Event::default().event("show").data(show.to_string()));
                    }
                }
            }
        },
    );
    Sse::new(s).keep_alive(KeepAlive::default())
}

fn show_t(store: &Store) -> u64 {
    store
        .state()
        .get("show")
        .and_then(|s| s.get("t"))
        .and_then(Value::as_u64)
        .unwrap_or(0)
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

async fn serve_file(dir: std::path::PathBuf, file: String) -> Response {
    let Some(name) = safe_name(&file) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    match tokio::fs::read(dir.join(name)).await {
        Ok(bytes) => (
            [
                (header::CONTENT_TYPE, mime(name)),
                (header::CACHE_CONTROL, "max-age=31536000"),
            ],
            bytes,
        )
            .into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn asset(
    State(store): State<Store>,
    Path((project, file)): Path<(String, String)>,
) -> Response {
    match safe_name(&project) {
        Some(p) => serve_file(store.project_assets(p), file).await,
        None => StatusCode::BAD_REQUEST.into_response(),
    }
}

#[derive(Deserialize)]
struct TokensQuery {
    project: String,
    format: Option<String>,
}

/// Download the maquette's variables and text styles as JSON / Tailwind / CSS.
async fn tokens(State(store): State<Store>, Query(q): Query<TokensQuery>) -> Response {
    let res = tokio::task::spawn_blocking(move || -> Result<(String, &'static str, String), String> {
        let p = store.load_shared(&q.project)?;
        Ok(match q.format.as_deref().unwrap_or("json") {
            "tailwind" | "tailwind-v4" => (format!("{}-theme.css", p.id), "text/css", botgma_core::tokens_export::tailwind_v4(&p)),
            "tailwind-v3" => (format!("{}-tailwind.config.js", p.id), "text/javascript", botgma_core::tokens_export::tailwind_v3(&p)),
            "css" => (format!("{}-tokens.css", p.id), "text/css", botgma_core::tokens_export::css(&p)),
            _ => (format!("{}-tokens.json", p.id), "application/json", botgma_core::tokens_export::dtcg_json(&p)),
        })
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    match res {
        Ok((name, mime, body)) => (
            [(header::CONTENT_TYPE, mime.to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\""))],
            body,
        )
            .into_response(),
        Err(e) => (StatusCode::NOT_FOUND, e).into_response(),
    }
}

#[derive(Deserialize)]
struct ThumbQuery {
    project: String,
    page: Option<String>,
}

/// Small PNG of a page for the maquette picker, cached until the maquette changes.
async fn thumb(State(store): State<Store>, Query(q): Query<ThumbQuery>) -> Response {
    let res = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
        let id = safe_name(&q.project).ok_or("bad project")?.to_string();
        let stamp = store
            .ids()
            .into_iter()
            .find(|(p, _)| *p == id)
            .map(|(_, m)| m)
            .ok_or("not found")?;
        let page = q.page.unwrap_or_default();
        let cache = store.root.join("thumbs").join(format!(
            "{id}-{}-{stamp}.png",
            safe_name(&page).unwrap_or("")
        ));
        if let Ok(bytes) = std::fs::read(&cache) {
            return Ok(bytes);
        }
        refresh_fonts(&store);
        let p = store.load_shared(&id)?;
        let idx = p.page_index(if page.is_empty() {
            None
        } else {
            Some(page.as_str())
        })?;
        let r = render::page(&store, &p, idx, Mode::Raster, 40.0, true);
        let scale = (480.0 / r.bounds.2.max(r.bounds.3 * 1.6).max(1.0)).min(1.0);
        let png = render::png(&store, &r.svg, scale)?;
        // Drop older thumbnails of this maquette.
        if let Ok(rd) = std::fs::read_dir(store.root.join("thumbs")) {
            for e in rd.flatten() {
                if e.file_name()
                    .to_string_lossy()
                    .starts_with(&format!("{id}-"))
                {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        let _ = std::fs::write(&cache, &png);
        Ok(png)
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    match res {
        Ok(png) => (
            [
                (header::CONTENT_TYPE, "image/png"),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            png,
        )
            .into_response(),
        Err(e) => (StatusCode::NOT_FOUND, e).into_response(),
    }
}

/// Import a .fig (or Figma JSON) file dropped on the viewer.
async fn import(
    State(store): State<Store>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let name = headers
        .get("x-filename")
        .and_then(|v| v.to_str().ok())
        .map(percent_decode)
        .unwrap_or_else(|| "import.fig".into());
    let res = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        let dir = store.root.join("uploads");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let file = dir.join(safe_name(&name).unwrap_or("import.fig"));
        std::fs::write(&file, &body).map_err(|e| e.to_string())?;
        let report = import_file(&store, &file);
        let _ = std::fs::remove_file(&file);
        let r = report?;
        Ok(json!({"project": r.project, "report": botgma_core::figma::report_text(&r)}))
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    match res {
        Ok(v) => axum::Json(v).into_response(),
        Err(e) => (StatusCode::UNPROCESSABLE_ENTITY, e).into_response(),
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16)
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

/// Import a .fig or Figma JSON file into a new maquette named after the file.
pub fn import_file(store: &Store, file: &std::path::Path) -> Result<botgma_core::figma::Report, String> {
    let name = file
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.trim_end_matches(" (1)").to_string());
    let opts = botgma_core::figma::Options {
        name,
        pages: vec![],
        refresh: false,
        detach: false,
        from_file: Some(file.to_path_buf()),
    };
    botgma_core::figma::import(store, "local", &opts)
}

/// Files dropped in <workspace>/inbox are imported, then moved to inbox/imported.
async fn watch_inbox(store: Store) {
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let s = store.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let inbox = s.inbox_dir();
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
                let done = inbox.join("imported");
                let _ = std::fs::create_dir_all(&done);
                let result = import_file(&s, &path);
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
                let _ = std::fs::rename(&path, &target);
            }
        })
        .await;
    }
}

async fn font_file(State(store): State<Store>, Path(file): Path<String>) -> Response {
    let dir = store
        .font_dirs()
        .into_iter()
        .find(|d| d.join(&file).exists())
        .unwrap_or_else(|| store.fonts_dir());
    serve_file(dir, file).await
}

async fn fonts_css(State(store): State<Store>) -> Response {
    let css = tokio::task::spawn_blocking(move || {
        refresh_fonts(&store);
        let dirs = store.font_dirs();
        let db = text::db();
        let mut css = String::new();
        for face in db.faces() {
            let resvg::usvg::fontdb::Source::File(path) = &face.source else { continue };
            if !dirs.iter().any(|d| path.starts_with(d)) {
                continue;
            }
            let Some(file) = path.file_name().and_then(|f| f.to_str()) else { continue };
            let Some((family, _)) = face.families.first() else { continue };
            let style = if face.style == resvg::usvg::fontdb::Style::Italic { "italic" } else { "normal" };
            css += &format!(
                "@font-face{{font-family:'{}';src:url('/fonts/{}');font-weight:{};font-style:{}}}\n",
                family.replace('\'', ""),
                file,
                face.weight.0,
                style
            );
        }
        css
    })
    .await
    .unwrap_or_default();
    (
        [
            (header::CONTENT_TYPE, "text/css"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        css,
    )
        .into_response()
}
