//! Botgma desktop app, on PrismSDK: the viewer page (`botgma_core::viewer`) in a native window's
//! web view. The page and its routes are served from Rust through the web view's own scheme
//! (`app://main/`, no local port); the page's `window.botgma` (botgma-core's `bridge.js`) sends
//! commands, and gets live events and dropped files, over Prism's web messages. Menus, dialogs and the clipboard are Prism's;
//! updates are `updater`'s; sending notes to an agent app is `agent_apps`'.

// No console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agent_apps;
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
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The web view's id, for the messages sent to the page.
const VIEWER: &str = "viewer";

fn main() {
    let store = Store::open(botgma_core::data_dir());
    text::init(&store.font_dirs());
    let scheme_store = store.clone();
    prism::Application::new()
        .title("Botgma")
        .size(1280., 820.)
        // No title bar: the page fills the window, the traffic lights sit in its first bar
        // (36 points high, 8 from the top, padding 4), and the empty parts of the
        // top edge move the window (`drag_regions`). Linux keeps its standard frame.
        .window_chrome(prism::WindowChrome::Custom { traffic_lights: Some(prism::Point::new(16., 19.)) })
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
    let (path, query) = route(&req.url);
    let r = viewer::handle(
        store,
        &viewer::Request {
            method: &req.method,
            path,
            query,
        },
    );
    let mut out = SchemeResponse::ok(r.content_type, r.body).with_status(r.status);
    for (name, value) in r.headers {
        out = out.with_header(name, value);
    }
    out
}

/// The path (still percent-encoded, as the viewer's routes take it) and the query of a URL of
/// the app's scheme; the fragment is the page's own.
fn route(url: &str) -> (&str, &str) {
    let target = url.strip_prefix("app://main").unwrap_or("/");
    let target = target.split('#').next().unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    (if path.is_empty() { "/" } else { path }, query)
}

