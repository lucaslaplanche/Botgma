//! Botgma desktop app: the maquettes viewer in a native window. The viewer page and its routes
//! come from `botgma_core::viewer`, served through the `botgma://` protocol (no local port);
//! live updates are Tauri events.

// No console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipboard;

use botgma_core::store::Store;
use botgma_core::{figma, text, viewer};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;
use tauri::http::{Request, Response};
use tauri::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, Wry};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

fn main() {
    let store = Store::open(botgma_core::data_dir());
    text::init(&store.font_dirs());
    let protocol_store = store.clone();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(store)
        .register_asynchronous_uri_scheme_protocol("botgma", move |_ctx, request, responder| {
            // Renders can take a while: answer off the main thread.
            let store = protocol_store.clone();
            std::thread::spawn(move || {
                botgma_core::background_priority();
                // A panic must not leave the page waiting for an answer.
                let response = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    respond(&store, request)
                }))
                .unwrap_or_else(|_| {
                    Response::builder()
                        .status(500)
                        .body(vec![])
                        .expect("empty response")
                });
                responder.respond(response)
            });
        })
        .invoke_handler(tauri::generate_handler![
            import_file,
            save_tokens,
            pick_workspace,
            save_export,
            copy_export,
            copy_text,
            set_selection,
            add_annotation,
            update_annotation,
            remove_annotations,
            add_references,
            cli_command,
            check_update,
            install_update,
            open_present
        ])
        .menu(menu)
        .on_menu_event(on_menu)
        .setup(|app| {
            let window =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::CustomProtocol(viewer_url()))
                    .title("Botgma")
                    .inner_size(1280.0, 820.0)
                    .min_inner_size(480.0, 360.0);
            // Immersive window: the viewer's top bar is the title bar (traffic lights kept).
            #[cfg(target_os = "macos")]
            let window = window
                .title_bar_style(tauri::TitleBarStyle::Overlay)
                .hidden_title(true)
                .traffic_light_position(tauri::LogicalPosition::new(18.0, 32.0));
            window.build()?;
            watch(app.handle().clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Botgma");
}

/// Windows and Android expose custom protocols as `http://<scheme>.localhost`.
fn viewer_url() -> tauri::Url {
    let url = if cfg!(any(windows, target_os = "android")) {
        "http://botgma.localhost/"
    } else {
        "botgma://localhost/"
    };
    url.parse().expect("viewer url")
}

fn respond(store: &Store, request: Request<Vec<u8>>) -> Response<Vec<u8>> {
    let uri = request.uri();
    let r = viewer::handle(
        store,
        &viewer::Request {
            method: request.method().as_str(),
            path: uri.path(),
            query: uri.query().unwrap_or(""),
        },
    );
    let mut out = Response::builder().status(r.status);
    if !r.content_type.is_empty() {
        out = out.header("content-type", r.content_type);
    }
    for (name, value) in r.headers {
        out = out.header(name, value);
    }
    out.body(r.body).unwrap_or_else(|_| {
        Response::builder()
            .status(500)
            .body(vec![])
            .expect("empty response")
    })
}

/// Live updates (maquette changes, `show` requests from Claude) and the inbox import.
fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        botgma_core::background_priority();
        let store = app.state::<Store>().inner().clone();
        let mut changes = viewer::Changes::new(&store);
        let mut tick = 0u32;
        loop {
            std::thread::sleep(Duration::from_millis(250));
            for e in changes.poll(&store) {
                let _ = app.emit(&format!("botgma:{}", e.name), e.data);
            }
            tick += 1;
            if tick.is_multiple_of(8) {
                viewer::import_inbox(&store);
            }
        }
    });
}

fn import(store: &Store, path: &Path) -> Result<Value, String> {
    let r = viewer::import_file(store, path)?;
    Ok(json!({"project": r.project, "report": figma::report_text(&r)}))
}

/// Import a .fig (or Figma JSON) file dropped on the window.
#[tauri::command]
async fn import_file(store: State<'_, Store>, path: String) -> Result<Value, String> {
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || import(&store, Path::new(&path)))
        .await
        .map_err(|e| e.to_string())?
}

/// Save the maquette's tokens (JSON / Tailwind / CSS) where the user chooses.
#[tauri::command]
fn save_tokens(
    app: AppHandle,
    store: State<'_, Store>,
    project: String,
    format: String,
) -> Result<(), String> {
    let p = store.load_shared(&project)?;
    let (name, _, body) = viewer::token_file(&p, &format);
    app.dialog()
        .file()
        .set_title("Export variables")
        .set_file_name(name)
        .save_file(move |path| {
            let Some(path) = path.and_then(|p| p.into_path().ok()) else {
                return;
            };
            if let Err(e) = std::fs::write(&path, body) {
                error(&app, &format!("Export failed: {e}"));
            }
        });
    Ok(())
}

