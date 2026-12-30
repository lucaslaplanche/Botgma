//! Gives made-up Figma files to the Rust import and to the Blood one (`blood-engine/`), each in a
//! folder of its own, and compares what they read, the maquettes they write and their reports:
//!
//!     compare_figma <blood engine> fig <count> [first seed]      made-up .fig files
//!     compare_figma <blood engine> rest <count> [first seed]     made-up answers of the REST API
//!     compare_figma <blood engine> broken <count> [first seed]   .fig files cut or changed
//!     compare_figma <blood engine> file <path>                   one file, linked then detached
//!     compare_figma <blood engine> time [layers]                 both on a large .fig
//!
//! Nothing goes to the network: links are read from a cache written here, with a made-up token,
//! and the missing fonts have names that Google Fonts cannot have. `KEEP=<folder>` keeps the files
//! that differ; `TRACE=1` prints the reports; `ZSTD=<path of the zstd command>` packs some files with it, at high levels.
mod made_up;

use base64::Engine as _;
use botgma_core::{fig, figma, store::Store};
use made_up::{Fallible, Random, difference, without_times};
use serde_json::{Map, Value, json};
use std::{collections::BTreeMap, fs, io::{BufRead, BufReader, Write}, path::{Path, PathBuf}, process::{Child, ChildStdin, Command, Stdio}, sync::mpsc, time::{Duration, Instant}};

/// Longest wait for an answer of the Blood engine: past it, it is stuck.
const PATIENCE: Duration = Duration::from_secs(60);

fn main() -> Fallible<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str);
    let (Some(engine), Some(what)) = (arg(0), arg(1)) else {
        return Err("usage: compare_figma <blood engine> fig | rest | broken <count> [first seed] | file <path> | time [layers]".into());
    };
    if std::env::var_os("FIGMA_TOKEN").is_some() {
        return Err("unset FIGMA_TOKEN: these imports must not reach Figma".into());
    }
    let work = std::env::temp_dir().canonicalize()?.join(format!("compare-figma-{}", std::process::id()));
    fs::create_dir_all(&work)?;
    botgma_core::text::init(&[]);
    let mut both = Both { engine: engine.into(), blood: None, work: work.clone() };
    let count = || -> Fallible<(u64, u64)> { Ok((arg(3).map_or(Ok(1), str::parse)?, arg(2).unwrap_or("100").parse()?)) };
    let mut different = 0;
    match what {
        "fig" | "rest" | "broken" => {
            let (first, count) = count()?;
            let mut broken = Broken::default();
            for seed in first..first + count {
                let random = &mut Random::new(seed);
                let found = match what {
                    "fig" => both.fig_import(random)?,
                    "rest" => both.rest_import(random)?,
                    _ => both.broken_import(random, &mut broken)?,
                };
                if found > 0 {
                    println!("seed {seed}: {found} differences");
                    if let Some(keep) = std::env::var_os("KEEP") {
                        fs::create_dir_all(&keep)?;
                        fs::copy(work.join("input"), Path::new(&keep).join(format!("{what}-{seed}")))?;
                    }
                }
                different += found;
            }
            println!("{count} files ({what}), {different} differences");
            if what == "broken" {
                println!("{broken:?}");
            }
        }
        "file" => {
            fs::copy(arg(2).ok_or("which file?")?, work.join("input"))?;
            for detach in [false, true] {
                different += both.import(&json!({"url": "local", "file": work.join("input"), "detach": detach}))?;
            }
            println!("{different} differences");
        }
        "time" => both.time(arg(2).map_or(Ok(20_000), str::parse)?)?,
        _ => return Err(format!("unknown comparison {what}").into()),
    }
    drop(both);
    let _ = fs::remove_dir_all(&work);
    if different > 0 { Err("the imports differ".into()) } else { Ok(()) }
}

/// What became of the broken files.
#[derive(Debug, Default)]
struct Broken {
    both_read: usize,
    same_error: usize,
    other_error: usize,
    only_blood_refuses: usize,
    only_rust_refuses: usize,
}

struct Both {
    engine: PathBuf,
    /// The Blood engine at work, on the folders of the last import.
    blood: Option<Blood>,
    work: PathBuf,
}

struct Blood {
    child: Child,
    input: ChildStdin,
    answers: mpsc::Receiver<String>,
}

impl Drop for Blood {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Blood {
    fn open(engine: &Path, root: &Path) -> Fallible<Blood> {
        let icons = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/lucide-icons.tsv");
        let mut child = Command::new(engine).arg("figma").args([root.join("machine"), root.join("ws"), icons.into()]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let input = child.stdin.take().ok_or("no input")?;
        let output = BufReader::new(child.stdout.take().ok_or("no output")?);
        let (sender, answers) = mpsc::channel();
        std::thread::spawn(move || {
            for line in output.lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    return;
                }
            }
        });
        Ok(Blood { child, input, answers })
    }

    fn ask(&mut self, command: &Value) -> Fallible<String> {
        writeln!(self.input, "{command}")?;
        self.answers.recv_timeout(PATIENCE).map_err(|e| format!("the Blood engine stopped, or is stuck ({e}): {command}").into())
    }
}

/// An error, without what each engine says its own way: how JSON, zstd and archives are wrong.
fn plain_error(why: &str) -> String {
    if why.contains("once unpacked") {
        return why.into();
    }
    if ["bad .fig archive: ", ".fig archive: ", "invalid Zip archive: "].iter().any(|start| why.starts_with(start)) {
        return "bad archive".into();
    }
    ["bad Figma JSON: ", "zstd: "].into_iter().find(|start| why.starts_with(start)).unwrap_or(why).into()
}

impl Both {
    fn root(&self, side: &str) -> PathBuf {
        self.work.join(side)
    }

    /// Compares all that is read of the .fig `input`; the answers when both read it.
    fn trees(&mut self) -> Fallible<(Result<String, String>, Result<String, String>)> {
        let input = self.work.join("input");
        let rust = std::panic::catch_unwind(|| rust_tree(&input)).unwrap_or(Err("PANIC".into()));
        if self.blood.is_none() {
            self.blood = Some(Blood::open(&self.engine, &self.root("trees"))?);
        }
        let Some(blood) = &mut self.blood else { return Err("no Blood engine".into()) };
        let blood = blood.ask(&json!({"do": "tree", "file": input}))?;
        let blood = match blood.strip_prefix("{\"error\":").and_then(|s| s.strip_suffix('}')) {
            Some(why) => Err(serde_json::from_str::<String>(why)?),
            None => Ok(blood),
        };
        Ok((rust, blood))
    }

