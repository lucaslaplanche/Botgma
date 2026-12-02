//! A maquette's brief documents: Markdown files in `<maquette>/brief/` (`brief.md`, `plan.md`,
//! and any other the user or the agent adds). The user says what the app is for in `brief.md`
//! (in their editor, or by asking the agent to write it); the agent reads them before designing,
//! keeps the plan there, and fills the Moodboard's structured brief from them.

use crate::store::Store;
use serde::Serialize;
use std::path::PathBuf;

/// The folder of the documents, in the maquette's folder.
pub const DIR: &str = "brief";

/// What a new maquette starts with: the user says what to build (`brief.md`), the agent plans
/// the design, then the build, and tracks both in one inventory (`plan.md`).
const TEMPLATES: &[(&str, &str)] = &[
    (
        "brief.md",
        "# Brief\n\n\
         What this app is for, in your own words. Your agent reads this file before it designs\n\
         anything and checks every screen against it. Short answers are fine; leave a section\n\
         empty when you do not know yet.\n\n\
         ## Problem and goal\n\n\
         The problem it solves, for whom, and how you will know it works.\n\n\
         ## Users\n\n\
         Who uses it, where and when (on the go, at a desk), what they use today.\n\n\
         ## Key flows\n\n\
         The journeys that matter, most important first: \"As a …, I want to … so that …\".\n\n\
         ## Scope\n\n\
         - First version:\n\
         - Later:\n\
         - Not planned:\n\n\
         ## Content and data\n\n\
         The things the app handles (an order, a friend, an expense…), their fields, real example\n\
         values, and what an empty list or an error looks like.\n\n\
         ## Rules\n\n\
         What the screens must enforce or show: statuses, permissions, limits, calculations.\n\n\
         ## Platforms\n\n\
         Devices (mobile, tablet, desktop), web or native, languages, offline use.\n\n\
         ## Constraints\n\n\
         Brand, accessibility, the tech stack of the build, what must not change.\n\n\
         ## Look and feel\n\n\
         References, mood, keywords, what to avoid.\n",
    ),
    (
        "plan.md",
        "# Plan\n\n\
         The agent's plan for this maquette: first the design, then the build. The agent keeps\n\
         it up to date; edit it to change the priorities or to answer a question.\n\n\
         Status: todo · doing · review (waiting for you) · done.\n\n\
         ## 1. Design\n\n\
         ### Direction\n\n\
         Keywords, colors and fonts taken from the brief (the Moodboard shows them).\n\n\
         ### Components\n\n\
         | Component | Variants and states | Design | Build |\n\
         | --- | --- | --- | --- |\n\n\
         ### Screens\n\n\
         One row per screen, in the order of the flows; the same name on every device.\n\n\
         | Flow | Screen | Devices | Design | Build |\n\
         | --- | --- | --- | --- | --- |\n\n\
         ### Review\n\n\
         What you check in the app before the build (pin annotations on what to change).\n\n\
         ## 2. Build\n\n\
         ### Stack\n\n\
         Framework, styling (the tokens exported from the maquette), data, hosting.\n\n\
         ### Steps\n\n\
         Each step works on its own: tokens, then components, then the screens flow by flow,\n\
         then data, tests and release. The Build columns above track the details.\n\n\
         1. Tokens\n\
         2. Components\n\
         3. Screens\n\
         4. Data\n\
         5. Tests and release\n\n\
         ## Questions\n\n\
         One item per open question for you (the app's Plan panel lists them); once\n\
         answered, it moves to Decisions.\n\n\
         ## Decisions\n\n\
         What was decided, when and why.\n",
    ),
];

/// One document.
#[derive(Clone, Debug, PartialEq)]
pub struct Doc {
    /// File name, e.g. `plan.md`.
    pub name: String,
    pub text: String,
}

fn dir(store: &Store, project: &str) -> PathBuf {
    store.project_dir(project).join(DIR)
}

/// A path in `brief/`: folders and a file separated by `/`, each part a plain name (no `..`,
/// no hidden file, no `\`).
fn relative_path(name: &str) -> Option<String> {
    let parts: Vec<&str> = name.trim().trim_matches('/').split('/').map(str::trim).collect();
    let ok = parts.iter().all(|p| !p.is_empty() && !p.starts_with('.') && !p.contains(['\\', '\0']));
    ok.then(|| parts.join("/"))
}

