//! What each MCP tool does.

use super::*;
use std::collections::HashSet;

/// For a layer inside a component instance ("n12/n3", annotated in the app): where to change it.
fn inside_instance(id: &str) -> String {
    match id.split_once('/') {
        Some((instance, _)) => format!(", a layer of instance {instance}: override it there or change its component"),
        None => String::new(),
    }
}

/// The default version and its alternatives (botgma_core::versions).
pub(super) fn versions(store: &Store, a: &Map<String, Value>) -> ToolResult {
    use botgma_core::versions::{self, DEFAULT, label};
    let p = load_project(store, a)?;
    // `version` names it too; a number as text ("1") is that number. A value that is no
    // version number is an error, never the current version in its place.
    let number = |k: &str| -> Result<Option<u32>, String> {
        let given = |k: &str| a.get(k).filter(|v| !v.is_null());
        let Some(v) = given(k).or_else(|| (k == "id").then(|| given("version")).flatten()) else { return Ok(None) };
        let n = match v {
            Value::String(t) if t.eq_ignore_ascii_case("default") => Some(u64::from(DEFAULT)),
            Value::String(t) => t.trim().parse().ok(),
            other => other.as_u64(),
        };
        n.and_then(|n| u32::try_from(n).ok()).map(Some).ok_or_else(|| format!("`{k}` is a version number (0 = default), not {v}"))
    };
    let need = |k: &str| number(k)?.ok_or_else(|| format!("give `{k}`: the version (0 = default)"));
    // Without it: the version the agent works in.
    let or_current = |k: &str| number(k)?.map_or_else(|| versions::list(store, &p.id).map(|l| l.index.current), Ok);
    let description = s(a, "description").unwrap_or("");
    let text = match s(a, "action").unwrap_or("list") {
        "list" => {
            let l = versions::list(store, &p.id)?;
            let alternatives = l.index.versions.len() > 1;
            let lines: Vec<String> = l.index.versions.iter().map(|v| {
                let what = if v.id == DEFAULT { "default".to_string() } else { format!("alternative {}", v.id) };
                let current = if v.id == l.index.current { " (current: your edits go here)" } else { "" };
                // Versions have no title: next to the others, one says what it holds by its
                // description, which the agent writes (an alternative the user started has none).
                let about = match v.description.as_str() {
                    "" if alternatives => format!("no description: describe what it holds (action=describe id={})", v.id),
                    "" => "no description".into(),
                    text => text.into(),
                };
                format!("- {} {what}: {about}{current}", v.id)
            }).collect();
            format!("versions of {}:\n{}", p.id, lines.join("\n"))
        }
        "create" => {
            let from = or_current("from")?;
            if description.trim().is_empty() {
                return Err("give a `description`: what this alternative tries (the user can change it)".into());
            }
            short_enough(description)?;
            let v = versions::create(store, &p.id, from, description)?;
            format!("created alternative {} from {}: the maquette is now alternative {} (the user's app shows it; switch id=0 brings the default back). Once the user keeps or drops it, write the decision in project.md", v.id, label(from), v.id)
        }
        "switch" => format!("the maquette is now {}", label(versions::switch(store, &p.id, need("id")?)?.id)),
        "describe" => {
            let id = or_current("id")?;
            if description.trim().is_empty() {
                return Err("give a `description`: what this version holds (the user reads it in the app)".into());
            }
            short_enough(description)?;
            format!("described {}", label(versions::describe(store, &p.id, id, description)?.id))
        }
        other => return Err(format!("unknown action '{other}': list, create, switch or describe")),
    };
    Ok(vec![Content::Text(text)])
}

/// An agent rewrites a long description itself rather than have it cut (the user's, from the
/// app, is cut: `versions::short_description`).
fn short_enough(description: &str) -> Result<(), String> {
    let (words, max) = (description.split_whitespace().count(), botgma_core::versions::DESCRIPTION_WORDS);
    if words > max {
        return Err(format!("the `description` has {words} words: write one short sentence of at most {max} (the user reads it on hover and in a toast)"));
    }
    Ok(())
}

pub(super) fn annotations(store: &Store, a: &Map<String, Value>) -> ToolResult {
    use botgma_core::annotations::Author;
    use botgma_core::versions::label;
    let p = load_project(store, a)?;
    let who = |author: Author| match author {
        Author::User => "user",
        Author::Agent => "you",
    };
    match s(a, "action").unwrap_or("list") {
        "list" => {
            notes_read(store, &p.id);
            let notes = botgma_core::annotations::list(store, &p.id);
            if notes.is_empty() {
                return Ok(vec![Content::Text(format!("no annotation on {}", p.id))]);
            }
            // With alternatives, each note says the version it is about; one about another version
            // than the current is fixed there.
            let versions = botgma_core::versions::list(store, &p.id).ok().filter(|v| v.index.versions.len() > 1);
            let current = versions.as_ref().map(|v| v.index.current);
            let lines: Vec<String> = notes
                .iter()
                .map(|n| {
                    let place = if n.general {
                        "the whole maquette".to_string()
                    } else {
                        let id = n.page.clone().unwrap_or_default();
                        let page = p.page(Some(&id)).map(|pg| pg.name.clone()).unwrap_or(id);
                        let on = match (&n.node, &n.node_name) {
                            (Some(id), Some(name)) => format!(" on {name} ({id}{})", inside_instance(id)),
                            (Some(id), None) => format!(" on {id}{}", inside_instance(id)),
                            _ => format!(" at {},{}", n.x.round(), n.y.round()),
                        };
                        format!("page {page}{on}")
                    };
                    let version = match (current, n.version) {
                        (None, _) => String::new(),
                        (Some(_), Some(v)) => format!(" · {}", label(v)),
                        (Some(_), None) => " · every version".into(),
                    };
                    let mut line = format!("{} · {} · {place}{version}: {}", n.id, who(n.author), n.text);
                    if let (Some(now), Some(v)) = (current, n.version)
                        && v != now
                    {
                        line.push_str(&format!("\n  (about {}: `versions` action=switch id={v} before you fix it)", label(v)));
                    }
                    for r in &n.replies {
                        line.push_str(&format!("\n  ↳ {}: {}", who(r.author), r.text));
                    }
                    if n.replies.last().is_some_and(|r| r.author == Author::User) {
                        line.push_str("\n  (the user answered: act on it)");
                    }
                    if let Some(sent) = &n.sent {
                        line.push_str(&format!("\n  (sent to {}: the thread started for it fixes it; leave it unless you are that thread)", sent.app));
                    }
                    line
                })
                .collect();
            let now = current.map(|v| format!(" (the maquette is now {})", label(v))).unwrap_or_default();
            Ok(vec![Content::Text(format!(
                // What to do with them is in the tool's description and the botgma-annotations
                // skill: every list would repeat it.
                "{} annotation(s) on {}{now}:\n{}",
                notes.len(),
                p.id,
                lines.join("\n")
            ))])
        }
        "add" => {
            // Notes for the user: the app lists them apart, with pins, and the user answers them.
            let text = s(a, "text").ok_or("'text' is required")?;
            let node = s(a, "id").map(|id| {
                let name = p.find(id).and_then(|n| n.get("name")).and_then(Value::as_str).unwrap_or(id);
                (id.to_string(), name.to_string())
            });
            // On a layer (pinned at its top right corner), at a spot of a page, or on the whole maquette.
            let at = match node.as_ref().and_then(|(id, _)| render::bounds(store, &p, id)) {
                Some(b) => (Some((b.0 + b.2) as f64), Some(b.1 as f64)),
                None => (a.get("x").and_then(Value::as_f64), a.get("y").and_then(Value::as_f64)),
            };
            let idx = match node.as_ref() {
                Some((id, _)) => Some(node_page(&p, id)?),
                None if at.0.is_some() || at.1.is_some() => Some(page_idx(store, &p, a)?),
                None => None,
            };
            let page = idx.map(|i| &p.pages[i]);
            let n = botgma_core::annotations::add(store, &p.id, Author::Agent, page.map(|pg| pg.id.as_str()), node, text, at)?;
            let n = in_agent_thread(store, &p.id, n);
            let place = match page {
                Some(pg) => format!("page {}", pg.name),
                // Said, so that an agent that meant one page learns it needs a layer or a spot.
                None if s(a, "page").is_some() => "the whole maquette (`page` alone is ignored: give a layer `id` or `x`,`y` to note one page)".into(),
                None => "the whole maquette".into(),
            };
            let about = n.version.map(|v| format!(", about {}", label(v))).unwrap_or_default();
            Ok(vec![Content::Text(format!("added annotation {} on {place}{about}: the user answers it in the app", n.id))])
        }
        "start" => {
            // The note the agent fixes now: the app rings its pin and names the agent.
            let ids = id_list(a)?;
            let agent = super::agent_name();
            let n = botgma_core::annotations::start(store, &p.id, &ids, &agent)?;
            Ok(vec![Content::Text(format!("started {n} annotation(s): the user sees you on it; resolve it once fixed"))])
        }
        "resolve" => {
            let ids = id_list(a)?;
            let n = botgma_core::annotations::resolve(store, &p.id, &ids, Some(&super::agent_name()))?.len();
            Ok(vec![Content::Text(format!("resolved {n} annotation(s)"))])
        }
        "update" => {
            let id = id_list(a)?.into_iter().next().ok_or("'ids' needs the note to update")?;
            let text = s(a, "text").ok_or("give the new 'text' (a note keeps the version it was written on)")?;
            let n = botgma_core::annotations::update(store, &p.id, &id, text)?;
            let about = n.version.map(|v| format!(" (about {})", label(v))).unwrap_or_default();
            Ok(vec![Content::Text(format!("{}{about}: {}", n.id, n.text))])
        }
        "reply" => {
            let id = id_list(a)?.into_iter().next().ok_or("'ids' needs the note to answer")?;
            let text = s(a, "text").ok_or("'text' is required")?;
            let n = botgma_core::annotations::reply(store, &p.id, &id, Author::Agent, text)?;
            let n = in_agent_thread(store, &p.id, n);
            Ok(vec![Content::Text(format!("replied to {} ({} repl(ies)): the user reads it in the app", n.id, n.replies.len()))])
        }
        other => Err(format!("unknown action '{other}'")),
    }
}

