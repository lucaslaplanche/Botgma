//! Versions of a maquette: its default version and alternatives of it (proposals to compare),
//! like branches. The maquette is always one of them (the current one); a maquette that never
//! had an alternative is its default version, unchanged. Each other version's copy of the whole
//! maquette (variables, styles, pages) waits in `<maquette>/versions/` (`default.json`,
//! `<id>.json`), listed with its description in `versions/index.json`. An alternative starts
//! from any version; switching keeps the current one's state in its file first, so nothing is
//! lost. Images stay in the maquette's `assets/`, shared by its versions.

use crate::store::{Lock, Project, Store, now_ms, write_atomic};
use serde::{Deserialize, Deserializer, Serialize};
use std::path::PathBuf;
use std::sync::Arc;

/// The id of the default version; alternatives count from 1.
pub const DEFAULT: u32 = 0;

/// The most words in a description: one short sentence, which the version's tip on hover and
/// the toast of a switch show whole.
pub const DESCRIPTION_WORDS: usize = 12;

/// `text` as a description: one line of at most [`DESCRIPTION_WORDS`] words, never cut inside
/// one; a longer text keeps its first words, closes the Markdown styles they leave open and
/// ends with "…".
pub fn short_description(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() <= DESCRIPTION_WORDS {
        return words.join(" ");
    }
    let kept = words[..DESCRIPTION_WORDS].join(" ");
    let kept = kept.trim_end_matches([',', ';', ':', '.']);
    format!("{kept}{}…", closing_marks(kept, &words[DESCRIPTION_WORDS..].join(" ")))
}

/// The Markdown styles the app renders in a description (the page's `MD_INLINE`).
#[derive(PartialEq, Clone, Copy)]
enum Style {
    Code,
    Bold,
    Italic,
    Link,
}

/// The marks that close the styles `kept` leaves open, innermost first; a link takes its
/// `](url)` from `rest`, the words cut off (without one, its `[` shows as typed).
fn closing_marks(kept: &str, rest: &str) -> String {
    let chars: Vec<char> = kept.chars().collect();
    let mut open: Vec<Style> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let (c, next) = (chars[i], chars.get(i + 1).copied());
        let mut width = 1;
        match c {
            '`' if open.last() == Some(&Style::Code) => {
                open.pop();
            }
            _ if open.last() == Some(&Style::Code) => {}
            '`' => open.push(Style::Code),
            '*' => {
                let style = if next == Some('*') { Style::Bold } else { Style::Italic };
                width = if style == Style::Bold { 2 } else { 1 };
                if open.last() == Some(&style) {
                    open.pop();
                } else if chars.get(i + width).is_some_and(|c| !c.is_whitespace()) {
                    // As the page reads it: a style starts on a letter, not before a space.
                    open.push(style);
                }
            }
            '[' => open.push(Style::Link),
            ']' if open.last() == Some(&Style::Link) => {
                open.pop();
                // Its `(url)`: no space inside, so the words kept hold all of it.
                if next == Some('(') {
                    width = chars[i..].iter().position(|&c| c == ')').map_or(chars.len() - i, |at| at + 1);
                }
            }
            _ => {}
        }
        i += width;
    }
    open.iter().rev().map(|style| match style {
        Style::Code => "`".to_string(),
        Style::Bold => "**".to_string(),
        Style::Italic => "*".to_string(),
        Style::Link => rest.find("](").and_then(|at| rest[at..].find(')').map(|end| rest[at..=at + end].to_string())).unwrap_or_default(),
    }).collect()
}

/// A description read from disk, cut as [`short_description`] (one written before the limit).
fn short_on_disk<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    String::deserialize(d).map(|text| short_description(&text))
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Version {
    pub id: u32,
    /// What it tries, written by the agent and changed by the user at will; empty until then;
    /// short (see [`short_description`]). A version has no title: it is the default one or an
    /// alternative's number. (An older index's automatic names, "Version 1", are not
    /// descriptions and are dropped.)
    #[serde(default, deserialize_with = "short_on_disk")]
    pub description: String,
    /// Milliseconds since the epoch; 0 for the default version.
    #[serde(default)]
    pub created: u64,
}

