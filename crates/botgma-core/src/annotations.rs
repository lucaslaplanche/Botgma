//! Annotations: notes on a maquette, written by the user in the app for the agent to act on, or
//! by the agent (MCP `annotations` add) for the user, who answers them in the app. They live in
//! `<maquette>/annotations.json`; the agent reads them, replies included, with the `annotations`
//! MCP tool and removes each one once it is done. The app can also hand the user's notes to an
//! agent app (a T3 Code thread, a Claude Code or Codex session): each note sent keeps where it
//! went (`sent`). Every version of the maquette shares them; each note says which version it is
//! about (`version`).

use crate::store::{Store, now_ms};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Who wrote a note or a reply.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Author {
    /// The user, in the app (notes saved before authors existed are the user's).
    #[default]
    User,
    /// The agent, through the MCP server.
    Agent,
}

/// An answer to a note: the user's to a proposal of the agent, or the agent's to a question.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Reply {
    pub author: Author,
    pub text: String,
    pub created: u64,
}

/// Where the app sent a note: the agent app that got it, and the thread to open, if the app
/// gives one.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Sent {
    pub app: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Annotation {
    pub id: String,
    #[serde(default)]
    pub author: Author,
    /// The page of a note on a layer or at a spot. A note on the whole maquette has none, except
    /// one written on a whole page before those notes covered the maquette: it keeps that page.
    /// Always written (empty for none): versions that require it can still read the file.
    #[serde(default, serialize_with = "page_or_empty", deserialize_with = "empty_is_none")]
    pub page: Option<String>,
    /// The annotated layer, if the note is about one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_name: Option<String>,
    pub text: String,
    /// Where the pin sits on the canvas (0, 0 for a note on the whole maquette).
    pub x: f64,
    pub y: f64,
    /// A note on the whole maquette: no layer, no pin, listed whatever page is open.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub general: bool,
    /// The version of the maquette it is about (`versions`: 0 the default, 1… an alternative),
    /// the current one when it was written; none for every version (notes written before
    /// versions).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replies: Vec<Reply>,
    pub created: u64,
    /// The agent fixing this note now (`annotations` action=start), until it resolves it: the
    /// app rings its pin while that agent works.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working: Option<String>,
    /// The agent app the user sent this note to from the app, until they edit it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent: Option<Sent>,
}

fn page_or_empty<S: serde::Serializer>(page: &Option<String>, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(page.as_deref().unwrap_or_default())
}

fn empty_is_none<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(Option::<String>::deserialize(d)?.filter(|p| !p.is_empty()))
}

fn path(store: &Store, project: &str) -> PathBuf {
    store.project_dir(project).join("annotations.json")
}

/// Annotations of a maquette, oldest first.
pub fn list(store: &Store, project: &str) -> Vec<Annotation> {
    load(store, project).unwrap_or_default()
}

/// The notes to change: unlike `list`, a file that does not parse (written by a newer version)
/// is an error, so that saving does not replace the notes it holds.
fn load(store: &Store, project: &str) -> Result<Vec<Annotation>, String> {
    match std::fs::read(path(store, project)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("cannot read annotations.json ({e}): update Botgma; nothing changed")),
        Err(_) => Ok(vec![]),
    }
}

fn save(store: &Store, project: &str, list: &[Annotation]) -> Result<(), String> {
    let file = path(store, project);
    if list.is_empty() {
        let _ = std::fs::remove_file(&file);
        return Ok(());
    }
    let body = serde_json::to_vec_pretty(list).map_err(|e| e.to_string())?;
    crate::store::write_atomic(&file, &body)
}

fn trimmed(text: &str, what: &str) -> Result<String, String> {
    match text.trim() {
        "" => Err(format!("{what} needs a text")),
        t => Ok(t.to_string()),
    }
}

/// The next free id (`a1`, `a2`…).
fn next_id(all: &[Annotation]) -> String {
    let n = all
        .iter()
        .filter_map(|a| a.id.strip_prefix('a').and_then(|n| n.parse::<u64>().ok()))
        .max()
        .unwrap_or(0);
    format!("a{}", n + 1)
}

