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
use rquickjs::{Context, Ctx, Exception, Function, Object, Persistent, Runtime, Value as Js};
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

/// How to call the tools in code mode, sent after the rules of instructions.md, which name each
/// operation as its tool (`brief` action=files).
pub(super) const INSTRUCTIONS: &str = r#"Code mode: two tools take `code`, a JavaScript async arrow function run in a sandbox (fresh each call; console.log output is returned).
1. `search` reads the API: `reference` is the props guide, one `## ` section per topic; `api` lists the operations {name, description, inputSchema}.
   async () => reference.split("\n## ").slice(0, 3).join("\n## ")
   async () => api.filter(t => /variable|style/.test(t.name)).map(t => ({name: t.name, params: t.inputSchema.properties}))
2. `execute` calls them: `botgma.<name>({...args})` returns a promise of the tool's text, rejected on error (`await` throws, `.catch` gets it); add, update, duplicate, find and projects give a String object with fields too (`added.id`, `.ids`, `.layers["Home/Title"]`, `found.hits`, `opened.project`; `${r}` is the text); images (render, render:true) are attached. Await every call (a rejection nothing handles fails the run), chain them, return only what you need.
   async () => { await botgma.projects({action: "create", name: "Demo"}); return await botgma.add({page: "Mobile", nodes: [{name: "Home", w: 390, h: 844, layout: "column", children: [{text: "Hello"}]}], render: true}); }
   Many layers: get_tree({id, format: "json"}) gives the authored nodes; filter them, one update, return a count.
Above, a tool with its arguments (`brief` action=files) is `await botgma.brief({action: "files"})` inside `execute`, and `reference` topic=layout is the `## layout` section of `reference` in `search`."#;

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
                "Run JavaScript against the Botgma API in one round trip. `botgma.<name>(args)` calls an operation found with `search` and returns a promise of its text result, rejected on failure (add, update, duplicate, find and projects give a String object with fields too: `.id`, `.ids`, `.layers`, `.hits`, `.project`): `await` it (a rejection nothing handles fails the run). Images (render, render:true) are attached to the result and read \"[image N]\" in the text. Return only what you need; console.log output is returned too. Sandbox: the JavaScript has no files, network or environment of its own (the operations do what they always do); {} s of JavaScript (tool time not counted), {} MB, {} kB of output, {MAX_CALLS} operation calls, {MAX_IMAGES} images.",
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
        let raw = Object::new(ctx.clone())?;
        for tool in schema::tools().as_array().into_iter().flatten() {
            let Some(name) = tool["name"].as_str() else {
                continue;
            };
            raw.set(name, tool_function(ctx, store, name, clock, &images, &calls)?)?;
        }
        let promised: Function = eval(ctx, PROMISED.into(), "botgma.js")?;
        let botgma: Js = promised.call((raw,))?;
        ctx.globals().set("botgma", botgma.clone())?;
        Ok(vec![botgma])
    })
    .map_err(|e| name_unknown_operations(code, e))?;
    let mut out = vec![Content::Text(text)];
    out.extend(images.take().into_iter().map(Content::Image));
    Ok(out)
}

/// Each operation as an async function: the tool runs when called, and its text (or its
/// error, a bad argument included) settles the promise returned, so `await`, `then` and
/// `catch` all work. An answer with data is its text as a String object carrying the data's
/// fields: scripts that read the text (`.match`, `.includes`) and those that read the fields
/// (`.id`) both work.
const PROMISED: &str = "(raw) => {
    const Text = String, assign = Object.assign;
    const answer = (r) => typeof r === 'string' ? r : assign(new Text(r.text), r.data);
    return Object.freeze(Object.fromEntries(Object.keys(raw).map((name) => [name, (args) => {
        try { return Promise.resolve(answer(raw[name](args))); } catch (e) { return Promise.reject(e); }
    }])));
}";

/// Operations agents call by another name.
const ALIASES: &[(&str, &str)] = &[
    ("remove", "delete"),
    ("tree", "get_tree"),
    ("get", "get_tree"),
    ("read", "get_tree"),
    ("screenshot", "render"),
    ("image", "render"),
    ("create", "add"),
    ("insert", "add"),
    ("edit", "update"),
    ("set", "update"),
    ("search", "find, or the search tool outside execute"),
    ("query", "find"),
    ("locate", "find"),
];