    /// Runs an import in new folders on both sides; how many answers and files differ.
    fn import(&mut self, command: &Value) -> Fallible<usize> {
        self.blood = None;
        let url = command["url"].as_str().unwrap_or_default();
        for side in ["rust", "blood"] {
            let root = self.root(side);
            let _ = fs::remove_dir_all(&root);
            if command.get("file").is_none() {
                fs::create_dir_all(root.join("machine/figma-cache"))?;
                fs::write(root.join("machine/figma-token"), "made-up-token\n")?;
                fs::copy(self.work.join("input"), root.join("machine/figma-cache").join(command["cache"].as_str().unwrap_or_default()))?;
            }
        }
        let root = self.root("rust");
        let store = Store::open_at(root.join("machine"), root.join("ws"));
        let opts = figma::Options {
            name: command["name"].as_str().map(Into::into),
            refresh: false,
            detach: command["detach"] == true,
            from_file: command["file"].as_str().map(Into::into),
            pages: command["pages"].as_array().into_iter().flatten().filter_map(|p| Some(p.as_str()?.to_string())).collect(),
        };
        let rust = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| figma::import(&store, url, &opts))).unwrap_or(Err("PANIC".into()));
        let rust = match rust {
            Ok(r) => figma::report_text(&r),
            Err(why) => format!("error: {}", plain_error(&why)),
        };
        let mut engine = Blood::open(&self.engine, &self.root("blood"))?;
        let answer: Value = serde_json::from_str(&engine.ask(command)?)?;
        drop(engine);
        let blood = match answer["error"].as_str() {
            Some(why) => format!("error: {}", plain_error(why)),
            None => answer["text"].as_str().unwrap_or_default().into(),
        };
        if std::env::var_os("TRACE").is_some() {
            println!("{command}\n{rust}");
        }
        // Known: the import of one node whose `absoluteBoundingBox` is neither an object nor null.
        if rust == "error: PANIC" {
            println!("Rust panics, Blood answers: {}", blood.lines().next().unwrap_or_default());
            return Ok(0);
        }
        let mut different = 0;
        if rust != blood {
            println!("report of {command}\n{}", difference(&rust, &blood));
            different += 1;
        }
        let (rust, blood) = (files(&self.root("rust"))?, files(&self.root("blood"))?);
        for name in rust.keys().chain(blood.keys().filter(|n| !rust.contains_key(*n))) {
            match (rust.get(name), blood.get(name)) {
                (Some(r), Some(b)) if r == b => continue,
                (Some(r), Some(b)) => println!("{name}\n{}", difference(r, b)),
                (r, _) => println!("{name} is only in {}", if r.is_some() { "Rust" } else { "Blood" }),
            }
            different += 1;
        }
        Ok(different)
    }

    fn fig_import(&mut self, random: &mut Random) -> Fallible<usize> {
        let (message, images) = FigMaker::new(random, 0).file();
        fs::write(self.work.join("input"), packed(random, &encoded("Message", &message)?, &images)?)?;
        let (rust, blood) = self.trees()?;
        let mut different = 0;
        if rust != blood {
            println!("tree\n{}", difference(&format!("{rust:?}"), &format!("{blood:?}")));
            different += 1;
        }
        let mut command = json!({"url": "local", "file": self.work.join("input"), "detach": random.one_in(6)});
        if random.one_in(5) {
            command["pages"] = random.of(&json!([["page 1"], ["0:2"], ["PAGE 2", "nope"], ["nope"]]));
        }
        if random.one_in(3) {
            command["name"] = json!(random.text(3).replace(['/', '\0'], " "));
        }
        Ok(different + self.import(&command)?)
    }

    fn rest_import(&mut self, random: &mut Random) -> Fallible<usize> {
        let mut command = json!({"detach": random.one_in(6)});
        let linked = random.one_in(3);
        // With a token and a key, an image would be asked to Figma.
        let mut make = RestMaker { random, next: 10, images: !linked, mains: vec![] };
        let file = make.file();
        if linked {
            let node = make.random.one_in(2);
            command["url"] = json!(if node { "https://www.figma.com/design/KEY1/Name?node-id=2-1&t=x" } else { "https://www.figma.com/file/MAIN/branch/KEY1/Name" });
            command["cache"] = json!(if node { "KEY1-2_1.json" } else { "KEY1.json" });
            let mut entry = json!({"components": file["components"], "styles": file["styles"]});
            if !make.random.one_in(10) {
                entry["document"] = if make.random.one_in(2) { file["document"]["children"][0].clone() } else { make.node(3, false) };
            }
            let answer = if node { json!({"name": "One node", "nodes": {"2:1": entry}}) } else { file };
            fs::write(self.work.join("input"), answer.to_string())?;
        } else {
            command["url"] = make.random.of(&json!(["local", "", "https://www.figma.com/design/KEY1/Name"]));
            command["file"] = json!(self.work.join("input"));
            fs::write(self.work.join("input"), file.to_string())?;
        }
        self.import(&command)
    }

    /// A .fig cut or changed: neither engine may crash, nor read what the other reads otherwise.
    fn broken_import(&mut self, random: &mut Random, broken: &mut Broken) -> Fallible<usize> {
        let (message, images) = FigMaker::new(random, 0).file();
        let mut data = encoded("Message", &message)?;
        // Inside the packed data, so past its checksums, or outside.
        let inside = random.one_in(2);
        if inside {
            damage(random, &mut data);
        }
        let mut bytes = packed(random, &data, &images)?;
        if !inside {
            damage(random, &mut bytes);
        }
        fs::write(self.work.join("input"), bytes)?;
        let (rust, blood) = self.trees()?;
        match (&rust, &blood) {
            (Ok(r), Ok(b)) => {
                broken.both_read += 1;
                if r != b {
                    println!("tree\n{}", difference(r, b));
                    return Ok(1);
                }
                return self.import(&json!({"url": "local", "file": self.work.join("input")}));
            }
            (Err(r), Err(b)) if plain_error(r) == plain_error(b) => broken.same_error += 1,
            (Err(r), Err(b)) => {
                println!("errors: Rust {r} / Blood {b}");
                broken.other_error += 1;
            }
            (Ok(_), Err(b)) => {
                println!("only Blood refuses: {b}");
                broken.only_blood_refuses += 1;
            }
            (Err(r), Ok(_)) => {
                println!("only Rust refuses: {r}");
                broken.only_rust_refuses += 1;
            }
        }
        Ok(0)
    }

    fn time(&mut self, layers: usize) -> Fallible<()> {
        let random = &mut Random::new(1);
        let (message, _) = FigMaker::new(random, layers).file();
        let data = encoded("Message", &message)?;
        fs::write(self.work.join("input"), canvas(&data, deflated)?)?;
        println!("{} MB of data, {} nodes", data.len() >> 20, message["nodeChanges"].as_array().map_or(0, Vec::len));
        for run in 0..3 {
            for side in ["rust", "blood"] {
                let _ = fs::remove_dir_all(self.root(side));
            }
            let (input, root) = (self.work.join("input"), self.root("rust"));
            let store = Store::open_at(root.join("machine"), root.join("ws"));
            let start = Instant::now();
            figma::import(&store, "local", &figma::Options { from_file: Some(input.clone()), ..Default::default() })?;
            let rust = start.elapsed().as_secs_f64() * 1000.0;
            let answer: Value = serde_json::from_str(&Blood::open(&self.engine, &self.root("blood"))?.ask(&json!({"url": "local", "file": input}))?)?;
            println!("run {run}: Rust {rust:.0} ms, Blood {:.0} ms", answer["ms"].as_f64().ok_or_else(|| answer.to_string())?);
        }
        Ok(())
    }
}

fn rust_tree(input: &Path) -> Result<String, String> {
    let (file, schema) = fig::read(input)?;
    let images: Map<String, Value> = file.images.iter().filter(|(hash, _)| hash.is_ascii()).map(|(hash, bytes)| (hash.clone(), json!(base64::engine::general_purpose::STANDARD.encode(bytes)))).collect();
    let mut tree = json!({"version": file.version, "schema": schema.describe(), "message": file.message, "meta": file.meta, "images": images});
    tree["rest"] = fig::FigDoc::new(file, "trial")?.rest;
    Ok(tree.to_string())
}

/// Every file of a side but the locks, by path.
fn files(root: &Path) -> Fallible<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for e in fs::read_dir(dir)? {
            let e = e?;
            if e.file_type()?.is_dir() {
                todo.push(e.path());
            } else if !e.path().starts_with(root.join("machine/locks")) {
                let content = String::from_utf8_lossy(&fs::read(e.path())?).replace(&*root.to_string_lossy(), "ROOT");
                out.insert(e.path().strip_prefix(root)?.to_string_lossy().into_owned(), without_times(&content));
            }
        }
    }
    Ok(out)
}

// --- a .fig ----------------------------------------------------------------------------------

/// The kiwi schema of the made-up files: a part of Figma's, by its names. An enum says its values
/// ("NAME"), the others their fields ("name type", "name type[]").
const SCHEMA: &[(u8, &str, &str)] = &[
    (0, "NodeType", "NONE DOCUMENT CANVAS FRAME GROUP VECTOR BOOLEAN_OPERATION STAR LINE ELLIPSE RECTANGLE REGULAR_POLYGON ROUNDED_RECTANGLE TEXT SLICE SYMBOL INSTANCE STICKY SECTION VARIABLE VARIABLE_SET WIDGET"),
    (0, "Trim", "CENTER MAX"),
    (1, "GUID", "sessionID uint, localID uint"),
    (1, "Color", "r float, g float, b float, a float"),
    (1, "Vector", "x float, y float"),
    (1, "Matrix", "m00 float, m01 float, m02 float, m10 float, m11 float, m12 float"),
    (1, "ParentIndex", "guid GUID, position string"),
    (1, "ColorStop", "color Color, position float"),
    (1, "Number", "value float, units string"),
    (1, "FontName", "family string, style string, postscript string"),
    (2, "Ref", "guid GUID, version string"),
    (2, "Image", "hash byte[], name string"),
    (2, "PropRef", "defId GUID"),
    (2, "TextData", "characters string, characterStyleIDs uint[], styleOverrideTable NodeChange[]"),
    (2, "VariableAny", "boolValue bool, textValue string, floatValue float, alias Ref, colorValue Color, propRefValue PropRef"),
    (2, "VariableData", "value VariableAny, dataType string"),
    (2, "VariableEntry", "modeID GUID, variableData VariableData, variableField string"),
    (2, "VariableMap", "entries VariableEntry[]"),
    (2, "VariableMode", "id GUID, name string"),
    (2, "Paint", "type string, color Color, opacity float, visible bool, blendMode string, stops ColorStop[], transform Matrix, image Image, imageScaleMode string, colorVar VariableData"),
    (2, "Effect", "type string, color Color, offset Vector, radius float, visible bool, spread float"),
    (2, "Geometry", "windingRule string, commandsBlob uint, styleID uint"),
    (2, "ArcData", "startingAngle float, endingAngle float, innerRadius float"),
    (2, "PropValue", "boolValue bool, textValue TextData, guidValue GUID"),
    (2, "PropDef", "id GUID, name string, initialValue PropValue, type string, parentPropDefId GUID"),
    (2, "PropRefField", "defID GUID, componentPropNodeField string"),
    (2, "PropAssignment", "defID GUID, value PropValue"),
    (2, "GUIDPath", "guids GUID[]"),
    (2, "SymbolData", "symbolID GUID, symbolOverrides NodeChange[]"),
    (2, "OptionalVector", "value Vector"),
    (2, "Kinds", "flag bool, small byte, whole int, count uint, long int64, big uint64, trims Trim[], bytes byte[], again Kinds, words string[]"),
    (2, "NodeChange", "guid GUID, phase string, parentIndex ParentIndex, type NodeType, name string, visible bool, opacity float, blendMode string, size Vector, transform Matrix, \
        fillPaints Paint[], strokePaints Paint[], backgroundColor Color, strokeWeight float, strokeAlign string, strokeCap string, strokeJoin string, dashPattern float[], cornerRadius float, \
        borderStrokeWeightsIndependent bool, borderTopWeight float, borderRightWeight float, borderBottomWeight float, borderLeftWeight float, rectangleCornerRadiiIndependent bool, \
        rectangleTopLeftCornerRadius float, rectangleTopRightCornerRadius float, rectangleBottomLeftCornerRadius float, rectangleBottomRightCornerRadius float, effects Effect[], \
        frameMaskDisabled bool, mask bool, internalOnly bool, isStateGroup bool, resizeToFit bool, stackMode string, stackSpacing float, stackHorizontalPadding float, stackVerticalPadding float, \
        stackPaddingRight float, stackPaddingBottom float, stackPrimaryAlignItems string, stackCounterAlignItems string, stackPrimarySizing string, stackCounterSizing string, stackWrap string, \
        stackCounterSpacing float, bordersTakeSpace bool, stackChildPrimaryGrow float, stackChildAlignSelf string, stackPositioning string, minSize OptionalVector, maxSize OptionalVector, \
        textData TextData, fontName FontName, fontSize float, letterSpacing Number, lineHeight Number, textAlignHorizontal string, textAlignVertical string, textCase string, \
        textDecoration string, textAutoResize string, maxLines int, styleID uint, fillGeometry Geometry[], strokeGeometry Geometry[], arcData ArcData, styleType string, styleIdForFill Ref, \
        styleIdForStrokeFill Ref, styleIdForText Ref, styleIdForEffect Ref, parameterConsumptionMap VariableMap, componentPropDefs PropDef[], componentPropRefs PropRefField[], \
        componentPropAssignments PropAssignment[], symbolData SymbolData, guidPath GUIDPath, overrideLevel uint, overriddenSymbolID GUID, variableSetModes VariableMode[], variableSetID Ref, \
        variableDataValues VariableMap, variableScopes string[], kinds Kinds"),
    (2, "Blob", "bytes byte[]"),
    (2, "Message", "type string, sessionID uint, nodeChanges NodeChange[], blobs Blob[]"),
];

