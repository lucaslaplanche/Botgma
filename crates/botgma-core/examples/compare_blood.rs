//! Draws maquettes with the Rust engine and with the Blood one (`blood-engine/`) and compares
//! what they write, character for character:
//!
//!     compare_blood <blood engine> random <count> [first seed]
//!     compare_blood <blood engine> maquette <maquette folder> [runs]
//!
//! The first draws made-up maquettes, one per seed, with every kind of layer and values of the
//! wrong kind; the second one a real one, and times both (in a release build). When the project
//! of a real one has an `expected.txt`, what the Rust engine draws is written there: it is what
//! the tests of the Blood engine expect.
use botgma_core::{render, store::Store, svg, text};
use serde_json::{Map, Value, json};
use std::{fmt::Write, fs, path::Path, process::Command, time::Instant};

type Fallible<T> = Result<T, Box<dyn std::error::Error>>;

fn main() -> Fallible<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str);
    let (Some(engine), Some(what), Some(subject)) = (arg(0), arg(1), arg(2)) else {
        return Err("usage: compare_blood <blood engine> random <count> [first seed] | maquette <folder> [runs]".into());
    };
    let number = |i: usize, other: u64| arg(i).map_or(Ok(other), str::parse);
    let work = std::env::temp_dir().join(format!("compare-blood-{}", std::process::id()));
    fs::create_dir_all(work.join("data/fonts"))?;
    text::init(&[work.join("data/fonts")]);
    let mut different = 0;
    if what == "random" {
        let first = number(3, 1)?;
        let count: u64 = subject.parse()?;
        for seed in first..first + count {
            let folder = work.join("ws/random");
            let _ = fs::remove_dir_all(&folder);
            write_maquette(&mut Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1), &folder.join("botgma"))?;
            let found = compare(engine, &work, &folder.join("botgma"), 1)?;
            if found > 0 {
                println!("seed {seed}: {found} pages differ");
            }
            different += found;
        }
        println!("{count} maquettes drawn by both engines, {different} pages differ");
    } else {
        different = compare(engine, &work, Path::new(subject), number(3, 1)? as usize)?;
    }
    fs::remove_dir_all(&work)?;
    if different > 0 { Err("the engines differ".into()) } else { Ok(()) }
}

/// Draws the maquette in `folder` with both engines; how many of its pages differ.
fn compare(engine: &str, work: &Path, folder: &Path, runs: usize) -> Fallible<usize> {
    let folder = &folder.canonicalize()?;
    let project = folder.parent().ok_or("a maquette is in a project's folder")?;
    let name = project.file_name().ok_or("a project's folder has a name")?.to_string_lossy().into_owned();
    let data = work.join("data");
    fs::write(data.join("config.json"), json!({"projects": {name.as_str(): project}}).to_string())?;
    let store = Store::open_at(data.clone(), work.join("ws"));
    let p = store.load(&name)?;
    let out = work.join("out");
    let _ = fs::remove_dir_all(&out);
    fs::create_dir_all(&out)?;
    let icons = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/lucide-icons.tsv");
    let done = Command::new(engine).args([folder.as_path(), Path::new(&name), &data.join("fonts"), &icons, &out]).arg(runs.to_string()).output()?;
    if !done.status.success() {
        return Err(format!("the Blood engine stopped: {}", String::from_utf8_lossy(&done.stderr)).into());
    }
    if runs > 1 {
        print!("Blood\n{}Rust\n", String::from_utf8_lossy(&done.stdout));
    }
    let mut different = 0;
    let mut all = String::new();
    for (i, page) in p.pages.iter().enumerate().filter(|(_, page)| !page.generated() && !page.children.is_empty()) {
        let mut times = vec![];
        let mut rust = String::new();
        for _ in 0..runs {
            let start = Instant::now();
            let v = render::page_parts(&store, &p, i);
            times.push(start.elapsed().as_secs_f64() * 1e3);
            rust = written(&v)?;
        }
        for warning in render::page(&store, &p, i, svg::Mode::Web, 0.0, false).warnings {
            writeln!(rust, "warning {warning}")?;
        }
        times.sort_by(f64::total_cmp);
        if runs > 1 {
            println!("{}\t{} bytes\tmedian {} ms", page.id, rust.len(), times[runs / 2]);
        }
        let blood = fs::read_to_string(out.join(format!("{}.txt", page.id)))?;
        if let Some((line, (r, b))) = rust.lines().zip(blood.lines().chain(std::iter::repeat(""))).enumerate().find(|(_, (r, b))| r != b) {
            let at = r.bytes().zip(b.bytes()).take_while(|(r, b)| r == b).count();
            let around = |s: &str| String::from_utf8_lossy(&s.as_bytes()[at.saturating_sub(120).min(s.len())..(at + 80).min(s.len())]).into_owned();
            println!("page {} line {}\n  Rust  {}\n  Blood {}", page.id, line + 1, around(r), around(b));
            different += 1;
        } else if rust != blood {
            println!("page {}: the Blood engine draws more", page.id);
            different += 1;
        }
        all += &rust;
    }
    let expected = project.join("expected.txt");
    if expected.exists() {
        fs::write(expected, all)?;
    }
    Ok(different)
}