impl Version {
    fn new(id: u32) -> Version {
        Version { id, description: String::new(), created: 0 }
    }
}

/// `versions/index.json`: the default version, then the alternatives, oldest first, and the one
/// the maquette is.
#[derive(Serialize, Debug, PartialEq)]
pub struct Index {
    pub versions: Vec<Version>,
    pub current: u32,
}

/// The version selector: the versions and the id the next alternative gets.
#[derive(Serialize, Debug, PartialEq)]
pub struct Versions {
    #[serde(flatten)]
    pub index: Index,
    pub next: u32,
}

/// The maquette, read under its lock: a change of versions reads `index.json`, may pick an id,
/// and writes the maquette and the index back, which no other change (another thread of the
/// app, an agent's MCP server) may interleave with.
fn locked(store: &Store, project: &str) -> Result<(Lock, Arc<Project>), String> {
    let lock = store.lock(project)?;
    Ok((lock, store.load_shared(project)?))
}

fn dir(store: &Store, project: &str) -> PathBuf {
    store.project_dir(project).join("versions")
}

/// The file holding version `id` while the maquette is another one.
fn file_name(id: u32) -> String {
    if id == DEFAULT { "default.json".into() } else { format!("{id}.json") }
}

/// The ids of the alternatives' files on disk.
fn files(store: &Store, project: &str) -> Vec<u32> {
    let entries = std::fs::read_dir(dir(store, project)).into_iter().flatten().flatten();
    entries.filter_map(|e| e.file_name().to_str()?.strip_suffix(".json")?.parse().ok()).filter(|id| *id != DEFAULT).collect()
}