/// The note `n` the agent just added or answered, now in the agent's T3 Code thread, if it works
/// in one: the user's replies to it go there. The note is saved either way: a thread that cannot
/// be written leaves it as it is, rather than an error that would have the agent add it twice.
fn in_agent_thread(store: &Store, project: &str, n: botgma_core::annotations::Annotation) -> botgma_core::annotations::Annotation {
    match super::agent_thread() {
        Some(thread) if n.thread.as_deref() != Some(thread.as_str()) => botgma_core::annotations::set_thread(store, project, &n.id, &thread).unwrap_or(n),
        _ => n,
    }
}

/// The references as the agent reads them (also when a maquette is opened).
pub(super) fn brief_text(p: &Project) -> String {
    if p.brief.references.is_empty() {
        return format!(
            "no references for {} yet: the user drops images on the app, or add some with brief action=add {{references:[…]}}; another look to compare is an alternative (`versions` action=create)",
            p.id
        );
    }
    format!("references of {} (Inspiration page):\n{}", p.id, p.brief.summary())
}

/// The maquette's documents (project.md, docs/): their paths, then the project's own Markdown files.
pub(super) fn docs_text(store: &Store, id: &str) -> String {
    let docs = match botgma_core::project_docs::list(store, id) {
        Ok(docs) => docs,
        Err(e) => return format!("the documents could not be read: {e}"),
    };
    let mut text = if docs.iter().any(|d| d.name == botgma_core::project_docs::FILE) {
        let names: Vec<&str> = docs.iter().map(|d| d.name.as_str()).collect();
        format!("documents (read them first: `brief` action=files): {}", names.join(", "))
    } else {
        "no project.md: ask the user what the project is for and how it will be made, then write it (`brief` action=files gives its template)".into()
    };
    text += &leftovers_text(store, id);
    // The project's own Markdown files: the user's, never to change.
    let own = botgma_core::project_docs::project_files(store, id);
    if let Some(folder) = store.project_folder(id).filter(|_| !own.is_empty()) {
        let names: Vec<&str> = own.iter().map(|d| d.name.as_str()).take(40).collect();
        text += &format!(
            "\nthe project's own Markdown files in {} (read them for context, never change them): {}{}",
            folder.display(),
            names.join(", "),
            if own.len() > 40 { "…" } else { "" }
        );
    }
    text
}

/// The files an earlier Botgma left in brief/ that were not merged into project.md or moved.
fn leftovers_text(store: &Store, id: &str) -> String {
    let left = botgma_core::project_docs::leftovers(store, id);
    if left.is_empty() {
        return String::new();
    }
    format!(
        "\nbotgma/brief/ still holds {}: documents of an earlier Botgma that were not merged (not readable as text, already in docs/, not Markdown, or written by an older app since): read them, put what still matters in project.md or docs/, then tell the user they can delete brief/",
        left.join(", ")
    )
}

/// Longest project.md the agent is not asked to shorten, in characters: every session reads it.
const PROJECT_MD_SIZE: usize = 8_000;

/// What follows project.md when the agent reads it: what to do with it now, the maquette's
/// alternatives and the code that draws it, so its decisions and Code section stay true.
fn project_hints(store: &Store, p: &Project, text: &str) -> Result<String, String> {
    use botgma_core::project_docs::{MERGED, TEMPLATE};
    use botgma_core::versions::label;
    let mut out = leftovers_text(store, &p.id).replacen('\n', "\n\n", 1);
    if botgma_core::project_docs::untouched(store, &p.id)? {
        out += "\n\nproject.md is still the template: ask the user what the project is for and how it will be made (read its code first, if any), then write it.";
    } else if text.contains(MERGED) {
        out += &format!("\n\nproject.md holds an older brief.md and plan.md, merged word for word: rewrite it into the sections below, keeping every decision, question and word of the user (the older plan's status tables can go: the maquette shows what is done), and remove the comment line.\n\n{}", TEMPLATE.trim_end());
    }
    if let Some(v) = botgma_core::versions::list(store, &p.id).ok().map(|v| v.index).filter(|v| v.versions.len() > 1) {
        let list: Vec<String> = v
            .versions
            .iter()
            .map(|x| if x.description.is_empty() { label(x.id) } else { format!("{} \"{}\"", label(x.id), x.description) })
            .collect();
        let undescribed = if v.versions.iter().any(|x| x.description.is_empty()) { " Describe those without a description from what they hold (`versions` action=describe)." } else { "" };
        out += &format!(
            "\n\nThe maquette's versions (`versions`): {}; it is now {}.{undescribed} Once the user keeps or drops an alternative, write in Decisions what it tried and why.",
            list.join(", "),
            label(v.current)
        );
    }
    let sources = botgma_core::sync::sources(p);
    if let Some(folder) = store.project_folder(&p.id).filter(|_| !sources.is_empty()) {
        out += &format!(
            "\n\nThe code in {} that draws the maquette (layers' `source`): {}{}. Keep the Code section in step with it.",
            folder.display(),
            sources.iter().take(30).cloned().collect::<Vec<_>>().join(", "),
            if sources.len() > 30 { "…" } else { "" }
        );
    }
    if text.chars().count() > PROJECT_MD_SIZE {
        out += &format!(
            "\n\nproject.md is {} characters, read by every session: keep it the current state, under {PROJECT_MD_SIZE}. Move the older decisions to docs/decisions.md (action=write name=decisions.md `append`), read only when needed, and leave a line saying so.",
            text.chars().count()
        );
    }
    Ok(out)
}

pub(super) fn brief(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    let action = s(a, "action").unwrap_or("get");
    if matches!(action, "get" | "list") {
        return Ok(vec![Content::Text(brief_text(&p))]);
    }
    if action == "files" {
        use botgma_core::project_docs::{FILE, TEMPLATE};
        let docs = botgma_core::project_docs::list(store, &p.id)?;
        let wanted = s(a, "name").map(botgma_core::project_docs::file_name).transpose()?;
        let project_md = docs.iter().find(|d| d.name == FILE);
        if project_md.is_none() && wanted.as_deref().is_none_or(|w| w == FILE) {
            return Ok(vec![Content::Text(format!(
                "no project.md yet in {}: ask the user what the project is for and how it will be made (read its code first, if any), then write it with `brief` action=write name=project.md from this template:\n\n{}",
                p.id,
                TEMPLATE.trim_end()
            ))]);
        }
        // Without a name: project.md, and the names of the other documents (each read when needed).
        let picked: Vec<_> = docs.iter().filter(|d| wanted.as_ref().map_or(d.name == FILE, |w| *w == d.name)).collect();
        if picked.is_empty() {
            return Err(format!("no document {}: {}", wanted.unwrap_or_default(), docs_text(store, &p.id)));
        }
        let mut text = picked.iter().map(|d| format!("=== {} ===\n{}", d.name, d.text.trim_end())).collect::<Vec<_>>().join("\n\n");
        let others: Vec<&str> = docs.iter().filter(|d| d.name != FILE).map(|d| d.name.as_str()).collect();
        if wanted.is_none() && !others.is_empty() {
            text += &format!("\n\nOther documents (read one with `name` when the task needs it): {}", others.join(", "));
        }
        if let Some(doc) = project_md.filter(|_| wanted.as_deref().is_none_or(|w| w == FILE)) {
            text += &project_hints(store, &p, &doc.text)?;
        }
        return Ok(vec![Content::Text(text)]);
    }
    if action == "write" {
        use botgma_core::project_docs::{self, Edit};
        let name = s(a, "name").ok_or("'name' is required to write a document (project.md, or a file in docs/)")?;
        // Empty only to clear a section (`section` with `text: ""`).
        let text = a.get("text").and_then(Value::as_str).filter(|t| !t.is_empty() || a.contains_key("section")).ok_or("'text' is required to write a document")?;
        let append = a.get("append").and_then(Value::as_bool).unwrap_or(false);
        let name = match (s(a, "section"), append) {
            (Some(_), true) => return Err("give `section` or `append`, not both".into()),
            (Some(heading), false) => project_docs::edit(store, &p.id, name, text, Edit::Section(heading))?,
            (None, true) => project_docs::edit(store, &p.id, name, text, Edit::Append)?,
            (None, false) => project_docs::write(store, &p.id, name, text)?,
        };
        let mut out = format!("wrote {name} (botgma/{name} in the project)");
        if text.contains(botgma_core::project_docs::MERGED) {
            out += ": it still holds the older brief and plan merged word for word; reorganize them into its sections and remove the comment line";
        }
        return Ok(vec![Content::Text(out)]);
    }
    let mut fields = a.clone();
    for k in ["project", "action", "ids"] {
        fields.remove(k);
    }
    let mut warnings = vec![];
    // Images of new references go into the maquette's assets first.
    if let Some(v) = fields.get("references").filter(|v| !v.is_null()) {
        let mut refs = botgma_core::brief::references(Some(v))?;
        warnings.extend(botgma_core::brief::import_references(store, &p.id, &mut refs));
        // An image that could not be read leaves nothing to show: its warning says why.
        refs.retain(|r| !r.src.is_empty() || r.source.is_some() || r.note.is_some());
        fields.insert("references".into(), serde_json::to_value(&refs).map_err(|e| e.to_string())?);
    }
    let before: Vec<String> = p.brief.references.iter().map(|r| r.id.clone()).collect();
    let mut done = vec![];
    match action {
        "set" | "add" => {
            warnings.extend(if action == "set" { p.brief.set(&fields)? } else { p.brief.add(&fields)? });
            let keys: Vec<&str> = fields.keys().map(String::as_str).filter(|k| botgma_core::brief::FIELDS.contains(k)).collect();
            done.push(format!("{} {}", if action == "set" { "set" } else { "added to" }, keys.join(", ")));
        }
        "remove" => {
            let ids = id_list(a)?;
            let n = p.brief.remove(&ids);
            if n == 0 {
                return Err(format!("no reference {} (brief lists them)", ids.join(", ")));
            }
            done.push(format!("removed {n}"));
        }
        other => return Err(format!("unknown action '{other}' (get, set, add, remove)")),
    }
    let new_refs: Vec<&str> = p.brief.references.iter().map(|r| r.id.as_str()).filter(|id| !before.iter().any(|b| b == id)).collect();
    if !new_refs.is_empty() {
        done.push(format!("new references {}", new_refs.join(", ")));
    }
    // A maquette without the page gets it with its first reference.
    if let Some(change) = p.ensure_page("inspiration") {
        done.push(format!("{change} page"));
    }
    store.save(&p)?;
    let mut text = format!("brief of {} saved: {} (shown on the Inspiration page)", p.id, done.join("; "));
    append_warnings(&mut text, &warnings);
    Ok(vec![Content::Text(text)])
}