/// JavaScript says only "not a function" for `botgma.remove(…)`: the error names each operation
/// the code calls that Botgma does not have, the one meant and every operation.
fn name_unknown_operations(code: &str, error: String) -> String {
    if !error.contains("not a function") {
        return error;
    }
    let known: Vec<String> = schema::tools().as_array().into_iter().flatten().filter_map(|t| t["name"].as_str().map(str::to_string)).collect();
    // Calls only (`botgma.name(`), and not part of a longer name (`mybotgma.x`).
    let mut unknown: Vec<&str> = code
        .match_indices("botgma.")
        .filter(|(at, _)| !code[..*at].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.'))
        .filter_map(|(at, _)| {
            let rest = &code[at + "botgma.".len()..];
            let end = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(rest.len());
            rest[end..].trim_start().starts_with('(').then(|| &rest[..end])
        })
        .filter(|name| !name.is_empty() && !known.iter().any(|k| k == name))
        .collect();
    unknown.sort_unstable();
    unknown.dedup();
    if unknown.is_empty() {
        return error;
    }
    let meant = |name: &str| {
        ALIASES.iter().find(|(alias, _)| *alias == name).map(|(_, op)| op.to_string()).or_else(|| {
            known.iter().map(|k| (distance(name, k), k)).filter(|(d, _)| *d <= 2).min().map(|(_, k)| k.clone())
        })
    };
    let lines: Vec<String> = unknown
        .iter()
        .map(|name| match meant(name) {
            Some(op) => format!("botgma.{name} is no operation: did you mean {op}?"),
            None => format!("botgma.{name} is no operation"),
        })
        .collect();
    format!("{}\n{error}\nOperations: {}", lines.join("\n"), known.join(", "))
}

/// Edits between two names (Levenshtein).
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let next = (prev + usize::from(ca != *cb)).min(row[j] + 1).min(row[j + 1] + 1);
            prev = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

/// Compiles `source` in strict mode; `filename` names it in stack traces.
fn eval<'js, T: rquickjs::FromJs<'js>>(ctx: &Ctx<'js>, source: String, filename: &str) -> rquickjs::Result<T> {
    let mut opts = EvalOptions::default();
    opts.strict = true;
    opts.backtrace_barrier = true;
    opts.filename = Some(filename.into());
    ctx.eval_with_options(source, opts)
}

fn code_arg(a: &Map<String, Value>) -> Result<&str, String> {
    super::s(a, "code")
        .ok_or_else(|| "`code` is required: an async arrow function, e.g. async () => { … }".into())
}

/// `botgma.<name>(args)`: calls the tool like `tools/call` does and returns its text, or
/// `{text, data}` when the tool gives data ([`PROMISED`] makes it one value).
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
        let mut data = Map::new();
        let parts: Vec<String> = contents
            .into_iter()
            .filter_map(|c| match c {
                Content::Text(t) => Some(t),
                Content::Image(_) if images.len() >= MAX_IMAGES => {
                    // Not received: sent again by the next render.
                    if name == "render" {
                        super::render_left_out();
                    }
                    Some(format!("[image not attached: {MAX_IMAGES} at most per execute]"))
                }
                Content::Image(png) => {
                    images.push(png);
                    Some(format!("[image {}]", images.len()))
                }
                Content::Data(d) => {
                    data.extend(d);
                    None
                }
            })
            .collect();
        let text = parts.join("\n");
        if data.is_empty() {
            return Ok(rquickjs::String::from_str(ctx.clone(), &text)?.into_value());
        }
        ctx.json_parse(json!({"text": text, "data": data}).to_string())
    })
}

