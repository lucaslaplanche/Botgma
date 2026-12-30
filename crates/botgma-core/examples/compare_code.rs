//! Asks the Rust engine and the Blood one (`blood-engine/`) for what the code of a maquette
//! and its images need, and compares their answers, character for character: its tokens in every format, its
//! screens, components and layers in jsx and html, their wrong values, the SVG that their images
//! are made from, the project files that draw them, and what the Claude Code hook says of those
//! files:
//!
//!     compare_code <blood engine> random <count> [first seed]
//!     compare_code <blood engine> maquette <maquette folder> [runs]
//!     compare_code <blood engine> cases
//!
//! The first writes made-up maquettes, one per seed; the second reads a real one, and times both
//! (in a release build); the last one has the maquettes of the unit tests of `codegen`,
//! `tokens_export` and `sync`, and a session of the Stop hook.
mod made_up;

use botgma_core::{annotations, annotations::Author, codegen, codegen::ELEMENTS, model, render, store::Project, store::Store, svg::Mode, sync, text, tokens_export};
use made_up::{Fallible, Maker, Random, difference, properties, write_maquette};
use serde_json::{Map, Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

fn main() -> Fallible<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str);
    let (Some(engine), Some(what)) = (arg(0), arg(1)) else {
        return Err("usage: compare_code <blood engine> random <count> [first seed] | maquette <folder> [runs] | cases".into());
    };
    let number = |i: usize, other: u64| arg(i).map_or(Ok(other), str::parse);
    let work = std::env::temp_dir().join(format!("compare-code-{}", std::process::id()));
    fs::create_dir_all(work.join("data/fonts"))?;
    // The paths a hook is given are compared: macOS's /tmp is a link.
    let work = work.canonicalize()?;
    text::init(&[work.join("data/fonts")]);
    let mut both = Both { engine: engine.into(), work: work.clone(), asked: 0, different: 0 };
    match what {
        "random" => {
            let first = number(3, 1)?;
            for seed in first..first + number(2, 1)? {
                let folder = work.join("ws/random");
                let _ = fs::remove_dir_all(&folder);
                let random = &mut Random::new(seed);
                write_maquette(random, &folder.join("botgma"))?;
                enrich(random, &folder.join("botgma"))?;
                both.compare(&format!("seed {seed}"), &folder.join("botgma"), 1)?;
            }
        }
        "maquette" => both.compare("maquette", Path::new(arg(2).ok_or("which maquette folder?")?), number(3, 1)? as u32)?,
        "cases" => {
            for (name, case) in cases() {
                let folder = work.join("ws").join(name);
                write_case(&case, &folder.join("botgma"))?;
                both.compare(name, &folder.join("botgma"), 1)?;
            }
            both.stops()?;
        }
        other => return Err(format!("unknown mode '{other}'").into()),
    }
    println!("{} answers compared, {} differ", both.asked, both.different);
    fs::remove_dir_all(&work)?;
    if both.different > 0 { Err("the engines differ".into()) } else { Ok(()) }
}

/// Both engines, on the same folders.
struct Both {
    engine: PathBuf,
    work: PathBuf,
    asked: usize,
    different: usize,
}

impl Both {
    fn store(&self) -> Store {
        Store::open_at(self.work.join("data"), self.work.join("ws"))
    }

    fn check(&mut self, of: &str, rust: &str, blood: &str) {
        self.asked += 1;
        if rust != blood {
            self.different += 1;
            println!("{of}\n{}", difference(rust, blood));
        }
    }

    /// Asks both engines everything about the maquette in `folder`, `runs` times.
    fn compare(&mut self, label: &str, folder: &Path, runs: u32) -> Fallible<()> {
        let folder = &folder.canonicalize()?;
        let project = folder.parent().ok_or("a maquette is in a project's folder")?;
        let name = project.file_name().ok_or("a project's folder has a name")?.to_string_lossy().into_owned();
        let data = self.work.join("data");
        fs::write(data.join("config.json"), json!({"projects": {name.as_str(): project}}).to_string())?;
        let store = self.store();
        let p = store.load(&name)?;
        let mut asked = questions(&p);
        let copies = render::image_cache(&store, &name);
        for c in asked.iter_mut().filter(|c| c["do"] == "picture") {
            c["copies"] = json!(copies);
        }
        let start = Instant::now();
        let mut rust = vec![];
        for _ in 0..runs {
            rust = asked.iter().map(|c| answer(&store, &p, c)).collect();
        }
        let rust_time = start.elapsed() / runs;
        let blood = self.ask(folder, &name, &asked, 1)?.0;
        if runs > 1 {
            let (nothing, all) = (self.ask(folder, &name, &[], 1)?.1, self.ask(folder, &name, &asked, runs)?.1);
            println!("{} answers: Rust {rust_time:.1?}, Blood {:.1?}", asked.len(), all.saturating_sub(nothing) / runs);
        }
        for ((c, r), b) in asked.iter().zip(&rust).zip(&blood) {
            self.check(&format!("{label} {c}"), &told(r), &told(b));
        }
        self.edits(label, project, &p)
    }

