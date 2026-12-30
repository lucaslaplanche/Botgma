//! Asks what the app asks of the Rust engine and of the Blood one (`blood-engine/`), each on its
//! own copy of the same made-up maquettes, and compares their answers:
//!
//!     compare_app <blood engine> <resources> random <count> [first seed]
//!     compare_app <blood engine> <resources> maquette <folder>
//!
//! `random` makes up projects and a session per seed: the routes of the page, its commands and the
//! live events in between. `maquette` asks every page of a maquette, in each of its modes. Images
//! are compared by kind and size (`compare_images` compares their pixels). `TRACE=1` prints each
//! demand.
mod commands;
#[path = "../made_up/mod.rs"]
mod made_up;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use botgma_core::store::Store;
use botgma_core::{text, viewer};
use made_up::{Fallible, Random, difference, without_times, write_maquette};
use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, SystemTime};

fn main() -> Fallible<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "answer") {
        return answer_lines();
    }
    let [engine, resources, what, subject, rest @ ..] = args.as_slice() else {
        return Err("usage: compare_app <blood engine> <resources> random <count> [first seed] | maquette <folder>".into());
    };
    let work = std::env::temp_dir().canonicalize()?.join(format!("compare-app-{}", std::process::id()));
    let (mut asked, mut different) = (0, 0);
    let mut session = |label: &str, make: &dyn Fn(&Path) -> Fallible<()>, next: &mut dyn FnMut(&Both) -> Option<Value>| -> Fallible<()> {
        let _ = fs::remove_dir_all(&work);
        let mut both = Both { sides: [Side::open(work.join("rust/files"), make, None)?, Side::open(work.join("blood/files"), make, Some((engine, resources)))?] };
        while let Some(demand) = next(&both) {
            if std::env::var_os("TRACE").is_some() {
                println!("{demand}");
            }
            let [rust, blood] = &mut both.sides;
            let (r, b) = (rust.ask(&demand)?, blood.ask(&demand)?);
            asked += 1;
            // A panic of the Rust engine is an error; the Blood one says which.
            if r != b && !(r.contains("(internal error)") && b.starts_with("500")) {
                different += 1;
                println!("{label}: {demand}\n{}", difference(&r, &b));
            }
        }
        Ok(())
    };
    match what.as_str() {
        "random" => {
            let first: u64 = rest.first().map_or(Ok(1), |s| s.parse())?;
            for seed in first..first + subject.parse::<u64>()? {
                let mut steps = Session { random: Random::new(seed ^ 0xA99), left: 60 };
                session(&format!("seed {seed}"), &|root| projects(&mut Random::new(seed), root), &mut |both| steps.next(both))?;
            }
        }
        "maquette" => {
            let folder = Path::new(subject);
            let mut demands: Vec<Value> = vec![];
            let maquette: Value = serde_json::from_str(&fs::read_to_string(folder.join("maquette.json"))?)?;
            for page in maquette["pages"].as_array().into_iter().flatten().filter_map(|p| p["id"].as_str()) {
                demands.extend(["", "light", "dark"].map(|mode| get(&format!("api/page?project=shown&page={page}&mode={mode}"))));
                demands.push(get(&format!("api/thumb?project=shown&page={page}")));
            }
            demands.extend(["api/projects", "api/thumb?project=shown", "api/search?project=shown", "api/versions?project=shown", "api/annotations?project=shown", "api/start?project=shown", "fonts.css"].map(get));
            demands.reverse();
            session("maquette", &|root| copy_folder(folder, &root.join("ws/shown")), &mut |_| demands.pop())?;
        }
        other => return Err(format!("unknown mode '{other}'").into()),
    }
    let _ = fs::remove_dir_all(&work);
    println!("{asked} answers compared, {different} differ");
    if different > 0 { Err("the engines differ".into()) } else { Ok(()) }
}

fn get(route: &str) -> Value {
    json!(["request", "GET", format!("app://main/{route}")])
}

struct Both {
    sides: [Side; 2],
}

/// An engine and its folder.
struct Side {
    root: PathBuf,
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    /// The notes of its last answer about notes: their times differ from one engine to the other.
    notes: Value,
    /// The fingerprints of the parts of the last page it gave.
    parts: Vec<String>,
}