/// Rejected promises that nothing handles yet, with their reason.
type Unhandled = Rc<RefCell<Vec<(Persistent<Js<'static>>, String)>>>;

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
    // Promises rejected with no handler yet; one handled later leaves the list.
    let unhandled: Unhandled = Rc::default();
    {
        let unhandled = unhandled.clone();
        rt.set_host_promise_rejection_tracker(Some(Box::new(move |ctx, promise, reason, handled| {
            if handled {
                unhandled.borrow_mut().retain(|(p, _)| p.clone().restore(&ctx).ok().as_ref() != Some(&promise));
            } else {
                // Reading the reason runs the agent's code, which can reject others: before the list.
                let why = thrown(&ctx, reason);
                unhandled.borrow_mut().push((Persistent::save(&ctx, promise), why));
            }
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
            let f: Js = eval(&ctx, source, "code.js")?;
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
            // What the code started and did not await runs too: its errors count.
            if let Err(job) = ctx.drain_jobs() {
                return Ok(Err(thrown(&ctx, job.into_value(&ctx)?)));
            }
            if timed_out.get() {
                return Ok(Err(String::new()));
            }
            if let Some((_, why)) = unhandled.borrow().first() {
                return Ok(Err(format!("unhandled promise rejection (await every botgma call, or catch it): {why}")));
            }
            Ok(describe(&ctx, &value, true).map_err(|why| format!("the returned value is not JSON ({why}): return plain data")))
        })();
        let result = match outcome {
            Ok(r) => r,
            Err(rquickjs::Error::Exception) => Err(thrown(&ctx, ctx.catch())),
            Err(e) => Err(e.to_string()),
        };
        // Saved promises go before the runtime that holds them.
        unhandled.borrow_mut().clear();
        result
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
    let total = text.len();
    let text = super::cut(text, MAX_OUTPUT, false, |_| format!("truncated ({total} bytes): return less data"));
    if result.is_ok() { Ok(text) } else { Err(text) }
}

const NOT_A_FUNCTION: &str = "`code` must be one async arrow function, e.g. async () => { const r = await botgma.get_tree({}); return r; }";

/// `console.log` (and info, warn, error, debug): one line per call, kept within MAX_OUTPUT.
fn install_console<'js>(ctx: &Ctx<'js>, out: &Rc<RefCell<String>>) -> rquickjs::Result<()> {
    let console = Object::new(ctx.clone())?;
    for level in ["log", "info", "warn", "error", "debug"] {
        let out = out.clone();
        let f = Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Rest<Js<'js>>| {
            let line: Vec<String> = args.0.iter().map(|v| shown(&ctx, v)).collect();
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

/// A logged or thrown value as the agent reads it, saying when it is not JSON.
fn shown<'js>(ctx: &Ctx<'js>, v: &Js<'js>) -> String {
    describe(ctx, v, false).unwrap_or_else(|why| format!("[not JSON: {why}]"))
}

/// A value as the agent reads it: strings as they are, errors as "Name: message", the rest as
/// JSON. `undefined` is "(no return value)" for a result. Err: why it cannot be JSON (a
/// circular or BigInt value).
fn describe<'js>(ctx: &Ctx<'js>, v: &Js<'js>, result: bool) -> Result<String, String> {
    if let Some(s) = v.as_string() {
        return Ok(s.to_string().unwrap_or_default());
    }
    if v.is_undefined() {
        return Ok(if result { "(no return value)" } else { "undefined" }.into());
    }
    if let Some(e) = v.as_exception() {
        return Ok(error_line(e));
    }
    match ctx.json_stringify(v.clone()) {
        // A String object (an answer with data) reads as its text, unquoted.
        Ok(Some(s)) => {
            let s = s.to_string().unwrap_or_default();
            let string_object = ctx.globals().get::<_, Js>("String").is_ok_and(|class| v.as_object().is_some_and(|o| o.is_instance_of(&class)));
            Ok(if string_object { serde_json::from_str(&s).unwrap_or(s) } else { s })
        }
        // A function or a symbol: its text.
        Ok(None) => Ok(v
            .get::<rquickjs::Coerced<String>>()
            .map_or_else(|_| format!("[{}]", v.type_name()), |c| c.0)),
        // Caught, so the code goes on.
        Err(_) => Err(ctx.catch().as_exception().map_or_else(|| "JSON.stringify failed".into(), error_line)),
    }
}

fn error_line(e: &Exception) -> String {
    let name: String = e.get("name").unwrap_or_else(|_| "Error".into());
    format!("{name}: {}", e.message().unwrap_or_default())
}

/// An uncaught exception with where it happened in the agent's code ("at code.js:3:9").
fn thrown<'js>(ctx: &Ctx<'js>, v: Js<'js>) -> String {
    let Some(e) = v.as_exception() else {
        return format!("Uncaught {}", shown(ctx, &v));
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

#[cfg(test)]
mod tests {
    use super::super::{handle, schema};
    use super::{Function, Js};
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
        // The rules of both modes, then how code mode calls the tools, in few words.
        let instructions = init["result"]["instructions"].as_str().unwrap();
        let rules = super::super::INSTRUCTIONS.trim_end();
        assert!(instructions.starts_with(rules), "{instructions}");
        assert!(instructions.len() - rules.len() < 2_500, "{} bytes", instructions.len() - rules.len());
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
    fn operations_return_promises() {
        let (dir, store) = store("promises");
        let run = |code: &str| text(&store, "execute", code);
        // Like any async API: then, catch, a promise when not awaited.
        assert_eq!(run(r#"async () => botgma.projects({action: "list"}).then(t => typeof t)"#), ("string".into(), false));
        let (out, failed) = run(r#"async () => botgma.get_tree({project: "nope"}).catch(e => "caught: " + e.message)"#);
        assert!(!failed && out.starts_with("caught: "), "{out}");
        assert_eq!(run(r#"async () => botgma.projects({action: "list"}) instanceof Promise"#), ("true".into(), false));
        // A bad argument rejects the promise too, rather than throwing before it.
        assert_eq!(run(r#"async () => botgma.get_tree("Home").catch(e => e.name)"#), ("TypeError".into(), false));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn answers_carry_their_ids_as_fields_and_stay_text() {
        let (dir, store) = store("fields");
        let code = r##"async () => {
            const created = await botgma.projects({action: "create", name: "Demo"});
            const project = created.project;
            const added = await botgma.add({project, page: "Mobile", nodes: [{name: "Home", w: 390, h: 844, layout: "column", children: [
                {name: "Header", layout: "row", children: [{name: "Title", text: "Hi"}]}]}]});
            const title = added.layers["Home/Header/Title"];
            const found = await botgma.find({project, text: "hi"});
            const updated = await botgma.update({project, updates: [{id: title, text: "Hello"}]});
            // Scripts that read the text keep working.
            const kept = added.match(/n\d+/)[0] === added.id && added.includes("Home") && added.split("\n").length > 1;
            return {project, home: added.id, ids: added.ids, title, found: found.ids, total: found.total, updated: updated.ids, kept, type: typeof added};
        }"##;
        let (out, failed) = text(&store, "execute", code);
        assert!(!failed, "{out}");
        let p = store.load("demo").unwrap();
        let id = |name: &str| super::super::tests::first_named(&p.page(Some("Mobile")).unwrap().children, name).unwrap();
        let (home, title) = (id("Home"), id("Title"));
        let got: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(
            got,
            json!({"project": "demo", "home": home, "ids": [home], "title": title, "found": [title], "total": 1, "updated": [title], "kept": true, "type": "object"})
        );
        // Returned or logged, an answer is its text, not a quoted string.
        let (out, failed) = text(&store, "execute", r#"async () => { const r = await botgma.projects({action: "open", project: "demo"}); console.log(r.project); return r; }"#);
        // Other objects whose JSON is a string keep their quotes.
        assert_eq!(text(&store, "execute", "async () => new Date(0)"), ("\"1970-01-01T00:00:00.000Z\"".into(), false));
        assert!(!failed && out.starts_with("console:\ndemo\n") && out.contains("returned:\nactive project: demo"), "{out}");
        // Answers with no data stay strings.
        assert_eq!(text(&store, "execute", r#"async () => typeof await botgma.projects({action: "list"})"#), ("string".into(), false));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_render_lost_with_its_failed_run_is_sent_again() {
        let (dir, store) = store("render-lost");
        let setup = r##"async () => { await botgma.projects({action: "create", name: "Demo"}); await botgma.add({page: "Mobile", nodes: [{name: "Card", w: 120, h: 80, fill: "#3366ff"}]}); }"##;
        assert!(!text(&store, "execute", setup).1);
        let render = r#"const card = (await botgma.find({project: "demo", name: "Card"})).ids[0]; const out = await botgma.render({project: "demo", id: card});"#;
        let (out, failed) = text(&store, "execute", &format!("async () => {{ {render} throw new Error(\"lost\"); }}"));
        assert!(failed && out.contains("lost"), "{out}");
        let (content, failed) = call(&store, "execute", &format!("async () => {{ {render} return out; }}"));
        assert!(!failed && content.iter().any(|c| c["type"] == "image"), "{content:?}");
        // Received this time: not sent again.
        let (out, _) = text(&store, "execute", &format!("async () => {{ {render} return out; }}"));
        assert!(out.contains("unchanged"), "{out}");
        // Past the images one run attaches, only the one left out is sent again.
        let many = r##"async () => {
            const added = await botgma.add({project: "demo", page: "Mobile", nodes: Array.from({length: 9}, (_, i) => ({name: `Tile ${i}`, w: 40 + i, h: 40, fill: "#33aa66"}))});
            const outs = [];
            for (const id of added.ids) outs.push(await botgma.render({project: "demo", id}));
            return added.ids;
        }"##;
        let (ids, failed) = text(&store, "execute", many);
        assert!(!failed, "{ids}");
        let ids: Vec<String> = serde_json::from_str(&ids).unwrap();
        let again = |id: &str| text(&store, "execute", &format!("async () => botgma.render({{project: \"demo\", id: \"{id}\"}})")).0;
        assert!(again(&ids[0]).contains("unchanged"));
        assert!(!again(&ids[8]).contains("unchanged"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_operation_botgma_does_not_have_is_named() {
        let (dir, store) = store("unknown-op");
        let (out, failed) = text(&store, "execute", r#"async () => { await botgma.remove({ids: ["n1"]}); await botgma.get_tre({}); }"#);
        assert!(failed, "{out}");
        assert!(out.contains("botgma.remove is no operation: did you mean delete?"), "{out}");
        assert!(out.contains("botgma.get_tre is no operation: did you mean get_tree?"), "{out}");
        assert!(out.contains("Operations: ") && out.contains("annotations"), "{out}");
        // A known operation that fails keeps its own error.
        let (out, failed) = text(&store, "execute", r#"async () => botgma.get_tree({project: "nope"})"#);
        assert!(failed && !out.contains("is no operation"), "{out}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn nothing_fails_in_silence() {
        let (dir, store) = store("silence");
        let run = |code: &str| text(&store, "execute", code);
        // A rejection nothing handles fails the call, even once the result is there.
        let (out, failed) = run(r#"async () => { (async () => { throw new Error("lost"); })(); return 1; }"#);
        assert!(failed && out.contains("unhandled") && out.contains("lost"), "{out}");
        let (out, failed) = run(r#"async () => { (async () => { await null; await null; throw new Error("late"); })(); return 1; }"#);
        assert!(failed && out.contains("late"), "{out}");
        let (out, failed) = run(r#"async () => { botgma.get_tree({project: "nope"}); return 1; }"#);
        assert!(failed && out.contains("nope"), "{out}");
        // One handled later is not lost.
        assert_eq!(run(r#"async () => { const p = Promise.reject(new Error("x")); await null; return p.catch(() => "handled"); }"#), ("handled".into(), false));
        // Reading what a rejection says can reject other promises.
        let (out, failed) = run(r#"async () => { Promise.reject({toJSON() { Promise.reject(1).catch(() => 0); throw new Error("unread"); }}); return 1; }"#);
        assert!(failed && out.contains("unhandled") && out.contains("unread"), "{out}");
        // A result that cannot be JSON says why, rather than [object Object].
        let (out, failed) = run("async () => { const a = {}; a.self = a; return a; }");
        assert!(failed && out.contains("circular"), "{out}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A `botgma` that runs nothing: each call checks its arguments against the tool's input
    /// schema (names, types, enum values, required ones; `update` never replaces `children`)
    /// and returns a placeholder holding an id ("[]" for JSON; `projects` names the maquette it
    /// opens, as the tool does), with the fields the tool gives (`id`, `project`…).
    const STUB: &str = r#"(api) => {
        const kind = (v) => Array.isArray(v) ? "array" : v === null ? "null" : typeof v;
        const fits = (s, v) => !s.type || (s.type === "integer" ? Number.isInteger(v) : s.type === kind(v));
        return Object.fromEntries(api.map((t) => [t.name, async (args = {}) => {
            const call = `botgma.${t.name}`;
            if (kind(args) !== "object") throw new TypeError(`${call} takes one object argument`);
            const props = t.inputSchema.properties || {};
            for (const [k, v] of Object.entries(args)) {
                const s = props[k];
                if (!s) throw new Error(`${call}: unknown argument '${k}' (it takes ${Object.keys(props).join(", ")})`);
                if (!fits(s, v)) throw new Error(`${call}: '${k}' is ${s.type}, not ${kind(v)}`);
                if (s.enum && !s.enum.includes(v)) throw new Error(`${call}: ${k} '${v}' is not one of ${s.enum.join(", ")}`);
            }
            for (const k of t.inputSchema.required || []) if (!(k in args)) throw new Error(`${call}: '${k}' is required`);
            if (t.name === "update" && (args.updates || []).some((u) => u && "children" in u)) {
                throw new Error(`${call} with \`children\` replaces every layer inside: add new layers with add {parent}, remove some with delete`);
            }
            // `projects` opens or creates one: its answer starts with the maquette's id.
            const opened = t.name === "projects" ? "active project: demo\n" : "";
            if (args.format === "json") return "[]";
            const text = `${opened}(${t.name} result: n1)`;
            // The fields the server gives with the text.
            const data = {add: {id: "n1", ids: ["n1"], layers: {}}, update: {ids: ["n1"]}, duplicate: {ids: ["n1"]}, find: {ids: ["n1"], hits: [], total: 1},
                projects: ["create", "open", "duplicate"].includes(args.action) ? {project: "demo"} : null}[t.name];
            return data ? Object.assign(new String(text), data) : text;
        }]));
    }"#;

    /// Runs `code` against [`STUB`].
    fn run_stub(code: &str) -> Result<String, String> {
        super::run(code, |ctx, _| {
            let api = ctx.json_parse(schema::tools().to_string())?;
            let make: Function = super::eval(ctx, STUB.into(), "stub.js")?;
            let botgma: Js = make.call((api,))?;
            ctx.globals().set("botgma", botgma.clone())?;
            Ok(vec![botgma])
        })
    }

    /// The ```js blocks of a skill.
    fn js_blocks(body: &str) -> Vec<String> {
        let (mut blocks, mut open): (Vec<String>, Option<Vec<&str>>) = (vec![], None);
        for line in body.lines() {
            match (open.as_mut(), line.trim()) {
                (None, "```js") => open = Some(vec![]),
                (Some(_), "```") => blocks.extend(open.take().map(|b| b.join("\n"))),
                (Some(b), _) => b.push(line),
                (None, _) => {}
            }
        }
        blocks
    }

    /// Each ```js example of the skills runs against the tools' schemas. A block that is an
    /// async arrow function (after its comments) runs as it is; another that calls `botgma.` runs
    /// inside `async () => { … }`; others are skipped.
    #[test]
    fn every_skill_example_runs_against_the_schemas() {
        // The stub refuses what the server would not take.
        for bad in [
            r#"async () => botgma.pages({action: "nope"})"#,
            r#"async () => botgma.add({nodes: [], colour: "red"})"#,
            r#"async () => botgma.render({id: 12})"#,
            r#"async () => botgma.update({updates: [{id: "n1", children: []}]})"#,
            r#"async () => { botgma.delete({}); }"#,
        ] {
            assert!(run_stub(bad).is_err(), "{bad}");
        }
        assert_eq!(run_stub(r#"async () => botgma.add({page: "Mobile", nodes: [{name: "Home"}]})"#), Ok("(add result: n1)".into()));
        let tools = schema::tools();
        let names: Vec<&str> = tools.as_array().into_iter().flatten().filter_map(|t| t["name"].as_str()).collect();
        let mut failures = vec![];
        for k in crate::skills::ALL {
            let body = k.body();
            assert!(body.contains("await botgma."), "{}: no code-mode example", k.name);
            // Every `botgma.<tool>(` it shows, in its examples or its text, is a tool of the server.
            for call in body.split("botgma.").skip(1) {
                let name: String = call.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                if call[name.len()..].starts_with('(') && !names.contains(&name.as_str()) {
                    failures.push(format!("{}: botgma.{name}( is no tool", k.name));
                }
            }
            for (i, block) in js_blocks(body).into_iter().enumerate() {
                let first = block.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with("//")).unwrap_or("");
                let code = if first.starts_with("async") {
                    block
                } else if block.contains("botgma.") {
                    format!("async () => {{\n{block}\n}}")
                } else {
                    continue;
                };
                if let Err(e) = run_stub(&code) {
                    failures.push(format!("{} example {}: {e}", k.name, i + 1));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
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
