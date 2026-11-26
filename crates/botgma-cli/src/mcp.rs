//! MCP server over stdio (newline-delimited JSON-RPC 2.0).

use base64::Engine;
use botgma_core::model;
use botgma_core::render;
use botgma_core::store::{Page, Project, Store, now_ms};
use botgma_core::svg::Mode;
use botgma_core::{icons, text};
use serde_json::{Map, Value, json};
use std::io::{BufRead, Write};

pub const REFERENCE: &str = include_str!("reference.md");

enum Content {
    Text(String),
    Image(Vec<u8>),
}

type ToolResult = Result<Vec<Content>, String>;

pub fn run(store: Store, port: u16) {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(&line) else {
            let _ = writeln!(
                stdout,
                "{}",
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"parse error"}})
            );
            let _ = stdout.flush();
            continue;
        };
        if let Some(resp) = handle(&store, port, &msg) {
            let _ = writeln!(stdout, "{resp}");
            let _ = stdout.flush();
        }
    }
    // Claude closed the session: sync what is left without waiting.
    botgma_core::sync::run_once(&store, true);
}

/// Line describing a tool call for the git sync commit message ("add · kwitzy/Mobile"), or
/// None for calls that only read.
fn sync_line(store: &Store, name: &str, a: &Map<String, Value>) -> Option<String> {
    let action = s(a, "action");
    let reads = matches!(name, "get_tree" | "render" | "reference" | "audit" | "show" | "icons" | "skills" | "workspace")
        || matches!(action, Some("list" | "info" | "states" | "open"));
    if reads {
        return None;
    }
    let project = s(a, "project").map(str::to_string).or_else(|| store.active_project()).unwrap_or_default();
    let place = match s(a, "page") {
        Some(page) => format!("{project}/{page}"),
        None => project,
    };
    let what = match action {
        Some(act) => format!("{name} {act}"),
        None => name.to_string(),
    };
    Some(format!("{what} · {place}"))
}

fn handle(store: &Store, port: u16, msg: &Value) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(json!({}));
    let id = id?; // notifications get no response
    let result = match method {
        "initialize" => {
            let version = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("2025-06-18");
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "botgma", "version": env!("CARGO_PKG_VERSION")},
                "instructions": format!("Viewer for the user: http://localhost:{port}\n\n{REFERENCE}"),
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            let args = args.as_object().cloned().unwrap_or_default();
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                call(store, port, name, &args)
            }))
            .unwrap_or_else(|_| Err("internal error (panic) — please report".into()));
            if res.is_ok()
                && let Some(line) = sync_line(store, name, &args)
            {
                botgma_core::sync::record(store, &line);
            }
            match res {
                Ok(contents) => {
                    json!({"content": contents.into_iter().map(content_json).collect::<Vec<_>>()})
                }
                Err(e) => {
                    json!({"content": [{"type": "text", "text": format!("Error: {e}")}], "isError": true})
                }
            }
        }
        "resources/list" => json!({"resources": []}),
        "prompts/list" => json!({"prompts": []}),
        _ => {
            return Some(
                json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":format!("unknown method {method}")}}),
            );
        }
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

fn content_json(c: Content) -> Value {
    match c {
        Content::Text(t) => json!({"type": "text", "text": t}),
        Content::Image(png) => json!({
            "type": "image",
            "mimeType": "image/png",
            "data": base64::engine::general_purpose::STANDARD.encode(png),
        }),
    }
}

