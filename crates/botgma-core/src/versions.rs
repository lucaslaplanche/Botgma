//! Versions of a maquette, like branches: the maquette is always one of its versions (the
//! current one), and each other version's copy of the whole maquette (variables, styles, pages)
//! waits in `<maquette>/versions/<id>.json`, listed with its description in
//! `versions/index.json`. A new version starts from any version; switching keeps the current
//! one's state in its file first, so nothing is lost. Images stay in the maquette's `assets/`,
//! shared by its versions.

use crate::store::{Project, Store, now_ms, write_atomic};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// One change of versions at a time: each reads `index.json`, may pick an id, and writes the
/// maquette and the index back (the app runs them off its main thread, so two can overlap).
static WRITING: Mutex<()> = Mutex::new(());

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Version {
    pub id: u32,
    /// What sets it apart, written by the user; empty until then.
    #[serde(default, alias = "name")]
    pub description: String,
    /// Milliseconds since the epoch; 0 for the maquette as it was before its first version.
    #[serde(default)]
    pub created: u64,
}

/// `versions/index.json`: the versions, oldest first, and the one the maquette is.
#[derive(Serialize, Debug, PartialEq)]
pub struct Index {
    pub versions: Vec<Version>,
    pub current: u32,
}

/// The version selector: the versions and the id the next one gets.
#[derive(Serialize, Debug, PartialEq)]
pub struct Versions {
    #[serde(flatten)]
    pub index: Index,
    pub next: u32,
}

fn dir(store: &Store, project: &str) -> PathBuf {
    store.project_dir(project).join("versions")
}

/// The ids of the version files on disk.
fn files(store: &Store, project: &str) -> Vec<u32> {
    let entries = std::fs::read_dir(dir(store, project)).into_iter().flatten().flatten();
    let mut ids: Vec<u32> = entries.filter_map(|e| e.file_name().to_str()?.strip_suffix(".json")?.parse().ok()).collect();
    ids.sort_unstable();
    ids
}

/// The index, whole: without one (lost, not committed, or a maquette that never had a version)
/// the version files left are versions and the maquette is a version after them, so it never
/// takes the place of one.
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
    for id in files(store, project) {
        if !versions.iter().any(|v| v.id == id) {
            versions.push(Version { id, description: String::new(), created: 0 });
        }
    }
    let current = on_disk.current.unwrap_or_else(|| next_id(&versions));
    if !versions.iter().any(|v| v.id == current) {
        versions.push(Version { id: current, description: String::new(), created: 0 });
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
    versions.iter().map(|v| v.id).max().unwrap_or(0) + 1
}

fn read_version(store: &Store, project: &str, id: u32) -> Result<Project, String> {
    let path = dir(store, project).join(format!("{id}.json"));
    let bytes = std::fs::read(&path).map_err(|e| format!("version {id} of \"{project}\" is missing ({e})"))?;
    let mut p: Project = serde_json::from_slice(&bytes).map_err(|e| format!("corrupt {}: {e}", path.display()))?;
    p.migrate();
    p.id = project.to_string();
    Ok(p)
}

fn find(index: &Index, project: &str, id: u32) -> Result<usize, String> {
    index.versions.iter().position(|v| v.id == id).ok_or_else(|| format!("no version {id} of \"{project}\""))
}