pub(super) fn selection(store: &Store) -> ToolResult {
    let state = store.state();
    let Some(sel) = state.get("selection").filter(|v| v.get("id").is_some()) else {
        return Ok(vec![Content::Text("nothing is selected in the Botgma app".into())]);
    };
    let project = sel.get("project").and_then(Value::as_str).unwrap_or("");
    let id = sel.get("id").and_then(Value::as_str).unwrap_or("");
    let name = sel.get("name").and_then(Value::as_str).unwrap_or(id);
    let p = store.load(project)?;
    let idx = p
        .page_of(id.split('/').next().unwrap_or(id))
        .or_else(|| sel.get("page").and_then(Value::as_str).and_then(|pg| p.page_index(Some(pg)).ok()))
        .map_or_else(|| p.page_index(None), Ok)?;
    let tree = render::outline(store, &p, idx, Some(id), 6, true).unwrap_or_default();
    Ok(vec![Content::Text(format!(
        "selected in the app: {name} ({id}) · project {project} · page {}\n{tree}",
        p.pages[idx].name
    ))])
}

pub(super) fn skills(a: &Map<String, Value>) -> ToolResult {
    use crate::skills;
    let text = match s(a, "action").unwrap_or("list") {
        "list" => {
            let lines: Vec<String> = skills::ALL
                .iter()
                .map(|k| format!("- {}: {}", k.name, k.description()))
                .collect();
            format!(
                "Botgma skills (read one before its task: action=read name=…):\n{}",
                lines.join("\n")
            )
        }
        "read" => {
            let name = s(a, "name").ok_or("'name' is required (action=list gives the skills)")?;
            let skill = skills::find(name).ok_or_else(|| {
                format!(
                    "no skill '{name}' (skills: {})",
                    skills::ALL.iter().map(|k| k.name).collect::<Vec<_>>().join(", ")
                )
            })?;
            skill.body().to_string()
        }
        "install" => {
            let target = s(a, "path").map(botgma_core::store::shellexpand);
            // With the skills, the hook that keeps the maquette in step with new code (not for a
            // custom skills folder: another tool than Claude Code).
            let claude_code = target.is_none();
            let mut lines = skills::install(target)?;
            if claude_code {
                lines.push(skills::install_hook(skills::Hook::Edits, None).unwrap_or_else(|e| format!("Claude Code hook: not added, {e}")));
            }
            format!(
                "{}\nThey take effect in the next Claude Code session.",
                lines.join("\n")
            )
        }
        "hook" => skills::install_hook(skills::Hook::Edits, None)?,
        "stop_hook" => skills::install_hook(skills::Hook::Stop, None)?,
        other => return Err(format!("unknown action '{other}' (list, read, install, hook, stop_hook)")),
    };
    Ok(vec![Content::Text(text)])
}

/// The `ids` of a call: a list or one id; agents often give one as `id`, taken too (also when
/// a client sends `ids` as null).
pub(super) fn id_list(a: &Map<String, Value>) -> Result<Vec<String>, String> {
    let key = if a.get("ids").is_some_and(|v| !v.is_null()) { "ids" } else { "id" };
    strings(a, key).filter(|ids| !ids.is_empty()).ok_or_else(|| "'ids' is required".into())
}

pub(super) fn projects(store: &Store, a: &Map<String, Value>) -> ToolResult {
    match s(a, "action").unwrap_or("list") {
        "list" => {
            let active = store.active_project();
            let mut out = String::new();
            for (p, _) in store.list() {
                let pages: Vec<String> = p
                    .pages
                    .iter()
                    .map(|pg| format!("{} \"{}\" ({} nodes)", pg.id, pg.name, pg.children.len()))
                    .collect();
                let mark = if active.as_deref() == Some(p.id.as_str()) {
                    " (active)"
                } else {
                    ""
                };
                let folder = store.work_folder(&p.id);
                out += &format!("{} \"{}\"{mark} in {}: {}\n", p.id, p.name, folder.display(), pages.join(", "));
            }
            if out.is_empty() {
                out = "no projects yet".into();
            }
            Ok(vec![Content::Text(format!(
                "{out}\nshown in the Botgma app"
            ))])
        }
        "create" => {
            let name = s(a, "name")
                .or(s(a, "project"))
                .ok_or("'name' is required")?;
            // In the given folder (a new folder, or a project's: its code is left as it is), else
            // a new folder in the workspace.
            let p = match s(a, "folder") {
                Some(folder) => {
                    let p = store.open_folder(&botgma_core::store::shellexpand(folder))?;
                    if p.name == name {
                        p
                    } else {
                        store.edit(&p.id.clone(), |p| {
                            p.name = name.to_string();
                            Ok(p.clone())
                        })?
                    }
                }
                None => store.create(name)?,
            };
            open_in_app(store, &p);
            let pages: Vec<String> = p
                .pages
                .iter()
                .map(|pg| match pg.device {
                    Some((w, h)) => format!("{} \"{}\" ({w}×{h})", pg.id, pg.name),
                    None => format!("{} \"{}\"", pg.id, pg.name),
                })
                .collect();
            let project = json!({"project": p.id});
            with_data(Ok(vec![Content::Text(format!(
                "created project {} in {} (now active) with the standard pages: {}. Start with project.md: ask the user what the project is for and how it will be made, and write it with them (`brief` action=files gives its template, action=write name=project.md; or read it if they did), then design the key screens; another look to compare is an alternative (`versions` action=create). Main components go on Components, screens in titled sections on Mobile / Tablet / Desktop; Inspiration, Design system and Icons are generated; the app's Library shows the Design system and the Components.",
                p.id,
                store.project_dir(&p.id).display(),
                pages.join(", ")
            ))]), project)
        }
        "open" => {
            // A project folder (an existing code project gets its botgma/ maquette), or a maquette.
            let folder = s(a, "folder").map(botgma_core::store::shellexpand);
            let p = match &folder {
                Some(folder) => store.open_folder(folder)?,
                None => load_project(store, a)?,
            };
            open_in_app(store, &p);
            // Said, so the agent edits that maquette rather than copying it into the worktree; not
            // for a worktree registered as a project of its own.
            let main = folder
                .as_deref()
                .and_then(|f| botgma_core::git::in_main_checkout(&f.canonicalize().ok()?))
                .filter(|m| m.starts_with(store.work_folder(&p.id)));
            let worktree = main.map(|m| format!("a worktree: its maquette is the main checkout's, {}\n", m.display())).unwrap_or_default();
            let text = format!("active project: {}\n{worktree}{}\n{}", p.id, docs_text(store, &p.id), brief_text(&p));
            with_data(Ok(vec![Content::Text(text)]), json!({"project": p.id}))
        }
        "duplicate" => {
            let p = load_project(store, a)?;
            let name = s(a, "name")
                .map(str::to_string)
                .unwrap_or_else(|| format!("{} copy", p.name));
            let copy = store.duplicate(&p.id, &name)?;
            open_in_app(store, &copy);
            let text = format!("duplicated {} as {} ({})", p.id, copy.id, store.project_dir(&copy.id).display());
            with_data(Ok(vec![Content::Text(text)]), json!({"project": copy.id}))
        }
        "rename" => {
            let name = s(a, "name").ok_or("'name' is required")?.to_string();
            let id = store.edit(&project_id(store, a)?, |p| {
                p.name = name.clone();
                Ok(p.id.clone())
            })?;
            Ok(vec![Content::Text(format!("renamed {id} to \"{name}\""))])
        }
        "delete" => {
            // Named, never the session's by default: it is moved to the trash.
            s(a, "project").ok_or("'project' is required to delete")?;
            let p = load_project(store, a)?;
            let dest = store.trash(&p.id)?;
            Ok(vec![Content::Text(format!(
                "moved project {} to {}",
                p.id,
                dest.display()
            ))])
        }
        other => Err(format!("unknown action '{other}'")),
    }
}

pub(super) fn workspace(store: &Store, a: &Map<String, Value>) -> ToolResult {
    if s(a, "action") == Some("set") {
        let path = s(a, "path").ok_or("'path' is required")?;
        store.set_workspace(&botgma_core::store::shellexpand(path))?;
        // The font folders of the workspace now open.
        text::init(&store.font_dirs());
    }
    let list: Vec<String> = store
        .ids()
        .into_iter()
        .map(|(id, _)| format!("{id} in {}", store.work_folder(&id).display()))
        .collect();
    Ok(vec![Content::Text(format!(
        "{} project(s), each in its own folder (its maquette in botgma/):\n{}\nnew projects go to: {} (projects action=create with `folder` to choose)\ninbox (drop .fig files to import): {}\nfonts: {}\nmachine state (history, Figma cache, token): {}",
        list.len(),
        list.join("\n"),
        store.workspace().display(),
        store.inbox_dir().display(),
        store.fonts_dir().display(),
        store.root.display()
    ))])
}