/// What `blood-engine/main.blood` writes for a page.
fn written(v: &render::PageParts) -> Fallible<String> {
    let mut out = String::new();
    let (x, y, w, h) = v.bounds;
    writeln!(out, "bounds {x} {y} {w} {h}")?;
    for f in &v.frames {
        writeln!(out, "frame {f}")?;
    }
    for part in &v.parts {
        writeln!(out, "part {}\n{}", part.id, part.svg)?;
    }
    Ok(out)
}

/// The same numbers for a seed, on every machine (xorshift).
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % n
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    /// One of the values of a JSON list.
    fn of(&mut self, list: &Value) -> Value {
        let list = list.as_array().map_or(&[][..], Vec::as_slice);
        list[self.below(list.len())].clone()
    }

    fn text(&mut self, words: usize) -> String {
        const WORDS: &[&str] = &[
            "Le", "vif", "zéphyr", "jubile", "sur", "kumquats", "AVATAR", "To.", "We're", "offline/online", "co-op", "ﬁn",
            "Ñandú", "東京", "مرحبا", "😀", "e\u{301}", "100%", "a&b", "<tag>", "\"q\"", "straße", "ǆ", "İstanbul", "ΣΑΣ", "ΑΣ'Α", "Α.Σ",
            "x\u{a0}y", "supercalifragilisticexpialidocious", "\n", "\t", "  ", "\u{1}", "$$19", "$copy.cta",
        ];
        (0..1 + self.below(words)).map(|_| WORDS[self.below(WORDS.len())]).collect::<Vec<_>>().join(" ")
    }
}