/// A document name: a path in `brief/` ending with `.md` (added when missing), e.g. `plan.md`
/// or `research/interviews.md`.
pub fn file_name(name: &str) -> Result<String, String> {
    let bad = || format!("\"{}\" is not a document name: a file name like plan.md, or research/notes.md in a folder", name.trim());
    if name.trim().ends_with('/') {
        return Err(bad());
    }
    let path = relative_path(name).ok_or_else(bad)?;
    let path = if path.to_lowercase().ends_with(".md") { path } else { format!("{path}.md") };
    let file = path.rsplit('/').next().unwrap_or(&path);
    if file.len() <= 3 {
        return Err(bad());
    }
    Ok(path)
}

/// A folder name: a path in `brief/`, e.g. `research` or `research/2026`.
pub fn folder_name(name: &str) -> Result<String, String> {
    relative_path(name).ok_or_else(|| format!("\"{}\" is not a folder name: a name like research", name.trim()))
}

/// Last change of `brief.md` and `plan.md` (0 when neither exists): the app refreshes its Plan
/// panel when the agent, or the user in their editor, changes them.
pub fn stamp(store: &Store, project: &str) -> u128 {
    let dir = dir(store, project);
    ["brief.md", "plan.md"].iter().map(|n| crate::store::mtime(&dir.join(n))).max().unwrap_or(0)
}

/// Writes the templates of a new maquette (existing files are kept).
pub fn seed(store: &Store, project: &str) -> Result<(), String> {
    let dir = dir(store, project);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for (name, text) in TEMPLATES {
        let path = dir.join(name);
        if !path.exists() {
            crate::store::write_atomic(&path, text.as_bytes())?;
        }
    }
    Ok(())
}

/// Every file and folder under `dir`, with its path relative to `root` (`/` separated).
fn walk(root: &std::path::Path, dir: &std::path::Path, files: &mut Vec<(String, PathBuf)>, folders: &mut Vec<String>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        // Links are skipped: one to a big folder (or to brief/ itself) would be walked on every
        // refresh of the app.
        if e.file_type().map_or(true, |t| t.is_symlink()) {
            continue;
        }
        let path = e.path();
        let Some(rel) = path.strip_prefix(root).ok().and_then(|r| r.to_str()).map(|r| r.replace('\\', "/")) else {
            continue;
        };
        if path.is_dir() {
            if folder_name(&rel).is_ok_and(|n| n == rel) {
                folders.push(rel);
                walk(root, &path, files, folders);
            }
        } else if file_name(&rel).is_ok_and(|n| n == rel) {
            files.push((rel, path));
        }
    }
}

/// The documents: `brief.md` and `plan.md` first, then the others by path.
pub fn list(store: &Store, project: &str) -> Vec<Doc> {
    let root = dir(store, project);
    let (mut files, mut folders) = (vec![], vec![]);
    walk(&root, &root, &mut files, &mut folders);
    let rank = |n: &str| TEMPLATES.iter().position(|(t, _)| *t == n).unwrap_or(TEMPLATES.len());
    let mut docs: Vec<Doc> = files
        .into_iter()
        .filter_map(|(name, path)| Some(Doc { name, text: std::fs::read_to_string(path).ok()? }))
        .collect();
    docs.sort_by(|a, b| rank(&a.name).cmp(&rank(&b.name)).then_with(|| a.name.cmp(&b.name)));
    docs
}

/// The folders of `brief/` (empty ones too), by path.
pub fn folders(store: &Store, project: &str) -> Vec<String> {
    let root = dir(store, project);
    let (mut files, mut folders) = (vec![], vec![]);
    walk(&root, &root, &mut files, &mut folders);
    folders.sort();
    folders
}

/// Folders of a project never read for its Markdown files: dependencies, builds, version control.
const SKIPPED: &[&str] = &["node_modules", "target", "dist", "build", "vendor", "Pods", "DerivedData", "venv", "__pycache__", crate::store::MAQUETTE_DIR];

