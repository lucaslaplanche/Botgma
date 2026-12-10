//! Botgma engine: maquettes store, history, layout, SVG/PNG rendering, tokens export and
//! Figma import. Shared by the `botgma` CLI (MCP server) and the desktop app.

pub mod annotations;
pub mod codegen;
pub mod brief;
pub mod project_docs;
pub mod components;
pub mod docs;
pub mod fig;
pub mod find;
pub mod figma;
pub mod git;
pub mod history;
pub mod icons;
pub mod layout;
pub mod model;
pub mod render;
pub mod rules;
pub mod store;
pub mod svg;
pub mod sync;
pub mod tailwind;
pub mod text;
pub mod tokens_export;
pub mod vars;
pub mod versions;
pub mod viewer;

use std::path::PathBuf;

/// A GET request that gives up after `secs` seconds: without a deadline, a stalled server would
/// leave an import, a font download or the app's update check waiting forever.
pub fn http_get(url: &str, secs: u64) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
    ureq::get(url).config().timeout_global(Some(std::time::Duration::from_secs(secs))).build()
}

/// Environment variable `BOTGMA_<name>`, or its pre-rename `MAQUETTE_<name>`.
pub fn env_var(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(format!("BOTGMA_{name}"))
        .or_else(|| std::env::var_os(format!("MAQUETTE_{name}")))
}

/// Machine state folder: `BOTGMA_DATA`, else `~/.botgma`.
pub fn data_dir() -> PathBuf {
    if let Some(d) = env_var("DATA") {
        return PathBuf::from(d);
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = home.join(".botgma");
    // The project was called "maquette": keep its history, Figma token and settings.
    let legacy = home.join(".maquette");
    if !dir.exists() && legacy.is_dir() && std::fs::rename(&legacy, &dir).is_ok() {
        eprintln!("botgma: moved {} to {}", legacy.display(), dir.display());
    }
    dir
}

/// Run the current thread at a lower priority (macOS "utility" QoS), so renders and imports
/// triggered by Claude never make the computer or the app sluggish. No effect elsewhere.
pub fn background_priority() {
    #[cfg(target_os = "macos")]
    {
        // <pthread/qos.h>: QOS_CLASS_UTILITY = 0x11.
        unsafe extern "C" {
            fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
        }
        unsafe {
            pthread_set_qos_class_self_np(0x11, 0);
        }
    }
}
