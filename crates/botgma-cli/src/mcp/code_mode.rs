//! Code Mode (`botgma mcp`, the default): instead of one MCP tool per operation, two tools run
//! the agent's JavaScript. `search` explores the tool catalog and the reference, `execute`
//! chains tool calls in one round trip and returns only what the agent needs, so the tool list
//! stays small whatever the number of operations (https://blog.cloudflare.com/code-mode-mcp/).
//!
//! The code runs in QuickJS without its std/os modules: no file system, network, environment
//! or timers, only `api` and `reference` (search) or `botgma` (execute), plus a `console` whose
//! output is returned. Each call gets a fresh runtime with memory, time and output limits.

use super::{Content, REFERENCE, ToolResult, run_tool, schema};
use botgma_core::store::Store;
use rquickjs::context::{EvalOptions, intrinsic};
use rquickjs::function::{Opt, Rest};
use rquickjs::{Context, Ctx, Exception, Function, Object, Runtime, Value as Js};
use serde_json::{Map, Value, json};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// JavaScript time allowed per call. Time spent inside Botgma's tools (renders…) is not
/// counted: the limit only stops runaway loops. Shorter in tests, which hit it on purpose.
const TIME_LIMIT: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 10 });
const MEMORY_LIMIT: usize = 64 << 20;
/// Text returned to the agent (result + console), in bytes: about 25k tokens.
const MAX_OUTPUT: usize = 100_000;
/// Operations one `execute` may call: tool time is not in TIME_LIMIT, so a loop of calls needs
/// its own bound.
const MAX_CALLS: usize = 200;
/// Images attached to one result (each is a whole PNG).
const MAX_IMAGES: usize = 8;

pub(super) const INSTRUCTIONS: &str = r#"The user watches the Botgma desktop app: Figma-like mockups (maquettes) made of JSON nodes, with variables, text styles, components, auto-layout and device pages.

Code mode: two tools take `code`, a JavaScript async arrow function run in a sandbox (fresh for each call; console.log output is returned).
1. `search` reads the API. `reference` is the props guide, one `## ` section per topic (node, layout, variables, text, style, media, components, brief, code, export, figma); `api` lists the operations {name, description, inputSchema}.
   async () => reference.split("\n## ").slice(0, 3).join("\n## ")
   async () => api.filter(t => /variable|style/.test(t.name)).map(t => ({name: t.name, params: t.inputSchema.properties}))
2. `execute` calls them: `await botgma.<name>({...args})` returns the tool's text and throws on error; images (render, render:true) are attached to the result. Chain the calls and return only what you need.
   async () => { await botgma.projects({action: "create", name: "Demo"}); return await botgma.add({page: "Mobile", nodes: [{name: "Home", w: 390, h: 844, layout: "column", children: [{text: "Hello"}]}], render: true}); }
   Many layers: get_tree({id, format: "json"}) gives the authored nodes (`type` only if given); filter them, one update, return a count.
Before changing a maquette the user is looking at, read project.md (botgma.brief({action: "files"})), botgma.selection() and botgma.annotations()."#;

pub(super) fn tools() -> Value {
    let code = |what: &str| json!({"type": "object", "properties": {"code": {"type": "string", "description": what}}, "required": ["code"]});
    json!([
        {
            "name": "search",
            "description": "Explore the Botgma API with JavaScript. The function gets `api` (every operation: {name, description, inputSchema}) and `reference` (the design guide and node props, markdown) and returns what you need, as JSON.",
            "inputSchema": code("Async arrow function, e.g. async () => api.filter(t => t.description.includes(\"component\")).map(t => t.name)")
        },
        {
            "name": "execute",
            "description": format!(
                "Run JavaScript against the Botgma API in one round trip. `await botgma.<name>(args)` calls an operation found with `search` and returns its text result (a string); a failure throws. Images (render, render:true) are attached to the result and read \"[image N]\" in the text. Return only what you need; console.log output is returned too. Sandbox: the JavaScript has no files, network or environment of its own (the operations do what they always do); {} s of JavaScript (tool time not counted), {} MB, {} kB of output, {MAX_CALLS} operation calls, {MAX_IMAGES} images.",
                TIME_LIMIT.as_secs(),
                MEMORY_LIMIT >> 20,
                MAX_OUTPUT / 1000
            ),
            "inputSchema": code("Async arrow function, e.g. async () => { const out = await botgma.add({page: \"Mobile\", nodes: [{name: \"Home\", w: 390, h: 844}]}); return out; }")
        }
    ])
}