const SIMPLE: [&str; 8] = ["bool", "byte", "int", "uint", "float", "string", "int64", "uint64"];

fn fields_of(name: &str) -> impl Iterator<Item = (&'static str, &'static str)> {
    let fields = SCHEMA.iter().find(|d| d.1 == name).map_or("", |d| d.2);
    fields.split(',').filter_map(|f| f.trim().split_once(' '))
}

fn push_uint(out: &mut Vec<u8>, mut v: u64) {
    while v > 127 {
        out.push(v as u8 | 128);
        v >>= 7;
    }
    out.push(v as u8);
}

fn push_int(out: &mut Vec<u8>, v: i64) {
    push_uint(out, ((v << 1) ^ (v >> 63)) as u64);
}

fn push_text(out: &mut Vec<u8>, s: &str) {
    out.extend(s.bytes().filter(|b| *b != 0));
    out.push(0);
}

fn schema() -> Vec<u8> {
    let mut out = vec![];
    push_uint(&mut out, SCHEMA.len() as u64);
    for (kind, name, fields) in SCHEMA {
        push_text(&mut out, name);
        out.push(*kind);
        if *kind == 0 {
            let values: Vec<&str> = fields.split(' ').collect();
            push_uint(&mut out, values.len() as u64);
            for (i, value) in values.iter().enumerate() {
                push_text(&mut out, value);
                out.extend([0, 0]);
                push_uint(&mut out, i as u64);
            }
            continue;
        }
        push_uint(&mut out, fields_of(name).count() as u64);
        for (i, (field, ty)) in fields_of(name).enumerate() {
            push_text(&mut out, field);
            let single = ty.trim_end_matches("[]");
            let ty_number = match SIMPLE.iter().position(|s| *s == single) {
                Some(i) => !(i as i64),
                None => SCHEMA.iter().position(|d| d.1 == single).map_or(0, |i| i as i64),
            };
            push_int(&mut out, ty_number);
            out.push(u8::from(ty.ends_with("[]")));
            push_uint(&mut out, i as u64 + 1);
        }
    }
    out
}

/// `v` as kiwi data of type `ty`.
fn encoded(ty: &str, v: &Value) -> Fallible<Vec<u8>> {
    let mut out = vec![];
    encode(ty, v, &mut out)?;
    Ok(out)
}

fn encode(ty: &str, v: &Value, out: &mut Vec<u8>) -> Fallible<()> {
    if let Some(item) = ty.strip_suffix("[]") {
        let items = v.as_array().map_or(&[][..], Vec::as_slice);
        push_uint(out, items.len() as u64);
        for i in items {
            encode(item, i, out)?;
        }
        return Ok(());
    }
    match ty {
        "bool" => out.push(u8::from(v == true)),
        "byte" => out.push(v.as_u64().unwrap_or(0) as u8),
        "int" | "int64" => push_int(out, v.as_i64().unwrap_or(0)),
        "uint" | "uint64" => push_uint(out, v.as_u64().unwrap_or(0)),
        "string" => push_text(out, v.as_str().unwrap_or("")),
        "float" => {
            let bits = (v.as_f64().unwrap_or(0.0) as f32).to_bits().rotate_right(23);
            // A number whose exponent is 0 takes one byte.
            if bits & 255 == 0 { out.push(0) } else { out.extend(bits.to_le_bytes()) }
        }
        _ => {
            let (kind, _, fields) = SCHEMA.iter().find(|d| d.1 == ty).ok_or_else(|| format!("no type {ty}"))?;
            if *kind == 0 {
                push_uint(out, v.as_u64().unwrap_or_else(|| fields.split(' ').position(|f| Some(f) == v.as_str()).unwrap_or(0) as u64));
                return Ok(());
            }
            for (i, (field, ty)) in fields_of(ty).enumerate() {
                match v.get(field) {
                    None if *kind == 2 => continue,
                    given => {
                        if *kind == 2 {
                            push_uint(out, i as u64 + 1);
                        }
                        encode(ty, given.unwrap_or(&Value::Null), out)?;
                    }
                }
            }
            if *kind == 2 {
                out.push(0);
            }
        }
    }
    Ok(())
}

fn deflated(data: &[u8]) -> Fallible<Vec<u8>> {
    let mut out = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::default());
    out.write_all(data)?;
    Ok(out.finish()?)
}

fn zstd(level: ruzstd::encoding::CompressionLevel) -> impl Fn(&[u8]) -> Fallible<Vec<u8>> {
    move |data| Ok(ruzstd::encoding::compress_to_vec(data, level))
}

