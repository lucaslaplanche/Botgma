//! Read-only web viewer: serves the page SVGs and pushes live updates (SSE).

use crate::render;
use crate::store::Store;
use crate::svg::Mode;
use crate::text;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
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
            .route("/assets/{file}", get(asset))
            .route("/fonts/{file}", get(font_file))
            .route("/fonts.css", get(fonts_css))
            .with_state(store);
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
                    "pages": p.pages.iter().map(|pg| json!({"id": pg.id, "name": pg.name})).collect::<Vec<_>>(),
                })
            })
            .collect();
        json!({"projects": list, "state": store.state()})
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
            "frames": render::frames(&store, &p, idx),
            "background": p.pages[idx].background.clone().unwrap_or_else(|| render::CANVAS_BG.to_string()),
            "empty": p.pages[idx].children.is_empty(),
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
    let mut map = BTreeMap::new();
    if let Ok(rd) = std::fs::read_dir(store.projects_dir()) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|e| e.to_str()) == Some("json") {
                let id = p
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_string();
                map.insert(id, mtime(&p));
            }
        }
    }
    map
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

async fn asset(State(store): State<Store>, Path(file): Path<String>) -> Response {
    serve_file(store.assets_dir(), file).await
}

async fn font_file(State(store): State<Store>, Path(file): Path<String>) -> Response {
    serve_file(store.fonts_dir(), file).await
}

async fn fonts_css(State(store): State<Store>) -> Response {
    let css = tokio::task::spawn_blocking(move || {
        refresh_fonts(&store);
        let dir = store.fonts_dir();
        let db = text::db();
        let mut css = String::new();
        for face in db.faces() {
            let resvg::usvg::fontdb::Source::File(path) = &face.source else { continue };
            if !path.starts_with(&dir) {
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
