//! Annotations: notes on a maquette, written by the user in the app for the agent to act on, or
//! by the agent (MCP `annotations` add) for the user, who answers them in the app. They live in
//! `<maquette>/annotations.json`; the agent reads them, replies included, with the `annotations`
//! MCP tool and resolves each one once it is done: a resolved note moves to
//! `<maquette>/annotations-done.json`, where the app lists it and the user can reopen it (older
//! versions never read that file: to them a resolved note is gone, as it always was). The app can also hand the user's notes to an
//! agent app (a T3 Code thread, a Claude Code or Codex session): each note sent keeps where it
//! went (`sent`). Every version of the maquette shares them; each note says which version it is
//! about (`version`).

use crate::store::{Store, next_id, now_ms};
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
    /// When its text last changed, if it did: a new request to the agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited: Option<u64>,
    /// The agent app whose thread got this reply of the user's from the app, until it is edited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent: Option<String>,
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
    /// When its text last changed, if it did: a new request to the agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited: Option<u64>,
    /// The T3 Code thread the conversation about this note goes on in: the one the app sent it
    /// to, or the one of the agent that last added or answered it. The user's replies go there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
}

/// A note an agent resolved, kept for the user to find again and reopen.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Resolved {
    #[serde(flatten)]
    pub note: Annotation,
    /// When it was resolved (ms).
    pub resolved: u64,
    /// The agent that resolved it, when it said its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

/// Resolved notes kept: past that, the oldest go.
const DONE_KEPT: usize = 100;

fn page_or_empty<S: serde::Serializer>(page: &Option<String>, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(page.as_deref().unwrap_or_default())
}

fn empty_is_none<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(Option::<String>::deserialize(d)?.filter(|p| !p.is_empty()))
}

const FILE: &str = "annotations.json";
const DONE_FILE: &str = "annotations-done.json";

fn path(store: &Store, project: &str) -> PathBuf {
    store.project_dir(project).join(FILE)
}

fn done_path(store: &Store, project: &str) -> PathBuf {
    store.project_dir(project).join(DONE_FILE)
}

/// Annotations of a maquette, oldest first.
pub fn list(store: &Store, project: &str) -> Vec<Annotation> {
    load(store, project).unwrap_or_default()
}

/// The notes to change: unlike `list`, a file that does not parse (written by a newer version)
/// is an error, so that saving does not replace the notes it holds.
pub(crate) fn load(store: &Store, project: &str) -> Result<Vec<Annotation>, String> {
    match std::fs::read(path(store, project)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("cannot read annotations.json ({e}): update Botgma; nothing changed")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(format!("cannot read annotations.json ({e}): nothing changed")),
    }
}

/// The resolved notes of a maquette, newest first.
pub fn done(store: &Store, project: &str) -> Vec<Resolved> {
    let mut done = load_done(store, project).unwrap_or_default();
    done.reverse();
    done
}

fn load_done(store: &Store, project: &str) -> Result<Vec<Resolved>, String> {
    match std::fs::read(done_path(store, project)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("cannot read annotations-done.json ({e}): update Botgma; nothing changed")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(format!("cannot read annotations-done.json ({e}): nothing changed")),
    }
}

fn save_done(store: &Store, project: &str, done: &[Resolved]) -> Result<(), String> {
    let file = done_path(store, project);
    if done.is_empty() {
        let _ = std::fs::remove_file(&file);
        return Ok(());
    }
    crate::store::write_atomic(&file, &crate::store::pretty(done)?)
}

/// Change the notes as one step: under the maquette's lock (the app and agents' MCP servers
/// change them from separate processes), read them, apply `f`, save them. Nothing is saved when
/// `f` fails.
fn edit<T>(store: &Store, project: &str, f: impl FnOnce(&mut Vec<Annotation>) -> Result<T, String>) -> Result<T, String> {
    let _lock = store.lock(project)?;
    let mut all = load(store, project)?;
    let out = f(&mut all)?;
    save(store, project, &all)?;
    Ok(out)
}

pub(crate) fn save(store: &Store, project: &str, list: &[Annotation]) -> Result<(), String> {
    let file = path(store, project);
    if list.is_empty() {
        let _ = std::fs::remove_file(&file);
        return Ok(());
    }
    crate::store::write_atomic(&file, &crate::store::pretty(list)?)
}

