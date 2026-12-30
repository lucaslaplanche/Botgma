//! The page's commands on maquettes (`window.botgma.invoke`), without the system: the shell
//! saves, copies or opens what they answer.

use crate::Answer;
use botgma_core::annotations::{self, Author};
use botgma_core::store::Store;
use botgma_core::{figma, project_docs, versions, viewer};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::path::Path;

/// A command's arguments; errors name the command.
struct Args<'a> {
    cmd: &'a str,
    args: &'a Value,
}

impl Args<'_> {
    fn text(&self, key: &str) -> Option<&str> {
        self.args[key].as_str()
    }

    fn need(&self, key: &str) -> Result<&str, String> {
        self.text(key).ok_or_else(|| format!("{}: missing {key}", self.cmd))
    }

    fn number(&self, key: &str) -> Result<u64, String> {
        self.args[key].as_u64().ok_or_else(|| format!("{}: missing {key}", self.cmd))
    }

    fn parse<T: DeserializeOwned>(&self, key: &str) -> Result<T, String> {
        serde_json::from_value(self.args[key].clone()).map_err(|e| format!("{}: bad {key}: {e}", self.cmd))
    }
}

/// Runs command `cmd`: a JSON answer, or the files of `export_file`, `token_file` and
/// `copy_export`.
pub fn run(store: &Store, cmd: &str, args: &Value) -> Result<Answer, String> {
    let a = Args { cmd, args };
    let value = match cmd {
        "set_selection" => {
            store.set_state("selection", args["selection"].clone());
            Value::Null
        }
        "show_project" => {
            let project = a.need("project")?;
            if !store.exists(project) {
                return Err(format!("no maquette '{project}'"));
            }
            store.set_active(project, a.text("page"));
            Value::Null
        }
        "add_annotation" | "reply_annotation" | "update_reply" | "remove_reply" | "restore_reply" | "restore_annotations"
        | "update_annotation" | "remove_annotations" | "reopen_annotation" => annotation(store, &a)?,
        "create_version" | "switch_version" | "describe_version" | "set_default_version" | "delete_version" => version(store, &a)?,
        "delete_project" => {
            store.trash(a.need("project")?)?;
            Value::Null
        }
        "import_file" => {
            let r = viewer::import_file(store, Path::new(a.need("path")?), None)?;
            json!({ "project": r.project, "report": figma::report_text(&r) })
        }
        "add_references" => viewer::add_references(store, a.need("project")?, &a.parse::<Vec<String>>("paths")?)?,
        "open_folder" => {
            let p = store.open_folder(Path::new(a.need("path")?)).map_err(|e| format!("This folder cannot be opened: {e}"))?;
            store.set_active(&p.id, None);
            json!({ "project": p.id })
        }
        // The file of a document (project.md, docs/…), for the user's editor.
        "open_doc" => json!(project_docs::file(store, a.need("project")?, a.need("name")?)?),
        "save_export" => {
            let file = viewer::export_file(store, a.need("project")?, a.need("id")?, a.need("format")?, a.text("mode"))?;
            return Ok(Answer::files(vec![file]));
        }
        "save_tokens" => {
            let (name, body) = viewer::token_file(&*store.load_shared(a.need("project")?)?, a.need("format")?)?;
            return Ok(Answer::files(vec![(name, body.into_bytes())]));
        }
        "copy_export" => {
            let format = a.text("format").unwrap_or("png");
            let entries = viewer::copy_export(store, a.need("project")?, a.need("id")?, format, a.text("mode"))?;
            return Ok(Answer::files(entries.into_iter().map(|(mime, data)| (mime.to_string(), data)).collect()));
        }
        _ => return Err(format!("{cmd}: not a Botgma command")),
    };
    Ok(Answer::json(&value))
}

/// The user's notes and replies: answers the notes as saved. A reply answers `{note}`, with
/// `unsent` when the note has a T3 Code thread: this shell does not send to agent apps.
fn annotation(store: &Store, a: &Args) -> Result<Value, String> {
    let project = a.need("project")?;
    let replied = |note: annotations::Annotation| match note.thread {
        Some(_) => json!({ "note": note, "unsent": "this version of the app does not send replies to agent apps" }),
        None => json!({ "note": note }),
    };
    let saved = match a.cmd {
        "add_annotation" => {
            let node = a.text("node").map(|id| (id.to_string(), a.text("nodeName").unwrap_or(id).to_string()));
            // Without a layer or a spot: a note on the whole maquette, with no page.
            let at = (a.args["x"].as_f64(), a.args["y"].as_f64());
            json!(annotations::add(store, project, Author::User, a.text("page"), node, a.need("text")?, at)?)
        }
        "reply_annotation" => replied(annotations::reply(store, project, a.need("id")?, Author::User, a.need("text")?)?),
        "update_reply" => replied(annotations::update_reply(store, project, a.need("id")?, a.number("created")?, a.need("text")?)?),
        "remove_reply" => json!(annotations::remove_reply(store, project, a.need("id")?, a.number("created")?)?),
        "restore_reply" => json!(annotations::restore_reply(store, project, a.need("id")?, a.parse("reply")?)?),
        "restore_annotations" => json!(annotations::restore(store, project, &a.parse::<Vec<annotations::Annotation>>("notes")?)?),
        "update_annotation" => json!(annotations::update(store, project, a.need("id")?, a.need("text")?)?),
        "reopen_annotation" => json!(annotations::reopen(store, project, a.need("id")?)?),
        _ => json!(annotations::remove(store, project, &a.parse::<Vec<String>>("ids")?)?),
    };
    Ok(saved)
}