/// `search`: runs the code against the tool catalog and the reference.
pub(super) fn search(a: &Map<String, Value>) -> ToolResult {
    let code = code_arg(a)?;
    let api = schema::tools().to_string();
    let text = run(code, |ctx, _| {
        let api = ctx.json_parse(api)?;
        let reference = rquickjs::String::from_str(ctx.clone(), REFERENCE)?.into_value();
        ctx.globals().set("api", api.clone())?;
        ctx.globals().set("reference", reference.clone())?;
        Ok(vec![api, reference])
    })?;
    Ok(vec![Content::Text(text)])
}

/// `execute`: runs the code with `botgma`, one method per tool. Images produced by the tools
/// cannot go through JavaScript: they are kept aside and appended after the text.
pub(super) fn execute(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let code = code_arg(a)?;
    let images = Rc::new(RefCell::new(Vec::new()));
    let calls = Rc::new(Cell::new(0));
    let text = run(code, |ctx, clock| {
        let botgma = Object::new(ctx.clone())?;
        for tool in schema::tools().as_array().into_iter().flatten() {
            let Some(name) = tool["name"].as_str() else {
                continue;
            };
            botgma.set(name, tool_function(ctx, store, name, clock, &images, &calls)?)?;
        }
        ctx.globals().set("botgma", botgma.clone())?;
        Ok(vec![botgma.into_value()])
    })?;
    let mut out = vec![Content::Text(text)];
    out.extend(images.take().into_iter().map(Content::Image));
    Ok(out)
}

fn code_arg(a: &Map<String, Value>) -> Result<&str, String> {
    super::s(a, "code")
        .ok_or_else(|| "`code` is required: an async arrow function, e.g. async () => { … }".into())
}

/// `botgma.<name>(args)`: calls the tool like `tools/call` does and returns its text.
fn tool_function<'js>(
    ctx: &Ctx<'js>,
    store: &Store,
    name: &str,
    clock: &Clock,
    images: &Rc<RefCell<Vec<Vec<u8>>>>,
    calls: &Rc<Cell<usize>>,
) -> rquickjs::Result<Function<'js>> {
    let (store, name, clock, images, calls) = (
        store.clone(),
        name.to_string(),
        clock.clone(),
        images.clone(),
        calls.clone(),
    );
    Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Opt<Js<'js>>| {
        calls.set(calls.get() + 1);
        if calls.get() > MAX_CALLS {
            return Err(Exception::throw_message(
                &ctx,
                &format!("more than {MAX_CALLS} operation calls in one execute: split the work into several"),
            ));
        }
        let args = match args.0.filter(|v| !v.is_undefined() && !v.is_null()) {
            None => Map::new(),
            Some(v) => {
                let json = ctx.json_stringify(v)?.map(|s| s.to_string()).transpose()?;
                match json.and_then(|j| serde_json::from_str::<Value>(&j).ok()) {
                    Some(Value::Object(m)) => m,
                    _ => {
                        return Err(Exception::throw_type(
                            &ctx,
                            &format!(
                                "botgma.{name} takes one object argument, e.g. botgma.{name}({{project: \"demo\"}})"
                            ),
                        ));
                    }
                }
            }
        };
        let started = Instant::now();
        let res = run_tool(&store, &name, &args);
        clock.pause(started.elapsed());
        let contents = res.map_err(|e| Exception::throw_message(&ctx, &e))?;
        let mut images = images.borrow_mut();
        let parts: Vec<String> = contents
            .into_iter()
            .map(|c| match c {
                Content::Text(t) => t,
                Content::Image(_) if images.len() >= MAX_IMAGES => {
                    format!("[image not attached: {MAX_IMAGES} at most per execute]")
                }
                Content::Image(png) => {
                    images.push(png);
                    format!("[image {}]", images.len())
                }
            })
            .collect();
        Ok::<_, rquickjs::Error>(parts.join("\n"))
    })
}