    /// What the Blood engine answers, and how long it was running.
    fn ask(&self, folder: &Path, name: &str, asked: &[Value], runs: u32) -> Fallible<(Vec<Value>, Duration)> {
        let lines: String = asked.iter().map(|c| format!("{c}\n")).collect();
        let input = self.work.join("questions.jsonl");
        fs::write(&input, lines.repeat(runs as usize))?;
        let icons = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/lucide-icons.tsv");
        let start = Instant::now();
        let done = Command::new(&self.engine)
            .args([Path::new("ask"), folder, Path::new(name), &self.work.join("data/fonts"), &icons])
            .stdin(fs::File::open(&input)?)
            .stderr(Stdio::inherit())
            .output()?;
        let time = start.elapsed();
        let answers = String::from_utf8(done.stdout)?.lines().map(serde_json::from_str).collect::<Result<Vec<Value>, _>>()?;
        if !done.status.success() || answers.len() != asked.len() * runs as usize {
            return Err(format!("the Blood engine stopped after {} answers", answers.len()).into());
        }
        Ok((answers, time))
    }

    /// What the hook says after an edit of each file that draws a layer, and of one that draws
    /// none. A real project's files are only read, never written.
    fn edits(&mut self, label: &str, project: &Path, p: &Project) -> Fallible<()> {
        let mut files: Vec<String> = sync::sources(p).into_iter().take(6).collect();
        files.extend(["src/None.vue".into(), "src/math.ts".into(), "botgma/maquette.json".into()]);
        if project.starts_with(&self.work) {
            for file in &files[..files.len() - 1] {
                let path = project.join(file);
                fs::create_dir_all(path.parent().ok_or("a file is in a folder")?)?;
                fs::write(path, if file.contains("math") { "export const one = 1;" } else { "<p className=\"x\" />" })?;
            }
        }
        for file in files {
            self.hook(label, &json!({"hook_event_name": "PostToolUse", "cwd": project, "tool_input": {"file_path": file}}).to_string())?;
        }
        Ok(())
    }

    fn hook(&mut self, label: &str, input: &str) -> Fallible<String> {
        let blood = self.blood_hook(&self.work.join("data"), input)?;
        let rust = sync::hook(input, || self.store()).unwrap_or_default();
        self.check(&format!("{label} hook {input}"), &rust, &blood);
        Ok(rust)
    }

    fn blood_hook(&self, data: &Path, input: &str) -> Fallible<String> {
        let file = self.work.join("hook.json");
        fs::write(&file, input)?;
        let done = Command::new(&self.engine).arg("hook").env("BOTGMA_DATA", data).env("BOTGMA_WORKSPACE", self.work.join("ws")).stdin(fs::File::open(&file)?).stderr(Stdio::inherit()).output()?;
        Ok(if done.status.success() { String::from_utf8(done.stdout)? } else { format!("stopped: {}", done.status) })
    }

    /// An agent's session that stops while the user writes notes. The hook keeps what it said:
    /// the Blood one runs on a copy of the machine's folder, and what it keeps is compared too.
    fn stops(&mut self) -> Fallible<()> {
        let code = self.work.join("ws/screen");
        fs::write(self.work.join("data/config.json"), json!({"projects": {"screen": code}}).to_string())?;
        let store = self.store();
        let transcript = self.work.join("session.jsonl");
        fs::write(&transcript, "")?;
        let mut said = vec![];
        let mut stop = |step: &str, active: bool| -> Fallible<()> {
            let input = json!({"hook_event_name": "Stop", "session_id": "s-1", "cwd": code, "transcript_path": transcript, "stop_hook_active": active}).to_string();
            let copy = self.work.join("data-blood");
            let _ = fs::remove_dir_all(&copy);
            copy_folder(&self.work.join("data"), &copy)?;
            let blood = self.blood_hook(&copy, &input)?;
            let rust = sync::hook(&input, || store.clone()).unwrap_or_default();
            self.check(&format!("stop: {step}"), &rust, &blood);
            self.check(&format!("stop: kept after {step}"), &kept(&store.sessions_dir()), &kept(&copy.join("sessions")));
            said.push(!rust.is_empty());
            // Times are in ms: what the user writes next is later than this stop.
            std::thread::sleep(Duration::from_millis(3));
            Ok(())
        };
        stop("nothing new", false)?;
        let note = annotations::add(&store, "screen", Author::User, None, None, "Bigger title", (None, None))?;
        stop("a note", false)?;
        stop("said once", false)?;
        annotations::reply(&store, "screen", &note.id, Author::User, "And bolder")?;
        stop("already went on", true)?;
        stop("a reply", false)?;
        annotations::add(&store, "screen", Author::Agent, None, None, "Done?", (None, None))?;
        stop("the agent's note", false)?;
        std::thread::sleep(Duration::from_millis(3));
        annotations::update(&store, "screen", &note.id, "Smaller title")?;
        annotations::mark_read(&store, "screen");
        stop("a note read", false)?;
        let sent = annotations::add(&store, "screen", Author::User, None, None, "For T3", (None, None))?;
        annotations::mark_sent(&store, "screen", &[sent], "T3 Code", None, None)?;
        stop("a note sent elsewhere", false)?;
        annotations::update(&store, "screen", &note.id, "Smallest title")?;
        stop("an edited note", false)?;
        assert_eq!(said, [false, true, false, false, true, false, false, false, true], "the session of the test of `sync`");
        for input in ["not json", "{}", r#"{"hook_event_name": "Stop"}"#, r#"{"hook_event_name": "Stop", "session_id": "../x", "cwd": "/"}"#] {
            self.hook("odd", input)?;
        }
        self.hook("odd", &json!({"cwd": code, "tool_input": {"file_path": "notes.md"}}).to_string())?;
        fs::write(self.work.join("loose.tsx"), "<div className=\"x\" />")?;
        self.hook("odd", &json!({"cwd": self.work, "tool_input": {"file_path": "loose.tsx"}}).to_string())?;
        self.hook("odd", &json!({"cwd": code, "tool_input": {"notebook_path": code.join("src/pages/SignIn.tsx")}}).to_string())?;
        Ok(())
    }
}

