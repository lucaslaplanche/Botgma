//! Hybrid: a Prism window whose canvas is Botgma's own `viewer.html` in Prism's `web_view`.
//!
//! The page and its API come from `botgma_core::viewer::handle`, served on 127.0.0.1 (Prism's
//! web view has no custom protocol). A shim stands in for `window.__TAURI__`: commands and live
//! events go through Prism's web messages. `BOTGMA_SPIKE_AUTOPLAY=1` replays pans and zooms in
//! the page and reports frame times; at load, the app also times big messages both ways.

use botgma_core::store::Store;
use botgma_core::viewer;
use prism::prelude::*;
use prism::{WebMessageEvent, web_view};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SHIM: &str = include_str!("hybrid-shim.js");

fn main() {
    let store = botgma_prism_spike::open_store();
    let listener = TcpListener::bind("127.0.0.1:0").expect("local port");
    let port = listener.local_addr().expect("local address").port();
    let server_store = store.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let store = server_store.clone();
            std::thread::spawn(move || {
                if let Err(e) = serve(&store, stream) {
                    eprintln!("[hybrid] request failed: {e}");
                }
            });
        }
    });

    let project = std::env::var("BOTGMA_SPIKE_PROJECT").unwrap_or_else(|_| "kwitzy".into());
    let page = std::env::var("BOTGMA_SPIKE_PAGE").unwrap_or_else(|_| "Mobile".into());
    let page_id = store
        .load(&project)
        .ok()
        .and_then(|p| p.page(Some(&page)).ok().map(|pg| pg.id.clone()))
        .unwrap_or_default();
    let url = format!("http://127.0.0.1:{port}/#{project}/{page_id}");
    eprintln!("[hybrid] {url}");

    prism::Application::new()
        .title("Botgma hybrid (spike)")
        .size(1440., 900.)
        .run(move |cx| {
            let (url, store, project, page_id) =
                (url.clone(), store.clone(), project.clone(), page_id.clone());
            cx.new_entity(move |cx| {
                Hybrid::watch(cx, store.clone());
                Hybrid {
                    url,
                    store,
                    project,
                    page_id,
                    pings: vec![],
                }
            })
        });
}

/// One HTTP/1.1 GET answered by the viewer's router, then the connection is closed.
fn serve(store: &Store, stream: TcpStream) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
            break;
        }
    }
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next().unwrap_or("GET"), parts.next().unwrap_or("/"));
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut r = viewer::handle(
        store,
        &viewer::Request {
            method,
            path,
            query,
        },
    );
    if path == "/" && r.status == 200 {
        r.body = inject_shim(&r.body);
    }
    let mut out = stream;
    write!(
        out,
        "HTTP/1.1 {} X\r\ncontent-length: {}\r\nconnection: close\r\n",
        r.status,
        r.body.len()
    )?;
    if !r.content_type.is_empty() {
        write!(out, "content-type: {}\r\n", r.content_type)?;
    }
    for (name, value) in &r.headers {
        write!(out, "{name}: {value}\r\n")?;
    }
    out.write_all(b"\r\n")?;
    out.write_all(&r.body)
}

/// The shim goes first in the page's own script (it carries the CSP nonce).
fn inject_shim(body: &[u8]) -> Vec<u8> {
    let html = String::from_utf8_lossy(body);
    let Some(start) = html.find("<script nonce=") else {
        return body.to_vec();
    };
    let Some(end) = html[start..].find('>').map(|i| start + i + 1) else {
        return body.to_vec();
    };
    let autoplay = std::env::var_os("BOTGMA_SPIKE_AUTOPLAY").is_some();
    format!(
        "{}\nconst SPIKE_AUTOPLAY = {autoplay};\n{SHIM}\n{}",
        &html[..end],
        &html[end..]
    )
    .into_bytes()
}

