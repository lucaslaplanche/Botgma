//! A maquette's project document, `<maquette>/project.md`: what the project is for, how it is made
//! (platforms, code, what must keep working) and the choices made along the way. The user writes
//! it with their agent (or in their editor); the agent reads it before it designs, codes, improves
//! or fixes anything, and keeps its decisions and questions current. Other documents go in
//! `<maquette>/docs/` (folders allowed).
//!
//! An older maquette kept `brief/brief.md` and `brief/plan.md` instead: on first use, Botgma
//! merges them, word for word, into `project.md` (marked for the agent to reorganize), and moves
//! the other documents of `brief/` to `docs/`. What cannot be merged or moved stays in `brief/`
//! (`leftovers`): nothing is lost.

use crate::store::Store;
use std::path::{Path, PathBuf};

/// The project document, in the maquette's folder.
pub const FILE: &str = "project.md";
/// The folder of the other documents, in the maquette's folder.
pub const DIR: &str = "docs";
/// Where an older maquette kept its documents (`brief.md`, `plan.md`, others).
const OLDER_DIR: &str = "brief";

/// What a new maquette starts with.
pub const TEMPLATE: &str = "# Project\n\n\
    What this project is, how it is made, and the choices made along the way. Your agent reads\n\
    this file before it designs, codes, improves or fixes anything, and keeps it up to date:\n\
    the decisions, the answered questions, the code it finds or changes. Edit it whenever you\n\
    like; short answers are fine, and a section can stay empty until you know.\n\n\
    ## Goal\n\n\
    The problem it solves, for whom, and how you will know it works.\n\n\
    ## Users and key flows\n\n\
    Who uses it, where and when (on the go, at a desk), what they use today. The journeys that\n\
    matter, most important first (\"As a …, I want to … so that …\"), with their screens: empty,\n\
    error and confirmation states included.\n\n\
    ## Scope\n\n\
    - Now:\n\
    - Later:\n\
    - Not planned:\n\n\
    ## Content and rules\n\n\
    The things it handles (an order, a friend, an expense…), their fields and real example\n\
    values; what the screens enforce or show: statuses, permissions, limits, calculations.\n\n\
    ## Platforms\n\n\
    Devices (mobile, tablet, desktop), web or native, languages, offline use, accessibility.\n\n\
    ## Look and feel\n\n\
    Brand, references, mood, keywords, what to avoid. The Inspiration page shows the inspiration\n\
    images; another look to compare is an alternative of the mockup.\n\n\
    ## Code\n\n\
    How it is built and where: the folders and files that draw the screens and components (each\n\
    layer's `source` names its file), framework, styling (the tokens exported from the mockup),\n\
    data, hosting; how to run, test and release it.\n\n\
    ## Constraints\n\n\
    What must not change and what must keep working: older data and files, public APIs, versions\n\
    already installed; deadlines, budget, legal.\n\n\
    ## Decisions\n\n\
    Newest first, one per choice: the date, what was decided and why, the options left aside, and\n\
    where it was settled (a note, an alternative of the mockup, the chat).\n\n\
    ## Open questions\n\n\
    One `- ` item per question for you; once answered, it moves to Decisions.\n";

/// The templates of older Botgmas, newest first, each as its changes to the next one: such a
/// project.md says nothing yet either. Botgma 0.18 showed the inspiration images in the Library,
/// 0.17 offered graphic directions there; 0.16 and earlier named the Moodboard.
const OLDER_TEMPLATES: [&[(&str, &str)]; 3] = [
    &[(
        "The Inspiration page shows the inspiration\nimages; another look to compare is an alternative of the mockup.",
        "The Library shows the inspiration images;\nanother look to compare is an alternative of the mockup.",
    )],
    &[
        (
            "The Library shows the inspiration images;\nanother look to compare is an alternative of the mockup.",
            "The Library shows the graphic directions\nto choose from and the inspiration images.",
        ),
        ("an alternative of the mockup, the chat)", "an alternative of the mockup, a direction ticked, the chat)"),
    ],
    &[
        (
            "The Library shows the graphic directions\nto choose from and the inspiration images.",
            "The Moodboard shows the direction chosen.",
        ),
        ("a direction ticked, the chat", "the Moodboard, the chat"),
    ],
];

/// The first line under the title of a `project.md` merged from older documents: the agent
/// reorganizes it into the template's sections, then removes the line.
pub const MERGED: &str = "<!-- Botgma merged the older brief.md and plan.md below, word for word: reorganize them into the sections of a new project.md, keeping every decision, question and word of the user, then delete this line. -->";

/// The templates of an older maquette's documents: left untouched, they hold nothing to merge.
const OLDER_BRIEF: &str = "# Brief\n\n\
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
         References, mood, keywords, what to avoid.\n";

const OLDER_PLAN: &str = "# Plan\n\n\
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
         One item per open question for you; once answered, it moves to Decisions.\n\n\
         ## Decisions\n\n\
         What was decided, when and why.\n";