fn copy_folder(from: &Path, to: &Path) -> Fallible<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// The files of the sessions folder and what they say.
fn kept(folder: &Path) -> String {
    let mut files: Vec<String> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| format!("{} {}", e.file_name().to_string_lossy(), fs::read_to_string(e.path()).unwrap_or_default()))
        .collect();
    files.sort();
    files.join("\n")
}

/// An answer as text: that of a file or of code as it is, to show where two of them part.
fn told(answer: &Value) -> String {
    match &answer["ok"] {
        Value::String(s) => s.clone(),
        Value::Array(list) if list.len() == 2 => format!("{}\n{}", list[0].as_str().unwrap_or_default(), list[1].as_str().unwrap_or_default()),
        _ => answer.to_string(),
    }
}

/// Every question asked about a maquette. Of its layers, about 40 give their code: all of them
/// would take minutes on a real maquette.
fn questions(p: &Project) -> Vec<Value> {
    let mut asked: Vec<Value> = ["tailwind", "css", "json", "tw3", "scss", ""].iter().map(|f| json!({"do": "tokens", "format": f})).collect();
    asked.push(json!({"do": "sources"}));
    // With the margin of `render`, then without, as `export`.
    asked.extend((0..p.pages.len()).flat_map(|page| [true, false].map(|margin| json!({"do": "picture", "page": page, "margin": margin}))));
    let mut layers = vec![];
    for page in &p.pages {
        collect(&page.children, true, &mut layers);
    }
    let few = layers.len() / 40 + 1;
    for (i, (id, whole)) in layers.iter().enumerate() {
        asked.push(json!({"do": "bad_values", "id": id}));
        if *whole || i % few == 0 {
            asked.push(json!({"do": "picture", "id": id, "background": if i % 2 == 0 { "" } else { "#123456" }}));
            for (format, responsive) in [("jsx", true), ("jsx", false), ("html", true), ("html", false)] {
                asked.push(json!({"do": "code", "id": id, "format": format, "responsive": responsive}));
            }
        }
    }
    asked.push(json!({"do": "code", "id": "nope", "format": "jsx", "responsive": true}));
    asked.push(json!({"do": "code", "id": "nope", "format": "vue", "responsive": true}));
    asked
}

/// The id of every layer, and whether it is a screen, a set or a component.
fn collect(list: &[Value], top: bool, layers: &mut Vec<(String, bool)>) {
    for layer in list {
        if let Some(id) = layer["id"].as_str() {
            layers.push((id.into(), top || layer.get("component").is_some()));
        }
        collect(layer["children"].as_array().map_or(&[], Vec::as_slice), top && layer["type"] == "section", layers);
    }
}

fn answer(store: &Store, p: &Project, c: &Value) -> Value {
    let text = |key: &str| c[key].as_str().unwrap_or_default();
    let done = match text("do") {
        "tokens" => tokens_export::file(p, text("format")).map(|(name, content)| json!([name, content])),
        "sources" => Ok(json!(sync::sources(p))),
        "picture" => {
            // The missing fonts of the code asked before are still to be told.
            text::take_missing();
            match (c["id"].as_str(), c["page"].as_u64()) {
                (Some(id), _) => render::node(store, p, id, Mode::Raster, Some(text("background")).filter(|b| !b.is_empty())),
                (_, page) => {
                    let (page, margin) = (page.unwrap_or_default() as usize, c["margin"] == true);
                    Ok(render::page(store, p, page, Mode::Raster, if margin { 40.0 } else { 0.0 }, margin || p.pages[page].background.is_some()))
                }
            }
            .map(|r| {
                let (x, y, w, h) = r.bounds;
                json!([r.svg, format!("{x} {y} {w} {h} {}", r.warnings.join("\n"))])
            })
        }
        "bad_values" => Ok(json!(p.find(text("id")).and_then(Value::as_object).map(model::bad_values).unwrap_or_default())),
        _ => codegen::Format::parse(Some(text("format")))
            .and_then(|format| codegen::generate(store, p, text("id"), format, c["responsive"] == true))
            .map(Value::String),
    };
    match done {
        Ok(v) => json!({"ok": v}),
        Err(why) => json!({"error": why}),
    }
}

