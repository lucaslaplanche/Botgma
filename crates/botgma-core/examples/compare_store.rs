//! Gives the same commands to the Rust store and to the Blood one (`blood-engine/`), each in a
//! folder of its own, and compares their answers, then the files they leave:
//!
//!     compare_store <blood engine> scripts <folder>
//!     compare_store <blood engine> random <count> [first seed]
//!     compare_store <blood engine> together <changes>
//!     compare_store <blood engine> time <maquette folder> [runs]
//!
//! `scripts` runs the scripts of a folder (`*.jsonl`, a command a line) and writes what the Rust
//! store does beside each (`*.expected`): the tests of the Blood engine expect it. `random` makes
//! up a script per seed. `together` has both stores change one maquette at the same time. `time`
//! times both on a copy of a maquette (in a release build).
//!
//! `TRACE=1` prints each command. In a script, `ROOT` is the folder of the store, `"as"` names an answer, and `{"@": "name/ok/id"}`
//! is a value of the answer so named; times are not compared.
use botgma_core::{annotations, annotations::Author, find, project_docs, store::{Project, Store}, versions};
use serde_json::{Value, json};
use std::{collections::HashMap, fs, io::{BufRead, BufReader, Write}, path::{Path, PathBuf}, process::{Child, ChildStdin, ChildStdout, Command, Stdio}};

type Fallible<T> = Result<T, Box<dyn std::error::Error>>;

fn main() -> Fallible<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str);
    let (Some(engine), Some(what), Some(subject)) = (arg(0), arg(1), arg(2)) else {
        return Err("usage: compare_store <blood engine> scripts <folder> | random <count> [first seed] | together <changes> | time <maquette folder> [runs]".into());
    };
    let work = std::env::temp_dir().canonicalize()?.join(format!("compare-store-{}", std::process::id()));
    let mut different = 0;
    match what {
        "scripts" => {
            let mut files: Vec<PathBuf> = fs::read_dir(subject)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "jsonl")).collect();
            files.sort();
            for file in &files {
                let script: Vec<Value> = fs::read_to_string(file)?.lines().filter(|l| !l.trim().is_empty()).map(serde_json::from_str).collect::<Result<_, _>>()?;
                let (found, expected) = compare(engine, &work, &mut script.into_iter())?;
                fs::write(file.with_extension("expected"), expected)?;
                println!("{}: {found} differences", file.display());
                different += found;
            }
        }
        "random" => {
            let first: u64 = arg(3).map_or(Ok(1), str::parse)?;
            let count: u64 = subject.parse()?;
            for seed in first..first + count {
                let (found, _) = compare(engine, &work, &mut Script::new(seed))?;
                if found > 0 {
                    println!("seed {seed}: {found} differences");
                }
                different += found;
            }
            println!("{count} scripts run by both stores, {different} differences");
        }
        "time" => time(engine, &work, Path::new(subject), arg(3).map_or(Ok(30), str::parse)?)?,
        _ => different = together(engine, &work, subject.parse()?)?,
    }
    let _ = fs::remove_dir_all(&work);
    if different > 0 { Err("the stores differ".into()) } else { Ok(()) }
}

/// A store and its folder.
struct Side {
    root: PathBuf,
    store: Running,
    /// The answers a script named.
    named: HashMap<String, Value>,
}

enum Running {
    Rust(Box<Store>),
    Blood { child: Child, input: ChildStdin, output: BufReader<ChildStdout> },
}