fn trimmed(text: &str, what: &str) -> Result<String, String> {
    match text.trim() {
        "" => Err(format!("{what} needs a text")),
        t => Ok(t.to_string()),
    }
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
    let (x, y) = at.unwrap_or_default();
    let (node, node_name) = match node {
        Some((id, name)) => (Some(id), Some(name)),
        None => (None, None),
    };
    // An index that cannot be read leaves the note on every version rather than refusing it.
    let version = crate::versions::list(store, project).ok().map(|v| v.index.current);
    edit(store, project, |all| {
        let a = Annotation { id: new_id(all, &load_done(store, project).unwrap_or_default()), author, page, node, node_name, text, x, y, general, version, replies: vec![], created: now_ms(), working: None, sent: None, edited: None, thread: None };
        all.push(a.clone());
        Ok(a)
    })
}

fn change(store: &Store, project: &str, id: &str, f: impl FnOnce(&mut Annotation)) -> Result<Annotation, String> {
    edit(store, project, |all| {
        let a = all.iter_mut().find(|a| a.id == id).ok_or_else(|| format!("annotation '{id}' not found"))?;
        f(a);
        Ok(a.clone())
    })
}

/// Change the text of a note (the user edits it in the app); returns the updated note. The new
/// text was sent to no agent app yet.
pub fn update(store: &Store, project: &str, id: &str, text: &str) -> Result<Annotation, String> {
    let text = trimmed(text, "an annotation")?;
    change(store, project, id, |a| {
        a.text = text;
        a.sent = None;
        a.edited = Some(now_ms());
    })
}


/// The notes `ids`, oldest first, or an error naming one that is not there.
pub fn find(store: &Store, project: &str, ids: &[String]) -> Result<Vec<Annotation>, String> {
    let all = load(store, project)?;
    if let Some(id) = ids.iter().find(|id| !all.iter().any(|a| &a.id == *id)) {
        return Err(format!("annotation '{id}' not found"));
    }
    Ok(all.into_iter().filter(|a| ids.contains(&a.id)).collect())
}

/// The notes `sent`, as they were sent, went to the agent app `app` (`link`: its thread to open,
/// `thread`: its T3 Code thread id). A note edited meanwhile is left unmarked: its new text did
/// not go. Returns the notes marked.
pub fn mark_sent(store: &Store, project: &str, sent: &[Annotation], app: &str, link: Option<&str>, thread: Option<&str>) -> Result<Vec<Annotation>, String> {
    let mark = Sent { app: app.to_string(), link: link.map(str::to_string) };
    let went = |a: &Annotation| sent.iter().any(|s| s.id == a.id && s.text == a.text);
    edit(store, project, |all| {
        let mut marked = vec![];
        for a in all.iter_mut().filter(|a| went(a)) {
            a.sent = Some(mark.clone());
            // Sent to an app without threads, it has none any more: replies no longer go to
            // a thread it was sent to before.
            a.thread = thread.map(str::to_string);
            marked.push(a.clone());
        }
        Ok(marked)
    })
}

/// Answer a note: the user in the app, the agent through MCP. Returns the note with its replies.
/// An agent's answer (a question, a note it cannot do) ends its work on the note.
pub fn reply(store: &Store, project: &str, id: &str, author: Author, text: &str) -> Result<Annotation, String> {
    let text = trimmed(text, "a reply")?;
    change(store, project, id, |a| {
        // Later than the last reply, even within the same millisecond: a reply's time is its id.
        let created = now_ms().max(a.replies.last().map_or(0, |r| r.created + 1));
        a.replies.push(Reply { author, text, created, edited: None, sent: None });
        if author == Author::Agent {
            a.working = None;
        }
    })
}

/// Change the text of the user's reply to the note `id` written at `created` (a reply's time,
/// unique within its note, is its id); the agent's replies are its own. Returns the note with
/// its replies.
pub fn update_reply(store: &Store, project: &str, id: &str, created: u64, text: &str) -> Result<Annotation, String> {
    let text = trimmed(text, "a reply")?;
    own_reply(store, project, id, created, |replies, at| {
        replies[at].text = text;
        replies[at].edited = Some(now_ms());
        replies[at].sent = None;
    })
}