/// Adds what the code of a maquette depends on to the made-up one in `folder`.
fn enrich(random: &mut Random, folder: &Path) -> Fallible<()> {
    let mut maquette: Value = serde_json::from_str(&fs::read_to_string(folder.join("maquette.json"))?)?;
    let handoff = handoff();
    let mut make = Maker { random, properties: properties(), ids: 10_000 };
    let names = json!(["Home", "Sign in", "Écran 2", "home", "2 <b> --> x\ny"]);
    let screens: Vec<Value> = (0..3).map(|_| json!({"name": make.random.of(&names), "layout": "column", "children": (0..5).map(|_| make.layer(2)).collect::<Vec<_>>()})).collect();
    for i in 1..=4 {
        let path = folder.join(format!("pages/p{i}.json"));
        let mut page: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
        let layers = page["children"].as_array_mut().ok_or("a page has layers")?;
        if i == 1 {
            layers.extend(["ボタン", "Button Primary", "Button/Primary", "2col"].map(|name| {
                json!({"id": format!("c-{name}"), "name": name, "component": name, "props": {"label": "Go", "on click": 1, "default": true}, "children": [make.layer(1), {"text": "{label}"}]})
            }));
        } else {
            for screen in &screens {
                let mut version = screen.clone();
                vary(&mut make, &mut version, true);
                if make.random.one_in(8) {
                    version["children"] = json!([]);
                }
                layers.push(if make.random.one_in(2) { json!({"id": format!("s{i}-{}", layers.len()), "type": "section", "name": "Auth", "children": [version]}) } else { version });
            }
        }
        hand_off(make.random, &handoff, layers);
        fs::write(&path, page.to_string())?;
    }
    let modes = json!([{}, {"Theme": "dark"}, {"Theme": "dark", "Kinds": "large"}, {"Responsive": "desktop", "Base": "nope"}]);
    for page in maquette["pages"].as_array_mut().into_iter().flatten() {
        page["modes"] = make.random.of(&modes);
    }
    vary_variables(make.random, &mut maquette);
    vary_styles(&mut make, &mut maquette);
    if make.random.one_in(6) {
        maquette["name"] = json!("x */ --> \n{y}");
    }
    fs::write(folder.join("maquette.json"), maquette.to_string())?;
    Ok(())
}

/// Another device's version of a screen: some layers go, move, come or change.
fn vary(make: &mut Maker, layer: &mut Value, screen: bool) {
    make.ids += 1;
    layer["id"] = json!(format!("v{}", make.ids));
    let kind = layer["type"].as_str().unwrap_or("frame").to_string();
    let Some(o) = layer.as_object_mut() else { return };
    if screen || make.random.one_in(3) {
        make.fill(o, "any", 9);
        make.fill(o, if ["text", "icon", "image", "instance"].contains(&kind.as_str()) { &kind } else { "frame" }, 5);
        make.fill(o, if kind == "text" { "text" } else { "shape" }, 6);
        let keys: Vec<String> = o.keys().filter(|k| !["id", "type", "name", "children", "text", "of"].contains(&k.as_str())).cloned().collect();
        for key in keys {
            if make.random.one_in(6) {
                o.remove(&key);
            }
        }
    }
    let Some(children) = o.get_mut("children").and_then(Value::as_array_mut) else { return };
    children.retain(|_| !make.random.one_in(7));
    if children.len() > 1 && make.random.one_in(5) {
        children.swap(0, 1);
    }
    if make.random.one_in(4) {
        children.push(make.layer(1));
    }
    for child in children {
        vary(make, child, false);
    }
}

