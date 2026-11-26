//! Read-only web viewer: the routes come from `botgma_core::viewer`; this module adds the HTTP
//! server, live updates over Server-Sent Events and the inbox watcher.

use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use botgma_core::store::Store;
use botgma_core::viewer;
use futures_util::stream::{self, Stream};
use std::convert::Infallible;
use std::time::Duration;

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
            .route("/api/events", get(events))
            .fallback(route)
            // .fig files dropped on the viewer can be large.
            .layer(DefaultBodyLimit::max(1024 * 1024 * 1024))
            .with_state(store.clone());
        tokio::spawn(watch_inbox(store));
        let listener = tokio::net::TcpListener::from_std(listener).expect("listener");
        let _ = axum::serve(listener, app).await;
    });
}

async fn route(
    State(store): State<Store>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let filename = headers
        .get("x-filename")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let res = tokio::task::spawn_blocking(move || {
        viewer::handle(
            &store,
            &viewer::Request {
                method: method.as_str(),
                path: uri.path(),
                query: uri.query().unwrap_or(""),
                filename: filename.as_deref(),
                body: &body,
            },
        )
    })
    .await;
    let Ok(r) = res else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let status = StatusCode::from_u16(r.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let mut out = Response::new(axum::body::Body::from(r.body));
    *out.status_mut() = status;
    let headers = std::iter::once(("content-type", r.content_type.to_string())).chain(r.headers);
    for (name, value) in headers.filter(|(_, v)| !v.is_empty()) {
        if let Ok(v) = HeaderValue::from_str(&value) {
            out.headers_mut().insert(HeaderName::from_static(name), v);
        }
    }
    out
}

async fn events(State(store): State<Store>) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let changes = viewer::Changes::new(&store);
    let s = stream::unfold(
        (store, changes, Vec::<viewer::Event>::new()),
        |(store, mut changes, mut queue)| async move {
            loop {
                if !queue.is_empty() {
                    let e = queue.remove(0);
                    let ev = Event::default().event(e.name).data(e.data.to_string());
                    return Some((Ok(ev), (store, changes, queue)));
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
                queue = changes.poll(&store);
            }
        },
    );
    Sse::new(s).keep_alive(KeepAlive::default())
}

/// Files dropped in <workspace>/inbox are imported, then moved to inbox/imported.
async fn watch_inbox(store: Store) {
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let s = store.clone();
        let _ = tokio::task::spawn_blocking(move || viewer::import_inbox(&s)).await;
    }
}