impl Side {
    /// The Blood engine and its resources, or this program as the Rust one.
    fn open(root: PathBuf, make: &dyn Fn(&Path) -> Fallible<()>, blood: Option<(&str, &str)>) -> Fallible<Side> {
        let (data, projects) = (root.join("data"), root.join("ws"));
        fs::create_dir_all(data.join("fonts"))?;
        fs::create_dir_all(&projects)?;
        make(&root)?;
        let mut command = match blood {
            Some((engine, resources)) => {
                let mut c = Command::new(engine);
                c.arg("app").args([&data, &projects]).arg(resources);
                c
            }
            None => {
                let mut c = Command::new(std::env::current_exe()?);
                c.arg("answer");
                c
            }
        };
        let mut child = command.env("BOTGMA_DATA", &data).env("BOTGMA_WORKSPACE", &projects).env("HOME", &root).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let input = child.stdin.take().ok_or("no input")?;
        let output = BufReader::new(child.stdout.take().ok_or("no output")?);
        Ok(Side { root, child, input, output, notes: Value::Null, parts: vec![] })
    }

    /// The answer to a demand, ready to compare.
    fn ask(&mut self, demand: &Value) -> Fallible<String> {
        let demand = self.filled(demand);
        if demand[0] == "write" {
            let path = PathBuf::from(demand[1].as_str().unwrap_or_default());
            fs::create_dir_all(path.parent().ok_or("a file is in a folder")?)?;
            fs::write(path, demand[2].as_str().unwrap_or_default())?;
            return Ok(String::new());
        }
        writeln!(self.input, "{demand}")?;
        let mut line = String::new();
        if self.output.read_line(&mut line)? == 0 {
            return Ok("stopped".into());
        }
        if demand[0] == "inbox" {
            return Ok(String::new());
        }
        let answer: Value = serde_json::from_str(&line)?;
        if demand[0] == "events" {
            return Ok(self.plain(&answer.to_string()));
        }
        let mut out = format!("{}\n{}", answer["status"], answer["headers"]);
        for part in answer["parts"].as_array().into_iter().flatten() {
            let (name, body) = (part[0].as_str().unwrap_or_default(), STANDARD.decode(part[1].as_str().unwrap_or_default()).unwrap_or_default());
            // Why an argument is refused is each engine's own words.
            let body = match body.windows(6).position(|w| w == b": bad ") {
                Some(at) if name == "text/plain" => body.into_iter().take(at + 6).collect(),
                _ => body,
            };
            out += &format!("\n{name}\n{}", if name.contains("json") { self.kept(&String::from_utf8_lossy(&body))? } else { shown(&body) });
        }
        Ok(self.plain(&out))
    }

    /// The JSON of an answer, its keys in order; what the next demands need of it is kept.
    fn kept(&mut self, body: &str) -> Fallible<String> {
        let v: Value = serde_json::from_str(body)?;
        if let Some(parts) = v["parts"].as_array() {
            self.parts = parts.iter().filter_map(|p| p["hash"].as_str().map(str::to_string)).collect();
        }
        if !v["annotations"].is_null() {
            self.notes = v["annotations"].clone();
        }
        Ok(v.to_string())
    }

    fn plain(&self, s: &str) -> String {
        let s = without_times(&s.replace(&*self.root.to_string_lossy(), "ROOT"));
        // The nonce of a page is drawn at random.
        match s.split_once("'nonce-").and_then(|(_, rest)| rest.split_once('\'')) {
            Some((nonce, _)) => s.replace(nonce, "NONCE"),
            None => s,
        }
    }

    /// `v` with this side's folder, and `{"@": pointer}` as that value of its last notes.
    fn filled(&self, v: &Value) -> Value {
        match v {
            Value::String(s) => json!(s.replace("ROOT", &self.root.to_string_lossy()).replace("PARTS", &self.parts.iter().step_by(2).cloned().collect::<Vec<_>>().join(","))),
            Value::Array(list) => list.iter().map(|v| self.filled(v)).collect(),
            Value::Object(o) => match o.get("@").and_then(Value::as_str) {
                Some(pointer) => self.notes.pointer(pointer).cloned().unwrap_or(Value::Null),
                None => o.iter().map(|(k, v)| (k.clone(), self.filled(v))).collect(),
            },
            _ => v.clone(),
        }
    }
}

