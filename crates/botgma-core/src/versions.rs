//! Versions of a maquette: copies of the whole maquette (variables, styles, pages) kept in
//! `<maquette>/versions/`, one `<id>.json` per version, listed in `versions/index.json`. The user
//! keeps a version to prepare the next one, and goes back to any of them later. Images stay in
//! the maquette's `assets/`, shared by its versions.

use crate::store::{Project, Store, mtime, now_ms, write_atomic};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::hash::Hasher;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

/// One keep or going back at a time: each reads `index.json`, picks an id and writes them back
/// (the app runs them off its main thread, so two can overlap).
static WRITING: Mutex<()> = Mutex::new(());

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Version {
    pub id: u32,
    pub name: String,
    /// Milliseconds since the epoch.
    pub created: u64,
}

/// `versions/index.json`: the versions, oldest first.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub struct Index {
    pub versions: Vec<Version>,
    /// The version the maquette was last kept as or brought back to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<u32>,
}

/// The version selector: the versions, the id the next one gets, and whether the maquette
/// changed since its base version (true without one).
#[derive(Serialize, Debug, PartialEq)]
pub struct Versions {
    #[serde(flatten)]
    pub index: Index,
    pub next: u32,
    pub edited: bool,
}

/// What `restore` did: the version brought back, and the version the maquette was kept as
/// first when it had changes no version held.
#[derive(Serialize, Debug, PartialEq)]
pub struct Restored {
    pub version: Version,
    pub kept: Option<Version>,
}

fn dir(store: &Store, project: &str) -> PathBuf {
    store.project_dir(project).join("versions")
}

