//! Sends the same tool calls to the MCP server of the Rust command and to the Blood one
//! (`blood-engine/`), each on a copy of its own of a made-up maquette, and compares what they
//! answer, then the files they leave:
//!
//!     compare_tools <botgma> <blood engine> <resources> random <count> [first seed]
//!     compare_tools <botgma> <blood engine> <resources> code <count> [first seed]
//!     compare_tools <botgma> <blood engine> <resources> calls <file>
//!     compare_tools <botgma> <blood engine> <resources> commands <count>
//!
//! `random` makes up a session per seed, `code` one of JavaScript for code mode; `calls` sends the messages of a file, a JSON one a line
//! (`{"name": …, "arguments": …}` for a tool call); `commands` runs what a user types in a terminal
//! on that many made-up maquettes. `TRACE=1` prints each message. Times are not
//! compared. `KEEP=<folder>` keeps two answers that differ and the folder they are about.
mod made_up;

use made_up::{Fallible, Maker, Random, difference, properties, short, without_times, write_maquette};
use base64::Engine;
use serde_json::{Map, Value, json};
use std::{fs, io::{BufRead, BufReader, Write}, os::unix::fs::PermissionsExt, path::{Path, PathBuf}, process::{Child, ChildStdin, ChildStdout, Command, Stdio}};

/// Messages of a made-up session.
const CALLS: usize = 40;

/// Code as agents may write it, good and bad, for `execute`; `CALLS` stands for calls made up.
const CODE: &[&str] = &[
    "async () => { const out = []; for (const f of [CALLS]) out.push(await f()); return out; }",
    "async () => { const out = []; for (const f of [CALLS]) { try { out.push(await f()); } catch (e) { console.log(e.message, e.name, e); } } return out.join('\\n'); };",
    "async () => Promise.all([CALLS].map(f => f()))",
    "async () => Promise.allSettled([CALLS].map(f => f()))",
    "async () => { const r = await [CALLS][0](); return {type: typeof r, id: r.id, ids: r.ids, layers: r.layers, hits: r.hits, total: r.total, project: r.project, size: r.length, text: `${r}`}; }",
    "async () => { const r = await [CALLS][0](); console.log(r); console.info({r}); return r; }",
    "async () => { for (const f of [CALLS]) f(); return 1; }",
    "async () => { for (const f of [CALLS]) f();\n  throw new Error('after');\n}",
    "async () => [CALLS][0]().then(t => typeof t).catch(e => 'caught: ' + e.message)",
    "() => 3", "() => 'text'", "async () => undefined", "async () => null", "() => {}", "42", "", "   ", "'a'", "async () => {\n  const x = ;\n}", "async () => {", "})", "async () => 1;;;",
    "async (b) => b === botgma && Object.isFrozen(b) && Object.keys(b)",
    "async () => { throw 'a text' }", "async () => { throw {a: 1} }", "async () => { throw null }", "async () => { throw undefined }", "() => { throw new TypeError('sync') }", "async () => { throw 12n }", "async () => { const e = new Error('m'); e.name = 3; throw e; }",
    "async () => { class Own extends Error { get name() { return 'Own' } } throw new Own('mine'); }", "async () => { const e = new Error(); e.message = undefined; throw e; }",
    "function named() { return botgma.nope() }", "async () => { null.x }", "async () => { undefinedName }", "async () => { const f = () => { throw new RangeError('deep') }; const g = () => f();\n g() }",
    "async () => { console.log('a', 1, {b: [1, 2]}, null, undefined, true, () => 1, Symbol('s'), 2n, new Error('x'), new Date(0), /r/g, new Map([[1, 2]]), new Set([1])); console.warn(); console.error(''); console.debug('é', '😀'); }",
    "async () => { const a = {}; a.self = a; console.log(a); return a; }", "async () => 5n", "async () => () => 1", "async () => Symbol('x')", "async () => new String('boxed')", "async () => ({s: new String('in')})", "async () => new Error('returned')", "async () => [undefined, () => 1, NaN, Infinity, -0, 1e21, 1e-7, 0.1 + 0.2]",
    "async () => ({toJSON() { return 'own' }})", "async () => ({toJSON() { throw new Error('no') }})", "async () => ({toJSON() { return undefined }})", "async () => '\\ud800'", "async () => ['\\ud800']", "async () => { console.log('\\ud800', 'after') }", "async () => 'a\\u0000b'",
    "async () => new Promise(() => {})", "async () => { (async () => { throw new Error('lost'); })(); return 1; }", "async () => { (async () => { await null; await null; throw new Error('late'); })(); return 1; }", "async () => { const p = Promise.reject(new Error('x')); await null; return p.catch(() => 'handled'); }",
    // Code that runs while its errors are read and its answers given.
    "async () => { let n = 0; const o = {toJSON() { if (n++ < 1) for (let i = 0; i < 64; i++) Promise.reject(i).catch(() => 0); return 'v'; }}; Promise.reject(o); return 1; }", "async () => { Promise.reject({toJSON() { Promise.reject(1).catch(() => 0); throw new Error('unread'); }}); return 1; }",
    "async () => { Object.defineProperty(Error.prototype, 'message', {set(v) { for (let i = 0; i < 40; i++) Promise.reject(i).catch(() => 0); }}); return botgma.get_tree({id: 'nope'}).catch(() => 'caught'); }",
    "async () => { Object.freeze(Error.prototype); return botgma.get_tree({id: 'nope'}).catch(() => 'caught'); }",
    "async () => { Promise.reject(1); Promise.reject(2); return 1; }", "async () => ({then(f) { f('thenable') }})", "() => ({then(f) { f('not a promise') }})",
    "async () => botgma.get_tree('Home')", "async () => botgma.get_tree([1])", "async () => botgma.get_tree(null)", "async () => botgma.get_tree(() => 1)", "async () => botgma.get_tree(3)", "async () => botgma.get_tree(5n)", "async () => { const a = {}; a.a = a; await botgma.get_tree(a) }", "async () => botgma.get_tree(new Date(0))", "async () => botgma.get_tree({toJSON() { return {page: 'Nowhere'} }})",
    "async () => { await botgma.remove({ids: ['n1']}); await botgma.get_tre({}); }", "async () => botgma.selct({})", "async () => { mybotgma.x(); botgma.zzzzzz ({}); }", "async () => { botgma.add = 1; }", "async () => { botgma.x.y }", "async () => 'botgma.remove(' + undefined.not",
    "async () => [typeof require, typeof process, typeof std, typeof os, typeof fetch, typeof setTimeout, typeof api, typeof Proxy, typeof Uint8Array, typeof BigInt, typeof WeakMap, typeof WeakRef, typeof Intl, typeof eval, typeof globalThis, typeof performance, typeof queueMicrotask]",
    "async () => Object.getOwnPropertyNames(globalThis).sort()", "async () => eval('1 + 1')", "async () => new Function('return 2')()", "async () => /(?<y>\\d{4})/u.exec('in 2026').groups.y", "async () => [3, 1, 2].toSorted().at(-1) + 'ab'.padStart(5, '-') + 'x'.localeCompare('y')",
    "async () => { const a = []; while (true) a.push('x'.repeat(1e6) + a.length); }", "async () => 'x'.repeat(300000)", "async () => 'é'.repeat(80000)", "async () => { for (let i = 0; i < 30000; i++) console.log('line', i); return 'end'; }", "async () => { const f = () => f(); f(); }", "async () => { const f = () => 1 + f(); return f(); }",
    "async () => { for (let i = 0; ; i++) await botgma.selection(); }", "async () => { for (let i = 0; i < 203; i++) botgma.selection().catch(() => 0); return 'all'; }",
];

