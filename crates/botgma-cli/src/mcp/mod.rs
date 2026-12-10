//! MCP server over stdio (newline-delimited JSON-RPC 2.0): the protocol and the tool dispatch.
//! `schema` describes the tools to the agent, `tools` implements them; `code_mode` exposes them
//! to JavaScript, the default (`botgma mcp --tools` lists them one by one instead).

mod code_mode;
mod schema;
mod tools;

use tools::*;

use base64::Engine;
use botgma_core::model;
use botgma_core::render;
use botgma_core::store::{Page, Project, Store, now_ms};
use botgma_core::svg::Mode;
use botgma_core::{icons, text};
use serde_json::{Map, Value, json};
use std::io::{BufRead, Write};

/// Sent once per session: the workflow and the rules. The prop syntax stays in REFERENCE,
/// read by topic with the `reference` tool, so a session pays only for what it uses.
pub const INSTRUCTIONS: &str = include_str!("../instructions.md");
pub const REFERENCE: &str = include_str!("../reference.md");

/// The instructions sent at `initialize`: the rules, in both modes, then how code mode calls
/// the tools, ending with the task → skill list.
fn instructions(code_mode: bool) -> String {
    let rules = INSTRUCTIONS.trim_end();
    if code_mode {
        let read = "`await botgma.skills({action: \"read\", name})`";
        format!("{rules}\n\n{}\n\n{}", code_mode::INSTRUCTIONS, crate::skills::index(read))
    } else {
        format!("{rules}\n\n{}", crate::skills::index("`skills` action=read `name`"))
    }
}

fn rpc_error(id: Value, code: i64, message: impl std::fmt::Display) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message.to_string()}})
}

/// The reference's sections ("## node — …"): (topic, text after "## ").
fn reference_sections() -> Vec<(&'static str, &'static str)> {
    REFERENCE.split("\n## ").skip(1).map(|s| (s.split(' ').next().unwrap_or(""), s)).collect()
}

/// The reference's topics, in order: what the `reference` tool takes.
fn reference_topics() -> Vec<&'static str> {
    reference_sections().into_iter().map(|(k, _)| k).collect()
}

/// Sections of the reference by topic, or the topics list.
fn reference(topics: &[String]) -> Result<String, String> {
    let sections = reference_sections();
    // An empty topic would match every section.
    let topics: Vec<&str> = topics.iter().map(|t| t.trim()).filter(|t| !t.is_empty()).collect();
    if topics.is_empty() {
        let list: Vec<&str> = sections.iter().map(|(_, s)| s.lines().next().unwrap_or("")).collect();
        return Ok(format!("reference topics (pass `topic`, several at once, or \"all\"):\n{}", list.join("\n")));
    }
    if topics.iter().any(|t| t.eq_ignore_ascii_case("all")) {
        return Ok(REFERENCE.to_string());
    }
    let names = || sections.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(", ");
    let (mut out, mut seen) = (vec![], vec![]);
    for t in topics {
        // Another word (icons, size…): the topic that says it most, rather than an error that
        // costs the agent a call.
        let (k, text) = match sections.iter().find(|(k, _)| k.eq_ignore_ascii_case(t)) {
            Some(found) => *found,
            None => {
                let word = t.to_lowercase();
                // A word of 3 letters or more: a shorter one is in every topic.
                let closest = sections.iter().map(|s| (s.1.to_lowercase().matches(&word).count(), s)).filter(|(n, _)| *n > 0 && word.chars().count() >= 3).max_by_key(|(n, _)| *n);
                let Some((_, found)) = closest else { return Err(format!("unknown topic '{t}' (topics: {}, all)", names())) };
                out.push(format!("(no topic '{t}': the closest is {}; topics: {}, all)", found.0, names()));
                *found
            }
        };
        if !seen.contains(&k) {
            seen.push(k);
            out.push(format!("## {}", text.trim_end()));
        }
    }
    Ok(out.join("\n\n"))
}

enum Content {
    Text(String),
    Image(Vec<u8>),
    /// What the text says, as fields a code mode script reads (`added.id`); the text is enough
    /// for a tool call, which drops it.
    Data(Map<String, Value>),
}

type ToolResult = Result<Vec<Content>, String>;

/// Whether `botgma mcp <args>` serves code mode: always, unless `--tools` asks for one tool per
/// operation. `--code-mode`, from older setups, changes nothing.
pub fn code_mode(args: &[String]) -> bool {
    !args.iter().any(|a| a == "--tools")
}

pub fn run(store: Store, code_mode: bool) {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(&line) else {
            let _ = writeln!(stdout, "{}", rpc_error(Value::Null, -32700, "parse error"));
            let _ = stdout.flush();
            continue;
        };
        if let Some(resp) = handle(&store, &msg, code_mode) {
            let _ = writeln!(stdout, "{resp}");
            let _ = stdout.flush();
        }
    }
}

fn handle(store: &Store, msg: &Value, code_mode: bool) -> Option<Value> {
    // Notes written before the agent's first call are the ones it reads first thing.
    std::sync::LazyLock::force(&STARTED);
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(json!({}));
    let id = id?; // notifications get no response
    let result = match method {
        "initialize" => {
            // Shown in the app while this agent works ("Claude Code is working").
            let client = params
                .pointer("/clientInfo/name")
                .and_then(Value::as_str)
                .unwrap_or("agent");
            let _ = AGENT.set(agent(client));
            let version = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("2025-06-18");
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}, "prompts": {}},
                "serverInfo": {"name": "botgma", "version": env!("CARGO_PKG_VERSION")},
                "instructions": instructions(code_mode),
            })
        }
        "ping" => json!({}),
        "tools/list" if code_mode => json!({"tools": code_mode::tools()}),
        "tools/list" => json!({"tools": schema::tools()}),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            let args = args.as_object().cloned().unwrap_or_default();
            let res = if code_mode {
                catch_panic(|| {
                    set_agent(store, name, &args, false);
                    match name {
                        "search" => code_mode::search(&args),
                        "execute" => code_mode::execute(store, &args),
                        other => Err(format!("unknown tool '{other}' (code mode: search, execute)")),
                    }
                })
            } else {
                run_tool(store, name, &args).and_then(|contents| within_one_answer(name, &args, contents))
            };
            renders_delivered(res.is_ok());
            match res {
                Ok(mut contents) => {
                    // After the tool's own text, which code mode's scripts parse: once per call.
                    let on_project = !NO_PROJECT.contains(&name) || name == "execute";
                    // A bug there loses these lines, not the tool's answer.
                    let notes = catch_panic(|| {
                        let worked = on_project.then(|| worked_on(store, &args)).flatten();
                        Ok(worked.map(|w| [elsewhere(store, &w), unread_notes(store, &w)].into_iter().flatten().map(Content::Text).collect()).unwrap_or_default())
                    });
                    contents.extend(notes.unwrap_or_default());
                    json!({"content": contents.into_iter().filter_map(content_json).collect::<Vec<_>>()})
                }
                Err(e) => {
                    json!({"content": [{"type": "text", "text": format!("Error: {e}")}], "isError": true})
                }
            }
        }
        "resources/list" => json!({"resources": []}),
        "prompts/list" => prompts(),
        "prompts/get" => match prompt(&params, code_mode) {
            Ok(result) => result,
            Err(e) => return Some(rpc_error(id, -32602, e)),
        },
        _ => {
            return Some(rpc_error(id, -32601, format!("unknown method {method}")));
        }
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

/// The skills as MCP prompts: commands the user runs (`/botgma:annotations` in Claude Code)
/// that put the skill's workflow in the conversation.
fn prompts() -> Value {
    let list: Vec<Value> = crate::skills::ALL
        .iter()
        .map(|k| json!({"name": k.prompt, "description": k.description()}))
        .collect();
    json!({"prompts": list})
}

fn prompt(params: &Value, code_mode: bool) -> Result<Value, String> {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let skill = crate::skills::find(name).ok_or_else(|| format!("unknown prompt '{name}'"))?;
    let tools = if code_mode {
        "; each tool it names is `await botgma.<tool>(args)` inside `execute`"
    } else {
        ", using the `botgma` MCP tools"
    };
    Ok(json!({
        "description": skill.description(),
        "messages": [{"role": "user", "content": {"type": "text", "text": format!(
            "Follow the Botgma workflow below (skill {}){tools}.\n\n{}",
            skill.name,
            skill.body()
        )}}]
    }))
}

/// One tool per operation (no code mode to filter it): `get_tree` JSON too long for one answer
/// is refused rather than cut (cut JSON does not parse); code mode's scripts get it whole.
fn within_one_answer(name: &str, args: &Map<String, Value>, contents: Vec<Content>) -> ToolResult {
    let json = name == "get_tree" && s(args, "format") == Some("json");
    let len = contents.iter().map(|c| if let Content::Text(t) = c { t.len() } else { 0 }).sum::<usize>();
    if json && len > MAX_TEXT {
        return Err(format!("this JSON is {len} characters, more than one answer holds ({MAX_TEXT}): pass the `id` of one screen or layer (get_tree without `format` lists them)"));
    }
    Ok(contents)
}

/// Runs one tool for the agent; the app shows it as working, on what the call targets.
/// Its target is read on the agent's arguments, so inside the panic guard too.
fn run_tool(store: &Store, name: &str, args: &Map<String, Value>) -> ToolResult {
    catch_panic(|| {
        // The maquette named (by id, name or folder), looked up once: the steps below read its id.
        let named = s(args, "project")
            .filter(|_| !NO_PROJECT.contains(&name))
            .and_then(|_| project_id(store, args).and_then(|id| store.load_shared(&id)).ok());
        let by_id;
        let args = match &named {
            Some(p) if s(args, "project") != Some(p.id.as_str()) => {
                let mut a = args.clone();
                a.insert("project".into(), p.id.as_str().into());
                by_id = a;
                &by_id
            }
            _ => args,
        };
        // It is the session's from now on, whatever the app opens next.
        if let Some(p) = &named {
            store.choose(&p.id);
        }
        set_agent(store, name, args, true);
        // A change reads the maquette, changes it and saves it as one step: the app and other
        // agents' servers wait for it rather than overwrite it (or have it overwrite theirs).
        let _lock = match WRITES.contains(&name).then(|| project_id(store, args).and_then(|id| store.load_shared(&id))) {
            Some(Ok(p)) => Some(store.lock(&p.id)?),
            // No such maquette: the tool says so.
            _ => None,
        };
        let res = call(store, name, args);
        // A version created or switched to is the one its next edits go to: say it now.
        if name == "versions" {
            set_agent(store, name, args, false);
        }
        res
    })
}

/// The maquette a call worked on: a maquette named in the call is the session's by now, by its
/// id (`run_tool`).
fn worked_on(store: &Store, args: &Map<String, Value>) -> Option<String> {
    store.chosen_project().map_or_else(|| project_id(store, args), Ok).ok()
}

/// When the maquette a call worked on is not the one the user's app shows: says so, so the
/// agent does not describe the wrong one (the user may open another maquette at any time).
fn elsewhere(store: &Store, worked: &str) -> Option<String> {
    let shown = store.active_project().filter(|p| store.exists(p))?;
    (worked != shown).then(|| format!("(you work on {worked}; the user's app shows {shown})"))
}

/// When this server started.
static STARTED: std::sync::LazyLock<u64> = std::sync::LazyLock::new(now_ms);

/// For each maquette (by folder), the time of the user's newest note or reply when this agent
/// last read them (`annotations` list).
static NOTES_READ: std::sync::Mutex<Option<std::collections::HashMap<std::path::PathBuf, u64>>> = std::sync::Mutex::new(None);

/// The agent listed the notes of `project`: none of them is new to it any more.
fn notes_read(store: &Store, project: &str) {
    let newest = botgma_core::annotations::mark_read(store, project);
    let mut read = NOTES_READ.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    read.get_or_insert_default().insert(store.project_dir(project), newest);
}

/// The user wrote notes or replies on `project` that the agent has not read: said after every
/// call, so it hears of them without the user asking it to look.
fn unread_notes(store: &Store, project: &str) -> Option<String> {
    let read = NOTES_READ.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let since = read.as_ref().and_then(|r| r.get(&store.project_dir(project)).copied()).unwrap_or(*STARTED);
    drop(read);
    let (new, _) = botgma_core::annotations::from_user_since(store, project, since);
    (new > 0).then(|| format!("(the user wrote {new} new note(s) or replies on {project}: read them with `annotations`)"))
}

/// The agent's name, as the app shows it.
pub(super) fn agent_name() -> String {
    AGENT.get().map_or("Agent", String::as_str).to_string()
}

/// The T3 Code thread this server's agent works in (T3 Code gives its agents' MCP servers
/// `T3CODE_THREAD_ID`), if any: the notes it adds or answers keep it, and the user's replies go
/// there.
pub(super) fn agent_thread() -> Option<String> {
    std::env::var("T3CODE_THREAD_ID").ok().filter(|t| !t.trim().is_empty())
}

/// The agent working now, for the activity button of the app: its name, the tool it calls, what
/// the call works on ([`focus`]) and how many operations it has run (`calls`, one more for a
/// `new_call`; code mode's `search` and `execute` count the operations they run, not
/// themselves).
fn set_agent(store: &Store, tool: &str, args: &Map<String, Value>, new_call: bool) {
    let name = agent_name();
    let last = store.state().remove("agent").unwrap_or_default();
    let calls = if last["name"] == name.as_str() { last["calls"].as_u64().unwrap_or(0) } else { 0 };
    let mut agent = focus(store, tool, args);
    agent.insert("calls".into(), (calls + u64::from(new_call)).into());
    agent.insert("name".into(), name.into());
    agent.insert("tool".into(), tool.into());
    agent.insert("t".into(), now_ms().into());
    store.set_state("agent", agent.into());
}

/// Tools that read a maquette, change it and save it.
const WRITES: &[&str] = &["pages", "add", "update", "delete", "move", "duplicate", "variables", "styles", "components", "history", "brief"];

/// Tools that work on no maquette, create one, or run other tools (code mode): the activity
/// names no maquette for them.
const NO_PROJECT: &[&str] = &["workspace", "projects", "icons", "fonts", "skills", "reference", "import_figma", "search", "execute"];