impl Drop for Side {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A body to compare: a text as it is; the kind and the size of an image and of a PDF.
fn shown(body: &[u8]) -> String {
    match body {
        [0x89, b'P', b'N', b'G', ..] if body.len() > 24 => format!("png {:?}", &body[16..24]),
        [b'R', b'I', b'F', b'F', ..] => "webp".into(),
        [b'%', b'P', b'D', b'F', ..] => "pdf".into(),
        // An export's size: each engine writes its shapes its own way (`compare_images` draws them).
        _ if body.starts_with(b"<svg") => {
            let head = String::from_utf8_lossy(body).split('>').next().unwrap_or_default().to_string();
            let size = |name: &str| head.split_once(&format!(" {name}=\"")).and_then(|(_, rest)| rest.split_once('"')).map(|(size, _)| size.to_string()).unwrap_or_default();
            format!("svg {}×{}", size("width"), size("height"))
        }
        _ => match std::str::from_utf8(body) {
            Ok(text) => text.into(),
            Err(_) => format!("{} bytes", body.len()),
        },
    }
}

/// Makes the projects of a session, their files dated so that both engines list them alike.
fn projects(random: &mut Random, root: &Path) -> Fallible<()> {
    let ws = root.join("ws");
    // A folder with its maquette in `botgma/`, one of the older layout, and one with a name to escape.
    let folders = [root.join("code/shop app/botgma"), ws.join("older"), ws.join("été 2")];
    for (i, folder) in folders.iter().enumerate() {
        write_maquette(random, folder)?;
        let path = folder.join("maquette.json");
        let mut maquette: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
        maquette["name"] = json!(["Shop: app/1", "Older", "drawn"][i]);
        let mut id = 20;
        for (kind, name) in [("design-system", "Design system"), ("icons", "Icons"), ("inspiration", "Inspiration")] {
            if random.one_in(3) {
                continue;
            }
            id += 1;
            fs::write(folder.join(format!("pages/p{id}.json")), r#"{"children": []}"#)?;
            let at = random.below(3);
            maquette["pages"].as_array_mut().ok_or("no pages")?.insert(at, json!({"id": format!("p{id}"), "name": name, "kind": kind}));
        }
        for page in maquette["pages"].as_array_mut().into_iter().flatten() {
            if random.one_in(4) {
                page["background"] = json!("#fafafa");
            }
        }
        if random.one_in(3) {
            // Modes that change nothing.
            maquette["variables"].as_array_mut().ok_or("no variables")?.push(json!({"name": "Same", "modes": ["one", "two"], "vars": {"a.b": {"one": 1, "two": 1}}}));
        }
        fs::write(&path, maquette.to_string())?;
        sections(random, folder)?;
        fs::write(folder.join("assets/a#1 b.png"), png(900, 40)?)?;
        fs::write(folder.join("assets/broken.png"), "not an image")?;
        let made = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + i as u64 * 100);
        date(folder, made)?;
    }
    fs::write(root.join("data/config.json"), json!({"projects": {"shop-app": root.join("code/shop app")}}).to_string())?;
    // A git repository, on a branch or on none.
    let git = root.join("code/.git");
    fs::create_dir_all(git.join("objects"))?;
    fs::create_dir_all(git.join("refs/heads"))?;
    fs::write(git.join("HEAD"), if random.one_in(3) { format!("{}\n", "a".repeat(40)) } else { "ref: refs/heads/lucas/try\n".into() })?;
    let remotes = json!(["https://github.com/o/r.git", "git@github.com:o/r.git", "https://user:x@GitHub.com/o/r", "https://gitlab.com/github.com/r", "ssh://git@github.com:22/o/r"]);
    let remote = random.of(&remotes);
    fs::write(git.join("config"), format!("[core]\n\trepositoryformatversion = 0\n\tbare = false\n[remote \"other\"]\n\turl = https://example.com/x\n[remote \"origin\"]\n\turl = {}\n", remote.as_str().unwrap_or_default()))?;
    Ok(())
}

/// Puts layers of the device pages in sections, hides some and names them.
fn sections(random: &mut Random, folder: &Path) -> Fallible<()> {
    let names = json!(["Screens", "Écrans", "Sign in", "", "Auth <2>"]);
    for id in ["p2", "p3", "p4"] {
        let path = folder.join(format!("pages/{id}.json"));
        let mut page: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
        let layers = page["children"].as_array_mut().ok_or("a page has layers")?;
        for i in (0..layers.len()).rev() {
            if random.one_in(2) {
                layers[i]["name"] = json!(format!("Layer {i}"));
            }
            if random.one_in(8) {
                layers[i]["visible"] = json!(false);
            }
            if random.one_in(4) {
                let inside: Vec<Value> = layers.drain(i..).collect();
                layers.push(json!({"id": format!("s{id}-{i}"), "type": "section", "name": random.of(&names), "children": inside}));
            }
        }
        fs::write(path, page.to_string())?;
    }
    Ok(())
}

/// A PNG of gray noise: a smaller copy must weigh less than it, or the original is served.
fn png(w: u32, h: u32) -> Fallible<Vec<u8>> {
    let mut picture = resvg::tiny_skia::Pixmap::new(w, h).ok_or("no pixels")?;
    let mut noise = Random::new(1);
    for pixel in picture.data_mut().chunks_mut(4) {
        let gray = noise.below(256) as u8;
        pixel.copy_from_slice(&[gray, gray, gray, 255]);
    }
    Ok(picture.encode_png()?)
}

/// Dates everything in `folder`, and itself.
fn date(folder: &Path, at: SystemTime) -> Fallible<()> {
    for entry in fs::read_dir(folder)?.flatten() {
        if entry.path().is_dir() { date(&entry.path(), at)? } else { fs::File::open(entry.path())?.set_modified(at)? }
    }
    Ok(fs::File::open(folder)?.set_modified(at)?)
}

fn copy_folder(from: &Path, to: &Path) -> Fallible<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)?.flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Makes up what the app asks, one demand after the other.
struct Session {
    random: Random,
    left: usize,
}