/// Tool calls that read files or addresses: `IMPORT` is a Figma file, `WEB` a web server.
const ASKED: &[&str] = &[
    r#"{"name": "add", "arguments": {"project": "drawn", "nodes": [{"name": "Photo", "src": "WEB/pic.svg", "w": 40, "h": 40}]}}"#,
    r#"{"name": "add", "arguments": {"project": "drawn", "nodes": [{"name": "Photo", "src": "WEB/text", "w": 40, "h": 40}, {"name": "Photo", "src": "WEB/missing", "w": 40, "h": 40}]}}"#,
    r#"{"name": "brief", "arguments": {"action": "add", "project": "drawn", "references": [{"src": "WEB/pic.svg", "note": "N"}, {"src": "WEB/missing"}]}}"#,
    r#"{"name": "import_figma", "arguments": {}}"#,
    r#"{"name": "import_figma", "arguments": {"file": "IMPORT", "name": "Imported"}}"#,
    r#"{"name": "import_figma", "arguments": {"file": "IMPORT", "detach": true, "pages": "Nothing"}}"#,
    r#"{"name": "import_figma", "arguments": {"file": "ROOT/none.fig"}}"#,
    r#"{"name": "import_figma", "arguments": {"url": "https://www.figma.com/design/KEY/Name"}}"#,
    r#"{"name": "get_tree", "arguments": {"page": "Components"}}"#,
    r#"{"name": "fonts", "arguments": {"action": "add", "family": "../x"}}"#,
];

/// Commands of a terminal; `ROOT` is the folder of the run.
const COMMANDS: &[&[&str]] = &[
    &[], &["help"], &["nothing"], &["--version"], &["-V"], &["open", "ROOT/home/app"], &["open", "~/app"], &["open", "ROOT/ws"], &["open", "ROOT/ws/drawn/botgma"], &["open", "ROOT/home/two/deep"],
    &["workspace"], &["workspace", "ROOT/home/mine"], &["tokens"], &["tokens", "drawn"], &["tokens", "Drawn", "--format", "css"], &["tokens", "drawn", "--format", "json"],
    &["tokens", "drawn", "--format"], &["tokens", "drawn", "--format", "tw3"], &["tokens", "nowhere"], &["hook"], &["hook", "install"], &["hook", "install"], &["hook", "install", "--stop"],
    &["import"], &["import", "IMPORT"], &["import", "IMPORT", "--name", "Third"], &["import", "ROOT/none.fig"], &["import-figma"], &["import-figma", "local", "--from-file", "IMPORT", "--name", "Fourth", "--detach", "--what"],
    &["import-figma", "https://www.figma.com/design/KEY/Name"], &["figma-token"], &["fig-dump"], &["fig-dump", "ROOT/none.fig"],
    &["render"], &["render", "drawn", "--id", "p1x1"], &["render", "drawn", "--id", "nope"], &["render", "drawn", "--page", "p2", "--scale", "0.2", "-o", "ROOT/home/drawing.webp"], &["render", "nowhere"],
];

/// The same for `search`.
const SEARCHES: &[&str] = &[
    "async () => api.filter(t => t.name.startsWith('get')).map(t => t.name)", "async (api, reference) => reference.split('\\n## ').length + api.length", "async () => reference", "async () => api", "() => typeof botgma", "async (a, r, x) => [a === api, r === reference, x]",
    "async () => reference.split('\\n## ').slice(0, 3).join('\\n## ')", "async () => api.filter(t => /variable|style/.test(t.name)).map(t => ({name: t.name, params: t.inputSchema.properties}))", "async () => { console.log(api.length); return api.nope.x; }", "async () => botgma.add({})", "async () => { api.push(1); return api.length }",
];

