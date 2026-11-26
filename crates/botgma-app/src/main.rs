//! Botgma desktop app: the maquettes viewer in a native window. The viewer page and its routes
//! come from `botgma_core::viewer`, served through the `botgma://` protocol (no local port);
//! live updates are Tauri events.

// No console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod claude;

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
        .manage(store)
        .register_asynchronous_uri_scheme_protocol("botgma", move |_ctx, request, responder| {
            // Renders can take a while: answer off the main thread.
            let store = protocol_store.clone();
            std::thread::spawn(move || responder.respond(respond(&store, request)));
        })
        .invoke_handler(tauri::generate_handler![import_file, save_tokens])
        .menu(menu)
        .on_menu_event(on_menu)
        .setup(|app| {
            WebviewWindowBuilder::new(app, "main", WebviewUrl::CustomProtocol(viewer_url()))
                .title("Botgma")
                .inner_size(1280.0, 820.0)
                .min_inner_size(480.0, 360.0)
                .build()?;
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
    let filename = request
        .headers()
        .get("x-filename")
        .and_then(|v| v.to_str().ok());
    let r = viewer::handle(
        store,
        &viewer::Request {
            method: request.method().as_str(),
            path: uri.path(),
            query: uri.query().unwrap_or(""),
            filename,
            body: request.body(),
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
        .set_title("Exporter les variables")
        .set_file_name(name)
        .save_file(move |path| {
            let Some(path) = path.and_then(|p| p.into_path().ok()) else {
                return;
            };
            if let Err(e) = std::fs::write(&path, body) {
                error(&app, &format!("Export impossible : {e}"));
            }
        });
    Ok(())
}

fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let item =
        |id: &str, text: &str, accel: Option<&str>| MenuItem::with_id(app, id, text, true, accel);
    let file = Submenu::with_items(
        app,
        "Fichier",
        true,
        &[
            &item("import", "Importer un fichier .fig…", Some("CmdOrCtrl+O"))?,
            &item("workspace", "Choisir le dossier des maquettes…", None)?,
            &PredefinedMenuItem::separator(app)?,
            &item("connect", "Connecter Claude…", None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::close_window(app, Some("Fermer la fenêtre"))?,
        ],
    )?;
    let edit = Submenu::with_items(
        app,
        "Édition",
        true,
        &[
            &PredefinedMenuItem::copy(app, Some("Copier"))?,
            &PredefinedMenuItem::select_all(app, Some("Tout sélectionner"))?,
        ],
    )?;
    let view = Submenu::with_items(
        app,
        "Présentation",
        true,
        &[&PredefinedMenuItem::fullscreen(app, Some("Plein écran"))?],
    )?;
    let window = Submenu::with_items(
        app,
        "Fenêtre",
        true,
        &[&PredefinedMenuItem::minimize(app, Some("Réduire"))?],
    )?;
    #[cfg(target_os = "macos")]
    {
        let app_menu = Submenu::with_items(
            app,
            "Botgma",
            true,
            &[
                &PredefinedMenuItem::about(app, Some("À propos de Botgma"), None)?,
                &PredefinedMenuItem::separator(app)?,
                &PredefinedMenuItem::hide(app, Some("Masquer Botgma"))?,
                &PredefinedMenuItem::hide_others(app, Some("Masquer les autres"))?,
                &PredefinedMenuItem::separator(app)?,
                &PredefinedMenuItem::quit(app, Some("Quitter Botgma"))?,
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
        "workspace" => pick_workspace(app),
        "connect" => connect_claude(app),
        _ => {}
    }
}

fn pick_and_import(app: &AppHandle) {
    let app = app.clone();
    app.clone()
        .dialog()
        .file()
        .set_title("Importer un fichier Figma")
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

fn pick_workspace(app: &AppHandle) {
    let app = app.clone();
    let store = app.state::<Store>().inner().clone();
    app.clone()
        .dialog()
        .file()
        .set_title("Dossier des maquettes")
        .set_directory(store.workspace())
        .pick_folder(move |path| {
            let Some(path) = path.and_then(|p| p.into_path().ok()) else {
                return;
            };
            // The viewer follows through the change events of the new folder's maquettes.
            match store.set_workspace(&path) {
                Ok(()) => info(
                    &app,
                    &format!(
                        "Maquettes : {}\n\nClaude utilisera ce dossier à son prochain démarrage.",
                        path.display()
                    ),
                ),
                Err(e) => error(&app, &format!("Dossier refusé : {e}")),
            }
        });
}

fn connect_claude(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || match claude::connect() {
        Ok(msg) => info(&app, &msg),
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