fn tools() -> Value {
    let project =
        json!({"type": "string", "description": "Project id or name (default: last used)"});
    let page = json!({"type": "string", "description": "Page id or name (default: last used / first page)"});
    let ids = json!({"type": "array", "items": {"type": "string"}});
    json!([
        {
            "name": "workspace",
            "description": "The folder holding the user's maquettes (one sub-folder per maquette, meant to be a git repo), the viewer URL and the inbox where .fig files are auto-imported. info: show it. set: switch to another folder (created if needed; existing maquettes stay where they are).",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["info", "set"]},
                "path": {"type": "string"}
            }, "required": ["action"]}
        },
        {
            "name": "projects",
            "description": "Maquettes (projects): list, create, open (make active and show it in the viewer), rename, duplicate (copy under `name`), or delete (moved to ~/.botgma/trash). Creating one makes it active with the standard pages.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["list", "create", "open", "rename", "duplicate", "delete"]},
                "project": project, "name": {"type": "string"}
            }, "required": ["action"]}
        },
        {
            "name": "pages",
            "description": "Pages. Every maquette has standard pages: Components (all main components, arranged in sets; components specific to one media go in its section: Mobile, Tablet or Desktop), Design system and Icons (generated from variables, text styles and icons — read-only), Mobile / Tablet / Desktop (screens only; every screen gets the page's width: 390, 768, 1440). Actions: list, create, rename, delete, set_background, set_modes (variable modes for a page), set_device (screen size w×h of a device page), ensure_standard (add missing standard pages, give them their English names and move components found on device pages to the Components page), reorganize (ensure_standard, plus: main components drawn inside screens move to Components and leave an instance, row titles of device pages become scenario sections, sets are arranged — nothing is deleted).",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["list", "create", "rename", "delete", "set_background", "set_modes", "set_device", "ensure_standard", "reorganize"]},
                "kind": {"type": "string", "description": "create: page role (components, mobile, tablet, desktop…)"},
                "w": {"type": "number"}, "h": {"type": "number"},
                "project": project, "page": page, "name": {"type": "string"}, "background": {"type": "string"},
                "modes": {"type": "object"}
            }, "required": ["action"]}
        },
        {
            "name": "get_tree",
            "description": "Outline of a page (or of one node): id, type, name, computed size and absolute position, and authored props. Use it to find ids before update.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "page": page,
                "id": {"type": "string", "description": "Only this node's subtree"},
                "depth": {"type": "integer", "description": "Max depth (default 50)"},
                "props": {"type": "boolean", "description": "Include authored props (default true)"}
            }}
        },
        {
            "name": "add",
            "description": "Add nodes (with nested children) to a page or inside a parent node. Write whole screens in one call using auto-layout. See the reference in the server instructions (or the `reference` tool) for all props. Returns the created ids with computed geometry.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "page": page,
                "parent": {"type": "string", "description": "Parent node id (default: page root)"},
                "index": {"type": "integer", "description": "Insert position among siblings (default: end = on top)"},
                "nodes": {"type": "array", "items": {"type": "object"}, "description": "Node specs, e.g. {\"type\":\"frame\",\"name\":\"Home\",\"w\":390,\"h\":844,\"layout\":\"column\",\"children\":[…]}"},
                "render": {"type": "boolean", "description": "Also return a PNG of the affected top-level frame(s)"}
            }, "required": ["nodes"]}
        },
        {
            "name": "update",
            "description": "Patch props of one or many nodes: [{\"id\":\"n3\",\"fill\":\"#fff\",\"text\":\"Hi\"}]. null removes a prop; \"children\" replaces the children.",
            "inputSchema": {"type": "object", "properties": {
                "project": project,
                "updates": {"type": "array", "items": {"type": "object"}},
                "render": {"type": "boolean", "description": "Also return a PNG of the affected top-level frame(s)"}
            }, "required": ["updates"]}
        },
        {
            "name": "delete",
            "description": "Delete nodes (with their children).",
            "inputSchema": {"type": "object", "properties": {"project": project, "ids": ids}, "required": ["ids"]}
        },
        {
            "name": "move",
            "description": "Reparent and/or reorder nodes. parent = node id or page id/name (top level). index = position among siblings (0 = bottom). To change coordinates use update.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "ids": ids,
                "parent": {"type": "string"}, "index": {"type": "integer"}
            }, "required": ["ids"]}
        },
        {
            "name": "duplicate",
            "description": "Duplicate nodes (deep copy with new ids), inserted right after the originals. Top-level frames are placed to the right by default.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "ids": ids,
                "dx": {"type": "number"}, "dy": {"type": "number"},
                "parent": {"type": "string", "description": "Put the copies in another parent"}
            }, "required": ["ids"]}
        },
        {
            "name": "render",
            "description": "Render a node (cropped to it) or a whole page to PNG and return the image so you can check the result.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "page": page,
                "id": {"type": "string", "description": "Node to render (default: whole page)"},
                "scale": {"type": "number", "description": "Pixel ratio (default: auto, max 2, longest side ≤ 1600px)"},
                "background": {"type": "string", "description": "Background color behind a node render"}
            }}
        },
        {
            "name": "export",
            "description": "Export a node or a page to a PNG or SVG file on disk.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "page": page, "id": {"type": "string"},
                "path": {"type": "string", "description": "Output file (.png or .svg). Default: <data>/exports/"},
                "format": {"type": "string", "enum": ["png", "svg"]},
                "scale": {"type": "number", "description": "PNG pixel ratio (default 2)"}
            }}
        },
        {
            "name": "variables",
            "description": "Figma-like variables. get: list collections, modes and values. set: create/merge a collection {collection, modes?, vars:{name: value | {mode: value} | null}} (values: color, number, string, boolean, or \"$alias\"). delete: a collection, or `names` in it. rename: variable `name` -> `to`, updating every reference. Use in any prop as \"$name\" (\"$color.primary/50\" adds opacity); pick modes per frame with \"modes\": {\"Theme\": \"dark\"}.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["get", "set", "delete", "rename"]},
                "project": project,
                "collection": {"type": "string"},
                "modes": {"type": "array", "items": {"type": "string"}, "description": "Modes of the collection, first = default (e.g. [\"light\",\"dark\"])"},
                "vars": {"type": "object"},
                "names": {"type": "array", "items": {"type": "string"}},
                "name": {"type": "string"}, "to": {"type": "string"}
            }, "required": ["action"]}
        },
        {
            "name": "styles",
            "description": "Read or merge text styles: text {name: {font,size,weight,lineHeight,letterSpacing,color,transform…} | null}, used with \"textStyle\":\"name\" (a style named \"default\" applies to all text). Values may reference variables. Call with no args to read.",
            "inputSchema": {"type": "object", "properties": {"project": project, "text": {"type": "object"}}}
        },
        {
            "name": "export_tokens",
            "description": "Export variables + text styles for code: tailwind (v4 CSS @theme, default), tailwind-v3 (tailwind.config.js + tokens.css), css (CSS variables with mode selectors), json (W3C design tokens). Writes the file(s) and returns their content.",
            "inputSchema": {"type": "object", "properties": {
                "project": project,
                "format": {"type": "string", "enum": ["tailwind", "tailwind-v3", "css", "json"]},
                "path": {"type": "string", "description": "Output file or folder (default: <data>/exports/)"}
            }}
        },
        {
            "name": "components",
            "description": "list main components (variants, props, ids); create = make node `id` a main component `name` (optional `variant` {prop: value} to add it as a variant of that name, optional `props` defaults used inside as \"{prop}\" placeholders); states = missing variant combinations and interaction states (hover, pressed, focus, disabled, error…); arrange = group the Components page into Figma-like sets, one column per media section (done automatically when mains are added there); detach = turn instance `id` into regular nodes.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["list", "create", "states", "arrange", "detach"]},
                "page": page,
                "project": project, "id": {"type": "string"}, "name": {"type": "string"},
                "variant": {"type": "object"}, "props": {"type": "object"}
            }, "required": ["action"]}
        },
        {
            "name": "icons",
            "description": "Search the 2400+ built-in Lucide icon names (use with {\"icon\":\"name\"}).",
            "inputSchema": {"type": "object", "properties": {
                "query": {"type": "string", "description": "Words, e.g. \"arrow right\", \"user\", \"cart\""},
                "limit": {"type": "integer"}
            }, "required": ["query"]}
        },
        {
            "name": "fonts",
            "description": "list installed font families (optionally filtered by query) or add a Google Font family (downloads all weights), e.g. Inter, Poppins, DM Sans.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["list", "add"]},
                "family": {"type": "string"}, "query": {"type": "string"}
            }, "required": ["action"]}
        },
        {
            "name": "history",
            "description": "Undo or redo previous tool calls on a project.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["undo", "redo"]},
                "project": project, "steps": {"type": "integer"}
            }, "required": ["action"]}
        },
        {
            "name": "show",
            "description": "Suggest a project/page/node to the user: their viewer (desktop app or browser) offers a \"Claude suggests …\" shortcut that zooms on it when clicked. The view never moves by itself, so the user is not disturbed.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "page": page, "id": {"type": "string"}
            }}
        },
        {
            "name": "import_figma",
            "description": "Import Figma into a new maquette. Prefer a .fig file (`file`): Figma > main menu > File > Save local copy — it needs no API call and keeps variables with their real names. Otherwise a Figma URL (all pages, or the page/node in node-id) through the REST API: auto-layout, components (variants, props, linked instances with overrides), text styles, color/effect styles as variables, fills, strokes, effects, images and exact vector shapes. The Figma file is cached locally (Figma allows only a few API calls per month on Starter plans): pass refresh=true to download it again. Missing fonts are installed from Google Fonts. The user must have saved a Figma token once with `maquette figma-token`.",
            "inputSchema": {"type": "object", "properties": {
                "refresh": {"type": "boolean", "description": "Download the file again instead of using the local cache"},
                "detach": {"type": "boolean", "description": "Import instances as plain frames"},
                "file": {"type": "string", "description": "Import a local file instead of calling the API: a .fig file (Figma > File > Save local copy; no API quota, keeps variables with their names) or a saved Figma REST JSON"},
                "url": {"type": "string", "description": "Figma file or node URL (https://www.figma.com/design/<key>/...?node-id=1-2); not needed with `file`"},
                "name": {"type": "string", "description": "Project name (default: the Figma file name)"},
                "pages": {"type": "array", "items": {"type": "string"}, "description": "Only these page names/ids (default: all)"}
            }}
        },
        {
            "name": "audit",
            "description": "Check a maquette against its own rules: screens without component instances, repeated structures that should become components, raw colors instead of variables, texts without text style, components missing variants or interaction states. Run it after building screens.",
            "inputSchema": {"type": "object", "properties": {"project": project}}
        },
        {
            "name": "skills",
            "description": "Botgma skills for Claude Code (how to design, build design systems, import Figma and hand off with Botgma). list = the skills shipped with Botgma and their folder; install = copy them into ~/.claude/skills (or `path`) when the user asks for them. They take effect in the next Claude Code session.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["list", "install"]},
                "path": {"type": "string", "description": "Install folder (default ~/.claude/skills)"}
            }}
        },
        {
            "name": "reference",
            "description": "Full reference of node types and props (same as the server instructions).",
            "inputSchema": {"type": "object", "properties": {}}
        }
    ])
}