fn main() -> Fallible<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str);
    let (Some(rust), Some(blood), Some(resources), Some(what), Some(subject)) = (arg(0), arg(1), arg(2), arg(3), arg(4)) else {
        return Err("usage: compare_tools <botgma> <blood engine> <resources> random|code <count> [first seed] | calls <file> | commands <count>".into());
    };
    // Read by the Blood engine only; the Rust command holds its own.
    let resources = Path::new(resources).canonicalize()?;
    let code = what == "code";
    let mode: &[&str] = if code { &[] } else { &["--tools"] };
    let servers = [rust, blood].map(|program| Program { path: program, mode, resources: &resources });
    let work = std::env::temp_dir().canonicalize()?.join(format!("compare-tools-{}", std::process::id()));
    let mut different = 0;
    if what == "commands" {
        for seed in 1..=subject.parse()? {
            different += compare_commands(&servers, &work, seed)?;
        }
        println!("{} commands, {different} differences", COMMANDS.len());
    } else if what != "calls" {
        let first: u64 = arg(5).map_or(Ok(1), str::parse)?;
        let count: u64 = subject.parse()?;
        for seed in first..first + count {
            let mut session = Session::new(seed);
            let found = compare(&servers, &work, seed, &mut |folder, i| match i {
                CALLS.. => Ok(None),
                1.. if code => session.code(folder).map(Some),
                _ => session.message(folder, i).map(Some),
            })?;
            if found > 0 {
                println!("seed {seed}: {found} differences");
            }
            different += found;
        }
        println!("{count} sessions answered by both servers, {different} differences");
    } else {
        let lines: Vec<Value> = fs::read_to_string(subject)?.lines().filter(|l| !l.trim().is_empty()).map(serde_json::from_str).collect::<Result<_, _>>()?;
        different = compare(&servers, &work, 1, &mut |_, i| Ok(lines.get(i).cloned()))?;
        println!("{} messages, {different} differences", lines.len());
    }
    let _ = fs::remove_dir_all(&work);
    if different > 0 { Err("the servers differ".into()) } else { Ok(()) }
}

/// How to start a server.
struct Program<'a> {
    path: &'a str,
    mode: &'a [&'a str],
    resources: &'a Path,
}

/// A server and its folder.
struct Side {
    program: String,
    root: PathBuf,
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Program<'_> {
    /// The program, on the machine folder and the projects of `root`.
    fn command(&self, root: &Path) -> Command {
        let mut command = Command::new(self.path);
        command
            .env("BOTGMA_RESOURCES", self.resources)
            .env("BOTGMA_DATA", root.join("machine"))
            .env("BOTGMA_WORKSPACE", root.join("ws"))
            .env("HOME", root.join("home"))
            .env_remove("T3CODE_THREAD_ID")
            .env_remove("FIGMA_TOKEN")
            .current_dir(root.join("home"));
        command
    }

    /// What the program prints and how it ends, run with `args` in the folder of `side`.
    fn run(&self, side: &Side, args: &[&str]) -> Fallible<String> {
        let import = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/figma-components.json");
        let args = args.iter().map(|a| a.replace("ROOT", &side.root.to_string_lossy()).replace("IMPORT", import));
        let done = self.command(&side.root).args(args).stdin(Stdio::null()).output()?;
        let printed = format!("{}\n{}\n{}", done.status, String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
        Ok(side.plain(&printed))
    }
}

impl Side {
    fn new(root: PathBuf, program: &Program, seed: u64) -> Fallible<Side> {
        let _ = fs::remove_dir_all(&root);
        for folder in ["machine/inbox", "home", "ws/drawn"] {
            fs::create_dir_all(root.join(folder))?;
        }
        write_maquette(&mut Random::new(seed), &root.join("ws/drawn/botgma"))?;
        for page in fs::read_dir(root.join("ws/drawn/botgma/pages"))? {
            let page = page?.path();
            let mut layers: Value = serde_json::from_slice(&fs::read(&page)?)?;
            name_layers(&mut layers["children"], &page.file_stem().unwrap_or_default().to_string_lossy(), &mut 0);
            fs::write(&page, layers.to_string())?;
        }
        fs::write(root.join("machine/config.json"), json!({"projects": {"drawn": root.join("ws/drawn")}}).to_string())?;
        let mut child = program
            .command(&root)
            .arg("mcp")
            .args(program.mode)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let input = child.stdin.take().ok_or("no input")?;
        let output = BufReader::new(child.stdout.take().ok_or("no output")?);
        Ok(Side { program: program.path.to_string(), root, child, input, output })
    }

    fn answer(&mut self, message: &Value) -> Fallible<String> {
        let sent = message.to_string().replace("ROOT", &self.root.to_string_lossy());
        writeln!(self.input, "{sent}")?;
        let mut line = String::new();
        self.output.read_line(&mut line)?;
        if line.is_empty() {
            return Err(format!("the server stopped ({}) at {}", self.child.wait()?, short(&sent, 0)).into());
        }
        let mut answer: Value = serde_json::from_str(&line).map_err(|e| format!("{e} in {line}"))?;
        for part in answer["result"]["content"].as_array_mut().into_iter().flatten().filter(|p| p["type"] == "image") {
            let bytes = base64::engine::general_purpose::STANDARD.decode(part["data"].as_str().unwrap_or_default())?;
            part["data"] = json!(drawing(&bytes));
        }
        Ok(self.plain(&sorted(&answer).to_string()))
    }