/// Values for what only the code uses, and for what it writes in its own way.
fn handoff() -> Value {
    let elements: Vec<&str> = ELEMENTS.iter().copied().chain(["marquee", ""]).collect();
    json!({
        "as": elements,
        "link": ["Home", "Sign in", "n5", "javascript:alert(1)", "https://x.fr/a?b=1&c=\"2\"", " HTTP://x", "#top", "mailto:a@b.c", "/about", "Écran 2", "", 4],
        "scroll": ["fixed", "sticky", "floaty", 1],
        "source": ["src/A.tsx", "./src/A.tsx", "src/ui//B.tsx", "src/C.vue", "../x.tsx", "/etc/passwd", " ~/x.tsx", "src\\win.tsx", " ", 3, null],
        "radius": ["pill", "round", "50%", "inf", [0, 8, 8, 0], "$radius.card"],
        "justify": ["space-between", "space-around", "nope"], "layout": ["horizontal", "vertical", "nope"], "align": ["baseline", "nope"],
        "gap": ["NaN", "$space.card", "$space.card/2", "auto", "1e300"], "padding": ["1e300", [8, 16, 24], {"x": 4, "top": 1}, "$space.card"],
        "stroke": [{"width": 2, "color": "$color.text", "sides": ["bottom"], "dash": [4, 2]}, ["1 #e5e7eb", "2 #000000"], "1 $color.brand", {"width": 1, "color": "red", "sides": ["left", "right"]}],
        "shadow": ["$shadow.card", "$shadow.soft", {"y": 4, "blur": 12, "color": "#0000001a"}, "0 2 4 0 #000/10"],
        "w": ["fill", "100%", "33.333%", "$size.card"], "h": ["fill", "100%", 4000], "modes": [{"Theme": "dark"}, {"Kinds": "large"}, {"Nope": 1}],
        "color": ["navy", "$color.brand", "$color.brand/20", "$copy.cta"], "size": ["$text-size.big", "NaN"], "weight": ["$weight.strong", 450], "lineHeight": ["$leading.wide", 1.4, 24],
        "letterSpacing": ["$tracking.tight", "inf", "2%"], "font": ["$font.display", "Inter", "Two Words", "a\"b"], "textStyle": ["odd", "nope"], "note": ["see <b>\n--> here"],
        "text": ["Hello {name}", "One\nTwo", "  padded  ", "a // b /* c */", "{label}", "<b>&amp;", ""], "src": ["https://x.fr/i.png", "hero.png"], "valign": ["center", "bottom"],
    })
}

fn hand_off(random: &mut Random, values: &Value, layers: &mut [Value]) {
    // Any layer may have these; the others go where their property already is.
    const ANYWHERE: &[&str] = &["as", "link", "scroll", "source", "modes", "radius", "stroke", "w", "gap", "padding", "layout"];
    for layer in layers {
        let Some(o) = layer.as_object_mut() else { continue };
        for (key, values) in values.as_object().into_iter().flatten() {
            if (ANYWHERE.contains(&key.as_str()) && random.one_in(14)) || (o.contains_key(key) && random.one_in(4)) {
                o.insert(key.clone(), random.of(values));
            }
        }
        if let Some(children) = o.get_mut("children").and_then(Value::as_array_mut) {
            hand_off(random, values, children);
        }
    }
}

/// Collections with variables of every kind, with explicit types, scopes, aliases and modes.
fn vary_variables(random: &mut Random, maquette: &mut Value) {
    let names = json!([
        "color.brand", "color.a b", "Colour/Été", "space.4", "space.card", "gap.0", "size.card", "radius.lg", "radius.card", "Rounded/XL", "text-size.big", "font-size.body", "font.display", "font.sans",
        "weight.strong", "font-weight.bold", "tracking.tight", "leading.wide", "leading.snug", "shadow.soft", "shadow.lg", "elevation.2", "blur.md", "breakpoint.md", "breakpoint.lg", "screens.md",
        "container.wide", "opacity.half", "z.modal", "copy.cta", "flags.on", "東京", "$odd", "a.b", "a", "a.b.c", "color", "2xl",
    ]);
    let values = json!([
        "#4f46e5", "#4F46E580", "red", "rgb(10 20 30 / 50%)", "red;}", 16, 8, 0, 1, 1.5, 0.3333, 28.12345, -4, 1024, 768, 800, 700, 400, "16px", "1.5rem", "50%", "2em", "Inter", "Two Words, serif", "a\"b", "Buy",
        "0 4 12 0 #0000001a", "0 4px 12px rgba(0,0,0,.1)", "inset 0 1 red, 0 2 3 $color.brand", "0 1 2 red /* x */", "1px;} body{background:red}", true, false, null, "", "NaN", [1, 2], {"a": 1},
        "$color.brand", "$color.brand/50", "$space.4", "$radius.card", "$shadow.soft", "$font.sans", "$a", "$ink", "$cycle", "$missing", "a\nb", 1e30, -0.0,
    ]);
    // The Rust engine never ends on a spacing or a weight that refers to itself: an alias of an
    // alias goes down this list, and only colors have a cycle.
    const ALIASES: &[&str] = &["color.brand", "space.4", "radius.card", "shadow.soft", "font.sans", "a", "ink", "missing"];
    let place = |name: &str| ALIASES.iter().position(|a| *a == name);
    let value_of = |random: &mut Random, name: &str| {
        loop {
            let value = random.of(&values);
            let to = value.as_str().and_then(|v| v.strip_prefix('$')).map(|v| v.split('/').next().unwrap_or(v));
            match to {
                Some("cycle") if !name.starts_with("color.") || place(name).is_some() => {}
                Some(to) if place(name).is_some_and(|own| place(to).is_some_and(|to| to <= own)) => {}
                _ => return value,
            }
        }
    };
    let types = json!(["color", "number", "string", "boolean", "text"]);
    let scopes = json!(["radius", "SPACING", "font size", "line_height", "color", "shadow", "nope", "weight"]);
    let kinds = json!([["default"], ["light", "dark"], ["small", "large"], ["desktop", "tablet", "mobile"], ["mobile", "desktop"], ["a", "b", "c"], ["Dark mode", "Light"]]);
    let Some(collections) = maquette["variables"].as_array_mut() else { return };
    for name in ["Kinds", "More", "Kinds 2"] {
        let modes = random.of(&kinds);
        let mut vars = Map::new();
        for _ in 0..random.below(12) {
            let name = random.of(&names);
            let name = name.as_str().unwrap_or_default();
            let mut value = value_of(random, name);
            if random.one_in(2) {
                let mut by_mode = Map::new();
                for mode in modes.as_array().into_iter().flatten().filter_map(Value::as_str) {
                    if !random.one_in(6) {
                        by_mode.insert(mode.into(), value_of(random, name));
                    }
                }
                value = Value::Object(by_mode);
            }
            if random.one_in(4) {
                let mut full = json!({"description": "d"});
                let key = if value.is_object() { "values" } else { "value" };
                full[key] = value;
                if random.one_in(2) {
                    full["type"] = random.of(&types);
                }
                if random.one_in(2) {
                    full["scope"] = random.of(&scopes);
                }
                value = full;
            }
            vars.insert(name.into(), value);
        }
        collections.push(json!({"name": name, "modes": modes, "vars": vars}));
    }
}

