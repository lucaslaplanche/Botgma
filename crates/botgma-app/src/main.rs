//! Botgma desktop app, on PrismSDK: the viewer page (`botgma_core::viewer`) in a native window's
//! web view. The page and its routes are served from Rust through the web view's own scheme
//! (`app://main/`, no local port); `bridge.js` gives the page `window.botgma` (commands, live
//! events, file drops) over Prism's web messages. Menus, dialogs and the clipboard are Prism's;
//! updates are `updater`'s.

// No console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod updater;

use botgma_core::store::Store;
use botgma_core::{figma, text, viewer};
use prism::prelude::*;
use prism::{
    Alert, ClipboardItem, Menu, MenuItem, PickFiles, PickFolder, SaveFile, SchemeRequest,
    SchemeResponse, SystemAction, WebMessageEvent, web_view,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const BRIDGE: &str = include_str!("bridge.js");
/// The web view's id, for the messages sent to the page.
const VIEWER: &str = "viewer";

fn main() {
    let store = Store::open(botgma_core::data_dir());
    text::init(&store.font_dirs());
    let scheme_store = store.clone();
    prism::Application::new()
        .title("Botgma")
        .size(1280., 820.)
        .web_scheme("app", move |req| serve(&scheme_store, req))
        .run(move |cx| {
            let store = store.clone();
            cx.new_entity(move |cx| Shell::new(cx, store))
        });
}

/// A request of the page, answered off the main thread: the viewer's routes, and the files
/// dropped on the window (`POST /__drop?name=…`).
fn serve(store: &Store, req: &SchemeRequest) -> SchemeResponse {
    botgma_core::background_priority();
    if req.method == "POST" && req.path() == "/__drop" {
        return match keep_dropped(req.query_param("name").as_deref(), &req.body) {
            Ok(path) => SchemeResponse::json(&json!({ "path": path })),
            Err(e) => SchemeResponse::text(e).with_status(400),
        };
    }
    // The viewer's routes take the path still percent-encoded, without the query.
    let target = req.url.strip_prefix("app://main").unwrap_or("/");
    let target = target.split('#').next().unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let path = if path.is_empty() { "/" } else { path };
    let r = viewer::handle(
        store,
        &viewer::Request {
            method: &req.method,
            path,
            query,
        },
    );
    let body = if path == "/" && r.status == 200 {
        with_bridge(&r.body)
    } else {
        r.body
    };
    let mut out = SchemeResponse::ok(r.content_type, body).with_status(r.status);
    for (name, value) in r.headers {
        out = out.with_header(name, value);
    }
    out
}

/// The bridge goes first in the page's own script (it carries the CSP nonce).
fn with_bridge(body: &[u8]) -> Vec<u8> {
    let html = String::from_utf8_lossy(body);
    let Some(start) = html.find("<script nonce=") else {
        return body.to_vec();
    };
    let Some(end) = html[start..].find('>').map(|i| start + i + 1) else {
        return body.to_vec();
    };
    format!("{}{}\n{BRIDGE}\n{}", &html[..start], &html[start..end], &html[end..]).into_bytes()
}

/// Keeps a dropped file under the temporary folder, with its own name (the import names the
/// maquette after it), and gives its path.
fn keep_dropped(name: Option<&str>, bytes: &[u8]) -> Result<String, String> {
    let name = name
        .map(Path::new)
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .ok_or("the file has no name")?;
    let dir = std::env::temp_dir()
        .join(format!("botgma-drops-{}", std::process::id()))
        .join(unique());
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(name);
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

/// A folder name no other drop of this process uses.
fn unique() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        .to_string()
}

struct Shell {
    store: Store,
    /// The newer version found by the last check, installed by `install_update`.
    update: Option<updater::Update>,
    /// An update is being downloaded and installed (one at a time, even if the page reloads).
    installing: bool,
}

impl Shell {
    fn new(cx: &mut Context<Self>, store: Store) -> Self {
        Self::menu_bar(cx);
        Self::watch(cx, store.clone());
        Shell { store, update: None, installing: false }
    }

    /// The app's menus, with Prism's system items for the standard ones.
    fn menu_bar(cx: &mut Context<Self>) {
        let app = Menu::titled("Botgma")
            .item(MenuItem::system(SystemAction::About).title("About Botgma"))
            .item(MenuItem::new("Check for Updates…").on_select(cx.listener(|_, _, cx| {
                emit(cx, "check-update", Value::Null);
            })))
            .separator()
            .item(MenuItem::system(SystemAction::Hide).title("Hide Botgma"))
            .item(MenuItem::system(SystemAction::HideOthers))
            .item(MenuItem::system(SystemAction::ShowAll))
            .separator()
            .item(MenuItem::system(SystemAction::Quit).title("Quit Botgma"));
        let file = Menu::titled("File")
            .item(
                MenuItem::new("Import .fig File…")
                    .shortcut("cmd+o")
                    .on_select(cx.listener(|this, _, cx| this.pick_and_import(cx))),
            )
            .item(
                MenuItem::new("Change Mockups Folder…")
                    .on_select(cx.listener(|this, _, cx| this.change_workspace(cx))),
            )
            .item(MenuItem::new("Connect an Agent…").on_select(cx.listener(|_, _, cx| {
                emit(cx, "welcome", Value::Null);
            })))
            .separator()
            .item(MenuItem::system(SystemAction::CloseWindow));
        let edit = Menu::titled("Edit")
            .item(MenuItem::system(SystemAction::Undo))
            .item(MenuItem::system(SystemAction::Redo))
            .separator()
            .item(MenuItem::system(SystemAction::Cut))
            .item(MenuItem::system(SystemAction::Copy))
            .item(MenuItem::system(SystemAction::Paste))
            .item(MenuItem::system(SystemAction::SelectAll));
        let view = Menu::titled("View").item(MenuItem::system(SystemAction::ToggleFullScreen));
        let window = Menu::titled("Window")
            .item(MenuItem::system(SystemAction::Minimize))
            .item(MenuItem::system(SystemAction::Zoom));
        cx.set_menu_bar(vec![app, file, edit, view, window]);
    }

    /// Live updates (maquette changes, `show` requests from the agent) and the inbox import.
    fn watch(cx: &mut Context<Self>, store: Store) {
        let changes = Arc::new(Mutex::new(viewer::Changes::new(&store)));
        cx.spawn(async move |this, cx| {
            let mut tick = 0u32;
            loop {
                cx.sleep(Duration::from_millis(250)).await;
                tick += 1;
                let (changes, store) = (changes.clone(), store.clone());
                let inbox = tick.is_multiple_of(8);
                let events = cx
                    .background(move || {
                        botgma_core::background_priority();
                        if inbox {
                            viewer::import_inbox(&store);
                        }
                        changes
                            .lock()
                            .map(|mut c| c.poll(&store))
                            .unwrap_or_default()
                    })
                    .await;
                let alive = cx.update_entity(&this, |_, cx| {
                    for e in events {
                        emit(cx, e.name, e.data);
                    }
                });
                if alive.is_none() {
                    return;
                }
            }
        });
    }

    fn on_message(&mut self, e: &WebMessageEvent, cx: &mut Context<Self>) {
        let m = e.data_value();
        match m["kind"].as_str() {
            Some("invoke") => {
                let cmd = m["cmd"].as_str().unwrap_or_default().to_string();
                self.invoke(m["id"].clone(), &cmd, &m["args"], cx);
            }
            Some("drop-failed") => alert(
                cx,
                &format!("The dropped files could not be read: {}", m["error"].as_str().unwrap_or("")),
            ),
            _ => {}
        }
    }

    /// The page's commands (`window.botgma.core.invoke`), by name; arguments keep the page's names
    /// (`nodeName`). Every name the page invokes must be an arm here (checked by xtask).
    fn invoke(&mut self, id: Value, cmd: &str, args: &Value, cx: &mut Context<Self>) {
        let store = self.store.clone();
        let arg = |k: &str| args[k].as_str().map(str::to_string);
        let need = |k: &str| arg(k).ok_or_else(|| format!("{cmd}: missing {k}"));
        let result = match cmd {
            // Quick ones, answered right away.
            "set_selection" => {
                store.set_state("selection", args.get("selection").cloned().unwrap_or(Value::Null));
                Ok(Value::Null)
            }
            "copy_text" => {
                cx.write_clipboard(ClipboardItem::new().text(arg("text").unwrap_or_default()));
                Ok(Value::Null)
            }
            "add_annotation" => (|| {
                let node = arg("node").map(|id| {
                    let name = arg("nodeName").unwrap_or_else(|| id.clone());
                    (id, name)
                });
                let at = (args["x"].as_f64().unwrap_or(0.), args["y"].as_f64().unwrap_or(0.));
                let a = botgma_core::annotations::add(&store, &need("project")?, &need("page")?, node, &need("text")?, at)?;
                serde_json::to_value(a).map_err(|e| e.to_string())
            })(),
            "update_annotation" => (|| {
                let a = botgma_core::annotations::update(&store, &need("project")?, &need("id")?, &need("text")?)?;
                serde_json::to_value(a).map_err(|e| e.to_string())
            })(),
            "remove_annotations" => (|| {
                let ids: Vec<String> = serde_json::from_value(args["ids"].clone()).map_err(|e| e.to_string())?;
                botgma_core::annotations::remove(&store, &need("project")?, &ids).map(|n| json!(n))
            })(),
            "cli_command" => Ok(json!(cli_command())),
            "check_update" => {
                cx.spawn(async move |this, cx| {
                    let found = cx.background(updater::check).await;
                    cx.update_entity(&this, |shell, cx| {
                        let r = found.map(|u| {
                            // The Dock's badge while an update waits.
                            cx.set_badge(u.as_ref().map(|_| 1));
                            // `page`: no update archive here (Linux), the release page has the package.
                            let answer = u.as_ref().map_or(Value::Null, |u| json!({"version": u.version, "notes": u.notes, "page": u.archive.is_none()}));
                            shell.update = u;
                            answer
                        });
                        reply(cx, &id, r);
                    });
                });
                return;
            }
            "install_update" => {
                let Some(update) = self.update.clone() else {
                    return reply(cx, &id, Err("Botgma is up to date".into()));
                };
                // Without an update archive (Linux packages), the release page.
                if update.archive.is_none() {
                    cx.open_url(updater::release_page(&update.version));
                    return reply(cx, &id, Ok(Value::Null));
                }
                if self.installing {
                    return reply(cx, &id, Err("the update is already being installed".into()));
                }
                self.installing = true;
                cx.spawn(async move |this, cx| match cx.background(move || updater::install(&update)).await {
                    Ok(bundle) => updater::relaunch(&bundle),
                    Err(e) => {
                        cx.update_entity(&this, |shell, cx| {
                            shell.installing = false;
                            reply(cx, &id, Err(e));
                        });
                    }
                });
                return;
            }
            // Slow ones, off the main thread.
            "import_file" => {
                let path = arg("path");
                return self.later(cx, id, move |store| {
                    import(store, Path::new(&path.ok_or("import_file: missing path")?))
                });
            }
            "add_references" => {
                let (project, paths) = (arg("project"), args["paths"].clone());
                return self.later(cx, id, move |store| {
                    let paths: Vec<String> = serde_json::from_value(paths).map_err(|e| e.to_string())?;
                    viewer::add_references(store, &project.ok_or("add_references: missing project")?, &paths)
                });
            }
            // PNG and PDF as images, SVG as text; made off the main thread.
            "copy_export" => {
                let (project, node, page, format, mode) = (arg("project"), arg("id"), arg("page"), arg("format"), arg("mode"));
                let store = self.store.clone();
                cx.spawn(async move |this, cx| {
                    let made = cx
                        .background(move || {
                            botgma_core::background_priority();
                            let format = format.ok_or("copy_export: missing format")?;
                            let (_, bytes) = viewer::export_file(
                                &store,
                                &project.ok_or("copy_export: missing project")?,
                                node.as_deref(),
                                page.as_deref(),
                                &format,
                                mode.as_deref(),
                            )?;
                            Ok::<_, String>(match format.as_str() {
                                "png" => ClipboardItem::new().image(bytes, "image/png"),
                                "pdf" => ClipboardItem::new().custom("application/pdf", bytes),
                                _ => ClipboardItem::new().text(String::from_utf8_lossy(&bytes).into_owned()),
                            })
                        })
                        .await;
                    cx.update_entity(&this, |_, cx| {
                        let r = made.map(|item| {
                            cx.write_clipboard(item);
                            Value::Null
                        });
                        reply(cx, &id, r);
                    });
                });
                return;
            }
            // With a system dialog.
            "save_tokens" => {
                let (project, format) = (arg("project"), arg("format"));
                return self.export(cx, id, move |store| {
                    let p = store.load_shared(&project.ok_or("save_tokens: missing project")?)?;
                    let files = viewer::token_files(&p, &format.ok_or("save_tokens: missing format")?)?;
                    Ok(files.into_iter().map(|(name, body)| (name, body.into_bytes())).collect())
                });
            }
            "save_export" => {
                let (project, node, page, format, mode) = (arg("project"), arg("id"), arg("page"), arg("format"), arg("mode"));
                return self.export(cx, id, move |store| {
                    Ok(vec![viewer::export_file(
                        store,
                        &project.ok_or("save_export: missing project")?,
                        node.as_deref(),
                        page.as_deref(),
                        &format.ok_or("save_export: missing format")?,
                        mode.as_deref(),
                    )?])
                });
            }
            "pick_workspace" => {
                cx.spawn(async move |this, cx| {
                    let r = choose_workspace(&cx, &store).await;
                    cx.update_entity(&this, |_, cx| reply(cx, &id, r.map(|w| w.unwrap_or(Value::Null))));
                });
                return;
            }
            _ => Err(format!("{cmd}: not a Botgma command")),
        };
        reply(cx, &id, result);
    }

    /// Runs `f` off the main thread, then answers the page.
    fn later(
        &self,
        cx: &mut Context<Self>,
        id: Value,
        f: impl FnOnce(&Store) -> Result<Value, String> + Send + 'static,
    ) {
        let store = self.store.clone();
        cx.spawn(async move |this, cx| {
            let r = cx
                .background(move || {
                    botgma_core::background_priority();
                    f(&store)
                })
                .await;
            cx.update_entity(&this, |_, cx| reply(cx, &id, r));
        });
    }

    /// Makes the files off the main thread, then lets the user save each one with the system's
    /// save panel (it asks before replacing a file). Answers the paths saved, or null when the
    /// user cancels.
    fn export(
        &self,
        cx: &mut Context<Self>,
        id: Value,
        files: impl FnOnce(&Store) -> Result<Vec<(String, Vec<u8>)>, String> + Send + 'static,
    ) {
        let store = self.store.clone();
        cx.spawn(async move |this, cx| {
            let r = async {
                let files = cx.background(move || files(&store)).await?;
                let mut saved: Vec<PathBuf> = vec![];
                for (name, bytes) in files {
                    match cx.save_file(SaveFile::bytes(bytes, name)).await.map_err(|e| e.to_string())? {
                        Some(file) => saved.extend(file.path),
                        None => return Ok(Value::Null),
                    }
                }
                Ok(json!(saved))
            }
            .await;
            cx.update_entity(&this, |_, cx| reply(cx, &id, r));
        });
    }

    /// File › Import .fig File…
    fn pick_and_import(&mut self, cx: &mut Context<Self>) {
        let store = self.store.clone();
        cx.spawn(async move |this, cx| {
            let picked = cx.pick_files(PickFiles::new().types([".fig", ".json"])).await;
            let Some(file) = picked.ok().and_then(|f| f.into_iter().next()) else {
                return;
            };
            let name = file.name.clone();
            cx.update_entity(&this, |_, cx| emit(cx, "importing", json!({ "name": name })));
            let r = cx.background(move || import(&store, Path::new(&file.path))).await;
            cx.update_entity(&this, |_, cx| match r {
                Ok(r) => emit(cx, "imported", json!({ "project": r["project"], "name": name })),
                Err(e) => emit(cx, "import-failed", json!({ "name": name, "error": e })),
            });
        });
    }

    /// File › Change Mockups Folder…
    fn change_workspace(&mut self, cx: &mut Context<Self>) {
        let store = self.store.clone();
        cx.spawn(async move |this, cx| {
            let r = choose_workspace(&cx, &store).await;
            cx.update_entity(&this, |_, cx| match r {
                Ok(Some(w)) => alert(
                    cx,
                    &format!(
                        "Mockups folder: {}\n\nEach mockup is a folder in it. Claude uses this folder from its next session.",
                        w["path"].as_str().unwrap_or("")
                    ),
                ),
                Ok(None) => {}
                Err(e) => alert(cx, &e),
            });
        });
    }
}

impl Render for Shell {
    fn render(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(
            web_view("app://main/")
                .id(VIEWER)
                .size_full()
                .on_message(cx.listener(Self::on_message)),
        )
    }
}

/// A live event for the page (`botgma:<name>` for the viewer).
fn emit(cx: &mut App, name: &str, data: Value) {
    cx.post_web_message(VIEWER, &json!({ "kind": "event", "name": name, "data": data }));
}

/// A command's answer.
fn reply(cx: &mut App, id: &Value, r: Result<Value, String>) {
    let (ok, value) = match r {
        Ok(v) => (true, v),
        Err(e) => (false, Value::String(e)),
    };
    cx.post_web_message(VIEWER, &json!({ "kind": "reply", "id": id, "ok": ok, "value": value }));
}

fn alert(cx: &mut App, msg: &str) {
    cx.show_alert(Alert::new("Botgma").message(msg).cancel("OK"));
}

fn import(store: &Store, path: &Path) -> Result<Value, String> {
    let r = viewer::import_file(store, path, None)?;
    Ok(json!({"project": r.project, "report": figma::report_text(&r)}))
}

/// Asks for the mockups folder and makes it the app's default (the viewer follows through the
/// change events). None when the user cancels.
async fn choose_workspace(cx: &AsyncApp, store: &Store) -> Result<Option<Value>, String> {
    let picked = cx
        .pick_folder(PickFolder::new().title("Choose the mockups folder"))
        .await
        .map_err(|e| e.to_string())?;
    let Some(path) = picked.and_then(|f| f.path) else {
        return Ok(None);
    };
    store
        .set_workspace(Path::new(&path))
        .map_err(|e| format!("This folder cannot be used: {e}"))?;
    Ok(Some(viewer::workspace(store)))
}

/// The MCP server command an agent runs to use Botgma (for the welcome screen): the `botgma`
/// next to the app (in the bundle, or /usr/bin), else the one on the PATH.
fn cli_command() -> String {
    let cli = std::env::current_exe()
        .ok()
        .map(|exe| exe.with_file_name("botgma"))
        .filter(|cli| cli.exists())
        .map(|cli| cli.display().to_string())
        .unwrap_or_else(|| "botgma".into());
    format!("\"{cli}\" mcp")
}