/// One document.
#[derive(Clone, Debug, PartialEq)]
pub struct Doc {
    /// Its path in the maquette's folder: `project.md`, or `docs/…`.
    pub name: String,
    pub text: String,
}

/// The same text once line endings and the surrounding blank space are set aside.
fn same(a: &str, b: &str) -> bool {
    a.replace("\r\n", "\n").trim() == b.trim()
}

/// A path of plain names separated by `/` (no `..`, no hidden file, no `\`).
fn relative_path(name: &str) -> Option<String> {
    let parts: Vec<&str> = name.trim().trim_matches('/').split('/').map(str::trim).collect();
    let ok = parts.iter().all(|p| !p.is_empty() && !p.starts_with('.') && !p.contains(['\\', '\0']));
    ok.then(|| parts.join("/"))
}

/// A document's path: `project.md` (`project` too), or a Markdown file in `docs/` (`research`,
/// `docs/research.md` and `research/interviews.md` are `docs/…`; `.md` is added when missing).
pub fn file_name(name: &str) -> Result<String, String> {
    let bad = || format!("\"{}\" is not a document name: project.md, or a file in docs/ like research.md or research/notes.md", name.trim());
    let trimmed = name.trim().trim_start_matches('/');
    if trimmed.ends_with('/') {
        return Err(bad());
    }
    let path = relative_path(trimmed).ok_or_else(bad)?;
    let path = if path.to_lowercase().ends_with(".md") { path } else { format!("{path}.md") };
    if path.eq_ignore_ascii_case(FILE) {
        return Ok(FILE.into());
    }
    // Agents that knew the older documents: their content belongs in project.md now.
    if path.eq_ignore_ascii_case("brief.md") || path.eq_ignore_ascii_case("plan.md") {
        return Err(format!("{path} is now part of project.md: write what it said there (goal, flows, code, decisions, open questions)"));
    }
    let path = match path.split_once('/') {
        Some((dir, rest)) if dir.eq_ignore_ascii_case(DIR) => rest.to_string(),
        _ => path,
    };
    let file = path.rsplit('/').next().unwrap_or(&path);
    if file.len() <= 3 {
        return Err(bad());
    }
    Ok(format!("{DIR}/{path}"))
}

/// A folder of `docs/`, as `docs/…` (`research` or `docs/research/2026`).
pub fn folder_name(name: &str) -> Result<String, String> {
    let path = relative_path(name).ok_or_else(|| format!("\"{}\" is not a folder name: a name like research", name.trim()))?;
    Ok(match path.split_once('/') {
        Some((dir, rest)) if dir.eq_ignore_ascii_case(DIR) => format!("{DIR}/{rest}"),
        _ if path.eq_ignore_ascii_case(DIR) => DIR.into(),
        _ => format!("{DIR}/{path}"),
    })
}

/// Last change of `project.md` in the maquette folder `dir` (0 when there is none): the app
/// checks its start card again when the agent, or the user in their editor, changes it.
pub(crate) fn stamp(dir: &std::path::Path) -> u128 {
    crate::store::mtime(&dir.join(FILE))
}

/// Writes the template of a new maquette's `project.md` (an existing one is kept).
pub fn seed(store: &Store, project: &str) -> Result<(), String> {
    let path = store.project_dir(project).join(FILE);
    if path.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(store.project_dir(project)).map_err(|e| e.to_string())?;
    crate::store::write_atomic(&path, TEMPLATE.as_bytes())
}

