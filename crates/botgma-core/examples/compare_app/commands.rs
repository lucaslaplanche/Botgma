//! The page's commands on maquettes (`window.botgma.invoke`) as `botgma-app` runs them, without the
//! system: it saves, copies or opens what they answer. T3 Code is not on this computer.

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
/// why it was not sent when the note has a T3 Code thread.
fn annotation(store: &Store, a: &Args) -> Result<Value, String> {
    let project = a.need("project")?;
    let replied = |note: annotations::Annotation| match note.thread {
        Some(_) => json!({ "note": note, "unsent": "T3 Code is not installed on this computer (no `t3` command)" }),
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