/// What a tool call works on: the maquette (`project`), its `page` and `screen` when the
/// arguments name a layer or a page, the `note` an `annotations` call is about, the `doc` a
/// `brief` call reads or writes, and the call's `action`. Read before the call, so a layer it
/// deletes is still named.
fn focus(store: &Store, tool: &str, a: &Map<String, Value>) -> Map<String, Value> {
    let mut out = Map::new();
    if let Some(action) = s(a, "action") {
        out.insert("action".into(), action.into());
    }
    // The document as the brief tool names it ("project" is project.md).
    if let Some(doc) = s(a, "name").filter(|_| tool == "brief").and_then(|n| botgma_core::project_docs::file_name(n).ok()) {
        out.insert("doc".into(), doc.into());
    }
    if NO_PROJECT.contains(&tool) {
        return out;
    }
    let Ok(p) = project_id(store, a).and_then(|id| store.load_shared(&id)) else { return out };
    out.insert("project".into(), p.id.clone().into());
    // The version its edits go to: the maquette's current one.
    if let Ok(v) = botgma_core::versions::list(store, &p.id) {
        out.insert("version".into(), v.index.current.into());
    }
    let first = |k: &str| a.get(k).and_then(Value::as_array).and_then(|v| v.first());
    let first_id = id_list(a).ok().and_then(|ids| ids.into_iter().next());
    // The layer the call targets: an annotations call names notes, and a note its layer.
    let (node, page) = if tool == "annotations" {
        let note = first_id;
        let found = note.as_ref().and_then(|id| {
            botgma_core::annotations::find(store, &p.id, std::slice::from_ref(id)).ok()?.into_iter().next()
        });
        match (note, found) {
            (Some(id), Some(n)) => {
                out.insert("note".into(), id.into());
                (n.node, n.page)
            }
            // A note added on a layer or at a spot of a page; without either it is on the whole
            // maquette, whatever the page.
            _ => {
                let placed = s(a, "id").is_some() || a.contains_key("x");
                (s(a, "id").map(str::to_string), s(a, "page").filter(|_| placed).map(str::to_string))
            }
        }
    } else {
        // What `move` moves, not where to; where `add` adds.
        let parent = s(a, "parent").filter(|_| tool != "move").map(str::to_string);
        let node = s(a, "id")
            .map(str::to_string)
            .or(parent)
            .or(first_id)
            .or_else(|| first("updates").and_then(|u| u.get("id")).and_then(Value::as_str).map(str::to_string));
        (node, s(a, "page").map(str::to_string))
    };
    // A layer inside an instance is `instance/layer`: the instance is the one on the page.
    let node = node.as_deref().and_then(|n| n.split('/').next()).map(str::to_string);
    let idx = node
        .as_deref()
        .and_then(|n| p.page_of(n))
        .or_else(|| page.as_deref().and_then(|pg| p.page_index(Some(pg)).ok()))
        // These default to the page open in the app.
        .or_else(|| ["add", "render", "get_tree"].contains(&tool).then(|| page_idx(store, &p, a).ok()).flatten());
    let Some(pg) = idx.map(|i| &p.pages[i]) else { return out };
    out.insert("page".into(), pg.id.clone().into());
    let screen = match node.as_deref() {
        Some(id) => pg.screen_holding(id),
        // A screen added on the page.
        None if tool == "add" => first("nodes"),
        None => None,
    };
    if let Some(name) = screen.and_then(|sc| sc.get("name")).and_then(Value::as_str).filter(|n| !n.is_empty()) {
        out.insert("screen".into(), name.into());
    }
    out
}

/// A bug in a tool fails that call instead of killing the server.
fn catch_panic(f: impl FnOnce() -> ToolResult) -> ToolResult {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .unwrap_or_else(|_| Err("internal error (panic) — please report".into()))
}

/// The agent using this server: its name in the app, from the MCP client name.
static AGENT: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Agents the app names by a word of their MCP client name. The first match wins (Cursor's
/// client name may also say VS Code).
const AGENTS: &[(&[&str], &str)] = &[
    (&["codex"], "Codex"),
    (&["cursor"], "Cursor"),
    (&["gemini"], "Gemini"),
    (&["windsurf"], "Windsurf"),
    // VS Code's own client: its agent is Copilot (an extension's client name says its own).
    (&["copilot", "visual studio code"], "GitHub Copilot"),
    (&["zed"], "Zed"),
];

/// The known agent a client name is, if any: a word of the name starts with one of its keys.
fn known_agent(client: &str) -> Option<&'static str> {
    let c = client.to_lowercase();
    let words: Vec<&str> = c.split(|ch: char| !ch.is_alphanumeric()).collect();
    AGENTS
        .iter()
        .find(|(keys, _)| keys.iter().any(|k| if k.contains(' ') { c.contains(k) } else { words.iter().any(|w| w.starts_with(k)) }))
        .map(|(_, label)| *label)
}

/// The agent's name in the app. A Claude client is never named after another agent.
fn agent(client: &str) -> String {
    let lower = client.to_ascii_lowercase();
    match lower.as_str() {
        "claude-code" | "claude" => return "Claude Code".into(),
        "claude-ai" => return "Claude".into(),
        _ => {}
    }
    if let Some(label) = known_agent(client).filter(|_| !lower.starts_with("claude")) {
        return label.into();
    }
    let words: Vec<&str> = client.split(['-', '_', ' ']).filter(|w| !w.is_empty()).collect();
    if words.is_empty() { "Agent".into() } else { botgma_core::text::apply_transform(&words.join(" "), Some("capitalize")) }
}

fn content_json(c: Content) -> Option<Value> {
    match c {
        Content::Text(t) => Some(json!({"type": "text", "text": t})),
        Content::Image(png) => Some(json!({
            "type": "image",
            "mimeType": "image/png",
            "data": base64::engine::general_purpose::STANDARD.encode(png),
        })),
        Content::Data(_) => None,
    }
}

// ---------------------------------------------------------------------------------------------

/// Longest tool text: beyond it the agent pays for output it cannot use well.
const MAX_TEXT: usize = 24_000;

/// Text cut at MAX_TEXT characters (on a line end), saying how to ask for less.
fn cap(text: String, hint: &str) -> String {
    cut(text, MAX_TEXT, true, |rest| format!("{} more lines cut: {hint}", rest.lines().filter(|l| !l.is_empty()).count()))
}

/// Text within `max` bytes, cut on a character (on the last line end that fits with
/// `on_line`), then `note` on the part left out.
fn cut(text: String, max: usize, on_line: bool, note: impl FnOnce(&str) -> String) -> String {
    if text.len() <= max {
        return text;
    }
    let end = text.floor_char_boundary(max);
    let end = if on_line { text[..end].rfind('\n').unwrap_or(end) } else { end };
    format!("{}\n… {}", &text[..end], note(&text[end..]))
}

fn s<'a>(a: &'a Map<String, Value>, k: &str) -> Option<&'a str> {
    a.get(k).and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// The strings of argument `k`: an array (non-strings skipped), or one string read as a
/// comma-separated list (agents often send `"names": "a"` or `"modes": "light, dark"`).
fn strings(a: &Map<String, Value>, k: &str) -> Option<Vec<String>> {
    match a.get(k)? {
        Value::String(text) => Some(text.split(',').map(str::trim).filter(|x| !x.is_empty()).map(str::to_string).collect()),
        v => v.as_array().map(|v| v.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()),
    }
}

/// Refuses an argument the action does not read: on a destructive action, a misspelt one
/// would otherwise widen what it destroys.
fn known_args(a: &Map<String, Value>, known: &[&str]) -> Result<(), String> {
    // A client may send every property of the schema, null when unused.
    let unknown: Vec<String> = a.iter().filter(|(k, v)| !v.is_null() && !known.contains(&k.as_str())).map(|(k, _)| format!("'{k}'")).collect();
    if unknown.is_empty() {
        return Ok(());
    }
    Err(format!("unknown argument {} (this action reads: {}): nothing done", unknown.join(", "), known.join(", ")))
}

/// The page of a layer, one inside an instance ("n12/n3", as notes name it) included: that
/// layer must still be in the instance's component.
fn node_page(p: &Project, id: &str) -> Result<usize, String> {
    render::page_holding(p, id)
        .filter(|_| id.rsplit_once('/').is_none_or(|(path, inner)| of_instance(p, path.rsplit('/').next().unwrap_or(path), inner)))
        .ok_or_else(|| format!("node '{id}' not found"))
}

/// Whether layer `inner` is in the component (any variant) that layer `instance` is of.
fn of_instance(p: &Project, instance: &str, inner: &str) -> bool {
    let Some(of) = p.find(instance).and_then(|n| n.get("of")).and_then(Value::as_str) else { return false };
    let lib = p.components();
    let component = botgma_core::components::component_of(of, &lib);
    lib.get(component).is_some_and(|mains| botgma_core::store::find_in(mains, inner).is_some())
}

fn load_project(store: &Store, a: &Map<String, Value>) -> Result<Project, String> {
    store.load(&project_id(store, a)?)
}

/// The maquette a call works on: its `project`, else the one this session opened or worked on,
/// else the maquette of the folder the agent works in, else the last used.
fn project_id(store: &Store, a: &Map<String, Value>) -> Result<String, String> {
    match s(a, "project") {
        // A folder (the project's, or its botgma/): the maquette registered for it, or a
        // maquette of that name. An absolute path (or ~) is looked up as a folder first: a name
        // is found by reading every maquette. A relative one ("web/admin") is a name first: as a
        // folder, it would depend on where the agent runs.
        Some(p) if p.contains('/') || p.starts_with('~') => {
            let folder = || store.project_at(&botgma_core::store::shellexpand(p));
            let named = || store.load_shared(p).ok().map(|m| m.id.clone());
            let found = if p.starts_with('/') || p.starts_with('~') { folder().or_else(named) } else { named().or_else(folder) };
            found.ok_or_else(|| format!("no maquette for the folder {p}: open it first (projects action=open folder=\"{p}\"), or pass the project's id"))
        }
        Some(p) => Ok(p.to_string()),
        None => store
            .chosen_project()
            .or_else(|| std::env::current_dir().ok().and_then(|dir| store.project_at(&dir)))
            .or_else(|| store.active_project().filter(|p| store.exists(p)))
            .or_else(|| store.list().first().map(|(p, _)| p.id.clone()))
            .ok_or_else(|| "no project yet: create one with projects action=create".into()),
    }
}

/// A maquette opened (created, opened or duplicated): the session's, and the one the app opens
/// and shows, at its first page.
fn open_in_app(store: &Store, p: &Project) {
    let first = p.pages.first().map(|pg| pg.id.as_str());
    store.set_active(&p.id, first);
    if let Some(page) = first {
        store.work_on(&p.id, page);
    }
    store.set_state("show", json!({"project": p.id, "page": first, "t": now_ms()}));
}

/// Page index: explicit param, else the page this session works on in this project, else the
/// app's page when it shows this project, else the first page.
fn page_idx(store: &Store, p: &Project, a: &Map<String, Value>) -> Result<usize, String> {
    if let Some(pg) = s(a, "page") {
        return p.page_index(Some(pg));
    }
    if let Some(i) = store.session_page(&p.id).and_then(|pg| p.page_index(Some(&pg)).ok()) {
        return Ok(i);
    }
    let st = store.state();
    if st.get("project").and_then(Value::as_str) == Some(p.id.as_str())
        && let Some(pg) = st.get("page").and_then(Value::as_str)
        && let Ok(i) = p.page_index(Some(pg))
    {
        return Ok(i);
    }
    p.page_index(None)
}

/// A view the app no longer has, which older agents and skills still show: `all` (the overview
/// of every screen) is the first device page with screens; `brief` (the documents' view) and
/// `moodboard` (the whole brief) are the Inspiration page.
fn removed_view(p: &Project, name: &str) -> Option<usize> {
    match name.to_ascii_lowercase().as_str() {
        "all" => p
            .pages
            .iter()
            .position(|pg| pg.device.is_some() && !pg.children.is_empty())
            .or_else(|| p.pages.iter().position(|pg| pg.device.is_some()))
            .or(Some(0)),
        "brief" | "moodboard" => p.pages.iter().position(|pg| pg.kind.as_deref() == Some("inspiration")).or(Some(0)),
        _ => None,
    }
}