/// Add a note on a layer (`node`) or at a spot (`x` and `y`) of `page`, or on the whole maquette
/// (neither: `page` is ignored), about the current version; returns it with its id.
pub fn add(
    store: &Store,
    project: &str,
    author: Author,
    page: Option<&str>,
    node: Option<(String, String)>,
    text: &str,
    (x, y): (Option<f64>, Option<f64>),
) -> Result<Annotation, String> {
    if x.is_some() != y.is_some() {
        return Err("a note at a spot needs both x and y".into());
    }
    let at = x.zip(y);
    let general = node.is_none() && at.is_none();
    let page = match (general, page) {
        (true, _) => None,
        (false, Some(page)) => Some(page.to_string()),
        (false, None) => return Err("a note on a layer or at a spot needs its page".into()),
    };
    if !store.exists(project) {
        return Err(format!("maquette '{project}' not found"));
    }
    let text = trimmed(text, "an annotation")?;
    let mut all = load(store, project)?;
    let (x, y) = at.unwrap_or_default();
    let (node, node_name) = match node {
        Some((id, name)) => (Some(id), Some(name)),
        None => (None, None),
    };
    // An index that cannot be read leaves the note on every version rather than refusing it.
    let version = crate::versions::list(store, project).ok().map(|v| v.index.current);
    let a = Annotation { id: next_id(&all), author, page, node, node_name, text, x, y, general, version, replies: vec![], created: now_ms(), working: None, sent: None };
    all.push(a.clone());
    save(store, project, &all)?;
    Ok(a)
}

fn change(store: &Store, project: &str, id: &str, edit: impl FnOnce(&mut Annotation)) -> Result<Annotation, String> {
    let mut all = load(store, project)?;
    let a = all.iter_mut().find(|a| a.id == id).ok_or_else(|| format!("annotation '{id}' not found"))?;
    edit(a);
    let updated = a.clone();
    save(store, project, &all)?;
    Ok(updated)
}

/// Change the text of a note (the user edits it in the app); returns the updated note. The new
/// text was sent to no agent app yet.
pub fn update(store: &Store, project: &str, id: &str, text: &str) -> Result<Annotation, String> {
    let text = trimmed(text, "an annotation")?;
    change(store, project, id, |a| {
        a.text = text;
        a.sent = None;
    })
}

/// Move a note to version `version` of the maquette (none: every version); returns it.
pub fn set_version(store: &Store, project: &str, id: &str, version: Option<u32>) -> Result<Annotation, String> {
    if let Some(v) = version {
        let versions = crate::versions::list(store, project)?;
        if !versions.index.versions.iter().any(|x| x.id == v) {
            return Err(format!("no {} of \"{project}\"", crate::versions::label(v)));
        }
    }
    change(store, project, id, |a| a.version = version)
}

/// The notes `ids`, oldest first, or an error naming one that is not there.
pub fn find(store: &Store, project: &str, ids: &[String]) -> Result<Vec<Annotation>, String> {
    let all = load(store, project)?;
    if let Some(id) = ids.iter().find(|id| !all.iter().any(|a| &a.id == *id)) {
        return Err(format!("annotation '{id}' not found"));
    }
    Ok(all.into_iter().filter(|a| ids.contains(&a.id)).collect())
}

/// The notes `sent`, as they were sent, went to the agent app `app` (`link`: its thread). A note
/// edited meanwhile is left unmarked: its new text did not go. Returns the notes marked.
pub fn mark_sent(store: &Store, project: &str, sent: &[Annotation], app: &str, link: Option<&str>) -> Result<Vec<Annotation>, String> {
    let mut all = load(store, project)?;
    let mark = Sent { app: app.to_string(), link: link.map(str::to_string) };
    let went = |a: &Annotation| sent.iter().any(|s| s.id == a.id && s.text == a.text);
    let mut marked = vec![];
    for a in all.iter_mut().filter(|a| went(a)) {
        a.sent = Some(mark.clone());
        marked.push(a.clone());
    }
    save(store, project, &all)?;
    Ok(marked)
}

/// Answer a note: the user in the app, the agent through MCP. Returns the note with its replies.
/// An agent's answer (a question, a note it cannot do) ends its work on the note.
pub fn reply(store: &Store, project: &str, id: &str, author: Author, text: &str) -> Result<Annotation, String> {
    let text = trimmed(text, "a reply")?;
    change(store, project, id, |a| {
        a.replies.push(Reply { author, text, created: now_ms() });
        if author == Author::Agent {
            a.working = None;
        }
    })
}

/// The agent `agent` starts fixing the notes `ids` (one at a time, usually): they are marked as
/// its work in progress, and no other note is. Returns how many notes are marked.
pub fn start(store: &Store, project: &str, ids: &[String], agent: &str) -> Result<usize, String> {
    let mut all = load(store, project)?;
    if let Some(id) = ids.iter().find(|id| !all.iter().any(|a| &a.id == *id)) {
        return Err(format!("annotation '{id}' not found"));
    }
    for a in &mut all {
        a.working = ids.contains(&a.id).then(|| agent.to_string());
    }
    save(store, project, &all)?;
    Ok(all.iter().filter(|a| a.working.is_some()).count())
}