impl Side {
    /// The Blood engine at `engine`, the Rust store without.
    fn new(root: PathBuf, engine: Option<&str>) -> Fallible<Side> {
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("home"))?;
        Ok(Side { store: Running::open(&root, engine)?, root, named: HashMap::new() })
    }

    /// `v` with this side's folder and answers in it.
    fn filled(&self, v: &Value) -> Value {
        match v {
            Value::String(s) => json!(s.replace("ROOT", &self.root.to_string_lossy())),
            Value::Array(list) => list.iter().map(|v| self.filled(v)).collect(),
            Value::Object(o) => match o.get("@").and_then(Value::as_str) {
                Some(path) => {
                    let (name, pointer) = path.split_once('/').unwrap_or((path, ""));
                    self.named.get(name).and_then(|a| a.pointer(&format!("/{pointer}"))).cloned().unwrap_or(Value::Null)
                }
                None => Value::Object(o.iter().map(|(k, v)| (k.clone(), self.filled(v))).collect()),
            },
            _ => v.clone(),
        }
    }

    /// The answer to a command, ready to compare.
    fn run(&mut self, command: &Value, engine: Option<&str>) -> Fallible<String> {
        let c = self.filled(command);
        // A value of an answer that was an error.
        if ["created", "reply", "notes"].iter().any(|name| command.get(name).is_some() && c[name].is_null()) {
            return Ok("skipped".into());
        }
        let answer = match text(&c, "do") {
            "write_file" => {
                let path = PathBuf::from(text(&c, "path"));
                fs::create_dir_all(path.parent().ok_or("a file is in a folder")?)?;
                match c["bytes"].as_array() {
                    Some(bytes) => fs::write(path, bytes.iter().filter_map(|b| b.as_u64()?.try_into().ok()).collect::<Vec<u8>>())?,
                    None => fs::write(path, text(&c, "text"))?,
                }
                json!({"ok": null})
            }
            "replace_in_file" => {
                let path = text(&c, "path");
                fs::write(path, fs::read_to_string(path)?.replace(text(&c, "find"), text(&c, "with_text")))?;
                json!({"ok": null})
            }
            "link" => {
                std::os::unix::fs::symlink(text(&c, "to"), text(&c, "path"))?;
                json!({"ok": null})
            }
            "remove" => {
                let path = Path::new(text(&c, "path"));
                if path.is_dir() { fs::remove_dir_all(path)? } else if path.exists() { fs::remove_file(path)? }
                json!({"ok": null})
            }
            "make_folder" => {
                fs::create_dir_all(text(&c, "path"))?;
                json!({"ok": null})
            }
            // Another process: nothing is left in memory.
            "restart" => {
                self.store = Running::open(&self.root, engine)?;
                json!({"ok": null})
            }
            // As the app and its agents open it: the folder of projects is in config.json, and what
            // the first version left is moved.
            "open_older" => {
                self.store = Running::open_older(&self.root, engine)?;
                json!({"ok": null})
            }
            _ => match &mut self.store {
                Running::Rust(store) => match answer(store, &c) {
                    Ok(v) => json!({"ok": v}),
                    Err(e) => json!({"error": e}),
                },
                Running::Blood { input, output, child } => {
                    writeln!(input, "{c}")?;
                    let mut line = String::new();
                    output.read_line(&mut line)?;
                    if line.is_empty() {
                        return Err(format!("the Blood engine stopped ({}) at {c}", child.wait()?).into());
                    }
                    serde_json::from_str(&line).map_err(|e| format!("{e} in {line}"))?
                }
            },
        };
        if let Some(name) = c.get("as").and_then(Value::as_str) {
            self.named.insert(name.into(), answer.clone());
        }
        Ok(self.plain(&answer.to_string()))
    }

    /// `s` without what may differ: the folder, the times, how a JSON error is worded.
    fn plain(&self, s: &str) -> String {
        let mut s = without_times(&s.replace(&*self.root.to_string_lossy(), "ROOT"));
        for (start, end) in [("corrupt ROOT", ".json: "), ("cannot read annotations", ".json ("), ("history step dropped", "corrupt: ")] {
            if let Some(at) = s.find(start)
                && let Some(from) = s[at..].find(end)
                && !s.contains("(os error")
            {
                s.truncate(at + from + end.len());
            }
        }
        s
    }

    /// Every file but the locks: its path, its content. The Blood store of the tests writes the
    /// same (`store_tests.blood`).
    fn files(&self) -> Fallible<String> {
        fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
            for e in fs::read_dir(dir)? {
                let e = e?;
                if e.file_type()?.is_dir() {
                    out.push(e.path());
                    walk(&e.path(), out)?;
                } else if !e.file_type()?.is_symlink() {
                    out.push(e.path());
                }
            }
            Ok(())
        }
        let mut files = vec![];
        walk(&self.root, &mut files)?;
        let mut lines = vec![];
        for path in files.iter().filter(|p| !p.starts_with(self.root.join("machine/locks"))) {
            let name = path.strip_prefix(&self.root)?.to_string_lossy().into_owned();
            let content = if path.is_dir() { "folder".into() } else { json!(String::from_utf8_lossy(&fs::read(path)?)).to_string() };
            lines.push(self.plain(&format!("{name} {content}")));
        }
        lines.sort();
        Ok(lines.join("\n") + "\n")
    }
}