/// Deadline of the JavaScript, pushed back by the time spent in tools.
#[derive(Clone)]
struct Clock(Rc<Cell<Instant>>);

impl Clock {
    fn start(&self) {
        self.0.set(Instant::now() + TIME_LIMIT);
    }

    fn pause(&self, spent: Duration) {
        self.0.set(self.0.get() + spent);
    }
}

/// Evaluates `code` (an async arrow function), calls it with the values `setup` returns and
/// waits for its promise. Returns the console output and the result as text.
fn run<F>(code: &str, setup: F) -> Result<String, String>
where
    F: for<'js> FnOnce(&Ctx<'js>, &Clock) -> rquickjs::Result<Vec<Js<'js>>>,
{
    let rt = Runtime::new().map_err(|e| format!("cannot start JavaScript: {e}"))?;
    rt.set_memory_limit(MEMORY_LIMIT);
    let clock = Clock(Rc::new(Cell::new(Instant::now() + TIME_LIMIT)));
    let timed_out = Rc::new(Cell::new(false));
    {
        let (deadline, timed_out) = (clock.0.clone(), timed_out.clone());
        rt.set_interrupt_handler(Some(Box::new(move || {
            let late = Instant::now() > deadline.get();
            if late {
                timed_out.set(true);
            }
            late
        })));
    }
    // Only the language: no std/os modules, Proxy, typed arrays or timers. Eval is needed to
    // compile the code itself.
    let ctx = Context::builder()
        .with::<intrinsic::Eval>()
        .with::<intrinsic::Json>()
        .with::<intrinsic::Promise>()
        .with::<intrinsic::RegExp>()
        .with::<intrinsic::RegExpCompiler>()
        .with::<intrinsic::MapSet>()
        .with::<intrinsic::Date>()
        .build(&rt)
        .map_err(|e| format!("cannot start JavaScript: {e}"))?;

    let console = Rc::new(RefCell::new(String::new()));
    let result = ctx.with(|ctx| {
        let outcome = (|| {
            install_console(&ctx, &console)?;
            let args = setup(&ctx, &clock)?;
            clock.start();
            // Same line numbers as the agent's code; a trailing `;` would end the expression.
            let source = format!("({}\n)", code.trim_end().trim_end_matches(';'));
            let mut opts = EvalOptions::default();
            opts.strict = true;
            opts.backtrace_barrier = true;
            opts.filename = Some("code.js".into());
            let f: Js = ctx.eval_with_options(source, opts)?;
            let Some(f) = f.into_function() else {
                return Ok(Err(NOT_A_FUNCTION.to_string()));
            };
            let mut value: Js = f.call((Rest(args),))?;
            if let Some(promise) = value.as_promise().cloned() {
                value = match promise.finish::<Js>() {
                    Err(rquickjs::Error::WouldBlock) => {
                        return Ok(Err(
                            "the returned promise never settled (nothing left to run)".into(),
                        ));
                    }
                    r => r?,
                };
            }
            Ok(Ok(describe(&ctx, &value, true)))
        })();
        match outcome {
            Ok(r) => r,
            Err(rquickjs::Error::Exception) => Err(thrown(&ctx, ctx.catch())),
            Err(e) => Err(e.to_string()),
        }
    });
    let result = result.map_err(|e| {
        if timed_out.get() {
            format!(
                "time limit: the code ran for more than {} s of JavaScript",
                TIME_LIMIT.as_secs()
            )
        } else if e.contains("out of memory") {
            format!("{e} (limit {} MB)", MEMORY_LIMIT >> 20)
        } else {
            e
        }
    });
    let console = console.take();
    let text = match (&result, console.is_empty()) {
        (Ok(r), true) => r.clone(),
        (Ok(r), false) => format!("console:\n{console}\nreturned:\n{r}"),
        (Err(e), true) => e.clone(),
        (Err(e), false) => format!("{e}\n\nconsole:\n{console}"),
    };
    let text = truncate(text);
    if result.is_ok() { Ok(text) } else { Err(text) }
}