    fn plain(&self, s: &str) -> String {
        without_times(&s.replace(&*self.root.to_string_lossy(), "ROOT").replace(&self.program, "PROGRAM"))
    }

    /// Every file but the locks and the made-up maquette's own images: its path, who can read it, its content.
    fn files(&self) -> Fallible<Vec<(String, String)>> {
        let mut out = vec![];
        let mut folders = vec![self.root.clone()];
        while let Some(folder) = folders.pop() {
            for e in fs::read_dir(folder)? {
                let path = e?.path();
                let name = path.strip_prefix(&self.root)?.to_string_lossy().into_owned();
                if path.is_dir() && !path.is_symlink() {
                    // The smaller copies of images are named after the time of the original.
                    if name != "machine/locks" && name != "machine/thumbs" {
                        folders.push(path);
                    }
                } else {
                    let bytes = fs::read(&path).unwrap_or_default();
                    // An export may be written over `project.md` too.
                    let exported = name.contains("/exports/") || name.contains("/drawing.") || (name.ends_with(".md") && [&b"<svg"[..], b"%PDF", b"RIFF", b"\x89PNG"].iter().any(|start| bytes.starts_with(start)));
                    let text = if exported { drawing(&bytes) } else { serde_json::from_slice::<Value>(&bytes).map_or_else(|_| String::from_utf8_lossy(&bytes).into_owned(), |v| v.to_string()) };
                    let mode = path.symlink_metadata()?.permissions().mode() & 0o777;
                    out.push((name, format!("{mode:o} {}", self.plain(&text))));
                }
            }
        }
        out.sort();
        Ok(out)
    }
}

impl Drop for Side {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What an image or a file of a drawing is, its size; any other file is itself. The two engines
/// draw the same picture (`compare_images` checks it), not the same bytes.
fn drawing(bytes: &[u8]) -> String {
    if let (Ok(kind), Ok(size)) = (imagesize::image_type(bytes), imagesize::blob_size(bytes)) {
        return format!("{kind:?} {}×{}", size.width, size.height);
    }
    let text = String::from_utf8_lossy(bytes);
    if text.starts_with("%PDF-") || text.starts_with("<svg") { text[..4].to_string() } else { text.into_owned() }
}

/// Gives an id to the layers without one: the tools leave none in a maquette.
fn name_layers(list: &mut Value, page: &str, named: &mut usize) {
    for layer in list.as_array_mut().into_iter().flatten() {
        if layer.get("id").is_none() {
            *named += 1;
            layer["id"] = json!(format!("{page}x{named}"));
        }
        if layer.get("children").is_some() {
            name_layers(&mut layer["children"], page, named);
        }
    }
}

/// `v` with the keys of its objects in order: the protocol gives them no meaning.
fn sorted(v: &Value) -> Value {
    match v {
        Value::Array(list) => list.iter().map(sorted).collect(),
        Value::Object(o) => {
            let mut keys: Vec<&String> = o.keys().collect();
            keys.sort();
            Value::Object(keys.into_iter().map(|k| (k.clone(), sorted(&o[k]))).collect())
        }
        _ => v.clone(),
    }
}

/// Sends the messages `next` gives (from the maquette's folder, as the Rust server left it) to both servers, until
/// one is answered differently: how many answers and files differ.
fn compare(servers: &[Program; 2], work: &Path, seed: u64, next: &mut dyn FnMut(&Path, usize) -> Fallible<Option<Value>>) -> Fallible<usize> {
    // Names of one length: places in code that holds a path are compared too.
    let mut rust = Side::new(work.join("rust-"), &servers[0], seed)?;
    let mut blood = Side::new(work.join("blood"), &servers[1], seed)?;
    let maquette = rust.root.join("ws/drawn/botgma");
    let mut i = 0;
    while let Some(mut message) = next(&maquette, i)? {
        if message.get("name").is_some() {
            message = json!({"method": "tools/call", "params": message});
        }
        message["jsonrpc"] = json!("2.0");
        message["id"] = json!(i);
        if std::env::var_os("TRACE").is_some() {
            println!("{message}");
        }
        let (r, b) = (rust.answer(&message)?, blood.answer(&message)?);
        if std::env::var_os("TRACE").is_some_and(|t| t == "2") {
            println!("    {}", short(&r, 0));
        }
        if r != b {
            println!("message {i} {}\n{}", short(&message["params"].to_string(), 0), difference(&r, &b));
            if let Some(folder) = std::env::var_os("KEEP") {
                // The folders as they are, to look into the difference.
                fs::create_dir_all(&folder)?;
                fs::write(Path::new(&folder).join("rust.json"), &r)?;
                fs::write(Path::new(&folder).join("blood.json"), &b)?;
                Command::new("cp").arg("-R").arg(&rust.root).arg(&folder).status()?;
            }
            return Ok(1);
        }
        i += 1;
        // Files changed in one millisecond would be told apart by their order.
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    compare_files(&rust, &blood)
}

/// A web server on this machine: a picture, a text, and nothing at any other address.
fn serve_images() -> Fallible<String> {
    let server = std::net::TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}", server.local_addr()?);
    std::thread::spawn(move || {
        for mut client in server.incoming().flatten() {
            let mut line = String::new();
            let _ = BufReader::new(&client).read_line(&mut line);
            let (status, body) = match line.split(' ').nth(1) {
                Some("/pic.svg") => ("200 OK", "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4\" height=\"4\"/>"),
                Some("/text") => ("200 OK", "a text"),
                _ => ("404 Not Found", "none"),
            };
            let _ = write!(client, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    Ok(address)
}

/// Runs what a user does outside the maquettes with both programs (files in the inbox, imports,
/// images by address, commands of a terminal): how many answers and files differ.
fn compare_commands(programs: &[Program; 2], work: &Path, seed: u64) -> Fallible<usize> {
    let mut rust = Side::new(work.join("rust-"), &programs[0], seed)?;
    let mut blood = Side::new(work.join("blood"), &programs[1], seed)?;
    let mut different = 0;
    // A file dropped in the inbox, long enough ago to be whole.
    let import = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/figma-components.json");
    for side in [&rust, &blood] {
        for (name, bytes) in [("Shop (1).JSON", fs::read(&import)?), ("Empty.json", b"{}".to_vec())] {
            let file = side.root.join("machine/inbox").join(name);
            fs::write(&file, bytes)?;
            fs::File::open(&file)?.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(5))?;
        }
    }
    for side in [&rust, &blood] {
        let done = || side.root.join("machine/inbox/failed/Empty.json").exists() && fs::read_dir(side.root.join("machine/inbox/imported")).is_ok_and(|d| d.count() > 0);
        for _ in 0..100 {
            if done() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        if !done() {
            return Err("the inbox is not imported".into());
        }
    }
    different += compare_files(&rust, &blood)?;
    let web = serve_images()?;
    for (i, message) in ASKED.iter().enumerate() {
        let message = message.replace("WEB", &web).replace("IMPORT", &import.to_string_lossy());
        let message: Value = serde_json::from_str(&message)?;
        let message = json!({"jsonrpc": "2.0", "id": i, "method": "tools/call", "params": message});
        let (r, b) = (rust.answer(&message)?, blood.answer(&message)?);
        if r != b {
            println!("{message}\n{}", difference(&r, &b));
            different += 1;
        }
    }
    for args in COMMANDS {
        let (r, b) = (programs[0].run(&rust, args)?, programs[1].run(&blood, args)?);
        if r != b {
            println!("botgma {}\n{}", args.join(" "), difference(&r, &b));
            different += 1;
        }
    }
    Ok(different + compare_files(&rust, &blood)?)
}

fn compare_files(rust: &Side, blood: &Side) -> Fallible<usize> {
    let (r, b) = (rust.files()?, blood.files()?);
    let mut different = 0;
    for (name, content) in &r {
        match b.iter().find(|(n, _)| n == name) {
            Some((_, other)) if other == content => continue,
            Some((_, other)) => println!("file {name}\n{}", difference(content, other)),
            None => println!("file {name} is missing in Blood"),
        }
        different += 1;
    }
    for (name, _) in b.iter().filter(|(n, _)| !r.iter().any(|(m, _)| m == n)) {
        println!("file {name} is only in Blood");
        different += 1;
    }
    Ok(different)
}

/// A made-up session: each call is about what the maquette holds by then.
struct Session {
    random: Random,
    properties: Value,
    /// What the maquette holds: ids of layers, pages, then names of components, variables, styles.
    layers: Vec<String>,
    screens: Vec<String>,
    pages: Vec<String>,
    names: Vec<String>,
    components: Vec<String>,
    variables: Vec<String>,
    styles: Vec<String>,
}

impl Session {
    fn new(seed: u64) -> Session {
        Session {
            random: Random::new(seed ^ 0x55AA), properties: properties(), layers: vec![], screens: vec![], pages: vec![], names: vec![], components: vec![], variables: vec![], styles: vec![],
        }
    }

    fn read(&mut self, folder: &Path) -> Fallible<()> {
        fn walk(v: &Value, s: &mut Session) {
            let text = |key: &str| v.get(key).and_then(Value::as_str).map(str::to_string);
            s.layers.extend(text("id"));
            s.names.extend(text("name").filter(|n| !n.is_empty()));
            s.components.extend(text("component"));
            for child in v.get("children").and_then(Value::as_array).into_iter().flatten() {
                walk(child, s);
            }
        }
        let m: Value = serde_json::from_slice(&fs::read(folder.join("maquette.json"))?)?;
        for list in [&mut self.layers, &mut self.screens, &mut self.pages, &mut self.names, &mut self.components, &mut self.variables, &mut self.styles] {
            list.clear();
        }
        for page in m["pages"].as_array().into_iter().flatten() {
            let id = page["id"].as_str().unwrap_or_default().to_string();
            let file = folder.join(format!("pages/{id}.json"));
            self.pages.extend([id, page["name"].as_str().unwrap_or_default().to_string()]);
            let Ok(bytes) = fs::read(file) else { continue };
            for layer in serde_json::from_slice::<Value>(&bytes)?["children"].as_array().into_iter().flatten() {
                self.screens.extend(layer["id"].as_str().map(str::to_string));
                walk(layer, self);
            }
        }
        for collection in m["variables"].as_array().into_iter().flatten() {
            self.variables.extend(collection["vars"].as_object().into_iter().flat_map(|o| o.keys().cloned()));
        }
        self.styles.extend(m.pointer("/styles/text").and_then(Value::as_object).into_iter().flat_map(|o| o.keys().cloned()));
        Ok(())
    }

    fn one(&mut self, list: &[String], other: &str) -> Value {
        if list.is_empty() || self.random.one_in(25) { json!(other) } else { json!(list[self.random.below(list.len())]) }
    }

    fn layer(&mut self) -> Value {
        let list = if self.random.one_in(4) { self.screens.clone() } else { self.layers.clone() };
        self.one(&list, "n999")
    }

    fn page(&mut self) -> Value {
        let list = self.pages.clone();
        self.one(&list, "Nowhere")
    }

    fn component(&mut self) -> Value {
        let list = self.components.clone();
        self.one(&list, "Nothing")
    }

    fn name(&mut self) -> Value {
        let list = self.names.clone();
        self.one(&list, "Nobody")
    }

    fn variable(&mut self) -> Value {
        let list = self.variables.clone();
        self.one(&list, "color.none")
    }

    fn style(&mut self) -> Value {
        let list = self.styles.clone();
        self.one(&list, "none")
    }

    fn ids(&mut self) -> Value {
        if self.random.one_in(15) {
            return self.layer();
        }
        (0..1 + self.random.below(3)).map(|_| self.layer()).collect()
    }

    /// A new layer, its ids left to the server but for a few.
    fn node(&mut self) -> Value {
        fn without_ids(v: &mut Value, keep: bool) {
            match v {
                Value::Object(o) => {
                    if !keep {
                        o.remove("id");
                    }
                    o.values_mut().for_each(|v| without_ids(v, keep));
                }
                Value::Array(list) => list.iter_mut().for_each(|v| without_ids(v, keep)),
                _ => {}
            }
        }
        let keep = self.random.one_in(10);
        let depth = self.random.below(3);
        let mut node = Maker { random: &mut self.random, properties: self.properties.clone(), ids: 0 }.layer(depth);
        without_ids(&mut node, keep);
        if self.random.one_in(3) {
            node["name"] = json!(["Home", "Home · empty", "Login", "Home · error", "Card/Title", "Badge"][self.random.below(6)]);
        }
        if self.random.one_in(4)
            && let Some(o) = node.as_object_mut()
        {
            o.remove("type");
        }
        node
    }

    /// Some of the properties of a layer, some to remove.
    fn patch(&mut self, id: Value) -> Value {
        let mut patch = Map::from_iter([("id".to_string(), id)]);
        let kinds = ["any", "shape", "frame", "text", "icon", "image", "path", "line", "instance"];
        for _ in 0..1 + self.random.below(2) {
            let kind = kinds[self.random.below(kinds.len())];
            Maker { random: &mut self.random, properties: self.properties.clone(), ids: 0 }.fill(&mut patch, kind, 6);
        }
        if self.random.one_in(4) {
            let key = ["fill", "name", "layout", "w", "children", "text", "id", "of", "props"][self.random.below(9)];
            patch.insert(key.into(), Value::Null);
        }
        if self.random.one_in(5) {
            let children = (0..self.random.below(3)).map(|_| self.node()).collect();
            patch.insert("children".into(), children);
        }
        if self.random.one_in(5) {
            let (key, value) = [
                ("textt", json!("x")), ("source", json!("src/app.tsx")), ("type", json!("text")), ("text", json!("Bonjour {label}")), ("note", json!("What for. When.")), ("component", json!("Card")),
                ("props", json!({"label": "New", "n": 3})), ("variant", json!({"size": "lg"})), ("of", json!("Card")), ("background", json!("red")), ("onTap", json!("n3")), ("fontSize", json!(12)),
            ][self.random.below(12)].clone();
            patch.insert(key.into(), value);
        }
        Value::Object(patch)
    }

    fn message(&mut self, folder: &Path, i: usize) -> Fallible<Value> {
        self.read(folder)?;
        if i == 0 {
            return Ok(json!({"method": "initialize", "params": {"clientInfo": {"name": self.random.of(&json!(["claude-code", "codex", "some-client", ""]))}}}));
        }
        // The pages made from the maquette's data, in some sessions.
        if i == 1 && self.random.one_in(2) {
            return Ok(json!({"name": "pages", "arguments": {"action": "ensure_standard", "project": "drawn"}}));
        }
        if self.random.one_in(60) {
            return Ok(self.random.of(&json!([
                {"method": "ping"}, {"method": "tools/list"}, {"method": "prompts/list"}, {"method": "resources/list"}, {"method": "nothing"}, {"method": "prompts/get", "params": {"name": "handoff"}},
                {"method": "prompts/get", "params": {"name": "none"}}, {"method": "tools/call"}, {"name": "nothing", "arguments": {}}, {"name": "execute", "arguments": {}},
            ])));
        }
        let (name, mut args) = self.call();
        if i == 1 || !self.random.one_in(6) {
            args["project"] = json!("drawn");
        }
        if self.random.one_in(12)
            && let Some(o) = args.as_object_mut()
            && !o.is_empty()
        {
            let key = o.keys().nth(self.random.below(o.len())).cloned().unwrap_or_default();
            let wrong = self.random.of(&json!([null, true, 0, -1, 2.5, "", "x", "a,b", [], [1], ["a"], {}, {"a": 1}]));
            if self.random.one_in(2) { o.remove(&key); } else { o.insert(key, wrong); }
        }
        Ok(json!({"name": name, "arguments": args}))
    }

    /// Some code for code mode, that calls operations or tries the sandbox.
    fn code(&mut self, folder: &Path) -> Fallible<Value> {
        self.read(folder)?;
        if self.random.one_in(8) {
            return Ok(json!({"name": "search", "arguments": {"code": SEARCHES[self.random.below(SEARCHES.len())]}}));
        }
        let code = CODE[self.random.below(CODE.len())];
        let calls: Vec<String> = (0..1 + self.random.below(3)).map(|_| {
            let (name, mut args) = self.call();
            args["project"] = json!("drawn");
            format!("() => botgma.{name}({args})")
        }).collect();
        Ok(json!({"name": "execute", "arguments": {"code": code.replace("CALLS", &calls.join(", "))}}))
    }

    /// `args` with some of `more`, each about one time in three.
    fn with(&mut self, mut args: Value, more: &[(&str, Value)]) -> Value {
        for (key, value) in more {
            if self.random.one_in(3) {
                args[*key] = value.clone();
            }
        }
        args
    }

    fn call(&mut self) -> (&'static str, Value) {
        let number = json!(self.random.below(6));
        let small = json!(self.random.below(400) as f64 / 2.0);
        let text = json!(self.random.text(8));
        let scale = self.random.of(&json!([0.5, 0.31, 2, 0.05]));
        let (layer, page, name) = (self.layer(), self.page(), self.name());
        match self.random.below(72) {
            0..=4 => {
                let json = self.random.one_in(5);
                let args = match self.random.below(5) {
                    0 => json!({"page": self.random.of(&json!(["Design system", "Icons", "Inspiration"]))}),
                    1 | 2 => json!({"id": layer}),
                    _ => json!({"page": page}),
                };
                let format = if json { "json" } else { "outline" };
                ("get_tree", self.with(args, &[("depth", number), ("props", json!(true)), ("format", json!(format))]))
            }
            5..=8 => {
                let of = self.component();
                let ty = self.random.of(&json!(["text", "frame", "component", "instance", "icon"]));
                ("find", self.with(json!({}), &[("name", name), ("text", json!("e")), ("of", of), ("type", ty), ("within", layer), ("page", page), ("limit", number), ("source", json!("app"))]))
            }
            9..=15 => {
                let nodes: Value = (0..1 + self.random.below(2)).map(|_| self.node()).collect();
                ("add", self.with(json!({"nodes": nodes}), &[("parent", layer), ("page", page), ("index", number)]))
            }
            16..=23 => {
                let updates: Value = (0..1 + self.random.below(4)).map(|_| { let id = self.layer(); self.patch(id) }).collect();
                ("update", self.with(json!({"updates": updates}), &[("outline", json!(true)), ("render", json!(true))]))
            }
            24 | 25 => ("delete", json!({"ids": self.ids()})),
            26 | 27 => {
                let ids = self.ids();
                ("move", self.with(json!({"ids": ids}), &[("parent", layer.clone()), ("parent", page), ("index", number)]))
            }
            28 | 29 => {
                let ids = self.ids();
                ("duplicate", self.with(json!({"ids": ids}), &[("parent", layer), ("dx", small.clone()), ("dy", small)]))
            }
            30..=34 => ("variables", self.variables_call()),
            35 | 36 => {
                let values = self.properties["text"].clone();
                let size = self.random.of(&values["size"]);
                let weight = self.random.of(&values["weight"]);
                let style = self.style();
                let patch = self.random.of(&json!([null, {"size": size, "weight": weight}, {"tablet": {"size": size}, "lineHeight": null}, {"font": "Nope"}, {"sizee": 3}, 4, {"tablet": null}]));
                let key = if self.random.one_in(3) { "caption".to_string() } else { style.as_str().unwrap_or_default().to_string() };
                ("styles", if self.random.one_in(3) { json!({}) } else { json!({"text": {key: patch}}) })
            }
            37..=42 => {
                let action = self.random.of(&json!(["list", "list", "create", "create", "states", "arrange", "detach"]));
                let component = if self.random.one_in(3) { json!("Fresh") } else { self.component() };
                let variant = self.random.of(&json!([{"size": "xl"}, {"state": "hover"}, {"state": "disabled", "size": "sm"}, {}]));
                let props = self.random.of(&json!([{"label": "Go"}, {"show": true, "label": "x"}, {}]));
                ("components", self.with(json!({"action": action, "id": layer}), &[("name", component.clone()), ("name", component), ("variant", variant), ("props", props), ("description", json!("For a choice. When there are two.")), ("page", page)]))
            }
            43 => {
                let query = self.random.of(&json!(["search", "arrow", "Arrow right", "user, bell", "zzz", "", "del", "close", "fermer"]));
                ("icons", self.with(json!({"query": query}), &[("limit", number)]))
            }
            44 => {
                let query = self.random.of(&json!(["helv", "Georgia", "zzz", "a"]));
                ("fonts", self.with(json!({"action": "list"}), &[("query", query)]))
            }
            45 | 46 => {
                let action = self.random.of(&json!(["undo", "undo", "redo"]));
                ("history", self.with(json!({"action": action}), &[("steps", number)]))
            }
            47 | 48 => {
                let action = self.random.of(&json!(["list", "create", "create", "switch", "describe"]));
                let from = json!(self.random.below(3));
                ("versions", self.with(json!({"action": action, "description": "Another *take* on it"}), &[("id", number.clone()), ("id", number), ("from", from)]))
            }
            49 | 50 => {
                let action = self.random.of(&json!(["list", "start", "resolve", "add", "add", "update", "reply"]));
                let note = json!([format!("a{}", 1 + self.random.below(5))]);
                let mut args = self.with(json!({"action": action, "text": text}), &[("page", page), ("x", small.clone()), ("y", small)]);
                let add = action == "add";
                if !add { args["ids"] = note; } else if self.random.one_in(2) { args["id"] = layer; }
                ("annotations", args)
            }
            51 => ("audit", json!({})),
            52 => ("show", self.with(json!({}), &[("id", layer), ("page", page), ("mode", json!("dark"))])),
            53 => ("selection", json!({})),
            54 => {
                let topic = self.random.of(&json!(["node", "variables, brief", "all", "shadow", "zz", "", "ICON", "layout"]));
                ("reference", self.with(json!({}), &[("topic", topic.clone()), ("topic", topic)]))
            }
            55 => {
                let skill = self.random.of(&json!(["botgma", "handoff", "nope", "Botgma-Figma"]));
                ("skills", self.random.of(&json!([{"action": "list"}, {}, {"action": "read", "name": skill}, {"action": "read"}, {"action": "nope"}])))
            }
            56 | 57 => {
                let doc = self.random.of(&json!(["project.md", "research", "notes/a.md", "../x", "project"]));
                let section = self.random.of(&json!(["Goal", "Decisions", "New one"]));
                let action = self.random.of(&json!(["files", "files", "write", "write", "get", "add", "set", "remove"]));
                let references = self.random.of(&json!([[{"src": "asset:pic.svg", "note": "N", "tag": "t"}], null, [{"src": "asset:none.png"}], [{"note": "no image"}], "x"]));
                ("brief", self.with(json!({"action": action, "text": text, "references": references}), &[("name", doc.clone()), ("name", doc), ("section", section), ("append", json!(true)), ("ids", json!(["r1"]))]))
            }
            58 => {
                let action = self.random.of(&json!(["list", "create", "rename", "delete", "set_background", "set_modes", "set_device", "ensure_standard", "reorganize"]));
                let kind = self.random.of(&json!(["mobile", "tablet", "desktop", "components", "canvas", "x"]));
                let modes = self.random.of(&json!([{"Theme": "dark"}, {"Theme": "nope"}, {}, {"Nope": "x"}]));
                ("pages", self.with(json!({"action": action, "page": page, "name": "Fresh page", "background": "#eee", "modes": modes}), &[("kind", kind), ("w", json!(800)), ("h", json!(600.5)), ("w", json!(0))]))
            }
            59..=62 => {
                let format = self.random.of(&json!(["jsx", "html", "html", "react", "x"]));
                ("code", self.with(json!({"id": layer}), &[("format", format), ("responsive", json!(false))]))
            }
            63 | 64 => {
                let format = self.random.of(&json!(["tailwind", "css", "json", "tw3"]));
                let path = self.random.of(&json!(["ROOT/home/out", "ROOT/home/out/theme.css", "ROOT/ws/drawn/botgma/exports/../project.md", "ROOT/ws/drawn/botgma/exports/mine.css", "ROOT/ws", ""]));
                ("export_tokens", self.with(json!({}), &[("format", format), ("path", path.clone()), ("path", path), ("overwrite", json!(true))]))
            }
            65..=68 => {
                let what = self.random.of(&json!([{"id": layer.clone()}, {"id": layer}, {"page": page}, {}]));
                let mode = self.random.of(&json!(["dark", "Light", "nope"]));
                ("render", self.with(what, &[("scale", scale), ("scale", json!(1)), ("mode", mode), ("background", json!("#fff")), ("force", json!(true))]))
            }
            69 | 70 => {
                let what = self.random.of(&json!([{"id": layer.clone(), "scale": scale}, {"id": layer, "scale": 1}, {"page": page, "scale": scale}]));
                let format = self.random.of(&json!(["png", "webp", "svg", "pdf", "PNG", "gif"]));
                let path = self.random.of(&json!(["ROOT/home/out/drawing.PNG", "ROOT/ws/drawn/botgma/exports/mine.svg", "ROOT/ws/drawn/botgma/project.md", "ROOT/home/drawing.pdf", ""]));
                ("export", self.with(what, &[("format", format), ("path", path.clone()), ("path", path), ("overwrite", json!(true)), ("mode", json!("dark"))]))
            }
            _ => ("projects", {
                let folder = self.random.of(&json!(["ROOT/ws/other", "ROOT/home/app", "", "relative"]));
                let action = self.random.of(&json!(["list", "create", "open", "rename", "duplicate"]));
                self.with(json!({"action": action, "name": "Other one"}), &[("folder", folder)])
            }),
        }
    }

    fn variables_call(&mut self) -> Value {
        let (one, two) = (self.variable(), self.variable());
        let collection = self.random.of(&json!(["Theme", "Base", "Responsive", "theme", "Fresh"]));
        match self.random.below(8) {
            0 | 1 => json!({"action": "get"}),
            2 => json!({"action": "rename", "name": one, "to": self.random.of(&json!([two, "color.fresh", "", "a b"]))}),
            3 => {
                let args = self.random.of(&json!([{"names": [one, two]}, {"name": one}, {"collection": collection}, {}]));
                let mut args = args;
                args["action"] = json!("delete");
                args
            }
            _ => {
                let value = self.random.of(&json!([
                    "#123", "$color.bg", {"light": "#fff", "dark": "$ink"}, {"nope": 3}, null, 12, {"mobile": 1, "desktop": 3}, "$missing", true, "0 1 2 0 #000", [1], {"light": null}, "oklch(0.7 0.1 200)", "$color.bg/50",
                ]));
                let mut vars = Map::new();
                let fresh = self.random.of(&json!(["color.new", "space.4", "radius.lg", "x y", "shadow.lg", "font.sans"]));
                let key = if self.random.one_in(2) { one } else { fresh };
                vars.insert(key.as_str().unwrap_or_default().into(), value);
                let modes = self.random.of(&json!([["light", "dark"], ["a", "b"], ["dark"], [], "light"]));
                self.with(json!({"action": "set", "collection": collection, "vars": vars}), &[("modes", modes)])
            }
        }
    }
}