impl Running {
    fn open(root: &Path, engine: Option<&str>) -> Fallible<Running> {
        let (machine, workspace) = (root.join("machine"), root.join("ws"));
        let Some(engine) = engine else { return Ok(Running::Rust(Box::new(Store::open_at(machine, workspace)))) };
        Running::blood(Command::new(engine).arg("store").args([machine, workspace]))
    }

    fn open_older(root: &Path, engine: Option<&str>) -> Fallible<Running> {
        let machine = root.join("machine");
        let Some(engine) = engine else { return Ok(Running::Rust(Box::new(Store::open(machine)))) };
        Running::blood(Command::new(engine).arg("store").env("BOTGMA_DATA", machine))
    }

    fn blood(command: &mut Command) -> Fallible<Running> {
        let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let input = child.stdin.take().ok_or("no input")?;
        let output = BufReader::new(child.stdout.take().ok_or("no output")?);
        Ok(Running::Blood { child, input, output })
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Running::Blood { child, .. } = self {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// `s` with each time in milliseconds (a whole number of 13 digits) as `T`.
fn without_times(s: &str) -> String {
    let mut out = String::new();
    let mut digits = String::new();
    for c in s.chars().chain(['\0']) {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        out += if digits.len() == 13 && !out.ends_with('.') { "T" } else { &digits };
        digits.clear();
        out.push(c);
    }
    out.pop();
    out
}

/// Runs a script on both sides: how many answers and files differ, and what the Rust store did.
fn compare(engine: &str, work: &Path, script: &mut dyn Commands) -> Fallible<(usize, String)> {
    let mut rust = Side::new(work.join("rust"), None)?;
    let mut blood = Side::new(work.join("blood"), Some(engine))?;
    let mut done = String::new();
    let mut different = 0;
    let mut last = Value::Null;
    while let Some(command) = script.following(&last) {
        if std::env::var_os("TRACE").is_some() {
            println!("{command}");
        }
        let r = rust.run(&command, None)?;
        let b = blood.run(&command, Some(engine))?;
        if r != b {
            println!("{}\n{}", short(&command.to_string(), 0), difference(&r, &b));
            different += 1;
        }
        last = if command["do"] == "load" { serde_json::from_str(&r).unwrap_or_default() } else { Value::Null };
        done += &format!("{r}\n");
        // Files changed in one millisecond would be told apart by their order.
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let (r, b) = (rust.files()?, blood.files()?);
    let (rust_lines, blood_lines): (Vec<&str>, Vec<&str>) = (r.lines().collect(), b.lines().collect());
    let name = |line: &str| line.split(' ').next().unwrap_or_default().to_string();
    for line in rust_lines.iter().filter(|l| !blood_lines.contains(l)) {
        match blood_lines.iter().find(|l| name(l) == name(line)) {
            Some(other) => println!("file {}\n{}", name(line), difference(line, other)),
            None => println!("file {} is missing in Blood", name(line)),
        }
        different += 1;
    }
    for line in blood_lines.iter().filter(|l| !rust_lines.iter().any(|r| name(r) == name(l))) {
        println!("file {} is only in Blood", name(line));
        different += 1;
    }
    Ok((different, done + "files\n" + &r))
}

fn short(s: &str, from: usize) -> String {
    s.chars().skip(from).take(300).collect()
}

fn difference(r: &str, b: &str) -> String {
    let at = r.chars().zip(b.chars()).take_while(|(r, b)| r == b).count().saturating_sub(80);
    format!("  Rust  {}\n  Blood {}", short(r, at), short(b, at))
}

/// Both stores add notes and layers to one maquette at the same time: none is lost.
fn together(engine: &str, work: &Path, changes: usize) -> Fallible<usize> {
    let blood = Side::new(work.join("shared"), Some(engine))?;
    let mut rust = Side { root: blood.root.clone(), store: Running::open(&blood.root, None)?, named: HashMap::new() };
    rust.run(&json!({"do": "create", "name": "Demo"}), None)?;
    let layer = |side: &str, i: usize| json!({"do": "add_layer", "project": "demo", "id": format!("n{side}{i}")});
    let work_of = |mut side: Side, name: &'static str| {
        move || -> Result<(), String> {
            for i in 0..changes {
                for command in [json!({"do": "add_note", "project": "demo", "text": format!("{name} {i}")}), layer(name, i)] {
                    let answer = side.run(&command, None).map_err(|e| e.to_string())?;
                    if !answer.starts_with("{\"ok\"") {
                        return Err(format!("{name}: {answer}"));
                    }
                }
            }
            Ok(())
        }
    };
    let (root, one, two) = (blood.root.clone(), std::thread::spawn(work_of(rust, "Rust")), std::thread::spawn(work_of(blood, "Blood")));
    for thread in [one, two] {
        thread.join().map_err(|_| "a thread stopped")??;
    }
    let store = Store::open_at(root.join("machine"), root.join("ws"));
    let notes = annotations::list(&store, "demo");
    let ids: std::collections::HashSet<&str> = notes.iter().map(|n| n.id.as_str()).collect();
    let layers = store.load("demo")?.pages[0].children.len();
    println!("{} notes with {} ids and {layers} layers, of {} each", notes.len(), ids.len(), changes * 2);
    Ok(3 - [notes.len(), ids.len(), layers].iter().filter(|n| **n == changes * 2).count())
}

/// Prints how long each store takes for the usual commands on a copy of the maquette in `folder`.
fn time(engine: &str, work: &Path, folder: &Path, runs: usize) -> Fallible<()> {
    let mut sides = [("Rust", Side::new(work.join("rust"), None)?, None), ("Blood", Side::new(work.join("blood"), Some(engine))?, Some(engine))];
    for (name, side, engine) in &mut sides {
        side.run(&json!({"do": "create", "name": "Demo"}), None)?;
        let copy = Command::new("cp").arg("-R").arg(format!("{}/.", folder.display())).arg(side.root.join("ws/demo/botgma")).status()?;
        if !copy.success() {
            return Err("the maquette cannot be copied".into());
        }
        for command in [
            json!({"do": "page_index"}), json!({"do": "add_layer", "id": "n999999"}), json!({"do": "undo"}), json!({"do": "search", "text": "a"}), json!({"do": "add_note", "text": "A note"}), json!({"do": "notes"}),
        ] {
            let mut command = command;
            command["project"] = json!("demo");
            let mut times = vec![];
            for _ in 0..runs {
                if command["do"] == "page_index" {
                    side.store = Running::open(&side.root, *engine)?;
                    side.run(&json!({"do": "exists", "project": "demo"}), None)?;
                }
                let start = std::time::Instant::now();
                side.run(&command, None)?;
                times.push(start.elapsed().as_secs_f64() * 1e3);
            }
            times.sort_by(f64::total_cmp);
            println!("{name}\t{}\t{:.2} ms", text(&command, "do"), times[runs / 2]);
        }
        if let Running::Blood { child, .. } = &side.store {
            let rss = Command::new("ps").args(["-o", "rss=", "-p", &child.id().to_string()]).output()?;
            println!("Blood\tmemory\t{} KB", String::from_utf8_lossy(&rss.stdout).trim());
        } else {
            let rss = Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output()?;
            println!("Rust\tmemory\t{} KB", String::from_utf8_lossy(&rss.stdout).trim());
        }
    }
    Ok(())
}

fn text<'a>(c: &'a Value, name: &str) -> &'a str {
    c[name].as_str().unwrap_or_default()
}

fn texts(c: &Value, name: &str) -> Vec<String> {
    c[name].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect()
}

/// What the Rust store does for a command of `blood-engine/commands.blood`.
fn answer(store: &Store, c: &Value) -> Result<Value, String> {
    fn json(v: impl serde::Serialize) -> Result<Value, String> {
        serde_json::to_value(v).map_err(|e| e.to_string())
    }
    let path = |p: PathBuf| json(p.to_string_lossy());
    let docs = |docs: Vec<project_docs::Doc>| json(docs.into_iter().map(|d| json!({"name": d.name, "text": d.text})).collect::<Vec<_>>());
    let project = text(c, "project");
    let id = text(c, "id");
    let given = text(c, "text");
    let name = text(c, "name");
    let maybe = |name: &str| c[name].as_str();
    let author = if text(c, "author") == "agent" { Author::Agent } else { Author::User };
    let created = c["created"].as_u64().unwrap_or_default();
    let version = |name: &str| c[name].as_u64().unwrap_or_default() as u32;
    match text(c, "do") {
        "load" => json(&*store.load_shared(project)?),
        "ids" => json(store.ids().into_iter().map(|(id, _)| id).collect::<Vec<_>>()),
        "exists" => json(store.exists(project)),
        "create" => json(store.create(name)?.id),
        "open" => json(store.open_folder(Path::new(text(c, "folder")))?.id),
        "duplicate" => json(store.duplicate(project, name)?.id),
        "project_at" => json(store.project_at(Path::new(text(c, "folder"))).unwrap_or_default()),
        "project_folder" => path(store.project_folder(project).unwrap_or_default()),
        "work_folder" => path(store.work_folder(project)),
        "set_workspace" => {
            store.set_workspace(Path::new(text(c, "folder")))?;
            Ok(Value::Null)
        }
        "set_active" => {
            store.set_active(project, maybe("page"));
            Ok(Value::Null)
        }
        "state" => json(store.state()),
        "chosen_project" => json(store.chosen_project().unwrap_or_default()),
        "import_asset" => json(store.import_asset(project, text(c, "src"))?),
        "page_index" => json(store.load_shared(project)?.page_index(Some(text(c, "page")).filter(|p| !p.is_empty()))?),
        "save" => {
            let mut p: Project = serde_json::from_value(c["maquette"].clone()).map_err(|e| e.to_string())?;
            p.id = store.load_shared(project)?.id.clone();
            store.save(&p)?;
            Ok(Value::Null)
        }
        "add_layer" => store.edit(project, |p| {
            p.pages[0].children.push(json!({"id": id, "type": "rect"}));
            Ok(Value::Null)
        }),
        "ensure_pages" => json(store.edit(project, |p| Ok(p.ensure_standard_pages()))?),
        "undo" => json(store.step(project, true)?),
        "redo" => json(store.step(project, false)?),
        "trash" => path(store.trash(project)?),
        "brief" => json(store.load_shared(project)?.brief.summary()),
        "set_brief" => {
            let fields = c["fields"].as_object().cloned().unwrap_or_default();
            json(store.edit(project, |p| if c["append"] == true { p.brief.add(&fields) } else { p.brief.set(&fields) })?)
        }
        "remove_references" => json(store.edit(project, |p| Ok(p.brief.remove(&texts(c, "ids"))))?),
        "versions" => json(versions::list(store, project)?),
        "create_version" => json(versions::create(store, project, version("from"), text(c, "description"))?),
        "switch_version" => json(versions::switch(store, project, version("version"))?),
        "describe_version" => json(versions::describe(store, project, version("version"), text(c, "description"))?),
        "set_default_version" => json(versions::set_default(store, project, version("version"))?),
        "delete_version" => json(versions::delete(store, project, version("version"))?),
        "notes" => json(annotations::list(store, project)),
        "done_notes" => json(annotations::done(store, project)),
        "find_notes" => json(annotations::find(store, project, &texts(c, "ids"))?),
        "from_user_since" => json(annotations::from_user_since(store, project, c["since"].as_u64().unwrap_or_default())),
        "mark_read" => json(annotations::mark_read(store, project)),
        "read_mark" => match annotations::read_mark(store, project) {
            Some(at) => json(at),
            None => Ok(Value::Null),
        },
        "add_note" => {
            let node = maybe("node").map(|n| (n.to_string(), text(c, "node_name").to_string()));
            json(annotations::add(store, project, author, maybe("page"), node, given, (c["x"].as_f64(), c["y"].as_f64()))?)
        }
        "update_note" => json(annotations::update(store, project, id, given)?),
        "mark_sent" => {
            let notes = annotations::find(store, project, &texts(c, "ids"))?;
            json(annotations::mark_sent(store, project, &notes, text(c, "app"), maybe("link"), maybe("thread"))?)
        }
        "reply" => json(annotations::reply(store, project, id, author, given)?),
        "update_reply" => json(annotations::update_reply(store, project, id, created, given)?),
        "remove_reply" => json(annotations::remove_reply(store, project, id, created)?),
        "restore_reply" => json(annotations::restore_reply(store, project, id, serde_json::from_value(c["reply"].clone()).map_err(|e| e.to_string())?)?),
        "mark_reply_sent" => {
            let reply = annotations::Reply { author: Author::User, text: given.into(), created, edited: None, sent: None };
            json(annotations::mark_reply_sent(store, project, id, &reply, text(c, "app"))?)
        }
        "set_thread" => json(annotations::set_thread(store, project, id, text(c, "thread"))?),
        "start_notes" => json(annotations::start(store, project, &texts(c, "ids"), text(c, "agent"))?),
        "resolve_notes" => json(annotations::resolve(store, project, &texts(c, "ids"), maybe("by"))?),
        "reopen_note" => json(annotations::reopen(store, project, id)?),
        "remove_notes" => json(annotations::remove(store, project, &texts(c, "ids"))?),
        "restore_notes" => {
            let notes: Vec<annotations::Annotation> = serde_json::from_value(c["notes"].clone()).map_err(|e| e.to_string())?;
            json(annotations::restore(store, project, &notes)?)
        }
        "documents" => docs(project_docs::list(store, project)?),
        "document_folders" => json(project_docs::folders(store, project)?),
        "document_leftovers" => json(project_docs::leftovers(store, project)),
        "project_files" => docs(project_docs::project_files(store, project)),
        "document_path" => path(project_docs::file(store, project, name)?),
        "untouched_document" => json(project_docs::untouched(store, project)?),
        "write_document" => json(project_docs::write(store, project, name, given)?),
        "edit_document" => json(project_docs::edit(store, project, name, given, maybe("section").map_or(project_docs::Edit::Append, project_docs::Edit::Section))?),
        "create_document_folder" => json(project_docs::create_folder(store, project, name)?),
        "search" => {
            let p = store.load_shared(project)?;
            let pages = match maybe("page") {
                Some(page) => vec![p.page_index(Some(page).filter(|p| !p.is_empty()))?],
                None => (0..p.pages.len()).collect(),
            };
            let field = |name: &str| maybe(name).map(str::to_string);
            let q = find::Query { name: field("name"), text: field("text"), of: field("of"), ty: field("type"), source: field("source") };
            let hits = find::find(&p, &pages, maybe("within"), &q);
            json(hits.into_iter().map(|h| {
                let mut v = json!({"id": h.id, "name": h.name, "type": h.ty, "page": h.page});
                for (key, value) in [("text", h.text), ("of", h.of), ("screen", h.screen.as_ref().map(|s| s.0.clone())), ("screen_name", h.screen.map(|s| s.1))] {
                    if let Some(value) = value {
                        v[key] = json!(value);
                    }
                }
                v
            }).collect::<Vec<_>>())
        }
        other => Err(format!("unknown command '{other}'")),
    }
}

/// The commands of a script; one made up as it goes sees the last maquette loaded.
trait Commands {
    fn following(&mut self, loaded: &Value) -> Option<Value>;
}

impl<I: Iterator<Item = Value>> Commands for I {
    fn following(&mut self, _: &Value) -> Option<Value> {
        self.next()
    }
}

/// A made-up script: the same for a seed, on every machine (xorshift).
struct Script {
    seed: u64,
    left: usize,
    /// The maquette loaded by the last command is changed by the next one.
    changing: Option<String>,
    named: usize,
    next: Vec<Value>,
}

impl Script {
    fn new(seed: u64) -> Script {
        Script { seed: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1, left: 60, changing: None, named: 0, next: vec![json!({"do": "create", "name": "Demo"})] }
    }