// ---------------------------------------------------------------------------------------------

fn s<'a>(a: &'a Map<String, Value>, k: &str) -> Option<&'a str> {
    a.get(k).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn load_project(store: &Store, a: &Map<String, Value>) -> Result<Project, String> {
    let id = match s(a, "project") {
        Some(p) => p.to_string(),
        None => store
            .active_project()
            .filter(|p| store.exists(p))
            .or_else(|| store.list().first().map(|(p, _)| p.id.clone()))
            .ok_or("no project yet: create one with projects action=create")?,
    };
    store.load(&id)
}

/// Page index: explicit param, else the active page of this project, else the first page.
fn page_idx(store: &Store, p: &Project, a: &Map<String, Value>) -> Result<usize, String> {
    if let Some(pg) = s(a, "page") {
        return p.page_index(Some(pg));
    }
    let st = store.state();
    if st.get("project").and_then(Value::as_str) == Some(p.id.as_str())
        && let Some(pg) = st.get("page").and_then(Value::as_str)
        && let Ok(i) = p.page_index(Some(pg))
    {
        return Ok(i);
    }
    Ok(0)
}

fn call(store: &Store, port: u16, name: &str, a: &Map<String, Value>) -> ToolResult {
    match name {
        "workspace" => workspace(store, port, a),
        "projects" => projects(store, port, a),
        "pages" => pages(store, a),
        "get_tree" => {
            let p = load_project(store, a)?;
            let id = s(a, "id");
            let idx = match id {
                Some(id) => p
                    .page_of(id)
                    .ok_or_else(|| format!("node '{id}' not found"))?,
                None => page_idx(store, &p, a)?,
            };
            let depth = a.get("depth").and_then(Value::as_u64).unwrap_or(50) as usize;
            let props = a.get("props").and_then(Value::as_bool).unwrap_or(true);
            let pg = &p.pages[idx];
            let head = format!("project {} · page {} \"{}\"\n", p.id, pg.id, pg.name);
            Ok(vec![Content::Text(
                head + &render::outline(store, &p, idx, id, depth, props)?,
            )])
        }
        "add" => add(store, a),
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
            store.save(&p)?;
            Ok(vec![Content::Text(format!("deleted {}", done.join(", ")))])
        }
        "move" => move_nodes(store, a),
        "duplicate" => duplicate(store, a),
        "render" => render_tool(store, a),
        "export" => export(store, a),
        "variables" => variables(store, a),
        // v1 tool name, kept for older prompts: colors -> "Tokens" collection, typography -> text styles.
        "tokens" => {
            let mut out = vec![];
            if let Some(colors) = a.get("colors") {
                let mut args = a.clone();
                args.insert("action".into(), "set".into());
                args.insert("collection".into(), "Tokens".into());
                args.insert("vars".into(), colors.clone());
                out.extend(variables(store, &args)?);
            }
            if let Some(t) = a.get("typography") {
                let mut args = a.clone();
                args.insert("text".into(), t.clone());
                out.extend(styles(store, &args)?);
            }
            if out.is_empty() {
                out.extend(variables(store, a)?);
            }
            Ok(out)
        }
        "styles" => styles(store, a),
        "export_tokens" => export_tokens(store, a),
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
            let undo = s(a, "action") != Some("redo");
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
        "show" => {
            let p = load_project(store, a)?;
            let id = s(a, "id");
            let idx = match id {
                Some(id) => p
                    .page_of(id)
                    .ok_or_else(|| format!("node '{id}' not found"))?,
                None => page_idx(store, &p, a)?,
            };
            let bounds = id.and_then(|id| render::bounds(store, &p, id));
            let page_id = p.pages[idx].id.clone();
            store.set_active(&p.id, Some(&page_id));
            store.set_state(
                "show",
                json!({"project": p.id, "page": page_id, "id": id, "bounds": bounds.map(|b| [b.0, b.1, b.2, b.3]), "t": now_ms()}),
            );
            Ok(vec![Content::Text(format!(
                "suggested {} / {}{} in the user's viewer (app, or http://localhost:{port})",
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
                pages: match a.get("pages") {
                    Some(Value::Array(p)) => p
                        .iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect(),
                    _ => vec![],
                },
                refresh: a.get("refresh").and_then(Value::as_bool).unwrap_or(false),
                detach: a.get("detach").and_then(Value::as_bool).unwrap_or(false),
                from_file: s(a, "file").map(botgma_core::store::shellexpand),
            };
            let r = botgma_core::figma::import(store, url, &opts)?;
            Ok(vec![Content::Text(format!(
                "{}\nviewer: http://localhost:{port} — use get_tree / render to inspect it",
                botgma_core::figma::report_text(&r)
            ))])
        }
        "audit" => {
            let p = load_project(store, a)?;
            Ok(vec![Content::Text(botgma_core::rules::audit(&p))])
        }
        "skills" => skills(a),
        "reference" => Ok(vec![Content::Text(REFERENCE.to_string())]),
        other => Err(format!("unknown tool '{other}'")),
    }
}

fn skills(a: &Map<String, Value>) -> ToolResult {
    let dir = crate::skills::dir().ok_or("the Botgma skills folder was not found (set BOTGMA_SKILLS)")?;
    let text = match s(a, "action").unwrap_or("list") {
        "list" => {
            let lines: Vec<String> = crate::skills::list(&dir).into_iter().map(|(n, d)| format!("- {n}: {d}")).collect();
            format!("Botgma skills in {}:\n{}", dir.display(), lines.join("\n"))
        }
        "install" => {
            let target = s(a, "path").map(botgma_core::store::shellexpand);
            let lines = crate::skills::install(&dir, target)?;
            format!("{}\nThey take effect in the next Claude Code session.", lines.join("\n"))
        }
        other => return Err(format!("unknown action '{other}'")),
    };
    Ok(vec![Content::Text(text)])
}

fn id_list(a: &Map<String, Value>) -> Result<Vec<String>, String> {
    match a.get("ids") {
        Some(Value::Array(v)) => Ok(v
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect()),
        Some(Value::String(s)) => Ok(vec![s.clone()]),
        _ => Err("'ids' is required".into()),
    }
}

fn projects(store: &Store, port: u16, a: &Map<String, Value>) -> ToolResult {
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
                out += &format!("{} \"{}\"{mark}: {}\n", p.id, p.name, pages.join(", "));
            }
            if out.is_empty() {
                out = "no projects yet".into();
            }
            Ok(vec![Content::Text(format!(
                "{out}\nviewer: http://localhost:{port}"
            ))])
        }
        "create" => {
            let name = s(a, "name")
                .or(s(a, "project"))
                .ok_or("'name' is required")?;
            let p = store.create(name)?;
            store.set_active(&p.id, Some("p1"));
            store.set_state(
                "show",
                json!({"project": p.id, "page": "p1", "t": now_ms()}),
            );
            let pages: Vec<String> = p.pages.iter().map(|pg| match pg.device {
                Some((w, h)) => format!("{} \"{}\" ({w}×{h})", pg.id, pg.name),
                None => format!("{} \"{}\"", pg.id, pg.name),
            }).collect();
            Ok(vec![Content::Text(format!(
                "created project {} (now active) with the standard pages: {}. Put main components on Components (in the Mobile / Tablet / Desktop section when specific to one media), screens in titled sections on Mobile / Tablet / Desktop; Design system and Icons are generated. Viewer: http://localhost:{port}",
                p.id,
                pages.join(", ")
            ))])
        }
        "open" => {
            let p = load_project(store, a)?;
            store.set_active(&p.id, Some(&p.pages[0].id));
            store.set_state(
                "show",
                json!({"project": p.id, "page": p.pages[0].id, "t": now_ms()}),
            );
            Ok(vec![Content::Text(format!("active project: {}", p.id))])
        }
        "duplicate" => {
            let p = load_project(store, a)?;
            let name = s(a, "name")
                .map(str::to_string)
                .unwrap_or_else(|| format!("{} copy", p.name));
            let copy = store.duplicate(&p.id, &name)?;
            store.set_active(&copy.id, Some(&copy.pages[0].id));
            Ok(vec![Content::Text(format!(
                "duplicated {} as {} ({})",
                p.id,
                copy.id,
                store.project_dir(&copy.id).display()
            ))])
        }
        "rename" => {
            let mut p = load_project(store, a)?;
            p.name = s(a, "name").ok_or("'name' is required")?.to_string();
            store.save(&p)?;
            Ok(vec![Content::Text(format!(
                "renamed {} to \"{}\"",
                p.id, p.name
            ))])
        }
        "delete" => {
            let id = s(a, "project").ok_or("'project' is required to delete")?;
            let p = store.load(id)?;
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

fn workspace(store: &Store, port: u16, a: &Map<String, Value>) -> ToolResult {
    if s(a, "action") == Some("set") {
        let path = s(a, "path").ok_or("'path' is required")?;
        store.set_workspace(&botgma_core::store::shellexpand(path))?;
        text::reload_with(&store.font_dirs());
    }
    let ws = store.workspace();
    let list = store.ids();
    Ok(vec![Content::Text(format!(
        "maquettes folder: {}\n{} maquette(s): {}\ninbox (drop .fig files to import): {}\nfonts: {}\nviewer: http://localhost:{port} (drag a .fig onto it to import)\nmachine state (history, Figma cache, token): {}",
        ws.display(),
        list.len(),
        list.iter()
            .map(|(id, _)| id.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        store.inbox_dir().display(),
        store.fonts_dir().display(),
        store.root.display()
    ))])
}

fn pages(store: &Store, a: &Map<String, Value>) -> ToolResult {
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
                            pg.kind.as_ref().map(|k| format!(" [{k}]")).unwrap_or_default(),
                            if pg.generated() { "generated from the maquette data".to_string() } else { format!("{} top-level nodes", pg.children.len()) },
                            pg.device.map(|(w, h)| format!(", screens {w}×{h}")).unwrap_or_default()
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
                let std = botgma_core::store::STANDARD_PAGES.iter().find(|(k, ..)| *k == kind);
                page.kind = Some(kind.to_string());
                page.device = std.and_then(|s| s.2);
            }
            p.pages.push(page);
            store.set_active(&p.id, Some(&id));
            format!("created page {id} \"{name}\" (now active)")
        }
        "rename" => {
            let i = p.page_index(s(a, "page"))?;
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
            if changes.is_empty() { "the maquette is already in order".into() } else { changes.join("; ") }
        }
        "ensure_standard" => {
            let mut changes = p.ensure_standard_pages();
            let moved = botgma_core::rules::consolidate_components(&mut p);
            if moved > 0 {
                let i = botgma_core::rules::components_page(&p).ok_or("no Components page")?;
                botgma_core::rules::arrange_components(store, &mut p, i);
                changes.push(format!("moved {moved} component layers from the device pages to the Components page (one section per media)"));
            }
            if changes.is_empty() { "the standard pages are in place".into() } else { changes.join("; ") }
        }
        "set_device" => {
            let i = p.page_index(s(a, "page"))?;
            let w = a.get("w").and_then(Value::as_f64).ok_or("'w' is required")? as f32;
            let h = a.get("h").and_then(Value::as_f64).unwrap_or(900.0) as f32;
            p.pages[i].device = Some((w, h));
            // Re-apply the width to the screens already on the page.
            let mut warnings = vec![];
            let page_id = p.pages[i].id.clone();
            let mut kids = std::mem::take(&mut p.pages[i].children);
            for k in kids.iter_mut() {
                if k.get("type").and_then(Value::as_str) == Some("section") {
                    if let Some(Value::Array(screens)) = k.get_mut("children") {
                        botgma_core::rules::prepare_nodes(&p, &page_id, &mut [], &mut warnings)?;
                        for sc in screens.iter_mut() {
                            if sc.get("type").and_then(Value::as_str) == Some("frame") && sc.get("component").is_none() {
                                sc["w"] = json!(w);
                            }
                        }
                    }
                } else if k.get("type").and_then(Value::as_str) == Some("frame") && k.get("component").is_none() {
                    k["w"] = json!(w);
                }
            }
            p.pages[i].children = kids;
            format!("page {} screens are now {w}×{h}", p.pages[i].name)
        }
        "set_modes" => {
            let i = p.page_index(s(a, "page"))?;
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
            let i = p.page_index(s(a, "page"))?;
            p.pages[i].background = s(a, "background").map(str::to_string);
            format!("page {} background set", p.pages[i].id)
        }
        other => return Err(format!("unknown action '{other}'")),
    };
    store.save(&p)?;
    Ok(vec![Content::Text(msg)])
}