/// The documents of an older maquette (`brief/`) become `project.md` and `docs/`: brief.md and
/// plan.md merged word for word (an untouched template holds nothing), the other Markdown files
/// moved with their folders. Nothing happens once `project.md` exists. Only what was merged or
/// moved leaves `brief/`: a file that cannot be read as text, one of the same path already in
/// `docs/`, or any other file stays there (`leftovers` names them).
fn upgrade(store: &Store, project: &str) -> Result<(), String> {
    let root = store.project_dir(project);
    let older = root.join(OLDER_DIR);
    if root.join(FILE).exists() || !older.is_dir() {
        return Ok(());
    }
    // Each older document: None when missing or unreadable (it stays), else its words to merge
    // (empty for an untouched template).
    let read = |name: &str, title: &str, template: &str| -> Option<String> {
        let text = std::fs::read_to_string(older.join(name)).ok()?.replace("\r\n", "\n");
        if same(&text, template) {
            return Some(String::new());
        }
        // Its own title (`# Brief`, `# Plan`) gives way to project.md's; any other line stays.
        let body = match text.trim_start().split_once('\n') {
            Some((first, rest)) if first.trim().eq_ignore_ascii_case(title) => rest,
            None if text.trim().eq_ignore_ascii_case(title) => "",
            _ => &text,
        };
        Some(body.trim().to_string())
    };
    let merged = [("brief.md", read("brief.md", "# Brief", OLDER_BRIEF)), ("plan.md", read("plan.md", "# Plan", OLDER_PLAN))];
    let parts: Vec<&str> = merged.iter().filter_map(|(_, t)| t.as_deref()).filter(|t| !t.is_empty()).collect();
    let text = if parts.is_empty() { TEMPLATE.to_string() } else { format!("# Project\n\n{MERGED}\n\n{}\n", parts.join("\n\n")) };
    // project.md comes first, and only if no one else made it meanwhile (the app and an agent's
    // MCP server may both open the maquette): the older files leave only once their words are in.
    // (`create_new` fails when the file exists, on every file system.)
    let made = std::fs::OpenOptions::new().write(true).create_new(true).open(root.join(FILE));
    let mut file = match made {
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(()),
        Err(e) => return Err(format!("could not write {FILE}: {e}")),
        Ok(file) => file,
    };
    std::io::Write::write_all(&mut file, text.as_bytes()).map_err(|e| format!("could not write {FILE}: {e}"))?;
    file.sync_all().map_err(|e| format!("could not write {FILE}: {e}"))?;
    for (name, words) in &merged {
        if words.is_some() {
            let _ = std::fs::remove_file(older.join(name));
        }
    }
    let (mut files, mut folders) = (vec![], vec![]);
    walk(&older, &older, &mut files, &mut folders);
    for (rel, path) in files {
        let to = root.join(DIR).join(&rel);
        // A brief.md or plan.md still here could not be read: it stays with the leftovers.
        if to.exists() || merged.iter().any(|(name, _)| *name == rel) {
            continue;
        }
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        // A file that cannot move stays in brief/, where `leftovers` names it.
        let _ = std::fs::rename(&path, &to);
    }
    // Empty folders follow (deepest first); one still holding a file stays, with brief/.
    folders.sort_by_key(|f| std::cmp::Reverse(f.matches('/').count()));
    for f in &folders {
        let _ = std::fs::create_dir_all(root.join(DIR).join(f));
        let _ = std::fs::remove_dir(older.join(f));
    }
    let _ = std::fs::remove_dir(&older);
    Ok(())
}

/// The files an earlier Botgma left in `brief/` that were not merged or moved (unreadable as
/// text, of a path already in `docs/`, not Markdown, or written there by an older app still
/// running), as `brief/…`, by path.
pub fn leftovers(store: &Store, project: &str) -> Vec<String> {
    fn all(root: &Path, dir: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                all(root, &path, out);
            } else if let Ok(rel) = path.strip_prefix(root) {
                out.push(format!("{OLDER_DIR}/{}", rel.to_string_lossy().replace('\\', "/")));
            }
        }
    }
    let older = store.project_dir(project).join(OLDER_DIR);
    let mut out = vec![];
    all(&older, &older, &mut out);
    out.sort();
    out
}

/// Every Markdown file and folder under `dir`, with its path relative to `root` (`/` separated).
fn walk(root: &Path, dir: &Path, files: &mut Vec<(String, PathBuf)>, folders: &mut Vec<String>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        // Links are skipped: one to a big folder (or to docs/ itself) would be walked on every
        // refresh of the app.
        if e.file_type().map_or(true, |t| t.is_symlink()) {
            continue;
        }
        let path = e.path();
        let Some(rel) = path.strip_prefix(root).ok().and_then(|r| r.to_str()).map(|r| r.replace('\\', "/")) else {
            continue;
        };
        let plain = relative_path(&rel).is_some_and(|n| n == rel);
        if path.is_dir() {
            if plain {
                folders.push(rel);
                walk(root, &path, files, folders);
            }
        } else if plain && rel.to_lowercase().ends_with(".md") && rel.rsplit('/').next().is_some_and(|f| f.len() > 3) {
            files.push((rel, path));
        }
    }
}

/// The maquette's folder, its older documents upgraded first.
fn ready(store: &Store, project: &str) -> Result<PathBuf, String> {
    if !store.exists(project) {
        return Err(format!("no maquette \"{project}\""));
    }
    upgrade(store, project)?;
    Ok(store.project_dir(project))
}

/// The documents: `project.md` first, then those of `docs/` by path.
pub fn list(store: &Store, project: &str) -> Result<Vec<Doc>, String> {
    let root = ready(store, project)?;
    let mut docs: Vec<Doc> = std::fs::read_to_string(root.join(FILE)).ok().map(|text| Doc { name: FILE.into(), text }).into_iter().collect();
    let (mut files, mut folders) = (vec![], vec![]);
    walk(&root.join(DIR), &root.join(DIR), &mut files, &mut folders);
    files.sort();
    docs.extend(files.into_iter().filter_map(|(rel, path)| Some(Doc { name: format!("{DIR}/{rel}"), text: std::fs::read_to_string(path).ok()? })));
    Ok(docs)
}