pub(super) fn pages(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    let action = s(a, "action").unwrap_or("list");
    let msg = match action {
        "list" => {
            return Ok(vec![Content::Text(
                p.pages
                    .iter()
                    .map(|pg| {
                        format!(
                            "{} \"{}\"{} — {}{}",
                            pg.id,
                            pg.name,
                            pg.kind
                                .as_ref()
                                .map(|k| format!(" [{k}]"))
                                .unwrap_or_default(),
                            if pg.generated() {
                                "generated from the maquette data".to_string()
                            } else {
                                format!("{} top-level nodes", pg.children.len())
                            },
                            pg.device
                                .map(|(w, h)| format!(", screens {w}×{h}"))
                                .unwrap_or_default()
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            )]);
        }
        "create" => {
            let id = p.new_id("p");
            let name = s(a, "name")
                .map(str::to_string)
                .unwrap_or_else(|| format!("Page {}", p.pages.len() + 1));
            let mut page = Page::new(&id, &name);
            page.background = s(a, "background").map(str::to_string);
            if let Some(kind) = s(a, "kind") {
                page.kind = Some(kind.to_string());
                page.device = botgma_core::store::standard_page(kind).and_then(|(_, device)| device);
            }
            p.pages.push(page);
            store.work_on(&p.id, &id);
            format!("created page {id} \"{name}\" (now active)")
        }
        "rename" => {
            let i = page_idx(store, &p, a)?;
            p.pages[i].name = s(a, "name").ok_or("'name' is required")?.to_string();
            format!("renamed page {}", p.pages[i].id)
        }
        "delete" => {
            if p.pages.len() == 1 {
                return Err("cannot delete the last page".into());
            }
            let i = p.page_index(Some(s(a, "page").ok_or("'page' is required")?))?;
            let pg = p.pages.remove(i);
            format!("deleted page {} \"{}\"", pg.id, pg.name)
        }
        "reorganize" => {
            let changes = botgma_core::rules::reorganize(store, &mut p, true);
            if changes.is_empty() {
                "the maquette is already in order".into()
            } else {
                changes.join("; ")
            }
        }
        "ensure_standard" => {
            let mut changes = p.ensure_standard_pages();
            let moved = botgma_core::rules::consolidate_components(&mut p);
            if moved > 0 {
                botgma_core::rules::classify_components(&mut p);
                let i = botgma_core::rules::components_page(&p).ok_or("no Components page")?;
                botgma_core::rules::arrange_components(store, &mut p, i);
                changes.push(format!("moved {moved} component layers from the device pages to the Components page (in the section of the media that uses them, else Shared)"));
            }
            if changes.is_empty() {
                "the standard pages are in place".into()
            } else {
                changes.join("; ")
            }
        }
        "set_device" => {
            let i = page_idx(store, &p, a)?;
            let w = a
                .get("w")
                .and_then(Value::as_f64)
                .ok_or("'w' is required")? as f32;
            // Without `h`, the page keeps its screens' height.
            let h = a
                .get("h")
                .and_then(Value::as_f64)
                .map(|h| h as f32)
                .or(p.pages[i].device.map(|(_, h)| h))
                .unwrap_or(900.0);
            p.pages[i].device = Some((w, h));
            // Re-apply the width to the screens already on the page, top-level or in a section.
            for sc in p.pages[i].screens_mut().filter(|v| botgma_core::rules::is_screen_candidate(v)) {
                sc["w"] = json!(w);
            }
            format!("page {} screens are now {w}×{h}", p.pages[i].name)
        }
        "set_modes" => {
            let i = page_idx(store, &p, a)?;
            p.pages[i].modes = a
                .get("modes")
                .and_then(Value::as_object)
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string())))
                        .collect()
                })
                .unwrap_or_default();
            format!("page {} modes: {:?}", p.pages[i].id, p.pages[i].modes)
        }
        "set_background" => {
            let i = page_idx(store, &p, a)?;
            p.pages[i].background = s(a, "background").map(str::to_string);
            format!("page {} background set", p.pages[i].id)
        }
        other => return Err(format!("unknown action '{other}'")),
    };
    // A new device size (set_device) resizes the page's screens.
    saved(store, &mut p, msg)
}

/// Import image sources found anywhere in a node tree into the assets dir.
pub(super) fn import_assets(store: &Store, project: &str, v: &mut Value, warnings: &mut Vec<String>) {
    match v {
        Value::Object(o) => {
            if let Some(Value::String(src)) = o.get("src") {
                let src = src.clone();
                match store.import_asset(project, &src) {
                    Ok(r) => {
                        o.insert("src".into(), Value::String(r));
                    }
                    Err(e) => warnings.push(e),
                }
            }
            for (k, child) in o.iter_mut() {
                if k != "src" {
                    import_assets(store, project, child, warnings);
                }
            }
        }
        Value::Array(items) => {
            for i in items {
                import_assets(store, project, i, warnings);
            }
        }
        _ => {}
    }
}

/// "Warnings:" and one line per warning after a tool's answer, when there are any.
pub(super) fn append_warnings(text: &mut String, warnings: &[String]) {
    if !warnings.is_empty() {
        text.push_str(&format!("\nWarnings:\n- {}", warnings.join("\n- ")));
    }
}

/// Save an edit to the layers, after moving apart the top-level layers it made overlap (a
/// screen grown into the scenario below it); `notes` gets what moved.
pub(super) fn save_edit(store: &Store, p: &mut Project, notes: &mut Vec<String>) -> Result<(), String> {
    if let Ok(before) = store.load_shared(&p.id) {
        notes.extend(botgma_core::rules::keep_apart(store, &before, p));
    }
    store.save(p)
}

/// Save an edit ([`save_edit`]) and answer `text`, followed by what moved.
pub(super) fn saved(store: &Store, p: &mut Project, mut text: String) -> ToolResult {
    let mut notes = vec![];
    save_edit(store, p, &mut notes)?;
    append_warnings(&mut text, &notes);
    Ok(vec![Content::Text(text)])
}

/// Props of node `o` (named `who` in the warnings) that are unknown or have a bad value.
fn key_warnings(who: &str, o: &Map<String, Value>, warnings: &mut Vec<String>) {
    let unknown = model::unknown_keys(o);
    if !unknown.is_empty() {
        warnings.push(format!("{who}: unknown props {} (ignored)", unknown.join(", ")));
    }
    for bad in model::bad_values(o) {
        warnings.push(format!("{who}: unsupported {bad}"));
    }
}

pub(super) fn check_keys(v: &Value, warnings: &mut Vec<String>) {
    if let Some(o) = v.as_object() {
        let who = o.get("name").and_then(Value::as_str).or(o.get("id").and_then(Value::as_str)).unwrap_or("node");
        key_warnings(who, o, warnings);
        if let Some(Value::Array(kids)) = o.get("children") {
            for k in kids {
                check_keys(k, warnings);
            }
        }
    }
}

/// Ids of the top-level nodes containing the given nodes.
pub(super) fn top_levels(p: &Project, ids: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for id in ids {
        let mut cur = id.clone();
        while let Some(parent) = p.parent_of(&cur) {
            if p.pages.iter().any(|pg| pg.id == parent) {
                break;
            }
            cur = parent;
        }
        if !out.contains(&cur) {
            out.push(cur);
        }
    }
    out
}