/// The version selector: answers the version made, shown, described or deleted.
fn version(store: &Store, a: &Args) -> Result<Value, String> {
    let project = a.need("project")?;
    let key = if a.cmd == "create_version" { "from" } else { "id" };
    let id = u32::try_from(a.number(key)?).map_err(|_| format!("{}: bad {key}", a.cmd))?;
    let description = a.text("description").unwrap_or_default();
    let version = match a.cmd {
        "create_version" => versions::create(store, project, id, description)?,
        "switch_version" => versions::switch(store, project, id)?,
        "set_default_version" => versions::set_default(store, project, id)?,
        "delete_version" => versions::delete(store, project, id)?,
        _ => versions::describe(store, project, id, description)?,
    };
    Ok(json!(version))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::TestStore;

    fn json_of(store: &Store, cmd: &str, args: Value) -> Result<Value, String> {
        let a = run(store, cmd, &args)?;
        assert_eq!(a.parts[0].0, "application/json");
        Ok(serde_json::from_slice(&a.parts[0].1).unwrap())
    }

    #[test]
    fn the_maquette_shown_is_the_agents_default() {
        let t = TestStore::new("shown");
        let id = t.store.create("Alpha").unwrap().id;
        assert_eq!(json_of(&t.store, "show_project", json!({"project": id, "page": "p1"})), Ok(Value::Null));
        assert_eq!((t.store.active_project(), t.store.state()["page"].clone()), (Some(id), json!("p1")));
        assert_eq!(json_of(&t.store, "show_project", json!({"project": "nope"})).unwrap_err(), "no maquette 'nope'");
    }

    #[test]
    fn notes_and_replies() {
        let t = TestStore::new("notes");
        let store = &t.store;
        let project = store.create("Alpha").unwrap().id;
        let cmd = |cmd: &str, extra: Value| {
            let mut args = json!({ "project": project });
            args.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            json_of(store, cmd, args)
        };
        let id = cmd("add_annotation", json!({"text": "Bigger"})).unwrap()["id"].clone();
        let replied = cmd("reply_annotation", json!({"id": id, "text": "Yes"})).unwrap();
        assert!(replied.get("unsent").is_none(), "a note without a thread has nowhere to send its replies");
        let reply = replied["note"]["replies"][0].clone();
        let edited = cmd("update_reply", json!({"id": id, "created": reply["created"], "text": "No"})).unwrap();
        assert_eq!(edited["note"]["replies"][0]["text"], "No");
        assert!(cmd("remove_reply", json!({"id": id, "created": reply["created"]})).unwrap().get("replies").is_none());
        assert_eq!(cmd("restore_reply", json!({"id": id, "reply": reply})).unwrap()["replies"][0]["text"], "Yes");
        annotations::set_thread(store, &project, id.as_str().unwrap(), "mcp:t-1").unwrap();
        assert!(cmd("reply_annotation", json!({"id": id, "text": "Sent?"})).unwrap()["unsent"].is_string());
        let gone = cmd("remove_annotations", json!({"ids": [id]})).unwrap();
        assert_eq!(cmd("restore_annotations", json!({"notes": gone})).unwrap()[0]["text"], "Bigger");
        assert_eq!(cmd("remove_reply", json!({"id": id})).unwrap_err(), "remove_reply: missing created");
        assert!(cmd("restore_annotations", json!({"notes": 3})).unwrap_err().starts_with("restore_annotations: bad notes"));
        assert_eq!(json_of(store, "add_annotation", json!({"text": "x"})).unwrap_err(), "add_annotation: missing project");
    }

    #[test]
    fn versions_are_made_shown_and_deleted() {
        let t = TestStore::new("versions");
        let project = t.store.create("Alpha").unwrap().id;
        let made = json_of(&t.store, "create_version", json!({"project": project, "from": 0, "description": "Dark"})).unwrap();
        assert_eq!((made["id"].clone(), made["description"].clone()), (json!(1), json!("Dark")));
        assert_eq!(json_of(&t.store, "switch_version", json!({"project": project, "id": 0})).unwrap()["id"], 0);
        assert_eq!(json_of(&t.store, "delete_version", json!({"project": project, "id": 1})).unwrap()["id"], 1);
        assert_eq!(json_of(&t.store, "switch_version", json!({"project": project, "id": -1})).unwrap_err(), "switch_version: missing id");
        assert_eq!(json_of(&t.store, "switch_version", json!({"project": project, "id": 1u64 << 40})).unwrap_err(), "switch_version: bad id");
    }

    #[test]
    fn folders_open_as_projects_and_go_to_the_trash() {
        let t = TestStore::new("folders");
        let folder = t.folder().join("my-app");
        let project = json_of(&t.store, "open_folder", json!({"path": folder})).unwrap()["project"].clone();
        assert!(folder.join("botgma").is_dir());
        assert_eq!(t.store.active_project().as_deref(), project.as_str());
        let doc = json_of(&t.store, "open_doc", json!({"project": project, "name": "../../etc/passwd"}));
        assert!(doc.is_err(), "{doc:?}");
        assert_eq!(json_of(&t.store, "delete_project", json!({"project": project})), Ok(Value::Null));
        assert!(!t.store.exists(project.as_str().unwrap()));
    }

    #[test]
    fn tokens_are_a_file_to_save() {
        let t = TestStore::new("tokens");
        let project = t.store.create("Alpha").unwrap().id;
        let a = run(&t.store, "save_tokens", &json!({"project": project, "format": "json"})).unwrap();
        assert!(a.parts[0].0.ends_with(".json"), "{}", a.parts[0].0);
        assert!(serde_json::from_slice::<Value>(&a.parts[0].1).is_ok());
        assert_eq!(run(&t.store, "save_export", &json!({"project": project})).unwrap_err(), "save_export: missing id");
        assert_eq!(run(&t.store, "check_update", &json!({})).unwrap_err(), "check_update: not a Botgma command");
    }
}