/// The conversation about note `id` goes on in the T3 Code thread `thread` (an agent in that
/// thread added or answered it). Returns the note.
pub fn set_thread(store: &Store, project: &str, id: &str, thread: &str) -> Result<Annotation, String> {
    change(store, project, id, |a| a.thread = Some(thread.to_string()))
}

/// The user's reply `reply` to note `id`, as it was sent, went to the thread of the agent app
/// `app`. A reply edited or deleted meanwhile is left unmarked. Returns the note.
pub fn mark_reply_sent(store: &Store, project: &str, id: &str, reply: &Reply, app: &str) -> Result<Annotation, String> {
    change(store, project, id, |a| {
        if let Some(r) = a.replies.iter_mut().find(|r| r.created == reply.created && r.text == reply.text) {
            r.sent = Some(app.to_string());
        }
    })
}

/// Delete the user's reply to the note `id` written at `created`. Returns the note with the
/// replies left.
pub fn remove_reply(store: &Store, project: &str, id: &str, created: u64) -> Result<Annotation, String> {
    own_reply(store, project, id, created, |replies, at| {
        replies.remove(at);
    })
}

/// Put back a reply of the user just deleted (the app's Undo), among the others by its time.
/// Returns the note with its replies.
pub fn restore_reply(store: &Store, project: &str, id: &str, reply: Reply) -> Result<Annotation, String> {
    if reply.author != Author::User {
        return Err("only the user's own replies can change".into());
    }
    change(store, project, id, |a| {
        // Its time is its id in the note: restored twice (two Undo), it is there once.
        if a.replies.iter().any(|r| r.created == reply.created) {
            return;
        }
        let at = a.replies.iter().position(|r| r.created > reply.created).unwrap_or(a.replies.len());
        a.replies.insert(at, reply);
    })
}

/// Apply `f` to the replies of note `id` and the rank of the one written at `created`, once it
/// is checked to be the user's.
fn own_reply(store: &Store, project: &str, id: &str, created: u64, f: impl FnOnce(&mut Vec<Reply>, usize)) -> Result<Annotation, String> {
    edit(store, project, |all| {
        let a = all.iter_mut().find(|a| a.id == id).ok_or_else(|| format!("annotation '{id}' not found"))?;
        match a.replies.iter().position(|r| r.created == created) {
            None => return Err(format!("annotation '{id}' has no reply written at {created}")),
            Some(at) if a.replies[at].author != Author::User => return Err("only the user's own replies can change".into()),
            Some(at) => f(&mut a.replies, at),
        }
        Ok(a.clone())
    })
}

/// The agent `agent` starts fixing the notes `ids` (one at a time, usually): they are marked as
/// its work in progress, and no other note is. Returns how many notes are marked.
pub fn start(store: &Store, project: &str, ids: &[String], agent: &str) -> Result<usize, String> {
    edit(store, project, |all| {
        if let Some(id) = ids.iter().find(|id| !all.iter().any(|a| &a.id == *id)) {
            return Err(format!("annotation '{id}' not found"));
        }
        for a in all.iter_mut() {
            a.working = ids.contains(&a.id).then(|| agent.to_string());
        }
        Ok(all.iter().filter(|a| a.working.is_some()).count())
    })
}

/// An agent fixed the notes `ids`: they leave the open notes for the resolved ones, with when
/// and by whom (`by`). Ids not found are left out. Returns the notes resolved.
pub fn resolve(store: &Store, project: &str, ids: &[String], by: Option<&str>) -> Result<Vec<Annotation>, String> {
    let _lock = store.lock(project)?;
    let all = load(store, project)?;
    let mut done = load_done(store, project)?;
    let (gone, kept): (Vec<Annotation>, Vec<Annotation>) = all.into_iter().partition(|a| ids.contains(&a.id));
    if gone.is_empty() {
        return Ok(gone);
    }
    let at = now_ms();
    done.extend(gone.iter().map(|n| Resolved { note: Annotation { working: None, ..n.clone() }, resolved: at, by: by.map(str::to_string) }));
    let past = done.len().saturating_sub(DONE_KEPT);
    done.drain(..past);
    // Kept as resolved before it leaves the open notes: a failure between the two leaves it in
    // both lists, never in none.
    save_done(store, project, &done)?;
    save(store, project, &kept)?;
    Ok(gone)
}