/// Text styles with any text property, some of them by device.
fn vary_styles(make: &mut Maker, maquette: &mut Value) {
    let Some(styles) = maquette["styles"]["text"].as_object_mut() else { return };
    let own = json!({"size": ["$text-size.big", 28], "lineHeight": ["$leading.wide", "1;} body{", 1.1], "font": ["$font.display"], "weight": ["$weight.strong"], "letterSpacing": ["$tracking.tight", "0;}em"]});
    for name in ["odd", "Big Title", "body", "東京", "title"] {
        let mut style = Map::new();
        make.fill(&mut style, "text", 3);
        for device in ["mobile", "tablet", "desktop"] {
            if make.random.one_in(3) {
                let mut own = Map::new();
                make.fill(&mut own, "text", 4);
                style.insert(device.into(), Value::Object(own));
            }
        }
        let mut style = [Value::Object(style)];
        hand_off(make.random, &own, &mut style);
        let [style] = style;
        if !make.random.one_in(4) {
            styles.insert(name.into(), style);
        }
    }
}

/// Writes a case: `components`, `mobile`, `tablet` and `desktop` layers, `variables`, `styles`.
fn write_case(case: &Value, folder: &Path) -> Fallible<()> {
    fs::create_dir_all(folder.join("pages"))?;
    let mut pages = vec![];
    for (id, kind, name, device) in [("p1", "components", "Components", json!(null)), ("p2", "mobile", "Mobile", json!([390, 844])), ("p3", "tablet", "Tablet", json!([768, 1024])), ("p4", "desktop", "Desktop", json!([1440, 900]))] {
        let mut page = json!({"id": id, "name": name, "kind": kind});
        if !device.is_null() {
            page["device"] = device;
        }
        pages.push(page);
        let layers = case.get(kind).cloned().unwrap_or(json!([]));
        fs::write(folder.join(format!("pages/{id}.json")), json!({"children": layers}).to_string())?;
    }
    let maquette = json!({
        "id": "case", "name": case.get("name").cloned().unwrap_or(json!("Shop")), "next_id": 1000, "pages": pages,
        "variables": case.get("variables").cloned().unwrap_or(json!([])), "styles": {"text": case.get("styles").cloned().unwrap_or(json!({}))},
    });
    fs::write(folder.join("maquette.json"), maquette.to_string())?;
    Ok(())
}

/// The shop of the tests of `codegen`, with more `screens` on its Mobile page and more `components`.
fn shop(screens: Value, components: Value) -> Value {
    let list = |v: Value| v.as_array().cloned().unwrap_or_default();
    let mut mobile = vec![json!({"id": "sec", "type": "section", "name": "Auth", "children": [
        {"id": "s1", "name": "Sign in", "layout": "column", "gap": 16, "padding": 24, "source": "src/pages/SignIn.tsx", "children": [
            {"id": "h", "as": "nav", "scroll": "sticky", "layout": "row", "justify": "between", "children": [
                {"id": "t", "text": "Hello {name}", "as": "h1", "color": "$color.text"},
                {"id": "dot", "type": "ellipse", "w": 8, "h": 8, "absolute": true, "right": 0, "y": 0, "fill": "#ef4444"}]},
            {"id": "cta", "of": "Button", "variant": {"tone": "primary"}, "props": {"label": "Sign in"}, "w": "fill", "link": "Home"}]},
        {"id": "s2", "name": "Home", "layout": "column", "children": []}]})];
    mobile.extend(list(screens));
    let mut all = vec![
        json!({"id": "b1", "name": "Button", "component": "Button", "variant": {"tone": "primary"}, "props": {"label": "Go"}, "layout": "row", "padding": [12, 20], "radius": "$radius.lg", "fill": "$color.primary", "as": "button",
            "source": "src/components/Button.tsx", "children": [{"id": "b1t", "text": "{label}", "textStyle": "body", "color": "#ffffff", "weight": 600}]}),
        json!({"id": "b2", "name": "Button ghost", "component": "Button", "variant": {"tone": "ghost"}, "props": {"label": "Go"}, "layout": "row", "children": [{"id": "b2t", "text": "{label}"}]}),
    ];
    all.extend(list(components));
    json!({
        "components": all, "mobile": mobile, "desktop": [{"id": "s9", "name": "Sign in", "w": 1440, "layout": "row", "children": []}],
        "variables": [{"name": "Theme", "modes": ["light"], "vars": {"color.primary": "#6366f1", "color.text": "#111827"}}], "styles": {"body": {"size": 16, "lineHeight": 1.5}},
    })
}