impl Session {
    fn next(&mut self, both: &Both) -> Option<Value> {
        self.left = self.left.checked_sub(1)?;
        let r = &mut self.random;
        // The project of a route is percent-encoded, an id or a name.
        let projects = json!(["shop-app", "shop-app", "older", "older", "%C3%A9t%C3%A9%202", "Shop:%20app/1", "nope", "..%2Fx"]);
        let project = r.of(&projects);
        let project = project.as_str().unwrap_or_default().to_string();
        let ids = json!(["shop-app", "older", "été 2", "shop-app", "older", "nope", 3]);
        let id = r.of(&ids);
        let pages = json!(["", "p1", "p2", "p3", "p4", "p21", "p22", "p23", "Mobile", "nope"]);
        let page = r.of(&pages);
        let page = page.as_str().unwrap_or_default().to_string();
        // Notes are read before a command that names one.
        let notes = both.sides[0].notes.as_array().map_or(0, Vec::len);
        let note = r.below(notes.max(1));
        let note_id = json!({"@": format!("/{note}/id")});
        let layers = json!(["n1", "n5", "n12", "n30", "n12/n3", "n60", "nope", "sp2-1", "sp3-4"]);
        let layer = r.of(&layers);
        let text = r.text(4);
        let version = r.below(4);
        Some(match r.below(40) {
            0 => get(""),
            1 | 2 => get("api/projects"),
            3..=8 => {
                let modes = json!(["", "&mode=dark", "&mode=light", "&mode=Dark", "&mode=nope", "&have=PARTS", "&mode=dark&have=PARTS"]);
                let page = if page.is_empty() { page } else { format!("&page={page}") };
                get(&format!("api/page?project={project}{page}{}", r.of(&modes).as_str().unwrap_or_default()))
            }
            9 => get(&format!("api/search?project={project}")),
            10 => get(&format!("api/thumb?v=1&project={project}{}", if page.is_empty() { page } else { format!("&page={page}") })),
            11 => get(&format!("api/start?project={project}")),
            12 => get(&format!("api/versions?project={project}")),
            13..=16 => get(&format!("api/annotations?project={project}")),
            17 => {
                let files = json!(["pic.svg", "a%231%20b.png?w=256", "a%231%20b.png?w=1024", "a%231%20b.png", "a%231%20b.png?w=300", "broken.png?w=256", "no.png", "..%2Fmaquette.json", ".x", "pic.svg?w=256", "a%231%20b.png?w=x"]);
                get(&format!("assets/{project}/{}", r.of(&files).as_str().unwrap_or_default()))
            }
            18 => {
                let odd = json!(["fonts.css", "ui/fonts/JetBrainsMono-Bold.woff2", "ui/fonts/no.woff2", "ui/fonts/..%2Fviewer.html", "fonts/no.ttf", "fonts/..%2Fconfig.json", "api", "api/nope?project=older", "api/page", "x/y/z/t", "api/projects#p1", "%zz", "api/page?project", "//api/projects", "api//projects"]);
                get(r.of(&odd).as_str().unwrap_or_default())
            }
            19 => json!(["request", "POST", "app://main/api/projects"]),
            20..=23 => {
                let on = json!([{}, {"x": 40, "y": 60.5}, {"x": 500, "y": 900}, {"node": layer}, {"node": layer, "nodeName": "Shown", "x": 1, "y": 2}, {"page": null}]);
                let mut args = json!({"project": id, "text": text, "page": if r.one_in(5) { Value::Null } else { json!(page) }});
                for (k, v) in r.of(&on).as_object().into_iter().flatten() {
                    args[k] = v.clone();
                }
                json!(["call", "add_annotation", args])
            }
            24 => json!(["call", "reply_annotation", {"project": id, "id": note_id, "text": text}]),
            25 => {
                let name = r.of(&json!(["update_reply", "remove_reply"]));
                json!(["call", name, {"project": id, "id": note_id, "created": {"@": format!("/{note}/replies/0/created")}, "text": text}])
            }
            26 => json!(["call", "restore_reply", {"project": id, "id": note_id, "reply": {"@": format!("/{note}/replies/0")}}]),
            27 => json!(["call", "update_annotation", {"project": id, "id": note_id, "text": text}]),
            28 => json!(["call", "remove_annotations", {"project": id, "ids": [note_id]}]),
            29 => json!(["call", "restore_annotations", {"project": id, "notes": [{"@": format!("/{note}")}]}]),
            30 => json!(["call", "create_version", {"project": id, "from": version, "description": text}]),
            31 | 32 => {
                let name = r.of(&json!(["switch_version", "switch_version", "describe_version", "set_default_version", "delete_version"]));
                json!(["call", name, {"project": id, "id": version, "description": text}])
            }
            33 | 34 => {
                let format = r.of(&json!(["png", "svg", "webp", "pdf", "gif"]));
                let name = r.of(&json!(["save_export", "copy_export"]));
                json!(["call", name, {"project": id, "id": layer, "format": format, "mode": r.of(&json!([null, "dark", "light"]))}])
            }
            35 => json!(["call", "save_tokens", {"project": id, "format": r.of(&json!(["css", "json", "tailwind", "nope"]))}]),
            36 => json!(["call", "show_project", {"project": id, "page": page}]),
            37 => {
                let other = json!([
                    ["call", "set_selection", {"selection": {"id": "n1", "project": "older"}}],
                    ["call", "set_selection", {}],
                    ["call", "open_doc", {"project": id, "name": "project.md"}],
                    ["call", "open_doc", {"project": id, "name": "../x"}],
                    ["call", "open_folder", {"path": "ROOT/code/shop app"}],
                    ["call", "open_folder", {"path": "ROOT/new one"}],
                    ["call", "open_folder", {"path": "/System/x"}],
                    ["call", "delete_project", {"project": id}],
                    ["call", "delete_project", {}],
                    ["call", "add_references", {"project": id, "paths": ["ROOT/ws/older/assets/a#1 b.png", "ROOT/no.png"]}],
                    ["call", "add_references", {"project": id, "paths": ["ROOT/no.png"]}],
                    ["call", "import_file", {"path": "ROOT/no.fig"}],
                    ["call", "nope", {}],
                    ["call", "reopen_annotation", {"project": id, "id": "a1"}]
                ]);
                r.of(&other)
            }
            38 => {
                let files = json!([
                    ["write", "ROOT/ws/older/project.md", text],
                    ["write", "ROOT/data/state.json", "{\"show\": {\"project\": \"older\", \"t\": 5}, \"agent\": {\"name\": \"Claude\", \"tool\": \"add\", \"t\": 7}}"],
                    ["write", "ROOT/data/state.json", "{\"show\": {\"project\": \"older\", \"t\": 6}}"],
                    ["write", "ROOT/code/shop app/botgma/pages/p3.json", "{\"children\": [{\"id\": \"n900\", \"type\": \"frame\", \"name\": \"New\", \"w\": 300, \"h\": 200, \"fill\": \"$color.bg\"}]}"]
                ]);
                r.of(&files)
            }
            _ => json!(["events"]),
        })
    }
}