/// The user reopens resolved note `id`: back among the open notes, as an edit the agents hear
/// of. Returns it (with a new id if another note took its own).
pub fn reopen(store: &Store, project: &str, id: &str) -> Result<Annotation, String> {
    let _lock = store.lock(project)?;
    let mut done = load_done(store, project)?;
    let at = done.iter().position(|d| d.note.id == id).ok_or_else(|| format!("resolved annotation '{id}' not found"))?;
    let mut all = load(store, project)?;
    let mut n = done.remove(at).note;
    if all.iter().any(|a| a.id == n.id) {
        n.id = new_id(&all, &done);
    }
    n.edited = Some(now_ms());
    all.push(n.clone());
    oldest_first(&mut all);
    // Open again before it leaves the resolved ones: never in neither list.
    save(store, project, &all)?;
    save_done(store, project, &done)?;
    Ok(n)
}

/// The id of a new note: past those of the open and the resolved notes, so that an agent's
/// `resolve` or `reply` on a note resolved meanwhile never reaches a newer one.
fn new_id(open: &[Annotation], done: &[Resolved]) -> String {
    next_id('a', open.iter().map(|a| a.id.as_str()).chain(done.iter().map(|d| d.note.id.as_str())))
}

/// Oldest first, as `add` writes them; notes written in the same millisecond by their number.
fn oldest_first(notes: &mut [Annotation]) {
    notes.sort_by_key(|a| (a.created, a.id.strip_prefix('a').and_then(|n| n.parse::<u64>().ok())));
}

/// Remove notes (dismissed by the user). Returns the notes removed, as they were
/// (for the app's Undo).
pub fn remove(store: &Store, project: &str, ids: &[String]) -> Result<Vec<Annotation>, String> {
    edit(store, project, |all| {
        let (gone, kept) = std::mem::take(all).into_iter().partition(|a| ids.contains(&a.id));
        *all = kept;
        Ok(gone)
    })
}

/// Put back notes just removed (the app's Undo), as they were: author, place, replies and their
/// rank among the others (oldest first). A note keeps its id unless another note took it
/// meanwhile. Returns them with their ids.
pub fn restore(store: &Store, project: &str, notes: &[Annotation]) -> Result<Vec<Annotation>, String> {
    if !store.exists(project) {
        return Err(format!("maquette '{project}' not found"));
    }
    edit(store, project, |all| {
        let done = load_done(store, project).unwrap_or_default();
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
                n.id = new_id(all, &done);
            }
            all.push(n.clone());
            back.push(n);
        }
        oldest_first(all);
        Ok(back)
    })
}

/// Notes about version `a` become about `b`, and the other way round (`versions::set_default`,
/// which `load`s them before it changes anything).
pub(crate) fn swap_versions(store: &Store, project: &str, mut all: Vec<Annotation>, a: u32, b: u32) -> Result<(), String> {
    // Untouched notes keep their file, so the viewer does not reload them.
    let swap = |v: Option<u32>| v.map(|v| if v == a { b } else if v == b { a } else { v });
    let mut done = load_done(store, project)?;
    if done.iter().any(|d| d.note.version == Some(a) || d.note.version == Some(b)) {
        for d in &mut done {
            d.note.version = swap(d.note.version);
        }
        save_done(store, project, &done)?;
    }
    if !all.iter().any(|n| n.version == Some(a) || n.version == Some(b)) {
        return Ok(());
    }
    for n in &mut all {
        n.version = swap(n.version);
    }
    save(store, project, &all)
}