/// Values for each property, some of them wrong; a layer gets a few of its kind's.
fn properties() -> Value {
    let color = json!(["#fff", "#123456", "#abcd", "red", "rgba(10,20,30,.4)", "rgb(10 20 30 / 50%)", "hsl(200, 50%, 40%)", "transparent", "$color.bg", "$color.text/50", "#000/10", "$color.missing", "nope"]);
    let fill = json!([
        "#fff", "#12345680", "$color.bg", "$color.text/50", "hsla(20,80%,50%,.3)", "nope", null, 12, [],
        "linear-gradient(135deg, #6366f1 0%, #ec4899 100%)", "linear-gradient(to top left, red, $color.text 55.5%, #0000)", "linear-gradient(#fff)",
        "radial-gradient(circle at 30% 30%, #fff, #000/50 60%, red)", {"type": "radial", "cx": 0.3, "cy": 0.6, "r": 0.9, "stops": ["#fff", "red"]},
        {"type": "linear", "angle": 33.3, "opacity": 0.5, "stops": [{"color": "#fff", "pos": 0.25}, {"color": "red", "pos": "40%"}]},
        {"type": "image", "src": "asset:pic.svg", "fit": "tile"}, {"type": "image", "src": "asset:pic.svg", "fit": "contain", "opacity": 0.5}, {"type": "image", "src": "asset:none.png"},
        ["#fff", "linear-gradient(90deg, red, blue)"],
    ]);
    let stroke = json!([
        "1 #e5e7eb", "2 dashed $color.text outside", "3px dotted red center", 2, "nope", [ "4 red", "1 #fff" ],
        {"width": 7.77, "color": "#000", "align": "outside", "dash": [4, 2], "cap": "round", "join": "a\"b"}, {"width": 2, "color": "red", "sides": ["top", "left"]},
        {"width": 3, "paint": "linear-gradient(90deg, red, blue)", "align": "center"}, {"style": "dotted", "dash": 3},
    ]);
    let shadow = json!([
        "0 4 12 0 rgba(0,0,0,.12)", "0 1 2 0 #0003, inset 0 2px 4px red", "$shadow.lg", "$shadow.card", "0 0 0 4 $color.text", "nope",
        {"x": 3, "y": -4, "blur": 12.5, "spread": -2, "color": "red", "inset": true}, [{"y": 4, "spread": 3}, "inset 0 2 0 #f00"],
    ]);
    json!({
        "any": {
            "name": ["Label", "Badge", "Icon", "Action", "A & B", "Ligne \"é\"", ""],
            "x": [0, 12.5, -40, "center", "50%", "$space.4"], "y": [0, 33.333, 250, "center", "10.5%"], "right": [0, 8], "bottom": [0, 7.77],
            "w": [0, 12, 120, 333.3, "hug", "fill", "fill:2", "50%", "80px", "$space.20"], "h": [0, 20, 64.5, "hug", "fill", "50%"],
            "minW": [40, 200], "maxW": [60, 150], "minH": [30, 90], "maxH": [20, 60], "rotation": [0, 45, -30.5, 180, "15"], "flipX": [true], "flipY": [true, false],
            "opacity": [0.5, 0, 0.333, -1, 2], "visible": [true, false, "$flags.off"], "absolute": [true], "alignSelf": ["start", "end", "center", "stretch"], "colSpan": [2, 9],
            "blend": ["multiply", "normal"], "blur": [4, 0, "$blur.md"], "backdropBlur": [8, 3.3], "mask": [true], "modes": [{"Theme": "dark"}],
            "filter": ["saturate(1.2) contrast(1.1) brightness(0.9)", "grayscale(1) sepia(.5) hue-rotate(30deg) invert(1)", "opacity(.5) blur(4)", "bad", "invert(20%) nope(3)"],
        },
        "shape": {
            "fill": fill, "stroke": stroke, "shadow": shadow, "radius": [4, "full", "$radius.lg", [1, 20, 3, 40], [8, 4], "50%", 9999], "cornerSmoothing": [0.6, 60],
        },
        "frame": {
            "layout": ["row", "column", "grid", "none"], "gap": [4, 10.5, "auto", "$space.4"], "padding": [8, [4, 12], [1, 2, 3, 4], ["$space.2", 5]],
            "align": ["center", "end", "stretch", "start"], "justify": ["center", "end", "between", "around", "evenly"], "wrap": [true], "rowGap": [3, 12], "colGap": [5],
            "columns": [2, 3, [60, "1fr", "2fr"], ["auto", 50]], "clip": [true, false],
        },
        "boolean": {"op": ["union", "subtract", "intersect", "exclude", "xor"]},
        "text": {
            "size": [10, 11.5, 16, "20px", 48, "$font-size.title"], "weight": [100, 400, 650, "bold", "$weight.medium"], "italic": [true], "color": color, "fill": fill,
            "font": ["Helvetica Neue", "Arial", "arial", "GEORGIA", "Georgia", "system-ui", "ui-monospace", "Times New Roman", "Nope Font", "Menlo", "Avenir Next"],
            "letterSpacing": [1, "2%", "0.05em", -0.5], "decoration": ["underline", "strikethrough"], "transform": ["uppercase", "lowercase", "capitalize"],
            "textStyle": ["h1", "body", "none", "resp"], "lineHeight": [1.2, "24px", "150%", 30, "$leading.snug"], "align": ["center", "right", "left"], "valign": ["center", "bottom"],
            "maxLines": [1, 2], "paragraphSpacing": [8], "list": ["bullet", "number"], "stroke": stroke, "shadow": shadow,
        },
        "icon": {"icon": ["search", "bell", "circle-alert", "Arrow Right", "nope"], "size": [16, 24.5], "color": fill, "strokeWidth": [1, 1.5]},
        "image": {"src": ["asset:pic.svg", "asset:none.png", "asset:../x.png", "placeholder"], "fit": ["cover", "contain", "fill", "tile"]},
        "path": {
            "d": ["M0 0L10 0L10 10Z", "M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20z", "M0 0C5 10 10-10 15 0S25 10 30 0Q35 5 40 0T50 0", "M1.5.5-2-3 4e1,2", "M0 0 A 25 15 -30 0 1 50 25 L", "bad", ""],
            "viewBox": [[0, 0, 24, 24], "0 0 50 50"], "fillRule": ["evenodd"], "arrow": ["end"],
        },
        "line": {"x2": [120, 0, -7.5], "y2": [40, 0], "arrow": ["end", "start", "both"], "stroke": stroke},
        "star": {"sides": [3, 8, 2], "points": [4, 7], "innerRadius": [0.3, 0.8]},
        "ellipse": {"arc": [{"start": -90, "end": 180, "inner": 0.6}, {"end": 120}, {"inner": 50}, {"start": 300, "end": 20}]},
        "svg": {
            "svg": [
                "<svg viewBox='0 0 24 24'><path d='M0 0h24v24H0z' fill='currentColor' onclick='x()'/><script>1</script></svg>",
                "<svg width='40' height='20'><defs><linearGradient id='g'><stop offset='0'/></linearGradient></defs><rect fill='url(#g)' width='40' height='20'/><use href='#g'/><a href='http://x'><text>a &amp; b &#233;</text></a></svg>",
                "<svg><!-- c --><g class=\"x\" style=\"fill:url('#z')\"><circle r='4'/></g></svg>", "<svg", "<svg>é", "not svg",
                "<?xml version='1.0' encoding=\"UTF-8\"?><svg viewBox='0 0 9 9' aria-label='ÀB'><title>it’s — fine &#0000000060;</title></svg>",
            ],
            "color": color,
        },
        "instance": {
            "of": ["Button", "Card", "Loop", "Missing"], "variant": [{"size": "lg"}, {"size": "sm", "state": "hover"}, {"state": "none"}], "props": [{"label": "To", "show": false}, {"n": 4.5}],
            "overrides": [{"Label": "New"}, {"Badge": false}, {"Icon": "bell"}, {"Label": {"color": "#f00", "size": 30}}, {"Card/Action/Label": "Deep"}, {"Action": {"props": {"label": "Open"}, "variant": {"size": "lg"}}}],
        },
    })
}