/// Remove notes (once fixed, or dismissed by the user). Returns the notes removed, as they were
/// (for the app's Undo).
pub fn remove(store: &Store, project: &str, ids: &[String]) -> Result<Vec<Annotation>, String> {
    let (gone, kept): (Vec<_>, Vec<_>) = load(store, project)?.into_iter().partition(|a| ids.contains(&a.id));
    save(store, project, &kept)?;
    Ok(gone)
}

/// Put back notes just removed (the app's Undo), as they were: author, place, replies and their
/// rank among the others (oldest first). A note keeps its id unless another note took it
/// meanwhile. Returns them with their ids.
pub fn restore(store: &Store, project: &str, notes: &[Annotation]) -> Result<Vec<Annotation>, String> {
    if !store.exists(project) {
        return Err(format!("maquette '{project}' not found"));
    }
    let mut all = load(store, project)?;
    let mut back = Vec::with_capacity(notes.len());
    for n in notes {
        let mut n = n.clone();
        n.text = trimmed(&n.text, "an annotation")?;
        // The notes come from the page: keep them in a shape `add` would make.
        if n.general {
            (n.node, n.node_name, n.x, n.y) = (None, None, 0.0, 0.0);
        } else if n.page.is_none() {
            return Err(format!("annotation '{}' has no page", n.id));
        }
        if all.iter().any(|a| a.id == n.id) {
            n.id = next_id(&all);
        }
        all.push(n.clone());
        back.push(n);
    }
    all.sort_by_key(|a| a.created);
    save(store, project, &all)?;
    Ok(back)
}