// ---------------------------------------------------------------------------------------------
// The Rust side

/// What the engine answers: a status (200, or an HTTP error), response headers, and named bodies (a
/// route's content type, a file's name, a clipboard entry's MIME type).
struct Answer {
    status: u16,
    headers: Vec<String>,
    parts: Vec<(String, Vec<u8>)>,
}

impl Answer {
    fn files(parts: Vec<(String, Vec<u8>)>) -> Answer {
        Answer { status: 200, headers: vec![], parts }
    }

    fn json(value: &Value) -> Answer {
        Answer::files(vec![("application/json".into(), value.to_string().into_bytes())])
    }

    /// An error or a panic of `work` as an answer (`what` names it), as the app has them.
    fn of(what: &str, work: impl FnOnce() -> Result<Answer, String>) -> Answer {
        let done = catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err(format!("{what} failed (internal error)")));
        done.unwrap_or_else(|e| Answer { status: 500, ..Answer::files(vec![("text/plain".into(), e.into_bytes())]) })
    }

    fn line(&self) -> Value {
        let parts: Vec<Value> = self.parts.iter().map(|(name, body)| json!([name, STANDARD.encode(body)])).collect();
        json!({"status": self.status, "headers": self.headers, "parts": parts})
    }
}

/// A request of the page (`app://main/…`).
fn request(store: &Store, method: &str, url: &str) -> Answer {
    let target = url.strip_prefix("app://main").unwrap_or("/");
    let target = target.split('#').next().unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let path = if path.is_empty() { "/" } else { path };
    let r = viewer::handle(store, &viewer::Request { method, path, query });
    Answer {
        status: r.status,
        headers: r.headers.iter().map(|(name, value)| format!("{name}: {value}")).collect(),
        parts: vec![(r.content_type.to_string(), r.body)],
    }
}

/// Answers the lines of the standard input as `botgma app` does.
fn answer_lines() -> Fallible<()> {
    let store = Store::open(botgma_core::data_dir());
    text::init(&store.font_dirs());
    let mut changes = viewer::Changes::new(&store);
    let mut out = std::io::stdout().lock();
    for asked in std::io::stdin().lock().lines() {
        let asked: Value = serde_json::from_str(&asked?)?;
        let text = |i: usize| asked[i].as_str().unwrap_or_default().to_string();
        let answer = match asked[0].as_str() {
            Some("request") => Answer::of("the request", || Ok(request(&store, &text(1), &text(2)))).line(),
            Some("call") => Answer::of(&text(1), || commands::run(&store, &text(1), &asked[2])).line(),
            Some("events") => changes.poll(&store).into_iter().map(|e| json!({"kind": "event", "name": e.name, "data": e.data})).collect(),
            _ => {
                viewer::import_inbox(&store);
                json!("")
            }
        };
        writeln!(out, "{answer}")?;
        out.flush()?;
    }
    Ok(())
}
