//! Clipboard for the "Copy" menu: text (ids, SVG) with pbcopy, PNG and PDF as images through
//! AppleScript, which can put any pasteboard type (no extra dependency). macOS only.

use std::io::Write;
use std::process::{Command, Stdio};

/// `kind`: "text" or "svg" (copied as text), "png" or "pdf" (copied as an image).
pub fn copy(kind: &str, bytes: &[u8]) -> Result<(), String> {
    if !cfg!(target_os = "macos") {
        return Err("copying is only available on macOS for now".into());
    }
    match kind {
        "png" | "pdf" => {
            let file =
                std::env::temp_dir().join(format!("botgma-copy-{}.{kind}", std::process::id()));
            std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
            // «class PNGf» and «class PDF » are the pasteboard types of images and PDFs.
            let class = if kind == "png" {
                "«class PNGf»"
            } else {
                "«class PDF »"
            };
            let script = format!(
                "set the clipboard to (read (POSIX file \"{}\") as {class})",
                file.display()
            );
            let out = Command::new("osascript")
                .arg("-e")
                .arg(script)
                .output()
                .map_err(|e| e.to_string())?;
            let _ = std::fs::remove_file(&file);
            if out.status.success() {
                Ok(())
            } else {
                Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
            }
        }
        _ => {
            let mut child = Command::new("pbcopy")
                .stdin(Stdio::piped())
                .spawn()
                .map_err(|e| e.to_string())?;
            child
                .stdin
                .take()
                .ok_or("no stdin")?
                .write_all(bytes)
                .map_err(|e| e.to_string())?;
            child.wait().map_err(|e| e.to_string())?;
            Ok(())
        }
    }
}