/// The index, whole, with the default version first. Without one, or without a current version
/// (an index lost, not committed, or written before alternatives), the version files left are
/// versions, and the maquette is the default version unless the default's own file is there:
/// then it is an alternative after them. Either way it never takes the place of a version.
fn read_index(store: &Store, project: &str) -> Result<Index, String> {
    #[derive(Deserialize, Default)]
    struct OnDisk {
        versions: Vec<Version>,
        current: Option<u32>,
    }
    let path = dir(store, project).join("index.json");
    let on_disk: OnDisk = match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("corrupt {}: {e}", path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => OnDisk::default(),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let mut versions = on_disk.versions;
    for id in std::iter::once(DEFAULT).chain(files(store, project)) {
        if !versions.iter().any(|v| v.id == id) {
            versions.push(Version::new(id));
        }
    }
    let current = on_disk.current.unwrap_or_else(|| {
        if dir(store, project).join(file_name(DEFAULT)).exists() { next_id(&versions) } else { DEFAULT }
    });
    if !versions.iter().any(|v| v.id == current) {
        versions.push(Version::new(current));
    }
    versions.sort_by_key(|v| v.id);
    Ok(Index { versions, current })
}

/// Write `versions/<name>`, making the folder the first time.
fn write(store: &Store, project: &str, name: &str, value: &impl Serialize) -> Result<(), String> {
    let dir = dir(store, project);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    write_atomic(&dir.join(name), &crate::store::pretty(value)?)
}

/// The id after every version (`read_index` counts every version file among them).
fn next_id(versions: &[Version]) -> u32 {
    versions.iter().map(|v| v.id).max().unwrap_or(DEFAULT) + 1
}

fn read_version(store: &Store, project: &str, id: u32) -> Result<Project, String> {
    let path = dir(store, project).join(file_name(id));
    let bytes = std::fs::read(&path).map_err(|e| format!("{} of \"{project}\" is missing ({e})", label(id)))?;
    let mut p: Project = serde_json::from_slice(&bytes).map_err(|e| format!("corrupt {}: {e}", path.display()))?;
    p.migrate();
    p.id = project.to_string();
    Ok(p)
}

/// The id of the version the maquette is, and the versions waiting in their files (all but
/// that one) with their ids; unreadable ones are left out.
pub(crate) fn saved(store: &Store, project: &str) -> (u32, Vec<(u32, Project)>) {
    let Ok(index) = read_index(store, project) else { return (DEFAULT, vec![]) };
    let ids = index.versions.iter().map(|v| v.id).filter(|id| *id != index.current);
    (index.current, ids.filter_map(|id| Some((id, read_version(store, project, id).ok()?))).collect())
}

/// Writes back a version [`saved`] gave.
pub(crate) fn resave(store: &Store, project: &str, id: u32, p: &Project) -> Result<(), String> {
    write(store, project, &file_name(id), p)
}

/// "the default version" or "alternative 3", for messages.
pub fn label(id: u32) -> String {
    if id == DEFAULT { "the default version".into() } else { format!("alternative {id}") }
}

fn find(index: &Index, project: &str, id: u32) -> Result<usize, String> {
    index.versions.iter().position(|v| v.id == id).ok_or_else(|| format!("no {} of \"{project}\"", label(id)))
}

/// Make the maquette `next` (another version's copy), keeping the current state in its file.
/// The maquette keeps its name (a project's, not a version's), and new layers never take the id
/// of one made in the version left (an annotation may point at it). The undo history starts
/// over: its steps belong to the version left.
fn become_version(store: &Store, live: &Arc<Project>, index: &Index, mut next: Project) -> Result<(), String> {
    write(store, &live.id, &file_name(index.current), &**live)?;
    next.name.clone_from(&live.name);
    next.next_id = next.next_id.max(live.next_id);
    // An agent saves from its own process: a change it made since `live` was read would be in
    // neither version (the store reads the maquette again once it changed on disk).
    if !Arc::ptr_eq(&store.load_shared(&live.id)?, live) {
        return Err("the mockup changed meanwhile (an agent is editing it): try again".into());
    }
    store.forget_history(&live.id);
    store.write(&next)
}

pub fn list(store: &Store, project: &str) -> Result<Versions, String> {
    let p = store.load_shared(project)?;
    let index = read_index(store, &p.id)?;
    let next = next_id(&index.versions);
    Ok(Versions { index, next })
}

/// A new alternative, from version `from` (the current one or any other), described by
/// `description` (cut as [`short_description`]); the maquette becomes it.
pub fn create(store: &Store, project: &str, from: u32, description: &str) -> Result<Version, String> {
    let (_lock, live) = locked(store, project)?;
    let mut index = read_index(store, &live.id)?;
    find(&index, project, from)?;
    let source = if from == index.current { (*live).clone() } else { read_version(store, &live.id, from)? };
    let version = Version { id: next_id(&index.versions), description: short_description(description), created: now_ms() };
    become_version(store, &live, &index, source)?;
    index.versions.push(version.clone());
    index.current = version.id;
    write(store, &live.id, "index.json", &index)?;
    Ok(version)
}

/// Make the maquette version `id`.
pub fn switch(store: &Store, project: &str, id: u32) -> Result<Version, String> {
    let (_lock, live) = locked(store, project)?;
    let mut index = read_index(store, &live.id)?;
    let version = index.versions[find(&index, project, id)?].clone();
    if id != index.current {
        become_version(store, &live, &index, read_version(store, &live.id, id)?)?;
        index.current = id;
        write(store, &live.id, "index.json", &index)?;
    }
    Ok(version)
}

/// Describe version `id` (an empty text clears it; a long one is cut, see [`short_description`]).
pub fn describe(store: &Store, project: &str, id: u32, description: &str) -> Result<Version, String> {
    let (_lock, p) = locked(store, project)?;
    let mut index = read_index(store, &p.id)?;
    let at = find(&index, project, id)?;
    index.versions[at].description = short_description(description);
    write(store, &p.id, "index.json", &index)?;
    Ok(index.versions[at].clone())
}

/// Make version `id` the default: the default and `id` trade places (files, descriptions, the
/// notes about them), so the former default waits as alternative `id` and nothing is lost.
pub fn set_default(store: &Store, project: &str, id: u32) -> Result<Version, String> {
    let (_lock, p) = locked(store, project)?;
    let mut index = read_index(store, &p.id)?;
    let at = find(&index, project, id)?;
    if id == DEFAULT {
        return Ok(index.versions[at].clone());
    }
    // The notes first: notes that cannot be read stop it before anything moves.
    let notes = crate::annotations::load(store, &p.id)?;
    // The current version's own file is stale (the maquette is it): only the other one moves.
    let (dir, default, other) = (dir(store, &p.id), file_name(DEFAULT), file_name(id));
    let (moves, current) = match index.current {
        c if c == id => (vec![(default.as_str(), other.as_str())], DEFAULT),
        DEFAULT => (vec![(other.as_str(), default.as_str())], id),
        c => (vec![(other.as_str(), "swap.json"), (default.as_str(), other.as_str()), ("swap.json", default.as_str())], c),
    };
    index.current = current;
    let (left, right) = index.versions.split_at_mut(at);
    let (first, chosen) = (&mut left[0], &mut right[0]);
    std::mem::swap(&mut first.description, &mut chosen.description);
    // The default shows no age; the former default became alternative `id` now.
    chosen.created = now_ms();
    let mut moved = Vec::new();
    let done = moves.iter().try_for_each(|&(from, to)| {
        std::fs::rename(dir.join(from), dir.join(to)).map_err(|e| format!("cannot move versions/{from}: {e}"))?;
        moved.push((from, to));
        Ok(())
    });
    if let Err(e) = done.and_then(|()| write(store, &p.id, "index.json", &index)) {
        // Files and index stay in step: the files moved go back (the index was not written).
        for (from, to) in moved.into_iter().rev() {
            if let Err(back) = std::fs::rename(dir.join(to), dir.join(from)) {
                return Err(format!("{e}; versions/{to} could not go back to versions/{from} ({back})"));
            }
        }
        return Err(e);
    }
    crate::annotations::swap_versions(store, &p.id, notes, DEFAULT, id)?;
    Ok(index.versions[0].clone())
}

/// Delete alternative `id` (never the default), with the notes about it: both go to Botgma's
/// trash first. The maquette becomes the default when it is `id`. The last alternative gone,
/// `versions/` goes too: the maquette is its default version again, as before it had any.
pub fn delete(store: &Store, project: &str, id: u32) -> Result<Version, String> {
    if id == DEFAULT {
        return Err("the default version cannot be deleted: make another one the default first".into());
    }
    let (_lock, live) = locked(store, project)?;
    let mut index = read_index(store, &live.id)?;
    let at = find(&index, project, id)?;
    let (dir, current) = (dir(store, &live.id), index.current == id);
    let file = dir.join(file_name(id));
    // The notes first: notes that cannot be read stop it before anything is copied or removed.
    let all = crate::annotations::load(store, &live.id)?;
    // The trash first: nothing is removed before the version and its notes are kept there.
    let trash = store.trash_dir(&format!("{}-alternative-{id}", live.id));
    std::fs::create_dir_all(&trash).map_err(|e| format!("{}: {e}", trash.display()))?;
    let copy = if current { crate::store::pretty(&*live) } else { std::fs::read(&file).map_err(|e| e.to_string()) };
    copy.and_then(|bytes| write_atomic(&trash.join(file_name(id)), &bytes)).map_err(|e| format!("cannot move {} to the trash: {e}", label(id)))?;
    let (notes, kept): (Vec<_>, Vec<_>) = all.into_iter().partition(|a| a.version == Some(id));
    if !notes.is_empty() {
        write_atomic(&trash.join("annotations.json"), &crate::store::pretty(&notes)?)?;
    }
    // Then the maquette leaves it, and the index says so before the files go.
    if current {
        if let Err(e) = read_version(store, &live.id, DEFAULT).and_then(|next| become_version(store, &live, &index, next)) {
            // Not deleted: its copy leaves the trash. Should that fail, an extra copy stays there,
            // which loses nothing.
            let _ = std::fs::remove_dir_all(&trash);
            return Err(e);
        }
        index.current = DEFAULT;
    }
    let gone = index.versions.remove(at);
    write(store, &live.id, "index.json", &index)?;
    let removed = if index.versions.len() == 1 { std::fs::remove_dir_all(&dir) } else { std::fs::remove_file(&file) };
    removed.map_err(|e| format!("{} is deleted, but {} is left: {e}", label(id), file.display()))?;
    if !notes.is_empty() {
        crate::annotations::save(store, &live.id, &kept)?;
    }
    Ok(gone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn demo(name: &str) -> (PathBuf, Store) {
        let dir = std::env::temp_dir().join(format!("botgma-versions-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        store.create("Demo").unwrap();
        (dir, store)
    }

    fn set_title(store: &Store, title: &str) {
        let mut p = store.load("demo").unwrap();
        let mobile = p.page_index(Some("Mobile")).unwrap();
        p.pages[mobile].children = vec![json!({"id": "t1", "type": "text", "name": "Title", "text": title})];
        store.save(&p).unwrap();
    }

    fn title(store: &Store) -> String {
        store.load("demo").unwrap().find("t1").unwrap()["text"].as_str().unwrap().to_string()
    }

    fn file_title(store: &Store, id: u32) -> String {
        read_version(store, "demo", id).unwrap().find("t1").unwrap()["text"].as_str().unwrap().to_string()
    }

    fn ids(store: &Store) -> (Vec<u32>, u32, u32) {
        let l = list(store, "demo").unwrap();
        (l.index.versions.iter().map(|v| v.id).collect(), l.index.current, l.next)
    }

    #[test]
    fn a_maquette_is_its_default_version_until_it_has_alternatives() {
        let (dir, store) = demo("first");
        let l = list(&store, "demo").unwrap();
        assert_eq!(l, Versions { index: Index { versions: vec![Version::new(DEFAULT)], current: DEFAULT }, next: 1 });
        // Listing writes nothing: the maquette stays as older Botgma apps and agents know it.
        assert!(!dir.join("workspace/demo/botgma/versions").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_alternative_of_the_default_then_switching_back() {
        let (dir, store) = demo("new");
        set_title(&store, "One");
        let v1 = create(&store, "demo", DEFAULT, "  Darker header  ").unwrap();
        assert_eq!((v1.id, v1.description.as_str()), (1, "Darker header"));
        assert!(v1.created > 0);
        assert_eq!(ids(&store), (vec![0, 1], 1, 2));
        // The default is kept as it was, in its own file; the maquette, now alternative 1, moves on.
        set_title(&store, "Two");
        assert!(dir.join("workspace/demo/botgma/versions/default.json").is_file());
        assert_eq!(file_title(&store, DEFAULT), "One");

        assert_eq!(switch(&store, "demo", DEFAULT).unwrap().id, DEFAULT);
        assert_eq!(title(&store), "One");
        assert_eq!(file_title(&store, 1), "Two");
        switch(&store, "demo", 1).unwrap();
        assert_eq!(title(&store), "Two");
        // Switching to the current version changes nothing.
        switch(&store, "demo", 1).unwrap();
        assert_eq!((title(&store), ids(&store).1), ("Two".to_string(), 1));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_alternative_of_another_version() {
        let (dir, store) = demo("from");
        set_title(&store, "One");
        create(&store, "demo", DEFAULT, "").unwrap();
        set_title(&store, "Two");
        let v2 = create(&store, "demo", DEFAULT, "Other menu").unwrap();
        assert_eq!(v2.id, 2);
        assert_eq!(title(&store), "One");
        // The version left keeps its changes.
        assert_eq!(file_title(&store, 1), "Two");
        assert_eq!(ids(&store), (vec![0, 1, 2], 2, 3));
        let v3 = create(&store, "demo", 1, "").unwrap();
        assert_eq!((v3.id, title(&store)), (3, "Two".to_string()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn describe_a_version() {
        let (dir, store) = demo("describe");
        create(&store, "demo", DEFAULT, "").unwrap();
        assert_eq!(describe(&store, "demo", DEFAULT, "  As shipped ").unwrap().description, "As shipped");
        assert_eq!(describe(&store, "demo", 1, "Bolder").unwrap().description, "Bolder");
        let l = list(&store, "demo").unwrap();
        let described: Vec<&str> = l.index.versions.iter().map(|v| v.description.as_str()).collect();
        assert_eq!(described, ["As shipped", "Bolder"]);
        assert_eq!(describe(&store, "demo", 9, "x").unwrap_err(), "no alternative 9 of \"demo\"");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn switching_keeps_the_name_and_refuses_a_maquette_changed_meanwhile() {
        let (dir, store) = demo("name");
        create(&store, "demo", DEFAULT, "").unwrap();
        let mut p = store.load("demo").unwrap();
        p.name = "Renamed".into();
        store.save(&p).unwrap();
        switch(&store, "demo", DEFAULT).unwrap();
        assert_eq!(store.load("demo").unwrap().name, "Renamed");
        // An agent's save between reading the maquette and replacing it: nothing is replaced.
        set_title(&store, "One");
        let live = store.load_shared("demo").unwrap();
        let index = read_index(&store, "demo").unwrap();
        set_title(&store, "By the agent");
        let err = become_version(&store, &live, &index, read_version(&store, "demo", 1).unwrap()).unwrap_err();
        assert!(err.starts_with("the mockup changed meanwhile"));
        assert_eq!(title(&store), "By the agent");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn switching_never_reuses_a_layer_id_and_starts_a_new_undo_history() {
        let (dir, store) = demo("ids");
        create(&store, "demo", DEFAULT, "").unwrap();
        // A layer made in alternative 1 (an annotation may point at it).
        let mut p = store.load("demo").unwrap();
        let made = p.new_id("n");
        store.save(&p).unwrap();
        switch(&store, "demo", DEFAULT).unwrap();
        let mut back = store.load("demo").unwrap();
        assert_ne!(back.new_id("n"), made);
        // The undo steps made in alternative 1 do not apply to the default.
        assert!(!store.step("demo", true).unwrap());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_description_stays_short() {
        let (dir, store) = demo("short");
        let long = "The app under small bars: the canvas fills the window;\nthe mockup, the views and the actions in three bars at the top.";
        let cut = "The app under small bars: the canvas fills the window; the mockup…";
        assert_eq!(create(&store, "demo", DEFAULT, long).unwrap().description, cut);
        // The Markdown styles the cut leaves open are closed, a link with its own address.
        let cuts = [
            ("Soft cards: **rounder cards and lighter borders on every screen of the flow**", "Soft cards: **rounder cards and lighter borders on every screen of the**…"),
            ("See [the new header with a bigger logo and a softer shadow on top](https://x.dev/h) now", "See [the new header with a bigger logo and a softer shadow](https://x.dev/h)…"),
            ("*one two three four five six seven eight nine ten eleven twelve thirteen*", "*one two three four five six seven eight nine ten eleven twelve*…"),
            ("`a b c d e f g h i j k l m`", "`a b c d e f g h i j k l`…"),
            // Closed styles, and a lone star, stay as they are.
            ("**Bold** [link](https://x.dev) a b c d e f g h i j k", "**Bold** [link](https://x.dev) a b c d e f g h i j…"),
            ("a * b c d e f g h i j k l m", "a * b c d e f g h i j k…"),
        ];
        for (text, cut) in cuts {
            assert_eq!(short_description(text), cut);
        }
        // Twelve words stay whole, however long.
        let twelve = "Supercalifragilisticexpialidocious ".repeat(12);
        assert_eq!(describe(&store, "demo", DEFAULT, &twelve).unwrap().description, twelve.trim());
        // One written before the limit is cut when read.
        let versions = dir.join("workspace/demo/botgma/versions");
        let older = json!({"versions": [{"id": 0, "description": long}, {"id": 1, "description": "Bolder"}], "current": 1});
        std::fs::write(versions.join("index.json"), older.to_string()).unwrap();
        let described: Vec<String> = list(&store, "demo").unwrap().index.versions.into_iter().map(|v| v.description).collect();
        assert_eq!(described, [cut, "Bolder"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_lost_or_older_index_loses_no_version() {
        let (dir, store) = demo("lost");
        let versions = dir.join("workspace/demo/botgma/versions");
        // Versions kept before the default existed: version files, an index without `current`.
        std::fs::create_dir_all(&versions).unwrap();
        set_title(&store, "Kept");
        std::fs::write(versions.join("1.json"), serde_json::to_vec(&store.load("demo").unwrap()).unwrap()).unwrap();
        let older = json!({"versions": [{"id": 1, "name": "Version 1", "created": 5}], "base": 1});
        std::fs::write(versions.join("index.json"), older.to_string()).unwrap();
        set_title(&store, "Now");
        // The maquette is the default; version 1 an alternative, its automatic name dropped.
        let l = list(&store, "demo").unwrap();
        assert_eq!((ids(&store), l.index.versions[1].description.as_str()), ((vec![0, 1], 0, 2), ""));
        switch(&store, "demo", 1).unwrap();
        assert_eq!((title(&store), file_title(&store, DEFAULT)), ("Kept".into(), "Now".into()));

        // The index gone while an alternative is the maquette: the default's file is there, so
        // the maquette is an alternative after the files, never written over the default.
        std::fs::remove_file(versions.join("index.json")).unwrap();
        assert_eq!(ids(&store), (vec![0, 1, 2], 2, 3));
        switch(&store, "demo", DEFAULT).unwrap();
        assert_eq!((title(&store), file_title(&store, 2)), ("Now".into(), "Kept".into()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_alternative_becomes_the_default() {
        let (dir, store) = demo("default");
        set_title(&store, "One");
        crate::annotations::add(&store, "demo", crate::annotations::Author::User, None, None, "On the default", (None, None)).unwrap();
        create(&store, "demo", DEFAULT, "Bolder").unwrap();
        set_title(&store, "Two");
        crate::annotations::add(&store, "demo", crate::annotations::Author::User, None, None, "On 1", (None, None)).unwrap();
        // The current alternative becomes the default; the former default waits as alternative 1.
        let v = set_default(&store, "demo", 1).unwrap();
        assert_eq!((v.id, v.description.as_str()), (DEFAULT, "Bolder"));
        assert_eq!(ids(&store), (vec![0, 1], 0, 2));
        assert_eq!((title(&store), file_title(&store, 1)), ("Two".to_string(), "One".to_string()));
        let notes: Vec<(String, Option<u32>)> = crate::annotations::list(&store, "demo").into_iter().map(|a| (a.text, a.version)).collect();
        assert_eq!(notes, [("On the default".to_string(), Some(1)), ("On 1".to_string(), Some(DEFAULT))]);
        // Ages: the default shows none, the former default became alternative 1 just now.
        let before = now_ms();
        let ages: Vec<u64> = list(&store, "demo").unwrap().index.versions.iter().map(|v| v.created).collect();
        assert_eq!(ages[0], 0);
        assert!(ages[1] > 0 && ages[1] <= before);
        // Back, while the default is shown: alternative 1 becomes the current default again.
        set_default(&store, "demo", 1).unwrap();
        assert_eq!((ids(&store).1, title(&store), file_title(&store, DEFAULT)), (1, "Two".to_string(), "One".to_string()));
        // Neither version shown: their files trade places.
        create(&store, "demo", DEFAULT, "").unwrap();
        set_default(&store, "demo", 1).unwrap();
        assert_eq!((ids(&store).1, file_title(&store, DEFAULT), title(&store)), (2, "Two".to_string(), "One".to_string()));
        assert_eq!(file_title(&store, 1), "One");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn delete_an_alternative() {
        let (dir, store) = demo("delete");
        set_title(&store, "One");
        create(&store, "demo", DEFAULT, "").unwrap();
        set_title(&store, "Two");
        crate::annotations::add(&store, "demo", crate::annotations::Author::User, None, None, "On 1", (None, None)).unwrap();
        create(&store, "demo", DEFAULT, "Third").unwrap();
        assert!(delete(&store, "demo", DEFAULT).unwrap_err().starts_with("the default version cannot be deleted"));
        // Alternative 1, not shown: its file and notes go to the trash; the maquette stays 2.
        assert_eq!(delete(&store, "demo", 1).unwrap().id, 1);
        assert_eq!(ids(&store), (vec![0, 2], 2, 3));
        assert!(crate::annotations::list(&store, "demo").is_empty());
        let trashed: Vec<_> = std::fs::read_dir(store.root.join("trash")).unwrap().flatten().map(|e| e.path()).collect();
        assert_eq!(trashed.len(), 1);
        assert!(trashed[0].join("1.json").is_file() && trashed[0].join("annotations.json").is_file());
        // The current one, the last alternative: the maquette is the default again, without
        // versions/.
        delete(&store, "demo", 2).unwrap();
        assert_eq!((ids(&store), title(&store)), ((vec![0], 0, 1), "One".to_string()));
        assert!(!dir.join("workspace/demo/botgma/versions").exists());
        assert_eq!(delete(&store, "demo", 2).unwrap_err(), "no alternative 2 of \"demo\"");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unreadable_notes_change_nothing() {
        let (dir, store) = demo("unreadable-notes");
        set_title(&store, "One");
        create(&store, "demo", DEFAULT, "").unwrap();
        set_title(&store, "Two");
        // Notes written by a newer Botgma: neither action moves a file or fills the trash.
        std::fs::write(dir.join("workspace/demo/botgma/annotations.json"), "{\"newer\": true}").unwrap();
        assert!(set_default(&store, "demo", 1).unwrap_err().starts_with("cannot read annotations.json"));
        assert!(delete(&store, "demo", 1).unwrap_err().starts_with("cannot read annotations.json"));
        assert_eq!((ids(&store), title(&store), file_title(&store, DEFAULT)), ((vec![0, 1], 1, 2), "Two".to_string(), "One".to_string()));
        assert_eq!(std::fs::read_dir(store.root.join("trash")).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unknown_versions_and_maquettes() {
        let (dir, store) = demo("unknown");
        assert_eq!(switch(&store, "demo", 7).unwrap_err(), "no alternative 7 of \"demo\"");
        assert_eq!(create(&store, "demo", 7, "").unwrap_err(), "no alternative 7 of \"demo\"");
        assert!(list(&store, "nope").is_err());
        assert!(create(&store, "nope", DEFAULT, "").is_err());
        // A version file gone (deleted by hand): an error that names it, and the maquette stays.
        set_title(&store, "One");
        create(&store, "demo", DEFAULT, "").unwrap();
        std::fs::remove_file(dir.join("workspace/demo/botgma/versions/default.json")).unwrap();
        assert!(switch(&store, "demo", DEFAULT).unwrap_err().starts_with("the default version of \"demo\" is missing"));
        assert_eq!((title(&store), ids(&store).1), ("One".to_string(), 1));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn processes_making_alternatives_at_once_keep_them_all() {
        let (dir, _) = demo("concurrent");
        // The app and an agent's MCP server: a store each, like separate processes.
        let writers: Vec<_> = (0..2)
            .map(|w| {
                let dir = dir.clone();
                std::thread::spawn(move || {
                    let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
                    for i in 0..4 {
                        create(&store, "demo", DEFAULT, &format!("try {w}-{i}")).unwrap();
                    }
                })
            })
            .collect();
        for w in writers {
            w.join().unwrap();
        }
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        let (versions, current, next) = ids(&store);
        assert_eq!(versions, (0..=8).collect::<Vec<_>>());
        assert!(current > DEFAULT && next == 9);
        for id in 1..=8 {
            assert!(id == current || read_version(&store, "demo", id).is_ok(), "alternative {id} has its file");
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
