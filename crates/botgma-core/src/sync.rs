//! Git sync of the maquettes folder. When it is on (config "sync": true) and the folder is in
//! a git repository, the changes made through Botgma (MCP tools, imports) are committed with a
//! message built from those actions, then pushed. Botgma never commits on the default or a
//! production branch (main, master, prod…): it moves the repository to a "botgma" branch.

use crate::store::Store;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// Time without new action before a sync (Claude usually makes several edits in a row).
const IDLE: Duration = Duration::from_secs(12);
/// The branch Botgma uses when the current one must not be touched.
pub const SAFE_BRANCH: &str = "botgma";
const PROTECTED: &[&str] = &[
    "main",
    "master",
    "prod",
    "production",
    "live",
    "release",
    "staging",
];

pub struct Repo {
    pub root: PathBuf,
    /// None when HEAD is detached.
    pub branch: Option<String>,
    pub default_branch: Option<String>,
    pub upstream: Option<String>,
    pub has_remote: bool,
}

impl Repo {
    /// The current branch must not receive Botgma's commits.
    pub fn protected(&self) -> bool {
        match &self.branch {
            None => true,
            Some(b) => Some(b) == self.default_branch.as_ref() || PROTECTED.contains(&b.as_str()),
        }
    }

    /// Branch the commits go to.
    pub fn target(&self) -> String {
        match &self.branch {
            Some(b) if !self.protected() => b.clone(),
            _ => SAFE_BRANCH.to_string(),
        }
    }
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// The git repository holding `dir`, if any.
pub fn repo(dir: &Path) -> Option<Repo> {
    let root = PathBuf::from(git(dir, &["rev-parse", "--show-toplevel"]).ok()?);
    let branch = git(&root, &["branch", "--show-current"])
        .ok()
        .filter(|b| !b.is_empty());
    let default_branch = git(
        &root,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    )
    .ok()
    .map(|b| b.trim_start_matches("origin/").to_string());
    let upstream = git(
        &root,
        &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
    )
    .ok();
    let has_remote = git(&root, &["remote"])
        .map(|r| !r.is_empty())
        .unwrap_or(false);
    Some(Repo {
        root,
        branch,
        default_branch,
        upstream,
        has_remote,
    })
}

pub fn enabled(store: &Store) -> bool {
    store
        .config()
        .get("sync")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

pub fn set_enabled(store: &Store, on: bool) -> Result<(), String> {
    store.set_config("sync", Value::Bool(on))
}

fn journal(store: &Store) -> PathBuf {
    store.root.join("sync-journal.txt")
}

/// Note an action for the next commit message (only when the sync is on).
pub fn record(store: &Store, action: &str) {
    if !enabled(store) {
        return;
    }
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(journal(store))
    {
        let _ = writeln!(f, "{}", action.replace('\n', " "));
    }
}

/// What the viewer shows about the folder and its sync.
pub fn status(store: &Store) -> Value {
    let ws = store.workspace();
    let last = std::fs::read(store.root.join("sync-status.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let git = repo(&ws).map(|r| {
        json!({
            "branch": r.branch, "target": r.target(), "protected": r.protected(),
            "remote": r.has_remote, "upstream": r.upstream,
        })
    });
    json!({"enabled": enabled(store), "git": git, "last": last})
}

/// Commit message: a subject naming the maquettes, then one line per distinct action.
fn message(lines: &[String]) -> (String, String) {
    let mut actions: Vec<(String, usize)> = vec![];
    for l in lines.iter().map(|l| l.trim()).filter(|l| !l.is_empty()) {
        match actions.iter_mut().find(|(a, _)| a == l) {
            Some((_, n)) => *n += 1,
            None => actions.push((l.to_string(), 1)),
        }
    }
    let mut projects: Vec<&str> = lines
        .iter()
        .filter_map(|l| l.split(" · ").nth(1))
        .map(|p| p.split('/').next().unwrap_or(p).trim())
        .filter(|p| !p.is_empty())
        .collect();
    projects.sort();
    projects.dedup();
    let subject = match projects.as_slice() {
        [] => "Botgma: update maquettes".to_string(),
        many => format!("Botgma: update {}", many.join(", ")),
    };
    let body = actions
        .iter()
        .map(|(a, n)| {
            if *n > 1 {
                format!("- {a} (×{n})")
            } else {
                format!("- {a}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    (subject, body)
}

/// Result of a sync: what happened, or what failed (`committed`: the commit was made, only the
/// push failed — the actions must not be committed again).
pub struct Failure {
    pub committed: bool,
    pub message: String,
}

fn fail(committed: bool) -> impl Fn(String) -> Failure {
    move |message| Failure { committed, message }
}

/// Commit the maquettes folder's changes and send them to the remote (commits left unpushed
/// by an earlier failure go too). Returns a summary.
pub fn commit_and_push(store: &Store, lines: &[String]) -> Result<String, Failure> {
    let ws = store.workspace();
    let r = repo(&ws)
        .ok_or_else(|| fail(false)("the maquettes folder is not in a git repository".into()))?;
    let ws_arg = ws.to_string_lossy().into_owned();
    // The inbox holds .fig files waiting to be imported: never committed.
    let exclude = format!(":(exclude){}", ws.join("inbox").to_string_lossy());
    let changes =
        git(&r.root, &["status", "--porcelain", "--", &ws_arg, &exclude]).map_err(fail(false))?;
    let target = r.target();
    let mut subject = String::new();
    if !changes.is_empty() {
        if r.branch.as_deref() != Some(target.as_str()) {
            // Botgma's own branch (uncommitted changes follow the switch).
            if git(&r.root, &["switch", &target]).is_err() {
                git(&r.root, &["switch", "-c", &target]).map_err(fail(false))?;
            }
        }
        git(&r.root, &["add", "-A", "--", &ws_arg, &exclude]).map_err(fail(false))?;
        let (s, body) = message(lines);
        git(
            &r.root,
            &["commit", "-m", &s, "-m", &body, "--", &ws_arg, &exclude],
        )
        .map_err(fail(false))?;
        subject = s;
    } else if r.branch.as_deref() != Some(target.as_str()) {
        return Ok("nothing to commit".into());
    }
    let Some(remote) = git(&r.root, &["remote"])
        .ok()
        .and_then(|r| r.lines().next().map(str::to_string))
    else {
        return Ok(if subject.is_empty() {
            "nothing to commit".into()
        } else {
            format!("committed on {target} (no remote): {subject}")
        });
    };
    let upstream = git(
        &r.root,
        &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
    )
    .ok();
    let ahead = match &upstream {
        Some(_) => git(&r.root, &["rev-list", "--count", "@{u}..HEAD"])
            .ok()
            .and_then(|n| n.parse::<u32>().ok())
            .unwrap_or(0),
        None => 1,
    };
    if ahead == 0 {
        return Ok("nothing to commit".into());
    }
    let pushed = match upstream {
        Some(_) => git(&r.root, &["push"]),
        None => git(&r.root, &["push", "-u", &remote, &target]),
    };
    let committed = !subject.is_empty();
    match pushed {
        Ok(_) if committed => Ok(format!("committed and pushed to {target}: {subject}")),
        Ok(_) => Ok(format!("pushed {ahead} pending commit(s) to {target}")),
        Err(e) => Err(fail(committed)(format!(
            "committed on {target}, but the push failed: {e}"
        ))),
    }
}

/// One pass: when the sync is on and the last action is older than IDLE (or right away with
/// `now`, e.g. when the MCP server stops), take the journal (only one process gets it) and sync.
pub fn run_once(store: &Store, now: bool) {
    let path = journal(store);
    let age = std::fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok());
    let ready = age.is_some_and(|age| now || age >= IDLE);
    if !ready || !enabled(store) {
        return;
    }
    let claimed = path.with_extension(format!("{}.txt", std::process::id()));
    if std::fs::rename(&path, &claimed).is_err() {
        return;
    }
    let lines: Vec<String> = std::fs::read_to_string(&claimed)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect();
    let result = commit_and_push(store, &lines);
    if let Err(Failure {
        committed: false, ..
    }) = &result
    {
        // Nothing was committed: these actions go with the next sync. (A failed push is
        // retried at the next sync without committing them again.)
        let previous = std::fs::read_to_string(&path).unwrap_or_default();
        let _ = std::fs::write(&path, lines.join("\n") + "\n" + &previous);
    }
    let _ = std::fs::remove_file(&claimed);
    let (ok, text) = match result {
        Ok(t) => (true, t),
        Err(e) => (false, e.message),
    };
    let _ = std::fs::write(
        store.root.join("sync-status.json"),
        json!({"ok": ok, "message": text, "time": crate::store::now_ms()}).to_string(),
    );
}

/// Background thread syncing every few seconds (MCP server, web viewer, desktop app).
pub fn spawn_worker(store: Store) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(4));
            run_once(&store, false);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_message() {
        let lines = vec![
            "add · kwitzy/Mobile".to_string(),
            "add · kwitzy/Mobile".to_string(),
            "variables set · kwitzy".to_string(),
        ];
        let (subject, body) = message(&lines);
        assert_eq!(subject, "Botgma: update kwitzy");
        assert_eq!(body, "- add · kwitzy/Mobile (×2)\n- variables set · kwitzy");
    }
}