/// The folders of `docs/` (empty ones too), as `docs/…`, by path.
pub fn folders(store: &Store, project: &str) -> Result<Vec<String>, String> {
    let dir = ready(store, project)?.join(DIR);
    let (mut files, mut folders) = (vec![], vec![]);
    walk(&dir, &dir, &mut files, &mut folders);
    let mut folders: Vec<String> = folders.into_iter().map(|f| format!("{DIR}/{f}")).collect();
    folders.sort();
    Ok(folders)
}
/// Folders of a project that are not its own work: dependencies, builds, the maquette.
pub(crate) const SKIPPED: &[&str] = &["node_modules", "target", "dist", "build", "vendor", "Pods", "DerivedData", "venv", "__pycache__", crate::store::MAQUETTE_DIR];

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

/// Writes (or creates) a document, and its folders; returns its path. A maquette without
/// `project.md` gets its template with its first document in `docs/`.
pub fn write(store: &Store, project: &str, name: &str, text: &str) -> Result<String, String> {
    let (root, name) = resolve(store, project, name)?;
    put(store, project, &root, name, text)
}

/// A document's folder and its path there (`docs/…`, its folders spelled as on disk).
fn resolve(store: &Store, project: &str, name: &str) -> Result<(PathBuf, String), String> {
    let root = ready(store, project)?;
    let name = file_name(name)?;
    let name = if name == FILE { name } else { existing_case(store, project, &name)? };
    Ok((root, name))
}

/// Writes a document [`resolve`]d; returns its path.
fn put(store: &Store, project: &str, root: &Path, name: String, text: &str) -> Result<String, String> {
    if name != FILE {
        seed(store, project)?;
    }
    let path = root.join(&name);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    crate::store::write_atomic(&path, text.as_bytes())?;
    Ok(name)
}

/// A change to part of a document ([`edit`]).
pub enum Edit<'a> {
    /// The text goes at the end.
    Append,
    /// The text becomes the body of the section with this heading (`Decisions`, `## Decisions`),
    /// added at the end when missing.
    Section(&'a str),
}