/// The maquettes of the unit tests, whose asserted values both engines then give.
fn cases() -> Vec<(&'static str, Value)> {
    let none = || json!([]);
    let named = |id: &str, name: &str| json!({"id": id, "name": name, "component": name, "w": 10, "h": 10});
    let mut three = shop(
        json!([{"id": "pm", "name": "Plans", "layout": "column", "children": [
            {"id": "pm1", "name": "Grid", "layout": "grid", "columns": 1, "gap": 16}, {"id": "pmb", "name": "Buy", "of": "Button", "props": {"label": "Buy"}, "w": "fill"},
            {"id": "pmt", "name": "Tip", "text": "Swipe", "maxLines": 1}, {"id": "pml", "name": "List", "layout": "column", "rowGap": 8}]}]),
        none(),
    );
    three["tablet"] = json!([{"id": "pt", "name": "Plans", "layout": "column", "children": [
        {"id": "pt1", "name": "Grid", "layout": "grid", "columns": 2, "gap": 16}, {"id": "ptb", "name": "Buy", "of": "Button", "props": {"label": "Buy now"}, "w": "fill"},
        {"id": "ptx", "name": "Promo", "layout": "row", "children": [{"id": "ptx1", "text": "Promo"}]}, {"id": "ptl", "name": "List", "layout": "column", "rowGap": 8}]}]);
    three["desktop"] = json!([{"id": "pd", "name": "Plans", "layout": "column", "children": [
        {"id": "pdb", "name": "Buy", "of": "Button", "props": {"label": "Buy"}, "w": 320}, {"id": "pd1", "name": "Grid", "layout": "grid", "gap": 16},
        {"id": "pdt", "name": "Tip", "text": "Swipe"}, {"id": "pdl", "name": "List", "layout": "column", "gap": 32}]}]);
    let tokens = json!([
        {"name": "Primitives", "modes": ["default"], "vars": {"gray.50": "#f9fafb", "gray.900": "#111827", "space.4": 16, "radius.md": 8, "font.sans": "Inter", "shadow.card": "0 4px 12px rgba(0,0,0,.1)",
            "radius.card": "1px;} body{background:red} :root{--a:1", "shadow.evil": "0 1 2 red /* x */"}},
        {"name": "Theme", "modes": ["light", "dark"], "vars": {"color.bg": {"light": "$gray.50", "dark": "$gray.900"}, "color.primary": "#4f46e5", "color.accent": {"type": "color", "values": {"light": "red;}", "dark": "#00ff00"}}}},
    ]);
    let devices = |modes: Value| {
        json!({"variables": [
            {"name": "Responsive", "modes": modes, "vars": {"font-size.title": {"mobile": 28, "tablet": 36, "desktop": 48}, "space.section": {"mobile": 24, "tablet": 48, "desktop": 64}}},
        ], "styles": {"title": {"size": "$font-size.title", "weight": 700, "lineHeight": 1.2}, "lead": {"size": 18, "lineHeight": 1.5, "tablet": {"size": 20}, "desktop": {"size": 22, "lineHeight": 1.4}}}})
    };
    let mut redefined = devices(json!(["desktop", "tablet", "mobile"]));
    if let Some(list) = redefined["variables"].as_array_mut() {
        list.push(json!({"name": "Primitives", "modes": ["default"], "vars": {"breakpoint.md": 800, "breakpoint.lg": 1024}}));
    }
    vec![
        ("screen", shop(none(), none())),
        ("inject", shop(json!([{"id": "x1", "name": "Evil\nfetch('//x') --> <img src=x onerror=alert(1)>", "layout": "column", "children": [
            {"id": "x2", "text": "Go", "link": "javascript:alert(1)"}, {"id": "x3", "of": "Button", "props": {"label": "Hi", "onClick={()=>fetch('//x')} x": "1", "aria-label": "ok"}},
            {"id": "x4", "as": "img", "children": [{"id": "x5", "text": "inside"}]}]}]), none())),
        ("names", shop(json!([{"id": "u1", "name": "Uses", "layout": "column", "children": [
            {"id": "u2", "of": "ボタン"}, {"id": "u3", "of": "カード"}, {"id": "u4", "of": "Button Primary"}, {"id": "u5", "of": "Button/Primary"}, {"id": "u6", "of": "2col"}]}]),
            json!([named("k1", "ボタン"), named("k2", "カード"), named("k3", "Button Primary"), named("k4", "Button/Primary"), named("k5", "2col")]))),
        ("nan", shop(json!([{"id": "x1", "name": "Odd", "layout": "column", "gap": "NaN", "padding": "1e300", "radius": "inf", "children": [{"id": "x2", "text": "Go", "size": "NaN", "letterSpacing": "inf"}]}]), none())),
        ("itself", shop(json!([{"id": "s3", "name": "Screen", "layout": "column", "children": [{"id": "s4", "of": "Tree"}]}]),
            json!([{"id": "t1", "name": "Tree", "component": "Tree", "layout": "row", "children": [{"id": "t2", "of": "Tree"}, {"id": "t3", "of": "Tree"}]}]))),
        ("responsive", json!({
            "styles": {"body": {"size": 16, "lineHeight": 1.5}, "title": {"size": 28, "desktop": {"size": 48}}, "lead": {"size": 20, "lineHeight": 1.2, "weight": 700}},
            "mobile": [{"id": "m1", "name": "Home", "w": 390, "layout": "column", "gap": 16, "padding": 16, "children": [
                {"id": "mt", "name": "Title", "text": "Welcome", "textStyle": "body", "as": "h1"},
                {"id": "mh", "name": "Hero", "layout": "column", "gap": 8, "w": "fill", "children": [{"id": "mi", "name": "Photo", "src": "hero.png", "w": "fill", "h": 200}, {"id": "mc", "name": "Copy", "text": "Short copy"}]},
                {"id": "mm", "name": "Menu", "icon": "menu"}, {"id": "mp", "name": "Plans", "text": "Plans", "textStyle": "title", "as": "h2"}, {"id": "mn", "name": "Lead", "text": "Lead", "textStyle": "lead"}]}],
            "desktop": [{"id": "d1", "name": "Home", "w": 1440, "layout": "row", "gap": 32, "padding": [32, 64], "children": [
                {"id": "dt", "name": "Title", "text": "Welcome", "textStyle": "body", "size": 32, "as": "h1"},
                {"id": "dh", "name": "Hero", "layout": "row", "gap": 8, "w": "fill", "children": [{"id": "di", "name": "Photo", "src": "hero.png", "w": "fill", "h": 400}, {"id": "dc", "name": "Copy", "text": "A longer copy"}]},
                {"id": "ds", "name": "Sidebar", "layout": "column", "w": 320, "children": [{"id": "dl", "name": "Links", "text": "Links"}]},
                {"id": "dp", "name": "Plans", "text": "Plans", "textStyle": "title", "size": 48, "as": "h2"}, {"id": "dn", "name": "Lead", "text": "Lead"}]}],
        })),
        ("three", three),
        ("fidelity", shop(json!([{"id": "f1", "name": "Fidelity", "layout": "horizontal", "justify": "space-between", "align": "baseline", "padding": [8, 16, 24], "children": [
            {"id": "f2", "text": "Styled", "textStyle": "body", "size": 14, "lineHeight": 24, "letterSpacing": "2%", "font": "Inter"},
            {"id": "f3", "layout": "column", "stroke": {"width": 2, "color": "$color.text", "sides": ["bottom"], "dash": [4, 2]}, "radius": "full"},
            {"id": "f4", "layout": "column", "stroke": ["1 #e5e7eb", "2 #000000"], "shadow": {"y": 4, "blur": 12, "color": "#0000001a"}}, {"id": "f5", "layout": "column", "stroke": "2 dashed $color.text"},
            {"id": "f6", "text": "Centered", "h": 40, "valign": "center", "lineHeight": 1.4, "fill": "#ef4444"}, {"id": "f7", "text": "One\nTwo", "paragraphSpacing": 12},
            {"id": "f8", "spans": [{"text": "Bold ", "weight": 700}, {"text": "link", "color": "$color.primary", "decoration": "underline"}]}]}]), none())),
        ("pills", shop(json!([{"id": "k1", "name": "Pills", "layout": "column", "children": [
            {"id": "k2", "layout": "row", "radius": "pill"}, {"id": "k3", "layout": "row", "radius": "50%"}, {"id": "k4", "layout": "row", "radius": "round", "fill": "#000/10"},
            {"id": "k5", "text": "Navy", "color": "navy"}, {"id": "k6", "layout": "row", "shadow": "0 2 4 0 #000/10", "stroke": "1 red"}]}]), none())),
        ("wrong", shop(json!([{"id": "w1", "as": "marquee", "scroll": "floaty", "source": "../x.tsx"}, {"id": "w2", "source": 3}, {"id": "w3", "source": " ~/x.tsx"}, {"id": "w4", "source": " "}, {"id": "w5", "source": "./app/page.tsx"}]), none())),
        ("tokens", json!({"name": "x */ require('child_process').execSync('id'); /*", "variables": tokens, "styles": {
            "h1": {"font": "Inter", "size": 32, "weight": 700, "lineHeight": 1.2}, "evil": {"size": 16, "lineHeight": "1;} body{background:red} :root{--x:1", "letterSpacing": "0;}body{background:red}em"}}})),
        ("devices", devices(json!(["mobile", "tablet", "desktop"]))),
        ("breakpoints", redefined),
    ]
}
