//! Botgma's project tasks, run with `cargo xtask <command>` (alias in `.cargo/config.toml`):
//!
//! ```text
//! cargo xtask version [show]                                  the version
//! cargo xtask version bump <major|minor|patch|auto|X.Y.Z>     new version + its CHANGELOG section
//! cargo xtask version check                                   versions agree
//! cargo xtask version notes [X.Y.Z]                           a version's CHANGELOG section
//! cargo xtask cask <dir> <version> <download url>             Homebrew cask (Casks/botgma.rb)
//! cargo xtask manifest <dir> <version> <download url> [notes] updater manifest (latest.json)
//! ```
//!
//! Versioning rules: docs/versioning.md. The viewer page check is a test of this crate
//! (`cargo test --workspace`).

mod release;
mod version;
#[cfg(test)]
mod viewer_check;

use std::path::PathBuf;
use std::process::ExitCode;

/// The repository root (this crate is `crates/xtask`).
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

const USAGE: &str = "usage: cargo xtask version [show | bump <major|minor|patch|auto|X.Y.Z> | check | notes [X.Y.Z]]
       cargo xtask cask <dir> <version> <download url>
       cargo xtask manifest <dir> <version> <download url> [notes file]";

fn run(args: &[String]) -> Result<String, String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let repo = version::Repo::at(root());
    match args.as_slice() {
        ["version"] | ["version", "show"] => repo.version(),
        ["version", "bump", level] => repo.bump(level, &release::today()),
        ["version", "check"] => repo.check(),
        ["version", "notes"] => repo.notes(&repo.version()?),
        ["version", "notes", v] => repo.notes(v),
        ["cask", dir, v, url] => release::cask(&PathBuf::from(dir), v, url),
        ["manifest", dir, v, url] => release::manifest(&PathBuf::from(dir), v, url, None),
        ["manifest", dir, v, url, notes] => release::manifest(&PathBuf::from(dir), v, url, Some(&PathBuf::from(notes))),
        _ => Err(USAGE.into()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(out) => {
            println!("{out}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("xtask: {e}");
            ExitCode::FAILURE
        }
    }
}