const NOT_A_FUNCTION: &str = "`code` must be one async arrow function, e.g. async () => { const r = await botgma.get_tree({}); return r; }";

/// `console.log` (and info, warn, error, debug): one line per call, kept within MAX_OUTPUT.
fn install_console<'js>(ctx: &Ctx<'js>, out: &Rc<RefCell<String>>) -> rquickjs::Result<()> {
    let console = Object::new(ctx.clone())?;
    for level in ["log", "info", "warn", "error", "debug"] {
        let out = out.clone();
        let f = Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Rest<Js<'js>>| {
            let line: Vec<String> = args.0.iter().map(|v| describe(&ctx, v, false)).collect();
            let mut out = out.borrow_mut();
            if out.len() <= MAX_OUTPUT {
                out.push_str(&line.join(" "));
                out.push('\n');
            }
        })?;
        console.set(level, f)?;
    }
    ctx.globals().set("console", console)
}

/// A value as the agent reads it: strings as they are, errors as "Name: message", the rest as
/// JSON. `undefined` is "(no return value)" for a result.
fn describe<'js>(ctx: &Ctx<'js>, v: &Js<'js>, result: bool) -> String {
    if let Some(s) = v.as_string() {
        return s.to_string().unwrap_or_default();
    }
    if v.is_undefined() {
        return if result {
            "(no return value)".into()
        } else {
            "undefined".into()
        };
    }
    if let Some(e) = v.as_exception() {
        return error_line(e);
    }
    match ctx.json_stringify(v.clone()) {
        Ok(Some(s)) => s.to_string().unwrap_or_default(),
        failed => {
            // A circular or BigInt value throws: clear it so the code goes on.
            if failed.is_err() {
                let _ = ctx.catch();
            }
            v.get::<rquickjs::Coerced<String>>()
                .map(|c| c.0)
                .unwrap_or_else(|_| format!("[{}]", v.type_name()))
        }
    }
}

fn error_line(e: &Exception) -> String {
    let name: String = e.get("name").unwrap_or_else(|_| "Error".into());
    format!("{name}: {}", e.message().unwrap_or_default())
}

/// An uncaught exception with where it happened in the agent's code ("at code.js:3:9").
fn thrown<'js>(ctx: &Ctx<'js>, v: Js<'js>) -> String {
    let Some(e) = v.as_exception() else {
        return format!("Uncaught {}", describe(ctx, &v, false));
    };
    // MCP already prefixes errors with "Error: ".
    let line = error_line(e);
    let mut msg = line.strip_prefix("Error: ").unwrap_or(&line).to_string();
    let stack = e.stack().unwrap_or_default();
    let at: Vec<&str> = stack
        .lines()
        .map(str::trim)
        .filter(|l| l.contains("code.js"))
        .collect();
    if !at.is_empty() {
        msg = format!("{msg}\n{}", at.join("\n"));
    }
    if msg.starts_with("SyntaxError") {
        msg = format!("{msg}\n{NOT_A_FUNCTION}");
    }
    msg
}

fn truncate(mut text: String) -> String {
    if text.len() <= MAX_OUTPUT {
        return text;
    }
    let total = text.len();
    let mut cut = MAX_OUTPUT;
    while !text.is_char_boundary(cut) {
        cut -= 1;
    }
    text.truncate(cut);
    text + &format!("\n… truncated ({total} bytes): return less data")
}

#[cfg(test)]
mod tests {
    use super::super::handle;
    use botgma_core::store::Store;
    use serde_json::{Value, json};