struct Maker<'r> {
    random: &'r mut Random,
    properties: Value,
    ids: usize,
}

impl Maker<'_> {
    fn id(&mut self) -> String {
        self.ids += 1;
        format!("n{}", self.ids)
    }

    /// Gives `layer` about one in `rarity` of the properties of `kind`.
    fn fill(&mut self, layer: &mut Map<String, Value>, kind: &str, rarity: usize) {
        let of_kind = self.properties[kind].as_object().cloned().unwrap_or_default();
        for (key, values) in of_kind {
            if self.random.one_in(rarity) {
                layer.insert(key, self.random.of(&values));
            }
        }
        let wrong = json!([null, true, 0, -1, 1e30, 1234567.8, "", "x", "NaN", "$", "{", "rgb(", "50%", "é", [], [1], ["a"], {}, {"value": 3}, "1 2 3 4 5 6 7"]);
        if self.random.one_in(12) {
            let keys: Vec<Value> = layer.keys().filter(|k| !["id", "type", "children"].contains(&k.as_str())).map(|k| json!(k)).collect();
            if !keys.is_empty()
                && let Some(key) = self.random.of(&json!(keys)).as_str()
            {
                layer.insert(key.into(), self.random.of(&wrong));
            }
        }
    }

    fn layer(&mut self, depth: usize) -> Value {
        const KINDS: &[&str] = &[
            "frame", "frame", "frame", "frame", "frame", "text", "text", "text", "text", "text", "rect", "ellipse", "icon", "image", "svg", "path", "line", "polygon",
            "star", "group", "boolean", "triangle", "arrow", "section", "instance", "instance",
        ];
        let mut kind = KINDS[self.random.below(KINDS.len())];
        let holds = ["frame", "group", "boolean", "section"].contains(&kind);
        if holds && depth == 0 {
            kind = "text";
        }
        let mut layer = Map::from_iter([("id".into(), json!(self.id())), ("type".into(), json!(kind))]);
        if self.random.one_in(40) {
            layer.remove("id");
        }
        self.fill(&mut layer, "any", 6);
        match kind {
            "text" => {
                layer.insert("text".into(), json!(self.random.text(14)));
                self.fill(&mut layer, "text", 5);
                if self.random.one_in(5) {
                    let mut span = Map::from_iter([("text".into(), json!(self.random.text(4)))]);
                    self.fill(&mut span, "text", 4);
                    layer.insert("spans".into(), json!([self.random.text(3), span, self.random.text(2)]));
                }
            }
            "icon" | "svg" | "instance" | "line" => self.fill(&mut layer, kind, 2),
            "arrow" => self.fill(&mut layer, "line", 2),
            _ => {
                self.fill(&mut layer, "shape", 4);
                self.fill(&mut layer, if matches!(kind, "polygon" | "triangle") { "star" } else { kind }, 2);
            }
        }
        if holds && depth > 0 {
            let children: Vec<Value> = (0..self.random.below(6)).map(|_| self.layer(depth - 1)).collect();
            layer.insert("children".into(), json!(children));
        }
        Value::Object(layer)
    }

    fn component(&mut self, name: &str, variant: Value) -> Value {
        let children = json!([self.layer(1), {"id": self.id(), "name": "Label", "text": "{label}", "visible": "{show}"}, self.layer(0), {"id": self.id(), "name": "Action", "of": "Loop"}]);
        json!({"id": self.id(), "type": "frame", "layout": "row", "name": name, "component": name, "variant": variant, "props": {"label": "Default", "show": true}, "children": children})
    }

    fn components(&mut self) -> Value {
        let button = [json!({"size": "sm", "state": "default"}), json!({"size": "lg", "state": "default"}), json!({"size": "sm", "state": "hover"})].map(|v| self.component("Button", v));
        let set = json!({"id": self.id(), "type": "frame", "set": true, "name": "Button", "layout": "row", "gap": 20, "children": button});
        json!([set, {"id": self.id(), "type": "section", "name": "Mobile", "y": 900, "children": [self.component("Card", json!({}))]}, self.component("Loop", json!({}))])
    }
}