/// The live events since the last poll. A poll that panicked (`guarded` turns it into an error)
/// leaves the lock poisoned: the next one takes it back, so the live updates go on.
fn poll(changes: &Mutex<viewer::Changes>, store: &Store) -> Vec<viewer::Event> {
    changes.lock().unwrap_or_else(|e| e.into_inner()).poll(store)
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
    let dir = drops_root().join(unique());
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(name);
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

/// Where this process keeps dropped files (one folder per drop).
fn drops_root() -> PathBuf {
    std::env::temp_dir().join(format!("botgma-drops-{}", std::process::id()))
}

/// Deletes the dropped files among `paths`: once imported or added (the import and the
/// references keep their own copies), or left out of a drop. Only a drop's own folder goes, never
/// one a `..` leads to.
fn forget_dropped<'a>(paths: impl IntoIterator<Item = &'a str>) {
    let root = drops_root();
    for path in paths {
        if let Some(dir) = Path::new(path).parent().filter(|d| d.file_name().is_some() && d.parent() == Some(root.as_path())) {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// Drops left by earlier sessions (a crash, a quit before the import ended).
fn clear_old_drops() {
    let mine = drops_root();
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for e in entries.flatten() {
        let path = e.path();
        if path != mine && e.file_name().to_string_lossy().starts_with("botgma-drops-") {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

/// A job for Prism's background pool (`cx.background`): at low priority (renders for agents do
/// not take the user's cores), a panic turned into an error. A job that panics in the pool never
/// answers (its future stays pending): the page would wait forever.
fn guarded<T>(what: &'static str, f: impl FnOnce() -> Result<T, String>) -> impl FnOnce() -> Result<T, String> {
    move || {
        botgma_core::background_priority();
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
            .unwrap_or_else(|_| Err(format!("{what} failed (internal error)")))
    }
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
    /// The empty parts of the page's top edge, in points (`x, y, width, height`): they move
    /// the window, as a title bar would (the page reports them, `drag_regions`).
    drag_regions: Vec<[f32; 4]>,
    /// The page is visible (`page_visible`): hidden, the live updates are polled less often.
    visible: Arc<AtomicBool>,
}

/// Ticks of the live updates (250 ms) between two looks for changes while the page is hidden
/// (minimized, another Space): every 2 s rather than four times a second. A page shown again is
/// noticed at the next tick.
const HIDDEN_EVERY: u32 = 8;

/// Whether tick `tick` looks for changes.
fn polls_at(tick: u32, visible: bool) -> bool {
    visible || tick.is_multiple_of(HIDDEN_EVERY)
}

impl Shell {
    fn new(cx: &mut Context<Self>, store: Store) -> Self {
        // Off the main thread: the temporary folder can hold thousands of entries.
        cx.spawn(async move |_, cx| {
            let _ = cx
                .background(guarded("clearing old drops", || {
                    clear_old_drops();
                    Ok::<_, String>(())
                }))
                .await;
        });
        // The agent apps are looked for in the user's PATH, which asks their login shell: once,
        // early, so that the Annotations panel lists them at once.
        cx.spawn(async move |_, cx| {
            let _ = cx
                .background(guarded("finding the agent apps", || {
                    agent_apps::installed();
                    Ok::<_, String>(())
                }))
                .await;
        });
        Self::menu_bar(cx);
        let visible = Arc::new(AtomicBool::new(true));
        Self::watch(cx, store.clone(), visible.clone());
        Shell { store, update: None, installing: false, drag_regions: vec![], visible }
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
                MenuItem::new("Open Folder…")
                    .shortcut("cmd+shift+o")
                    .on_select(cx.listener(|this, _, cx| this.open_folder(cx))),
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
    fn watch(cx: &mut Context<Self>, store: Store, visible: Arc<AtomicBool>) {
        let changes = Arc::new(Mutex::new(viewer::Changes::new(&store)));
        // The inbox has a loop of its own: a long .fig import never holds back the live updates.
        let inbox = store.clone();
        cx.spawn(async move |this, cx| {
            loop {
                cx.sleep(Duration::from_secs(2)).await;
                let store = inbox.clone();
                let _ = cx
                    .background(guarded("the inbox import", move || {
                        viewer::import_inbox(&store);
                        Ok(())
                    }))
                    .await;
                if cx.update_entity(&this, |_, _| ()).is_none() {
                    return;
                }
            }
        });
        cx.spawn(async move |this, cx| {
            let mut tick = 0u32;
            loop {
                cx.sleep(Duration::from_millis(250)).await;
                tick += 1;
                if !polls_at(tick, visible.load(Ordering::Relaxed)) {
                    continue;
                }
                let (changes, store) = (changes.clone(), store.clone());
                // A panic must not stop the live updates for good: that tick is skipped.
                let events = cx
                    .background(guarded("live updates", move || Ok(poll(&changes, &store))))
                    .await
                    .unwrap_or_default();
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

    /// The page's commands (`window.botgma.invoke`), by name; arguments keep the page's names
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
            // Room the window buttons take at the top's left and right ends, for the page's bars
            // (none with a standard title bar).
            "window_chrome" => {
                let (left, right) = cx.window_controls().map_or((0., 0.), |c| c.insets(cx.window_size().0));
                Ok(json!({"left": left, "right": right}))
            }
            "page_visible" => {
                self.visible.store(args["visible"].as_bool().unwrap_or(true), Ordering::Relaxed);
                Ok(Value::Null)
            }
            "drag_regions" => {
                self.drag_regions = drag_regions(&args["rects"]);
                cx.notify();
                Ok(Value::Null)
            }
            // A document of the maquette (project.md, docs/…) in the user's editor: the system's
            // app for .md.
            "open_doc" => {
                let (project, name) = match (need("project"), need("name")) {
                    (Ok(p), Ok(n)) => (p, n),
                    (Err(e), _) | (_, Err(e)) => return reply(cx, &id, Err(e)),
                };
                // Off the main thread: the opener may take a moment to answer.
                return self.later(cx, id, "opening the document", move |store| {
                    open_in_default_app(&botgma_core::project_docs::file(store, &project, &name)?)
                }, |_, _, _| Ok(Value::Null));
            }
            "copy_text" => {
                cx.write_clipboard(ClipboardItem::new().text(arg("text").unwrap_or_default()));
                Ok(Value::Null)
            }
            // Notes: off the main thread, as they wait for an agent's change of the maquette
            // (its lock) to end.
            "add_annotation" | "remove_reply" | "restore_reply" | "restore_annotations" | "update_annotation" | "remove_annotations" | "reopen_annotation" => {
                let (cmd, args) = (cmd.to_string(), args.clone());
                return self.later(cx, id, "saving the annotations", move |store| annotation_command(store, &cmd, &args), |_, v, _| Ok(v));
            }
            // The user's reply, or its edit: saved, then sent to the note's T3 Code thread.
            "reply_annotation" | "update_reply" => {
                let (cmd, args) = (cmd.to_string(), args.clone());
                let t3 = || agent_apps::find("t3code").map(|(app, bin)| (app.name, bin));
                return self.later(cx, id, "saving the reply", move |store| reply_command(store, &cmd, &args, t3), |_, v, _| Ok(v));
            }
            // The agent apps installed here (T3 Code, Claude Code, Codex), for the Annotations panel.
            "agent_apps" => {
                return self.later(cx, id, "finding the agent apps", |_| {
                    Ok(agent_apps::installed().into_iter().map(|app| json!({"id": app.id, "name": app.name})).collect::<Vec<_>>())
                }, |_, apps, _| Ok(json!(apps)));
            }
            // The threads of an agent app the notes can go to, in the maquette's project.
            "agent_threads" => {
                let (project, app) = (arg("project"), arg("app"));
                return self.later(cx, id, "listing the agent's threads", move |store| {
                    let project = project.ok_or("agent_threads: missing project")?;
                    let (app, bin) = agent_apps::find(&app.ok_or("agent_threads: missing app")?)?;
                    agent_apps::threads(app, &bin, &store.work_folder(&project))
                }, |_, threads, _| Ok(json!(threads.into_iter().map(|t| json!({"id": t.id, "title": t.title})).collect::<Vec<_>>())));
            }
            // The user's notes to an agent app: its thread `thread`, or a new thread or session,
            // fixes them. Answers the notes, marked as sent.
            "send_annotations" => {
                let (project, app, ids, thread) = (arg("project"), arg("app"), args["ids"].clone(), arg("thread").filter(|t| !t.is_empty()));
                return self.later(cx, id, "sending the annotations", move |store| {
                    let project = project.ok_or("send_annotations: missing project")?;
                    let ids: Vec<String> = serde_json::from_value(ids).map_err(|e| format!("send_annotations: bad ids: {e}"))?;
                    let (app, bin) = agent_apps::find(&app.ok_or("send_annotations: missing app")?)?;
                    let notes = botgma_core::annotations::find(store, &project, &ids)?;
                    let folder = store.work_folder(&project);
                    let sent = agent_apps::send(app, &bin, &folder, &project, &notes, thread.as_deref())?;
                    let (link, thread) = sent.as_ref().map(|d| (d.link.as_str(), d.thread.as_str())).unzip();
                    botgma_core::annotations::mark_sent(store, &project, &notes, app.name, link, thread)
                }, |_, sent, _| serde_json::to_value(sent).map_err(|e| e.to_string()));
            }
            // A note's thread: by its link, or by its T3 Code thread id (an agent's note).
            "open_thread" => {
                let (link, thread) = (arg("link"), arg("thread"));
                return self.later(cx, id, "opening the thread", move |_| {
                    let link = match (link, thread) {
                        (Some(link), _) => link,
                        (None, Some(thread)) => agent_apps::thread_link(&agent_apps::find("t3code")?.1, &thread)?,
                        (None, None) => return Err("open_thread: missing link or thread".into()),
                    };
                    agent_apps::open_link(&link)
                }, |_, _, _| Ok(Value::Null));
            }
            "cli_command" => Ok(json!(cli_command())),
            // The maquette the page shows: agents' calls without a `project` go to it, and their
            // answers say when they work on another one.
            "show_project" => need("project").and_then(|project| show_project(&store, &project, arg("page").as_deref())).map(|_| Value::Null),
            // The version selector: a new version from any other, switching, describing one,
            // making one the default and deleting one (off the main thread: a large maquette
            // takes a moment to copy).
            "create_version" | "switch_version" | "describe_version" | "set_default_version" | "delete_version" => {
                use botgma_core::versions::{self, Version};
                type Work = fn(&Store, &str, u32, &str) -> Result<Version, String>;
                let (key, work): (_, Work) = match cmd {
                    "create_version" => ("from", versions::create),
                    "switch_version" => ("id", |store, project, id, _| versions::switch(store, project, id)),
                    "set_default_version" => ("id", |store, project, id, _| versions::set_default(store, project, id)),
                    "delete_version" => ("id", |store, project, id, _| versions::delete(store, project, id)),
                    _ => ("id", versions::describe),
                };
                let version = args[key].as_u64().and_then(|n| u32::try_from(n).ok()).ok_or_else(|| format!("{cmd}: missing {key}"));
                let (project, description) = (need("project"), arg("description").unwrap_or_default());
                return self.later(cx, id, "the version", move |store| work(store, &project?, version?, &description),
                    |_, v, _| serde_json::to_value(v).map_err(|e| e.to_string()));
            }
            // To Botgma's trash, as the agent's `projects` delete (copied when the trash is on
            // another volume: off the main thread).
            "delete_project" => {
                let project = need("project");
                return self.later(cx, id, "the deletion", move |store| store.trash(&project?), |_, _, _| Ok(Value::Null));
            }
            "check_update" => {
                return self.later(cx, id, "the update check", |_| updater::check(), |shell, u, cx| {
                    // The Dock's badge while an update waits.
                    cx.set_badge(u.as_ref().map(|_| 1));
                    // `page`: no update archive here (Linux), the release page has the package.
                    let answer = u.as_ref().map_or(Value::Null, |u| json!({"version": u.version, "notes": u.notes, "page": u.archive.is_none()}));
                    shell.update = u;
                    Ok(answer)
                });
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
                cx.spawn(async move |this, cx| match cx.background(guarded("the update", move || updater::install(&update))).await {
                    Ok(bundle) => {
                        // Only returns if the new app could not be started.
                        let Err(e) = updater::relaunch(&bundle);
                        cx.update_entity(&this, |_, cx| {
                            reply(cx, &id, Err(format!("Botgma is updated: quit it and open it again ({e})")));
                        });
                    }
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
                return self.later(cx, id, "the import", move |store| {
                    let path = path.ok_or("import_file: missing path")?;
                    let r = import(store, Path::new(&path));
                    forget_dropped([path.as_str()]);
                    r
                }, |_, v, _| Ok(v));
            }
            "add_references" => {
                let (project, paths) = (arg("project"), args["paths"].clone());
                return self.later(cx, id, "adding the images", move |store| {
                    let paths: Vec<String> = serde_json::from_value(paths).map_err(|e| e.to_string())?;
                    let r = viewer::add_references(store, &project.ok_or("add_references: missing project")?, &paths);
                    forget_dropped(paths.iter().map(String::as_str));
                    r
                }, |_, v, _| Ok(v));
            }
            // Dropped files the page leaves out (a mixed drop imports one file).
            "forget_drops" => {
                let paths = args["paths"].clone();
                return self.later(cx, id, "forgetting the dropped files", move |_| {
                    let paths: Vec<String> = serde_json::from_value(paths).map_err(|e| format!("forget_drops: bad paths: {e}"))?;
                    forget_dropped(paths.iter().map(String::as_str));
                    Ok(())
                }, |_, _, _| Ok(Value::Null));
            }
            // ⌘C: the selection in the format chosen (PNG unless said), made off the main thread.
            "copy_export" => {
                let (project, node, format, mode) = (arg("project"), arg("id"), arg("format"), arg("mode"));
                return self.later(cx, id, "the copy", move |store| {
                    let entries = viewer::copy_export(
                        store,
                        &project.ok_or("copy_export: missing project")?,
                        &node.ok_or("copy_export: missing id")?,
                        format.as_deref().unwrap_or("png"),
                        mode.as_deref(),
                    )?;
                    Ok(entries.into_iter().fold(ClipboardItem::new(), |item, (mime, data)| item.custom(mime, data)))
                }, |_, item, cx| {
                    cx.write_clipboard(item);
                    Ok(Value::Null)
                });
            }
            // With a system dialog.
            "save_tokens" => {
                let (project, format) = (arg("project"), arg("format"));
                return self.export(cx, id, move |store| {
                    let p = store.load_shared(&project.ok_or("save_tokens: missing project")?)?;
                    let (name, body) = viewer::token_file(&p, &format.ok_or("save_tokens: missing format")?)?;
                    Ok(vec![(name, body.into_bytes())])
                });
            }
            "save_export" => {
                let (project, node, format, mode) = (arg("project"), arg("id"), arg("format"), arg("mode"));
                return self.export(cx, id, move |store| {
                    Ok(vec![viewer::export_file(
                        store,
                        &project.ok_or("save_export: missing project")?,
                        &node.ok_or("save_export: missing id")?,
                        &format.ok_or("save_export: missing format")?,
                        mode.as_deref(),
                    )?])
                });
            }
            // A project folder: an existing project (its maquette is added) or a new folder.
            "open_folder" => {
                cx.spawn(async move |this, cx| {
                    let r = choose_folder(&cx, &store).await;
                    cx.update_entity(&this, |_, cx| reply(cx, &id, r.map(|w| w.unwrap_or(Value::Null))));
                });
                return;
            }
            _ => Err(format!("{cmd}: not a Botgma command")),
        };
        reply(cx, &id, result);
    }

    /// Runs `work` off the main thread (`what` names it in errors), then `then` on the main
    /// thread with its result, and answers the page with what `then` returns.
    fn later<T: Send + 'static>(
        &self,
        cx: &mut Context<Self>,
        id: Value,
        what: &'static str,
        work: impl FnOnce(&Store) -> Result<T, String> + Send + 'static,
        then: impl FnOnce(&mut Self, T, &mut Context<Self>) -> Result<Value, String> + 'static,
    ) {
        let store = self.store.clone();
        cx.spawn(async move |this, cx| {
            let r = cx.background(guarded(what, move || work(&store))).await;
            cx.update_entity(&this, |shell, cx| {
                let answer = r.and_then(|v| then(shell, v, cx));
                reply(cx, &id, answer);
            });
        });
    }

    /// Makes the files off the main thread, then lets the user save each one with the system's
    /// save panel (it asks before replacing a file). Answers the paths saved, or null when the
    /// user cancels before any file was saved.
    fn export(
        &self,
        cx: &mut Context<Self>,
        id: Value,
        files: impl FnOnce(&Store) -> Result<Vec<(String, Vec<u8>)>, String> + Send + 'static,
    ) {
        let store = self.store.clone();
        cx.spawn(async move |this, cx| {
            let r = async {
                let files = cx.background(guarded("the export", move || files(&store))).await?;
                let mut saved: Vec<PathBuf> = vec![];
                for (name, bytes) in files {
                    match cx.save_file(SaveFile::bytes(bytes, name)).await.map_err(|e| e.to_string())? {
                        Some(file) => saved.extend(file.path),
                        // The files saved before the cancel are reported.
                        None if saved.is_empty() => return Ok(Value::Null),
                        None => break,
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
            let file = match cx.pick_files(PickFiles::new().types([".fig", ".json"])).await {
                Ok(files) => match files.into_iter().next() {
                    Some(file) => file,
                    None => return,
                },
                Err(e) => {
                    cx.update_entity(&this, |_, cx| alert(cx, &format!("The open panel failed: {e}")));
                    return;
                }
            };
            let name = file.name.clone();
            cx.update_entity(&this, |_, cx| emit(cx, "importing", json!({ "name": name })));
            let r = cx.background(guarded("the import", move || import(&store, Path::new(&file.path)))).await;
            cx.update_entity(&this, |_, cx| match r {
                Ok(r) => emit(cx, "imported", json!({ "project": r["project"], "name": name })),
                Err(e) => emit(cx, "import-failed", json!({ "name": name, "error": e })),
            });
        });
    }

    /// File › Open Folder…: a project folder, then its maquette in the page.
    fn open_folder(&mut self, cx: &mut Context<Self>) {
        let store = self.store.clone();
        cx.spawn(async move |this, cx| {
            let r = choose_folder(&cx, &store).await;
            cx.update_entity(&this, |_, cx| match r {
                Ok(Some(opened)) => emit(cx, "opened", opened),
                Ok(None) => {}
                Err(e) => alert(cx, &e),
            });
        });
    }
}

impl Render for Shell {
    fn render(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(
                web_view("app://main/")
                    .id(VIEWER)
                    .size_full()
                    .on_message(cx.listener(Self::on_message)),
            )
            // Over the page, transparent: pressing there moves the window, a double click zooms it.
            .children(self.drag_regions.iter().map(|[x, y, w, h]| div().absolute().left(*x).top(*y).w(*w).h(*h).window_drag()))
    }
}

/// The page's drag regions: up to 8 `[x, y, width, height]` with finite, non-negative values
/// (anything else is left out).
fn drag_regions(rects: &Value) -> Vec<[f32; 4]> {
    rects
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let v: Vec<f32> = r.as_array()?.iter().map(|n| n.as_f64().map(|n| n as f32)).collect::<Option<_>>()?;
            let rect: [f32; 4] = v.try_into().ok()?;
            rect.iter().all(|n| n.is_finite() && *n >= 0.).then_some(rect)
        })
        .take(8)
        .collect()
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

/// Saves the user's reply (`reply_annotation`) or its edit (`update_reply`), then sends it to the
/// note's T3 Code thread, when the note has one, with `t3` (T3 Code's name and command, or why it
/// is missing). Answers `{note, sent}` (`sent`: the app whose thread got it), or `{note, unsent}`
/// with why the thread did not get it: the agent still reads it through MCP.
fn reply_command(store: &Store, cmd: &str, args: &Value, t3: impl FnOnce() -> Result<(&'static str, PathBuf), String>) -> Result<Value, String> {
    use botgma_core::annotations::{self, Author};
    let need = |k: &str| args[k].as_str().map(str::to_string).ok_or_else(|| format!("{cmd}: missing {k}"));
    let (project, id, text) = (need("project")?, need("id")?, need("text")?);
    // The note as saved, and the time of the reply to send (its id in the note).
    let (note, created) = match cmd {
        "update_reply" => {
            let created = reply_created(args)?;
            (annotations::update_reply(store, &project, &id, created, &text)?, created)
        }
        _ => {
            let note = annotations::reply(store, &project, &id, Author::User, &text)?;
            let created = note.replies.last().map_or(0, |r| r.created);
            (note, created)
        }
    };
    let reply = note.replies.iter().find(|r| r.created == created);
    let (Some(thread), Some(reply)) = (note.thread.as_deref(), reply) else {
        return Ok(json!({ "note": note }));
    };
    let app = match t3().and_then(|(app, bin)| agent_apps::send_reply(&bin, thread, &project, &note, &reply.text).map(|_| app)) {
        Ok(app) => app,
        Err(e) => return Ok(json!({ "note": note, "unsent": e })),
    };
    // The thread has it: said so even if the mark cannot be saved (the reply is not sent twice).
    let marked = annotations::mark_reply_sent(store, &project, &note.id, reply, app).unwrap_or(note);
    Ok(json!({ "note": marked, "sent": app }))
}

/// The page's commands on notes (`add_annotation`, `remove_reply`, `restore_reply`, `restore_annotations`, `update_annotation`, `remove_annotations`,
/// `reopen_annotation`): answers the notes as saved.
fn annotation_command(store: &Store, cmd: &str, args: &Value) -> Result<Value, String> {
    use botgma_core::annotations::{self, Author};
    let arg = |k: &str| args[k].as_str().map(str::to_string);
    let need = |k: &str| arg(k).ok_or_else(|| format!("{cmd}: missing {k}"));
    let project = need("project")?;
    let saved = match cmd {
        "add_annotation" => {
            let node = arg("node").map(|id| {
                let name = arg("nodeName").unwrap_or_else(|| id.clone());
                (id, name)
            });
            // Without a layer or a spot: a note on the whole maquette, with no page.
            let at = (args["x"].as_f64(), args["y"].as_f64());
            serde_json::to_value(annotations::add(store, &project, Author::User, arg("page").as_deref(), node, &need("text")?, at)?)
        }
        // The user's own replies, by the time they were written (their id within the note); new
        // ones and edits: `reply_command`.
        "remove_reply" => serde_json::to_value(annotations::remove_reply(store, &project, &need("id")?, reply_created(args)?)?),
        "restore_reply" => {
            let reply: annotations::Reply = serde_json::from_value(args["reply"].clone()).map_err(|e| format!("bad reply: {e}"))?;
            serde_json::to_value(annotations::restore_reply(store, &project, &need("id")?, reply)?)
        }
        // Undo of a deletion: the notes come back whole (author, place, replies).
        "restore_annotations" => {
            let notes: Vec<annotations::Annotation> = serde_json::from_value(args["notes"].clone()).map_err(|e| format!("bad notes: {e}"))?;
            serde_json::to_value(annotations::restore(store, &project, &notes)?)
        }
        "update_annotation" => serde_json::to_value(annotations::update(store, &project, &need("id")?, &need("text")?)?),
        // A note an agent resolved, open again for it.
        "reopen_annotation" => serde_json::to_value(annotations::reopen(store, &project, &need("id")?)?),
        "remove_annotations" => {
            let ids: Vec<String> = serde_json::from_value(args["ids"].clone()).map_err(|e| e.to_string())?;
            // The notes removed, as saved: the page's Undo puts them back.
            serde_json::to_value(annotations::remove(store, &project, &ids)?)
        }
        other => return Err(format!("'{other}' is not a command on notes")),
    };
    saved.map_err(|e| e.to_string())
}

/// The time a reply was written (`created`), its id, in a request from the page.
fn reply_created(args: &Value) -> Result<u64, String> {
    args["created"].as_u64().ok_or_else(|| "missing reply created".to_string())
}

/// Records the maquette and page the page shows, for the agents' MCP servers: their calls
/// without a `project` or `page` go to them, and their answers say when they work on another
/// maquette.
fn show_project(store: &Store, project: &str, page: Option<&str>) -> Result<(), String> {
    if !store.exists(project) {
        return Err(format!("no maquette '{project}'"));
    }
    store.set_active(project, page);
    Ok(())
}

/// Asks for a project folder (an existing project, or a new folder made in the panel) and
/// opens its maquette (`<folder>/botgma/`, made when missing). None when the user cancels.
async fn choose_folder(cx: &AsyncApp, store: &Store) -> Result<Option<Value>, String> {
    let picked = cx
        .pick_folder(PickFolder::new().title("Open a project folder, or make a new one"))
        .await
        .map_err(|e| e.to_string())?;
    let Some(path) = picked.and_then(|f| f.path) else {
        return Ok(None);
    };
    // Off the main thread: opening a folder may read a large maquette or make a new one.
    let store = store.clone();
    let id = cx
        .background(guarded("opening the folder", move || {
            let p = store.open_folder(Path::new(&path))?;
            store.set_active(&p.id, None);
            Ok(p.id)
        }))
        .await
        .map_err(|e| format!("This folder cannot be opened: {e}"))?;
    Ok(Some(json!({"project": id})))
}

/// Opens a file with the system's app for its type, and says when the system has none.
fn open_in_default_app(path: &Path) -> Result<(), String> {
    system_open(path.as_os_str()).map_err(|e| format!("{e}: open it in your editor"))
}

/// Opens a file or a link with the system's opener (`open` on macOS, `xdg-open` on Linux). An
/// opener still running after 5 seconds (some `xdg-open` run the app until it quits) has found
/// an app: it is left running.
fn system_open(target: &std::ffi::OsStr) -> Result<(), String> {
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let shown = target.to_string_lossy();
    let mut child = std::process::Command::new(opener)
        .arg(target)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("could not open {shown}: {e}"))?;
    match agent_apps::wait_within(&mut child, Duration::from_secs(5))? {
        Some(status) if !status.success() => Err(format!("no app opens {shown} on this computer")),
        _ => Ok(()),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_regions_from_the_page() {
        let rects = json!([[0, 0, 1280, 12], [400, 0, 600, 52.5], [1, 2, 3], [-1, 0, 10, 10], ["x", 0, 1, 1], null]);
        assert_eq!(drag_regions(&rects), vec![[0., 0., 1280., 12.], [400., 0., 600., 52.5]]);
        assert!(drag_regions(&json!(null)).is_empty());
        assert_eq!(drag_regions(&json!(vec![[0, 0, 1, 1]; 20])).len(), 8);
    }

    #[test]
    fn urls_of_the_scheme_reach_the_viewer_routes() {
        assert_eq!(route("app://main/"), ("/", ""));
        assert_eq!(route("app://main"), ("/", ""));
        assert_eq!(route("app://main/#kwitzy/p1"), ("/", ""));
        assert_eq!(route("app://main/api/page?project=a&page=p%201#x"), ("/api/page", "project=a&page=p%201"));
        assert_eq!(route("app://main/assets/a/logo%201.png"), ("/assets/a/logo%201.png", ""));
    }

    #[test]
    fn dropped_files_stay_in_their_folder_and_go_away() {
        let a = keep_dropped(Some("../../etc/passwd"), b"x").unwrap();
        let b = keep_dropped(Some("sub/Design.fig"), b"y").unwrap();
        let c = keep_dropped(Some("Design.fig"), b"z").unwrap();
        for (path, name) in [(&a, "passwd"), (&b, "Design.fig"), (&c, "Design.fig")] {
            let path = Path::new(path);
            assert_eq!(path.file_name().unwrap(), name);
            assert_eq!(path.parent().unwrap().parent().unwrap(), drops_root());
        }
        // Same name, two drops: two files.
        assert_ne!(b, c);
        assert_eq!(std::fs::read(&c).unwrap(), b"z");
        assert!(keep_dropped(Some(""), b"").is_err() && keep_dropped(None, b"").is_err());
        // A `..` from the drops' folder leads out of it: kept.
        let up = drops_root().join("..").join("x");
        forget_dropped([a.as_str(), b.as_str(), c.as_str(), "/etc/hosts", up.to_str().unwrap()]);
        assert!(!Path::new(&a).exists() && !Path::new(&c).exists());
        assert!(Path::new("/etc/hosts").exists(), "only dropped files are deleted");
        assert!(std::env::temp_dir().exists(), "never the temporary folder");
    }

    #[test]
    fn a_hidden_page_is_polled_less_often() {
        let ticks = |visible: bool| (1..=32).filter(|&t| polls_at(t, visible)).count();
        assert_eq!((ticks(true), ticks(false)), (32, 4));
    }

    #[test]
    fn live_updates_go_on_after_a_poll_panicked() {
        let dir = std::env::temp_dir().join(format!("botgma-app-poll-{}", std::process::id()));
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let changes = Arc::new(Mutex::new(viewer::Changes::new(&store)));
        let held = changes.clone();
        // A panic while the lock is held, as in a poll that panics.
        let _ = std::thread::spawn(move || {
            let _guard = held.lock().unwrap();
            panic!("a poll panicked");
        })
        .join();
        assert!(changes.is_poisoned());
        store.set_state("show", json!({"project": "demo", "page": "p1", "t": 1}));
        let events: Vec<_> = poll(&changes, &store).into_iter().map(|e| e.name).collect();
        assert_eq!(events, vec!["show"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_maquette_shown_is_the_agents_default() {
        let dir = std::env::temp_dir().join(format!("botgma-app-shown-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let open = || Store::open_at(dir.join("machine"), dir.join("workspace"));
        let store = open();
        let (a, b) = (store.create("Alpha").unwrap().id, store.create("Beta").unwrap().id);
        show_project(&store, &a, Some("p3")).unwrap();
        show_project(&store, &b, None).unwrap();
        // Another process (an agent's MCP server) reads it from the state file; Alpha's page
        // is not taken for one of Beta's.
        assert_eq!(open().active_project().as_deref(), Some("beta"));
        assert_eq!(open().state()["page"], Value::Null);
        show_project(&store, &b, Some("p1")).unwrap();
        assert_eq!(open().state()["page"], "p1");
        assert_eq!(show_project(&store, "nope", None).unwrap_err(), "no maquette 'nope'");
        assert_eq!(store.active_project(), Some(b));
        // Notes from the page: added, then removed.
        let added = annotation_command(&store, "add_annotation", &json!({"project": "beta", "text": "Bigger"})).unwrap();
        let gone = annotation_command(&store, "remove_annotations", &json!({"project": "beta", "ids": [added["id"]]})).unwrap();
        assert_eq!(gone[0]["text"], "Bigger");
        // A note an agent resolved, reopened from the page.
        let fixed = annotation_command(&store, "add_annotation", &json!({"project": "beta", "text": "Rounder"})).unwrap();
        let fixed_id = fixed["id"].as_str().unwrap().to_string();
        botgma_core::annotations::resolve(&store, "beta", std::slice::from_ref(&fixed_id), None).unwrap();
        let back = annotation_command(&store, "reopen_annotation", &json!({"project": "beta", "id": fixed_id})).unwrap();
        assert_eq!(back["text"], "Rounder");
        assert!(annotation_command(&store, "reopen_annotation", &json!({"project": "beta", "id": fixed_id})).unwrap_err().contains("not found"));
        annotation_command(&store, "remove_annotations", &json!({"project": "beta", "ids": [fixed_id]})).unwrap();
        assert!(annotation_command(&store, "add_annotation", &json!({"text": "x"})).unwrap_err().contains("missing project"));
        // The user's replies: edited, then deleted, by rank.
        let note = annotation_command(&store, "add_annotation", &json!({"project": "beta", "text": "Darker"})).unwrap();
        let id = note["id"].clone();
        // A note with no thread: T3 Code is never asked.
        let no_t3 = || -> Result<(&'static str, PathBuf), String> { panic!("no thread: T3 Code is not needed") };
        reply_command(&store, "reply_annotation", &json!({"project": "beta", "id": id, "text": "Also bigger"}), no_t3).unwrap();
        let replied = reply_command(&store, "reply_annotation", &json!({"project": "beta", "id": id, "text": "Also bigger"}), no_t3).unwrap()["note"].clone();
        let created = replied["replies"][1]["created"].clone();
        let edited = reply_command(&store, "update_reply", &json!({"project": "beta", "id": id, "created": created, "text": "Also wider"}), no_t3).unwrap()["note"].clone();
        assert_eq!(edited["replies"][1]["text"], "Also wider");
        let left = annotation_command(&store, "remove_reply", &json!({"project": "beta", "id": id, "created": created})).unwrap();
        assert_eq!(left["replies"].as_array().map(Vec::len), Some(1));
        let back = annotation_command(&store, "restore_reply", &json!({"project": "beta", "id": id, "reply": edited["replies"][1]})).unwrap();
        assert_eq!(back, edited);
        assert_eq!(annotation_command(&store, "remove_reply", &json!({"project": "beta", "id": id})).unwrap_err(), "missing reply created");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn the_users_reply_goes_to_the_notes_t3_thread() {
        use botgma_core::annotations::{self, Author};
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("botgma-app-reply-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let project = store.create("Alpha").unwrap().id;
        // A stand-in `t3` that logs what it is asked, and one that fails.
        let (t3, log) = (dir.join("t3"), dir.join("calls"));
        std::fs::write(&t3, format!("#!/bin/sh\necho \"$*\" >> '{}'\ncat > /dev/null\n", log.display())).unwrap();
        std::fs::set_permissions(&t3, std::fs::Permissions::from_mode(0o755)).unwrap();
        let here = || Ok(("T3 Code", t3.clone()));
        let reply = |id: &str, text: &str, t3: &dyn Fn() -> Result<(&'static str, PathBuf), String>| {
            reply_command(&store, "reply_annotation", &json!({"project": project, "id": id, "text": text}), t3).unwrap()
        };
        // A note with no thread: saved only, T3 Code never asked.
        annotations::add(&store, &project, Author::Agent, None, None, "Proposal", (None, None)).unwrap();
        let out = reply("a1", "Yes", &|| panic!("no thread: T3 Code is not needed"));
        assert_eq!((out["note"]["replies"][0]["text"].as_str(), out.get("sent"), out.get("unsent")), (Some("Yes"), None, None));
        // The agent wrote it from a T3 Code thread: the reply goes there, marked as sent.
        annotations::set_thread(&store, &project, "a1", "mcp:t-1").unwrap();
        let out = reply("a1", "Bigger", &here);
        assert_eq!(out["sent"], "T3 Code");
        assert_eq!(out["note"]["replies"][1]["sent"], "T3 Code");
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "thread send mcp:t-1 -\n");
        // Its edit goes too.
        let created = out["note"]["replies"][1]["created"].clone();
        let edited = reply_command(&store, "update_reply", &json!({"project": project, "id": "a1", "created": created, "text": "Much bigger"}), here).unwrap();
        assert_eq!((edited["sent"].as_str(), edited["note"]["replies"][1]["text"].as_str()), (Some("T3 Code"), Some("Much bigger")));
        // T3 Code missing: the reply is saved, and the page says why it did not go.
        let out = reply("a1", "Also red", &|| Err("T3 Code is not installed on this computer (no `t3` command)".into()));
        assert_eq!(out["unsent"], "T3 Code is not installed on this computer (no `t3` command)");
        assert_eq!(out["note"]["replies"][2]["text"], "Also red");
        assert!(out["note"]["replies"][2].get("sent").is_none());
        assert_eq!(annotations::list(&store, &project)[0].replies.len(), 3);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_panic_becomes_an_error() {
        let r: Result<(), String> = guarded("the test", || panic!("boom"))();
        assert_eq!(r, Err("the test failed (internal error)".into()));
        assert_eq!(guarded("x", || Ok::<_, String>(2))(), Ok(2));
    }
}