/// Import image sources found anywhere in a node tree into the assets dir.
fn import_assets(store: &Store, project: &str, v: &mut Value, warnings: &mut Vec<String>) {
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

fn check_keys(v: &Value, warnings: &mut Vec<String>) {
    if let Some(o) = v.as_object() {
        let unknown = model::unknown_keys(o);
        if !unknown.is_empty() {
            let who = o
                .get("name")
                .and_then(Value::as_str)
                .or(o.get("id").and_then(Value::as_str))
                .unwrap_or("node");
            warnings.push(format!(
                "{who}: unknown props {} (ignored)",
                unknown.join(", ")
            ));
        }
        if let Some(Value::Array(kids)) = o.get("children") {
            for k in kids {
                check_keys(k, warnings);
            }
        }
    }
}

/// Ids of the top-level nodes containing the given nodes.
fn top_levels(p: &Project, ids: &[String]) -> Vec<String> {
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

/// Text summary (+ optional renders) after a mutation.
fn report(
    store: &Store,
    p: &Project,
    ids: &[String],
    mut warnings: Vec<String>,
    with_render: bool,
    outline_depth: usize,
) -> ToolResult {
    let mut text = String::new();
    let mut images = vec![];
    for id in ids {
        if let Some(idx) = p.page_of(id) {
            text +=
                &render::outline(store, p, idx, Some(id), outline_depth, false).unwrap_or_default();
        }
    }
    // Rendering the pages surfaces warnings (unknown icons, bad colors, missing fonts...).
    let mut pages: Vec<usize> = ids.iter().filter_map(|id| p.page_of(id)).collect();
    pages.dedup();
    for idx in pages {
        warnings.extend(render::page(store, p, idx, Mode::Web, 0.0, false).warnings);
    }
    if with_render {
        for top in top_levels(p, ids).into_iter().take(4) {
            match render::node(store, p, &top, Mode::Raster, None).and_then(|r| {
                let scale = auto_scale(r.bounds.2, r.bounds.3);
                render::png(store, &r.svg, scale)
            }) {
                Ok(png) => images.push(Content::Image(png)),
                Err(e) => warnings.push(format!("render failed for {top}: {e}")),
            }
        }
    }
    warnings.dedup();
    if !warnings.is_empty() {
        text += &format!("\nWarnings:\n- {}", warnings.join("\n- "));
    }
    let mut out = vec![Content::Text(text)];
    out.extend(images);
    Ok(out)
}

fn auto_scale(w: f32, h: f32) -> f32 {
    (1600.0 / w.max(h).max(1.0)).clamp(0.05, 2.0)
}

fn add(store: &Store, a: &Map<String, Value>) -> ToolResult {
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
    let parent = match s(a, "parent") {
        Some(par) => par.to_string(),
        None => p.pages[page_idx(store, &p, a)?].id.clone(),
    };
    botgma_core::rules::prepare_nodes(&p, &parent, &mut nodes, &mut warnings)?;
    let adds_components = botgma_core::rules::has_component(&nodes);
    let ids: Vec<String> = nodes
        .iter()
        .filter_map(|n| n.get("id").and_then(Value::as_str).map(str::to_string))
        .collect();
    {
        let list = p.children_mut(&parent)?;
        let at = a
            .get("index")
            .and_then(Value::as_u64)
            .map(|i| (i as usize).min(list.len()))
            .unwrap_or(list.len());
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
        } else if adds_components && p.pages.iter().any(|pg| pg.kind.as_deref() == Some("components")) {
            warnings.push("main components belong on the Components page, in the section of their media when they are specific to one (components are arranged there in sets with all their variants)".into());
        }
    }
    store.save(&p)?;
    if let Some(idx) = ids.first().and_then(|id| p.page_of(id)) {
        store.set_active(&p.id, Some(&p.pages[idx].id));
    }
    report(
        store,
        &p,
        &ids,
        warnings,
        a.get("render").and_then(Value::as_bool).unwrap_or(false),
        50,
    )
}

/// Device size if the node is a screen of a device page (top-level or in a scenario section).
fn screen_device(p: &Project, id: &str) -> Option<(f32, f32)> {
    let page = &p.pages[p.page_of(id)?];
    let size = page.device?;
    let parent = p.parent_of(id)?;
    if parent == page.id {
        return Some(size);
    }
    let parent_node = p.find(&parent)?;
    (parent_node.get("type").and_then(Value::as_str) == Some("section") && p.parent_of(&parent)? == page.id).then_some(size)
}

fn update(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    let updates = match a.get("updates") {
        Some(Value::Array(u)) => u.clone(),
        Some(Value::Object(o)) => vec![Value::Object(o.clone())],
        _ => return Err("'updates' must be an array of {id, ...props}".into()),
    };
    let mut warnings = vec![];
    let mut ids = vec![];
    for mut u in updates {
        let id = u
            .get("id")
            .and_then(Value::as_str)
            .ok_or("each update needs an 'id'")?
            .to_string();
        import_assets(store, &p.id, &mut u, &mut warnings);
        let mut patch = u.as_object().cloned().unwrap_or_default();
        patch.remove("id");
        if let Some(mut kids) = patch.remove("children") {
            if let Value::Array(list) = &mut kids {
                for k in list.iter_mut() {
                    check_keys(k, &mut warnings);
                    p.assign_ids(k, false);
                }
            }
            let node = p
                .find_mut(&id)
                .ok_or_else(|| format!("node '{id}' not found"))?;
            node.as_object_mut()
                .unwrap()
                .insert("children".into(), kids);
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
        if obj.contains_key("w") {
            if let Some((w, _)) = device {
                if obj.get("w").and_then(Value::as_f64).map(|x| (x as f32 - w).abs() > 0.5).unwrap_or(true)
                    && model::node_type(obj) == "frame"
                    && !obj.contains_key("component")
                {
                    warnings.push(format!("{id}: screens of this page are {w} wide; width kept"));
                    obj.insert("w".into(), json!(w));
                }
            }
        }
        let unknown = model::unknown_keys(obj);
        if !unknown.is_empty() {
            warnings.push(format!(
                "{id}: unknown props {} (ignored)",
                unknown.join(", ")
            ));
        }
        ids.push(id);
    }
    store.save(&p)?;
    report(
        store,
        &p,
        &ids,
        warnings,
        a.get("render").and_then(Value::as_bool).unwrap_or(false),
        1,
    )
}

fn move_nodes(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    let ids = id_list(a)?;
    let mut msgs = vec![];
    let mut index = a.get("index").and_then(Value::as_u64).map(|i| i as usize);
    for id in &ids {
        let (node, old_parent, old_idx) = p
            .remove(id)
            .ok_or_else(|| format!("node '{id}' not found"))?;
        let parent = s(a, "parent")
            .map(str::to_string)
            .unwrap_or(old_parent.clone());
        if botgma_core::store::find_in(std::slice::from_ref(&node), &parent).is_some() {
            return Err(format!("cannot move '{id}' inside itself"));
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
    store.save(&p)?;
    Ok(vec![Content::Text(format!("moved {}", msgs.join(", ")))])
}

fn duplicate(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    let ids = id_list(a)?;
    let mut new_ids = vec![];
    for id in &ids {
        let mut copy = p
            .find(id)
            .cloned()
            .ok_or_else(|| format!("node '{id}' not found"))?;
        let parent = p.parent_of(id).unwrap();
        let top_level = p.pages.iter().any(|pg| pg.id == parent);
        // Top-level copies go to the right of everything on the page, so they never overlap.
        let dx = a
            .get("dx")
            .and_then(Value::as_f64)
            .map(|v| v as f32)
            .unwrap_or_else(|| {
                if top_level && s(a, "parent").is_none() {
                    let idx = p.page_of(id).unwrap_or(0);
                    let page_right = render::page(store, &p, idx, Mode::Web, 0.0, false).bounds;
                    let right_edge = page_right.0 + page_right.2;
                    render::bounds(store, &p, id)
                        .map(|b| right_edge + 80.0 - b.0)
                        .unwrap_or(40.0)
                } else {
                    0.0
                }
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
        let new_id = copy["id"].as_str().unwrap().to_string();
        let target = s(a, "parent").map(str::to_string).unwrap_or(parent.clone());
        let list = p.children_mut(&target)?;
        let pos = list
            .iter()
            .position(|v| v.get("id").and_then(Value::as_str) == Some(id))
            .map(|i| i + 1)
            .unwrap_or(list.len());
        list.insert(pos, copy);
        new_ids.push(new_id);
    }
    store.save(&p)?;
    report(store, &p, &new_ids, vec![], false, 1)
}

fn render_tool(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let p = load_project(store, a)?;
    let r = match s(a, "id") {
        Some(id) => render::node(store, &p, id, Mode::Raster, s(a, "background"))?,
        None => {
            let idx = page_idx(store, &p, a)?;
            render::page(store, &p, idx, Mode::Raster, 40.0, true)
        }
    };
    let scale = a
        .get("scale")
        .and_then(Value::as_f64)
        .map(|v| v as f32)
        .unwrap_or_else(|| auto_scale(r.bounds.2, r.bounds.3));
    let png = render::png(store, &r.svg, scale)?;
    let mut text = format!(
        "{}×{} at {}x",
        r.bounds.2.round(),
        r.bounds.3.round(),
        (scale * 100.0).round() / 100.0
    );
    if !r.warnings.is_empty() {
        text += &format!("\nWarnings:\n- {}", r.warnings.join("\n- "));
    }
    Ok(vec![Content::Image(png), Content::Text(text)])
}

fn export(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let p = load_project(store, a)?;
    let id = s(a, "id");
    let format = s(a, "format")
        .map(str::to_string)
        .or_else(|| {
            s(a, "path")
                .and_then(|p| p.rsplit('.').next())
                .map(str::to_ascii_lowercase)
        })
        .unwrap_or_else(|| "png".into());
    let r = match id {
        Some(id) => render::node(store, &p, id, Mode::Raster, None)?,
        None => {
            let idx = page_idx(store, &p, a)?;
            let pg = &p.pages[idx];
            render::page(store, &p, idx, Mode::Raster, 0.0, pg.background.is_some())
        }
    };
    let path = match s(a, "path") {
        Some(path) => botgma_core::store::shellexpand(path),
        None => store.exports_dir(&p.id).join(format!(
            "{}.{format}",
            id.unwrap_or("page").replace('/', "_")
        )),
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    match format.as_str() {
        "svg" => {
            // Standalone SVG: embed images as data URIs.
            let svg = embed_images(&r.svg);
            std::fs::write(&path, svg).map_err(|e| e.to_string())?;
        }
        _ => {
            let scale = a.get("scale").and_then(Value::as_f64).unwrap_or(2.0) as f32;
            std::fs::write(&path, render::png(store, &r.svg, scale)?).map_err(|e| e.to_string())?;
        }
    }
    Ok(vec![Content::Text(format!("exported {}", path.display()))])
}

fn embed_images(svg: &str) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(i) = rest.find("href=\"/") {
        out.push_str(&rest[..i + 6]);
        let after = &rest[i + 6..];
        let end = after.find('"').unwrap_or(after.len());
        let path = &after[..end];
        match std::fs::read(path) {
            Ok(bytes) => {
                let mime = match path.rsplit('.').next() {
                    Some("png") => "image/png",
                    Some("jpg") => "image/jpeg",
                    Some("gif") => "image/gif",
                    Some("webp") => "image/webp",
                    Some("svg") => "image/svg+xml",
                    _ => "application/octet-stream",
                };
                out.push_str(&format!(
                    "data:{mime};base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(bytes)
                ));
            }
            Err(_) => out.push_str(path),
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

fn variables_summary(p: &Project) -> String {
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
            let shown = if values.windows(2).all(|w| w[0] == w[1]) {
                values[0].clone()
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
fn rename_refs(v: &mut Value, old: &str, new: &str) -> usize {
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

fn variables(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    match s(a, "action").unwrap_or("get") {
        "get" => Ok(vec![Content::Text(variables_summary(&p))]),
        "set" => {
            let name = s(a, "collection").unwrap_or("Tokens").to_string();
            let modes: Option<Vec<String>> = a.get("modes").and_then(Value::as_array).map(|m| {
                m.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            });
            if p.collection_mut(&name).is_none() {
                p.variables.push(botgma_core::store::Collection {
                    name: name.clone(),
                    modes: modes.clone().unwrap_or_else(|| vec!["default".into()]),
                    vars: Default::default(),
                });
            }
            let c = p.collection_mut(&name).unwrap();
            if let Some(m) = modes.filter(|m| !m.is_empty()) {
                c.modes = m;
            }
            let mut warnings = vec![];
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
            store.save(&p)?;
            let mut text = variables_summary(&p);
            if !warnings.is_empty() {
                text += &format!("\nWarnings:\n- {}", warnings.join("\n- "));
            }
            Ok(vec![Content::Text(text)])
        }
        "delete" => {
            let name = s(a, "collection")
                .ok_or("'collection' is required")?
                .to_string();
            match a.get("names").and_then(Value::as_array) {
                Some(names) => {
                    let c = p
                        .collection_mut(&name)
                        .ok_or_else(|| format!("collection '{name}' not found"))?;
                    for n in names.iter().filter_map(Value::as_str) {
                        c.vars.remove(n);
                    }
                }
                None => {
                    let before = p.variables.len();
                    p.variables.retain(|c| !c.name.eq_ignore_ascii_case(&name));
                    if p.variables.len() == before {
                        return Err(format!("collection '{name}' not found"));
                    }
                }
            }
            store.save(&p)?;
            Ok(vec![Content::Text(variables_summary(&p))])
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
            store.save(&p)?;
            Ok(vec![Content::Text(format!(
                "renamed ${old} to ${new} ({n} references updated)"
            ))])
        }
        other => Err(format!("unknown action '{other}'")),
    }
}

fn styles(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    if let Some(Value::Object(text)) = a.get("text") {
        for (k, v) in text {
            if v.is_null() {
                p.styles.text.remove(k);
            } else if v.is_object() {
                p.styles.text.insert(k.clone(), v.clone());
            } else {
                return Err(format!("text style '{k}' must be an object"));
            }
        }
        store.save(&p)?;
    }
    Ok(vec![Content::Text(
        serde_json::to_string_pretty(&p.styles).unwrap_or_default(),
    )])
}

fn export_tokens(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let p = load_project(store, a)?;
    let format = s(a, "format").unwrap_or("tailwind");
    let files: Vec<(&str, String)> = match format {
        "tailwind" | "tailwind-v4" | "tw" => {
            vec![("theme.css", botgma_core::tokens_export::tailwind_v4(&p))]
        }
        "tailwind-v3" | "tw3" => vec![
            ("tailwind.config.js", botgma_core::tokens_export::tailwind_v3(&p)),
            ("tokens.css", botgma_core::tokens_export::css(&p)),
        ],
        "css" => vec![("tokens.css", botgma_core::tokens_export::css(&p))],
        "json" | "dtcg" => vec![("tokens.json", botgma_core::tokens_export::dtcg_json(&p))],
        other => {
            return Err(format!(
                "unknown format '{other}' (tailwind, tailwind-v3, css, json)"
            ));
        }
    };
    let target = s(a, "path").map(botgma_core::store::shellexpand);
    let mut text = String::new();
    for (name, content) in &files {
        let path = match &target {
            Some(t) if files.len() == 1 && t.extension().is_some() => t.clone(),
            Some(t) => t.join(name),
            None => store.exports_dir(&p.id).join(name),
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, content).map_err(|e| e.to_string())?;
        let shown: String = content.chars().take(6000).collect();
        text += &format!(
            "── {} ──\n{shown}{}\n",
            path.display(),
            if content.chars().count() > 6000 {
                "\n… (truncated)"
            } else {
                ""
            }
        );
    }
    Ok(vec![Content::Text(text)])
}

fn components(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    match s(a, "action").unwrap_or("list") {
        "list" => {
            let mut out = String::new();
            let lib = p.components();
            let ids: Vec<String> = lib
                .iter()
                .filter(|(k, m)| m[0].get("component").and_then(Value::as_str) == Some(k.as_str()))
                .flat_map(|(_, m)| {
                    m.iter()
                        .filter_map(|v| v.get("id").and_then(Value::as_str).map(str::to_string))
                })
                .collect();
            let sizes = render::sizes(store, &p, &ids);
            for (key, mains) in lib {
                let name = mains[0]
                    .get("component")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if key != name {
                    continue;
                }
                out += &format!("{name}\n");
                for m in &mains {
                    let id = m.get("id").and_then(Value::as_str).unwrap_or("?");
                    let size = sizes
                        .get(id)
                        .map(|b| format!(" {}×{}", b.0.round(), b.1.round()))
                        .unwrap_or_default();
                    let variant = m
                        .get("variant")
                        .map(|v| format!(" variant {v}"))
                        .unwrap_or_default();
                    let props = m
                        .get("props")
                        .map(|v| format!(" props {v}"))
                        .unwrap_or_default();
                    out += &format!("  id {id}{size}{variant}{props}\n");
                }
            }
            Ok(vec![Content::Text(if out.is_empty() {
                "no components".into()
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
            for k in ["variant", "props"] {
                if let Some(v) = a.get(k).filter(|v| v.is_object()) {
                    o.insert(k.into(), v.clone());
                }
            }
            store.save(&p)?;
            Ok(vec![Content::Text(format!(
                "{id} is now component \"{name}\"; place instances with {{\"of\":\"{name}\"}}"
            ))])
        }
        "arrange" => {
            let idx = match s(a, "page") {
                Some(pg) => p.page_index(Some(pg))?,
                None => botgma_core::rules::components_page(&p).ok_or("no Components page (pages action=ensure_standard)")?,
            };
            let n = botgma_core::rules::arrange_components(store, &mut p, idx);
            store.save(&p)?;
            Ok(vec![Content::Text(format!("arranged {n} component set(s) on page {}", p.pages[idx].name))])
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
                botgma_core::components::expand(&raw, id, &ctx.components, &mut |w| warnings.push(w))
                    .ok_or("component not found")?;
            if let Some(Value::Array(kids)) = expanded.get_mut("children") {
                for k in kids.iter_mut() {
                    p.assign_ids(k, false);
                }
            }
            *p.find_mut(id).unwrap() = expanded;
            store.save(&p)?;
            report(store, &p, &[id.to_string()], warnings, false, 50)
        }
        other => Err(format!("unknown action '{other}'")),
    }
}

fn fonts(store: &Store, a: &Map<String, Value>) -> ToolResult {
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