fn call(store: &Store, name: &str, a: &Map<String, Value>) -> ToolResult {
    match name {
        "workspace" => workspace(store, a),
        "projects" => projects(store, a),
        "pages" => pages(store, a),
        "get_tree" => {
            let p = load_project(store, a)?;
            let id = s(a, "id");
            let idx = match id {
                Some(id) => node_page(&p, id)?,
                None => page_idx(store, &p, a)?,
            };
            // The authored nodes, whole, for code to filter (code mode): never cut, which would
            // leave JSON that does not parse. One tool per operation: no more than one answer
            // holds. A layer inside an instance ("n12/n3") is its main component's, said in
            // `insideInstance`: changing it changes every instance.
            if s(a, "format") == Some("json") {
                let inside = id.and_then(|id| id.rsplit_once('/'));
                let node = match inside {
                    Some((instance, inner)) => p.find(inner).map(|n| {
                        let mut n = n.clone();
                        if let Some(o) = n.as_object_mut() {
                            o.insert("insideInstance".into(), json!(format!("{instance}: this is its component's layer, the same in every instance; override it on {instance} to change this one")));
                        }
                        n
                    }),
                    None => id.and_then(|id| p.find(id)).cloned(),
                };
                let text = match node {
                    Some(node) => node.to_string(),
                    // Drawn from the brief, variables and icons: no layers of its own to filter.
                    None if p.pages[idx].generated() => {
                        return Err(format!("page \"{}\" is generated: it has no authored layers (get_tree without format lists what it shows)", p.pages[idx].name));
                    }
                    None => serde_json::to_string(&p.pages[idx].children).map_err(|e| e.to_string())?,
                };
                return Ok(vec![Content::Text(text)]);
            }
            // A page: its sections and screens. A node: its whole subtree; props when asked,
            // most calls look for ids and names.
            let depth = a.get("depth").and_then(Value::as_u64).unwrap_or(if id.is_some() { 50 } else { 2 }) as usize;
            let props = a.get("props").and_then(Value::as_bool).unwrap_or(false);
            let pg = &p.pages[idx];
            let head = format!("project {} · page {} \"{}\"\n", p.id, pg.id, pg.name);
            Ok(vec![Content::Text(cap(
                head + &render::outline(store, &p, idx, id, depth, props)?,
                "pass the id of one screen, or a lower depth",
            ))])
        }
        "add" => add(store, a),
        "find" => find(store, a),
        "update" => update(store, a),
        "delete" => {
            let mut p = load_project(store, a)?;
            let ids = id_list(a)?;
            let mut done = vec![];
            for id in &ids {
                if p.remove(id).is_some() {
                    done.push(id.clone());
                } else {
                    return Err(format!("node '{id}' not found"));
                }
            }
            // A main component deleted changes the size of its instances.
            saved(store, &mut p, format!("deleted {}", done.join(", ")))
        }
        "move" => move_nodes(store, a),
        "duplicate" => duplicate(store, a),
        "render" => render_tool(store, a),
        "export" => export(store, a),
        "variables" => variables(store, a),
        "styles" => styles(store, a),
        "export_tokens" => export_tokens(store, a),
        "code" => code(store, a),
        "components" => components(store, a),
        "icons" => {
            let q = s(a, "query").unwrap_or("");
            let limit = a.get("limit").and_then(Value::as_u64).unwrap_or(40) as usize;
            let hits = icons::search(q, limit);
            Ok(vec![Content::Text(if hits.is_empty() {
                format!("no icon matches '{q}' ({} icons available)", icons::count())
            } else {
                hits.join(", ")
            })])
        }
        "fonts" => fonts(store, a),
        "history" => {
            let p = load_project(store, a)?;
            // No default: a call without `action` (code mode does not check the schema) must
            // not take back the user's work.
            let undo = match s(a, "action") {
                Some("undo") => true,
                Some("redo") => false,
                Some(other) => return Err(format!("unknown action '{other}': undo or redo")),
                None => return Err("action required: undo or redo".into()),
            };
            let steps = a.get("steps").and_then(Value::as_u64).unwrap_or(1).max(1);
            let mut done = 0;
            for _ in 0..steps {
                if store.step(&p.id, undo)? {
                    done += 1;
                } else {
                    break;
                }
            }
            Ok(vec![Content::Text(format!(
                "{} {done} step(s)",
                if undo { "undid" } else { "redid" }
            ))])
        }
        "versions" => versions(store, a),
        "show" => {
            let p = load_project(store, a)?;
            let id = s(a, "id");
            let removed = s(a, "page").filter(|pg| p.page_index(Some(pg)).is_err()).and_then(|pg| removed_view(&p, pg));
            let idx = match id {
                Some(id) => node_page(&p, id)?,
                None => match removed {
                    Some(i) => i,
                    None => page_idx(store, &p, a)?,
                },
            };
            let bounds = id.and_then(|id| render::bounds(store, &p, id));
            let page_id = p.pages[idx].id.clone();
            // A suggestion: the app's view stays where the user put it.
            store.work_on(&p.id, &page_id);
            store.set_state(
                "show",
                json!({"project": p.id, "page": page_id, "id": id, "bounds": bounds.map(|b| [b.0, b.1, b.2, b.3]), "mode": s(a, "mode"), "t": now_ms()}),
            );
            Ok(vec![Content::Text(format!(
                "suggested {} / {}{} in the user's Botgma app",
                p.id,
                p.pages[idx].name,
                id.map(|i| format!(" / {i}")).unwrap_or_default()
            ))])
        }
        "import_figma" => {
            let url = s(a, "url").unwrap_or("local");
            if s(a, "url").is_none() && s(a, "file").is_none() {
                return Err(
                    "give a .fig `file` (Figma > File > Save local copy) or a Figma `url`".into(),
                );
            }
            let opts = botgma_core::figma::Options {
                name: s(a, "name").map(str::to_string),
                pages: strings(a, "pages").unwrap_or_default(),
                refresh: a.get("refresh").and_then(Value::as_bool).unwrap_or(false),
                detach: a.get("detach").and_then(Value::as_bool).unwrap_or(false),
                from_file: s(a, "file").map(botgma_core::store::shellexpand),
            };
            let r = botgma_core::figma::import(store, url, &opts)?;
            Ok(vec![Content::Text(format!(
                "{}\nopen in the Botgma app; use get_tree / render to inspect it",
                botgma_core::figma::report_text(&r)
            ))])
        }
        "audit" => {
            let p = load_project(store, a)?;
            Ok(vec![Content::Text(botgma_core::rules::audit(store, &p))])
        }
        "skills" => skills(a),
        "annotations" => annotations(store, a),
        "brief" => brief(store, a),
        "selection" => selection(store),
        "reference" => {
            let topics: Vec<String> = match a.get("topic") {
                Some(Value::String(t)) => t.split([',', ' ']).filter(|t| !t.is_empty()).map(str::to_string).collect(),
                _ => strings(a, "topic").unwrap_or_default(),
            };
            Ok(vec![Content::Text(reference(&topics)?)])
        }
        other => Err(format!("unknown tool '{other}'")),
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    fn store(name: &str) -> (std::path::PathBuf, Store) {
        // Texts are measured with the system fonts, loaded once for all the tests.
        static FONTS: std::sync::Once = std::sync::Once::new();
        FONTS.call_once(|| text::init(&[]));
        let dir = std::env::temp_dir().join(format!("botgma-mcp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        (dir.clone(), Store::open_at(dir.join("machine"), dir.join("workspace")))
    }

    #[test]
    fn code_mode_is_the_default() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(code_mode(&args(&[])));
        // Older setups name it: still code mode.
        assert!(code_mode(&args(&["--code-mode"])));
        assert!(!code_mode(&args(&["--tools"])));
        let (_dir, store) = store("default-mode");
        let list = handle(&store, &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}), code_mode(&[])).unwrap();
        let names: Vec<&str> = list["result"]["tools"].as_array().into_iter().flatten().filter_map(|t| t["name"].as_str()).collect();
        assert_eq!(names, ["search", "execute"]);
    }

    /// The id of the first layer named `name`.
    pub(super) fn first_named(nodes: &[Value], name: &str) -> Option<String> {
        nodes.iter().find_map(|n| {
            if n["name"] == name {
                return n["id"].as_str().map(str::to_string);
            }
            first_named(n["children"].as_array().map_or(&[][..], Vec::as_slice), name)
        })
    }

    #[test]
    fn layers_and_maquettes_named_as_notes_and_folders_name_them() {
        let (dir, store) = store("paths");
        let folder = dir.join("code").join("kwitzy");
        let (out, failed) = tool(&store, "projects", json!({"action": "open", "folder": folder}));
        assert!(!failed && out.starts_with("active project: kwitzy"), "{out}");
        tool(&store, "add", json!({"project": "kwitzy", "page": "Components", "nodes": [{"name": "Button", "component": "Button", "layout": "row", "padding": 8, "children": [{"name": "Label", "text": "Go"}]}]}));
        tool(&store, "add", json!({"project": "kwitzy", "page": "Mobile", "nodes": [{"name": "Home", "w": 390, "h": 844, "layout": "column", "children": [{"name": "Cta", "of": "Button"}]}]}));
        let p = store.load("kwitzy").unwrap();
        let all: Vec<Value> = p.pages.iter().flat_map(|pg| pg.children.clone()).collect();
        // A layer inside an instance, as a note on it names it.
        let instance = first_named(&all, "Cta").unwrap();
        let path = format!("{instance}/{}", first_named(&all, "Label").unwrap());
        let (out, failed) = tool(&store, "get_tree", json!({"project": "kwitzy", "id": path}));
        assert!(!failed && out.contains("\"Go\"") && !out.contains("Cta"), "{out}");
        let (out, failed) = tool(&store, "get_tree", json!({"project": "kwitzy", "id": path, "format": "json"}));
        let node: Value = serde_json::from_str(&out).unwrap();
        assert!(!failed && node["text"] == "Go" && node["insideInstance"].as_str().unwrap().starts_with(&instance), "{out}");
        // A layer its component no longer has (gone, now in a screen, in another component):
        // not found, never the whole page or another layer.
        tool(&store, "add", json!({"project": "kwitzy", "page": "Components", "nodes": [{"name": "Card", "component": "Card", "children": [{"name": "Body", "text": "x"}]}]}));
        let p = store.load("kwitzy").unwrap();
        let all: Vec<Value> = p.pages.iter().flat_map(|pg| pg.children.clone()).collect();
        let (screen, body) = (first_named(&all, "Home").unwrap(), first_named(&all, "Body").unwrap());
        for (call, inner) in [("get_tree", "n999"), ("show", "n999"), ("get_tree", screen.as_str()), ("get_tree", body.as_str())] {
            let (out, failed) = tool(&store, call, json!({"project": "kwitzy", "id": format!("{instance}/{inner}"), "format": "json"}));
            assert!(failed && out.contains("not found"), "{call}: {out}");
        }
        // Nor is a note added on it, nor a render said to be of a hidden layer.
        let missing = format!("{instance}/n999");
        let (out, failed) = tool(&store, "annotations", json!({"project": "kwitzy", "action": "add", "id": missing, "text": "Bigger?"}));
        assert!(failed && out.contains("not found"), "{out}");
        assert!(botgma_core::annotations::list(&store, "kwitzy").is_empty());
        let (out, failed) = tool(&store, "render", json!({"project": "kwitzy", "id": missing}));
        assert!(failed && out.contains("not found"), "{out}");
        let (out, failed) = tool(&store, "show", json!({"project": "kwitzy", "id": path}));
        assert!(!failed, "{out}");
        assert!(store.state()["show"]["bounds"].is_array(), "the app goes to it");
        // The project named by its folder, or its botgma/ folder.
        for named in [folder.clone(), folder.join("botgma")] {
            let (out, failed) = tool(&store, "get_tree", json!({"project": named, "page": "Mobile"}));
            assert!(!failed && out.starts_with("project kwitzy"), "{out}");
        }
        let (out, failed) = tool(&store, "get_tree", json!({"project": dir.join("elsewhere")}));
        assert!(failed && out.contains("open it first"), "{out}");
        // Named by its folder, it is the session's maquette, as by its id.
        tool(&store, "projects", json!({"action": "create", "name": "iOS/Android"}));
        assert_ne!(store.chosen_project().as_deref(), Some("kwitzy"));
        tool(&store, "get_tree", json!({"project": folder, "page": "Mobile"}));
        assert_eq!(store.chosen_project().as_deref(), Some("kwitzy"));
        // A maquette whose name has a slash is still named by it.
        let (out, failed) = tool(&store, "get_tree", json!({"project": "iOS/Android", "page": "Mobile"}));
        assert!(!failed && !out.starts_with("project kwitzy"), "{out}");
        // Deleted by its folder too, and only when named.
        let (out, failed) = tool(&store, "projects", json!({"action": "delete"}));
        assert!(failed && out.contains("'project' is required"), "{out}");
        let (out, failed) = tool(&store, "projects", json!({"action": "delete", "project": folder}));
        assert!(!failed && out.starts_with("moved project kwitzy"), "{out}");
        assert!(!store.exists("kwitzy"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn adding_a_hidden_layer_still_names_its_id() {
        let (dir, store) = store("hidden-add");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        tool(&store, "add", json!({"page": "Mobile", "nodes": [{"name": "Home", "w": 390, "h": 844, "layout": "column"}]}));
        let home = first_named(&store.load("demo").unwrap().pages.iter().flat_map(|pg| pg.children.clone()).collect::<Vec<_>>(), "Home").unwrap();
        // Hidden (shown later, or by a prop of its component): not drawn, still named.
        let (out, failed) = tool(&store, "add", json!({"parent": home, "nodes": [{"name": "Sent line", "visible": false, "layout": "column"}]}));
        let added = first_named(&store.load("demo").unwrap().pages.iter().flat_map(|pg| pg.children.clone()).collect::<Vec<_>>(), "Sent line").unwrap();
        assert!(!failed && out.starts_with(&added), "{out}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_worktree_works_on_its_main_checkouts_maquette() {
        let (dir, store) = store("worktree");
        let main = dir.join("code").join("kwitzy");
        std::fs::create_dir_all(&main).unwrap();
        let git = |args: &[&str]| {
            let ok = std::process::Command::new("git").arg("-C").arg(&main).args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"]).args(args).output().unwrap().status.success();
            assert!(ok, "git {args:?}");
        };
        git(&["init", "-q"]);
        git(&["commit", "-q", "--allow-empty", "-m", "start"]);
        let wt = dir.join("worktrees").join("feature");
        git(&["worktree", "add", "-q", wt.to_str().unwrap()]);
        tool(&store, "projects", json!({"action": "open", "folder": main}));
        // Opened from the worktree, or an agent started in it: the main checkout's maquette.
        let (out, failed) = tool(&store, "projects", json!({"action": "open", "folder": wt}));
        assert!(!failed && out.starts_with("active project: kwitzy\na worktree"), "{out}");
        assert!(!wt.join("botgma").exists(), "no second maquette");
        assert_eq!(store.project_at(&wt).as_deref(), Some("kwitzy"));
        assert_eq!(store.list().len(), 1);
        // A folder of the worktree opened as a project of its own (the main checkout had none
        // then) keeps its maquette, and is not sent to the main's.
        let own = wt.join("app");
        tool(&store, "projects", json!({"action": "open", "folder": own}));
        std::fs::create_dir_all(main.join("app")).unwrap();
        let (out, _) = tool(&store, "projects", json!({"action": "open", "folder": own}));
        assert!(out.starts_with("active project: app\n") && !out.contains("a worktree"), "{out}");
        // The edit hook names the worktree's UI files by their path in the project.
        std::fs::create_dir_all(wt.join("src")).unwrap();
        std::fs::write(wt.join("src").join("Home.tsx"), "export const Home = () => <main className=\"p-4\" />;\n").unwrap();
        let said = botgma_core::sync::after_edit(|| store.clone(), &wt, "src/Home.tsx");
        assert!(said.as_deref().is_some_and(|s| s.contains("src/Home.tsx")), "{said:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Calls a tool like an agent does; returns its text and whether it failed.
    fn tool(store: &Store, name: &str, args: Value) -> (String, bool) {
        let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": args}});
        let res = handle(store, &msg, false).unwrap();
        let text = res["result"]["content"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|c| c["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        (text, res["result"]["isError"] == true)
    }

    /// Calls a tool; returns the types of its content ("text", "image").
    fn content_types(store: &Store, name: &str, args: Value) -> Vec<String> {
        let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": args}});
        let res = handle(store, &msg, false).unwrap();
        res["result"]["content"].as_array().unwrap().iter().map(|c| c["type"].as_str().unwrap_or_default().to_string()).collect()
    }

    #[test]
    fn an_image_already_sent_is_not_sent_again() {
        let (dir, store) = store("render-again");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        tool(&store, "add", json!({"project": "demo", "page": "Mobile", "nodes": [{"name": "Card", "w": 120, "h": 80, "fill": "#3366ff"}]}));
        let card = id_named(&store, "Card");
        let render = |extra: Value| {
            let mut args = json!({"project": "demo", "id": card});
            args.as_object_mut().unwrap().extend(extra.as_object().cloned().unwrap_or_default());
            content_types(&store, "render", args)
        };
        assert_eq!(render(json!({})), ["image", "text"]);
        let (out, _) = tool(&store, "render", json!({"project": "demo", "id": card}));
        assert!(out.contains("unchanged") && out.contains("force"), "{out}");
        assert_eq!(render(json!({"force": true})), ["image", "text"]);
        // Another scale, or a change, is a new image.
        assert_eq!(render(json!({"scale": 2})), ["image", "text"]);
        tool(&store, "update", json!({"project": "demo", "updates": [{"id": card, "fill": "#ff0000"}]}));
        assert_eq!(render(json!({})), ["image", "text"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn adding_a_screen_outlines_two_levels_and_says_where_the_rest_is() {
        let (dir, store) = store("add-depth");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        let (out, failed) = tool(&store, "add", json!({"project": "demo", "page": "Mobile", "nodes": [{"name": "Home", "w": 390, "h": 844, "layout": "column", "children": [
            {"name": "Header", "layout": "row", "children": [{"name": "Title", "text": "Hi"}]}]}]}));
        assert!(!failed && out.contains("\"Header\"") && !out.contains("\"Title\"") && out.contains("deeper layers"), "{out}");
        let (out, _) = tool(&store, "add", json!({"project": "demo", "page": "Mobile", "nodes": [{"name": "Flat", "w": 390, "h": 844, "layout": "column", "children": [{"name": "Only", "text": "x"}]}]}));
        assert!(out.contains("\"Only\"") && !out.contains("deeper layers"), "{out}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_users_new_notes_are_said_after_every_call_until_read() {
        use botgma_core::annotations::{self, Author};
        let (dir, store) = store("new-notes");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        let (out, _) = tool(&store, "get_tree", json!({"project": "demo", "page": "Mobile"}));
        assert!(!out.contains("new note"), "{out}");
        let note = annotations::add(&store, "demo", Author::User, None, None, "Bigger title", (None, None)).unwrap();
        let (out, _) = tool(&store, "get_tree", json!({"project": "demo", "page": "Mobile"}));
        assert!(out.ends_with("(the user wrote 1 new note(s) or replies on demo: read them with `annotations`)"), "{out}");
        tool(&store, "annotations", json!({"project": "demo"}));
        let (out, _) = tool(&store, "get_tree", json!({"project": "demo", "page": "Mobile"}));
        assert!(!out.contains("new note"), "{out}");
        std::thread::sleep(std::time::Duration::from_millis(2));
        annotations::reply(&store, "demo", &note.id, Author::User, "And bolder").unwrap();
        // Code mode says it once per execute, after its result.
        let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "execute", "arguments": {"code": "async () => { await botgma.get_tree({project: \"demo\", page: \"Mobile\"}); return 1; }"}}});
        let res = handle(&store, &msg, true).unwrap();
        let texts: Vec<&str> = res["result"]["content"].as_array().unwrap().iter().filter_map(|c| c["text"].as_str()).collect();
        assert_eq!(texts, ["1", "(the user wrote 1 new note(s) or replies on demo: read them with `annotations`)"]);
        // The agent's own notes are not news to it.
        tool(&store, "annotations", json!({"project": "demo"}));
        tool(&store, "annotations", json!({"project": "demo", "action": "add", "text": "Done?"}));
        let (out, _) = tool(&store, "get_tree", json!({"project": "demo", "page": "Mobile"}));
        assert!(!out.contains("new note"), "{out}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_screen_changed_on_one_device_names_its_other_drawings() {
        let (dir, store) = store("elsewhere");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        let screen = |page: &str, name: &str, w: u32| tool(&store, "add", json!({"project": "demo", "page": page, "nodes": [{"name": name, "w": w, "h": 800, "layout": "column", "children": [{"name": "Title", "text": "Hi"}]}]}));
        screen("Mobile", "Home", 390);
        // A new state, or a new screen drawn on another device, changes no screen.
        let (out, _) = screen("Mobile", "Home · empty", 390);
        assert!(!out.contains("also drawn"), "{out}");
        let (out, _) = screen("Desktop", "Home", 1440);
        assert!(!out.contains("also drawn"), "{out}");
        let p = store.load("demo").unwrap();
        let named = |page: &str, name: &str| first_named(&p.page(Some(page)).unwrap().children, name).unwrap();
        let (mobile, empty, desktop) = (named("Mobile", "Home"), named("Mobile", "Home · empty"), named("Desktop", "Home"));
        let title = first_named(&[p.find(&mobile).unwrap().clone()], "Title").unwrap();
        let (out, _) = tool(&store, "update", json!({"project": "demo", "updates": [{"id": title, "text": "Hello"}]}));
        assert!(out.contains(&format!("'Home' ({mobile}, page Mobile) is also drawn as 'Home · empty' ({empty}, page Mobile), 'Home' ({desktop}, page Desktop)")), "{out}");
        // Changed on each of them in one batch: nothing to say.
        let titles: Vec<Value> = [&mobile, &empty, &desktop].iter().map(|s| json!({"id": first_named(&[p.find(s).unwrap().clone()], "Title").unwrap(), "text": "Hello"})).collect();
        let (out, _) = tool(&store, "update", json!({"project": "demo", "updates": titles}));
        assert!(!out.contains("also drawn"), "{out}");
        // Layers added inside one of them do say it.
        let (out, _) = tool(&store, "add", json!({"project": "demo", "parent": desktop, "nodes": [{"name": "Footer", "text": "©"}]}));
        assert!(out.contains("is also drawn as"), "{out}");
        // A state's own change names only that state on other devices (none here); moving a
        // screen changes none.
        let p = store.load("demo").unwrap();
        let state_title = first_named(&[p.find(&empty).unwrap().clone()], "Title").unwrap();
        let (out, _) = tool(&store, "update", json!({"project": "demo", "updates": [{"id": state_title, "text": "Nothing yet"}]}));
        assert!(!out.contains("also drawn"), "{out}");
        let (out, _) = tool(&store, "update", json!({"project": "demo", "updates": [{"id": mobile, "x": 900}]}));
        assert!(!out.contains("also drawn"), "{out}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn find_names_layers_with_their_screen_and_page() {
        let (dir, store) = store("find");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        tool(&store, "add", json!({"project": "demo", "page": "Components", "nodes": [{"name": "Button", "component": "Button", "layout": "row", "children": [{"name": "Label", "text": "{label}"}]}]}));
        tool(&store, "add", json!({"project": "demo", "page": "Mobile", "nodes": [{"name": "Home", "w": 390, "h": 844, "layout": "column", "children": [{"name": "Title", "text": "Expenses"}, {"name": "Cta", "of": "Button", "props": {"label": "Add expense"}}]}]}));
        let (home, cta) = (id_named(&store, "Home"), id_named(&store, "Cta"));
        let (out, failed) = tool(&store, "find", json!({"project": "demo", "text": "ADD exp"}));
        assert!(!failed, "{out}");
        assert_eq!(out.lines().next(), Some(format!("{cta} instance \"Cta\" of \"Button\" · \"Add expense\" · in {home} \"Home\" · Mobile").as_str()), "{out}");
        let (out, _) = tool(&store, "find", json!({"project": "demo", "name": "home"}));
        assert_eq!(out.lines().next(), Some(format!("{home} frame \"Home\" · screen · Mobile").as_str()), "{out}");
        // Two text layers, on two pages: one listed, the other counted.
        let (out, _) = tool(&store, "find", json!({"project": "demo", "type": "text", "limit": 1}));
        assert!(out.lines().next().is_some_and(|l| l.contains("\"Label\"")) && out.contains("… 1 more"), "{out}");
        let (out, failed) = tool(&store, "find", json!({"project": "demo", "name": "nothing"}));
        assert!(!failed && out.starts_with("no layer matches"), "{out}");
        let (out, failed) = tool(&store, "find", json!({"project": "demo", "name": " "}));
        assert!(failed && out.contains("say what to find"), "{out}");
        let (out, failed) = tool(&store, "find", json!({"project": "demo", "within": "n999", "name": "x"}));
        assert!(failed && out.contains("'n999' not found"), "{out}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn every_reference_topic_is_named_where_agents_read_them() {
        let topics = reference_topics();
        assert!(topics.len() > 5 && topics.contains(&"layout"), "{topics:?}");
        let words = |text: &str| text.split(|c: char| !c.is_alphanumeric() && c != '-').map(str::to_string).collect::<Vec<_>>();
        // The instructions' line about `reference`, and the tool's description.
        let line = INSTRUCTIONS.lines().find(|l| l.contains("`reference`") && l.contains("topic")).unwrap_or_default();
        let tools = schema::tools();
        let tool = tools.as_array().into_iter().flatten().find(|t| t["name"] == "reference").map(|t| t["description"].to_string()).unwrap_or_default();
        for t in topics {
            assert!(words(line).iter().any(|w| w == t), "instructions.md does not name topic {t}: {line}");
            assert!(words(&tool).iter().any(|w| w == t), "the reference tool does not name topic {t}: {tool}");
        }
    }

    /// The id of the first layer of maquette `demo` named `name`.
    fn id_named(store: &Store, name: &str) -> String {
        fn find(v: &Value, name: &str) -> Option<String> {
            if v["name"] == name {
                return v["id"].as_str().map(str::to_string);
            }
            v["children"].as_array().into_iter().flatten().find_map(|c| find(c, name))
        }
        let p = store.load("demo").unwrap();
        p.pages.iter().flat_map(|pg| &pg.children).find_map(|c| find(c, name)).unwrap_or_else(|| panic!("no layer {name}"))
    }

    fn width(store: &Store, id: &str) -> Option<f64> {
        store.load("demo").unwrap().find(id).and_then(|n| n["w"].as_f64())
    }

    fn page_name_of(store: &Store, id: &str) -> String {
        let p = store.load("demo").unwrap();
        p.page_of(id).map(|i| p.pages[i].name.clone()).unwrap_or_default()
    }

    #[test]
    fn a_page_named_as_parent_keeps_its_rules() {
        let (dir, store) = store("parent-name");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        // Generated pages take no layers, by id or by name, whatever the tool.
        let (out, failed) = tool(&store, "add", json!({"parent": "Inspiration", "nodes": [{"text": "x"}]}));
        assert!(failed && out.contains("generated"), "{out}");
        // A screen of a device page is the page's width (Mobile: 390).
        let (out, failed) = tool(&store, "add", json!({"parent": "Mobile", "nodes": [{"type": "frame", "name": "Home", "w": 500, "h": 844}, {"type": "frame", "name": "Profile", "w": 390, "h": 844}]}));
        assert!(!failed && out.contains("width 500 replaced by the page width 390"), "{out}");
        let (home, profile) = (id_named(&store, "Home"), id_named(&store, "Profile"));
        assert_eq!(width(&store, &home), Some(390.0));
        // Placed like the page's own: the second below the first, not over it.
        let y = |id: &str| store.load("demo").unwrap().find(id).and_then(|n| n["y"].as_f64());
        assert!(y(&profile).is_some_and(|py| py >= 844.0), "{:?}", y(&profile));
        // A state goes after its screen, by page name too.
        tool(&store, "add", json!({"parent": "Mobile", "nodes": [{"type": "frame", "name": "Home · empty", "h": 844}]}));
        let order: Vec<String> = store.load("demo").unwrap().page(Some("Mobile")).unwrap().children.iter().map(|c| c["name"].as_str().unwrap_or("").to_string()).collect();
        assert_eq!(order, ["Home", "Home · empty", "Profile"]);

        // Moved or copied into a generated page: refused, nothing changes.
        let inspiration = store.load("demo").unwrap().page(Some("Inspiration")).unwrap().id.clone();
        for (name, args) in [("move", json!({"ids": [home], "parent": inspiration})), ("move", json!({"ids": [home], "parent": "Icons"})), ("duplicate", json!({"ids": [home], "parent": "Inspiration"}))] {
            let (out, failed) = tool(&store, name, args);
            assert!(failed && out.contains("generated"), "{name}: {out}");
        }
        assert_eq!(page_name_of(&store, &home), "Mobile");
        // Moved or copied to another device page: that page's width (Desktop 1440, Tablet 768).
        let (out, failed) = tool(&store, "move", json!({"ids": [profile], "parent": "Desktop"}));
        assert!(!failed && out.contains("replaced by the page width 1440"), "{out}");
        assert_eq!((page_name_of(&store, &profile), width(&store, &profile)), ("Desktop".to_string(), Some(1440.0)));
        let (out, failed) = tool(&store, "duplicate", json!({"ids": [home], "parent": "Tablet"}));
        assert!(!failed, "{out}");
        let tablet = store.load("demo").unwrap().page(Some("Tablet")).unwrap().children.clone();
        assert_eq!((tablet.len(), tablet[0]["w"].as_f64(), tablet[0]["name"].as_str()), (1, Some(768.0), Some("Home")));
        assert_ne!(tablet[0]["id"].as_str(), Some(home.as_str()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn duplicate_and_move_place_copies_and_layers() {
        let (dir, store) = store("duplicate");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        tool(&store, "add", json!({"page": "Mobile", "nodes": [{"type": "frame", "name": "Home", "w": 390, "h": 844, "layout": "column", "children": [{"name": "Title", "text": "Hi"}, {"name": "Body", "text": "Text"}]}]}));
        let (home, title, body) = (id_named(&store, "Home"), id_named(&store, "Title"), id_named(&store, "Body"));
        // A layer's copy goes right after it, with a new id.
        let (out, failed) = tool(&store, "duplicate", json!({"ids": [title]}));
        assert!(!failed, "{out}");
        let kids = |id: &str| store.load("demo").unwrap().find(id).unwrap()["children"].as_array().unwrap().iter().map(|c| c["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        let k = kids(&home);
        assert_eq!((k.len(), &k[0], &k[2]), (3, &title, &body));
        assert!(out.contains(&k[1]) && k[1] != title, "{out}");
        // A top-level copy goes to the right of the page's content, never over it.
        assert!(!tool(&store, "duplicate", json!({"ids": [home]})).1);
        let p = store.load("demo").unwrap();
        let copy = &p.page(Some("Mobile")).unwrap().children[1];
        assert!(copy["x"].as_f64().is_some_and(|x| x >= 390.0), "{copy}");
        // Several at once: each past the one before, 80 px apart.
        tool(&store, "add", json!({"page": "Tablet", "nodes": [{"name": "Wide", "w": 300, "h": 200, "x": 0, "y": 0}, {"name": "Narrow", "w": 100, "h": 200, "x": 500, "y": 0}]}));
        let (wide, narrow) = (id_named(&store, "Wide"), id_named(&store, "Narrow"));
        let (out, failed) = tool(&store, "duplicate", json!({"ids": [wide, narrow]}));
        assert!(!failed, "{out}");
        let xs: Vec<f64> = store.load("demo").unwrap().page(Some("Tablet")).unwrap().children.iter().filter_map(|c| c["x"].as_f64()).collect();
        // Right edge 600: the first copy at 600 + 80, the second at 680 + 300 + 80.
        assert_eq!(xs, [0.0, 680.0, 500.0, 1060.0]);
        // A move reorders (index 0 = bottom) and reparents.
        assert!(!tool(&store, "move", json!({"ids": [body], "index": 0})).1);
        assert_eq!(kids(&home)[0], body);
        let copy_id = copy["id"].as_str().unwrap().to_string();
        assert!(!tool(&store, "move", json!({"ids": [body], "parent": copy_id})).1);
        assert_eq!(kids(&copy_id).last(), Some(&body));
        assert!(tool(&store, "move", json!({"ids": [home], "parent": title})).1, "a layer never goes inside itself");
        // `ids` sent as null by a client: the `id` given is used.
        assert!(!tool(&store, "delete", json!({"ids": null, "id": body})).1);
        assert!(store.load("demo").unwrap().find(&body).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn page_settings_reach_every_screen() {
        let (dir, store) = store("set-device");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        // Screens whose type is inferred (layout → frame), top-level and in a section.
        tool(&store, "add", json!({"page": "Mobile", "nodes": [{"name": "Loose", "layout": "column", "h": 844}, {"type": "section", "name": "1 · Onboarding", "children": [{"name": "Welcome", "layout": "column", "h": 844}]}]}));
        let (loose, welcome) = (id_named(&store, "Loose"), id_named(&store, "Welcome"));
        let (out, failed) = tool(&store, "pages", json!({"action": "set_device", "page": "Mobile", "w": 400}));
        assert!(!failed && out.contains("400×844"), "the height is kept when not given: {out}");
        assert_eq!((width(&store, &loose), width(&store, &welcome)), (Some(400.0), Some(400.0)));
        assert_eq!(store.load("demo").unwrap().page(Some("Mobile")).unwrap().device, Some((400.0, 844.0)));
        assert!(tool(&store, "pages", json!({"action": "set_device", "page": "Mobile"})).1);
        // Modes per page, as the app's theme switch reads them.
        assert!(!tool(&store, "pages", json!({"action": "set_modes", "page": "Mobile", "modes": {"Colors": "dark"}})).1);
        assert_eq!(store.load("demo").unwrap().page(Some("Mobile")).unwrap().modes.get("Colors").map(String::as_str), Some("dark"));
        // A standard page deleted comes back.
        assert!(!tool(&store, "pages", json!({"action": "delete", "page": "Icons"})).1);
        let (out, _) = tool(&store, "pages", json!({"action": "ensure_standard"}));
        assert!(out.contains("added \"Icons\""), "{out}");
        assert!(store.load("demo").unwrap().page(Some("Icons")).is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn replacing_children_says_what_goes() {
        let (dir, store) = store("children");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        tool(&store, "add", json!({"page": "Mobile", "nodes": [{"type": "frame", "name": "Home", "w": 390, "h": 844, "children": [{"name": "A", "text": "A"}, {"type": "frame", "name": "Row", "children": [{"name": "B", "text": "B"}]}]}]}));
        let (home, a) = (id_named(&store, "Home"), id_named(&store, "A"));
        // null would delete the whole subtree: refused, nothing changes.
        let (out, failed) = tool(&store, "update", json!({"updates": [{"id": home, "fill": "#fff"}, {"id": home, "children": null}]}));
        assert!(failed && out.contains("`delete`"), "{out}");
        assert!(store.load("demo").unwrap().find(&a).is_some());
        assert!(store.load("demo").unwrap().find(&home).unwrap().get("fill").is_none());
        // New children: the layers they replace are counted (A, Row and B), even one given
        // again, which gets a new id.
        let (out, failed) = tool(&store, "update", json!({"updates": [{"id": home, "children": [{"id": a, "name": "A", "text": "A"}, {"name": "C", "text": "C"}]}]}));
        assert!(!failed && out.contains("the 3 layers inside it replaced"), "{out}");
        let (out, _) = tool(&store, "update", json!({"updates": [{"id": home, "children": []}]}));
        assert!(out.contains("the 2 layers inside it replaced"), "{out}");
        assert!(store.load("demo").unwrap().find(&a).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn history_undoes_and_redoes_only_when_asked() {
        let (dir, store) = store("history");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        tool(&store, "add", json!({"page": "Mobile", "nodes": [{"type": "frame", "name": "Home", "w": 390, "h": 844}]}));
        let home = id_named(&store, "Home");
        let (out, failed) = tool(&store, "history", json!({"action": "redp"}));
        assert!(failed && out.contains("undo or redo"), "{out}");
        assert!(store.load("demo").unwrap().find(&home).is_some(), "a typo undoes nothing");
        let (out, failed) = tool(&store, "history", json!({}));
        assert!(failed && out.contains("action required"), "{out}");
        assert!(store.load("demo").unwrap().find(&home).is_some(), "no action undoes nothing");
        assert_eq!(tool(&store, "history", json!({"action": "undo"})).0, "undid 1 step(s)");
        assert!(store.load("demo").unwrap().find(&home).is_none());
        assert_eq!(tool(&store, "history", json!({"action": "redo"})).0, "redid 1 step(s)");
        assert!(store.load("demo").unwrap().find(&home).is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn mistakes_are_refused_before_they_cost_data() {
        let (dir, store) = store("mistakes");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        // A collection needs a mode; empty names are dropped.
        for modes in [json!([]), json!(""), json!([""])] {
            let (out, failed) = tool(&store, "variables", json!({"action": "set", "collection": "Colors", "modes": modes, "vars": {"color.a": "#111111"}}));
            assert!(failed && out.contains("at least one mode"), "{modes}: {out}");
        }
        assert!(store.load("demo").unwrap().variables.is_empty());
        assert!(!tool(&store, "variables", json!({"action": "set", "collection": "Colors", "modes": ["", "light"]})).1);
        assert_eq!(store.load("demo").unwrap().variables[0].modes, ["light"]);
        // A version is never described with nothing.
        tool(&store, "versions", json!({"action": "describe", "id": 0, "description": "As shipped"}));
        for description in [json!(null), json!(""), json!("  ")] {
            let (out, failed) = tool(&store, "versions", json!({"action": "describe", "id": 0, "description": description}));
            assert!(failed && out.contains("description"), "{out}");
        }
        assert!(tool(&store, "versions", json!({})).0.contains("- 0 default: As shipped"));
        // Nor with a paragraph: the agent writes one short sentence.
        let (out, failed) = tool(&store, "versions", json!({"action": "describe", "id": 0, "description": "word ".repeat(13)}));
        assert_eq!((out.as_str(), failed), ("Error: the `description` has 13 words: write one short sentence of at most 12 (the user reads it on hover and in a toast)", true));
        assert!(tool(&store, "versions", json!({"action": "create", "description": "word ".repeat(13)})).1);
        assert!(!tool(&store, "versions", json!({"action": "describe", "id": 0, "description": "word ".repeat(12)})).1);
        // A maquette without pages opens and copies, without a crash.
        let mut p = store.load("demo").unwrap();
        p.pages.clear();
        store.save(&p).unwrap();
        let (out, failed) = tool(&store, "projects", json!({"action": "open", "project": "demo"}));
        assert!(!failed && out.starts_with("active project: demo"), "{out}");
        let (out, failed) = tool(&store, "projects", json!({"action": "duplicate", "project": "demo", "name": "Copy"}));
        assert!(!failed && out.starts_with("duplicated demo"), "{out}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_app_keeps_showing_its_maquette_while_the_agent_works_on_another() {
        let (dir, store) = store("elsewhere");
        tool(&store, "projects", json!({"action": "create", "name": "Alpha"}));
        tool(&store, "projects", json!({"action": "create", "name": "Beta"}));
        let note = "(you work on alpha; the user's app shows beta)";
        // Adding, making a page or suggesting one changes nothing in the app: every answer says so.
        let (out, _) = tool(&store, "add", json!({"project": "alpha", "page": "Mobile", "nodes": [{"type": "frame", "name": "Home", "w": 390, "h": 844}]}));
        assert!(out.contains(note), "{out}");
        let (out, _) = tool(&store, "pages", json!({"action": "create", "name": "Extra"}));
        assert!(out.contains(note), "{out}");
        let (out, _) = tool(&store, "show", json!({"page": "Mobile"}));
        assert!(out.contains(note), "{out}");
        assert_eq!(store.active_project().as_deref(), Some("beta"));
        // The page this session made stays its own: a rename without `page` is about it.
        tool(&store, "pages", json!({"action": "create", "name": "Extra"}));
        assert!(!tool(&store, "pages", json!({"action": "rename", "name": "Checkout"})).1);
        let alpha = store.load("alpha").unwrap();
        assert_eq!(alpha.pages.last().map(|pg| pg.name.as_str()), Some("Checkout"));
        assert!(alpha.page(Some("Mobile")).is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn exports_never_replace_a_file_of_the_user() {
        let (dir, store) = store("exports");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        tool(&store, "add", json!({"page": "Mobile", "nodes": [{"type": "frame", "name": "Home", "w": 390, "h": 844, "fill": "#3366ff"}]}));
        let home = id_named(&store, "Home");
        // A file of the user's: kept, unless the agent says to replace it.
        let rc = dir.join("rc");
        std::fs::write(&rc, "keep").unwrap();
        let (out, failed) = tool(&store, "export", json!({"id": home, "format": "svg", "path": rc.to_string_lossy()}));
        assert!(failed && out.contains("overwrite"), "{out}");
        assert_eq!(std::fs::read_to_string(&rc).unwrap(), "keep");
        assert!(!tool(&store, "export", json!({"id": home, "format": "svg", "path": rc.to_string_lossy(), "overwrite": true})).1);
        assert!(std::fs::read_to_string(&rc).unwrap().starts_with("<svg"));
        // The maquette's exports/ are its own: written again freely.
        for _ in 0..2 {
            assert!(!tool(&store, "export", json!({"id": home})).1);
            assert!(!tool(&store, "export_tokens", json!({"format": "css"})).1);
        }
        // A folder gets the file under the format's name; written there once, the next time
        // needs `overwrite`.
        let out_dir = dir.join("theme");
        std::fs::create_dir_all(&out_dir).unwrap();
        let (out, failed) = tool(&store, "export_tokens", json!({"format": "tailwind", "path": out_dir.to_string_lossy()}));
        assert!(!failed && out_dir.join("theme.css").exists(), "{out}");
        let (out, failed) = tool(&store, "export_tokens", json!({"format": "tailwind", "path": out_dir.to_string_lossy()}));
        assert!(failed && out.contains("overwrite"), "{out}");
        assert!(!tool(&store, "export_tokens", json!({"format": "tailwind", "path": out_dir.to_string_lossy(), "overwrite": true})).1);
        // Tailwind v3 is no longer exported: the error names the format to use.
        let (out, failed) = tool(&store, "export_tokens", json!({"format": "tailwind-v3"}));
        assert!(failed && out.contains("use 'tailwind'"), "{out}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn only_svg_files_are_taken_as_svg() {
        let (dir, store) = store("svg");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        std::fs::create_dir_all(&dir).unwrap();
        let settings = dir.join("settings.xml");
        std::fs::write(&settings, "<?xml version=\"1.0\"?>\n<settings><password>secret</password></settings>").unwrap();
        let icon = dir.join("icon.svg");
        std::fs::write(&icon, "\u{feff}<?xml version=\"1.0\"?>\n<!-- drawn by hand -->\n<!DOCTYPE svg>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"8\" height=\"8\"/>").unwrap();
        let (out, _) = tool(&store, "add", json!({"page": "Mobile", "nodes": [{"name": "Secret", "src": settings.to_string_lossy()}, {"name": "Icon", "src": icon.to_string_lossy()}]}));
        assert!(out.contains("settings.xml' is not a supported image"), "{out}");
        let assets: Vec<String> = std::fs::read_dir(store.project_dir("demo").join("assets")).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert!(assets.len() == 1 && assets[0].ends_with(".svg"), "{assets:?}");
        assert!(std::fs::read_to_string(store.project_dir("demo").join("assets").join(&assets[0])).unwrap().contains("<svg"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_page_too_large_for_one_answer_asks_for_a_screen() {
        let (dir, store) = store("large-json");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        let rows: Vec<Value> = (0..400).map(|i| json!({"name": format!("Row {i}"), "text": "A line long enough to make the page's JSON grow fast"})).collect();
        tool(&store, "add", json!({"page": "Mobile", "nodes": [{"type": "frame", "name": "Long", "w": 390, "layout": "column", "children": rows}]}));
        // One tool per operation: an answer too large to read says what to ask instead.
        let (out, failed) = tool(&store, "get_tree", json!({"page": "Mobile", "format": "json"}));
        assert!(failed && out.len() < 1_000 && out.contains("`id`"), "{} bytes", out.len());
        // Code mode: the whole JSON, for the code to filter.
        let code = r#"async () => JSON.parse(await botgma.get_tree({page: "Mobile", format: "json"}))[0].children.length"#;
        let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "execute", "arguments": {"code": code}}});
        assert_eq!(handle(&store, &msg, true).unwrap()["result"]["content"][0]["text"], "400");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn components_detach_and_arrange() {
        let (dir, store) = store("detach");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        tool(&store, "add", json!({"page": "Components", "nodes": [{"type": "frame", "name": "Chip", "layout": "row", "children": [{"name": "Label", "text": "{label}"}]}]}));
        let chip = id_named(&store, "Chip");
        assert!(!tool(&store, "components", json!({"action": "create", "id": chip, "name": "Chip", "props": {"label": "New"}})).1);
        tool(&store, "add", json!({"page": "Mobile", "nodes": [{"type": "frame", "name": "Home", "w": 390, "h": 844, "children": [{"name": "Tag", "of": "Chip", "props": {"label": "Hot"}}]}]}));
        let tag = id_named(&store, "Tag");
        // Detached: a frame of its own, its layers with ids of their own and the text it showed.
        let (out, failed) = tool(&store, "components", json!({"action": "detach", "id": tag}));
        assert!(!failed, "{out}");
        let p = store.load("demo").unwrap();
        let node = p.find(&tag).unwrap();
        assert!(node.get("of").is_none() && node["children"][0]["text"] == "Hot", "{node}");
        let label = node["children"][0]["id"].as_str().unwrap();
        assert!(p.find(label).is_some() && label != id_named(&store, "Label"));
        assert!(tool(&store, "components", json!({"action": "detach", "id": tag})).0.contains("not an instance"));
        let (out, _) = tool(&store, "components", json!({"action": "arrange"}));
        assert_eq!(out, "arranged 1 component set(s) on page Components");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn agent_names() {
        for (client, label) in [
            ("claude-code", "Claude Code"),
            ("claude-ai", "Claude"),
            ("codex-mcp-client", "Codex"),
            ("Cursor-VSCode", "Cursor"),
            ("my_agent", "My Agent"),
            ("", "Agent"),
            // By character, not byte: a name may start with "é".
            ("éclair-agent", "Éclair Agent"),
            // Other agents that can use Botgma, by a word of their client name.
            ("gemini-cli-mcp-client", "Gemini"),
            ("Visual Studio Code", "GitHub Copilot"),
            ("github-copilot", "GitHub Copilot"),
            ("windsurf-client", "Windsurf"),
            ("Zed", "Zed"),
            ("opencode", "Opencode"),
            ("continue-vscode", "Continue Vscode"),
            // A Claude client is never named after another agent.
            ("claude-vscode", "Claude Vscode"),
            // A word must start with the key: "authorized" is not Zed.
            ("authorized-client", "Authorized Client"),
        ] {
            assert_eq!(agent(client), label, "{client}");
        }
    }

    #[test]
    fn versions_make_alternatives_and_keep_the_default() {
        let (dir, store) = store("versions");
        assert!(!tool(&store, "projects", json!({"action": "create", "name": "Demo"})).1);
        assert_eq!(tool(&store, "versions", json!({})).0, "versions of demo:\n- 0 default: no description (current: your edits go here)");
        // An alternative says what it tries: no title, only its number and description.
        assert_eq!(tool(&store, "versions", json!({"action": "create", "description": " "})), ("Error: give a `description`: what this alternative tries (the user can change it)".to_string(), true));
        let (text, failed) = tool(&store, "versions", json!({"action": "create", "description": "Bolder header"}));
        assert_eq!((text.as_str(), failed), ("created alternative 1 from the default version: the maquette is now alternative 1 (the user's app shows it; switch id=0 brings the default back). Once the user keeps or drops it, write the decision in project.md", false));
        // A frame added in the alternative; the default does not have it.
        assert!(!tool(&store, "add", json!({"page": "Mobile", "nodes": [{"type": "frame", "name": "Proposal", "w": 390, "h": 844}]})).1);
        // Next to an alternative, a version without a description asks for one.
        assert!(tool(&store, "versions", json!({})).0.contains("- 0 default: no description: describe what it holds (action=describe id=0)\n"));
        assert!(!tool(&store, "versions", json!({"action": "describe", "id": 0, "description": "As shipped"})).1);
        assert_eq!(tool(&store, "versions", json!({})).0, "versions of demo:\n- 0 default: As shipped\n- 1 alternative 1: Bolder header (current: your edits go here)");
        // A proposal's note, written in the alternative that holds it.
        let (added, _) = tool(&store, "annotations", json!({"action": "add", "text": "Proposal: the bolder header"}));
        assert_eq!(added, "added annotation a1 on the whole maquette, about alternative 1: the user answers it in the app");
        assert_eq!(tool(&store, "versions", json!({"action": "switch", "id": 0})).0, "the maquette is now the default version");
        assert!(store.load("demo").unwrap().page(Some("Mobile")).unwrap().children.is_empty());
        // Listed with its version, and how to reach it from the default.
        let (list, _) = tool(&store, "annotations", json!({}));
        assert!(list.starts_with("1 annotation(s) on demo (the maquette is now the default version)"), "{list}");
        assert!(list.contains("a1 · you · the whole maquette · alternative 1: Proposal: the bolder header\n  (about alternative 1: `versions` action=switch id=1 before you fix it)"), "{list}");
        // A note keeps its version: update changes its text only.
        assert_eq!(tool(&store, "annotations", json!({"action": "update", "ids": ["a1"], "text": "Proposal: a bolder header"})).0, "a1 (about alternative 1): Proposal: a bolder header");
        assert_eq!(tool(&store, "annotations", json!({"action": "update", "ids": ["a1"]})), ("Error: give the new 'text' (a note keeps the version it was written on)".to_string(), true));
        // Mistakes say what to give.
        assert_eq!(tool(&store, "versions", json!({"action": "switch"})), ("Error: give `id`: the version (0 = default)".to_string(), true));
        assert_eq!(tool(&store, "versions", json!({"action": "switch", "id": 5})), ("Error: no alternative 5 of \"demo\"".to_string(), true));
        assert!(tool(&store, "versions", json!({"action": "merge"})).1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn arguments_agents_often_give_are_understood() {
        let (dir, store) = store("tolerant");
        assert!(!tool(&store, "projects", json!({"action": "create", "name": "Demo"})).1);
        // A note named by `id`, as a layer is.
        let (added, _) = tool(&store, "annotations", json!({"action": "add", "text": "Tabs?"}));
        assert!(added.starts_with("added annotation a1"), "{added}");
        assert_eq!(tool(&store, "annotations", json!({"action": "start", "id": "a1"})).0, "started 1 annotation(s): the user sees you on it; resolve it once fixed");
        assert!(tool(&store, "annotations", json!({"action": "reply", "id": "a1", "text": "Done"})).0.starts_with("replied to a1"));
        assert_eq!(tool(&store, "annotations", json!({"action": "resolve", "id": "a1"})).0, "resolved 1 annotation(s)");
        // Several ids as text: a comma-separated list.
        let note = |text: &str| tool(&store, "annotations", json!({"action": "add", "text": text})).0.split_whitespace().nth(2).unwrap().to_string();
        let (one, two) = (note("One"), note("Two"));
        assert_eq!(tool(&store, "annotations", json!({"action": "resolve", "ids": format!("{one}, {two}")})).0, "resolved 2 annotation(s)");
        // `list` reads the variables; a variable deleted by its name alone, from its collection.
        let vars = json!({"action": "set", "collection": "Colors", "modes": ["light"], "vars": {"color.a": "#111111", "color.b": "#222222"}});
        assert!(!tool(&store, "variables", vars).1);
        assert_eq!(tool(&store, "variables", json!({"action": "list"})).0, tool(&store, "variables", json!({"action": "get"})).0);
        let space = json!({"action": "set", "collection": "Spacing", "modes": ["light"], "vars": {"space.4": 16, "space.8": 32}});
        assert!(!tool(&store, "variables", space).1);
        assert!(!tool(&store, "variables", json!({"action": "delete", "names": ["color.a", "space.4"]})).1);
        let p = store.load("demo").unwrap();
        let left: Vec<Vec<&String>> = p.variables.iter().map(|c| c.vars.keys().collect()).collect();
        assert_eq!(left, [["color.b"], ["space.8"]]);
        // One that is nowhere: an error, and nothing deleted.
        let (missing, failed) = tool(&store, "variables", json!({"action": "delete", "names": ["color.b", "color.z"]}));
        assert!(failed && missing.contains("no variable color.z in any collection: nothing deleted"), "{missing}");
        assert!(store.load("demo").unwrap().variables[0].vars.contains_key("color.b"));
        // One name as a string is that variable, never its whole collection.
        assert!(!tool(&store, "variables", json!({"action": "delete", "collection": "Colors", "names": "color.b"})).1);
        assert_eq!(store.load("demo").unwrap().variables.len(), 2);
        // `name` is one variable too: with its collection it deletes that variable, not the
        // collection.
        assert!(!tool(&store, "variables", json!({"action": "set", "collection": "Spacing", "vars": {"space.2": 8}})).1);
        // Written as in a layer ("$space.2"), with the unused properties of the schema as null.
        let args = json!({"action": "delete", "collection": "Spacing", "name": "$space.2", "vars": null, "to": null});
        assert!(!tool(&store, "variables", args).1);
        let p = store.load("demo").unwrap();
        let left: Vec<Vec<&String>> = p.variables.iter().map(|c| c.vars.keys().collect()).collect();
        assert_eq!(left, [vec![], vec!["space.8"]]);
        // `names` and `name` together: both go.
        assert!(!tool(&store, "variables", json!({"action": "set", "collection": "Spacing", "vars": {"space.2": 8, "space.4": 16}})).1);
        assert!(!tool(&store, "variables", json!({"action": "delete", "collection": "Spacing", "names": ["space.2"], "name": "space.4"})).1);
        assert_eq!(store.load("demo").unwrap().variables[1].vars.keys().collect::<Vec<_>>(), ["space.8"]);
        // A word it does not know on a delete: an error, nothing deleted.
        let (unknown, failed) = tool(&store, "variables", json!({"action": "delete", "collection": "Spacing", "variable": "space.8"}));
        assert!(failed && unknown.contains("'variable'"), "{unknown}");
        assert_eq!(store.load("demo").unwrap().variables.len(), 2);
        // Modes as text: a comma-separated list; one left out is said, not dropped in silence.
        assert!(!tool(&store, "variables", json!({"action": "set", "collection": "Colors", "modes": "light, dark"})).1);
        assert_eq!(store.load("demo").unwrap().variables[0].modes, ["light", "dark"]);
        let (dropped, _) = tool(&store, "variables", json!({"action": "set", "collection": "Colors", "modes": "light"}));
        assert!(dropped.contains("modes removed from Colors: dark"), "{dropped}");
        // A version described without its id: the current one.
        tool(&store, "versions", json!({"action": "create", "description": "Tabs"}));
        assert_eq!(tool(&store, "versions", json!({"action": "describe", "description": "Tabs on top"})).0, "described alternative 1");
        assert!(tool(&store, "versions", json!({})).0.contains("- 1 alternative 1: Tabs on top (current"));
        // The version named by `version`, or by a number as text, never the current one instead.
        assert_eq!(tool(&store, "versions", json!({"action": "describe", "version": 0, "description": "As shipped"})).0, "described the default version");
        assert_eq!(tool(&store, "versions", json!({"action": "describe", "id": "1", "description": "Tabs"})).0, "described alternative 1");
        assert!(tool(&store, "versions", json!({})).0.contains("- 0 default: As shipped\n- 1 alternative 1: Tabs (current"));
        assert!(tool(&store, "versions", json!({"action": "describe", "id": "one", "description": "?"})).1);
        // null is no version: the current one.
        assert_eq!(tool(&store, "versions", json!({"action": "describe", "id": null, "description": "Tabs"})).0, "described alternative 1");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_session_keeps_its_maquette_when_the_app_opens_another() {
        let (dir, store) = store("session");
        assert!(!tool(&store, "projects", json!({"action": "create", "name": "Alpha"})).1);
        assert!(!tool(&store, "projects", json!({"action": "create", "name": "Beta"})).1);
        // A call that names a maquette makes it the session's, without changing the app's.
        // By its name too.
        assert!(!tool(&store, "annotations", json!({"project": "Alpha", "action": "add", "text": "One"})).1);
        assert_eq!(store.active_project().as_deref(), Some("beta"));
        // The user opens another maquette in the app: the agent's next calls stay on alpha, and
        // say so.
        store.set_state("project", json!("beta"));
        let (text, failed) = tool(&store, "annotations", json!({"action": "add", "text": "Two"}));
        assert!(!failed && text.contains("(you work on alpha; the user's app shows beta)"), "{text}");
        assert_eq!(botgma_core::annotations::list(&store, "alpha").len(), 2);
        assert!(botgma_core::annotations::list(&store, "beta").is_empty());
        // In code mode, a script gets the tool's text alone; the note follows its result.
        let code = r#"async () => (await botgma.get_tree({format: "json"})).endsWith("]")"#;
        let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "execute", "arguments": {"code": code}}});
        let text = handle(&store, &msg, true).unwrap()["result"]["content"].to_string();
        assert!(text.contains("true") && text.contains("you work on alpha"), "{text}");
        // The same maquette as the app: nothing to say.
        store.set_state("project", json!("alpha"));
        assert!(!tool(&store, "annotations", json!({})).0.contains("you work on"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn pages_act_on_the_active_page_and_renames_keep_values() {
        let (dir, store) = store("pages");
        assert!(!tool(&store, "projects", json!({"action": "create", "name": "Demo"})).1);
        let first = store.load("demo").unwrap().pages[0].name.clone();
        // A new page becomes active: a rename without `page` is about it, not the first page.
        assert!(!tool(&store, "pages", json!({"action": "create", "name": "Extra"})).1);
        assert!(!tool(&store, "pages", json!({"action": "rename", "name": "Checkout"})).1);
        let p = store.load("demo").unwrap();
        assert_eq!(p.pages[0].name, first);
        assert_eq!(p.pages.last().unwrap().name, "Checkout");

        // Renaming a variable onto another would lose the other's value.
        let vars = json!({"action": "set", "collection": "Colors", "modes": ["light"], "vars": {"color.a": "#111111", "color.b": "#222222"}});
        assert!(!tool(&store, "variables", vars).1);
        let (out, failed) = tool(&store, "variables", json!({"action": "rename", "name": "color.a", "to": "color.b"}));
        assert!(failed && out.contains("already exists"), "{out}");
        assert_eq!(store.load("demo").unwrap().variables[0].vars["color.b"], json!("#222222"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn every_tool_is_described_and_handled() {
        let (dir, store) = store("tools");
        let list = handle(&store, &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}), false).unwrap();
        let tools = list["result"]["tools"].as_array().unwrap();
        let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        // What the app can do, the agent can do too.
        for name in ["workspace", "projects", "pages", "show", "export", "export_tokens", "import_figma", "history", "versions", "annotations", "selection", "skills"] {
            assert!(names.contains(&name), "missing tool {name}");
        }
        for name in names {
            let (text, _) = tool(&store, name, json!({}));
            assert!(!text.contains("unknown tool"), "{name} is listed but not handled");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn skills_come_through_the_server() {
        let (dir, store) = store("skills");
        let rpc = |method: &str, params: Value| handle(&store, &json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}), false).unwrap();
        // The server says it has prompts, and its instructions, in both modes, end with the
        // task → skill list and how to read one.
        let init = rpc("initialize", json!({"clientInfo": {"name": "test"}}));
        assert!(init["result"]["capabilities"]["prompts"].is_object());
        let text = init["result"]["instructions"].as_str().unwrap();
        assert!(text.contains("read its workflow once with `skills` action=read `name`:\n- design or change screens"), "{text}");
        assert!(text.ends_with("- code a screen or component, Tailwind: `botgma-handoff`"), "{text}");
        let code = handle(&store, &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}), true).unwrap();
        let code = code["result"]["instructions"].as_str().unwrap();
        assert!(code.contains("once with `await botgma.skills({action: \"read\", name})`:\n- design or change screens"), "{code}");

        // The tool: list, read (by name or prompt name), errors that say what exists.
        let (list, _) = tool(&store, "skills", json!({}));
        assert!(list.contains("- botgma-figma: Use when the user wants a Figma design in Botgma"), "{list}");
        let (body, failed) = tool(&store, "skills", json!({"action": "read", "name": "botgma-handoff"}));
        assert!(!failed && body.starts_with("# From Botgma to code") && !body.contains("description:"), "{body}");
        assert_eq!(tool(&store, "skills", json!({"action": "read", "name": "handoff"})).0, body);
        let (missing, failed) = tool(&store, "skills", json!({"action": "read", "name": "nope"}));
        assert!(failed && missing.contains("botgma-handoff"), "{missing}");
        assert!(tool(&store, "skills", json!({"action": "read"})).1);

        // The prompts: one per skill, short names; get returns the workflow as a user message.
        let prompts = rpc("prompts/list", json!({}));
        let names: Vec<&str> = prompts["result"]["prompts"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["design", "annotations", "design-system", "directions", "figma", "from-code", "handoff"]);
        let got = rpc("prompts/get", json!({"name": "annotations"}));
        let text = got["result"]["messages"][0]["content"]["text"].as_str().unwrap();
        assert_eq!(got["result"]["messages"][0]["role"], "user");
        assert!(text.contains("skill botgma-annotations") && text.contains("# Fix the annotations"), "{text}");
        let in_code_mode = handle(&store, &json!({"jsonrpc": "2.0", "id": 1, "method": "prompts/get", "params": {"name": "annotations"}}), true).unwrap();
        assert!(in_code_mode["result"]["messages"][0]["content"]["text"].as_str().unwrap().contains("inside `execute`"));
        let bad = rpc("prompts/get", json!({"name": "nope"}));
        assert_eq!(bad["error"]["code"], -32602);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A 2×1 PNG, as a data URI.
    const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAAEUlEQVR4nGP4z8DwHxkz4BAAAOS3D/FW93wHAAAAAElFTkSuQmCC";

    #[test]
    fn project_md_and_references() {
        let (dir, store) = store("brief");
        let (created, _) = tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        assert!(created.contains("Start with project.md"), "{created}");
        assert!(store.load("demo").unwrap().page(Some("Inspiration")).is_ok());
        assert!(tool(&store, "brief", json!({})).0.contains("no references for demo yet"));

        // project.md: its template first, with what to do with it.
        let (files, failed) = tool(&store, "brief", json!({"action": "files"}));
        assert!(!failed && files.starts_with("=== project.md ===\n# Project\n"), "{files}");
        assert!(files.contains("project.md is still the template: ask the user what the project is for"), "{files}");
        let (wrote, _) = tool(&store, "brief", json!({"action": "write", "name": "project", "text": "# Project\n\n## Goal\n\nSplit expenses.\n"}));
        assert_eq!(wrote, "wrote project.md (botgma/project.md in the project)");
        // Read again: the user's words, the alternatives to decide on and the code that draws the
        // maquette, so its decisions and Code section stay true.
        botgma_core::versions::create(&store, "demo", 0, "Darker").unwrap();
        tool(&store, "add", json!({"page": "Mobile", "nodes": [{"name": "Home", "type": "frame", "w": 390, "h": 844, "source": "./src/Home.tsx"}]}));
        let (files, _) = tool(&store, "brief", json!({"action": "files", "name": "project.md"}));
        assert!(files.starts_with("=== project.md ===\n# Project\n\n## Goal\n\nSplit expenses.\n\n"), "{files}");
        assert!(files.contains("The maquette's versions (`versions`): the default version, alternative 1 \"Darker\"; it is now alternative 1. Describe those without a description"), "{files}");
        assert!(files.contains("that draws the maquette (layers' `source`): src/Home.tsx."), "{files}");
        // How to keep it current is said by the instructions and the skill, not on every read.
        assert!(files.ends_with("Keep the Code section in step with it."), "{files}");
        // The older documents are part of project.md now; others go in docs/, folders allowed.
        let (wrote, failed) = tool(&store, "brief", json!({"action": "write", "name": "plan", "text": "# Plan\n"}));
        assert!(failed && wrote.contains("plan.md is now part of project.md"), "{wrote}");
        let (wrote, failed) = tool(&store, "brief", json!({"action": "write", "name": "research/interviews", "text": "# Interviews\n"}));
        assert!(!failed && wrote.contains("wrote docs/research/interviews.md (botgma/docs/research/interviews.md"), "{wrote}");
        let (read, _) = tool(&store, "brief", json!({"action": "files", "name": "research/interviews.md"}));
        assert_eq!(read, "=== docs/research/interviews.md ===\n# Interviews");
        // Without a name: project.md, and only the names of the other documents.
        let (files, _) = tool(&store, "brief", json!({"action": "files"}));
        assert!(files.contains("\n\nOther documents (read one with `name` when the task needs it): docs/research/interviews.md\n") && !files.contains("# Interviews"), "{files}");
        // A section or the end of a document changes without sending it whole.
        let (wrote, _) = tool(&store, "brief", json!({"action": "write", "name": "project.md", "section": "Decisions", "text": "- Tabs on Expenses"}));
        assert_eq!(wrote, "wrote project.md (botgma/project.md in the project)");
        tool(&store, "brief", json!({"action": "write", "name": "research/interviews", "append": true, "text": "- Flatmates"}));
        assert_eq!(tool(&store, "brief", json!({"action": "files", "name": "research/interviews"})).0, "=== docs/research/interviews.md ===\n# Interviews\n\n- Flatmates");
        let (files, _) = tool(&store, "brief", json!({"action": "files", "name": "project"}));
        assert!(files.starts_with("=== project.md ===\n# Project\n\n## Goal\n\nSplit expenses.\n\n## Decisions\n\n- Tabs on Expenses\n\nThe maquette's versions"), "{files}");
        assert!(tool(&store, "brief", json!({"action": "write", "name": "project", "section": "Goal", "append": true, "text": "x"})).1);
        // A section emptied; a whole document is never written empty.
        assert!(!tool(&store, "brief", json!({"action": "write", "name": "project", "section": "Decisions", "text": ""})).1);
        let (files, _) = tool(&store, "brief", json!({"action": "files", "name": "project"}));
        assert!(files.contains("## Decisions\n\n"), "{files}");
        assert!(tool(&store, "brief", json!({"action": "write", "name": "project", "text": ""})).1);
        assert!(tool(&store, "brief", json!({"action": "write", "name": "project", "section": "Project", "text": "x"})).0.contains("document's title"));
        // A long project.md is to be shortened: older decisions go to docs/decisions.md.
        tool(&store, "brief", json!({"action": "write", "name": "project", "section": "Decisions", "text": "- A decision.\n".repeat(700)}));
        let (files, _) = tool(&store, "brief", json!({"action": "files", "name": "project"}));
        assert!(files.contains("project.md is 9") && files.contains("Move the older decisions to docs/decisions.md"), "{files}");
        tool(&store, "brief", json!({"action": "write", "name": "project", "section": "Decisions", "text": "- Tabs on Expenses"}));
        assert!(tool(&store, "brief", json!({"action": "files", "name": "nope.md"})).1);
        assert!(tool(&store, "brief", json!({"action": "write", "name": "../x", "text": "x"})).1);
        let (opened, _) = tool(&store, "projects", json!({"action": "open", "project": "demo"}));
        assert!(opened.contains("documents (read them first: `brief` action=files): project.md, docs/research/interviews.md"), "{opened}");

        // An older maquette: its brief.md and plan.md, merged word for word, for the agent to
        // reorganize; without them, the template to start from.
        let older = store.create("Older").unwrap();
        let root = store.project_dir(&older.id);
        std::fs::remove_file(root.join("project.md")).unwrap();
        std::fs::create_dir_all(root.join("brief")).unwrap();
        std::fs::write(root.join("brief/brief.md"), "# Brief\n\nA shared shopping list.\n").unwrap();
        std::fs::write(root.join("brief/sketch.png"), [0u8]).unwrap();
        let (files, _) = tool(&store, "brief", json!({"action": "files", "project": "older"}));
        assert!(files.contains("A shared shopping list.") && files.contains("holds an older brief.md and plan.md, merged word for word"), "{files}");
        // What could not be merged or moved is named, for the agent to read.
        assert!(files.contains("\n\nbotgma/brief/ still holds brief/sketch.png: documents of an earlier Botgma"), "{files}");
        let (opened, _) = tool(&store, "projects", json!({"action": "open", "project": "older"}));
        assert!(opened.contains("\nbotgma/brief/ still holds brief/sketch.png"), "{opened}");
        let merged = std::fs::read_to_string(root.join("project.md")).unwrap();
        let (wrote, _) = tool(&store, "brief", json!({"action": "write", "project": "older", "name": "project.md", "text": merged}));
        assert!(wrote.contains("it still holds the older brief and plan"), "{wrote}");
        std::fs::remove_file(root.join("project.md")).unwrap();
        std::fs::remove_dir_all(root.join("brief")).unwrap();
        let (files, failed) = tool(&store, "brief", json!({"action": "files", "project": "older"}));
        assert!(!failed && files.starts_with("no project.md yet in older") && files.ends_with("One `- ` item per question for you; once answered, it moves to Decisions."), "{files}");
        tool(&store, "projects", json!({"action": "open", "project": "demo"}));

        // What the project is for goes in project.md, not in the brief.
        let (set, failed) = tool(&store, "brief", json!({"action": "set", "goal": "Split expenses"}));
        assert!(failed && set.contains("give the fields: references (what the project is for, its flows and its look go in project.md"), "{set}");
        let (set, failed) = tool(&store, "brief", json!({"action": "add", "goal": "Split expenses", "references": [{"note": "Calm"}]}));
        assert!(!failed && set.contains("added to references") && set.contains("'goal' is not kept here"), "{set}");
        tool(&store, "brief", json!({"action": "remove", "ids": ["r1"]}));
        let (added, _) = tool(&store, "brief", json!({"action": "add",
            "references": [{"src": PNG, "note": "Soft cards", "tag": "layout"}, {"source": "https://example.com", "note": "Tone"}]}));
        assert!(added.contains("new references r1, r2") && added.contains("(shown on the Inspiration page)"), "{added}");
        let p = store.load("demo").unwrap();
        assert!(p.brief.references[0].src.starts_with("asset:"), "the image is copied into the maquette");

        // Graphic directions are alternatives now: the agent is told so, and nothing changes.
        let (dirs, failed) = tool(&store, "brief", json!({"action": "add", "directions": [{"name": "A · Neo-brutal"}]}));
        assert!(failed && dirs.contains("graphic directions are alternatives now") && dirs.contains("`versions` action=create"), "{dirs}");
        let (brief, _) = tool(&store, "brief", json!({"action": "get"}));
        assert!(brief.starts_with("references of demo (Inspiration page):\nReferences (2):"), "{brief}");
        assert!(brief.contains("r1 [layout] Soft cards") && brief.contains("r2 (link) Tone — https://example.com"), "{brief}");
        // Opening the maquette gives the agent its references.
        assert!(tool(&store, "projects", json!({"action": "open", "project": "demo"})).0.contains("r1 [layout] Soft cards"));

        // The Inspiration page is generated: it renders, it cannot be edited.
        let (_, failed) = tool(&store, "render", json!({"page": "Inspiration"}));
        assert!(!failed);
        let (tree, _) = tool(&store, "get_tree", json!({"page": "Inspiration"}));
        assert!(tree.contains("\"References\""), "{tree}");
        assert!(tool(&store, "add", json!({"page": "Inspiration", "nodes": [{"text": "x"}]})).1);

        let (missing, failed) = tool(&store, "brief", json!({"action": "add", "references": ["/nope/shot.png"]}));
        assert!(!failed && missing.contains("cannot read image"), "{missing}");
        assert_eq!(store.load("demo").unwrap().brief.references.len(), 2);

        assert!(tool(&store, "brief", json!({"action": "remove", "ids": ["r1"]})).0.contains("removed 1"));
        assert!(tool(&store, "brief", json!({"action": "remove", "ids": ["r9"]})).1);
        // Undo brings the reference back.
        tool(&store, "history", json!({"action": "undo"}));
        assert_eq!(store.load("demo").unwrap().brief.references.len(), 2);

        // A maquette without the Inspiration page gets it with its first reference.
        let mut old = store.load("demo").unwrap();
        old.pages.retain(|pg| pg.kind.as_deref() != Some("inspiration"));
        old.brief = Default::default();
        store.save(&old).unwrap();
        let (set, _) = tool(&store, "brief", json!({"action": "add", "references": [{"note": "A"}]}));
        assert!(set.contains("added \"Inspiration\" page"), "{set}");
        // An existing code project: its maquette goes in its botgma/ folder, its own Markdown
        // files are listed for context and never changed.
        let code = dir.join("code-app");
        std::fs::create_dir_all(&code).unwrap();
        std::fs::write(code.join("README.md"), "# Code app\n").unwrap();
        let (opened, failed) = tool(&store, "projects", json!({"action": "open", "folder": code.to_string_lossy()}));
        assert!(!failed && opened.contains("active project: code-app"), "{opened}");
        assert!(opened.contains("the project's own Markdown files") && opened.contains("README.md"), "{opened}");
        assert!(code.join("botgma").join("maquette.json").exists());
        assert_eq!(std::fs::read_to_string(code.join("README.md")).unwrap(), "# Code app\n");
        let (list, _) = tool(&store, "projects", json!({"action": "list"}));
        assert!(list.contains("code-app \"code-app\""), "{list}");

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn outputs_stay_small() {
        let (dir, store) = store("small");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        let screen = |name: &str, icon: &str| json!({"type": "section", "name": name, "children": [
            {"type": "frame", "name": name, "layout": "column", "gap": 16.0, "padding": 24, "children": [
                {"name": "Title", "text": format!("{name} title")},
                {"type": "frame", "name": "Row", "layout": "row", "children": [{"icon": icon}, {"name": "Label", "text": "Label"}]}
            ]}
        ]});
        let (text, failed) = tool(&store, "add", json!({"page": "Mobile", "nodes": [screen("Home", "no-such-icon"), screen("Profile", "user")]}));
        assert!(!failed, "{text}");
        assert!(text.contains("unknown icon 'no-such-icon'"), "{text}");
        let p = store.load("demo").unwrap();
        let mobile = p.page(Some("Mobile")).unwrap();
        let profile = mobile.children[1]["children"][0]["id"].as_str().unwrap().to_string();

        // Editing one screen does not repeat the problems of another.
        let (text, _) = tool(&store, "update", json!({"updates": [{"id": profile, "fill": "#fff"}]}));
        assert!(!text.contains("no-such-icon"), "{text}");

        // A batch of patches is answered in one line; a few, or `outline`, with their outline.
        let ids: Vec<String> = p.find(&profile).unwrap()["children"].as_array().unwrap().iter().map(|c| c["id"].as_str().unwrap().to_string()).collect();
        let row = ids[1].clone();
        let mut batch: Vec<Value> = ids.iter().map(|id| json!({"id": id, "opacity": 0.9})).collect();
        batch.push(json!({"id": profile, "gap": 12}));
        let (text, _) = tool(&store, "update", json!({"updates": batch.clone()}));
        assert!(text.contains(" frame \"Row\"") && !text.starts_with("updated"), "3 layers: each outlined\n{text}");
        // A layer patched twice counts once.
        let label = p.find(&row).unwrap()["children"][1]["id"].as_str().unwrap().to_string();
        batch.push(json!({"id": label, "opacity": 0.5}));
        batch.push(json!({"id": row, "gap": 4}));
        let (text, _) = tool(&store, "update", json!({"updates": batch.clone()}));
        // Only the first line: a machine without the default font adds a warning below it.
        assert_eq!(text.lines().next(), Some(format!("updated 4 layers: {}, {row}, {profile}, {label} (`outline: true` lists them)", ids[0]).as_str()));
        let (text, _) = tool(&store, "update", json!({"updates": batch, "outline": true}));
        assert!(text.contains(&format!("{profile} frame \"Profile\"")) && !text.contains("updated 4 layers"), "{text}");

        // A page: sections and screens only. A node: names and sizes; its props when asked.
        let (page, _) = tool(&store, "get_tree", json!({"page": "Mobile"}));
        assert!(page.contains("… 2 children") && !page.contains("Label") && !page.contains('{'), "{page}");
        let (node, _) = tool(&store, "get_tree", json!({"id": profile}));
        assert!(!node.contains('{') && node.contains("text \"Title\""), "{node}");
        let (node, _) = tool(&store, "get_tree", json!({"id": profile, "props": true}));
        assert!(node.contains("\"gap\":12,") && !node.contains("null"), "{node}");
        // JSON, for code: the authored node, whole.
        let (raw, _) = tool(&store, "get_tree", json!({"id": profile, "format": "json"}));
        let parsed: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!((parsed["gap"].as_f64(), parsed["children"][1]["children"][1]["text"].as_str()), (Some(12.0), Some("Label")));
        let (raw, _) = tool(&store, "get_tree", json!({"page": "Mobile", "format": "json"}));
        assert_eq!(serde_json::from_str::<Value>(&raw).unwrap().as_array().map(Vec::len), Some(2));
        let (generated, failed) = tool(&store, "get_tree", json!({"page": "Icons", "format": "json"}));
        assert!(failed && generated.contains("is generated"), "{generated}");
        // A name that repeats the text is not shown twice.
        assert!(node.contains("text \"Title\""), "{node}");
        assert!(node.lines().any(|l| l.contains(" text ") && l.matches("\"Label\"").count() == 1), "{node}");

        // A page too large to read is not rendered: its screens are listed instead.
        let wide: Vec<Value> = (0..12).map(|i| json!({"type": "frame", "name": format!("S{i}"), "w": 390, "h": 3000})).collect();
        tool(&store, "add", json!({"page": "Mobile", "nodes": [{"type": "section", "name": "Long", "children": wide}]}));
        let (text, _) = tool(&store, "render", json!({"page": "Mobile"}));
        assert!(text.contains("would be unreadable") && text.contains("\"Long\""), "{text}");
        let res = handle(&store, &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "render", "arguments": {"id": profile}}}), false).unwrap();
        assert_eq!(res["result"]["content"][0]["type"], "image");

        // The reference comes by topic.
        let (topics, _) = tool(&store, "reference", json!({}));
        assert!(topics.contains("brief — project.md and references"), "{topics}");
        let (layout, _) = tool(&store, "reference", json!({"topic": "layout, brief"}));
        assert!(layout.starts_with("## layout") && layout.contains("## brief") && !layout.contains("## figma"), "{layout}");
        assert!(tool(&store, "reference", json!({"topic": "nope"})).1);
        // Another word: the topic that says it most, instead of an error.
        let (icons, failed) = tool(&store, "reference", json!({"topic": "icons"}));
        assert!(!failed && icons.starts_with("(no topic 'icons': the closest is media;") && icons.contains("\n\n## media"), "{icons}");
        let (both, _) = tool(&store, "reference", json!({"topic": "media, icons"}));
        assert_eq!(both.matches("## media").count(), 1, "{both}");
        assert!(tool(&store, "reference", json!({"topic": ["", "layout"]})).0.starts_with("## layout"));
        // Too short a word is in every topic: an error, not the longest one.
        assert!(tool(&store, "reference", json!({"topic": "on"})).1);
        // A batch that gives a layer new children outlines it: the agent needs their ids.
        let mut batch: Vec<Value> = ids.iter().chain([&profile, &label]).map(|id| json!({"id": id, "opacity": 1})).collect();
        batch.push(json!({"id": row, "children": [{"text": "New"}]}));
        let (text, _) = tool(&store, "update", json!({"updates": batch}));
        assert!(text.contains("\n  n") && text.contains("\"New\"") && !text.starts_with("updated"), "{text}");
        assert!(cap("a\n".repeat(MAX_TEXT), "ask less").ends_with("cut: ask less"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_screen_grown_taller_moves_the_scenarios_below_it() {
        let (dir, store) = store("apart");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        let scenario = |name: &str| json!({"type": "section", "name": name, "children": [{"type": "frame", "name": name, "h": 900}]});
        tool(&store, "add", json!({"page": "Desktop", "nodes": [scenario("First"), scenario("Second"), scenario("Third")]}));
        let top = |i: usize| store.load("demo").unwrap().page(Some("Desktop")).unwrap().children[i].clone();
        // Stacked 160 px apart.
        assert_eq!([top(1)["y"].as_f64(), top(2)["y"].as_f64()], [Some(1060.0), Some(2120.0)]);
        let first = top(0)["children"][0]["id"].as_str().unwrap().to_string();
        let (text, failed) = tool(&store, "update", json!({"updates": [{"id": first, "h": 1300}]}));
        assert!(!failed && text.contains("moved Second, Third on page Desktop so they no longer overlap"), "{text}");
        assert_eq!([top(1)["y"].as_f64(), top(2)["y"].as_f64()], [Some(1460.0), Some(2520.0)]);
        // One step undoes the edit and the move together.
        tool(&store, "history", json!({"action": "undo"}));
        assert_eq!([top(1)["y"].as_f64(), top(2)["y"].as_f64()], [Some(1060.0), Some(2120.0)]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_change_keeps_what_another_process_saved_meanwhile() {
        let (dir, store) = store("lock");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        let names = || -> Vec<Value> { store.load("demo").unwrap().page(Some("Desktop")).unwrap().children.iter().map(|c| c["name"].clone()).collect() };
        std::thread::scope(|scope| {
            let (ready, wait) = std::sync::mpsc::channel();
            let store = &store;
            // Another writer (the app), on another thread as in another process: it holds the
            // maquette's lock while it changes the maquette.
            scope.spawn(move || {
                let _lock = store.lock("demo").unwrap();
                ready.send(()).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(200));
                let mut p = store.load("demo").unwrap();
                let i = p.page_index(Some("Desktop")).unwrap();
                p.pages[i].children.push(json!({"id": "n900", "type": "frame", "name": "Other"}));
                store.save(&p).unwrap();
            });
            wait.recv().unwrap();
            let (text, failed) = tool(store, "add", json!({"page": "Desktop", "nodes": [{"type": "frame", "name": "Home"}]}));
            assert!(!failed, "{text}");
        });
        let names = names();
        assert!(names.contains(&json!("Other")) && names.contains(&json!("Home")), "{names:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_state_goes_right_after_its_screen_and_the_audit_flags_disorder() {
        let (dir, store) = store("states");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        let screen = |name: &str| json!({"type": "frame", "name": name});
        let section = |name: &str, screens: &[&str]| json!({"type": "section", "name": name, "children": screens.iter().map(|s| screen(s)).collect::<Vec<_>>()});
        tool(&store, "add", json!({"page": "Desktop", "nodes": [section("1 · Sign in", &["Sign in", "Sign in · error", "Forgot password"]), section("2 · Home", &["Home"])]}));
        let names = |i: usize| -> Vec<String> {
            let p = store.load("demo").unwrap();
            p.page(Some("Desktop")).unwrap().children[i]["children"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap().to_string()).collect()
        };
        // Added to the page, a state lands in its screen's section, after the screen's other states.
        let (text, failed) = tool(&store, "add", json!({"page": "Desktop", "nodes": [screen("Sign in · loading")]}));
        assert!(!failed && text.contains("placed after its screen, in section '1 · Sign in'"), "{text}");
        assert_eq!(names(0), ["Sign in", "Sign in · error", "Sign in · loading", "Forgot password"]);
        // An index the agent gives wins.
        let home = store.load("demo").unwrap().page(Some("Desktop")).unwrap().children[1]["id"].as_str().unwrap().to_string();
        tool(&store, "add", json!({"parent": home, "index": 0, "nodes": [screen("Home · empty")]}));
        assert_eq!(names(1), ["Home · empty", "Home"]);
        let (audit, _) = tool(&store, "audit", json!({}));
        assert!(audit.contains("'Home · empty' (page Desktop): not right after 'Home'"), "{audit}");
        assert!(!audit.contains("'Sign in ·"), "{audit}");
        // A gap in the numbers, a catch-all section and a state away from its screen.
        tool(&store, "add", json!({"page": "Desktop", "nodes": [section("4 · States", &["Forgot password · sent"])]}));
        let (audit, _) = tool(&store, "audit", json!({}));
        for expected in [
            "page Desktop: sections numbered 1, 2, 4; number them 1, 2, 3…",
            "section '4 · States' (page Desktop): a catch-all",
            "'Forgot password · sent' (page Desktop) is in '4 · States', its screen 'Forgot password' in '1 · Sign in'",
        ] {
            assert!(audit.contains(expected), "{expected}\n{audit}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn components_list_their_description_and_uses() {
        let (dir, store) = store("uses");
        tool(&store, "projects", json!({"action": "create", "name": "Demo"}));
        let (text, _) = tool(&store, "add", json!({"page": "Components", "nodes": [{"type": "frame", "name": "Chip", "layout": "row", "children": [{"text": "{label}"}]}]}));
        let id = text.split(|c: char| !c.is_alphanumeric()).find(|w| w.starts_with('n') && w[1..].parse::<u32>().is_ok()).unwrap().to_string();
        let (made, failed) = tool(&store, "components", json!({"action": "create", "id": id, "name": "Chip", "props": {"label": "New"},
            "description": "A short status next to a title; use Badge for counts. Its label stays under 12 characters."}));
        assert!(!failed, "{made}");
        tool(&store, "add", json!({"page": "Mobile", "nodes": [{"type": "frame", "name": "Home", "layout": "column", "children": [{"of": "Chip"}, {"of": "Chip"}]}]}));
        let (list, _) = tool(&store, "components", json!({"action": "list"}));
        // The list gives the first sentence; the component by name, all of it.
        assert!(list.contains("Chip (") && list.trim_end().ends_with("· 2 instances — A short status next to a title; use Badge for counts."), "{list}");
        let (one, _) = tool(&store, "components", json!({"action": "list", "name": "Chip"}));
        assert!(one.starts_with("Chip — A short status next to a title; use Badge for counts. Its label stays under 12 characters.\n"), "{one}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn styles_warn_about_bad_device_values() {
        let (dir, store) = store("styles");
        assert!(!tool(&store, "projects", json!({"action": "create", "name": "Demo"})).1);
        let (text, failed) = tool(&store, "styles", json!({"text": {"title": {"size": 28, "desktop": {"size": 48}}}}));
        assert!(!failed && !text.contains("Warnings"), "{text}");
        let (text, _) = tool(&store, "styles", json!({"text": {"lead": {"size": 18, "tablet": 20}}}));
        assert!(text.contains("Warnings:") && text.contains("lead"), "{text}");
        // A change merges into the style: what it does not name stays; null removes a key.
        assert!(!tool(&store, "styles", json!({"text": {"title": {"weight": 700, "lineHeight": 1.1}}})).1);
        assert!(!tool(&store, "styles", json!({"text": {"title": {"lineHeight": null}}})).1);
        // A device the style did not have yet loses its nulls too.
        assert!(!tool(&store, "styles", json!({"text": {"title": {"tablet": {"size": 36, "lineHeight": null}}}})).1);
        let title = &store.load("demo").unwrap().styles.text["title"];
        assert_eq!(title, &json!({"size": 28, "weight": 700, "desktop": {"size": 48}, "tablet": {"size": 36}}));
        // null for the whole style removes it.
        assert!(!tool(&store, "styles", json!({"text": {"lead": null}})).1);
        assert!(!store.load("demo").unwrap().styles.text.contains_key("lead"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn selection_annotations_and_undo() {
        let (dir, store) = store("flow");
        assert!(!tool(&store, "projects", json!({"action": "create", "name": "Demo"})).1);
        let (text, failed) = tool(&store, "add", json!({"page": "Mobile", "nodes": [{"type": "frame", "name": "Home", "w": 390, "h": 844}]}));
        assert!(!failed, "{text}");
        let p = store.load("demo").unwrap();
        let mobile = p.page(Some("Mobile")).unwrap();
        let id = mobile.children[0]["id"].as_str().unwrap().to_string();

        // The agent sees what the user selected in the app.
        assert!(tool(&store, "selection", json!({})).0.contains("nothing is selected"));
        store.set_state("selection", json!({"project": "demo", "page": mobile.id, "id": id, "name": "Home"}));
        assert!(tool(&store, "selection", json!({})).0.contains(&format!("Home ({id})")));

        // Annotations: listed for the agent, removed once fixed.
        botgma_core::annotations::add(&store, "demo", botgma_core::annotations::Author::User, Some(&mobile.id), Some((id.clone(), "Home".into())), "Use the brand color", (Some(390.0), Some(0.0))).unwrap();
        let (list, _) = tool(&store, "annotations", json!({"project": "demo"}));
        assert!(list.contains("a1") && list.contains("Use the brand color"), "{list}");
        assert!(tool(&store, "annotations", json!({"action": "resolve", "ids": ["a1"]})).0.contains("resolved 1"));
        assert!(botgma_core::annotations::list(&store, "demo").is_empty());
        let (added, _) = tool(&store, "annotations", json!({"action": "add", "id": id, "text": "Which logo?"}));
        assert!(added.contains("added annotation a2 on page Mobile"), "{added}");
        let note = &botgma_core::annotations::list(&store, "demo")[0];
        assert_eq!((note.node_name.as_deref(), note.x, note.author), (Some("Home"), 390.0, botgma_core::annotations::Author::Agent));
        // The user answers the agent's note in the app; the agent reads the answer and replies.
        botgma_core::annotations::reply(&store, "demo", "a2", botgma_core::annotations::Author::User, "The round one").unwrap();
        let (list, _) = tool(&store, "annotations", json!({}));
        assert!(list.contains("a2 · you · page Mobile on Home") && list.contains("Which logo?\n  ↳ user: The round one\n  (the user answered: act on it)"), "{list}");
        let (replied, failed) = tool(&store, "annotations", json!({"action": "reply", "ids": ["a2"], "text": "Done, check it"}));
        assert!(!failed && replied.contains("replied to a2"), "{replied}");
        let (list, _) = tool(&store, "annotations", json!({}));
        assert!(list.contains("↳ you: Done, check it") && !list.contains("act on it"), "{list}");
        assert!(tool(&store, "annotations", json!({"action": "reply", "ids": ["a2"]})).1);
        assert!(tool(&store, "annotations", json!({"action": "resolve", "ids": "a2"})).0.contains("resolved 1"));
        // A note of the agent with no layer and no spot is on the whole maquette, not on a page.
        let (added, _) = tool(&store, "annotations", json!({"action": "add", "text": "Proposal: warmer colors"}));
        assert!(added.contains("added annotation a3 on the whole maquette"), "{added}");
        let note = &botgma_core::annotations::list(&store, "demo")[0];
        assert!(note.general && note.page.is_none(), "{note:?}");
        assert!(tool(&store, "annotations", json!({})).0.contains("a3 · you · the whole maquette: Proposal: warmer colors"));
        let (added, _) = tool(&store, "annotations", json!({"action": "add", "page": "Mobile", "text": "Here?"}));
        assert!(added.contains("added annotation a4 on the whole maquette (`page` alone is ignored"), "{added}");
        assert!(tool(&store, "annotations", json!({"action": "resolve", "ids": "a4"})).0.contains("resolved 1"));
        assert!(tool(&store, "annotations", json!({"action": "resolve", "ids": "a3"})).0.contains("resolved 1"));
        // A layer inside a component instance, annotated in the app: the agent learns where to change it.
        botgma_core::annotations::add(&store, "demo", botgma_core::annotations::Author::User, Some(&mobile.id), Some((format!("{id}/n9"), "Label".into())), "Shorter", (Some(0.0), Some(0.0))).unwrap();
        let (list, _) = tool(&store, "annotations", json!({"project": "demo"}));
        assert!(list.contains(&format!("on Label ({id}/n9, a layer of instance {id}: override it there")), "{list}");
        assert!(tool(&store, "annotations", json!({"action": "resolve", "ids": "a5"})).0.contains("resolved 1"));
        // Notes at a spot and on the whole maquette say where they are.
        botgma_core::annotations::add(&store, "demo", botgma_core::annotations::Author::User, Some(&mobile.id), None, "More air", (Some(120.4), Some(80.0))).unwrap();
        botgma_core::annotations::add(&store, "demo", botgma_core::annotations::Author::User, Some(&mobile.id), None, "Darker overall", (None, None)).unwrap();
        let (list, _) = tool(&store, "annotations", json!({"project": "demo"}));
        assert!(list.contains("a6 · user · page Mobile at 120,80: More air"), "{list}");
        assert!(list.contains("a7 · user · the whole maquette: Darker overall"), "{list}");
        // A note the user handed to an agent app's thread: other sessions leave it to that thread.
        let a7 = botgma_core::annotations::find(&store, "demo", &["a7".into()]).unwrap();
        botgma_core::annotations::mark_sent(&store, "demo", &a7, "T3 Code", None, None).unwrap();
        let (list, _) = tool(&store, "annotations", json!({"project": "demo"}));
        assert!(list.contains("Darker overall\n  (sent to T3 Code: the thread started for it fixes it"), "{list}");
        assert!(!list.contains("More air\n  (sent"), "{list}");
        // The note being fixed: marked as the agent's work in progress until it is resolved.
        assert!(tool(&store, "annotations", json!({"action": "start", "ids": "a6"})).0.contains("started 1"));
        assert!(botgma_core::annotations::list(&store, "demo")[0].working.is_some());
        assert!(tool(&store, "annotations", json!({"action": "resolve", "ids": ["a6", "a7"]})).0.contains("resolved 2"));
        let (err, failed) = tool(&store, "annotations", json!({"action": "add", "text": "More air", "x": 120}));
        assert!(failed && err.contains("both x and y"), "{err}");

        // Undo is the agent's (the app has none).
        assert!(tool(&store, "history", json!({"project": "demo", "action": "undo"})).0.contains("undid 1"));
        assert!(store.load("demo").unwrap().find(&id).is_none());

        // The removed Brief and Moodboard views fall back to the Inspiration page.
        let inspiration = store.load("demo").unwrap().pages.iter().find(|pg| pg.kind.as_deref() == Some("inspiration")).map(|pg| pg.id.clone());
        assert!(inspiration.is_some());
        for view in ["brief", "Moodboard"] {
            assert!(!tool(&store, "show", json!({"page": view})).1);
            assert_eq!(store.state()["show"]["page"].as_str(), inspiration.as_deref(), "{view}");
        }
        // The removed overview of every screen falls back to the device page with screens.
        assert!(!tool(&store, "show", json!({"page": "all"})).1);
        assert_eq!(store.state()["show"]["page"], mobile.id.as_str());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_app_learns_what_the_agent_works_on() {
        let (dir, store) = store("focus");
        let focus = || store.state()["agent"].clone();
        assert!(!tool(&store, "projects", json!({"action": "create", "name": "Demo"})).1);
        // A maquette is named; a call that creates one names none.
        assert_eq!(focus().get("project"), None);
        let (out, failed) = tool(&store, "add", json!({"page": "Mobile", "nodes": [{"type": "frame", "name": "Expenses", "w": 390, "h": 844, "children": [{"type": "frame", "name": "Card", "w": 100, "h": 40}]}]}));
        assert!(!failed, "{out}");
        let mobile = store.load("demo").unwrap().pages.iter().find(|pg| pg.name == "Mobile").unwrap().id.clone();
        // A screen added on a page.
        assert_eq!((focus()["tool"].as_str(), focus()["project"].as_str(), focus()["page"].as_str(), focus()["screen"].as_str()), (Some("add"), Some("demo"), Some(mobile.as_str()), Some("Expenses")));
        let p = store.load("demo").unwrap();
        let card = p.pages.iter().find(|pg| pg.id == mobile).unwrap().screens().next().unwrap()["children"][0]["id"].as_str().unwrap().to_string();
        // A layer inside a screen: the screen that holds it.
        assert!(!tool(&store, "update", json!({"updates": [{"id": card, "fill": "#fff"}]})).1);
        assert_eq!((focus()["page"].as_str(), focus()["screen"].as_str()), (Some(mobile.as_str()), Some("Expenses")));
        // A note: its number for the app, and the screen of its layer.
        botgma_core::annotations::add(&store, "demo", botgma_core::annotations::Author::User, Some(&mobile), Some((card.clone(), "Card".into())), "Rounder", (Some(0.0), Some(0.0))).unwrap();
        assert!(tool(&store, "annotations", json!({"action": "start", "ids": "a1"})).0.contains("started 1"));
        assert_eq!((focus()["action"].as_str(), focus()["note"].as_str(), focus()["screen"].as_str()), (Some("start"), Some("a1"), Some("Expenses")));
        // A note on the whole maquette names no page, even with one.
        assert!(!tool(&store, "annotations", json!({"action": "add", "page": "Mobile", "text": "Darker"})).1);
        assert_eq!((focus()["project"].as_str(), focus().get("page")), (Some("demo"), None));
        // What a move moves, not where to: a second screen receives the card.
        assert!(!tool(&store, "add", json!({"page": "Mobile", "nodes": [{"type": "frame", "name": "Profile", "w": 390, "h": 844}]})).1);
        let profile = store.load("demo").unwrap().pages.iter().find(|pg| pg.id == mobile).unwrap().screens().find(|sc| sc["name"] == "Profile").unwrap()["id"].as_str().unwrap().to_string();
        assert!(!tool(&store, "move", json!({"ids": [card], "parent": profile})).1);
        assert_eq!(focus()["screen"].as_str(), Some("Expenses"));
        // A document of the project, by the name the tool gives it.
        assert!(!tool(&store, "brief", json!({"action": "write", "name": "project", "text": "# Demo"})).1);
        assert_eq!((focus()["doc"].as_str(), focus()["project"].as_str(), focus().get("screen")), (Some("project.md"), Some("demo"), None));
        // The version its edits go to: the default one, then the alternative the maquette became.
        assert_eq!(focus()["version"].as_u64(), Some(0));
        assert!(!tool(&store, "versions", json!({"action": "create", "description": "Darker"})).1);
        assert_eq!(focus()["version"].as_u64(), Some(1));
        assert!(!tool(&store, "render", json!({"page": "Mobile"})).1);
        assert_eq!(focus()["version"].as_u64(), Some(1));
        // Every call above counts once: projects, add, update, 2 annotations, add, move, brief,
        // versions (said twice, counted once) and render.
        assert_eq!(focus()["calls"].as_u64(), Some(10));
        let _ = std::fs::remove_dir_all(dir);
    }
}