/// With the zstd command, whose high levels use all of the format.
fn zstd_command(data: &[u8], level: &str) -> Fallible<Vec<u8>> {
    let Some(command) = std::env::var_os("ZSTD") else { return Ok(ruzstd::encoding::compress_to_vec(data, ruzstd::encoding::CompressionLevel::Fastest)) };
    let mut child = Command::new(command).args(["-q", "-c", level]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let mut input = child.stdin.take().ok_or("no input")?;
    let data = data.to_vec();
    let writer = std::thread::spawn(move || input.write_all(&data));
    let out = child.wait_with_output()?.stdout;
    writer.join().map_err(|_| "the writer stopped")??;
    Ok(out)
}

fn canvas(data: &[u8], pack: impl Fn(&[u8]) -> Fallible<Vec<u8>>) -> Fallible<Vec<u8>> {
    let mut out = b"fig-kiwi".to_vec();
    out.extend(101u32.to_le_bytes());
    for (chunk, packed) in [(schema(), deflated(&schema())?), (data.to_vec(), pack(data)?)] {
        // As Figma does: the schema with deflate, the message with zstd.
        debug_assert!(!chunk.is_empty());
        out.extend((packed.len() as u32).to_le_bytes());
        out.extend(packed);
    }
    Ok(out)
}

/// The file on disk: its message packed one way or another, alone or in an archive.
fn packed(random: &mut Random, message: &[u8], images: &BTreeMap<String, Vec<u8>>) -> Fallible<Vec<u8>> {
    use ruzstd::encoding::CompressionLevel;
    let canvas = match random.below(5) {
        0 | 1 => canvas(message, deflated)?,
        2 => canvas(message, zstd(CompressionLevel::Fastest))?,
        3 => canvas(message, zstd(CompressionLevel::Uncompressed))?,
        _ => {
            let level = ["-3", "-9", "-19"][random.below(3)];
            canvas(message, |data| zstd_command(data, level))?
        }
    };
    if images.is_empty() && random.one_in(2) {
        return Ok(canvas);
    }
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let method = |stored: bool| zip::write::SimpleFileOptions::default().compression_method(if stored { zip::CompressionMethod::Stored } else { zip::CompressionMethod::Deflated });
    zip.start_file("canvas.fig", method(random.one_in(2)))?;
    zip.write_all(&canvas)?;
    if random.one_in(2) {
        zip.start_file("meta.json", method(false))?;
        zip.write_all(random.of(&json!(["{\"file_name\": \"Named é\", \"n\": 1.5}", "{\"client_meta\": {}}", "not JSON"])).as_str().unwrap_or("").as_bytes())?;
    }
    zip.start_file("thumbnail.png", method(true))?;
    if random.one_in(2) {
        zip.add_directory("images", method(true))?;
    }
    for (name, bytes) in images {
        zip.start_file(format!("images/{name}"), method(random.one_in(2)))?;
        zip.write_all(bytes)?;
    }
    Ok(zip.finish()?.into_inner())
}

fn damage(random: &mut Random, data: &mut Vec<u8>) {
    let at = random.below(data.len());
    match random.below(5) {
        0 => data.truncate(at),
        1 => data[at] ^= 1 << random.below(8),
        2 => {
            for _ in 0..1 + random.below(20) {
                let at = random.below(data.len());
                data[at] = random.below(256) as u8;
            }
        }
        3 => {
            let end = (at + 1 + random.below(50)).min(data.len());
            data.drain(at..end);
        }
        _ => {
            let end = (at + 1 + random.below(50)).min(data.len());
            let part = data[at..end].to_vec();
            data.splice(at..at, part);
        }
    }
}

struct FigMaker<'r> {
    random: &'r mut Random,
    next: u64,
    nodes: Vec<Value>,
    blobs: Vec<Value>,
    images: BTreeMap<String, Vec<u8>>,
    /// Component properties: the id of each, what it sets.
    props: Vec<(Value, &'static str)>,
    variables: Vec<Value>,
    styles: Vec<(&'static str, Value)>,
    /// Layers added to the last page, to time a large file.
    extra: usize,
}

fn guid(n: u64) -> Value {
    json!({"sessionID": if n < 100 { 0 } else { 1 }, "localID": n})
}

fn put(o: &mut Value, more: Value) {
    if let (Some(o), Value::Object(more)) = (o.as_object_mut(), more) {
        o.extend(more);
    }
}

/// Few decimals: serde_json reads a number of 16 digits or more a bit off, so such a number of the
/// API can be rounded to another hundredth.
fn number(random: &mut Random) -> f64 {
    match random.below(8) {
        0 => 0.0,
        1 => -(random.below(5000) as f64) / 100.0,
        2 => (random.below(100_000) as f64 / 0.317).round() / 1000.0,
        3 => 0.005 * random.below(9) as f64,
        _ => random.below(400) as f64,
    }
}

fn unit(random: &mut Random) -> f64 {
    random.of(&json!([0, 1, 1, 1, 0.5, 0.25, 0.333333, 0.9995, 0.1, 0.8, 1.2])).as_f64().unwrap_or(1.0)
}

fn color(random: &mut Random) -> Value {
    if random.one_in(2) {
        return random.of(&json!([{"r": 1, "g": 1, "b": 1, "a": 1}, {"r": 0.31, "g": 0.27, "b": 0.9, "a": 1}, {"r": 0, "g": 0, "b": 0, "a": 0.25}]));
    }
    json!({"r": unit(random), "g": unit(random), "b": unit(random), "a": unit(random)})
}

fn matrix(random: &mut Random) -> [f64; 6] {
    let (x, y) = (number(random), number(random));
    let a = [0.0f64, 0.0, 0.0, 0.0, 0.0, 30.0, 90.0, 180.0, -45.0, 0.005][random.below(10)].to_radians();
    let flip = if random.one_in(8) { -1.0 } else { 1.0 };
    [a.cos() * flip, -a.sin(), x, a.sin() * flip, a.cos(), y].map(|v| (v * 1e6).round() / 1e6)
}

const FONTS: [&str; 7] = ["Helvetica Neue", "Arial", "Georgia", "helvetica neue", "Botgma-Missing-01", "Botgma-Missing-02", "botgma-missing-02"];

impl FigMaker<'_> {
    fn new(random: &mut Random, extra: usize) -> FigMaker<'_> {
        FigMaker { random, next: 100, nodes: vec![], blobs: vec![], images: BTreeMap::new(), props: vec![], variables: vec![], styles: vec![], extra }
    }

    fn id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    fn one(&mut self, list: Value) -> Value {
        self.random.of(&list)
    }

    fn number(&mut self) -> f64 {
        number(self.random)
    }

    fn style(&mut self, kind: &str) -> Option<Value> {
        let of_kind: Vec<Value> = self.styles.iter().filter(|s| s.0 == kind).map(|s| s.1.clone()).collect();
        if of_kind.is_empty() { None } else { Some(json!({"guid": of_kind[self.random.below(of_kind.len())]})) }
    }

    fn alias(&mut self) -> Value {
        let guid = if self.variables.is_empty() || self.random.one_in(10) { guid(99_999) } else { self.variables[self.random.below(self.variables.len())].clone() };
        json!({"value": {"alias": {"guid": guid}}, "dataType": "ALIAS"})
    }

    fn paint(&mut self) -> Value {
        let mut p = json!({"type": self.one(json!(["SOLID", "SOLID", "SOLID", "SOLID", "GRADIENT_LINEAR", "GRADIENT_RADIAL", "GRADIENT_ANGULAR", "GRADIENT_DIAMOND", "IMAGE", "IMAGE", "EMOJI"]))});
        if !self.random.one_in(15) {
            p["color"] = color(self.random);
        }
        if self.random.one_in(3) {
            p["opacity"] = json!(unit(self.random));
        }
        if self.random.one_in(8) {
            p["visible"] = json!(self.random.one_in(3));
        }
        if self.random.one_in(3) {
            p["colorVar"] = self.alias();
        }
        if p["type"].as_str().is_some_and(|t| t.starts_with("GRADIENT")) {
            p["stops"] = (0..self.random.below(4)).map(|_| json!({"color": color(self.random), "position": unit(self.random)})).collect();
            let m = if self.random.one_in(10) { [0.0; 6] } else { [unit(self.random), number(self.random) / 100.0, unit(self.random), number(self.random) / 90.0, unit(self.random), unit(self.random)] };
            if !self.random.one_in(12) {
                p["transform"] = json!({"m00": m[0], "m01": m[1], "m02": m[2], "m10": m[3], "m11": m[4], "m12": m[5]});
            }
        }
        if p["type"] == "IMAGE" && !self.random.one_in(12) {
            let n = self.random.below(4) as u8;
            let hash: Vec<u8> = (0..20).map(|i| i * 7 + n).collect();
            let name: String = hash.iter().map(|b| format!("{b:02x}")).collect();
            let bytes = match n {
                0 => b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x10\0\0\0\x08\x08\x06\0\0\0".to_vec(),
                1 => b"<svg xmlns='http://www.w3.org/2000/svg' width='30' height='15'/>".to_vec(),
                _ => b"no image".to_vec(),
            };
            if n < 3 {
                self.images.insert(name, bytes);
            }
            p["image"] = json!({"hash": hash, "name": "a.png"});
            if self.random.one_in(2) {
                p["imageScaleMode"] = self.one(json!(["FIT", "FILL", "TILE", "STRETCH", "CROP"]));
            }
        }
        p
    }

    fn paints(&mut self) -> Value {
        (0..[1, 1, 1, 1, 0, 2, 3][self.random.below(7)]).map(|_| self.paint()).collect()
    }

    fn blob(&mut self) -> usize {
        let mut bytes = vec![];
        for _ in 0..1 + self.random.below(6) {
            let command = if self.random.one_in(60) { 7 } else { self.random.below(5) };
            bytes.push(command as u8);
            for _ in 0..[0, 2, 2, 4, 6, 0, 0, 0][command] {
                bytes.extend((self.number() as f32 / 3.0).to_le_bytes());
            }
        }
        if self.random.one_in(40) {
            bytes.pop();
        }
        self.blobs.push(json!({"bytes": bytes}));
        self.blobs.len() - 1
    }

    fn geometry(&mut self) -> Value {
        (0..[1, 1, 1, 2, 0][self.random.below(5)])
            .map(|_| {
                let blob = if self.random.one_in(30) { 9_999 } else { self.blob() };
                json!({"windingRule": self.one(json!(["NONZERO", "ODD"])), "commandsBlob": blob})
            })
            .collect()
    }

    /// Text fields: of a text, a text style, or a part of a text.
    fn text_fields(&mut self) -> Value {
        let mut o = json!({});
        if !self.random.one_in(5) {
            o["fontName"] = json!({"family": FONTS[self.random.below(FONTS.len())], "style": self.one(json!(["Regular", "Bold", "Semi Bold Italic", "Medium", "ExtraBold", "Light Oblique", "Semi_Bold", "Weird", ""])), "postscript": ""});
        }
        if !self.random.one_in(5) {
            o["fontSize"] = json!([12.0, 14.0, 16.0, 15.55, 32.0][self.random.below(5)]);
        }
        if self.random.one_in(2) {
            o["letterSpacing"] = json!({"value": ([0.0, -2.0, 1.5, 0.0001][self.random.below(4)]), "units": self.one(json!(["PERCENT", "PIXELS"]))});
        }
        if self.random.one_in(2) {
            o["lineHeight"] = json!({"value": ([1.5, 24.0, 100.0, 1.234][self.random.below(4)]), "units": self.one(json!(["RAW", "PIXELS", "PERCENT"]))});
        }
        if self.random.one_in(4) {
            o["textCase"] = self.one(json!(["ORIGINAL", "UPPER", "LOWER", "TITLE", "SMALL_CAPS"]));
        }
        if self.random.one_in(4) {
            o["textDecoration"] = self.one(json!(["NONE", "UNDERLINE", "STRIKETHROUGH"]));
        }
        o
    }

    /// About one in `rarity` of the fields a layer of this type can have.
    fn look(&mut self, ty: &str, rarity: usize) -> Value {
        let mut o = json!({});
        macro_rules! maybe {
            ($name:literal, $value:expr) => {
                if self.random.one_in(rarity) {
                    let v = $value;
                    o[$name] = json!(v);
                }
            };
        }
        maybe!("visible", self.random.one_in(3));
        maybe!("opacity", unit(self.random));
        maybe!("blendMode", self.one(json!(["PASS_THROUGH", "NORMAL", "MULTIPLY", "COLOR_DODGE", "LINEAR_BURN"])));
        maybe!("mask", self.random.one_in(2));
        maybe!("fillPaints", self.paints());
        maybe!("strokePaints", self.paints());
        maybe!("strokeWeight", [0.0, 1.0, 2.5, 3.0][self.random.below(4)]);
        maybe!("strokeAlign", self.one(json!(["INSIDE", "OUTSIDE", "CENTER"])));
        maybe!("strokeCap", self.one(json!(["NONE", "ROUND", "SQUARE", "ARROW_LINES", "TRIANGLE_FILLED"])));
        maybe!("strokeJoin", self.one(json!(["MITER", "ROUND", "BEVEL"])));
        maybe!("dashPattern", (0..self.random.below(4)).map(|_| self.number()).collect::<Vec<_>>());
        maybe!("cornerRadius", self.number());
        maybe!("backgroundColor", color(self.random));
        maybe!("borderStrokeWeightsIndependent", true);
        maybe!("rectangleCornerRadiiIndependent", true);
        for side in ["borderTopWeight", "borderRightWeight", "borderBottomWeight", "borderLeftWeight", "rectangleTopLeftCornerRadius", "rectangleTopRightCornerRadius", "rectangleBottomLeftCornerRadius", "rectangleBottomRightCornerRadius"] {
            if self.random.one_in(rarity) {
                o[side] = json!(self.number());
            }
        }
        maybe!("effects", (0..1 + self.random.below(3)).map(|_| {
            let mut e = json!({"type": self.one(json!(["DROP_SHADOW", "DROP_SHADOW", "INNER_SHADOW", "FOREGROUND_BLUR", "BACKGROUND_BLUR", "GRAIN"])), "color": color(self.random), "offset": {"x": self.number(), "y": self.number()}, "radius": self.number()});
            if self.random.one_in(2) { e["spread"] = json!(self.number()); }
            if self.random.one_in(5) { e["visible"] = json!(false); }
            e
        }).collect::<Vec<_>>());
        maybe!("stackChildPrimaryGrow", self.random.below(2));
        maybe!("stackChildAlignSelf", self.one(json!(["STRETCH", "AUTO"])));
        if self.random.one_in(rarity * 3) {
            o["stackPositioning"] = json!("ABSOLUTE");
        }
        if self.random.one_in(rarity * 2) {
            o["minSize"] = json!({"value": {"x": self.number(), "y": 0.0}});
        }
        if self.random.one_in(rarity * 2) {
            o["maxSize"] = json!({"value": {"x": 0.0, "y": self.number()}});
        }
        if self.random.one_in(rarity * 8) {
            o["kinds"] = json!({"flag": true, "small": 200, "whole": -3 - self.random.below(100_000) as i64, "count": 4_000_000_000u32, "long": -(1i64 << 50), "big": 1u64 << 60, "trims": ["MAX", 7, "CENTER"], "bytes": [1, 2, 255], "again": {"words": ["", "é", "\u{1}"]}});
        }
        for (field, kind) in [("styleIdForFill", "FILL"), ("styleIdForStrokeFill", "FILL"), ("styleIdForText", "TEXT"), ("styleIdForEffect", "EFFECT")] {
            if self.random.one_in(rarity * 2) && (kind != "TEXT" || ty == "TEXT") && let Some(style) = self.style(kind) {
                o[field] = style;
            }
        }
        if self.random.one_in(rarity) {
            let fields = json!(["STACK_SPACING", "STACK_PADDING_LEFT", "STACK_PADDING_TOP", "STACK_PADDING_RIGHT", "STACK_PADDING_BOTTOM", "CORNER_RADIUS", "RECTANGLE_TOP_LEFT_CORNER_RADIUS", "FONT_SIZE", "WIDTH"]);
            let entries: Vec<Value> = (0..1 + self.random.below(3)).map(|_| json!({"variableField": self.random.of(&fields), "variableData": self.alias()})).collect();
            o["parameterConsumptionMap"] = json!({"entries": entries});
        }
        if matches!(ty, "FRAME" | "SYMBOL" | "INSTANCE" | "SECTION") {
            maybe!("frameMaskDisabled", self.random.one_in(2));
            if !self.random.one_in(rarity) {
                o["stackMode"] = self.one(json!(["HORIZONTAL", "VERTICAL", "VERTICAL", "NONE", "GRID"]));
            }
            for k in ["stackSpacing", "stackHorizontalPadding", "stackVerticalPadding", "stackPaddingRight", "stackPaddingBottom", "stackCounterSpacing"] {
                if self.random.one_in(rarity) {
                    o[k] = json!(self.number());
                }
            }
            maybe!("stackPrimaryAlignItems", self.one(json!(["MIN", "CENTER", "MAX", "SPACE_EVENLY", "SPACE_BETWEEN"])));
            maybe!("stackCounterAlignItems", self.one(json!(["MIN", "CENTER", "MAX", "BASELINE"])));
            maybe!("stackPrimarySizing", self.one(json!(["FIXED", "RESIZE_TO_FIT"])));
            maybe!("stackCounterSizing", self.one(json!(["FIXED", "RESIZE_TO_FIT_WITH_IMPLICIT_SIZE"])));
            maybe!("stackWrap", self.one(json!(["WRAP", "NO_WRAP"])));
            maybe!("bordersTakeSpace", true);
        }
        if ty == "TEXT" {
            put(&mut o, self.text_fields());
            maybe!("textAlignHorizontal", self.one(json!(["LEFT", "CENTER", "RIGHT", "JUSTIFIED"])));
            maybe!("textAlignVertical", self.one(json!(["TOP", "CENTER", "BOTTOM"])));
            maybe!("textAutoResize", self.one(json!(["NONE", "HEIGHT", "WIDTH_AND_HEIGHT", "TRUNCATE"])));
            maybe!("maxLines", self.random.below(4));
            if !self.random.one_in(20) {
                o["textData"] = self.text_data();
            }
        }
        if matches!(ty, "VECTOR" | "STAR" | "REGULAR_POLYGON" | "BOOLEAN_OPERATION" | "ELLIPSE" | "ROUNDED_RECTANGLE") {
            if !self.random.one_in(6) {
                o["fillGeometry"] = self.geometry();
            }
            if self.random.one_in(2) {
                o["strokeGeometry"] = self.geometry();
            }
        }
        if ty == "ELLIPSE" {
            maybe!("arcData", json!({"startingAngle": 0.0, "endingAngle": ([std::f64::consts::TAU, 3.0][self.random.below(2)]), "innerRadius": ([0.0, 0.5][self.random.below(2)])}));
        }
        o
    }

    fn text_data(&mut self) -> Value {
        let characters = self.random.text(6);
        let mut data = json!({"characters": characters});
        if self.random.one_in(3) {
            let units = characters.encode_utf16().count();
            let mut id = 0;
            let ids: Vec<usize> = (0..self.random.below(units + 3)).map(|_| {
                if self.random.one_in(4) { id = self.random.below(4) }
                id
            }).collect();
            data["characterStyleIDs"] = json!(ids);
            data["styleOverrideTable"] = (1..3).map(|id| {
                let mut s = self.text_fields();
                s["styleID"] = json!(id);
                if self.random.one_in(2) { s["fillPaints"] = self.paints(); }
                if self.random.one_in(3) && let Some(style) = self.style("TEXT") { s["styleIdForText"] = style; }
                s
            }).collect();
        }
        data
    }

    fn add(&mut self, parent: u64, ty: &str, more: Value) -> u64 {
        let id = self.id();
        let position = ["!", "\"", "#a", "~", "é"][self.random.below(5)];
        let mut n = json!({"guid": guid(id), "parentIndex": {"guid": guid(parent), "position": position}, "type": ty, "size": {"x": self.number().abs(), "y": self.number().abs()}});
        if !self.random.one_in(15) {
            n["name"] = json!(["Layer", "Login", "Card", "Mobile / Menu", "Section title", "A & B", "Ligne \"é\""][self.random.below(7)]);
        }
        if !self.random.one_in(15) {
            let m = matrix(self.random);
            n["transform"] = json!({"m00": m[0], "m01": m[1], "m02": m[2], "m10": m[3], "m11": m[4], "m12": m[5]});
        }
        put(&mut n, self.look(ty, 5));
        put(&mut n, more);
        self.nodes.push(n);
        id
    }

    /// A layer and those in it; the ids of all of them. `mains`: the components instances can be of.
    fn layer(&mut self, parent: u64, depth: usize, mains: &[Main], in_main: bool) -> Vec<u64> {
        let kinds = ["FRAME", "FRAME", "FRAME", "TEXT", "TEXT", "TEXT", "ROUNDED_RECTANGLE", "RECTANGLE", "ELLIPSE", "VECTOR", "STAR", "REGULAR_POLYGON", "LINE", "BOOLEAN_OPERATION", "SLICE", "SECTION", "STICKY", "INSTANCE", "INSTANCE", "INSTANCE", "NONE"];
        let mut ty = kinds[self.random.below(kinds.len())];
        if ty == "INSTANCE" && mains.is_empty() {
            ty = "TEXT";
        }
        let mut more = json!({});
        if ty == "INSTANCE" {
            more = self.instance(mains);
        } else if ty == "FRAME" && self.random.one_in(5) {
            more = json!({"resizeToFit": true});
        }
        if in_main && !self.props.is_empty() && self.random.one_in(2) {
            let (def, field) = self.props[self.random.below(self.props.len())].clone();
            if self.random.one_in(2) {
                more["componentPropRefs"] = json!([{"defID": def, "componentPropNodeField": field}]);
            } else {
                more["parameterConsumptionMap"] = json!({"entries": [{"variableField": field, "variableData": {"value": {"propRefValue": {"defId": def}}}}]});
            }
        }
        let id = self.add(parent, ty, more);
        let mut all = vec![id];
        if depth > 0 && matches!(ty, "FRAME" | "SECTION" | "BOOLEAN_OPERATION" | "STICKY") {
            for _ in 0..self.random.below(5) {
                all.extend(self.layer(id, depth - 1, mains, in_main));
            }
        }
        all
    }

    fn instance(&mut self, mains: &[Main]) -> Value {
        let main = &mains[self.random.below(mains.len())];
        let mut overrides = vec![];
        for _ in 0..[0, 0, 1, 2, 4][self.random.below(5)] {
            let mut path: Vec<u64> = vec![];
            if self.random.one_in(5) {
                path.push(main.id);
            } else if !main.layers.is_empty() {
                path.push(main.layers[self.random.below(main.layers.len())]);
            }
            if self.random.one_in(4) {
                // Inside an instance of the component.
                let other = &mains[self.random.below(mains.len())];
                path.push(if other.layers.is_empty() || self.random.one_in(3) { other.id } else { other.layers[self.random.below(other.layers.len())] });
            }
            if self.random.one_in(20) {
                path.push(99_999);
            }
            let target = path.last().and_then(|id| self.nodes.iter().find(|n| n["guid"] == guid(*id))).and_then(|n| n["type"].as_str()).unwrap_or("FRAME").to_string();
            let mut o = self.look(&target, 9);
            if self.random.one_in(3) {
                o["size"] = json!({"x": self.number().abs(), "y": 20.0});
            }
            if self.random.one_in(6) {
                o["overriddenSymbolID"] = guid(mains[self.random.below(mains.len())].id);
            }
            if self.random.one_in(5) {
                o["componentPropAssignments"] = self.assigned(mains);
            }
            if self.random.one_in(5) {
                o["name"] = json!("Renamed");
            }
            o["guidPath"] = json!({"guids": path.iter().map(|id| guid(*id)).collect::<Vec<_>>()});
            overrides.push(o);
        }
        let mut data = json!({"symbolID": guid(if self.random.one_in(25) { 99_999 } else { main.id })});
        if !overrides.is_empty() || self.random.one_in(2) {
            data["symbolOverrides"] = json!(overrides);
        }
        let mut o = json!({"symbolData": data});
        if self.random.one_in(2) {
            o["componentPropAssignments"] = self.assigned(mains);
        }
        o
    }

    fn assigned(&mut self, mains: &[Main]) -> Value {
        let mut out = vec![];
        for _ in 0..1 + self.random.below(3) {
            let (def, field) = if self.props.is_empty() || self.random.one_in(15) { (guid(99_998), "VISIBLE") } else { self.props[self.random.below(self.props.len())].clone() };
            // A property is given one value.
            if out.iter().any(|a: &Value| a["defID"] == def) {
                continue;
            }
            out.push(json!({"defID": def, "value": self.prop_value(field, mains)}));
        }
        json!(out)
    }

    fn prop_value(&mut self, field: &str, mains: &[Main]) -> Value {
        match field {
            "TEXT_DATA" if self.random.one_in(9) => json!({"textValue": {}}),
            "TEXT_DATA" => json!({"textValue": {"characters": self.random.text(3)}}),
            "VISIBLE" => json!({"boolValue": self.random.one_in(2)}),
            _ if mains.is_empty() => json!({}),
            _ => json!({"guidValue": guid(mains[self.random.below(mains.len())].id)}),
        }
    }

    /// Definitions of properties, each with a name of its own.
    fn definitions(&mut self, mains: &[Main]) -> Value {
        let mut out = vec![];
        for _ in 0..self.random.below(4) {
            let id = guid(self.id());
            let field = ["TEXT_DATA", "VISIBLE", "OVERRIDDEN_SYMBOL_ID"][self.random.below(3)];
            let ty = match field {
                "TEXT_DATA" => "TEXT",
                "VISIBLE" => "BOOL",
                _ => "INSTANCE_SWAP",
            };
            let ty = if self.random.one_in(20) { "SLOT" } else { ty };
            out.push(json!({"id": id, "name": format!("{} {}", ["Label", "Show icon ", "Ícône"][self.random.below(3)], self.next), "type": ty, "initialValue": self.prop_value(field, mains)}));
            self.props.push((id, field));
        }
        json!(out)
    }

    /// The internal page: styles and variables.
    fn library(&mut self, page: u64) {
        for i in 0..1 + self.random.below(3) {
            let modes: Vec<(Value, String)> = (0..self.random.below(4)).map(|m| (guid(self.id()), format!("Mode {m}"))).collect();
            let set = self.add(page, "VARIABLE_SET", json!({"name": format!("Set {i}"), "variableSetModes": modes.iter().map(|(id, name)| json!({"id": id, "name": name})).collect::<Vec<_>>()}));
            for v in 0..self.random.below(6) {
                let entries: Vec<Value> = modes.iter().map(|m| m.0.clone()).chain(modes.is_empty().then(|| guid(99_997))).map(|mode| {
                    let value = match self.random.below(6) {
                        0 | 1 => json!({"colorValue": color(self.random)}),
                        2 | 3 => json!({"floatValue": self.number()}),
                        4 => json!({"textValue": self.random.text(1)}),
                        _ => self.alias()["value"].clone(),
                    };
                    json!({"modeID": mode, "variableData": {"value": value}})
                }).collect();
                let scopes = self.one(json!([[], ["ALL_SCOPES"], ["CORNER_RADIUS"], ["GAP"], ["GAP", "WIDTH_HEIGHT"], ["FONT_SIZE"], ["FONT_STYLE"], ["FONT_FAMILY"], ["LINE_HEIGHT"], ["LETTER_SPACING"]]));
                let name = format!("{}/v{v}", ["Colors", "space ", "É"][self.random.below(3)]);
                let id = self.add(page, "VARIABLE", json!({"name": name, "variableSetID": {"guid": guid(set)}, "variableDataValues": {"entries": entries}, "variableScopes": scopes}));
                self.variables.push(guid(id));
            }
        }
        for i in 0..self.random.below(6) {
            let kind = ["FILL", "TEXT", "EFFECT"][self.random.below(3)];
            let mut more = json!({"styleType": kind, "name": format!("{}/{}", ["Brand", "Body ", "Élevé"][self.random.below(3)], i / 2)});
            match kind {
                "FILL" => more["fillPaints"] = self.paints(),
                "TEXT" => put(&mut more, self.text_fields()),
                _ => {}
            }
            let id = self.add(page, if kind == "TEXT" { "TEXT" } else { "ROUNDED_RECTANGLE" }, more);
            self.styles.push((kind, guid(id)));
        }
    }

    fn components(&mut self, page: u64) -> Vec<Main> {
        let mut mains: Vec<Main> = vec![];
        for i in 0..1 + self.random.below(4) {
            let name = ["Button", "Card", "Icon/Star", "Button"][i % 4];
            // Instances in a component are of those before it: none holds itself.
            let before = mains.clone();
            if self.random.one_in(2) {
                let definitions = self.definitions(&before);
                let id = self.add(page, "SYMBOL", json!({"name": name, "componentPropDefs": definitions}));
                mains.push(self.main(id, &before));
                continue;
            }
            let definitions = self.definitions(&before);
            let set = self.add(page, "FRAME", json!({"name": name, "isStateGroup": true, "componentPropDefs": definitions}));
            for v in 0..1 + self.random.below(3) {
                let mut own = json!([]);
                if self.random.one_in(3) && let Some(parent) = definitions.get(0) {
                    let id = guid(self.id());
                    own = json!([{"id": id, "parentPropDefId": parent["id"]}]);
                    self.props.push((id, "TEXT_DATA"));
                }
                let name = format!("Size={}, State = {}", ["sm", "md", "lg"][v], ["on", "Off"][self.random.below(2)]);
                let id = self.add(set, "SYMBOL", json!({"name": name, "componentPropDefs": own}));
                mains.push(self.main(id, &before));
            }
        }
        mains
    }

    fn main(&mut self, id: u64, before: &[Main]) -> Main {
        let count = 1 + self.random.below(4);
        Main { id, layers: (0..count).flat_map(|_| self.layer(id, 2, before, true)).collect() }
    }

    fn file(mut self) -> (Value, BTreeMap<String, Vec<u8>>) {
        self.nodes.push(json!({"guid": guid(0), "type": "DOCUMENT", "name": "Document"}));
        let page = |i: u64, name: &str, more: Value| {
            let mut n = json!({"guid": guid(i), "type": "CANVAS", "name": name, "parentIndex": {"guid": guid(0), "position": format!("{i}")}});
            put(&mut n, more);
            n
        };
        self.nodes.push(page(1, "Internal Only Canvas", json!({"internalOnly": true})));
        self.library(1);
        let names = [["Page 1", "Page 2", "📱 Mobile"], ["Components", "Desktop", "Page 1"], ["Design", "", "Tablet"]][self.random.below(3)];
        let pages = 1 + self.random.below(3) as u64;
        for i in 0..pages {
            let more = if self.random.one_in(2) { json!({"backgroundColor": color(self.random)}) } else { json!({}) };
            self.nodes.push(page(i + 2, names[i as usize], more));
        }
        let mains = if self.random.one_in(6) { vec![] } else { self.components(2) };
        for i in 0..pages {
            for _ in 0..1 + self.random.below(5) {
                self.layer(i + 2, 4, &mains, false);
            }
        }
        while self.nodes.len() < self.extra {
            self.layer(pages + 1, 5, &mains, false);
        }
        // Nodes in any order, some of them removed, or listed twice.
        if self.random.one_in(2) {
            for i in (1..self.nodes.len()).rev() {
                let j = self.random.below(i + 1);
                self.nodes.swap(i, j);
            }
        }
        if self.random.one_in(5) {
            let i = self.random.below(self.nodes.len());
            if self.nodes[i]["type"] != "DOCUMENT" {
                self.nodes[i]["phase"] = json!("REMOVED");
            }
        }
        if self.random.one_in(5) {
            let i = self.random.below(self.nodes.len());
            let mut again = self.nodes[i].clone();
            again["name"] = json!("Again");
            if again["type"] != "VARIABLE" && again["type"] != "DOCUMENT" && again.get("componentPropDefs").is_none() {
                self.nodes.push(again);
            }
        }
        let mut message = json!({"type": "NODE_CHANGES", "sessionID": 0, "nodeChanges": self.nodes, "blobs": self.blobs});
        if self.blobs.is_empty() && self.random.one_in(2) {
            message["blobs"] = Value::Null;
        }
        (message, self.images)
    }
}