/// The project's own Markdown files (README.md, docs/…), for the agent to read: Botgma never
/// changes them. At most 300 files of 1 MB each, outside hidden folders
/// (`.git`…), dependencies and builds.
pub fn project_files(store: &Store, project: &str) -> Vec<Doc> {
    fn walk(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<Doc>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            if out.len() >= 300 {
                return;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(kind) = e.file_type() else { continue };
            if name.starts_with('.') || kind.is_symlink() {
                continue;
            }
            let path = e.path();
            if kind.is_dir() {
                if !SKIPPED.contains(&name.as_str()) {
                    walk(root, &path, out);
                }
            } else if name.to_lowercase().ends_with(".md")
                && e.metadata().is_ok_and(|m| m.len() <= 1_000_000)
                && let (Ok(rel), Ok(text)) = (path.strip_prefix(root), std::fs::read_to_string(&path))
            {
                out.push(Doc { name: rel.to_string_lossy().replace('\\', "/"), text });
            }
        }
    }
    let mut out = vec![];
    if let Some(root) = store.project_folder(project) {
        walk(&root, &root, &mut out);
    }
    out
}

/// Writes (or creates) a document, and its folders; returns its path. The first document
/// written to a maquette that has none comes with the templates.
pub fn write(store: &Store, project: &str, name: &str, text: &str) -> Result<String, String> {
    if !store.exists(project) {
        return Err(format!("no maquette \"{project}\""));
    }
    let name = existing_case(store, project, &file_name(name)?);
    let dir = dir(store, project);
    if !dir.exists() {
        seed(store, project)?;
    }
    let path = dir.join(&name);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    crate::store::write_atomic(&path, text.as_bytes())?;
    Ok(name)
}

/// The path with its folders spelled as on disk: `Research/x.md` is `research/x.md` when
/// `research` exists (APFS ignores case: two spellings would be one folder there, two on Linux).
fn existing_case(store: &Store, project: &str, path: &str) -> String {
    let folders = folders(store, project);
    let mut out = String::new();
    let parts: Vec<&str> = path.split('/').collect();
    for (i, part) in parts.iter().enumerate() {
        let candidate = if out.is_empty() { part.to_string() } else { format!("{out}/{part}") };
        out = if i + 1 < parts.len() {
            folders.iter().find(|f| f.eq_ignore_ascii_case(&candidate)).cloned().unwrap_or(candidate)
        } else {
            candidate
        };
    }
    out
}

/// Creates a folder in `brief/` (an existing one is kept); returns its path.
pub fn create_folder(store: &Store, project: &str, name: &str) -> Result<String, String> {
    if !store.exists(project) {
        return Err(format!("no maquette \"{project}\""));
    }
    let name = folder_name(name)?;
    let dir = dir(store, project);
    if !dir.exists() {
        seed(store, project)?;
    }
    if let Some(f) = folders(store, project).into_iter().find(|f| f.eq_ignore_ascii_case(&name)) {
        return Ok(f);
    }
    std::fs::create_dir_all(dir.join(&name)).map_err(|e| e.to_string())?;
    Ok(name)
}

/// The path of an existing document, e.g. to open it in the user's editor.
pub fn file(store: &Store, project: &str, name: &str) -> Result<PathBuf, String> {
    let name = file_name(name)?;
    let path = dir(store, project).join(&name);
    if !path.is_file() {
        return Err(format!("no document brief/{name} in \"{project}\""));
    }
    Ok(path)
}

/// How many rows of a column are at each status.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Progress {
    pub todo: u32,
    pub doing: u32,
    pub review: u32,
    pub done: u32,
}

impl Progress {
    /// Counts a cell's status (see `status`); returns it.
    fn count(&mut self, cell: &str) -> Option<&'static str> {
        let status = status(cell)?;
        *match status {
            "todo" => &mut self.todo,
            "doing" => &mut self.doing,
            "review" => &mut self.review,
            _ => &mut self.done,
        } += 1;
        Some(status)
    }
}

/// A cell starts with its status, a note may follow: "done", "done (web only)". A cell that
/// does not (—, "removed"…) is not a row to track.
fn status(cell: &str) -> Option<&'static str> {
    let lower = cell.trim().to_lowercase();
    let word = lower.split(|c: char| !c.is_alphanumeric()).next()?;
    ["todo", "doing", "review", "done"].into_iter().find(|s| *s == word)
}

/// A row of the plan not done yet in one of its status columns: its name, the column (`design`
/// or `build`) and its status (`doing`, `review` or `todo`).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Left {
    pub name: String,
    pub part: &'static str,
    pub status: &'static str,
}