/// Export the selected layer (or the page) as PNG / PDF / SVG where the user chooses.
#[tauri::command]
async fn save_export(
    app: AppHandle,
    project: String,
    id: Option<String>,
    page: Option<String>,
    format: String,
    mode: Option<String>,
) -> Result<bool, String> {
    let store = app.state::<Store>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (name, _, bytes) =
            viewer::export_file(&store, &project, id.as_deref(), page.as_deref(), &format, mode.as_deref())?;
        let Some(path) = app
            .dialog()
            .file()
            .set_title("Export")
            .set_file_name(name)
            .blocking_save_file()
            .and_then(|p| p.into_path().ok())
        else {
            return Ok(false);
        };
        std::fs::write(&path, bytes).map_err(|e| format!("Export failed: {e}"))?;
        Ok(true)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Copy the selected layer (or the page) to the clipboard: PNG or PDF as an image, SVG as text.
#[tauri::command]
async fn copy_export(
    app: AppHandle,
    project: String,
    id: Option<String>,
    page: Option<String>,
    format: String,
    mode: Option<String>,
) -> Result<(), String> {
    let store = app.state::<Store>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (_, _, bytes) =
            viewer::export_file(&store, &project, id.as_deref(), page.as_deref(), &format, mode.as_deref())?;
        clipboard::copy(&format, &bytes)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Copy text (a layer id) to the clipboard.
#[tauri::command]
fn copy_text(text: String) -> Result<(), String> {
    clipboard::copy("text", text.as_bytes())
}

/// The layer selected in the app, shared with the agent (MCP `selection`). None clears it.
#[tauri::command]
fn set_selection(store: State<'_, Store>, selection: Option<Value>) {
    store.set_state("selection", selection.unwrap_or(Value::Null));
}

/// Pin a note on the maquette for the agent (MCP `annotations`).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn add_annotation(
    store: State<'_, Store>,
    project: String,
    page: String,
    node: Option<String>,
    node_name: Option<String>,
    text: String,
    x: f64,
    y: f64,
) -> Result<Value, String> {
    let node = node.map(|id| (id.clone(), node_name.unwrap_or(id)));
    let a = botgma_core::annotations::add(&store, &project, &page, node, &text, (x, y))?;
    serde_json::to_value(a).map_err(|e| e.to_string())
}

/// Images dropped on a maquette: added to its brief as references (Moodboard page).
#[tauri::command]
async fn add_references(store: State<'_, Store>, project: String, paths: Vec<String>) -> Result<Value, String> {
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || viewer::add_references(&store, &project, &paths))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn update_annotation(store: State<'_, Store>, project: String, id: String, text: String) -> Result<Value, String> {
    let a = botgma_core::annotations::update(&store, &project, &id, &text)?;
    serde_json::to_value(a).map_err(|e| e.to_string())
}

#[tauri::command]
fn remove_annotations(store: State<'_, Store>, project: String, ids: Vec<String>) -> Result<usize, String> {
    botgma_core::annotations::remove(&store, &project, &ids)
}

/// Look for a newer version (latest.json in the Homebrew tap). Returns {version, notes} or null.
#[tauri::command]
async fn check_update(app: AppHandle) -> Result<Value, String> {
    use tauri_plugin_updater::UpdaterExt;
    let update = app.updater().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())?;
    Ok(match update {
        Some(u) => json!({"version": u.version, "notes": u.body}),
        None => Value::Null,
    })
}

/// Download the new version, replace the app and restart it.
#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_updater::UpdaterExt;
    let update = app.updater().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())?;
    let Some(update) = update else {
        return Err("Botgma is up to date".into());
    };
    update.download_and_install(|_, _| {}, || {}).await.map_err(|e| e.to_string())?;
    app.restart()
}

/// Open the presentation window on a mockup's screens (or point the open one at them): a
/// separate window, so the main view stays where it was. Async: building a window from a
/// synchronous command can deadlock on Windows.
#[tauri::command]
async fn open_present(
    app: AppHandle,
    project: String,
    page: Option<String>,
    mode: Option<String>,
    screen: Option<String>,
) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("present") {
        app.emit_to(
            "present",
            "botgma:present",
            json!({"project": project, "page": page, "mode": mode, "screen": screen}),
        )
        .map_err(|e| e.to_string())?;
        return window.set_focus().map_err(|e| e.to_string());
    }
    let mut url = viewer_url().join("present").map_err(|e| e.to_string())?;
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("project", &project);
        for (key, value) in [("page", page), ("mode", mode), ("screen", screen)] {
            if let Some(value) = value {
                query.append_pair(key, &value);
            }
        }
    }
    WebviewWindowBuilder::new(&app, "present", WebviewUrl::CustomProtocol(url))
        .title("Botgma · Present")
        .inner_size(1280.0, 820.0)
        .min_inner_size(360.0, 360.0)
        .background_color(tauri::window::Color(30, 30, 30, 255))
        .build()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// The MCP server command an agent runs to use Botgma (for the welcome screen); any MCP client
/// works, so no client-specific command.
#[tauri::command]
fn cli_command() -> String {
    let cli = std::env::current_exe()
        .ok()
        .map(|exe| exe.with_file_name("botgma"))
        .filter(|cli| cli.exists())
        .map(|cli| cli.display().to_string())
        .unwrap_or_else(|| "botgma".into());
    format!("\"{cli}\" mcp")
}

fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let item =
        |id: &str, text: &str, accel: Option<&str>| MenuItem::with_id(app, id, text, true, accel);
    let file = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &item("import", "Import .fig File…", Some("CmdOrCtrl+O"))?,
            &item("workspace", "Change Mockups Folder…", None)?,
            &item("connect", "Connect an Agent…", None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::close_window(app, Some("Close Window"))?,
        ],
    )?;
    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::copy(app, Some("Copy"))?,
            &PredefinedMenuItem::select_all(app, Some("Select All"))?,
        ],
    )?;
    let view = Submenu::with_items(
        app,
        "View",
        true,
        &[&PredefinedMenuItem::fullscreen(
            app,
            Some("Enter Full Screen"),
        )?],
    )?;
    let window = Submenu::with_items(
        app,
        "Window",
        true,
        &[&PredefinedMenuItem::minimize(app, Some("Minimize"))?],
    )?;
    #[cfg(target_os = "macos")]
    {
        let app_menu = Submenu::with_items(
            app,
            "Botgma",
            true,
            &[
                &PredefinedMenuItem::about(app, Some("About Botgma"), None)?,
                &item("update", "Check for Updates…", None)?,
                &PredefinedMenuItem::separator(app)?,
                &PredefinedMenuItem::hide(app, Some("Hide Botgma"))?,
                &PredefinedMenuItem::hide_others(app, Some("Hide Others"))?,
                &PredefinedMenuItem::separator(app)?,
                &PredefinedMenuItem::quit(app, Some("Quit Botgma"))?,
            ],
        )?;
        Menu::with_items(app, &[&app_menu, &file, &edit, &view, &window])
    }
    #[cfg(not(target_os = "macos"))]
    Menu::with_items(app, &[&file, &edit, &view, &window])
}

fn on_menu(app: &AppHandle, event: MenuEvent) {
    match event.id().as_ref() {
        "import" => pick_and_import(app),
        "workspace" => change_workspace(app),
        "update" => {
            let _ = app.emit("botgma:check-update", ());
        }
        "connect" => {
            let _ = app.emit("botgma:welcome", ());
        }
        _ => {}
    }
}

fn pick_and_import(app: &AppHandle) {
    let app = app.clone();
    app.clone()
        .dialog()
        .file()
        .set_title("Import a Figma file")
        .add_filter("Figma", &["fig", "json"])
        .pick_file(move |path| {
            let Some(path) = path.and_then(|p| p.into_path().ok()) else {
                return;
            };
            std::thread::spawn(move || {
                let name = file_name(&path);
                let _ = app.emit("botgma:importing", json!({ "name": name }));
                let store = app.state::<Store>().inner().clone();
                match import(&store, &path) {
                    Ok(r) => {
                        let _ = app.emit(
                            "botgma:imported",
                            json!({"project": r["project"], "name": name}),
                        );
                    }
                    Err(e) => {
                        let _ = app.emit("botgma:import-failed", json!({"name": name, "error": e}));
                    }
                }
            });
        });
}

/// Ask for the mockups folder and make it the app's default (the viewer follows through the
/// change events). None when the user cancels.
fn choose_workspace(app: &AppHandle) -> Result<Option<Value>, String> {
    let store = app.state::<Store>().inner().clone();
    let Some(path) = app
        .dialog()
        .file()
        .set_title("Mockups folder")
        .set_directory(store.workspace())
        .blocking_pick_folder()
        .and_then(|p| p.into_path().ok())
    else {
        return Ok(None);
    };
    store
        .set_workspace(&path)
        .map_err(|e| format!("This folder cannot be used: {e}"))?;
    Ok(Some(viewer::workspace(&store)))
}

/// From the Mockups dialog's "Change…" button.
#[tauri::command]
async fn pick_workspace(app: AppHandle) -> Result<Option<Value>, String> {
    tauri::async_runtime::spawn_blocking(move || choose_workspace(&app))
        .await
        .map_err(|e| e.to_string())?
}

/// From the File menu.
fn change_workspace(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || match choose_workspace(&app) {
        Ok(Some(w)) => info(
            &app,
            &format!(
                "Mockups folder: {}\n\nEach mockup is a folder in it. Claude uses this folder from its next session.",
                w["path"].as_str().unwrap_or("")
            ),
        ),
        Ok(None) => {}
        Err(e) => error(&app, &e),
    });
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn info(app: &AppHandle, msg: &str) {
    message(app, msg, MessageDialogKind::Info);
}

fn error(app: &AppHandle, msg: &str) {
    message(app, msg, MessageDialogKind::Error);
}

/// A message attached to the viewer window (macOS does not show it without a parent window).
fn message(app: &AppHandle, msg: &str, kind: MessageDialogKind) {
    let mut dialog = app.dialog().message(msg).title("Botgma").kind(kind);
    if let Some(window) = app.get_webview_window("main") {
        dialog = dialog.parent(&window);
    }
    dialog.show(|_| {});
}