/// Notes and replies the user wrote or edited after `since` (the time, in ms, of the last one an
/// agent read): how many, and the time of the newest, to count from next. Notes sent to an
/// agent app's thread are that thread's: not counted.
pub fn from_user_since(store: &Store, project: &str, since: u64) -> (usize, u64) {
    let notes = list(store, project);
    let at = |created: u64, edited: Option<u64>| edited.map_or(created, |e| e.max(created));
    let times = notes.iter().filter(|n| n.sent.is_none()).flat_map(|n| {
        std::iter::once((n.author, at(n.created, n.edited))).chain(n.replies.iter().map(|r| (r.author, at(r.created, r.edited))))
    });
    let new: Vec<u64> = times.filter(|&(author, created)| author == Author::User && created > since).map(|(_, created)| created).collect();
    (new.len(), new.iter().copied().max().unwrap_or(since))
}

/// An agent listed the notes of `project`: the time of the user's newest, kept for the Stop
/// hook ([`read_mark`]) and returned.
pub fn mark_read(store: &Store, project: &str) -> u64 {
    let (_, newest) = from_user_since(store, project, 0);
    let _ = std::fs::create_dir_all(store.sessions_dir());
    // Whole or not at all: the Stop hook reads it from another process.
    let _ = crate::store::write_atomic(&read_mark_path(store, project), newest.to_string().as_bytes());
    newest
}

/// The time of the user's newest note when an agent last listed the notes of `project`.
pub fn read_mark(store: &Store, project: &str) -> Option<u64> {
    std::fs::read_to_string(read_mark_path(store, project)).ok()?.trim().parse().ok()
}

fn read_mark_path(store: &Store, project: &str) -> PathBuf {
    store.sessions_dir().join(format!("read-{project}"))
}