    fn store(name: &str) -> (std::path::PathBuf, Store) {
        let dir = std::env::temp_dir().join(format!("botgma-code-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        botgma_core::text::init(&store.font_dirs());
        (dir, store)
    }

    /// Calls a code mode tool; returns its result (content, isError).
    fn call(store: &Store, tool: &str, code: &str) -> (Vec<Value>, bool) {
        let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": {"code": code}}});
        let res = handle(store, &msg, true).unwrap();
        (
            res["result"]["content"].as_array().unwrap().clone(),
            res["result"]["isError"] == true,
        )
    }

    fn text(store: &Store, tool: &str, code: &str) -> (String, bool) {
        let (content, failed) = call(store, tool, code);
        (content[0]["text"].as_str().unwrap().to_string(), failed)
    }

    #[test]
    fn lists_two_tools_and_short_instructions() {
        let (dir, store) = store("list");
        let init = handle(
            &store,
            &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
            true,
        )
        .unwrap();
        let instructions = init["result"]["instructions"].as_str().unwrap();
        assert!(instructions.len() < 2_000, "{} bytes", instructions.len());
        let list = handle(
            &store,
            &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            true,
        )
        .unwrap();
        let names: Vec<&str> = list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["search", "execute"]);
        assert!(
            text(&store, "add", "async () => 1")
                .0
                .contains("unknown tool 'add'")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn search_filters_the_catalog() {
        let (dir, store) = store("search");
        let (out, failed) = text(
            &store,
            "search",
            "async () => api.filter(t => t.name.startsWith(\"get\")).map(t => t.name)",
        );
        assert!(!failed, "{out}");
        assert_eq!(out, r#"["get_tree"]"#);
        // The reference is there, also as an argument.
        let (out, _) = text(
            &store,
            "search",
            "async (api, reference) => reference.split(\"\\n## \").length > 5",
        );
        assert_eq!(out, "true");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn many_layers_patched_from_json_in_one_call() {
        let (dir, store) = store("json");
        let code = r##"async () => {
            await botgma.projects({action: "create", name: "Demo"});
            await botgma.add({page: "Mobile", nodes: [{type: "frame", name: "Home", w: 390, h: 844, layout: "column", children: [{text: "A"}, {text: "B"}, {type: "frame", name: "Row", children: [{text: "C"}]}]}]});
            const home = JSON.parse(await botgma.get_tree({page: "Mobile", format: "json"}))[0];
            const walk = (n, f) => { f(n); (n.children || []).forEach(c => walk(c, f)); };
            const ups = [];
            walk(home, n => { if ("text" in n) ups.push({id: n.id, color: "#ff0000"}); });
            const answer = await botgma.update({updates: ups});
            return {patched: ups.length, answer: answer.length};
        }"##;
        let (out, failed) = text(&store, "execute", code);
        assert!(!failed && out.starts_with("{\"patched\":3,"), "{out}");
        let p = store.load("demo").unwrap();
        let home = &p.page(Some("Mobile")).unwrap().children[0];
        assert_eq!((home["children"][0]["color"].as_str(), home["children"][2]["children"][0]["color"].as_str()), (Some("#ff0000"), Some("#ff0000")));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn execute_chains_tools_and_returns_what_is_asked() {
        let (dir, store) = store("execute");
        let code = r#"async () => {
            await botgma.projects({action: "create", name: "Demo"});
            await botgma.add({page: "Mobile", nodes: [{type: "frame", name: "Home", w: 390, h: 844, layout: "column", children: [{text: "Hello"}]}]});
            const tree = await botgma.get_tree({page: "Mobile", props: false});
            console.log("lines:", tree.split("\n").length, {ok: true});
            return {home: tree.includes("Home"), hello: tree.includes("Hello")};
        }"#;
        let (out, failed) = text(&store, "execute", code);
        assert!(!failed, "{out}");
        assert_eq!(
            out,
            "console:\nlines: 4 {\"ok\":true}\n\nreturned:\n{\"home\":true,\"hello\":true}"
        );
        assert!(
            store
                .load("demo")
                .unwrap()
                .page(Some("Mobile"))
                .unwrap()
                .children[0]["name"]
                == "Home"
        );
        // The app shows the tool the code called last.
        assert_eq!(store.state()["agent"]["tool"], "get_tree");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn images_are_attached_after_the_text() {
        let (dir, store) = store("images");
        let code = r##"async () => {
            await botgma.projects({action: "create", name: "Pics"});
            const out = await botgma.add({page: "Mobile", nodes: [{name: "Card", w: 120, h: 80, fill: "#3366ff"}], render: true});
            return out.includes("[image 1]") ? await botgma.render({}) : "no placeholder: " + out;
        }"##;
        let (content, failed) = call(&store, "execute", code);
        assert!(!failed, "{content:?}");
        assert!(
            content[0]["text"].as_str().unwrap().contains("[image 2]"),
            "{content:?}"
        );
        assert_eq!(content.len(), 3);
        assert!(
            content[1..]
                .iter()
                .all(|c| c["type"] == "image" && c["mimeType"] == "image/png")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn errors_say_what_and_where() {
        let (dir, store) = store("errors");
        let (out, failed) = text(&store, "execute", "async () => {\n  const x = ;\n}");
        assert!(
            failed && out.starts_with("Error: SyntaxError") && out.contains("code.js:2"),
            "{out}"
        );
        let (out, failed) = text(
            &store,
            "execute",
            "async () => {\n  console.log(\"before\");\n  throw new Error(\"boom\");\n}",
        );
        assert!(
            failed
                && out.starts_with("Error: boom\n")
                && out.contains("code.js:3")
                && out.contains("before"),
            "{out}"
        );
        let (out, failed) = text(&store, "execute", "42");
        assert!(
            failed && out.contains("must be one async arrow function"),
            "{out}"
        );
        // A tool error is a JavaScript error the code can catch.
        let (out, failed) = text(
            &store,
            "execute",
            "async () => { try { await botgma.get_tree({project: \"nope\"}); } catch (e) { return \"caught: \" + e.message; } }",
        );
        assert!(!failed && out.starts_with("caught: "), "{out}");
        let (out, failed) = text(&store, "execute", "async () => botgma.get_tree(\"Home\")");
        assert!(failed && out.contains("takes one object argument"), "{out}");
        let (out, failed) = text(&store, "execute", "async () => new Promise(() => {})");
        assert!(failed && out.contains("never settled"), "{out}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_sandbox_is_closed_and_limited() {
        let (dir, store) = store("limits");
        let (out, failed) = text(
            &store,
            "execute",
            "async () => { const a = {}; a.self = a; console.log(a, 2n); return 1; }",
        );
        assert!(!failed && out.ends_with("returned:\n1"), "{out}");
        let (out, _) = text(
            &store,
            "execute",
            "async () => [typeof require, typeof process, typeof std, typeof os, typeof fetch, typeof setTimeout, typeof api]",
        );
        assert_eq!(
            out,
            r#"["undefined","undefined","undefined","undefined","undefined","undefined","undefined"]"#
        );
        let (out, failed) = text(&store, "execute", "async () => { while (true) {} }");
        assert!(failed && out.contains("time limit"), "{out}");
        let (out, failed) = text(&store, "execute", "async () => { await null; for (;;) {} }");
        assert!(failed && out.contains("time limit"), "{out}");
        let (out, failed) = text(
            &store,
            "execute",
            "async () => { const a = []; while (true) a.push(\"x\".repeat(1e6) + a.length); }",
        );
        assert!(failed && out.contains("out of memory"), "{out}");
        let (out, failed) = text(&store, "execute", "async () => \"x\".repeat(300000)");
        assert!(
            !failed && out.len() < 100_100 && out.ends_with("return less data"),
            "{}",
            out.len()
        );
        // A loop of operation calls stops at the bound (tool time is not JavaScript time).
        let (out, failed) = text(&store, "execute", "async () => { for (let i = 0; ; i++) await botgma.projects({action: \"list\"}); }");
        assert!(failed && out.contains("more than 200 operation calls"), "{out}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