/// Last change of a maquette's annotations (0 when it has none), to refresh the viewer.
pub fn stamp(store: &Store, project: &str) -> u128 {
    crate::store::mtime(&path(store, project))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo(name: &str) -> (PathBuf, Store) {
        let dir = std::env::temp_dir().join(format!("botgma-annotations-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        store.write(&crate::store::Project::new("demo", "Demo")).unwrap();
        (dir, store)
    }

    #[test]
    fn a_note_is_about_the_version_it_was_written_on() {
        let (dir, store) = demo("versions");
        let first = add(&store, "demo", Author::User, None, None, "Calmer colors", (None, None)).unwrap();
        assert_eq!(first.version, Some(crate::versions::DEFAULT));
        crate::versions::create(&store, "demo", crate::versions::DEFAULT, "Bolder").unwrap();
        let second = add(&store, "demo", Author::Agent, None, None, "Proposal: bolder titles", (None, None)).unwrap();
        assert_eq!(second.version, Some(1));
        // Moved to another version, or to every version.
        assert_eq!(set_version(&store, "demo", "a2", Some(0)).unwrap().version, Some(0));
        assert_eq!(set_version(&store, "demo", "a1", None).unwrap().version, None);
        assert_eq!(set_version(&store, "demo", "a1", Some(4)).unwrap_err(), "no alternative 4 of \"demo\"");
        assert!(set_version(&store, "demo", "a9", None).is_err());
        // Every version is written but none: the field stays out, as in older files.
        let saved = std::fs::read_to_string(dir.join("workspace/demo/annotations.json")).unwrap();
        assert_eq!(saved.matches("\"version\"").count(), 1, "{saved}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn add_list_remove() {
        let (dir, store) = demo("add");
        let a = add(&store, "demo", Author::User, Some("p4"), Some(("n12".into(), "Button".into())), "Make it red", (Some(10.0), Some(20.0))).unwrap();
        let b = add(&store, "demo", Author::User, Some("p4"), None, "More spacing here", (Some(0.0), Some(0.0))).unwrap();
        assert_eq!((a.id.as_str(), b.id.as_str()), ("a1", "a2"));
        assert!(!a.general && !b.general);
        assert_eq!(b.page.as_deref(), Some("p4"));
        assert!(add(&store, "demo", Author::User, Some("p4"), None, "  ", (None, None)).is_err());
        assert!(add(&store, "demo", Author::User, Some("p4"), None, "Half a spot", (Some(1.0), None)).is_err());
        assert!(add(&store, "demo", Author::User, None, None, "A spot on no page", (Some(1.0), Some(2.0))).unwrap_err().contains("needs its page"));
        assert_eq!(list(&store, "demo").len(), 2);
        let edited = update(&store, "demo", "a2", " Even more spacing ").unwrap();
        assert_eq!((edited.text.as_str(), edited.x), ("Even more spacing", 0.0));
        assert!(update(&store, "demo", "a2", " ").is_err());
        assert!(update(&store, "demo", "a9", "x").is_err());
        let b = edited;
        assert_eq!(remove(&store, "demo", &["a1".into()]).unwrap(), vec![a]);
        assert_eq!(list(&store, "demo"), vec![b]);
        assert_eq!(remove(&store, "demo", &["a2".into(), "a9".into()]).unwrap().len(), 1);
        assert!(!dir.join("workspace/demo/annotations.json").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_note_on_the_whole_maquette() {
        let (dir, store) = demo("global");
        // The page it was written from does not matter: it covers every page.
        let a = add(&store, "demo", Author::User, Some("p4"), None, "Darker overall", (None, None)).unwrap();
        assert!(a.general && a.node.is_none() && a.page.is_none());
        let saved = std::fs::read_to_string(dir.join("workspace/demo/annotations.json")).unwrap();
        assert!(saved.contains("\"general\": true"), "{saved}");
        // Its page is written empty: versions that require a page still read the file.
        let raw: serde_json::Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(raw[0]["page"], "");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_from_a_newer_version_is_not_overwritten() {
        let (dir, store) = demo("newer");
        let file = dir.join("workspace/demo/annotations.json");
        let newer = r#"[{"id":"a1","page":"p4","text":"x","x":1,"y":2,"created":3,"author":"someone-new"}]"#;
        std::fs::write(&file, newer).unwrap();
        assert!(list(&store, "demo").is_empty());
        let err = add(&store, "demo", Author::User, None, None, "Mine", (None, None)).unwrap_err();
        assert!(err.contains("cannot read annotations.json"), "{err}");
        assert!(remove(&store, "demo", &["a1".into()]).is_err() && reply(&store, "demo", "a1", Author::User, "y").is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), newer);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn older_notes_are_the_users_and_page_notes_cover_the_maquette() {
        let (dir, store) = demo("older");
        let file = dir.join("workspace/demo/annotations.json");
        std::fs::write(
            &file,
            r#"[{"id":"a1","page":"p4","text":"Pinned","x":1,"y":2,"created":3},
                {"id":"a2","page":"p4","text":"On the page","x":0,"y":0,"general":true,"created":4}]"#,
        )
        .unwrap();
        let old = list(&store, "demo");
        assert_eq!(old.len(), 2);
        assert!(old.iter().all(|a| a.author == Author::User && a.replies.is_empty()));
        assert!(!old[0].general && old[1].general);
        // Nothing is lost: the page stays, and the next save writes the new fields.
        assert_eq!(old[1].page.as_deref(), Some("p4"));
        reply(&store, "demo", "a1", Author::Agent, "Done?").unwrap();
        let saved = std::fs::read_to_string(&file).unwrap();
        assert!(saved.contains("\"author\": \"user\"") && saved.contains("\"general\": true"), "{saved}");
        assert_eq!(list(&store, "demo")[1], old[1]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_user_replies_to_the_agent() {
        let (dir, store) = demo("reply");
        let a = add(&store, "demo", Author::Agent, None, None, "Proposal: a darker header", (None, None)).unwrap();
        assert_eq!(a.author, Author::Agent);
        let a = reply(&store, "demo", "a1", Author::User, " Yes, and bigger ").unwrap();
        let a = reply(&store, "demo", &a.id, Author::Agent, "How much bigger?").unwrap();
        let said: Vec<(Author, &str)> = a.replies.iter().map(|r| (r.author, r.text.as_str())).collect();
        assert_eq!(said, [(Author::User, "Yes, and bigger"), (Author::Agent, "How much bigger?")]);
        assert_eq!(list(&store, "demo"), vec![a]);
        assert!(reply(&store, "demo", "a1", Author::User, "  ").is_err());
        assert!(reply(&store, "demo", "a7", Author::User, "Hi").is_err());
        let saved = std::fs::read_to_string(dir.join("workspace/demo/annotations.json")).unwrap();
        assert!(saved.contains("\"author\": \"agent\""), "{saved}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn undo_puts_notes_back_as_they_were() {
        let (dir, store) = demo("restore");
        add(&store, "demo", Author::User, Some("p4"), None, "Mine", (Some(1.0), Some(2.0))).unwrap();
        add(&store, "demo", Author::Agent, None, None, "Proposal", (None, None)).unwrap();
        reply(&store, "demo", "a2", Author::User, "No thanks").unwrap();
        let gone = remove(&store, "demo", &["a2".into()]).unwrap().remove(0);
        assert_eq!((gone.author, gone.replies.len()), (Author::Agent, 1));
        // Its id is free again: it keeps it.
        assert_eq!(restore(&store, "demo", std::slice::from_ref(&gone)).unwrap(), vec![gone.clone()]);
        assert_eq!(list(&store, "demo")[1], gone);
        // Its id was taken meanwhile: it gets the next one, the rest unchanged.
        remove(&store, "demo", &["a2".into()]).unwrap();
        add(&store, "demo", Author::User, None, None, "Newer", (None, None)).unwrap();
        let back = restore(&store, "demo", std::slice::from_ref(&gone)).unwrap();
        assert_eq!(back[0].id, "a3");
        assert_eq!(Annotation { id: "a2".into(), ..back[0].clone() }, gone);
        assert!(restore(&store, "demo", &[Annotation { text: " ".into(), ..gone.clone() }]).is_err());
        assert!(restore(&store, "nope", std::slice::from_ref(&gone)).is_err());
        // Notes from the page take the shape `add` gives them.
        let pinned = Annotation { general: false, page: None, ..gone.clone() };
        assert!(restore(&store, "demo", &[pinned]).unwrap_err().contains("has no page"));
        let odd = Annotation { node: Some("n1".into()), x: 5.0, ..gone };
        let fixed = &restore(&store, "demo", &[odd]).unwrap()[0];
        assert!(fixed.general && fixed.node.is_none() && fixed.x == 0.0);
        remove(&store, "demo", std::slice::from_ref(&fixed.id)).unwrap();
        let ids: Vec<String> = list(&store, "demo").into_iter().map(|a| a.id).collect();
        assert_eq!(ids, ["a1", "a3", "a2"], "back at its rank, before the newer note");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_agent_marks_the_note_it_is_fixing() {
        let (dir, store) = demo("working");
        add(&store, "demo", Author::User, None, None, "Bigger title", (None, None)).unwrap();
        add(&store, "demo", Author::User, None, None, "More air", (None, None)).unwrap();
        assert_eq!(start(&store, "demo", &["a1".into()], "Gemini").unwrap(), 1);
        let working = |store: &Store| list(store, "demo").into_iter().map(|a| a.working).collect::<Vec<_>>();
        assert_eq!(working(&store), [Some("Gemini".to_string()), None]);
        // The next note: the previous one is no longer in progress.
        start(&store, "demo", &["a2".into()], "Gemini").unwrap();
        assert_eq!(working(&store), [None, Some("Gemini".to_string())]);
        assert!(start(&store, "demo", &["a9".into()], "Gemini").is_err());
        assert_eq!(start(&store, "demo", &["a1".into(), "a1".into()], "Gemini").unwrap(), 1);
        // The agent answers instead (a question): it is no longer on it.
        reply(&store, "demo", "a1", Author::Agent, "Which title?").unwrap();
        assert_eq!(working(&store), [None, None]);
        // Not written for a note nobody works on: older versions read the file as before.
        start(&store, "demo", &[], "Gemini").unwrap();
        let saved = std::fs::read_to_string(dir.join("workspace/demo/annotations.json")).unwrap();
        assert!(!saved.contains("working"), "{saved}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn notes_sent_to_an_agent_app_until_edited() {
        let (dir, store) = demo("sent");
        add(&store, "demo", Author::User, None, None, "Bigger title", (None, None)).unwrap();
        add(&store, "demo", Author::User, None, None, "More air", (None, None)).unwrap();
        assert!(find(&store, "demo", &["a1".into(), "a9".into()]).unwrap_err().contains("'a9'"));
        let found: Vec<String> = find(&store, "demo", &["a2".into(), "a1".into()]).unwrap().into_iter().map(|a| a.text).collect();
        assert_eq!(found, ["Bigger title", "More air"], "oldest first");
        let link = "t3code://threads/env/t1";
        let as_sent = find(&store, "demo", &["a1".into(), "a2".into()]).unwrap();
        // a1 is edited while it is being sent: only a2 went as it is now.
        update(&store, "demo", "a1", "Bigger title, bold").unwrap();
        let sent = mark_sent(&store, "demo", &as_sent, "T3 Code", Some(link)).unwrap();
        assert_eq!(sent.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["a2"]);
        let all = list(&store, "demo");
        assert!(all[0].sent.is_none());
        let s = all[1].sent.clone().unwrap();
        assert_eq!((s.app.as_str(), s.link.as_deref()), ("T3 Code", Some(link)));
        // A reply keeps it; an edit is a new request, not sent yet.
        reply(&store, "demo", "a2", Author::User, "Even more").unwrap();
        assert!(list(&store, "demo")[1].sent.is_some());
        update(&store, "demo", "a2", "Much more air").unwrap();
        assert!(list(&store, "demo")[1].sent.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