/// Last change of the annotations of the maquette in folder `dir` (0 when it has none), to
/// refresh the viewer.
pub(crate) fn stamp(dir: &std::path::Path) -> u128 {
    crate::store::mtime(&dir.join(FILE)).max(crate::store::mtime(&dir.join(DONE_FILE)))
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
        // A note keeps its version: editing its text does not move it.
        assert_eq!(update(&store, "demo", "a1", "Calmer colors, please").unwrap().version, Some(crate::versions::DEFAULT));
        // An older note, about every version, stays so when edited: the field stays out.
        let file = dir.join("workspace/demo/annotations.json");
        std::fs::write(&file, r#"[{"id":"a1","author":"user","text":"Older","x":0,"y":0,"general":true,"created":1}]"#).unwrap();
        assert_eq!(update(&store, "demo", "a1", "Older, edited").unwrap().version, None);
        assert!(!std::fs::read_to_string(&file).unwrap().contains("\"version\""));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_resolved_note_is_kept_and_can_be_reopened() {
        let (dir, store) = demo("done");
        // Written in the same millisecond, as on a fast machine: their order is their number.
        std::fs::write(
            dir.join("workspace/demo/annotations.json"),
            r#"[{"id":"a1","author":"user","text":"Bigger title","x":0,"y":0,"general":true,"created":1},
                {"id":"a2","author":"user","text":"Calmer colors","x":0,"y":0,"general":true,"created":1}]"#,
        )
        .unwrap();
        start(&store, "demo", &["a1".into()], "Claude Code").unwrap();
        let gone = resolve(&store, "demo", &["a1".into(), "a9".into()], Some("Claude Code")).unwrap();
        assert_eq!(gone.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["a1"]);
        // Gone from the open notes (agents and older apps read only those), kept as resolved.
        assert_eq!(list(&store, "demo").iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["a2"]);
        let done = done(&store, "demo");
        assert_eq!((done.len(), done[0].note.id.as_str(), done[0].by.as_deref(), done[0].note.working.as_deref()), (1, "a1", Some("Claude Code"), None));
        // Reopened: open again, as an edit agents hear of, and no longer resolved.
        let since = from_user_since(&store, "demo", 0).1;
        let back = reopen(&store, "demo", "a1").unwrap();
        assert_eq!((back.id.as_str(), back.text.as_str()), ("a1", "Bigger title"));
        assert_eq!(list(&store, "demo").iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["a1", "a2"]);
        assert_eq!(from_user_since(&store, "demo", since).0, 1);
        assert!(super::done(&store, "demo").is_empty() && !dir.join("workspace/demo/annotations-done.json").exists());
        assert!(reopen(&store, "demo", "a1").unwrap_err().contains("not found"));
        // A note reopened whose id another note took meanwhile gets a new one.
        // (Only notes written by older versions, which numbered new notes from the open ones.)
        resolve(&store, "demo", &["a2".into()], None).unwrap();
        let open = dir.join("workspace/demo/annotations.json");
        std::fs::write(&open, std::fs::read_to_string(&open).unwrap().replace(r#""a1""#, r#""a2""#)).unwrap();
        assert_eq!(reopen(&store, "demo", "a2").unwrap().id, "a3");
        // Only the last ones are kept.
        for i in 0..DONE_KEPT + 2 {
            let n = add(&store, "demo", Author::User, None, None, &format!("Note {i}"), (None, None)).unwrap();
            resolve(&store, "demo", &[n.id], None).unwrap();
        }
        let done = super::done(&store, "demo");
        assert_eq!((done.len(), done[0].note.text.as_str()), (DONE_KEPT, format!("Note {}", DONE_KEPT + 1).as_str()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_new_note_never_takes_the_id_of_a_resolved_one() {
        let (dir, store) = demo("new-id");
        for text in ["One", "Two", "Three"] {
            add(&store, "demo", Author::User, None, None, text, (None, None)).unwrap();
        }
        // The newest notes resolved: an agent that still holds "a3" must not reach a new note.
        resolve(&store, "demo", &["a2".into(), "a3".into()], None).unwrap();
        assert_eq!(add(&store, "demo", Author::User, None, None, "Four", (None, None)).unwrap().id, "a4");
        assert!(resolve(&store, "demo", &["a3".into()], None).unwrap().is_empty());
        // A note put back whose id is taken is numbered past the resolved ones too.
        let gone = remove(&store, "demo", &["a4".into()]).unwrap();
        assert_eq!(add(&store, "demo", Author::Agent, None, None, "Five", (None, None)).unwrap().id, "a4");
        assert_eq!(restore(&store, "demo", &gone).unwrap()[0].id, "a5");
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
    fn the_user_edits_and_deletes_their_own_replies() {
        let (dir, store) = demo("own-replies");
        add(&store, "demo", Author::Agent, None, None, "Proposal", (None, None)).unwrap();
        reply(&store, "demo", "a1", Author::User, "Yes").unwrap();
        reply(&store, "demo", "a1", Author::Agent, "Which color?").unwrap();
        let a = reply(&store, "demo", "a1", Author::User, "Blue").unwrap();
        // Replies written in the same millisecond still get distinct times.
        let at: Vec<u64> = a.replies.iter().map(|r| r.created).collect();
        assert!(at[0] < at[1] && at[1] < at[2], "{at:?}");
        let a = update_reply(&store, "demo", "a1", at[2], " Dark blue ").unwrap();
        let said: Vec<&str> = a.replies.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(said, ["Yes", "Which color?", "Dark blue"]);
        let before = a.clone();
        let a = remove_reply(&store, "demo", "a1", at[0]).unwrap();
        let said: Vec<&str> = a.replies.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(said, ["Which color?", "Dark blue"]);
        assert_eq!(list(&store, "demo"), vec![a.clone()]);
        // A reply already gone is not mistaken for another one.
        assert!(update_reply(&store, "demo", "a1", at[0], "Yes!").is_err());
        assert!(remove_reply(&store, "demo", "a1", at[0]).is_err());
        // Undo puts it back where it was, as it was; an agent's reply cannot be made up.
        assert_eq!(restore_reply(&store, "demo", "a1", before.replies[0].clone()).unwrap(), before);
        // Restored again (a second Undo): still once.
        assert_eq!(restore_reply(&store, "demo", "a1", before.replies[0].clone()).unwrap(), before);
        assert!(restore_reply(&store, "demo", "a1", before.replies[1].clone()).is_err());
        // The agent's replies are its own; an empty text or a missing note changes nothing.
        assert!(update_reply(&store, "demo", "a1", at[1], "Red?").is_err());
        assert!(remove_reply(&store, "demo", "a1", at[1]).is_err());
        assert!(update_reply(&store, "demo", "a1", at[2], "  ").is_err());
        assert!(remove_reply(&store, "demo", "a7", at[2]).is_err());
        assert_eq!(list(&store, "demo"), vec![before]);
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
        let sent = mark_sent(&store, "demo", &as_sent, "T3 Code", Some(link), Some("t1")).unwrap();
        assert_eq!(sent.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["a2"]);
        let all = list(&store, "demo");
        assert!(all[0].sent.is_none());
        let s = all[1].sent.clone().unwrap();
        assert_eq!((s.app.as_str(), s.link.as_deref(), all[1].thread.as_deref()), ("T3 Code", Some(link), Some("t1")));
        // A reply keeps it; an edit is a new request, not sent yet, still in the same thread.
        reply(&store, "demo", "a2", Author::User, "Even more").unwrap();
        assert!(list(&store, "demo")[1].sent.is_some());
        update(&store, "demo", "a2", "Much more air").unwrap();
        assert!(list(&store, "demo")[1].sent.is_none());
        assert_eq!(list(&store, "demo")[1].thread.as_deref(), Some("t1"));
        // Sent again, to a terminal app: no thread any more.
        let a2 = find(&store, "demo", &["a2".into()]).unwrap();
        mark_sent(&store, "demo", &a2, "Codex", None, None).unwrap();
        assert_eq!(list(&store, "demo")[1].thread, None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_users_replies_go_to_the_notes_thread_until_edited() {
        let (dir, store) = demo("thread");
        let a = add(&store, "demo", Author::Agent, None, None, "Proposal: bolder titles", (None, None)).unwrap();
        assert_eq!(a.thread, None);
        // The agent wrote it from a T3 Code thread; an agent in another thread answers it later.
        assert_eq!(set_thread(&store, "demo", "a1", "mcp:t1").unwrap().thread.as_deref(), Some("mcp:t1"));
        assert_eq!(set_thread(&store, "demo", "a1", "t2").unwrap().thread.as_deref(), Some("t2"));
        assert!(set_thread(&store, "demo", "a9", "t2").is_err());
        let n = reply(&store, "demo", "a1", Author::User, "Yes").unwrap();
        let yes = n.replies[0].clone();
        assert_eq!(yes.sent, None);
        let n = mark_reply_sent(&store, "demo", "a1", &yes, "T3 Code").unwrap();
        assert_eq!(n.replies[0].sent.as_deref(), Some("T3 Code"));
        // Saved as the older versions write it, then read back.
        let raw = std::fs::read_to_string(store.project_dir("demo").join(FILE)).unwrap();
        assert!(raw.contains(r#""thread": "t2""#) && raw.contains(r#""sent": "T3 Code""#), "{raw}");
        // An edit is a new request: not sent yet. A reply edited while it was sent stays unmarked.
        let n = update_reply(&store, "demo", "a1", yes.created, "Yes, and bigger").unwrap();
        assert_eq!(n.replies[0].sent, None);
        let n = mark_reply_sent(&store, "demo", "a1", &yes, "T3 Code").unwrap();
        assert_eq!(n.replies[0].sent, None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn processes_adding_notes_at_once_keep_them_all() {
        let (dir, _) = demo("concurrent");
        // The app and two agents' MCP servers: a store each, like separate processes.
        let writers: Vec<_> = (0..3)
            .map(|w| {
                let dir = dir.clone();
                std::thread::spawn(move || {
                    let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
                    for i in 0..10 {
                        add(&store, "demo", Author::User, None, None, &format!("note {w}-{i}"), (None, None)).unwrap();
                    }
                })
            })
            .collect();
        for w in writers {
            w.join().unwrap();
        }
        let all = list(&Store::open_at(dir.join("machine"), dir.join("workspace")), "demo");
        let mut ids: Vec<&str> = all.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids.len(), 30);
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 30, "every note has its own id");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn notes_that_cannot_be_read_are_never_written_over() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, store) = demo("unreadable");
        add(&store, "demo", Author::User, None, None, "Keep me", (None, None)).unwrap();
        // A read that fails (no permission) is not "no notes": the file is left as it is.
        let file = path(&store, "demo");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
        let added = add(&store, "demo", Author::User, None, None, "New", (None, None));
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(added.is_err());
        assert_eq!(list(&store, "demo").iter().map(|a| a.text.as_str()).collect::<Vec<_>>(), ["Keep me"]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
