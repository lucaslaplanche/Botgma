//! Whether the mockups folder is in a git repository, on which branch, and whether it is on
//! GitHub: the viewer shows it so the user knows their mockups are versioned (they commit and
//! push them themselves).

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    // The repository of `dir`, not one named by the environment (a git hook's GIT_DIR).
    let out = Command::new("git")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// For a path in a linked worktree (`git worktree add`): the worktree's folder and the
/// repository's main checkout, which holds the project's one maquette. None in a main checkout,
/// a submodule or outside a repository. Read from the worktree's `.git` file, without running git.
pub fn worktree(path: &Path) -> Option<(PathBuf, PathBuf)> {
    let root = path.ancestors().find(|d| d.join(".git").exists())?;
    // A main checkout's .git is a folder: reading it fails.
    let pointer = std::fs::read_to_string(root.join(".git")).ok()?;
    let gitdir = root.join(pointer.strip_prefix("gitdir:")?.trim());
    // Only a worktree's git folder names the common one (a submodule's does not).
    let common = std::fs::read_to_string(gitdir.join("commondir")).ok()?;
    let common = gitdir.join(common.trim()).canonicalize().ok()?;
    let main = common.parent().filter(|_| common.file_name().is_some_and(|n| n == ".git"))?;
    Some((root.to_path_buf(), main.to_path_buf()))
}

/// The same path in the main checkout of the worktree holding it (`worktree`), when it is there
/// too: a folder made on a branch only has none.
pub fn in_main_checkout(path: &Path) -> Option<PathBuf> {
    let (root, main) = worktree(path)?;
    let same = main.join(path.strip_prefix(root).ok()?);
    same.exists().then_some(same)
}

/// `{"branch": "main", "github": true}` when `dir` is in a git repository: its branch (null when
/// HEAD is detached), and whether its `origin` remote is on github.com (HTTPS or SSH).
pub fn info(dir: &Path) -> Option<Value> {
    // Fails outside a repository; empty when HEAD is detached.
    let branch = git(dir, &["branch", "--show-current"])?;
    let branch = Some(branch).filter(|b| !b.is_empty());
    let github = git(dir, &["remote", "get-url", "origin"]).is_some_and(|url| on_github(&url));
    Some(json!({ "branch": branch, "github": github }))
}

/// `https://github.com/o/r.git`, `https://user:token@github.com/o/r`, `git@github.com:o/r.git`,
/// `ssh://git@github.com:22/o/r`. (An SSH host alias of `~/.ssh/config` is not resolved.)
fn on_github(url: &str) -> bool {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split('/').next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or(authority);
    let host = host.split(':').next().unwrap_or(host);
    host.eq_ignore_ascii_case("github.com")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repository_and_github() {
        let dir = std::env::temp_dir().join(format!("botgma-git-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Not a repository (unless the temporary folder itself is in one).
        if git(&std::env::temp_dir(), &["rev-parse", "--show-toplevel"]).is_none() {
            assert_eq!(info(&dir), None);
        }
        git(&dir, &["init", "-q", "-b", "main"]).unwrap();
        assert_eq!(info(&dir), Some(json!({"branch": "main", "github": false})));
        git(&dir, &["remote", "add", "origin", "git@github.com:someone/app.git"]).unwrap();
        assert_eq!(info(&dir), Some(json!({"branch": "main", "github": true})));
        let _ = std::fs::remove_dir_all(dir);

        for (url, github) in [
            ("https://github.com/someone/app.git", true),
            ("ssh://git@github.com/someone/app", true),
            ("ssh://git@github.com:22/someone/app.git", true),
            ("https://someone:token@github.com/someone/app.git", true),
            ("git@GitHub.com:someone/app.git", true),
            ("https://gitlab.com/someone/app.git", false),
            ("https://github.com.evil.example/app.git", false),
            ("/Users/someone/repos/app.git", false),
        ] {
            assert_eq!(on_github(url), github, "{url}");
        }
    }
}