/// A document of the plan panel: its name and when it last changed (ms since the epoch).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DocFile {
    pub name: String,
    pub modified: u128,
}

/// Where the plan is, for the app: `brief.md` still the template or empty (nothing said yet), the
/// statuses of the Design and Build columns of `plan.md`, its open questions, and the two files.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PlanStatus {
    pub template: bool,
    pub design: Progress,
    pub build: Progress,
    pub questions: Vec<String>,
    /// The rows not done yet: in progress first, then to review, then to do, in the plan's order.
    pub left: Vec<Left>,
    pub files: Vec<DocFile>,
}

/// Headers of the plan's status columns, in English or in French (`plan.md` follows the user's
/// language).
const DESIGN: &[&str] = &["design", "conception"];
const BUILD: &[&str] = &["build", "réalisation", "realisation"];
/// Headers of the column that names a row (else the first column names it).
const NAME: &[&str] = &["screen", "écran", "ecran", "component", "composant"];

/// The cells of a Markdown table row, or None for a line that is not one.
fn cells(line: &str) -> Option<Vec<&str>> {
    let line = line.trim();
    let inner = line.strip_prefix('|')?.strip_suffix('|')?;
    Some(inner.split('|').map(str::trim).collect())
}

/// Counts the statuses of every table of `plan` with a Design or Build column, lists the rows
/// not done yet (see `PlanStatus::left`) and the items under its `## Questions` heading (a
/// continuation line joins its item).
pub fn plan_status_of(plan: &str) -> (Progress, Progress, Vec<Left>, Vec<String>) {
    let (mut design, mut build, mut left, mut questions) = (Progress::default(), Progress::default(), vec![], vec![]);
    let mut columns: Option<(usize, Option<usize>, Option<usize>)> = None;
    let mut in_questions = false;
    for line in plan.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            in_questions = heading.trim().eq_ignore_ascii_case("questions");
            columns = None;
            continue;
        }
        match cells(line) {
            Some(row) if columns.is_none() => {
                let find = |names: &[&str]| row.iter().position(|c| names.contains(&c.to_lowercase().as_str()));
                columns = Some((find(NAME).unwrap_or(0), find(DESIGN), find(BUILD)));
            }
            Some(row) if row.iter().all(|c| c.chars().all(|ch| matches!(ch, '-' | ':' | ' '))) => {}
            Some(row) => {
                let (n, d, b) = columns.unwrap_or_default();
                // The name without its description: "Top bar (search button)" → "Top bar".
                let name = row.get(n).map_or("", |c| c.split(" (").next().unwrap_or(c)).trim();
                for (part, column, progress) in [("design", d, &mut design), ("build", b, &mut build)] {
                    let status = column.and_then(|i| row.get(i)).and_then(|cell| progress.count(cell));
                    if let Some(status) = status.filter(|s| *s != "done") {
                        left.push(Left { name: name.to_string(), part, status });
                    }
                }
            }
            None => columns = None,
        }
        if in_questions {
            let item = line.trim_start();
            if let Some(text) = item.strip_prefix("- ").or_else(|| item.strip_prefix("* ")) {
                questions.push(text.trim().to_string());
            } else if line.starts_with("  ") && !item.is_empty() && let Some(last) = questions.last_mut() {
                last.push(' ');
                last.push_str(item);
            }
        }
    }
    // Stable: each status keeps the plan's order.
    left.sort_by_key(|l| ["doing", "review", "todo"].iter().position(|s| *s == l.status));
    (design, build, left, questions)
}