/// Writes a made-up maquette: its components, then a page for each device.
fn write_maquette(random: &mut Random, folder: &Path) -> Fallible<()> {
    fs::create_dir_all(folder.join("pages"))?;
    fs::create_dir_all(folder.join("assets"))?;
    fs::write(folder.join("assets/pic.svg"), "<svg xmlns='http://www.w3.org/2000/svg' width='30' height='15'/>")?;
    let mut make = Maker { random, properties: properties(), ids: 0 };
    let mut pages = vec![json!({"id": "p1", "name": "Components", "kind": "components"})];
    fs::write(folder.join("pages/p1.json"), json!({"children": make.components()}).to_string())?;
    for (i, (kind, device)) in [("mobile", [390, 844]), ("tablet", [768, 1024]), ("desktop", [1440, 900])].into_iter().enumerate() {
        let id = format!("p{}", i + 2);
        let layers: Vec<Value> = (0..12).map(|_| make.layer(4)).collect();
        fs::write(folder.join(format!("pages/{id}.json")), json!({"children": layers}).to_string())?;
        let modes = if make.random.one_in(3) { json!({"Theme": "dark"}) } else { json!({}) };
        pages.push(json!({"id": id, "name": kind, "kind": kind, "device": device, "modes": modes}));
    }
    let maquette = json!({
        "id": "drawn", "name": "Drawn", "next_id": 100_000, "pages": pages,
        "variables": [
            {"name": "Theme", "modes": ["light", "dark"], "vars": {"color.bg": {"light": "#ffffff", "dark": "#0b0b0f"}, "color.text": {"light": "$ink", "dark": "$color.bg"}, "shadow.card": "0 4 12 0 #0000001a", "flags.off": false, "copy.cta": "Buy"}},
            {"name": "Base", "modes": ["default"], "vars": {"ink": "#111827", "cycle": "$cycle"}},
            {"name": "Responsive", "modes": ["mobile", "tablet", "desktop"], "vars": {"font-size.title": {"mobile": 28, "tablet": 36, "desktop": 48}}},
        ],
        "styles": {"text": {
            "h1": {"font": "Georgia", "size": 32, "weight": 700, "lineHeight": 1.2, "letterSpacing": "-1%"}, "body": {"size": 15, "lineHeight": 1.5, "color": "$color.text"},
            "resp": {"size": 14, "tablet": {"size": 18}, "desktop": {"size": 22, "weight": 600}},
        }},
    });
    fs::write(folder.join("maquette.json"), maquette.to_string())?;
    Ok(())
}