    fn below(&mut self, n: usize) -> usize {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 20) as usize % n
    }

    fn of<'a>(&mut self, list: &[&'a str]) -> &'a str {
        list[self.below(list.len())]
    }

    fn words(&mut self) -> String {
        const WORDS: &[&str] = &["Le", "zéphyr", "jubile", "*sur*", "**des", "kumquats**", "`code", "[lien", "](https://x.y/z)", "東京", "😀", "\n", "  ", "fin.", "a&b", "## Goal", "\u{a0}", "x;", "\"q\"", "\\", "Decisions"];
        (0..self.below(16)).map(|_| self.of(WORDS)).collect::<Vec<_>>().join(" ")
    }

    fn ids(&mut self) -> Value {
        (0..1 + self.below(3)).map(|_| json!(format!("a{}", 1 + self.below(8)))).collect()
    }

    fn layer(&mut self, depth: usize) -> Value {
        let mut v = json!({});
        if self.below(8) > 0 {
            v["id"] = json!(format!("n{}", self.below(60)));
        }
        for (key, values) in [
            ("name", json!(["Card", "Button", "İcône", "Title", 3])), ("type", json!(["frame", "text", "section", "rect", "section", null])), ("text", json!(["Sign in", "Se connecter", "ΣΑΣ", 1.5])),
            ("of", json!(["Button", "n1", "Missing"])), ("component", json!(["Button", "Card"])), ("source", json!(["src/App.tsx", "./src/Card.vue"])), ("w", json!([390, 390.0, 1e30, -0.0])),
            ("props", json!([{"label": "Sign in", "icon": "x"}, {"label": 1}, {}])), ("fill", json!(["$color.bg", {"z": 1, "a": [1, {"b": null}]}])),
            ("set", json!(["Button"])), ("stroke", json!([{"color": "#9747ff", "width": 1}, "1 red"])),
        ] {
            if self.below(4) == 0 {
                v[key] = values[self.below(values.as_array().map_or(1, Vec::len))].clone();
            }
        }
        if depth > 0 && self.below(2) == 0 {
            v["children"] = (0..self.below(4)).map(|_| self.layer(depth - 1)).collect();
        }
        v
    }

    /// Changes a few things in a maquette.
    fn change(&mut self, p: &mut Value) {
        for _ in 0..1 + self.below(3) {
            let pages = p["pages"].as_array().map_or(0, Vec::len);
            let at = self.below(pages.max(1));
            match self.below(12) {
                0..=3 => {
                    let layer = self.layer(2);
                    if let Some(kids) = p["pages"][at]["children"].as_array_mut() {
                        kids.insert(kids.len() / 2, layer);
                    }
                }
                4 => {
                    if let Some(kids) = p["pages"][at]["children"].as_array_mut() {
                        kids.pop();
                    }
                }
                5 => {
                    if let Some(kids) = p["pages"][at]["children"].as_array_mut() {
                        kids.reverse();
                    }
                }
                6 => p["name"] = json!(self.of(&["Demo", "Kwitzy", "Démo « 2 »"])),
                7 => {
                    let id = format!("p{}", 20 + self.below(5));
                    let mut page = json!({"id": id, "name": self.of(&["Notes", "Composants", "Demo · iPad"]), "modes": {"b": "x", "a": "dark"}, "device": [390.5, 844.1], "children": []});
                    if self.below(2) == 0 {
                        page["kind"] = json!("mobile");
                    }
                    if let Some(list) = p["pages"].as_array_mut().filter(|l| !l.iter().any(|p| p["id"] == page["id"])) {
                        list.insert(at, page);
                    }
                }
                8 => {
                    if let Some(list) = p["pages"].as_array_mut().filter(|l| l.len() > 1) {
                        list.remove(at);
                    }
                }
                9 => p["variables"] = json!([{"name": "Theme", "modes": ["light", "dark"], "vars": {"color.bg": "#fff", "a": {"dark": 1, "b": 2.50}}, "unknown": 1}]),
                10 => p["styles"] = json!({"text": {"body": {"fontSize": self.below(20)}, "Aa": {}}}),
                _ => p["pages"][at]["background"] = json!(self.of(&["#fff", "#000"])),
            }
        }
    }

    fn command(&mut self) -> Vec<Value> {
        let project = "demo";
        let id = format!("a{}", 1 + self.below(8));
        let agent = self.of(&["agent", "user"]);
        let version = self.below(4);
        let words = self.words();
        let page = self.of(&["p1", "Mobile", "composants", "p99"]);
        let document = self.of(&["project", "research", "Research/a.md", "research/b", "docs/x/y/z.md", "../up", "notes/", "brief.md", ".hidden", "PROJECT.md", " a / b "]);
        let one = match self.below(44) {
            0..=9 => {
                self.changing = Some(project.into());
                json!({"do": "load", "project": project})
            }
            10..=12 => json!({"do": "undo", "project": project}),
            13 => json!({"do": "redo", "project": project}),
            14 => json!({"do": "restart"}),
            15..=16 => json!({"do": "add_note", "project": project, "author": agent, "text": words}),
            17 => json!({"do": "add_note", "project": project, "author": agent, "text": words, "page": page, "x": 1.5, "y": 20}),
            18 => json!({"do": "add_note", "project": project, "text": words, "page": page, "node": "n1", "node_name": "Card"}),
            19 => json!({"do": "update_note", "project": project, "id": id, "text": words}),
            20..=21 => {
                self.named += 1;
                let name = format!("reply{}", self.named);
                let created = json!({"@": format!("{name}/ok/replies/0/created")});
                let mut out = vec![json!({"do": "reply", "project": project, "id": id, "author": agent, "text": words, "as": name})];
                match self.below(5) {
                    0 => out.push(json!({"do": "update_reply", "project": project, "id": id, "created": created, "text": self.words()})),
                    1 => out.push(json!({"do": "remove_reply", "project": project, "id": id, "created": created})),
                    2 => out.extend([
                        json!({"do": "remove_reply", "project": project, "id": id, "created": created}),
                        json!({"do": "restore_reply", "project": project, "id": id, "reply": {"@": format!("{name}/ok/replies/0")}}),
                    ]),
                    3 => out.push(json!({"do": "mark_reply_sent", "project": project, "id": id, "created": created, "text": words.trim(), "app": "T3 Code"})),
                    _ => {}
                }
                return out;
            }
            22 => json!({"do": "start_notes", "project": project, "ids": self.ids(), "agent": "Claude"}),
            23 => json!({"do": "resolve_notes", "project": project, "ids": self.ids(), "by": "Claude"}),
            24 => json!({"do": "reopen_note", "project": project, "id": id}),
            25 => {
                self.named += 1;
                let name = format!("gone{}", self.named);
                return vec![
                    json!({"do": "remove_notes", "project": project, "ids": self.ids(), "as": name}),
                    json!({"do": "restore_notes", "project": project, "notes": {"@": format!("{name}/ok")}}),
                ];
            }
            26 => json!({"do": "mark_sent", "project": project, "ids": self.ids(), "app": "T3 Code", "link": "t3://x", "thread": "t1"}),
            27 => json!({"do": "set_thread", "project": project, "id": id, "thread": "t2"}),
            28..=30 => json!({"do": "create_version", "project": project, "from": version, "description": words}),
            31..=32 => json!({"do": "switch_version", "project": project, "version": version}),
            33 => json!({"do": "set_default_version", "project": project, "version": version}),
            34 => json!({"do": "delete_version", "project": project, "version": version}),
            35 => json!({"do": "describe_version", "project": project, "version": version, "description": words}),
            36 => json!({"do": "write_document", "project": project, "name": document, "text": words}),
            37..=38 => json!({"do": "edit_document", "project": project, "name": document, "text": words, "section": self.of(&["Goal", "## Decisions", "New", "Project"])}),
            39 => json!({"do": "edit_document", "project": project, "name": document, "text": words}),
            40 => json!({"do": "create_document_folder", "project": project, "name": document}),
            41 => json!({"do": "search", "project": project, "name": self.of(&["", "card", "İ"]), "text": self.of(&["", "sign", "σας"]), "of": self.of(&["", "button"]), "type": self.of(&["", "frame", "component", "instance"]), "within": self.of(&["n1", "n2", "n3"])}),
            42 => json!({"do": "ensure_pages", "project": project}),
            _ => json!({"do": "set_brief", "project": project, "append": true, "fields": {"references": [{"note": words, "id": "r1", "url": "https://x.y"}, words], "goal": 1}}),
        };
        vec![one]
    }
}

impl Commands for Script {
    fn following(&mut self, loaded: &Value) -> Option<Value> {
        if let Some(project) = self.changing.take()
            && loaded["ok"].is_object()
        {
            let mut p = loaded["ok"].clone();
            self.change(&mut p);
            return Some(json!({"do": "save", "project": project, "maquette": p}));
        }
        if self.next.is_empty() {
            if self.left == 0 {
                return None;
            }
            self.left -= 1;
            self.next = if self.left == 0 {
                ["load", "versions", "notes", "done_notes", "documents", "document_folders", "from_user_since", "ids", "brief"].map(|c| json!({"do": c, "project": "demo"})).into()
            } else {
                self.command()
            };
        }
        let one = self.next.remove(0);
        if one["do"] != "load" {
            self.changing = None;
        }
        Some(one)
    }
}