/// Make the maquette `next` (another version's copy), keeping the current state in its file.
/// The maquette keeps its name (a project's, not a version's), and new layers never take the id
/// of one made in the version left (an annotation may point at it). The undo history starts
/// over: its steps belong to the version left.
fn become_version(store: &Store, live: &Arc<Project>, index: &Index, mut next: Project) -> Result<(), String> {
    write(store, &live.id, &format!("{}.json", index.current), &**live)?;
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

/// A new version, from version `from` (the current one or any other), described by
/// `description`; the maquette becomes it.
pub fn create(store: &Store, project: &str, from: u32, description: &str) -> Result<Version, String> {
    let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let live = store.load_shared(project)?;
    let mut index = read_index(store, &live.id)?;
    find(&index, project, from)?;
    let source = if from == index.current { (*live).clone() } else { read_version(store, &live.id, from)? };
    let version = Version { id: next_id(&index.versions), description: description.trim().to_string(), created: now_ms() };
    become_version(store, &live, &index, source)?;
    index.versions.push(version.clone());
    index.current = version.id;
    write(store, &live.id, "index.json", &index)?;
    Ok(version)
}

/// Make the maquette version `id`.
pub fn switch(store: &Store, project: &str, id: u32) -> Result<Version, String> {
    let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let live = store.load_shared(project)?;
    let mut index = read_index(store, &live.id)?;
    let version = index.versions[find(&index, project, id)?].clone();
    if id != index.current {
        become_version(store, &live, &index, read_version(store, &live.id, id)?)?;
        index.current = id;
        write(store, &live.id, "index.json", &index)?;
    }
    Ok(version)
}

/// Describe version `id` (an empty text clears it).
pub fn describe(store: &Store, project: &str, id: u32, description: &str) -> Result<Version, String> {
    let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let p = store.load_shared(project)?;
    let mut index = read_index(store, &p.id)?;
    let at = find(&index, project, id)?;
    index.versions[at].description = description.trim().to_string();
    write(store, &p.id, "index.json", &index)?;
    Ok(index.versions[at].clone())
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
    fn a_maquette_is_version_1_until_it_has_others() {
        let (dir, store) = demo("first");
        let l = list(&store, "demo").unwrap();
        let first = Version { id: 1, description: String::new(), created: 0 };
        assert_eq!(l, Versions { index: Index { versions: vec![first], current: 1 }, next: 2 });
        assert!(!dir.join("workspace/demo/botgma/versions").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_new_version_from_the_current_one_then_switching_back() {
        let (dir, store) = demo("new");
        set_title(&store, "One");
        let v2 = create(&store, "demo", 1, "  Darker header  ").unwrap();
        assert_eq!((v2.id, v2.description.as_str()), (2, "Darker header"));
        assert!(v2.created > 0);
        assert_eq!(ids(&store), (vec![1, 2], 2, 3));
        // Version 1 is kept as it was; the maquette, now version 2, moves on.
        set_title(&store, "Two");
        assert_eq!(file_title(&store, 1), "One");

        assert_eq!(switch(&store, "demo", 1).unwrap().id, 1);
        assert_eq!(title(&store), "One");
        assert_eq!(file_title(&store, 2), "Two");
        switch(&store, "demo", 2).unwrap();
        assert_eq!(title(&store), "Two");
        // Switching to the current version changes nothing.
        switch(&store, "demo", 2).unwrap();
        assert_eq!((title(&store), ids(&store).1), ("Two".to_string(), 2));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_new_version_from_another_one() {
        let (dir, store) = demo("from");
        set_title(&store, "One");
        create(&store, "demo", 1, "").unwrap();
        set_title(&store, "Two");
        let v3 = create(&store, "demo", 1, "Other menu").unwrap();
        assert_eq!(v3.id, 3);
        assert_eq!(title(&store), "One");
        // The version left keeps its changes.
        assert_eq!(file_title(&store, 2), "Two");
        assert_eq!(ids(&store), (vec![1, 2, 3], 3, 4));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn describe_a_version() {
        let (dir, store) = demo("describe");
        create(&store, "demo", 1, "").unwrap();
        assert_eq!(describe(&store, "demo", 1, "  First try ").unwrap().description, "First try");
        assert_eq!(describe(&store, "demo", 2, "Second").unwrap().description, "Second");
        let l = list(&store, "demo").unwrap();
        let described: Vec<&str> = l.index.versions.iter().map(|v| v.description.as_str()).collect();
        assert_eq!(described, ["First try", "Second"]);
        assert_eq!(describe(&store, "demo", 9, "x").unwrap_err(), "no version 9 of \"demo\"");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn switching_keeps_the_name_and_refuses_a_maquette_changed_meanwhile() {
        let (dir, store) = demo("name");
        create(&store, "demo", 1, "").unwrap();
        let mut p = store.load("demo").unwrap();
        p.name = "Renamed".into();
        store.save(&p).unwrap();
        switch(&store, "demo", 1).unwrap();
        assert_eq!(store.load("demo").unwrap().name, "Renamed");
        // An agent's save between reading the maquette and replacing it: nothing is replaced.
        set_title(&store, "One");
        let live = store.load_shared("demo").unwrap();
        let index = read_index(&store, "demo").unwrap();
        set_title(&store, "By the agent");
        let err = become_version(&store, &live, &index, read_version(&store, "demo", 2).unwrap()).unwrap_err();
        assert!(err.starts_with("the mockup changed meanwhile"));
        assert_eq!(title(&store), "By the agent");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn switching_never_reuses_a_layer_id_and_starts_a_new_undo_history() {
        let (dir, store) = demo("ids");
        create(&store, "demo", 1, "").unwrap();
        // A layer made in version 2 (an annotation may point at it).
        let mut p = store.load("demo").unwrap();
        let made = p.new_id("n");
        store.save(&p).unwrap();
        switch(&store, "demo", 1).unwrap();
        let mut back = store.load("demo").unwrap();
        assert_ne!(back.new_id("n"), made);
        // The undo steps made in version 2 do not apply to version 1.
        assert!(!store.step("demo", true).unwrap());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_lost_or_older_index_loses_no_version() {
        let (dir, store) = demo("lost");
        let versions = dir.join("workspace/demo/botgma/versions");
        set_title(&store, "One");
        create(&store, "demo", 1, "").unwrap();
        set_title(&store, "Two");
        create(&store, "demo", 2, "").unwrap();
        // The index gone: the files left are versions, the maquette a version after them.
        std::fs::remove_file(versions.join("index.json")).unwrap();
        assert_eq!(ids(&store), (vec![1, 2, 3], 3, 4));
        // An index from before current versions (kept versions and a base): the same.
        let older = json!({"versions": [{"id": 1, "name": "Version 1", "created": 5}], "base": 1});
        std::fs::write(versions.join("index.json"), older.to_string()).unwrap();
        let l = list(&store, "demo").unwrap();
        assert_eq!((l.index.versions[0].description.as_str(), l.index.current), ("Version 1", 3));
        // Switching away keeps the maquette in its own file, never over another version's.
        switch(&store, "demo", 1).unwrap();
        assert_eq!((title(&store), file_title(&store, 2), file_title(&store, 3)), ("One".into(), "Two".into(), "Two".into()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unknown_versions_and_maquettes() {
        let (dir, store) = demo("unknown");
        assert_eq!(switch(&store, "demo", 7).unwrap_err(), "no version 7 of \"demo\"");
        assert_eq!(create(&store, "demo", 7, "").unwrap_err(), "no version 7 of \"demo\"");
        assert!(list(&store, "nope").is_err());
        assert!(create(&store, "nope", 1, "").is_err());
        // A version file gone (deleted by hand): an error that names it, and the maquette stays.
        set_title(&store, "One");
        create(&store, "demo", 1, "").unwrap();
        std::fs::remove_file(dir.join("workspace/demo/botgma/versions/1.json")).unwrap();
        assert!(switch(&store, "demo", 1).unwrap_err().starts_with("version 1 of \"demo\" is missing"));
        assert_eq!((title(&store), ids(&store).1), ("One".to_string(), 2));
        let _ = std::fs::remove_dir_all(dir);
    }
}