struct Hybrid {
    url: String,
    store: Store,
    project: String,
    page_id: String,
    /// Big messages sent to the page, waiting for its answer.
    pings: Vec<(u64, Instant, usize)>,
}

impl Hybrid {
    /// Live updates, as the Tauri app's `watch`: poll the maquettes, forward the events.
    fn watch(cx: &mut Context<Self>, store: Store) {
        let changes = Arc::new(Mutex::new(viewer::Changes::new(&store)));
        cx.spawn(async move |this, cx| {
            loop {
                cx.sleep(Duration::from_millis(250)).await;
                let (changes, store) = (changes.clone(), store.clone());
                let events = cx
                    .background(move || {
                        changes
                            .lock()
                            .map(|mut c| c.poll(&store))
                            .unwrap_or_default()
                    })
                    .await;
                for e in events {
                    eprintln!("[hybrid] live event {}", e.name);
                    let msg = json!({"kind": "event", "name": e.name, "data": e.data});
                    if cx
                        .update_entity(&this, |_, cx| cx.post_web_message("canvas", &msg))
                        .is_none()
                    {
                        return;
                    }
                }
            }
        });
    }

    fn on_message(&mut self, e: &WebMessageEvent, cx: &mut Context<Self>) {
        let m = e.data_value();
        match m["kind"].as_str() {
            Some("invoke") => {
                let cmd = m["cmd"].as_str().unwrap_or_default();
                eprintln!("[hybrid] invoke {cmd} {}", m["args"]);
                let reply = match cmd {
                    "set_selection" | "copy_text" => {
                        json!({"kind": "reply", "id": m["id"], "ok": true, "value": null})
                    }
                    _ => {
                        json!({"kind": "reply", "id": m["id"], "ok": false, "value": format!("{cmd}: not in the spike")})
                    }
                };
                cx.post_web_message("canvas", &reply);
            }
            Some("ready") => self.ping(cx),
            Some("pong") => {
                if let Some(i) = self.pings.iter().position(|p| Some(p.0) == m["n"].as_u64()) {
                    let (n, sent, len) = self.pings.remove(i);
                    eprintln!(
                        "[hybrid] message {n}: {} KB to the page and back (ack) in {:.1} ms",
                        len / 1024,
                        sent.elapsed().as_secs_f64() * 1e3
                    );
                }
                if self.pings.is_empty() {
                    // Page → app: the same payload back.
                    cx.post_web_message("canvas", &json!({"kind": "echo"}));
                }
            }
            Some("echoed") => {
                // Both clocks are this machine's wall clock.
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                eprintln!(
                    "[hybrid] {} KB from the page to the app in {} ms",
                    m["len"].as_u64().unwrap_or(0) / 1024,
                    now.saturating_sub(m["sent"].as_u64().unwrap_or(now))
                );
            }
            Some("metrics") => eprintln!("[hybrid] {}", m["text"].as_str().unwrap_or_default()),
            _ => {}
        }
    }

    /// Times app → page messages the size of a page payload (what a no-port variant would send).
    fn ping(&mut self, cx: &mut Context<Self>) {
        let req = viewer::Request {
            method: "GET",
            path: "/api/page",
            query: &format!("project={}&page={}", self.project, self.page_id),
        };
        let t = Instant::now();
        let r = viewer::handle(&self.store, &req);
        eprintln!(
            "[hybrid] /api/page: {} KB in {:.0} ms",
            r.body.len() / 1024,
            t.elapsed().as_secs_f64() * 1e3
        );
        let payload: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
        for n in 1..=3u64 {
            self.pings.push((n, Instant::now(), r.body.len()));
            cx.post_web_message(
                "canvas",
                &json!({"kind": "ping", "n": n, "payload": payload}),
            );
        }
    }
}

impl Render for Hybrid {
    fn render(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(
            web_view(self.url.clone())
                .id("canvas")
                .size_full()
                .on_message(cx.listener(Self::on_message)),
        )
    }
}