/// The plan panel of a maquette (see `PlanStatus`).
pub fn plan_status(store: &Store, project: &str) -> Result<PlanStatus, String> {
    if !store.exists(project) {
        return Err(format!("no maquette \"{project}\""));
    }
    let dir = dir(store, project);
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
    let brief = read("brief.md");
    let template = TEMPLATES.iter().find(|(n, _)| *n == "brief.md").map(|(_, t)| *t);
    let (design, build, left, questions) = plan_status_of(&read("plan.md").unwrap_or_default());
    let files = ["brief.md", "plan.md"]
        .iter()
        .filter(|n| dir.join(n).is_file())
        .map(|n| DocFile { name: n.to_string(), modified: crate::store::mtime(&dir.join(n)) / 1_000_000 })
        .collect();
    Ok(PlanStatus {
        // A maquette without brief.md (older than the documents) is not a new project.
        template: brief.is_some_and(|b| {
            let b = b.replace("\r\n", "\n");
            b.trim().is_empty() || Some(b.trim()) == template.map(str::trim)
        }),
        design,
        build,
        questions,
        left,
        files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documents_of_a_maquette() {
        let dir = std::env::temp_dir().join(format!("botgma-brief-docs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let p = store.create("Demo").unwrap();

        // A new maquette has the templates, brief first.
        let docs = list(&store, &p.id);
        assert_eq!(docs.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["brief.md", "plan.md"]);
        assert!(docs[0].text.starts_with("# Brief"));

        assert_eq!(write(&store, &p.id, "research", "# Research\n").unwrap(), "research.md");
        assert_eq!(write(&store, &p.id, "plan.md", "# Plan\n\n- Sign in\n").unwrap(), "plan.md");
        let docs = list(&store, &p.id);
        assert_eq!(docs.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["brief.md", "plan.md", "research.md"]);
        assert_eq!(docs[1].text, "# Plan\n\n- Sign in\n");

        // Never outside the folder, never a hidden file, only a maquette that exists.
        for bad in ["../x", "a\\b.md", ".md", ".env.md", "", "  "] {
            assert!(write(&store, &p.id, bad, "x").is_err(), "{bad:?}");
        }
        assert!(write(&store, "nope", "a.md", "x").is_err());
        // A maquette without documents gets the templates with its first one.
        std::fs::remove_dir_all(store.project_dir(&p.id).join(DIR)).unwrap();
        write(&store, &p.id, "brief.md", "# Brief\n\nSplit expenses.\n").unwrap();
        let docs = list(&store, &p.id);
        assert_eq!(docs.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["brief.md", "plan.md"]);
        assert!(docs[0].text.contains("Split expenses") && docs[1].text.starts_with("# Plan"));
        // Seeding again keeps what was written.
        seed(&store, &p.id).unwrap();
        assert!(list(&store, &p.id)[0].text.contains("Split expenses"));

        // Folders: documents at a path, empty folders listed, never outside brief/.
        assert_eq!(write(&store, &p.id, "research/interviews", "# Interviews\n").unwrap(), "research/interviews.md");
        assert_eq!(create_folder(&store, &p.id, "copy").unwrap(), "copy");
        assert_eq!(create_folder(&store, &p.id, "Copy/").unwrap(), "copy");
        assert_eq!(create_folder(&store, &p.id, "research/2026").unwrap(), "research/2026");
        assert_eq!(folders(&store, &p.id), ["copy", "research", "research/2026"]);
        let docs = list(&store, &p.id);
        assert_eq!(docs.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["brief.md", "plan.md", "research/interviews.md"]);
        write(&store, &p.id, "research/2026/notes.md", "# Notes\n").unwrap();
        assert!(list(&store, &p.id).iter().any(|d| d.name == "research/2026/notes.md"));
        for bad in ["research/../x", "research/.hidden", "a//b.md", "research/.md", "../copy"] {
            assert!(file_name(bad).is_err(), "{bad:?}");
        }
        assert!(write(&store, &p.id, "research/../x", "x").is_err());
        assert!(create_folder(&store, &p.id, "../out").is_err());
        assert!(create_folder(&store, &p.id, ".git").is_err());
        assert!(create_folder(&store, "nope", "a").is_err());
        // The project's own Markdown files, read only, without its maquette, builds or hidden folders.
        let root = store.project_folder(&p.id).unwrap();
        std::fs::write(root.join("README.md"), "# Demo\n").unwrap();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(root.join("docs").join("api.md"), "# API\n").unwrap();
        for skipped in ["node_modules/pkg", ".git", "target"] {
            std::fs::create_dir_all(root.join(skipped)).unwrap();
            std::fs::write(root.join(skipped).join("x.md"), "x").unwrap();
        }
        let names: Vec<String> = project_files(&store, &p.id).into_iter().map(|d| d.name).collect();
        assert_eq!(names, ["README.md", "docs/api.md"]);
        // A folder keeps its case; a name ending with "/" is not a document.
        assert_eq!(write(&store, &p.id, "Research/plans.md", "# Plans\n").unwrap(), "research/plans.md");
        assert!(file_name("research/").is_err());
        // Links are not followed.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&dir, store.project_dir(&p.id).join(DIR).join("loop")).unwrap();
            assert!(!folders(&store, &p.id).iter().any(|f| f.starts_with("loop")));
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn plan_progress_and_questions() {
        // A plan in French, as Kwitzy's: Conception and Réalisation columns, a removed row.
        let plan = "# Plan\n\n### Composants\n\n| Composant | Variantes | Conception | Réalisation |\n| --- | --- | --- | --- |\n\
                    | Logo | — | done | done |\n| Button | M, S | review | doing (web only) |\n| Sidebar | retirée | — | retirée |\n\
                    | Card | — | done | mobile done |\n| Tabs | — | not done | done |\n\n\
                    ### Screens\n\n| Flow | Screen | Devices | Design | Build |\n| --- | --- | --- | --- | --- |\n| Sign in | Home | Mobile | todo | todo |\n\n\
                    ## Questions\n\n- Apple and Google side by side?\n- Dark mode in the first\n  version?\n\n## Décisions\n\n- 2026-12-01: done\n";
        let (design, build, left, questions) = plan_status_of(plan);
        // The status starts the cell, a note may follow ("doing (web only)"); "mobile done" or
        // "not done" do not start with one.
        assert_eq!(design, Progress { todo: 1, doing: 0, review: 1, done: 2 });
        assert_eq!(build, Progress { todo: 1, doing: 1, review: 0, done: 2 });
        assert_eq!(questions, ["Apple and Google side by side?", "Dark mode in the first version?"]);
        // What is left: in progress, then to review, then to do; a row once per column.
        let row = |name: &str, part, status| Left { name: name.to_string(), part, status };
        assert_eq!(
            left,
            [row("Button", "build", "doing"), row("Button", "design", "review"), row("Home", "design", "todo"), row("Home", "build", "todo")]
        );
        // The Screen column names a row, without its description in parentheses.
        let screens = "| Parcours | Écran | Conception |\n| --- | --- | --- |\n| Plan | Moodboard · plan (bouton Plan, P) | review |\n";
        assert_eq!(plan_status_of(screens).2, [row("Moodboard · plan", "design", "review")]);
        // No question: a sentence, not an item.
        assert!(plan_status_of("## Questions\n\nAucune pour l'instant.\n").3.is_empty());

        let dir = std::env::temp_dir().join(format!("botgma-plan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let p = store.create("Demo").unwrap();
        // A new maquette: the templates, nothing said yet, nothing tracked.
        let status = plan_status(&store, &p.id).unwrap();
        assert!(status.template);
        assert_eq!((status.design.clone(), status.files.len()), (Progress::default(), 2));
        write(&store, &p.id, "brief.md", "# Brief\n\nSplit expenses.\n").unwrap();
        write(&store, &p.id, "plan.md", plan).unwrap();
        let status = plan_status(&store, &p.id).unwrap();
        assert!(!status.template);
        assert_eq!(status.design.done, 2);
        // Emptied, or the template saved with Windows line endings: still nothing said.
        write(&store, &p.id, "brief.md", "\n").unwrap();
        assert!(plan_status(&store, &p.id).unwrap().template);
        let template = TEMPLATES[0].1.replace('\n', "\r\n");
        write(&store, &p.id, "brief.md", &template).unwrap();
        assert!(plan_status(&store, &p.id).unwrap().template);
        // An older maquette without brief.md is not a new project.
        std::fs::remove_file(store.project_dir(&p.id).join(DIR).join("brief.md")).unwrap();
        assert!(!plan_status(&store, &p.id).unwrap().template);
        // Milliseconds since the epoch, as the page's dates.
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
        assert!(status.files.iter().all(|f| f.modified <= now && now - f.modified < 60_000), "{:?}", status.files);
        assert!(plan_status(&store, "nope").is_err());
        // A document's path: only an existing one in brief/.
        assert!(file(&store, &p.id, "plan.md").unwrap().ends_with("brief/plan.md"));
        assert!(file(&store, &p.id, "missing.md").is_err());
        assert!(file(&store, &p.id, "../maquette.json").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
