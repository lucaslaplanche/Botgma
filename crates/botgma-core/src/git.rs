//! Whether the mockups folder is in a git repository, and on which branch: the viewer shows it
//! so the user knows their mockups are versioned (they commit and push them themselves).

use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// `{"branch": "main"}` (branch null when HEAD is detached) when `dir` is in a git repository.
pub fn info(dir: &Path) -> Option<Value> {
    git(dir, &["rev-parse", "--show-toplevel"])?;
    let branch = git(dir, &["branch", "--show-current"]).filter(|b| !b.is_empty());
    Some(json!({ "branch": branch }))
}