/// Text summary (+ optional renders) after a mutation: the outline of each of `ids` (or, with
/// `one_line`, their ids in one line), the warnings about them.
pub(super) fn report(
    store: &Store,
    p: &Project,
    ids: &[String],
    one_line: bool,
    mut warnings: Vec<String>,
    with_render: bool,
    outline_depth: usize,
) -> ToolResult {
    let (mut text, listed) = if one_line {
        (format!("updated {} layers: {} (`outline: true` lists them)\n", ids.len(), ids.join(", ")), &[][..])
    } else {
        (String::new(), ids)
    };
    let mut images = vec![];
    for id in listed {
        if let Some(idx) = p.page_of(id) {
            // A layer the outline cannot show (hidden by a prop of its component…) still names
            // its id first, which scripts read.
            let name = p.find(id).and_then(|n| n["name"].as_str()).unwrap_or("");
            match render::outline(store, p, idx, Some(id), outline_depth, false) {
                Ok(outline) if !outline.trim().is_empty() => text += &outline,
                Ok(_) => text += &format!("{id} {name:?} (hidden now)\n"),
                Err(e) => text += &format!("{id} {name:?} (no outline: {e})\n"),
            }
        }
    }
    // Rendering the edited top-level layers surfaces warnings (unknown icons, bad colors,
    // missing fonts...) about them; their pages' other layers need no layout. The renders
    // share a context, so its warnings add up: each is kept once, below.
    let tops = top_levels(p, ids);
    let touched = subtree_ids(p, &tops);
    let ctx = render::ctx(store, p);
    for top in &tops {
        if let Ok(r) = render::node_in(&ctx, p, top, Mode::Web, None) {
            warnings.extend(warnings_for(r.warnings, &touched));
        }
    }
    if with_render {
        for top in tops.into_iter().take(4) {
            match render::node_in(&ctx, p, &top, Mode::Raster, None).and_then(|r| {
                let scale = auto_scale(r.bounds.2, r.bounds.3);
                render::png(&r.svg, scale)
            }) {
                Ok(png) => images.push(Content::Image(png)),
                Err(e) => warnings.push(format!("render failed for {top}: {e}")),
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    warnings.retain(|w| seen.insert(w.clone()));
    append_warnings(&mut text, &warnings);
    let mut out = vec![Content::Text(text)];
    out.extend(images);
    Ok(out)
}

/// Scale of a PNG for the agent: 1× (enough to check a design, and images cost about
/// w × h / 750 tokens), smaller when the longest side passes 1568 px, the size models see.
pub(super) fn auto_scale(w: f32, h: f32) -> f32 {
    (1568.0 / w.max(h).max(1.0)).clamp(0.05, 1.0)
}

/// Below this scale a page render is unreadable: the agent gets its screens to render instead.
const MIN_PAGE_SCALE: f32 = 0.4;

/// The id of layer `v` and of every layer inside it.
fn collect_ids(v: &Value, out: &mut HashSet<String>) {
    if let Some(id) = v.get("id").and_then(Value::as_str) {
        out.insert(id.to_string());
    }
    for k in v.get("children").and_then(Value::as_array).into_iter().flatten() {
        collect_ids(k, out);
    }
}

/// Ids of the given nodes and of every layer inside them.
fn subtree_ids(p: &Project, ids: &[String]) -> HashSet<String> {
    let mut out = HashSet::new();
    for id in ids {
        match p.find(id) {
            Some(v) => collect_ids(v, &mut out),
            None => {
                out.insert(id.clone());
            }
        }
    }
    out
}

/// Warnings about the given layers only ("n12: …", "n12/n3: …"); warnings that name no
/// layer (missing fonts) are kept. Problems elsewhere on the page are not repeated.
fn warnings_for(warnings: Vec<String>, ids: &HashSet<String>) -> Vec<String> {
    warnings
        .into_iter()
        .filter(|w| {
            let head = w.split(':').next().unwrap_or("");
            head.contains(' ') || ids.contains(head.split('/').next().unwrap_or(head))
        })
        .collect()
}

/// A `parent` as the agent names it: a page by id or name (so the page's rules apply to what
/// goes in it), else a layer id.
fn parent_id(p: &Project, parent: &str) -> String {
    p.page_index(Some(parent)).map_or_else(|_| parent.to_string(), |i| p.pages[i].id.clone())
}

pub(super) fn add(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    let mut nodes = match a.get("nodes") {
        Some(Value::Array(n)) => n.clone(),
        Some(Value::Object(o)) => vec![Value::Object(o.clone())],
        _ => return Err("'nodes' must be an array of node objects".into()),
    };
    let mut warnings = vec![];
    for n in &mut nodes {
        if !n.is_object() {
            return Err(format!("node must be an object, got {n}"));
        }
        import_assets(store, &p.id, n, &mut warnings);
        p.assign_ids(n, false);
        check_keys(n, &mut warnings);
    }
    let mut parent = match s(a, "parent") {
        Some(par) => parent_id(&p, par),
        None => p.pages[page_idx(store, &p, a)?].id.clone(),
    };
    botgma_core::rules::prepare_nodes(&p, &parent, &mut nodes, &mut warnings)?;
    let mut index = a.get("index").and_then(Value::as_u64).map(|i| i as usize);
    // A state ("Screen · state") goes right after its screen unless the agent says where.
    if let (None, Some(first)) = (index, nodes.first())
        && let Some((section, at)) = botgma_core::rules::state_place(&p, &parent, first)
    {
        if section != parent {
            let title = p.find(&section).and_then(|v| v.get("name")).and_then(Value::as_str).unwrap_or(&section);
            warnings.push(format!("placed after its screen, in section '{title}'"));
        }
        (parent, index) = (section, Some(at));
    }
    let adds_components = botgma_core::rules::has_component(&nodes);
    let ids: Vec<String> = nodes
        .iter()
        .filter_map(|n| n.get("id").and_then(Value::as_str).map(str::to_string))
        .collect();
    {
        let list = p.children_mut(&parent)?;
        let at = index.map_or(list.len(), |i| i.min(list.len()));
        for (k, n) in nodes.into_iter().enumerate() {
            list.insert(at + k, n);
        }
    }
    if let Some(idx) = p.pages.iter().position(|pg| pg.id == parent) {
        botgma_core::rules::place_new(store, &mut p, idx, &ids);
    }
    if let Some(idx) = ids.first().and_then(|id| p.page_of(id)) {
        if p.pages[idx].kind.as_deref() == Some("components") && adds_components {
            botgma_core::rules::arrange_components(store, &mut p, idx);
        } else if adds_components
            && p.pages
                .iter()
                .any(|pg| pg.kind.as_deref() == Some("components"))
        {
            warnings.push("main components belong on the Components page, in the section of their media when they are specific to one (components are arranged there in sets with all their variants)".into());
        }
    }
    save_edit(store, &mut p, &mut warnings)?;
    if let Some(idx) = ids.first().and_then(|id| p.page_of(id)) {
        store.work_on(&p.id, &p.pages[idx].id);
    }
    warnings.extend(botgma_core::rules::drawn_elsewhere(&p, &ids));
    let data = json!({"id": ids.first(), "ids": ids, "layers": layer_paths(&p, &ids)});
    let render = a.get("render").and_then(Value::as_bool).unwrap_or(false);
    with_data(new_layers_report(store, &p, &ids, warnings, render), data)
}

/// Levels of new layers an answer outlines: a whole screen would cost the agent thousands of
/// characters it rarely reads.
const NEW_LAYERS_DEPTH: usize = 2;

/// [`report`] of new layers, saying where the ids of deeper ones are.
fn new_layers_report(store: &Store, p: &Project, ids: &[String], warnings: Vec<String>, render: bool) -> ToolResult {
    let mut out = report(store, p, ids, false, warnings, render, NEW_LAYERS_DEPTH)?;
    let kids = |v: &Value| v.get("children").and_then(Value::as_array).cloned().unwrap_or_default();
    let deeper = ids.iter().filter_map(|id| p.find(id)).any(|n| kids(n).iter().any(|k| !kids(k).is_empty()));
    if deeper && let Some(Content::Text(text)) = out.first_mut() {
        text.push_str("deeper layers: their ids in the result's `layers` (code mode), or `find` / `get_tree` with an id\n");
    }
    Ok(out)
}

/// The answer's fields for a code mode script (`added.id`), after its text.
pub(super) fn with_data(res: ToolResult, data: Value) -> ToolResult {
    let Value::Object(data) = data else { return res };
    res.map(|mut out| {
        out.push(Content::Data(data));
        out
    })
}

/// The id of each named layer in `ids` and inside them, by its path of names ("Home/Header/
/// Title"); a name met twice keeps its first layer.
fn layer_paths(p: &Project, ids: &[String]) -> Map<String, Value> {
    fn walk(v: &Value, path: &str, out: &mut Map<String, Value>) {
        let name = v.get("name").and_then(Value::as_str).filter(|n| !n.is_empty());
        let path = match name {
            Some(name) if path.is_empty() => name.to_string(),
            Some(name) => format!("{path}/{name}"),
            None => path.to_string(),
        };
        if let (Some(_), Some(id)) = (name, v.get("id")) {
            out.entry(path.clone()).or_insert_with(|| id.clone());
        }
        for k in v.get("children").and_then(Value::as_array).into_iter().flatten() {
            walk(k, &path, out);
        }
    }
    let mut out = Map::new();
    for v in ids.iter().filter_map(|id| p.find(id)) {
        walk(v, "", &mut out);
    }
    out
}

/// Device size if the node is a screen of a device page (top-level or in a scenario section).
pub(super) fn screen_device(p: &Project, id: &str) -> Option<(f32, f32)> {
    let page = &p.pages[p.page_of(id)?];
    let size = page.device?;
    let parent = p.parent_of(id)?;
    if parent == page.id {
        return Some(size);
    }
    let parent_node = p.find(&parent)?;
    (parent_node.get("type").and_then(Value::as_str) == Some("section")
        && p.parent_of(&parent)? == page.id)
        .then_some(size)
}

/// Most layers an `update` answers with their outline; a larger batch gets one line.
const OUTLINED: usize = 3;

pub(super) fn update(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    let updates = match a.get("updates") {
        Some(Value::Array(u)) => u.clone(),
        Some(Value::Object(o)) => vec![Value::Object(o.clone())],
        _ => return Err("'updates' must be an array of {id, ...props}".into()),
    };
    let mut warnings = vec![];
    let mut ids = vec![];
    // New children: the agent needs their ids, so the answer outlines each layer, whole.
    let mut new_children = false;
    for mut u in updates {
        let id = u
            .get("id")
            .and_then(Value::as_str)
            .ok_or("each update needs an 'id'")?
            .to_string();
        import_assets(store, &p.id, &mut u, &mut warnings);
        let mut patch = u.as_object().cloned().unwrap_or_default();
        patch.remove("id");
        // New children get their ids first; `null` (remove the prop) is applied below.
        match patch.get_mut("children") {
            Some(Value::Null) => {
                return Err(format!("{id}: `children: null` would delete every layer inside it: `delete` the layers to remove, or give the new `children`; nothing changed"));
            }
            Some(Value::Array(list)) => {
                new_children = true;
                for k in list.iter_mut() {
                    check_keys(k, &mut warnings);
                    p.assign_ids(k, false);
                }
                // Every layer inside goes (new children get new ids): said, so that a patch
                // meant for one child is not a silent loss.
                let mut gone = HashSet::new();
                p.find(&id).and_then(|n| n.get("children")).and_then(Value::as_array).into_iter().flatten().for_each(|k| collect_ids(k, &mut gone));
                if !gone.is_empty() {
                    warnings.push(format!("{id}: the {} layers inside it replaced by the new children (`history` action=undo brings them back)", gone.len()));
                }
            }
            _ => {}
        }
        let device = screen_device(&p, &id);
        let node = p
            .find_mut(&id)
            .ok_or_else(|| format!("node '{id}' not found"))?;
        let obj = node.as_object_mut().ok_or("bad node")?;
        for (k, v) in patch {
            if v.is_null() {
                obj.remove(&k);
            } else {
                obj.insert(k, v);
            }
        }
        // Screens of device pages keep the page width.
        if obj.contains_key("w")
            && let Some((w, _)) = device
            && obj.get("w").and_then(Value::as_f64).is_none_or(|x| (x as f32 - w).abs() > 0.5)
            && model::node_type(obj) == "frame"
            && !obj.contains_key("component")
        {
            warnings.push(format!("{id}: screens of this page are {w} wide; width kept"));
            obj.insert("w".into(), json!(w));
        }
        key_warnings(&id, obj, &mut warnings);
        // A layer patched twice is one layer changed.
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    save_edit(store, &mut p, &mut warnings)?;
    warnings.extend(botgma_core::rules::drawn_elsewhere(&p, &ids));
    // A batch is answered in one line: the agent knows what it patched. Up to OUTLINED layers,
    // with `outline` or with new children, each gets its outline.
    let one_line = ids.len() > OUTLINED && !new_children && !a.get("outline").and_then(Value::as_bool).unwrap_or(false);
    let render = a.get("render").and_then(Value::as_bool).unwrap_or(false);
    // New children: outlined and named by path, as `add` gives them.
    if new_children {
        let data = json!({"ids": ids, "layers": layer_paths(&p, &ids)});
        return with_data(new_layers_report(store, &p, &ids, warnings, render), data);
    }
    with_data(report(store, &p, &ids, one_line, warnings, render, 1), json!({"ids": ids}))
}

pub(super) fn move_nodes(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    let ids = id_list(a)?;
    let mut msgs = vec![];
    let mut warnings = vec![];
    let mut index = a.get("index").and_then(Value::as_u64).map(|i| i as usize);
    let target = s(a, "parent").map(|par| parent_id(&p, par));
    for id in &ids {
        let (mut node, old_parent, old_idx) = p
            .remove(id)
            .ok_or_else(|| format!("node '{id}' not found"))?;
        let parent = target.clone().unwrap_or(old_parent.clone());
        if botgma_core::store::find_in(std::slice::from_ref(&node), &parent).is_some() {
            return Err(format!("cannot move '{id}' inside itself"));
        }
        // Into another parent: that page's rules, as for a layer added there.
        if parent != old_parent {
            botgma_core::rules::prepare_nodes(&p, &parent, std::slice::from_mut(&mut node), &mut warnings)?;
        }
        let list = p.children_mut(&parent)?;
        let at = index
            .unwrap_or(if parent == old_parent {
                old_idx
            } else {
                list.len()
            })
            .min(list.len());
        list.insert(at, node);
        if let Some(i) = index.as_mut() {
            *i += 1;
        }
        msgs.push(format!("{id} → {parent}[{at}]"));
    }
    let mut text = format!("moved {}", msgs.join(", "));
    append_warnings(&mut text, &warnings);
    saved(store, &mut p, text)
}

pub(super) fn duplicate(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    let ids = id_list(a)?;
    let mut new_ids = vec![];
    let mut notes = vec![];
    let target = s(a, "parent").map(|par| parent_id(&p, par));
    // Each page's right edge, laid out once: copies line up past it, each 80 px after the last.
    let mut right_edges: std::collections::HashMap<usize, f32> = std::collections::HashMap::new();
    for id in &ids {
        let mut copy = p
            .find(id)
            .cloned()
            .ok_or_else(|| format!("node '{id}' not found"))?;
        let parent = p.parent_of(id).ok_or_else(|| format!("node '{id}' not found"))?;
        let top_level = p.pages.iter().any(|pg| pg.id == parent);
        // Top-level copies go to the right of everything on the page, so they never overlap.
        let dx = a
            .get("dx")
            .and_then(Value::as_f64)
            .map(|v| v as f32)
            .unwrap_or_else(|| {
                if !top_level || s(a, "parent").is_some() {
                    return 0.0;
                }
                let idx = p.page_of(id).unwrap_or(0);
                let right_edge = right_edges.entry(idx).or_insert_with(|| {
                    let b = render::page(store, &p, idx, Mode::Web, 0.0, false).bounds;
                    b.0 + b.2
                });
                let Some(b) = render::bounds(store, &p, id) else { return 40.0 };
                let dx = *right_edge + 80.0 - b.0;
                *right_edge += 80.0 + b.2;
                dx
            });
        let dy = a.get("dy").and_then(Value::as_f64).unwrap_or(0.0) as f32;
        p.assign_ids(&mut copy, false);
        if let Some(o) = copy.as_object_mut() {
            o.remove("component");
            for (k, d) in [("x", dx), ("y", dy)] {
                if d != 0.0 {
                    let cur = o.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
                    o.insert(k.into(), json!(cur + d));
                }
            }
        }
        let new_id = copy["id"].as_str().unwrap_or_default().to_string();
        let target = target.clone().unwrap_or(parent.clone());
        // Into another parent: that page's rules, as for a layer added there.
        if target != parent {
            botgma_core::rules::prepare_nodes(&p, &target, std::slice::from_mut(&mut copy), &mut notes)?;
        }
        let list = p.children_mut(&target)?;
        let pos = list
            .iter()
            .position(|v| v.get("id").and_then(Value::as_str) == Some(id))
            .map(|i| i + 1)
            .unwrap_or(list.len());
        list.insert(pos, copy);
        new_ids.push(new_id);
    }
    save_edit(store, &mut p, &mut notes)?;
    let data = json!({"ids": new_ids});
    with_data(report(store, &p, &new_ids, false, notes, false, 1), data)
}

/// The maquette in the variable mode asked (`mode`: light, dark…), like the app's theme switch.
fn in_mode(p: Project, a: &Map<String, Value>) -> std::sync::Arc<Project> {
    botgma_core::viewer::themed(std::sync::Arc::new(p), s(a, "mode"))
}

pub(super) fn render_tool(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let p = in_mode(load_project(store, a)?, a);
    let asked = a.get("scale").and_then(Value::as_f64).map(|v| v as f32);
    let mut target = s(a, "id").map(str::to_string);
    let r = match s(a, "id") {
        Some(id) => {
            // A layer that is not there is not found, not taken for a hidden one.
            node_page(&p, id)?;
            let mut r = render::node(store, &p, id, Mode::Raster, s(a, "background"))?;
            let root = id.split('/').next().unwrap_or(id).to_string();
            r.warnings = warnings_for(r.warnings, &subtree_ids(&p, &[root]));
            r
        }
        None => {
            let idx = page_idx(store, &p, a)?;
            target = Some(p.pages[idx].id.clone());
            let r = render::page(store, &p, idx, Mode::Raster, 40.0, true);
            let fit = auto_scale(r.bounds.2, r.bounds.3);
            if asked.is_none() && fit < MIN_PAGE_SCALE {
                // A whole page that small is a blur: list what can be rendered instead.
                let pg = &p.pages[idx];
                return Ok(vec![Content::Text(format!(
                    "page \"{}\" is {}×{}: a render at {:.2}× would be unreadable. Render one screen or section with `id` (or pass `scale` to force it):\n{}",
                    pg.name,
                    r.bounds.2.round(),
                    r.bounds.3.round(),
                    fit,
                    render::outline(store, &p, idx, None, 2, false)?
                ))]);
            }
            r
        }
    };
    let scale = asked.unwrap_or_else(|| auto_scale(r.bounds.2, r.bounds.3));
    let png = render::png(&r.svg, scale)?;
    let mut text = format!(
        "{}×{} at {}x",
        r.bounds.2.round(),
        r.bounds.3.round(),
        (scale * 100.0).round() / 100.0
    );
    let force = a.get("force").and_then(Value::as_bool).unwrap_or(false);
    let what = format!("{}|{target:?}|{scale}|{:?}|{:?}", store.project_dir(&p.id).display(), s(a, "background"), s(a, "mode"));
    if !render_is_new(what, &png) && !force {
        text = format!("{text}, unchanged since you last rendered it in this session: no image sent (`force: true` sends it)");
        append_warnings(&mut text, &r.warnings);
        return Ok(vec![Content::Text(text)]);
    }
    append_warnings(&mut text, &r.warnings);
    Ok(vec![Content::Image(png), Content::Text(text)])
}

/// The last image of each render (a maquette, layer or page, scale…) the agent received: the
/// same one is not sent again, as each costs it about w × h / 750 tokens.
static SENT_RENDERS: std::sync::Mutex<Option<std::collections::HashMap<String, u64>>> = std::sync::Mutex::new(None);

thread_local! {
    /// Renders of the call being answered, sent once the answer reaches the agent
    /// ([`renders_delivered`]).
    static PENDING_RENDERS: std::cell::RefCell<Vec<(String, u64)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Whether `png` is not the image of `what` the agent last received; if so, it is pending.
fn render_is_new(what: String, png: &[u8]) -> bool {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    png.hash(&mut hasher);
    let hash = hasher.finish();
    let sent = SENT_RENDERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if sent.as_ref().and_then(|s| s.get(&what)) == Some(&hash) {
        return false;
    }
    PENDING_RENDERS.with_borrow_mut(|p| p.push((what, hash)));
    true
}

/// The image of the last render was left out of the answer (past the images an `execute`
/// attaches): the next render of it sends it again.
pub(super) fn render_left_out() {
    PENDING_RENDERS.with_borrow_mut(|p| p.pop());
}

/// The answer with this thread's pending renders reached the agent (`true`), or not (a failed
/// call): the next render of each sends it again.
pub(super) fn renders_delivered(delivered: bool) {
    let pending = PENDING_RENDERS.take();
    if delivered {
        let mut sent = SENT_RENDERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        sent.get_or_insert_default().extend(pending);
    }
}

pub(super) fn export(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let p = in_mode(load_project(store, a)?, a);
    let id = s(a, "id");
    let format = s(a, "format")
        .map(str::to_string)
        .or_else(|| s(a, "path").and_then(render::format_of))
        .unwrap_or_else(|| "png".into());
    let idx = match id {
        Some(_) => 0,
        None => page_idx(store, &p, a)?,
    };
    let scale = a.get("scale").and_then(Value::as_f64).map_or(render::EXPORT_SCALE, |s| s as f32);
    let bytes = render::export(store, &p, id, idx, &format, scale)?;
    let path = match s(a, "path") {
        Some(path) => botgma_core::store::shellexpand(path),
        None => store
            .exports_dir(&p.id)
            .join(format!("{}.{format}", id.unwrap_or("page").replace('/', "_"))),
    };
    may_write(store, &p.id, &path, a)?;
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(vec![Content::Text(format!("exported {}", path.display()))])
}

/// Refuses to replace a file outside the maquette's exports/ unless the agent says
/// `overwrite`: an agent's `path` could name any file of the user's. Checks every path before
/// one is written, so nothing is half done.
fn may_write(store: &Store, project: &str, path: &std::path::Path, a: &Map<String, Value>) -> Result<(), String> {
    if a.get("overwrite").and_then(Value::as_bool).unwrap_or(false) {
        return Ok(());
    }
    // Resolved, so that neither `..` nor a link leads out of exports/.
    let exports = store.exports_dir(project).canonicalize().ok();
    // A link to nowhere counts: writing it would create its target.
    let taken = std::fs::symlink_metadata(path).is_ok()
        && !exports.as_ref().zip(path.canonicalize().ok()).is_some_and(|(d, f)| f.starts_with(d));
    if !taken {
        return Ok(());
    }
    Err(format!("{} already exists: nothing written; pass `overwrite: true` to replace it, or another `path`", path.display()))
}

pub(super) fn variables_summary(p: &Project) -> String {
    if p.variables.is_empty() {
        return "no variables yet (variables action=set)".into();
    }
    let vars = botgma_core::vars::Vars::new(&p.variables);
    let mut out = String::new();
    for c in &p.variables {
        out += &format!("{} — modes: {}\n", c.name, c.modes.join(", "));
        for (name, def) in &c.vars {
            let values: Vec<String> = c
                .modes
                .iter()
                .map(|m| botgma_core::vars::Vars::raw(def, c, m).to_string())
                .collect();
            let shown = if let Some(first) = values.first().filter(|_| values.windows(2).all(|w| w[0] == w[1])) {
                first.clone()
            } else {
                c.modes
                    .iter()
                    .zip(&values)
                    .map(|(m, v)| format!("{m}: {v}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            out += &format!("  ${name} ({}) = {shown}\n", vars.type_of(name));
        }
    }
    out
}

/// Replace "$old" references (not "$old.more") in every string.
pub(super) fn rename_refs(v: &mut Value, old: &str, new: &str) -> usize {
    match v {
        Value::String(s) if s.contains(old) => {
            let needle = format!("${old}");
            let mut out = String::new();
            let mut rest = s.as_str();
            let mut n = 0;
            while let Some(i) = rest.find(&needle) {
                let after = &rest[i + needle.len()..];
                let boundary = after
                    .chars()
                    .next()
                    .map(|c| {
                        !(c.is_ascii_alphanumeric()
                            || c == '_'
                            || c == '-'
                            || (c == '.'
                                && after[1..].starts_with(|d: char| d.is_ascii_alphanumeric())))
                    })
                    .unwrap_or(true);
                out.push_str(&rest[..i]);
                if boundary {
                    out.push('$');
                    out.push_str(new);
                    n += 1;
                } else {
                    out.push_str(&needle);
                }
                rest = after;
            }
            out.push_str(rest);
            *s = out;
            n
        }
        Value::Array(a) => a.iter_mut().map(|x| rename_refs(x, old, new)).sum(),
        Value::Object(o) => o.values_mut().map(|x| rename_refs(x, old, new)).sum(),
        _ => 0,
    }
}

pub(super) fn variables(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    match s(a, "action").unwrap_or("get") {
        // `list`: what agents often ask for.
        "get" | "list" => Ok(vec![Content::Text(variables_summary(&p))]),
        "set" => {
            let name = s(a, "collection").unwrap_or("Tokens").to_string();
            let modes = strings(a, "modes").map(|m| m.into_iter().filter(|x| !x.trim().is_empty()).collect::<Vec<_>>());
            if p.collection_mut(&name).is_none() {
                if modes.as_ref().is_some_and(Vec::is_empty) {
                    return Err(format!("`modes` of new collection {name} is empty: give at least one mode, e.g. [\"light\", \"dark\"] (or leave it out: one mode, default)"));
                }
                p.variables.push(botgma_core::store::Collection {
                    name: name.clone(),
                    modes: modes.clone().unwrap_or_else(|| vec!["default".into()]),
                    vars: Default::default(),
                });
            }
            let c = p.collection_mut(&name).unwrap();
            let mut warnings = vec![];
            if let Some(m) = modes.filter(|m| !m.is_empty()) {
                let dropped: Vec<&str> = c.modes.iter().filter(|old| !m.contains(old)).map(String::as_str).collect();
                if !dropped.is_empty() {
                    warnings.push(format!("modes removed from {name}: {} (`modes` lists all of them)", dropped.join(", ")));
                }
                c.modes = m;
            }
            if let Some(Value::Object(vars)) = a.get("vars") {
                for (k, v) in vars {
                    if k.starts_with('$') || k.contains(char::is_whitespace) {
                        return Err(format!(
                            "bad variable name '{k}': use letters, digits, '.', '-' or '_'"
                        ));
                    }
                    if v.is_null() {
                        c.vars.remove(k);
                        continue;
                    }
                    if let Value::Object(o) = v {
                        let unknown: Vec<&String> = o
                            .keys()
                            .filter(|m| {
                                !c.modes.contains(m)
                                    && !["value", "values", "type", "scope", "description"]
                                        .contains(&m.as_str())
                            })
                            .collect();
                        if !unknown.is_empty() {
                            warnings.push(format!(
                                "{k}: unknown modes {:?} (collection modes: {})",
                                unknown,
                                c.modes.join(", ")
                            ));
                        }
                    }
                    c.vars.insert(k.clone(), v.clone());
                }
            }
            // Check aliases.
            let vars = botgma_core::vars::Vars::new(&p.variables);
            let mut unknown = vec![];
            for c in &p.variables {
                for v in c.vars.values() {
                    vars.unknown_refs(v, &mut unknown);
                }
            }
            for u in unknown {
                warnings.push(format!("alias to unknown variable '${u}'"));
            }
            save_edit(store, &mut p, &mut warnings)?;
            let mut text = variables_summary(&p);
            append_warnings(&mut text, &warnings);
            Ok(vec![Content::Text(text)])
        }
        "delete" => {
            // A word it does not know could be meant as the variable: deleting the whole
            // collection instead would lose it all.
            known_args(a, &["action", "project", "collection", "names", "name"])?;
            let collection = s(a, "collection");
            if let Some(name) = collection
                && p.collection_mut(name).is_none()
            {
                return Err(format!("collection '{name}' not found"));
            }
            // `names` and `name` both given: every one of them.
            let names = match (strings(a, "names"), strings(a, "name")) {
                (Some(mut many), Some(one)) => {
                    many.extend(one);
                    Some(many)
                }
                (many, one) => many.or(one),
            };
            match names {
                // Without `collection`, from every collection that holds it.
                Some(names) => {
                    let mut missing = vec![];
                    for n in &names {
                        let n = n.trim_start_matches('$');
                        let holders = p.variables.iter_mut().filter(|c| collection.is_none_or(|w| c.name.eq_ignore_ascii_case(w)));
                        if holders.filter_map(|c| c.vars.remove(n)).count() == 0 {
                            missing.push(n);
                        }
                    }
                    if !missing.is_empty() {
                        return Err(format!("no variable {} in {}: nothing deleted", missing.join(", "), collection.unwrap_or("any collection")));
                    }
                }
                None => {
                    let name = collection.ok_or("'collection' is required (or `names` of variables)")?;
                    p.variables.retain(|c| !c.name.eq_ignore_ascii_case(name));
                }
            }
            let text = variables_summary(&p);
            saved(store, &mut p, text)
        }
        "rename" => {
            let old = s(a, "name")
                .ok_or("'name' is required")?
                .trim_start_matches('$')
                .to_string();
            let new = s(a, "to")
                .ok_or("'to' is required")?
                .trim_start_matches('$')
                .to_string();
            // Two variables of one name would become one: the other's value would be lost.
            if new != old && p.variables.iter().any(|c| c.vars.contains_key(&new)) {
                return Err(format!("variable '${new}' already exists: delete it or choose another name"));
            }
            let mut found = false;
            for c in p.variables.iter_mut() {
                if let Some(v) = c.vars.remove(&old) {
                    c.vars.insert(new.clone(), v);
                    found = true;
                }
            }
            if !found {
                return Err(format!("variable '{old}' not found"));
            }
            let mut n = 0;
            for c in p.variables.iter_mut() {
                for v in c.vars.values_mut() {
                    n += rename_refs(v, &old, &new);
                }
            }
            for v in p.styles.text.values_mut() {
                n += rename_refs(v, &old, &new);
            }
            for pg in p.pages.iter_mut() {
                for c in pg.children.iter_mut() {
                    n += rename_refs(c, &old, &new);
                }
            }
            saved(store, &mut p, format!("renamed ${old} to ${new} ({n} references updated)"))
        }
        other => Err(format!("unknown action '{other}'")),
    }
}

/// `patch` merged into `target`: objects key by key (a device's values too), null removes a key.
fn merge(target: &mut Value, patch: &Value) {
    let (Some(t), Some(p)) = (target.as_object_mut(), patch.as_object()) else {
        *target = patch.clone();
        return;
    };
    for (k, v) in p {
        match (v, t.get_mut(k)) {
            (Value::Null, _) => {
                t.remove(k);
            }
            // A new object loses its nulls too.
            (Value::Object(_), _) => {
                let slot = t.entry(k.clone()).or_insert_with(|| json!({}));
                if !slot.is_object() {
                    *slot = json!({});
                }
                merge(slot, v);
            }
            _ => {
                t.insert(k.clone(), v.clone());
            }
        }
    }
}

pub(super) fn styles(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    let mut warnings = vec![];
    if let Some(Value::Object(text)) = a.get("text") {
        for (k, v) in text {
            if v.is_null() {
                p.styles.text.remove(k);
            } else if v.is_object() {
                // Merged into the style: a change names only what changes.
                let style = p.styles.text.entry(k.clone()).or_insert_with(|| json!({}));
                merge(style, v);
                warnings.extend(botgma_core::layout::text_style_warnings(k, style));
            } else {
                return Err(format!("text style '{k}' must be an object"));
            }
        }
        save_edit(store, &mut p, &mut warnings)?;
    }
    let mut text = serde_json::to_string(&p.styles.text).unwrap_or_default();
    append_warnings(&mut text, &warnings);
    Ok(vec![Content::Text(text)])
}

/// HTML or JSX + Tailwind for a screen, a component or any layer.
pub(super) fn code(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let p = load_project(store, a)?;
    let id = s(a, "id").ok_or("missing `id`: a screen, a component or any layer (ids from get_tree)")?;
    let format = botgma_core::codegen::Format::parse(s(a, "format"))?;
    // A screen with other device versions gives one mobile-first markup unless told not to.
    let responsive = a.get("responsive").and_then(Value::as_bool).unwrap_or(true);
    Ok(vec![Content::Text(botgma_core::codegen::generate(store, &p, id, format, responsive)?)])
}

pub(super) fn export_tokens(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let p = load_project(store, a)?;
    let format = s(a, "format").unwrap_or("tailwind");
    let (name, content) = botgma_core::tokens_export::file(&p, format)?;
    // `path`: the file, or a folder to write it in (named after the format).
    let path = match s(a, "path").map(botgma_core::store::shellexpand) {
        Some(t) if t.extension().is_some() && !t.is_dir() => t,
        Some(t) => t.join(name),
        None => store.exports_dir(&p.id).join(name),
    };
    may_write(store, &p.id, &path, a)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, &content).map_err(|e| e.to_string())?;
    // The file is on disk: its content is not repeated here (read or copy the file).
    Ok(vec![Content::Text(format!("wrote {} ({} lines)\n", path.display(), content.lines().count()))])
}

/// How many instances of each component the maquette holds, on every page.
fn instance_counts(p: &Project) -> std::collections::HashMap<String, usize> {
    fn walk(v: &Value, out: &mut std::collections::HashMap<String, usize>) {
        if let Some(of) = v.get("of").and_then(Value::as_str) {
            *out.entry(of.to_string()).or_default() += 1;
        }
        for k in v.get("children").and_then(Value::as_array).into_iter().flatten() {
            walk(k, out);
        }
    }
    let mut out = std::collections::HashMap::new();
    p.pages.iter().flat_map(|pg| &pg.children).for_each(|c| walk(c, &mut out));
    out
}

pub(super) fn components(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    match s(a, "action").unwrap_or("list") {
        "list" => {
            // One line per component; `name` lists its variants one by one.
            let only = s(a, "name");
            let mut out = String::new();
            let lib = p.components();
            let ids: Vec<String> = lib
                .iter()
                .filter(|(k, m)| m[0].get("component").and_then(Value::as_str) == Some(k.as_str()))
                .filter(|(k, _)| only.is_none_or(|n| n.eq_ignore_ascii_case(k)))
                .flat_map(|(_, m)| {
                    m.iter()
                        .filter_map(|v| v.get("id").and_then(Value::as_str).map(str::to_string))
                })
                .collect();
            let sizes = render::sizes(store, &p, &ids);
            let size_of = |id: &str| sizes.get(id).map(|b| format!(" {}×{}", b.0.round(), b.1.round())).unwrap_or_default();
            let uses = instance_counts(&p);
            for (key, mains) in lib {
                let name = mains[0]
                    .get("component")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if key != name || only.is_some_and(|n| !n.eq_ignore_ascii_case(name)) {
                    continue;
                }
                if only.is_some() {
                    let note = mains[0].get("note").and_then(Value::as_str).map(|n| format!(" — {n}")).unwrap_or_default();
                    out += &format!("{name}{note}\n");
                    for m in &mains {
                        let id = m.get("id").and_then(Value::as_str).unwrap_or("?");
                        let variant = m.get("variant").map(|v| format!(" variant {v}")).unwrap_or_default();
                        let props = m.get("props").map(|v| format!(" props {v}")).unwrap_or_default();
                        out += &format!("  id {id}{}{variant}{props}\n", size_of(id));
                    }
                    continue;
                }
                // Variant values per property, in order of appearance.
                let mut axes: Vec<(String, Vec<String>)> = vec![];
                for m in &mains {
                    for (k, v) in m.get("variant").and_then(Value::as_object).into_iter().flatten() {
                        let v = v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string());
                        match axes.iter_mut().find(|(ak, _)| ak == k) {
                            Some((_, vals)) if !vals.contains(&v) => vals.push(v),
                            Some(_) => {}
                            None => axes.push((k.clone(), vec![v])),
                        }
                    }
                }
                let first = mains[0].get("id").and_then(Value::as_str).unwrap_or("?");
                let mut line = format!("{name} ({first}{})", size_of(first));
                if !axes.is_empty() {
                    let axes: Vec<String> = axes.iter().map(|(k, v)| format!("{k}={}", v.join("|"))).collect();
                    line += &format!(" · {} variants: {}", mains.len(), axes.join(", "));
                }
                if let Some(props) = mains[0].get("props").filter(|v| v.as_object().is_some_and(|o| !o.is_empty())) {
                    line += &format!(" · props {props}");
                }
                let n = uses.get(name).copied().unwrap_or(0);
                line += &format!(" · {n} instance{}", if n == 1 { "" } else { "s" });
                // Its first sentence: when to use it. The whole description comes with `name`.
                if let Some(note) = mains[0].get("note").and_then(Value::as_str) {
                    let first = note.lines().next().unwrap_or("");
                    let first = first.find(". ").map_or(first, |end| &first[..=end]);
                    line += &format!(" — {first}");
                }
                out += &line;
                out.push('\n');
            }
            Ok(vec![Content::Text(if out.is_empty() {
                match only {
                    Some(n) => format!("no component named '{n}'"),
                    None => "no components".into(),
                }
            } else {
                out
            })])
        }
        "create" => {
            let id = s(a, "id").ok_or("'id' is required")?;
            let name = s(a, "name").ok_or("'name' is required")?.to_string();
            let node = p
                .find_mut(id)
                .ok_or_else(|| format!("node '{id}' not found"))?;
            let o = node.as_object_mut().unwrap();
            if o.contains_key("of") {
                return Err(format!("'{id}' is an instance: detach it first"));
            }
            o.insert("component".into(), Value::String(name.clone()));
            if let Some(d) = s(a, "description") {
                o.insert("note".into(), Value::String(d.to_string()));
            }
            for k in ["variant", "props"] {
                if let Some(v) = a.get(k).filter(|v| v.is_object()) {
                    o.insert(k.into(), v.clone());
                }
            }
            saved(store, &mut p, format!("{id} is now component \"{name}\"; place instances with {{\"of\":\"{name}\"}}"))
        }
        "arrange" => {
            let idx = match s(a, "page") {
                Some(pg) => p.page_index(Some(pg))?,
                None => botgma_core::rules::components_page(&p)
                    .ok_or("no Components page (pages action=ensure_standard)")?,
            };
            let n = botgma_core::rules::arrange_components(store, &mut p, idx);
            let text = format!("arranged {n} component set(s) on page {}", p.pages[idx].name);
            saved(store, &mut p, text)
        }
        "states" => Ok(vec![Content::Text(botgma_core::rules::states_report(&p))]),
        "detach" => {
            let id = s(a, "id").ok_or("'id' is required")?;
            let ctx = render::ctx(store, &p);
            let raw = p
                .find(id)
                .and_then(|v| v.as_object().cloned())
                .ok_or_else(|| format!("node '{id}' not found"))?;
            if !raw.contains_key("of") {
                return Err(format!("'{id}' is not an instance"));
            }
            let mut warnings = vec![];
            let mut expanded =
                botgma_core::components::expand(&raw, id, &ctx.components, &mut |w| {
                    warnings.push(w)
                })
                .ok_or("component not found")?;
            if let Some(Value::Array(kids)) = expanded.get_mut("children") {
                for k in kids.iter_mut() {
                    p.assign_ids(k, false);
                }
            }
            *p.find_mut(id).unwrap() = expanded;
            save_edit(store, &mut p, &mut warnings)?;
            report(store, &p, &[id.to_string()], false, warnings, false, 50)
        }
        other => Err(format!("unknown action '{other}'")),
    }
}

pub(super) fn fonts(store: &Store, a: &Map<String, Value>) -> ToolResult {
    match s(a, "action").unwrap_or("list") {
        "list" => {
            let q = s(a, "query").map(str::to_ascii_lowercase);
            let fams: Vec<String> = text::families()
                .into_iter()
                .filter(|f| {
                    q.as_ref()
                        .map(|q| f.to_ascii_lowercase().contains(q.as_str()))
                        .unwrap_or(true)
                })
                .collect();
            Ok(vec![Content::Text(format!(
                "{} families: {}",
                fams.len(),
                fams.join(", ")
            ))])
        }
        "add" => {
            let family = s(a, "family").ok_or("'family' is required")?;
            let files = text::download_google_font(store, family)?;
            text::reload();
            Ok(vec![Content::Text(format!(
                "installed {} ({} files)",
                family, files
            ))])
        }
        other => Err(format!("unknown action '{other}'")),
    }
}

/// Layers found by name, text, component, type or source file, each with its screen and page.
pub(super) fn find(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let p = load_project(store, a)?;
    let given = |k: &str| s(a, k).map(str::to_string);
    let q = botgma_core::find::Query { name: given("name"), text: given("text"), of: given("of"), ty: given("type"), source: given("source") };
    if q.is_empty() {
        return Err("say what to find: name, text, of (a component), type or source".into());
    }
    let within = s(a, "within");
    // Every page the agent draws on, unless told where.
    let pages: Vec<usize> = match (within, s(a, "page")) {
        (Some(id), _) => vec![p.page_of(id).ok_or_else(|| format!("layer '{id}' not found"))?],
        (None, Some(page)) => vec![p.page_index(Some(page))?],
        (None, None) => (0..p.pages.len()).filter(|&i| !p.pages[i].generated()).collect(),
    };
    let hits = botgma_core::find::find(&p, &pages, within, &q);
    let limit = a.get("limit").and_then(Value::as_u64).map_or(50, |n| n.max(1) as usize);
    let shown = &hits[..hits.len().min(limit)];
    let mut text = String::new();
    for h in shown {
        text += &format!("{} {} {:?}", h.id, h.ty, h.name);
        if let Some(of) = &h.of {
            text += &format!(" of {of:?}");
        }
        if let Some(t) = &h.text {
            text += &format!(" · \"{}\"", render::short(&json!(t), 60));
        }
        match &h.screen {
            Some((id, _)) if *id == h.id => text += " · screen",
            Some((id, name)) => text += &format!(" · in {id} {name:?}"),
            None => {}
        }
        text += &format!(" · {}\n", h.page);
    }
    if hits.is_empty() {
        text = "no layer matches (each field given must match, ignoring case; instances are searched by their props, not their component's layers)".into();
    } else if hits.len() > shown.len() {
        text += &format!("… {} more: narrow it (page, within, another field) or raise `limit`\n", hits.len() - shown.len());
    }
    let found: Vec<Value> = shown
        .iter()
        .map(|h| json!({"id": h.id, "name": h.name, "type": h.ty, "text": h.text, "of": h.of, "screen": h.screen.as_ref().map(|s| &s.0), "page": h.page}))
        .collect();
    let ids: Vec<&str> = shown.iter().map(|h| h.id.as_str()).collect();
    with_data(Ok(vec![Content::Text(text)]), json!({"ids": ids, "hits": found, "total": hits.len()}))
}