fn read_index(store: &Store, project: &str) -> Result<Index, String> {
    let path = dir(store, project).join("index.json");
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("corrupt {}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Index::default()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Write `versions/<name>`, making the folder the first time.
fn write(store: &Store, project: &str, name: &str, value: &impl Serialize) -> Result<(), String> {
    let dir = dir(store, project);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    write_atomic(&dir.join(name), &crate::store::pretty(value)?)
}

/// A hash of the maquette as compared between versions: everything but its id (a copy of it is
/// the same maquette) and the counter of its layer ids (going back keeps the higher one).
fn digest(p: &Project) -> Result<u64, String> {
    struct Hash(std::hash::DefaultHasher);
    impl std::io::Write for Hash {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.write(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut h = Hash(std::hash::DefaultHasher::new());
    serde_json::to_writer(&mut h, &(&p.name, &p.variables, &p.styles, &p.brief, &p.pages)).map_err(|e| e.to_string())?;
    Ok(h.0.finish())
}

/// The digest of each version file read, with its modification time: the selector asks on every
/// drawing of the page, and a kept version does not change.
static DIGESTS: LazyLock<Mutex<HashMap<PathBuf, (u128, u64)>>> = LazyLock::new(Default::default);

/// The digest of version `id`, None when its file is gone or unreadable.
fn version_digest(store: &Store, project: &str, id: u32) -> Option<u64> {
    let path = dir(store, project).join(format!("{id}.json"));
    let stamp = mtime(&path);
    let mut cache = DIGESTS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, d)) = cache.get(&path).filter(|(m, _)| *m == stamp && stamp != 0) {
        return Some(*d);
    }
    let d = digest(&read_version(store, project, id).ok()?).ok()?;
    cache.insert(path, (stamp, d));
    Some(d)
}

fn read_version(store: &Store, project: &str, id: u32) -> Result<Project, String> {
    let path = dir(store, project).join(format!("{id}.json"));
    let bytes = std::fs::read(&path).map_err(|e| format!("version {id} of \"{project}\" is missing ({e})"))?;
    let mut p: Project = serde_json::from_slice(&bytes).map_err(|e| format!("corrupt {}: {e}", path.display()))?;
    p.migrate();
    p.id = project.to_string();
    Ok(p)
}

/// Whether a maquette of digest `current` differs from its base version, or has none (a base
/// whose file is gone or unreadable counts as none: the other versions still work).
fn edited(store: &Store, project: &str, index: &Index, current: u64) -> bool {
    index.base.and_then(|id| version_digest(store, project, id)) != Some(current)
}

/// The id of the next version: after every id in the index and every version file (an index
/// lost or not committed must not make a new version overwrite an old one).
fn next_id(store: &Store, project: &str, index: &Index) -> u32 {
    let files = std::fs::read_dir(dir(store, project)).into_iter().flatten().flatten();
    let on_disk = files.filter_map(|e| e.file_name().to_str()?.strip_suffix(".json")?.parse::<u32>().ok());
    index.versions.iter().map(|v| v.id).chain(on_disk).max().unwrap_or(0) + 1
}

pub fn list(store: &Store, project: &str) -> Result<Versions, String> {
    let p = store.load_shared(project)?;
    let index = read_index(store, &p.id)?;
    let edited = edited(store, &p.id, &index, digest(&p)?);
    let next = next_id(store, &p.id, &index);
    Ok(Versions { index, next, edited })
}

fn keep(store: &Store, p: &Project, index: &mut Index, name: Option<&str>) -> Result<Version, String> {
    let id = next_id(store, &p.id, index);
    let name = name.map(str::trim).filter(|n| !n.is_empty()).map_or_else(|| format!("Version {id}"), str::to_string);
    let version = Version { id, name, created: now_ms() };
    write(store, &p.id, &format!("{id}.json"), p)?;
    index.versions.push(version.clone());
    index.base = Some(id);
    Ok(version)
}

/// Keep the maquette as it is now as a new version ("Version <n>" without a name); the next
/// changes prepare the version after it.
pub fn save(store: &Store, project: &str, name: Option<&str>) -> Result<Version, String> {
    let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let p = store.load(project)?;
    let mut index = read_index(store, &p.id)?;
    let version = keep(store, &p, &mut index, name)?;
    write(store, &p.id, "index.json", &index)?;
    Ok(version)
}

/// Bring the maquette back to version `id`. Changes no version holds are kept first as a new
/// version, so going back never loses work; the agent's `history` undo also reverts it.
pub fn restore(store: &Store, project: &str, id: u32) -> Result<Restored, String> {
    let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let current = store.load(project)?;
    let mut index = read_index(store, &current.id)?;
    let version = index.versions.iter().find(|v| v.id == id).cloned().ok_or_else(|| format!("no version {id} of \"{project}\""))?;
    let mut target = read_version(store, &current.id, id)?;
    // New layers never take the id of one made since the version (an annotation may point at it).
    target.next_id = target.next_id.max(current.next_id);
    let now = digest(&current)?;
    let kept = if digest(&target)? != now && edited(store, &current.id, &index, now) {
        Some(keep(store, &current, &mut index, Some(&format!("Before {}", version.name)))?)
    } else {
        None
    };
    store.save(&target)?;
    index.base = Some(id);
    write(store, &current.id, "index.json", &index)?;
    Ok(Restored { version, kept })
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

    #[test]
    fn keep_a_version_then_come_back_to_it() {
        let (dir, store) = demo("keep");
        // A new maquette has no version yet: everything in it is unkept.
        assert_eq!(list(&store, "demo").unwrap(), Versions { index: Index::default(), next: 1, edited: true });

        set_title(&store, "One");
        let v1 = save(&store, "demo", None).unwrap();
        assert_eq!((v1.id, v1.name.as_str()), (1, "Version 1"));
        assert!(dir.join("workspace/demo/botgma/versions/1.json").is_file());
        let l = list(&store, "demo").unwrap();
        assert_eq!((l.index.base, l.next, l.edited), (Some(1), 2, false));

        // Preparing the next version: the maquette moves on, version 1 stays.
        set_title(&store, "Two");
        assert!(list(&store, "demo").unwrap().edited);
        let v2 = save(&store, "demo", Some("  Darker  ")).unwrap();
        assert_eq!((v2.id, v2.name.as_str()), (2, "Darker"));

        // Back to version 1: nothing to keep first (version 2 holds every change).
        let r = restore(&store, "demo", 1).unwrap();
        assert_eq!((r.version.id, r.kept), (1, None));
        assert_eq!(title(&store), "One");
        let l = list(&store, "demo").unwrap();
        assert_eq!((l.index.versions.len(), l.index.base, l.edited), (2, Some(1), false));

        // The agent's undo reverts the restore.
        assert!(store.step("demo", true).unwrap());
        assert_eq!(title(&store), "Two");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn going_back_keeps_unsaved_changes_first() {
        let (dir, store) = demo("unsaved");
        set_title(&store, "One");
        save(&store, "demo", None).unwrap();
        set_title(&store, "Draft");

        let r = restore(&store, "demo", 1).unwrap();
        let kept = r.kept.expect("the draft is kept as a version");
        assert_eq!((kept.id, kept.name.as_str()), (2, "Before Version 1"));
        assert_eq!(title(&store), "One");
        // The draft can be brought back in turn, with nothing new to keep.
        let back = restore(&store, "demo", 2).unwrap();
        assert_eq!(back.kept, None);
        assert_eq!(title(&store), "Draft");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn going_back_never_reuses_a_layer_id() {
        let (dir, store) = demo("ids");
        save(&store, "demo", None).unwrap();
        // Layers made since version 1 (an annotation may point at one of them).
        let mut p = store.load("demo").unwrap();
        let made = p.new_id("n");
        store.save(&p).unwrap();
        let after = store.load("demo").unwrap().next_id;
        restore(&store, "demo", 1).unwrap();
        let mut back = store.load("demo").unwrap();
        assert_eq!(back.next_id, after);
        assert_ne!(back.new_id("n"), made);
        // The counter alone is not a change: the maquette is at version 1.
        assert!(!list(&store, "demo").unwrap().edited);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_lost_index_or_base_file_loses_no_version() {
        let (dir, store) = demo("lost");
        let versions = dir.join("workspace/demo/botgma/versions");
        set_title(&store, "One");
        save(&store, "demo", None).unwrap();
        set_title(&store, "Two");
        save(&store, "demo", None).unwrap();
        // The base's file gone: the maquette counts as changed, the other versions still work.
        std::fs::remove_file(versions.join("2.json")).unwrap();
        assert!(list(&store, "demo").unwrap().edited);
        let r = restore(&store, "demo", 1).unwrap();
        assert_eq!(r.kept.map(|v| v.id), Some(3));
        // The index gone: the next version comes after the files left, never over one.
        std::fs::remove_file(versions.join("index.json")).unwrap();
        assert_eq!(list(&store, "demo").unwrap().next, 4);
        assert_eq!(save(&store, "demo", None).unwrap().id, 4);
        let one: Project = serde_json::from_slice(&std::fs::read(versions.join("1.json")).unwrap()).unwrap();
        assert_eq!(one.find("t1").unwrap()["text"], "One");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unknown_versions_and_maquettes() {
        let (dir, store) = demo("unknown");
        assert_eq!(restore(&store, "demo", 7).unwrap_err(), "no version 7 of \"demo\"");
        assert!(list(&store, "nope").is_err());
        assert!(save(&store, "nope", None).is_err());
        // A version file gone (deleted by hand): an error that names it, no panic.
        save(&store, "demo", None).unwrap();
        std::fs::remove_file(dir.join("workspace/demo/botgma/versions/1.json")).unwrap();
        assert!(restore(&store, "demo", 1).unwrap_err().starts_with("version 1 of \"demo\" is missing"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