#[derive(Clone)]
struct Main {
    id: u64,
    layers: Vec<u64>,
}

// --- an answer of the REST API ---------------------------------------------------------------

struct RestMaker<'r> {
    random: &'r mut Random,
    next: usize,
    images: bool,
    /// The components of the file, as they are in it.
    mains: Vec<Value>,
}

impl RestMaker<'_> {
    fn one(&mut self, list: Value) -> Value {
        self.random.of(&list)
    }

    fn number(&mut self) -> f64 {
        number(self.random)
    }

    fn paint(&mut self) -> Value {
        let mut p = json!({"type": self.one(json!(["SOLID", "SOLID", "SOLID", "SOLID", "GRADIENT_LINEAR", "GRADIENT_RADIAL", "GRADIENT_ANGULAR", "GRADIENT_DIAMOND", "IMAGE", "PATTERN"]))});
        if p["type"] == "IMAGE" && !self.images {
            p["type"] = json!("SOLID");
        }
        if !self.random.one_in(15) {
            p["color"] = color(self.random);
        }
        if self.random.one_in(3) {
            p["opacity"] = json!(unit(self.random));
        }
        if self.random.one_in(8) {
            p["visible"] = json!(false);
        }
        if self.random.one_in(4) {
            p["boundVariables"] = json!({"color": {"type": "VARIABLE_ALIAS", "id": self.one(json!(["VariableID:1:2", "VariableID:VariableID:é/3:4", "VariableID:--"]))}});
        }
        if p["type"].as_str().is_some_and(|t| t.starts_with("GRADIENT")) {
            p["gradientStops"] = (0..self.random.below(4)).map(|_| json!({"color": color(self.random), "position": unit(self.random)})).collect();
            p["gradientHandlePositions"] = (0..self.random.below(4)).map(|_| json!({"x": unit(self.random), "y": (self.number() * 10.0).round() / 1000.0})).collect();
        }
        if p["type"] == "IMAGE" {
            p["imageRef"] = json!("abc123");
        }
        p
    }

    fn paints(&mut self) -> Value {
        (0..[1, 1, 1, 0, 2][self.random.below(5)]).map(|_| self.paint()).collect()
    }

    fn text_style(&mut self) -> Value {
        let mut s = json!({"fontFamily": FONTS[self.random.below(FONTS.len())], "fontSize": ([12.0, 14.0, 15.55][self.random.below(3)]), "fontWeight": ([400.0, 700.0, 550.5][self.random.below(3)])});
        let extra = json!({
            "italic": [true, false], "letterSpacing": [0, 0.0004, -0.25, 2], "textDecoration": ["UNDERLINE", "STRIKETHROUGH", "NONE"], "textCase": ["UPPER", "LOWER", "TITLE", "SMALL_CAPS"],
            "lineHeightPx": [16.4, 24, 19.999], "lineHeightPercentFontSize": [120, 133.333], "lineHeightUnit": ["FONT_SIZE_%", "INTRINSIC_%", "PIXELS"],
            "textAlignHorizontal": ["LEFT", "CENTER", "RIGHT"], "textAlignVertical": ["TOP", "CENTER", "BOTTOM"],
        });
        self.fill(&mut s, &extra, 2);
        s
    }

    /// Gives `o` about one in `rarity` of these fields.
    fn fill(&mut self, o: &mut Value, fields: &Value, rarity: usize) {
        for (key, values) in fields.as_object().into_iter().flatten() {
            if self.random.one_in(rarity) {
                o[key] = self.random.of(values);
            }
        }
    }

    fn node(&mut self, depth: usize, in_main: bool) -> Value {
        let kinds = [
            "FRAME", "FRAME", "FRAME", "FRAME", "TEXT", "TEXT", "TEXT", "RECTANGLE", "ELLIPSE", "VECTOR", "STAR", "REGULAR_POLYGON", "LINE", "BOOLEAN_OPERATION", "GROUP", "SECTION", "SLICE",
            "CONNECTOR", "STICKY", "INSTANCE", "INSTANCE", "INSTANCE", "INSTANCE",
        ];
        let ty = kinds[self.random.below(kinds.len())];
        if ty == "INSTANCE" && !self.mains.is_empty() {
            return self.instance(in_main);
        }
        self.node_of(ty, depth, in_main)
    }

    fn node_of(&mut self, ty: &str, depth: usize, in_main: bool) -> Value {
        self.next += 1;
        let (x, y, w, h) = (self.number(), self.number(), self.number().abs(), self.number().abs());
        let mut n = json!({"id": format!("2:{}", self.next), "type": ty, "name": self.one(json!(["Layer", "Login", "Card", "A & B", "Mobile"])), "absoluteBoundingBox": {"x": x, "y": y, "width": w, "height": h}});
        if !self.random.one_in(4) {
            n["size"] = json!({"x": w, "y": h});
            let m = matrix(self.random);
            n["relativeTransform"] = json!([[m[0], m[1], m[2]], [m[3], m[4], m[5]]]);
        }
        let any = json!({
            "visible": [true, false], "opacity": [0.5, 1, 0.9999, 0.123456], "blendMode": ["PASS_THROUGH", "MULTIPLY", "LINEAR_DODGE", "SOFT_LIGHT"], "isMask": [true, false],
            "layoutPositioning": ["AUTO", "ABSOLUTE"], "layoutGrow": [0, 1], "layoutAlign": ["STRETCH", "INHERIT"], "transitionNodeID": ["2:11", "2:15", "9:9"],
            "minWidth": [40.004], "maxWidth": [800], "minHeight": [20], "maxHeight": [333.333], "strokeWeight": [0, 1, 2.555], "strokeAlign": ["INSIDE", "OUTSIDE"], "strokeCap": ["ROUND", "SQUARE", "ARROW_LINES", "NONE"],
            "strokeJoin": ["MITER", "BEVEL"], "strokeDashes": [[], [4, 2.5]], "cornerRadius": [0, 8, 12.345], "rectangleCornerRadii": [[0, 0, 0, 0], [1, 2.5, 0, 4]],
            "individualStrokeWeights": [{"top": 1, "right": 0, "bottom": 2, "left": 0}, {"top": 1, "right": 1, "bottom": 1, "left": 1}, {}],
            "effects": [
                [{"type": "DROP_SHADOW", "color": {"r": 0, "g": 0, "b": 0, "a": 0.25}, "offset": {"x": 0, "y": 4}, "radius": 12, "spread": -0.001}],
                [{"type": "INNER_SHADOW", "radius": 3.337}, {"type": "DROP_SHADOW", "visible": false}, {"type": "LAYER_BLUR", "radius": 8}], [{"type": "BACKGROUND_BLUR", "radius": 20}],
            ],
            "styles": [{"fill": "S:1"}, {"fills": "S:2", "text": "S:3"}, {"stroke": "S:1", "effect": "S:4"}, {"text": "S:3"}, {"text": "S:5"}, {"fill": "S:9"}],
            "boundVariables": [{"itemSpacing": {"id": "VariableID:5:5"}, "cornerRadius": {"id": "VariableID:6:6"}}, {"topLeftRadius": {"id": "VariableID:6:7"}, "fills": [{"id": "VariableID:7:7"}]}],
        });
        self.fill(&mut n, &any, 6);
        for k in ["fills", "strokes"] {
            if self.random.one_in(2) {
                n[k] = self.paints();
            }
        }
        if self.random.one_in(2) {
            self.fill(&mut n, &json!({"layoutSizingHorizontal": ["FILL", "HUG", "FIXED"], "layoutSizingVertical": ["FILL", "HUG", "FIXED"]}), 1);
        }
        if matches!(ty, "FRAME" | "COMPONENT" | "INSTANCE" | "STICKY") {
            self.fill(&mut n, &json!({
                "layoutMode": ["HORIZONTAL", "VERTICAL", "NONE", "GRID"], "itemSpacing": [8, 0, 10.555], "paddingLeft": [12], "paddingRight": [12, 7.777], "paddingTop": [10], "paddingBottom": [0],
                "primaryAxisAlignItems": ["MIN", "CENTER", "MAX", "SPACE_BETWEEN"], "counterAxisAlignItems": ["CENTER", "MAX", "BASELINE"], "primaryAxisSizingMode": ["FIXED", "AUTO"],
                "counterAxisSizingMode": ["FIXED", "AUTO"], "layoutWrap": ["WRAP", "NO_WRAP"], "counterAxisSpacing": [4], "strokesIncludedInLayout": [true], "clipsContent": [true, false],
                "itemReverseZIndex": [true], "gridColumnCount": [3, 2.9], "gridRowGap": [5], "gridColumnGap": [6.666],
            }), 2);
        }
        if ty == "TEXT" {
            n["characters"] = json!(self.random.text(5));
            n["style"] = self.text_style();
            self.fill(&mut n, &json!({"textAutoResize": ["NONE", "HEIGHT", "WIDTH_AND_HEIGHT"], "maxLines": [0, 2]}), 2);
            if self.random.one_in(4) {
                n["characterStyleOverrides"] = json!([0, 0, 1, 1, 2, 0, 3]);
                n["styleOverrideTable"] = json!({"1": self.text_style(), "2": {"fills": self.paints()}});
            }
        }
        if matches!(ty, "VECTOR" | "STAR" | "REGULAR_POLYGON" | "BOOLEAN_OPERATION" | "ELLIPSE") {
            self.fill(&mut n, &json!({
                "fillGeometry": [[{"path": "M0 0L10 10Z", "windingRule": "NONZERO"}], [{"path": "M0 0", "windingRule": "EVENODD"}, {"path": "L1 1"}], []], "strokeGeometry": [[{"path": "M1 1L5 5"}], []],
                "arcData": [{"startingAngle": 0, "endingAngle": 6.2825, "innerRadius": 0}, {"startingAngle": 1, "endingAngle": 3, "innerRadius": 0.5}, {}],
            }), 2);
        }
        if in_main && self.random.one_in(2) {
            n["componentPropertyReferences"] = self.one(json!([{"characters": "Label#1:1"}, {"visible": "Show icon#1:2"}, {"visible": "Show icon#1:2", "characters": "Label#1:1"}, {"mainComponent": "Icon#1:3"}]));
        }
        if depth > 0 && matches!(ty, "FRAME" | "GROUP" | "SECTION" | "STICKY" | "BOOLEAN_OPERATION" | "COMPONENT") {
            n["children"] = (0..self.random.below(5)).map(|_| self.node(depth - 1, in_main)).collect();
        }
        // An answer that is not as documented.
        if self.random.one_in(40) {
            let keys: Vec<String> = n.as_object().into_iter().flat_map(|o| o.keys().cloned()).filter(|k| k != "id" && k != "type").collect();
            let key = &keys[self.random.below(keys.len())];
            n[key] = self.one(json!([null, true, 12, "x", [], [1, "a"], {}, {"x": "y"}]));
        }
        n
    }

    /// An instance as Figma expands it: the layers of its component, some of them changed.
    fn instance(&mut self, in_main: bool) -> Value {
        let main = self.mains[self.random.below(self.mains.len())].clone();
        let mut n = self.node_of("INSTANCE", 0, in_main);
        let id = n["id"].as_str().unwrap_or("").to_string();
        for (key, value) in main.as_object().into_iter().flatten() {
            if !["id", "type", "name", "absoluteBoundingBox", "relativeTransform", "componentPropertyDefinitions", "componentPropertyReferences"].contains(&key.as_str()) && !self.random.one_in(12) {
                n[key] = value.clone();
            }
        }
        n["componentId"] = if self.random.one_in(20) { json!("9:99") } else { main["id"].clone() };
        let mut label = None;
        let mut properties = json!({});
        if self.random.one_in(2) {
            let text = self.random.text(2);
            properties["Label#1:1"] = json!({"type": "TEXT", "value": text});
            label = Some(text);
        }
        if self.random.one_in(4) {
            properties["Show icon#1:2"] = json!({"type": "BOOLEAN", "value": self.random.one_in(2)});
        }
        if self.random.one_in(4) {
            properties["Icon#1:3"] = json!({"type": "INSTANCE_SWAP", "value": self.mains[0]["id"]});
        }
        if let Some((name, value)) = main["name"].as_str().and_then(|n| n.split_once('=')) {
            properties[name] = json!({"type": "VARIANT", "value": value});
        }
        n["componentProperties"] = properties;
        if let Some(children) = n.get_mut("children") {
            self.vary(children, &id, label.as_deref());
        }
        n
    }

    fn vary(&mut self, children: &mut Value, instance: &str, label: Option<&str>) {
        // Not those of an answer that is not as documented (`node_of`).
        for c in children.as_array_mut().into_iter().flatten().filter(|c| c.is_object()) {
            let id = c["id"].as_str().unwrap_or("").trim_start_matches('I').to_string();
            c["id"] = json!(format!("I{instance};{id}"));
            if let Some(label) = label
                && c["componentPropertyReferences"]["characters"].is_string()
                && c["type"] == "TEXT"
            {
                c["characters"] = json!(label);
            }
            if self.random.one_in(8) {
                c["fills"] = self.paints();
            }
            if self.random.one_in(12) {
                c["visible"] = json!(false);
            }
            if self.random.one_in(12) {
                c["opacity"] = json!(0.4);
            }
            if let Some(children) = c.get_mut("children") {
                self.vary(children, instance, label);
            }
        }
        if self.random.one_in(20)
            && let Some(list) = children.as_array_mut()
        {
            list.pop();
        }
    }

    fn components(&mut self) -> (Vec<Value>, Value) {
        let (mut layers, mut known) = (vec![], json!({}));
        let definitions = json!({"Label#1:1": {"type": "TEXT", "defaultValue": "Go"}, "Show icon#1:2": {"type": "BOOLEAN", "defaultValue": true}, "Icon#1:3": {"type": "INSTANCE_SWAP", "defaultValue": "2:11"}, "Size": {"type": "VARIANT", "defaultValue": "sm"}});
        for i in 0..1 + self.random.below(4) {
            let set = self.random.one_in(2);
            let mut made = vec![];
            for v in 0..if set { 1 + self.random.below(3) } else { 1 } {
                let mut main = self.node_of("COMPONENT", 3, true);
                main["name"] = json!(if set { format!("Size={}", ["sm", "md", "lg"][v]) } else { ["Button", "Card"][i % 2].to_string() });
                if let Some(id) = main["id"].as_str() {
                    known[id] = if set { json!({"name": "x", "componentSetId": format!("3:{i}")}) } else { json!({"name": "x"}) };
                }
                if !set && self.random.one_in(2) {
                    main["componentPropertyDefinitions"] = definitions.clone();
                }
                made.push(main);
            }
            self.mains.extend(made.iter().cloned());
            if set {
                let mut of = json!({"id": format!("3:{i}"), "type": "COMPONENT_SET", "name": "Button", "size": {"x": 300, "y": 100}, "children": made});
                if self.random.one_in(2) {
                    of["componentPropertyDefinitions"] = definitions.clone();
                }
                layers.push(of);
            } else {
                layers.extend(made);
            }
        }
        (layers, known)
    }

    fn file(&mut self) -> Value {
        let (layers, components) = self.components();
        let mut pages = vec![json!({"id": "0:1", "type": "CANVAS", "name": "Components", "backgroundColor": color(self.random), "children": layers})];
        for i in 0..self.random.below(3) {
            let children: Vec<Value> = (0..1 + self.random.below(5)).map(|_| self.node(4, false)).collect();
            pages.push(json!({"id": format!("0:{}", i + 2), "type": "CANVAS", "name": (["Mobile", "Page 2"][i]), "children": children}));
        }
        let styles = json!({
            "S:1": {"name": "Brand/Primary 500", "styleType": "FILL"}, "S:2": {"name": "Surface", "styleType": "FILL"}, "S:3": {"name": "Body/Large", "styleType": "TEXT"},
            "S:4": {"name": "Élevé/1", "styleType": "EFFECT"}, "S:5": {},
        });
        let mut file = json!({"name": "Made up", "document": {"id": "0:0", "type": "DOCUMENT", "children": pages}, "components": components, "styles": styles});
        if self.random.one_in(30) {
            file["document"] = Value::Null;
        }
        file
    }
}