/// Changes part of a document, so that an agent never sends the whole text again; a missing
/// document starts empty (project.md from its template). Returns its path.
pub fn edit(store: &Store, project: &str, name: &str, text: &str, how: Edit) -> Result<String, String> {
    let (root, path) = resolve(store, project, name)?;
    let current = match std::fs::read_to_string(root.join(&path)) {
        Ok(current) => current.replace("\r\n", "\n"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => if path == FILE { TEMPLATE.into() } else { String::new() },
        // Unreadable (not UTF-8…): never written over.
        Err(e) => return Err(format!("{path} could not be read ({e}): nothing changed")),
    };
    let changed = match how {
        Edit::Append => [current.trim_end(), text.trim()].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join("\n\n") + "\n",
        Edit::Section(heading) => with_section(&current, heading, text)?,
    };
    put(store, project, &root, path, &changed)
}

/// `doc` with the body of section `heading` replaced by `body`: up to the next heading of its
/// level or higher (headings inside code blocks do not count); a missing section is added at
/// the end, as `## heading`. A `# title` is refused: its section is the whole document.
fn with_section(doc: &str, heading: &str, body: &str) -> Result<String, String> {
    let title = heading.trim().trim_start_matches('#').trim();
    // Agents often repeat the heading at the top of the text: it is there once.
    let body = body.trim();
    let first = body.lines().next().unwrap_or_default();
    let body = if first.starts_with('#') && first.trim_start_matches('#').trim().eq_ignore_ascii_case(title) { body[first.len()..].trim() } else { body };
    let lines: Vec<&str> = doc.lines().collect();
    let mut fenced = false;
    // (line, level, title) of each heading.
    let mut headings = vec![];
    for (i, line) in lines.iter().enumerate() {
        if ["```", "~~~"].iter().any(|fence| line.trim_start().starts_with(fence)) {
            fenced = !fenced;
        }
        let level = line.chars().take_while(|c| *c == '#').count();
        if !fenced && (1..=6).contains(&level) && line[level..].starts_with(' ') {
            // `## Decisions ##` is `## Decisions`.
            headings.push((i, level, line[level..].trim().trim_end_matches('#').trim_end()));
        }
    }
    // The shallowest heading of that name: `## Decisions` rather than a `### Decisions` above it.
    let same_name = headings.iter().enumerate().filter(|(_, (_, _, t))| t.eq_ignore_ascii_case(title));
    let Some(at) = same_name.min_by_key(|(_, (_, level, _))| *level).map(|(at, _)| at) else {
        let before = if doc.trim().is_empty() { String::new() } else { format!("{}\n\n", doc.trim_end()) };
        return Ok(format!("{before}## {title}\n\n{body}\n"));
    };
    let (start, level, _) = headings[at];
    if level == 1 {
        return Err(format!("'{title}' is the document's title: give a `##` section (e.g. Decisions), or write the whole text without `section`"));
    }
    let end = headings[at + 1..].iter().find(|(_, l, _)| *l <= level).map_or(lines.len(), |(i, ..)| *i);
    let mut out: Vec<String> = lines[..=start].iter().map(|l| l.to_string()).collect();
    if !body.is_empty() {
        out.push(String::new());
        out.push(body.to_string());
    }
    if end < lines.len() {
        out.push(String::new());
        out.extend(lines[end..].iter().map(|l| l.to_string()));
    }
    Ok(out.join("\n") + "\n")
}

/// The path with its folders spelled as on disk: `docs/Research/x.md` is `docs/research/x.md`
/// when `research` exists (APFS ignores case: two spellings would be one folder there, two on
/// Linux).
fn existing_case(store: &Store, project: &str, path: &str) -> Result<String, String> {
    let folders = folders(store, project)?;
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
    Ok(out)
}

/// Creates a folder in `docs/` (an existing one is kept); returns its path (`docs/…`).
pub fn create_folder(store: &Store, project: &str, name: &str) -> Result<String, String> {
    let root = ready(store, project)?;
    let name = folder_name(name)?;
    if let Some(f) = folders(store, project)?.into_iter().find(|f| f.eq_ignore_ascii_case(&name)) {
        return Ok(f);
    }
    std::fs::create_dir_all(root.join(&name)).map_err(|e| e.to_string())?;
    Ok(name)
}

/// The path of an existing document, e.g. to open it in the user's editor.
pub fn file(store: &Store, project: &str, name: &str) -> Result<PathBuf, String> {
    let path = ready(store, project)?.join(file_name(name)?);
    if !path.is_file() {
        return Err(format!("no document {} in \"{project}\"", file_name(name)?));
    }
    Ok(path)
}

/// Whether `project.md` says nothing yet (still the template, or empty): the app's start card
/// asks the user to tell their agent what the project is for. False for an older maquette that
/// had no documents.
pub fn untouched(store: &Store, project: &str) -> Result<bool, String> {
    let root = ready(store, project)?;
    let mut templates = vec![TEMPLATE.to_string()];
    for changes in OLDER_TEMPLATES {
        let last = templates.last().cloned().unwrap_or_default();
        templates.push(changes.iter().fold(last, |t, (now, then)| t.replace(now, then)));
    }
    Ok(std::fs::read_to_string(root.join(FILE)).is_ok_and(|text| same(&text, "") || templates.iter().any(|t| same(&text, t))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(name: &str) -> (PathBuf, Store) {
        let dir = std::env::temp_dir().join(format!("botgma-project-docs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        (dir, store)
    }
    fn names(docs: &[Doc]) -> Vec<&str> {
        docs.iter().map(|d| d.name.as_str()).collect()
    }

    #[test]
    fn the_template_of_an_older_botgma_says_nothing_yet() {
        let (dir, store) = store("older-template");
        let p = store.create("Demo").unwrap();
        assert!(untouched(&store, &p.id).unwrap());
        // project.md as Botgma 0.18, 0.17, then 0.16, wrote it for a new maquette.
        let v18 = TEMPLATE.replace(
            "The Inspiration page shows the inspiration\nimages; another look",
            "The Library shows the inspiration images;\nanother look",
        );
        let v17 = v18
            .replace("The Library shows the inspiration images;\nanother look to compare is an alternative of the mockup.", "The Library shows the graphic directions\nto choose from and the inspiration images.")
            .replace("an alternative of the mockup, the chat)", "an alternative of the mockup, a direction ticked, the chat)");
        let older = v17
            .replace("The Library shows the graphic directions\nto choose from and the inspiration images.", "The Moodboard shows the direction chosen.")
            .replace("a direction ticked, the chat", "the Moodboard, the chat");
        assert!(older != v17 && v17 != v18 && v18 != TEMPLATE);
        for version in [&v18, &v17] {
            std::fs::write(store.project_dir(&p.id).join(FILE), version).unwrap();
            assert!(untouched(&store, &p.id).unwrap());
        }
        std::fs::write(store.project_dir(&p.id).join(FILE), older.replace('\n', "\r\n")).unwrap();
        assert!(untouched(&store, &p.id).unwrap());
        std::fs::write(store.project_dir(&p.id).join(FILE), older + "\nSplit bills.\n").unwrap();
        assert!(!untouched(&store, &p.id).unwrap());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_section_or_the_end_of_a_document_changes_alone() {
        let (dir, store) = store("edit");
        let p = store.create("Demo").unwrap();
        let read = |name: &str| std::fs::read_to_string(store.project_dir(&p.id).join(name)).unwrap();
        // A section's body is replaced, up to the next heading of its level.
        edit(&store, &p.id, "project.md", "- 2026-12-04: tabs on Expenses\n- older", Edit::Section("Decisions")).unwrap();
        let text = read(FILE);
        assert!(text.contains("## Decisions\n\n- 2026-12-04: tabs on Expenses\n- older\n\n## Open questions\n"), "{text}");
        assert!(!text.contains("Newest first, one per choice") && text.contains("## Goal\n\nThe problem it solves"), "{text}");
        // Named again (any case, with its #): replaced, never added twice.
        edit(&store, &p.id, "project", "- one", Edit::Section("## decisions")).unwrap();
        let text = read(FILE);
        assert_eq!(text.matches("## Decisions").count(), 1, "{text}");
        assert!(text.contains("## Decisions\n\n- one\n\n## Open questions"), "{text}");
        // A missing section goes at the end.
        edit(&store, &p.id, FILE, "Interviews of 5 flatmates.", Edit::Section("Research")).unwrap();
        assert!(read(FILE).ends_with("## Open questions\n\nOne `- ` item per question for you; once answered, it moves to Decisions.\n\n## Research\n\nInterviews of 5 flatmates.\n"));
        // Appended to a document of docs/, made on the way.
        edit(&store, &p.id, "decisions", "- 2026-11: first", Edit::Append).unwrap();
        edit(&store, &p.id, "decisions.md", "- 2026-12: second", Edit::Append).unwrap();
        assert_eq!(read("docs/decisions.md"), "- 2026-11: first\n\n- 2026-12: second\n");
        // Headings inside code blocks are text; a deeper heading belongs to its section.
        let doc = "## A\n\n```\n## not\n```\n\n### A.1\n\nx\n\n## B\n";
        assert_eq!(with_section(doc, "A", "new"), Ok("## A\n\nnew\n\n## B\n".into()));
        // The heading repeated in the text is kept once.
        assert_eq!(with_section(doc, "A", "## A\n\nnew"), Ok("## A\n\nnew\n\n## B\n".into()));
        // The section of that name at the shallowest level, closing #s and ~~~ fences read.
        let doc = "## Code\n\n### Decisions\n\nbuild\n\n~~~\n## Decisions\n~~~\n\n## Decisions ##\n\nold\n";
        assert_eq!(with_section(doc, "Decisions", "new"), Ok("## Code\n\n### Decisions\n\nbuild\n\n~~~\n## Decisions\n~~~\n\n## Decisions ##\n\nnew\n".into()));
        // A document that is empty starts with the section.
        assert_eq!(with_section("", "A", "new"), Ok("## A\n\nnew\n".into()));
        // The title's section is the whole document: refused, nothing written.
        let before = read(FILE);
        assert!(edit(&store, &p.id, FILE, "x", Edit::Section("Project")).unwrap_err().contains("document's title"));
        assert_eq!(read(FILE), before);
        // An unreadable document is never written over.
        std::fs::write(store.project_dir(&p.id).join("docs/raw.md"), [0xff, 0xfe]).unwrap();
        assert!(edit(&store, &p.id, "raw.md", "x", Edit::Append).unwrap_err().contains("nothing changed"));
        assert_eq!(std::fs::read(store.project_dir(&p.id).join("docs/raw.md")).unwrap(), [0xff, 0xfe]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn documents_of_a_maquette() {
        let (dir, store) = store("docs");
        let p = store.create("Demo").unwrap();

        // A new maquette has the template of project.md.
        let docs = list(&store, &p.id).unwrap();
        assert_eq!(names(&docs), ["project.md"]);
        assert!(docs[0].text.starts_with("# Project\n") && docs[0].text.contains("## Decisions"));

        assert_eq!(write(&store, &p.id, "research", "# Research\n").unwrap(), "docs/research.md");
        assert_eq!(write(&store, &p.id, "Project", "# Project\n\nSplit expenses.\n").unwrap(), "project.md");
        assert_eq!(write(&store, &p.id, "docs/copy.md", "# Copy\n").unwrap(), "docs/copy.md");
        let docs = list(&store, &p.id).unwrap();
        assert_eq!(names(&docs), ["project.md", "docs/copy.md", "docs/research.md"]);
        assert_eq!(docs[0].text, "# Project\n\nSplit expenses.\n");

        // Never outside the maquette, never a hidden file, only a maquette that exists; the older
        // documents are part of project.md now.
        for bad in ["../x", "a\\b.md", ".md", ".env.md", "", "  ", "docs/../x", "docs/.md"] {
            assert!(write(&store, &p.id, bad, "x").is_err(), "{bad:?}");
        }
        assert_eq!(write(&store, &p.id, "plan.md", "x").unwrap_err(), "plan.md is now part of project.md: write what it said there (goal, flows, code, decisions, open questions)");
        assert!(write(&store, &p.id, "brief", "x").is_err());
        assert!(write(&store, "nope", "a.md", "x").is_err());
        // A maquette without project.md gets its template with its first document in docs/.
        std::fs::remove_file(store.project_dir(&p.id).join(FILE)).unwrap();
        write(&store, &p.id, "notes", "# Notes\n").unwrap();
        assert!(list(&store, &p.id).unwrap()[0].text.starts_with("# Project\n\nWhat this project is"));
        // Seeding again keeps what was written.
        write(&store, &p.id, "project.md", "# Project\n\nSplit expenses.\n").unwrap();
        seed(&store, &p.id).unwrap();
        assert!(list(&store, &p.id).unwrap()[0].text.contains("Split expenses"));

        // Folders: documents at a path, empty folders listed, never outside docs/.
        assert_eq!(write(&store, &p.id, "research/interviews", "# Interviews\n").unwrap(), "docs/research/interviews.md");
        assert_eq!(create_folder(&store, &p.id, "copywriting").unwrap(), "docs/copywriting");
        assert_eq!(create_folder(&store, &p.id, "Copywriting/").unwrap(), "docs/copywriting");
        assert_eq!(create_folder(&store, &p.id, "docs/research/2026").unwrap(), "docs/research/2026");
        assert_eq!(folders(&store, &p.id).unwrap(), ["docs/copywriting", "docs/research", "docs/research/2026"]);
        write(&store, &p.id, "research/2026/notes.md", "# Notes\n").unwrap();
        assert!(list(&store, &p.id).unwrap().iter().any(|d| d.name == "docs/research/2026/notes.md"));
        for bad in ["research/../x", "research/.hidden", "a//b.md", "research/.md", "../copy"] {
            assert!(file_name(bad).is_err(), "{bad:?}");
        }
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
        let own: Vec<String> = project_files(&store, &p.id).into_iter().map(|d| d.name).collect();
        assert_eq!(own, ["README.md", "docs/api.md"]);
        // A folder keeps its case; a name ending with "/" is not a document.
        assert_eq!(write(&store, &p.id, "Research/plans.md", "# Plans\n").unwrap(), "docs/research/plans.md");
        assert!(file_name("research/").is_err());
        // A document's path: only an existing one.
        assert!(file(&store, &p.id, "project.md").unwrap().ends_with("botgma/project.md"));
        assert!(file(&store, &p.id, "research/plans").unwrap().ends_with("botgma/docs/research/plans.md"));
        assert!(file(&store, &p.id, "missing.md").is_err());
        assert!(file(&store, &p.id, "../maquette.json").is_err());
        // Links are not followed.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&dir, store.project_dir(&p.id).join(DIR).join("loop")).unwrap();
            assert!(!folders(&store, &p.id).unwrap().iter().any(|f| f.contains("loop")));
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn untouched_project() {
        let (dir, store) = store("untouched");
        let p = store.create("Demo").unwrap();
        // A new maquette: the template, nothing said yet.
        assert_eq!(untouched(&store, &p.id), Ok(true));
        write(&store, &p.id, "project.md", "# Project\n\nSplit expenses.\n").unwrap();
        assert_eq!(untouched(&store, &p.id), Ok(false));
        // Emptied, or the template saved with Windows line endings: still nothing said.
        write(&store, &p.id, "project.md", "\n").unwrap();
        assert_eq!(untouched(&store, &p.id), Ok(true));
        write(&store, &p.id, "project.md", &TEMPLATE.replace('\n', "\r\n")).unwrap();
        assert_eq!(untouched(&store, &p.id), Ok(true));
        // An older maquette without documents is not a new project.
        std::fs::remove_file(store.project_dir(&p.id).join(FILE)).unwrap();
        assert_eq!(untouched(&store, &p.id), Ok(false));
        assert!(untouched(&store, "nope").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_older_maquette_keeps_every_word_of_its_brief_and_plan() {
        let (dir, store) = store("older");
        let p = store.create("Demo").unwrap();
        let root = store.project_dir(&p.id);
        // As an older Botgma left it: brief/ with brief.md, plan.md and other documents.
        std::fs::remove_file(root.join(FILE)).unwrap();
        let older = root.join("brief");
        std::fs::create_dir_all(older.join("research/empty")).unwrap();
        std::fs::write(older.join("brief.md"), "# Brief\r\n\r\nSplit expenses between friends.\r\n").unwrap();
        std::fs::write(older.join("plan.md"), "# Plan\n\n## Decisions\n\n- 2026-11-30: one currency.\n").unwrap();
        std::fs::write(older.join("research/interviews.md"), "# Interviews\n").unwrap();
        std::fs::write(older.join("notes.md"), "# Notes\n").unwrap();

        let docs = list(&store, &p.id).unwrap();
        assert_eq!(names(&docs), ["project.md", "docs/notes.md", "docs/research/interviews.md"]);
        assert_eq!(docs[0].text, format!("# Project\n\n{MERGED}\n\nSplit expenses between friends.\n\n## Decisions\n\n- 2026-11-30: one currency.\n"));
        assert!(!older.exists(), "brief/ is gone once everything moved");
        assert!(root.join("docs/research/empty").is_dir());
        assert_eq!(untouched(&store, &p.id), Ok(false));
        // Once project.md exists, nothing is merged again.
        std::fs::create_dir_all(&older).unwrap();
        std::fs::write(older.join("brief.md"), "# Brief\n\nLater.\n").unwrap();
        assert!(!list(&store, &p.id).unwrap()[0].text.contains("Later"));

        // Untouched templates hold nothing: a fresh project.md, still a new project.
        let q = store.create("Fresh").unwrap();
        let root = store.project_dir(&q.id);
        std::fs::remove_file(root.join(FILE)).unwrap();
        std::fs::create_dir_all(root.join("brief")).unwrap();
        std::fs::write(root.join("brief/brief.md"), OLDER_BRIEF.replace('\n', "\r\n")).unwrap();
        std::fs::write(root.join("brief/plan.md"), OLDER_PLAN).unwrap();
        assert_eq!(untouched(&store, &q.id), Ok(true));
        assert_eq!(list(&store, &q.id).unwrap()[0].text, TEMPLATE);

        // Only the plan was written: it alone is merged. A file already in docs/ is kept, and the
        // older one of the same path stays in brief/.
        let r = store.create("Planned").unwrap();
        let root = store.project_dir(&r.id);
        std::fs::remove_file(root.join(FILE)).unwrap();
        std::fs::create_dir_all(root.join("brief")).unwrap();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(root.join("brief/brief.md"), OLDER_BRIEF).unwrap();
        std::fs::write(root.join("brief/plan.md"), "# Plan\n\n1. Sign in\n").unwrap();
        std::fs::write(root.join("brief/copy.md"), "older").unwrap();
        std::fs::write(root.join("docs/copy.md"), "newer").unwrap();
        assert_eq!(list(&store, &r.id).unwrap()[0].text, format!("# Project\n\n{MERGED}\n\n1. Sign in\n"));
        assert_eq!(std::fs::read_to_string(root.join("docs/copy.md")).unwrap(), "newer");
        assert_eq!(std::fs::read_to_string(root.join("brief/copy.md")).unwrap(), "older");
        assert_eq!(leftovers(&store, &r.id), ["brief/copy.md"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_older_document_that_cannot_be_merged_stays() {
        let (dir, store) = store("older-odd");
        let older = |name: &str| {
            let p = store.create(name).unwrap();
            let root = store.project_dir(&p.id);
            std::fs::remove_file(root.join(FILE)).unwrap();
            std::fs::create_dir_all(root.join("brief")).unwrap();
            (p.id, root)
        };
        // A brief saved in Latin-1 is not text Botgma can merge: it stays, and only the plan moves.
        let (id, root) = older("Latin");
        std::fs::write(root.join("brief/brief.md"), b"# Brief\n\nCaf\xe9 du coin\n").unwrap();
        std::fs::write(root.join("brief/plan.md"), "# Plan\n\n- Menu\n").unwrap();
        std::fs::write(root.join("brief/logo.png"), [0u8, 1, 2]).unwrap();
        assert_eq!(list(&store, &id).unwrap()[0].text, format!("# Project\n\n{MERGED}\n\n- Menu\n"));
        assert_eq!(std::fs::read(root.join("brief/brief.md")).unwrap(), b"# Brief\n\nCaf\xe9 du coin\n");
        assert!(!root.join("brief/plan.md").exists());
        assert_eq!(leftovers(&store, &id), ["brief/brief.md", "brief/logo.png"]);
        // A first line of the user's own is kept: only the older titles give way.
        let (id, root) = older("Titled");
        std::fs::write(root.join("brief/brief.md"), "# Kwitzy, split bills with friends\n\nFor flatmates.\n").unwrap();
        std::fs::write(root.join("brief/plan.md"), "# Ship the sign-in flow by Friday").unwrap();
        assert_eq!(
            list(&store, &id).unwrap()[0].text,
            format!("# Project\n\n{MERGED}\n\n# Kwitzy, split bills with friends\n\nFor flatmates.\n\n# Ship the sign-in flow by Friday\n")
        );
        assert_eq!(untouched(&store, &id), Ok(false));
        assert!(leftovers(&store, &id).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn two_readers_at_once_merge_once() {
        let (dir, store) = store("older-race");
        for round in 0..10 {
            let p = store.create(&format!("Race {round}")).unwrap();
            let root = store.project_dir(&p.id);
            std::fs::remove_file(root.join(FILE)).unwrap();
            std::fs::create_dir_all(root.join("brief")).unwrap();
            std::fs::write(root.join("brief/brief.md"), "# Brief\n\nA shared shopping list.\n").unwrap();
            // The app and an agent open the maquette together: every reader gets the words.
            let readers: Vec<_> = (0..6).map(|_| {
                let (store, id) = (store.clone(), p.id.clone());
                std::thread::spawn(move || list(&store, &id))
            }).collect();
            for r in readers {
                r.join().unwrap().unwrap();
            }
            assert!(std::fs::read_to_string(root.join(FILE)).unwrap().contains("A shared shopping list."), "round {round}");
            assert!(!root.join("brief").exists());
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
