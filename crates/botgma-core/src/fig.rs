//! Reader for Figma's native .fig files ("Save local copy" in Figma).
//!
//! A .fig file is a ZIP with `canvas.fig` (+ `images/<hash>`, `meta.json`). `canvas.fig` is
//! "fig-kiwi" + u32 version + length-prefixed chunks: chunk 0 is the kiwi schema, chunk 1 the
//! message, each compressed with raw deflate or zstd. The schema is embedded, so this module
//! decodes the message generically into JSON with the kiwi binary format:
//! https://github.com/evanw/kiwi (js/bb.ts, js/binary.ts, js/js.ts).

use base64::Engine;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::io::Read;

pub struct FigFile {
    pub version: u32,
    pub message: Value,
    /// images/<hash> entries of the ZIP.
    pub images: HashMap<String, Vec<u8>>,
    pub meta: Value,
}

// --- kiwi byte buffer ------------------------------------------------------------------------

struct Bb<'a> {
    data: &'a [u8],
    pos: usize,
    /// Nesting of the definition being decoded: a crafted schema can nest (or refer to itself)
    /// without end, and a stack overflow would abort the whole app.
    depth: u32,
    /// Values the reader may still make: nested arrays of empty structs (which take no byte)
    /// let a small crafted file announce billions, each 32 bytes in memory.
    values_left: u32,
}

/// Most values decoded from one kiwi buffer: a Figma file holds about 0.3 per byte of its
/// unpacked data, so this leaves room for 200 MB of it.
const MAX_VALUES: u32 = 1 << 26;

/// Deepest nesting of kiwi definitions decoded, and of the node tree kept (Figma's own files
/// stay far below both).
const MAX_DEPTH: u32 = 256;

impl<'a> Bb<'a> {
    fn new(data: &'a [u8]) -> Self {
        Bb { data, pos: 0, depth: 0, values_left: MAX_VALUES }
    }
    fn byte(&mut self) -> Result<u8, String> {
        let b = *self
            .data
            .get(self.pos)
            .ok_or("unexpected end of kiwi data")?;
        self.pos += 1;
        Ok(b)
    }
    fn var_uint(&mut self) -> Result<u32, String> {
        let mut value: u32 = 0;
        let mut shift = 0;
        loop {
            let b = self.byte()?;
            value |= ((b & 127) as u32) << shift;
            shift += 7;
            if b & 128 == 0 || shift >= 35 {
                return Ok(value);
            }
        }
    }
    fn var_int(&mut self) -> Result<i32, String> {
        let v = self.var_uint()?;
        Ok(if v & 1 != 0 {
            !((v >> 1) as i32)
        } else {
            (v >> 1) as i32
        })
    }
    fn var_uint64(&mut self) -> Result<u64, String> {
        let mut value: u64 = 0;
        let mut shift = 0;
        loop {
            let b = self.byte()?;
            if b & 128 != 0 && shift < 56 {
                value |= ((b & 127) as u64) << shift;
                shift += 7;
            } else {
                value |= (b as u64) << shift;
                return Ok(value);
            }
        }
    }
    fn var_int64(&mut self) -> Result<i64, String> {
        let v = self.var_uint64()?;
        Ok(if v & 1 != 0 {
            !((v >> 1) as i64)
        } else {
            (v >> 1) as i64
        })
    }
    fn var_float(&mut self) -> Result<f32, String> {
        let first = self.byte()?;
        if first == 0 {
            return Ok(0.0);
        }
        let rest = self
            .data
            .get(self.pos..self.pos + 3)
            .ok_or("unexpected end of kiwi data")?;
        let bits =
            first as u32 | (rest[0] as u32) << 8 | (rest[1] as u32) << 16 | (rest[2] as u32) << 24;
        self.pos += 3;
        // The exponent is stored in the low bits: move it back into place.
        Ok(f32::from_bits(bits.rotate_left(23)))
    }
    fn string(&mut self) -> Result<String, String> {
        let start = self.pos;
        while self.byte()? != 0 {}
        Ok(String::from_utf8_lossy(&self.data[start..self.pos - 1]).into_owned())
    }
    fn byte_array(&mut self) -> Result<&[u8], String> {
        let n = self.var_uint()? as usize;
        let s = self
            .data
            .get(self.pos..self.pos + n)
            .ok_or("byte array out of bounds")?;
        self.pos += n;
        Ok(s)
    }
}

// --- schema ----------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Enum,
    Struct,
    Message,
}

#[derive(Clone, Debug)]
enum FieldType {
    Bool,
    Byte,
    Int,
    Uint,
    Float,
    String,
    Int64,
    Uint64,
    Def(usize),
}

#[derive(Clone, Debug)]
struct Field {
    name: String,
    ty: Option<FieldType>,
    array: bool,
    value: u32,
}

#[derive(Clone, Debug)]
struct Def {
    name: String,
    kind: Kind,
    fields: Vec<Field>,
    /// An enum's values or a message's fields by tag (`by_tag[tag]` is the field's rank), when
    /// the tags are small: each value read names its tag.
    by_tag: Vec<Option<usize>>,
}

/// Largest tag a table of fields covers; past it, the fields are searched one by one.
const MAX_TAG_TABLE: u32 = 1 << 12;

impl Def {
    fn new(name: String, kind: Kind, fields: Vec<Field>) -> Def {
        let max = fields.iter().map(|f| f.value).max().unwrap_or(0);
        let mut by_tag = vec![];
        if kind != Kind::Struct && max <= MAX_TAG_TABLE {
            by_tag = vec![None; max as usize + 1];
            // The first field of a tag wins, as a search would find it.
            for (i, f) in fields.iter().enumerate().rev() {
                by_tag[f.value as usize] = Some(i);
            }
        }
        Def { name, kind, fields, by_tag }
    }

    /// The value of an enum, or the field of a message, with tag `tag`.
    fn field(&self, tag: u32) -> Option<&Field> {
        if self.by_tag.is_empty() {
            return self.fields.iter().find(|f| f.value == tag);
        }
        self.by_tag.get(tag as usize).copied().flatten().map(|i| &self.fields[i])
    }
}

pub struct Schema {
    defs: Vec<Def>,
}

impl Schema {
    fn decode(data: &[u8]) -> Result<Schema, String> {
        let mut bb = Bb::new(data);
        let count = bb.var_uint()? as usize;
        // Counts come from the file: cap the preallocation so a corrupt file fails on its data
        // (an error) rather than on a huge allocation (an abort).
        let mut defs = Vec::with_capacity(count.min(1 << 16));
        for _ in 0..count {
            let name = bb.string()?;
            let kind = match bb.byte()? {
                0 => Kind::Enum,
                1 => Kind::Struct,
                2 => Kind::Message,
                k => return Err(format!("bad kiwi definition kind {k}")),
            };
            let n = bb.var_uint()? as usize;
            let mut fields = Vec::with_capacity(n.min(1 << 16));
            for _ in 0..n {
                let fname = bb.string()?;
                let ty = bb.var_int()?;
                let array = bb.byte()? & 1 == 1;
                let value = bb.var_uint()?;
                let ty = if kind == Kind::Enum {
                    None
                } else if ty < 0 {
                    Some(match !ty {
                        0 => FieldType::Bool,
                        1 => FieldType::Byte,
                        2 => FieldType::Int,
                        3 => FieldType::Uint,
                        4 => FieldType::Float,
                        5 => FieldType::String,
                        6 => FieldType::Int64,
                        7 => FieldType::Uint64,
                        t => return Err(format!("bad kiwi type {t}")),
                    })
                } else {
                    Some(FieldType::Def(ty as usize))
                };
                fields.push(Field {
                    name: fname,
                    ty,
                    array,
                    value,
                });
            }
            defs.push(Def::new(name, kind, fields));
        }
        for d in &defs {
            for f in &d.fields {
                if let Some(FieldType::Def(i)) = f.ty
                    && i >= defs.len()
                {
                    return Err(format!("bad kiwi type index {i}"));
                }
            }
        }
        Ok(Schema { defs })
    }

    fn def_index(&self, name: &str) -> Option<usize> {
        self.defs.iter().position(|d| d.name == name)
    }

    /// Human-readable schema (for `botgma fig-dump --schema`).
    pub fn describe(&self) -> String {
        let mut out = String::new();
        for d in &self.defs {
            out += &format!("{:?} {} {{\n", d.kind, d.name);
            for f in &d.fields {
                let ty = match &f.ty {
                    None => String::new(),
                    Some(FieldType::Def(i)) => self.defs[*i].name.clone(),
                    Some(t) => format!("{t:?}").to_lowercase(),
                };
                out += &format!(
                    "  {} {}{} = {};\n",
                    f.name,
                    ty,
                    if f.array { "[]" } else { "" },
                    f.value
                );
            }
            out += "}\n";
        }
        out
    }

    fn value(&self, bb: &mut Bb, ty: &FieldType) -> Result<Value, String> {
        bb.values_left = bb.values_left.checked_sub(1).ok_or("kiwi data holds too many values")?;
        Ok(match ty {
            FieldType::Bool => Value::Bool(bb.byte()? != 0),
            FieldType::Byte => Value::from(bb.byte()?),
            FieldType::Int => Value::from(bb.var_int()?),
            FieldType::Uint => Value::from(bb.var_uint()?),
            FieldType::Float => {
                let f = bb.var_float()? as f64;
                serde_json::Number::from_f64(if f.is_finite() { f } else { 0.0 })
                    .map(Value::Number)
                    .unwrap_or(Value::Null)
            }
            FieldType::String => Value::String(bb.string()?),
            FieldType::Int64 => Value::from(bb.var_int64()?),
            FieldType::Uint64 => Value::from(bb.var_uint64()?),
            FieldType::Def(i) => self.decode_def(bb, *i)?,
        })
    }

    fn decode_field(&self, bb: &mut Bb, f: &Field) -> Result<Value, String> {
        let ty = f.ty.as_ref().ok_or("enum field used as a value")?;
        if f.array {
            if let FieldType::Byte = ty {
                let bytes = bb.byte_array()?;
                return Ok(Value::String(
                    base64::engine::general_purpose::STANDARD.encode(bytes),
                ));
            }
            let n = bb.var_uint()? as usize;
            // Every item but an empty struct takes at least a byte: a count past the data left
            // is corrupt (and would loop billions of times on empty structs).
            if n > bb.data.len() - bb.pos {
                return Err("kiwi array longer than its data".into());
            }
            // The count is the file's: room grows with the items actually read.
            let mut items = Vec::with_capacity(n.min(1 << 16));
            for _ in 0..n {
                items.push(self.value(bb, ty)?);
            }
            Ok(Value::Array(items))
        } else {
            self.value(bb, ty)
        }
    }

    fn decode_def(&self, bb: &mut Bb, i: usize) -> Result<Value, String> {
        if bb.depth >= MAX_DEPTH {
            return Err("kiwi data nested too deep".into());
        }
        bb.depth += 1;
        let v = self.decode_def_at(bb, i);
        bb.depth -= 1;
        v
    }

    fn decode_def_at(&self, bb: &mut Bb, i: usize) -> Result<Value, String> {
        let d = &self.defs[i];
        match d.kind {
            Kind::Enum => {
                let v = bb.var_uint()?;
                Ok(d.field(v).map(|f| Value::String(f.name.clone())).unwrap_or(Value::from(v)))
            }
            Kind::Struct => {
                let mut o = Map::new();
                for f in &d.fields {
                    let v = self.decode_field(bb, f)?;
                    o.insert(f.name.clone(), v);
                }
                Ok(Value::Object(o))
            }
            Kind::Message => {
                let mut o = Map::new();
                loop {
                    let tag = bb.var_uint()?;
                    if tag == 0 {
                        return Ok(Value::Object(o));
                    }
                    let f = d.field(tag).ok_or_else(|| format!("unknown field {tag} in kiwi message {}", d.name))?;
                    let v = self.decode_field(bb, f)?;
                    o.insert(f.name.clone(), v);
                }
            }
        }
    }
}

// --- container -------------------------------------------------------------------------------

/// Most bytes one stream of a .fig file may unpack to: a small crafted file can otherwise unpack
/// to tens of gigabytes and take the app down.
const MAX_UNPACKED: u64 = 1 << 30;

/// Read `r` to its end, refusing more than `limit` bytes.
fn read_capped(r: impl Read, limit: u64, what: &str) -> Result<Vec<u8>, String> {
    let mut out = vec![];
    r.take(limit + 1).read_to_end(&mut out).map_err(|e| format!("{what}: {e}"))?;
    if out.len() as u64 > limit {
        return Err(format!("{what}: more than {} MB once unpacked", limit >> 20));
    }
    Ok(out)
}

fn decompress(chunk: &[u8]) -> Result<Vec<u8>, String> {
    if chunk.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        let dec = ruzstd::decoding::StreamingDecoder::new(chunk).map_err(|e| format!("zstd: {e}"))?;
        read_capped(dec, MAX_UNPACKED, "zstd")
    } else {
        read_capped(flate2::read::DeflateDecoder::new(chunk), MAX_UNPACKED, "deflate")
    }
}

/// Whether `head` starts a raw Figma canvas (a design file or a FigJam board).
pub(crate) fn is_canvas(head: &[u8]) -> bool {
    head.starts_with(b"fig-kiwi") || head.starts_with(b"fig-jam.")
}

/// Decode a "fig-kiwi" canvas: returns (version, schema, message).
fn decode_canvas(data: &[u8]) -> Result<(u32, Schema, Value), String> {
    if data.len() < 12 || !is_canvas(data) {
        return Err("not a Figma canvas (missing fig-kiwi header)".into());
    }
    let version = u32::from_le_bytes(data[8..12].try_into().unwrap());
    let mut chunks = vec![];
    let mut off = 12;
    while off + 4 <= data.len() {
        let n = u32::from_le_bytes(data[off..off + 4].try_into().unwrap()) as usize;
        let end = (off + 4 + n).min(data.len());
        chunks.push(&data[off + 4..end]);
        off = end;
    }
    if chunks.len() < 2 {
        return Err("Figma canvas has no data chunk".into());
    }
    let schema = Schema::decode(&decompress(chunks[0])?)?;
    let payload = decompress(chunks[1])?;
    let root = schema
        .def_index("Message")
        .ok_or("kiwi schema has no Message type")?;
    let mut bb = Bb::new(&payload);
    let message = schema.decode_def(&mut bb, root)?;
    Ok((version, schema, message))
}

pub fn read(path: &std::path::Path) -> Result<(FigFile, Schema), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    read_bytes(&bytes)
}

fn read_bytes(bytes: &[u8]) -> Result<(FigFile, Schema), String> {
    let mut images = HashMap::new();
    let mut meta = Value::Null;
    let canvas: Vec<u8> = if bytes.starts_with(b"PK") {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
            .map_err(|e| format!("bad .fig archive: {e}"))?;
        let mut canvas = None;
        // The whole archive unpacks to at most MAX_UNPACKED bytes.
        let mut left = MAX_UNPACKED;
        for i in 0..zip.len() {
            let f = zip.by_index(i).map_err(|e| e.to_string())?;
            let name = f.name().map(|n| n.to_string()).unwrap_or_default();
            if f.is_dir() {
                continue;
            }
            let data = read_capped(f, left, ".fig archive")?;
            left -= data.len() as u64;
            if name == "canvas.fig" {
                canvas = Some(data);
            } else if let Some(hash) = name.strip_prefix("images/") {
                images.insert(hash.to_string(), data);
            } else if name == "meta.json" {
                meta = serde_json::from_slice(&data).unwrap_or(Value::Null);
            }
        }
        canvas.ok_or("the .fig archive has no canvas.fig")?
    } else {
        bytes.to_vec()
    };
    let (version, schema, message) = decode_canvas(&canvas)?;
    Ok((
        FigFile {
            version,
            message,
            images,
            meta,
        },
        schema,
    ))
}

/// Path commands of a fill/stroke geometry blob, as SVG path data.
/// Layout: repeated [command byte][f32 LE coordinates]: 0 close, 1 move (x y), 2 line (x y),
/// 3 quadratic (x1 y1 x y), 4 cubic (x1 y1 x2 y2 x y).
fn blob_to_path(bytes: &[u8]) -> Option<String> {
    let mut out = String::new();
    let mut i = 0;
    let f = |i: usize| -> Option<f32> {
        Some(f32::from_le_bytes(bytes.get(i..i + 4)?.try_into().ok()?))
    };
    let fmt = |v: f32| {
        let r = (v * 1000.0).round() / 1000.0;
        if r == r.trunc() {
            format!("{}", r as i64)
        } else {
            format!("{r}")
        }
    };
    while i < bytes.len() {
        let cmd = bytes[i];
        i += 1;
        let (letter, n) = match cmd {
            0 => ("Z", 0),
            1 => ("M", 2),
            2 => ("L", 2),
            3 => ("Q", 4),
            4 => ("C", 6),
            _ => return None,
        };
        out += letter;
        for k in 0..n {
            if k > 0 {
                out.push(' ');
            }
            out += &fmt(f(i)?);
            i += 4;
        }
    }
    Some(out)
}

// --- .fig -> REST-like JSON ------------------------------------------------------------------
// The importer (figma.rs) understands the REST API format; .fig nodes are mapped onto it.

use crate::store::Collection;
use std::collections::BTreeMap;

pub fn gid(v: &Value) -> Option<String> {
    let g = v.get("guid").unwrap_or(v);
    Some(format!(
        "{}:{}",
        g.get("sessionID")?.as_u64()?,
        g.get("localID")?.as_u64()?
    ))
}

/// Everything the importer needs from a decoded .fig.
pub struct FigDoc {
    pub rest: Value,
    /// Raw nodes by "session:local" id.
    pub nodes: HashMap<String, Value>,
    pub parent: HashMap<String, String>,
    /// Image bytes by hex hash.
    pub images: HashMap<String, Vec<u8>>,
    /// Variable id ("VariableID:s:l") -> maquette variable name.
    pub var_names: HashMap<String, String>,
    pub variables: Vec<Collection>,
    /// Component property definition id -> REST-style key "Name#s:l".
    pub prop_keys: HashMap<String, String>,
    pub blobs: Vec<Vec<u8>>,
    pub children: HashMap<String, Vec<String>>,
}

impl FigDoc {
    pub fn ctx(&self) -> RestCtx<'_> {
        RestCtx {
            doc: self,
            blobs: &self.blobs,
            children: &self.children,
        }
    }
}

fn f(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(0.0)
}


/// "Semi Bold Italic" -> (600, true)
fn font_style(style: &str) -> (u16, bool) {
    let s = style.to_ascii_lowercase().replace(['-', '_'], " ");
    let italic = s.contains("italic") || s.contains("oblique");
    let compact = s
        .replace("italic", "")
        .replace("oblique", "")
        .replace(' ', "");
    (crate::model::parse_weight(Some(&Value::String(compact))), italic)
}

impl FigDoc {
    pub fn new(fig: FigFile, file_name: &str) -> Result<FigDoc, String> {
        let mut msg = fig.message;
        let blobs: Vec<Vec<u8>> = msg
            .get("blobs")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|b| {
                        b.get("bytes")
                            .and_then(Value::as_str)
                            .and_then(|s| base64::engine::general_purpose::STANDARD.decode(s).ok())
                            .unwrap_or_default()
                    })
                    .collect()
            })
            .unwrap_or_default();
        // A node listed twice keeps its last state.
        let mut nodes: HashMap<String, Value> = HashMap::new();
        let changes = msg.get_mut("nodeChanges").map(Value::take);
        for n in changes.into_iter().flat_map(|c| match c {
            Value::Array(a) => a,
            _ => vec![],
        }) {
            let Some(id) = gid(&n) else { continue };
            if n.get("phase").and_then(Value::as_str) == Some("REMOVED") {
                continue;
            }
            nodes.insert(id, n);
        }
        let mut kids: HashMap<String, Vec<(String, String)>> = HashMap::new();
        let mut has_parent = std::collections::HashSet::new();
        for (id, n) in &nodes {
            let Some(pi) = n.get("parentIndex") else { continue };
            let Some(p) = gid(pi) else { continue };
            let pos = pi.get("position").and_then(Value::as_str).unwrap_or("").to_string();
            kids.entry(p).or_default().push((pos, id.clone()));
            has_parent.insert(id);
        }
        // The tree is drawn recursively: it keeps what hangs from a root, at most MAX_DEPTH
        // deep, whatever the order of the file. Nodes in a cycle (each other's parent, only in a
        // crafted file) hang from no root and are left out.
        let mut children: HashMap<String, Vec<String>> = HashMap::new();
        let mut parent: HashMap<String, String> = HashMap::new();
        let mut todo: Vec<(String, u32)> = kids.keys().filter(|p| !has_parent.contains(*p)).map(|p| (p.clone(), 0)).collect();
        while let Some((p, depth)) = todo.pop() {
            let Some(mut v) = kids.remove(&p).filter(|_| depth < MAX_DEPTH) else { continue };
            v.sort();
            for (_, k) in &v {
                parent.insert(k.clone(), p.clone());
                todo.push((k.clone(), depth + 1));
            }
            children.insert(p, v.into_iter().map(|(_, id)| id).collect());
        }

        // Variables (names are local in .fig files, unlike the REST API).
        let mut var_names = HashMap::new();
        /// A variable collection of the file: its name, modes (id, name) and variables.
        struct VarSet {
            name: String,
            modes: Vec<(String, String)>,
            vars: BTreeMap<String, Value>,
        }
        let mut collections: BTreeMap<String, VarSet> = BTreeMap::new();
        for (id, n) in &nodes {
            match n.get("type").and_then(Value::as_str) {
                Some("VARIABLE_SET") => {
                    let modes = n
                        .get("variableSetModes")
                        .and_then(Value::as_array)
                        .map(|a| {
                            a.iter()
                                .filter_map(|m| {
                                    Some((gid(m.get("id")?)?, m.get("name")?.as_str()?.to_string()))
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    let name = n
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("Variables")
                        .to_string();
                    collections.insert(id.clone(), VarSet { name, modes, vars: BTreeMap::new() });
                }
                Some("VARIABLE") => {
                    let name = crate::figma::token_name(n.get("name").and_then(Value::as_str).unwrap_or(id));
                    var_names.insert(format!("VariableID:{id}"), name);
                }
                _ => {}
            }
        }
        for n in nodes
            .values()
            .filter(|n| n.get("type").and_then(Value::as_str) == Some("VARIABLE"))
        {
            let Some(set) = n.get("variableSetID").and_then(gid) else {
                continue;
            };
            let Some(VarSet { modes, vars, .. }) = collections.get_mut(&set) else {
                continue;
            };
            let name = crate::figma::token_name(n.get("name").and_then(Value::as_str).unwrap_or("var"));
            let mut per_mode = Map::new();
            for e in n
                .get("variableDataValues")
                .and_then(|v| v.get("entries"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let mode_id = e.get("modeID").and_then(gid).unwrap_or_default();
                let mode = modes
                    .iter()
                    .find(|(id, _)| *id == mode_id)
                    .map(|(_, n)| n.clone())
                    .unwrap_or_else(|| "default".into());
                let v = e
                    .get("variableData")
                    .and_then(|d| d.get("value"))
                    .cloned()
                    .unwrap_or(Value::Null);
                let value = if let Some(c) = v.get("colorValue") {
                    Value::String(crate::figma::hex(c, 1.0))
                } else if let Some(x) = v.get("floatValue") {
                    x.clone()
                } else if let Some(b) = v.get("boolValue") {
                    b.clone()
                } else if let Some(t) = v.get("textValue") {
                    t.clone()
                } else if let Some(a) = v.get("alias").and_then(gid) {
                    var_names
                        .get(&format!("VariableID:{a}"))
                        .map(|n| Value::String(format!("${n}")))
                        .unwrap_or(Value::Null)
                } else {
                    Value::Null
                };
                if !value.is_null() {
                    per_mode.insert(mode, value);
                }
            }
            let values: Vec<&Value> = per_mode.values().collect();
            let def = if values.len() <= 1 || values.windows(2).all(|w| w[0] == w[1]) {
                values.first().cloned().cloned().unwrap_or(Value::Null)
            } else {
                Value::Object(per_mode.clone())
            };
            let scope = n
                .get("variableScopes")
                .and_then(Value::as_array)
                .and_then(|s| {
                    let s: Vec<&str> = s.iter().filter_map(Value::as_str).collect();
                    match s.as_slice() {
                        ["CORNER_RADIUS"] => Some("radius"),
                        ["GAP"] | ["GAP", "WIDTH_HEIGHT"] | ["WIDTH_HEIGHT", "GAP"] => {
                            Some("spacing")
                        }
                        ["FONT_SIZE"] => Some("font-size"),
                        ["LINE_HEIGHT"] => Some("leading"),
                        ["LETTER_SPACING"] => Some("tracking"),
                        ["FONT_WEIGHT"] | ["FONT_STYLE"] => Some("weight"),
                        ["FONT_FAMILY"] => Some("font"),
                        _ => None,
                    }
                });
            let def = match (scope, &def) {
                (Some(sc), Value::Object(_)) => serde_json::json!({"values": def, "scope": sc}),
                (Some(sc), _) => serde_json::json!({"value": def, "scope": sc}),
                _ => def,
            };
            if !def.is_null() {
                vars.insert(name, def);
            }
        }
        let variables = collections
            .into_values()
            .filter(|set| !set.vars.is_empty())
            .map(|VarSet { name, modes, vars }| Collection {
                name,
                modes: if modes.is_empty() {
                    vec!["default".into()]
                } else {
                    modes.into_iter().map(|(_, n)| n).collect()
                },
                vars,
            })
            .collect();

        // Component property keys ("Name#id"), resolving variant defs to their set's def.
        let mut prop_keys = HashMap::new();
        let mut parent_def = HashMap::new();
        for n in nodes.values() {
            for d in n
                .get("componentPropDefs")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let Some(id) = d.get("id").and_then(gid) else {
                    continue;
                };
                if let Some(name) = d.get("name").and_then(Value::as_str) {
                    prop_keys.insert(id.clone(), format!("{name}#{id}"));
                }
                if let Some(p) = d.get("parentPropDefId").and_then(gid) {
                    parent_def.insert(id, p);
                }
            }
        }
        for (child, p) in parent_def {
            if let Some(k) = prop_keys.get(&p).cloned() {
                prop_keys.entry(child).or_insert(k);
            }
        }

        let mut doc = FigDoc {
            rest: Value::Null,
            nodes,
            parent,
            images: fig.images,
            var_names,
            variables,
            prop_keys,
            blobs: vec![],
            children: HashMap::new(),
        };
        let ctx = RestCtx {
            doc: &doc,
            blobs: &blobs,
            children: &children,
        };
        let rest = ctx.file(file_name);
        doc.rest = rest;
        doc.blobs = blobs;
        doc.children = children;
        Ok(doc)
    }
}

pub struct RestCtx<'a> {
    pub doc: &'a FigDoc,
    pub blobs: &'a [Vec<u8>],
    pub children: &'a HashMap<String, Vec<String>>,
}

impl RestCtx<'_> {
    fn file(&self, file_name: &str) -> Value {
        let nodes = &self.doc.nodes;
        let mut components = Map::new();
        let mut sets = Map::new();
        let mut styles = Map::new();
        for (id, n) in nodes {
            let ty = n.get("type").and_then(Value::as_str).unwrap_or("");
            let name = n
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if ty == "SYMBOL" {
                let mut c = Map::new();
                c.insert("name".into(), name.clone().into());
                if let Some(p) = self.doc.parent.get(id)
                    && nodes
                        .get(p)
                        .and_then(|p| p.get("isStateGroup"))
                        .and_then(Value::as_bool)
                        == Some(true)
                {
                    c.insert("componentSetId".into(), p.clone().into());
                }
                components.insert(id.clone(), Value::Object(c));
            }
            if n.get("isStateGroup").and_then(Value::as_bool) == Some(true) {
                sets.insert(id.clone(), serde_json::json!({"name": name}));
            }
            if let Some(st) = n.get("styleType").and_then(Value::as_str) {
                let t = st;
                styles.insert(
                    id.clone(),
                    serde_json::json!({"name": name, "styleType": t}),
                );
            }
        }
        // Pages: canvases under the document, without Figma's internal canvas.
        let doc_id = nodes
            .iter()
            .find(|(_, n)| n.get("type").and_then(Value::as_str) == Some("DOCUMENT"))
            .map(|(id, _)| id.clone())
            .unwrap_or_else(|| "0:0".into());
        let pages: Vec<Value> = self
            .children
            .get(&doc_id)
            .into_iter()
            .flatten()
            .filter_map(|id| nodes.get(id).map(|n| (id, n)))
            .filter(|(_, n)| {
                n.get("type").and_then(Value::as_str) == Some("CANVAS")
                    && n.get("internalOnly").and_then(Value::as_bool) != Some(true)
            })
            .map(|(id, _)| self.node(id, true))
            .collect();
        serde_json::json!({
            "name": file_name,
            "document": {"id": doc_id, "type": "DOCUMENT", "children": pages},
            "components": components,
            "componentSets": sets,
            "styles": styles,
        })
    }

    fn paint(&self, p: &Value) -> Value {
        let mut o = Map::new();
        let ty = p.get("type").and_then(Value::as_str).unwrap_or("SOLID");
        o.insert("type".into(), ty.into());
        o.insert(
            "visible".into(),
            p.get("visible").cloned().unwrap_or(Value::Bool(true)),
        );
        o.insert(
            "opacity".into(),
            p.get("opacity").cloned().unwrap_or(Value::from(1.0)),
        );
        if let Some(c) = p.get("color") {
            o.insert("color".into(), c.clone());
        }
        if let Some(stops) = p.get("stops") {
            o.insert("gradientStops".into(), stops.clone());
        }
        if let Some(t) = p.get("transform") {
            // Handles are the inverse gradient transform applied to the gradient's own
            // start (0, .5), end (1, .5) and width (0, 1) points.
            let (a, b, c, d, e, g) = (
                f(t.get("m00")),
                f(t.get("m10")),
                f(t.get("m01")),
                f(t.get("m11")),
                f(t.get("m02")),
                f(t.get("m12")),
            );
            let det = a * d - b * c;
            if det.abs() > 1e-9 {
                let inv = |x: f64, y: f64| {
                    let (x, y) = (x - e, y - g);
                    serde_json::json!({"x": (d * x - c * y) / det, "y": (-b * x + a * y) / det})
                };
                o.insert(
                    "gradientHandlePositions".into(),
                    serde_json::json!([inv(0.0, 0.5), inv(1.0, 0.5), inv(0.0, 1.0)]),
                );
            }
        }
        if let Some(img) = p.get("image") {
            if let Some(hash) = img
                .get("hash")
                .and_then(Value::as_str)
                .and_then(|s| base64::engine::general_purpose::STANDARD.decode(s).ok())
            {
                let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
                o.insert("imageRef".into(), hex.into());
            }
            o.insert(
                "scaleMode".into(),
                p.get("imageScaleMode")
                    .cloned()
                    .unwrap_or(Value::from("FILL")),
            );
        }
        if let Some(a) = p
            .get("colorVar")
            .and_then(|v| v.get("value"))
            .and_then(|v| v.get("alias"))
            .and_then(gid)
        {
            o.insert("boundVariables".into(), serde_json::json!({"color": {"type": "VARIABLE_ALIAS", "id": format!("VariableID:{a}")}}));
        }
        Value::Object(o)
    }

    fn paints(&self, v: Option<&Value>) -> Value {
        Value::Array(
            v.and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|p| self.paint(p))
                .collect(),
        )
    }

    fn geometry(&self, v: Option<&Value>) -> Value {
        Value::Array(
            v.and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|g| {
                    let blob = g.get("commandsBlob")?.as_u64()? as usize;
                    let path = blob_to_path(self.blobs.get(blob)?)?;
                    let rule = if g.get("windingRule").and_then(Value::as_str) == Some("ODD") {
                        "EVENODD"
                    } else {
                        "NONZERO"
                    };
                    Some(serde_json::json!({"path": path, "windingRule": rule}))
                })
                .collect(),
        )
    }

    fn text_style(&self, n: &Value, out: &mut Map<String, Value>) {
        if let Some(fname) = n.get("fontName") {
            if let Some(fam) = fname.get("family") {
                out.insert("fontFamily".into(), fam.clone());
            }
            let (w, italic) = font_style(
                fname
                    .get("style")
                    .and_then(Value::as_str)
                    .unwrap_or("Regular"),
            );
            out.insert("fontWeight".into(), w.into());
            if italic {
                out.insert("italic".into(), true.into());
            }
        }
        let size = f(n.get("fontSize"));
        if n.get("fontSize").is_some() {
            out.insert("fontSize".into(), n["fontSize"].clone());
        }
        if let Some(ls) = n.get("letterSpacing") {
            let v = f(ls.get("value"));
            let px = if ls.get("units").and_then(Value::as_str) == Some("PERCENT") {
                v / 100.0 * size
            } else {
                v
            };
            out.insert("letterSpacing".into(), px.into());
        }
        if let Some(lh) = n.get("lineHeight") {
            let v = f(lh.get("value"));
            match lh.get("units").and_then(Value::as_str) {
                Some("RAW") => {
                    out.insert("lineHeightUnit".into(), "FONT_SIZE_%".into());
                    out.insert("lineHeightPercentFontSize".into(), (v * 100.0).into());
                }
                Some("PIXELS") => {
                    out.insert("lineHeightUnit".into(), "PIXELS".into());
                    out.insert("lineHeightPx".into(), v.into());
                }
                // Percent of the font's own (intrinsic) line height; 100% = auto.
                _ => {
                    out.insert("lineHeightUnit".into(), "INTRINSIC_%".into());
                }
            }
        }
        for k in [
            "textAlignHorizontal",
            "textAlignVertical",
            "textCase",
            "textDecoration",
        ] {
            if let Some(v) = n.get(k) {
                out.insert(k.into(), v.clone());
            }
        }
        if n.get("fillPaints").is_some() {
            out.insert("fills".into(), self.paints(n.get("fillPaints")));
        }
    }

    /// A raw .fig node as a REST API node.
    pub fn node(&self, id: &str, with_children: bool) -> Value {
        match self.doc.nodes.get(id) {
            Some(n) => self.node_from(id, n, with_children),
            None => Value::Null,
        }
    }

    /// Same as `node`, for a raw node that may carry instance overrides.
    pub fn node_from(&self, id: &str, n: &Value, with_children: bool) -> Value {
        let resolved = self.with_styles(n);
        let n = &resolved;
        let mut o = Map::new();
        let raw_ty = n.get("type").and_then(Value::as_str).unwrap_or("FRAME");
        let state_group = n.get("isStateGroup").and_then(Value::as_bool) == Some(true);
        let ty = match raw_ty {
            "SYMBOL" => "COMPONENT",
            "ROUNDED_RECTANGLE" => "RECTANGLE",
            "FRAME" if state_group => "COMPONENT_SET",
            "FRAME" if n.get("resizeToFit").and_then(Value::as_bool) == Some(true) => "GROUP",
            other => other,
        };
        o.insert("id".into(), id.into());
        o.insert("type".into(), ty.into());
        for k in [
            "name",
            "visible",
            "opacity",
            "blendMode",
            "componentPropertyDefinitions",
        ] {
            if let Some(v) = n.get(k) {
                o.insert(k.into(), v.clone());
            }
        }
        if n.get("mask").and_then(Value::as_bool) == Some(true) {
            o.insert("isMask".into(), true.into());
        }
        if let Some(s) = n.get("size") {
            o.insert("size".into(), s.clone());
        }
        if let Some(t) = n.get("transform") {
            o.insert(
                "relativeTransform".into(),
                serde_json::json!([
                    [f(t.get("m00")), f(t.get("m01")), f(t.get("m02"))],
                    [f(t.get("m10")), f(t.get("m11")), f(t.get("m12"))]
                ]),
            );
        }
        if raw_ty == "CANVAS"
            && let Some(c) = n.get("backgroundColor")
        {
            o.insert("backgroundColor".into(), c.clone());
        }
        o.insert("fills".into(), self.paints(n.get("fillPaints")));
        o.insert("strokes".into(), self.paints(n.get("strokePaints")));
        for (from, to) in [
            ("strokeWeight", "strokeWeight"),
            ("strokeAlign", "strokeAlign"),
            ("strokeCap", "strokeCap"),
            ("strokeJoin", "strokeJoin"),
            ("dashPattern", "strokeDashes"),
            ("cornerRadius", "cornerRadius"),
        ] {
            if let Some(v) = n.get(from) {
                o.insert(to.into(), v.clone());
            }
        }
        if n.get("borderStrokeWeightsIndependent")
            .and_then(Value::as_bool)
            == Some(true)
        {
            o.insert(
                "individualStrokeWeights".into(),
                serde_json::json!({"top": f(n.get("borderTopWeight")), "right": f(n.get("borderRightWeight")), "bottom": f(n.get("borderBottomWeight")), "left": f(n.get("borderLeftWeight"))}),
            );
        }
        if n.get("rectangleCornerRadiiIndependent")
            .and_then(Value::as_bool)
            == Some(true)
        {
            o.insert(
                "rectangleCornerRadii".into(),
                serde_json::json!([
                    f(n.get("rectangleTopLeftCornerRadius")),
                    f(n.get("rectangleTopRightCornerRadius")),
                    f(n.get("rectangleBottomRightCornerRadius")),
                    f(n.get("rectangleBottomLeftCornerRadius"))
                ]),
            );
        }
        let effects: Vec<Value> = n
            .get("effects")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|e| {
                let mut e = e.clone();
                if e.get("type").and_then(Value::as_str) == Some("FOREGROUND_BLUR") {
                    e["type"] = "LAYER_BLUR".into();
                }
                e
            })
            .collect();
        o.insert("effects".into(), Value::Array(effects));
        if matches!(
            ty,
            "FRAME" | "COMPONENT" | "COMPONENT_SET" | "INSTANCE" | "SECTION"
        ) {
            o.insert(
                "clipsContent".into(),
                Value::Bool(n.get("frameMaskDisabled").and_then(Value::as_bool) != Some(true)),
            );
        }

        // Auto-layout.
        let stack = n.get("stackMode").and_then(Value::as_str).unwrap_or("NONE");
        if matches!(stack, "HORIZONTAL" | "VERTICAL" | "GRID") {
            o.insert("layoutMode".into(), stack.into());
            o.insert("itemSpacing".into(), Value::from(f(n.get("stackSpacing"))));
            let h = f(n.get("stackHorizontalPadding"));
            let v = f(n.get("stackVerticalPadding"));
            o.insert("paddingLeft".into(), h.into());
            o.insert("paddingTop".into(), v.into());
            o.insert(
                "paddingRight".into(),
                n.get("stackPaddingRight")
                    .and_then(Value::as_f64)
                    .unwrap_or(h)
                    .into(),
            );
            o.insert(
                "paddingBottom".into(),
                n.get("stackPaddingBottom")
                    .and_then(Value::as_f64)
                    .unwrap_or(v)
                    .into(),
            );
            let justify = match n.get("stackPrimaryAlignItems").and_then(Value::as_str) {
                Some("CENTER") => "CENTER",
                Some("MAX") => "MAX",
                Some("SPACE_EVENLY") | Some("SPACE_BETWEEN") => "SPACE_BETWEEN",
                _ => "MIN",
            };
            o.insert("primaryAxisAlignItems".into(), justify.into());
            let align = match n.get("stackCounterAlignItems").and_then(Value::as_str) {
                Some("CENTER") => "CENTER",
                Some("MAX") => "MAX",
                _ => "MIN",
            };
            o.insert("counterAxisAlignItems".into(), align.into());
            // Defaults when the field is absent (checked against the REST API on real files):
            // the primary axis hugs its content, the counter axis is fixed.
            let mode = |k: &str, default: &'static str| match n.get(k).and_then(Value::as_str) {
                Some("FIXED") => "FIXED",
                Some(_) => "AUTO",
                None => default,
            };
            o.insert(
                "primaryAxisSizingMode".into(),
                mode("stackPrimarySizing", "AUTO").into(),
            );
            o.insert(
                "counterAxisSizingMode".into(),
                mode("stackCounterSizing", "FIXED").into(),
            );
            if n.get("stackWrap").and_then(Value::as_str) == Some("WRAP") {
                o.insert("layoutWrap".into(), "WRAP".into());
                o.insert(
                    "counterAxisSpacing".into(),
                    Value::from(f(n.get("stackCounterSpacing"))),
                );
            }
            if n.get("bordersTakeSpace").and_then(Value::as_bool) == Some(true) {
                o.insert("strokesIncludedInLayout".into(), true.into());
            }
        }
        if let Some(g) = n.get("stackChildPrimaryGrow").and_then(Value::as_f64) {
            o.insert("layoutGrow".into(), g.into());
        }
        if n.get("stackChildAlignSelf").and_then(Value::as_str) == Some("STRETCH") {
            o.insert("layoutAlign".into(), "STRETCH".into());
        }
        if n.get("stackPositioning").and_then(Value::as_str) == Some("ABSOLUTE") {
            o.insert("layoutPositioning".into(), "ABSOLUTE".into());
        }
        for (from, kx, ky) in [
            ("minSize", "minWidth", "minHeight"),
            ("maxSize", "maxWidth", "maxHeight"),
        ] {
            if let Some(m) = n.get(from) {
                let v = m.get("value").unwrap_or(m);
                if let Some(x) = v.get("x").and_then(Value::as_f64).filter(|x| *x > 0.0) {
                    o.insert(kx.into(), x.into());
                }
                if let Some(y) = v.get("y").and_then(Value::as_f64).filter(|y| *y > 0.0) {
                    o.insert(ky.into(), y.into());
                }
            }
        }

        // Text.
        if raw_ty == "TEXT" {
            let td = n.get("textData").cloned().unwrap_or(Value::Null);
            o.insert(
                "characters".into(),
                td.get("characters").cloned().unwrap_or(Value::from("")),
            );
            let mut style = Map::new();
            self.text_style(n, &mut style);
            style.remove("fills");
            o.insert("style".into(), Value::Object(style));
            o.insert(
                "textAutoResize".into(),
                n.get("textAutoResize")
                    .cloned()
                    .unwrap_or(Value::from("NONE")),
            );
            if let Some(m) = n.get("maxLines") {
                o.insert("maxLines".into(), m.clone());
            }
            if let Some(ids) = td.get("characterStyleIDs") {
                o.insert("characterStyleOverrides".into(), ids.clone());
                let mut table = Map::new();
                for s in td
                    .get("styleOverrideTable")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let id = s.get("styleID").and_then(Value::as_u64).unwrap_or(0);
                    let mut st = Map::new();
                    self.text_style(s, &mut st);
                    for k in [
                        "textAlignHorizontal",
                        "textAlignVertical",
                        "lineHeightUnit",
                        "lineHeightPx",
                        "lineHeightPercentFontSize",
                    ] {
                        st.remove(k);
                    }
                    table.insert(id.to_string(), Value::Object(st));
                }
                o.insert("styleOverrideTable".into(), Value::Object(table));
            }
        }

        // Vectors.
        if n.get("fillGeometry").is_some() {
            o.insert("fillGeometry".into(), self.geometry(n.get("fillGeometry")));
        }
        if n.get("strokeGeometry").is_some() {
            o.insert(
                "strokeGeometry".into(),
                self.geometry(n.get("strokeGeometry")),
            );
        }
        if let Some(arc) = n.get("arcData") {
            o.insert("arcData".into(), arc.clone());
        }

        // Styles and variables.
        let mut styles = Map::new();
        for (from, to) in [
            ("styleIdForFill", "fill"),
            ("styleIdForStrokeFill", "stroke"),
            ("styleIdForText", "text"),
            ("styleIdForEffect", "effect"),
        ] {
            if let Some(s) = n.get(from).and_then(gid) {
                styles.insert(to.into(), s.into());
            }
        }
        if !styles.is_empty() {
            o.insert("styles".into(), Value::Object(styles));
        }
        let mut bound = Map::new();
        for e in n
            .get("parameterConsumptionMap")
            .and_then(|m| m.get("entries"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(alias) = e
                .get("variableData")
                .and_then(|d| d.get("value"))
                .and_then(|v| v.get("alias"))
                .and_then(gid)
            else {
                continue;
            };
            let field = match e.get("variableField").and_then(Value::as_str) {
                Some("STACK_SPACING") => "itemSpacing",
                Some("STACK_PADDING_LEFT") => "paddingLeft",
                Some("STACK_PADDING_TOP") => "paddingTop",
                Some("STACK_PADDING_RIGHT") => "paddingRight",
                Some("STACK_PADDING_BOTTOM") => "paddingBottom",
                Some("CORNER_RADIUS") => "cornerRadius",
                Some("RECTANGLE_TOP_LEFT_CORNER_RADIUS") => "topLeftRadius",
                Some("FONT_SIZE") => "fontSize",
                _ => continue,
            };
            bound.insert(
                field.into(),
                serde_json::json!({"type": "VARIABLE_ALIAS", "id": format!("VariableID:{alias}")}),
            );
        }
        if !bound.is_empty() {
            o.insert("boundVariables".into(), Value::Object(bound));
        }

        // Components.
        let mut defs = Map::new();
        for d in n
            .get("componentPropDefs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let (Some(id), Some(name)) = (
                d.get("id").and_then(gid),
                d.get("name").and_then(Value::as_str),
            ) else {
                continue;
            };
            let ty = match d.get("type").and_then(Value::as_str) {
                Some("BOOL") => "BOOLEAN",
                Some("TEXT") => "TEXT",
                Some("INSTANCE_SWAP") => "INSTANCE_SWAP",
                Some("VARIANT") => "VARIANT",
                _ => continue,
            };
            let iv = d.get("initialValue").cloned().unwrap_or(Value::Null);
            let default = iv
                .get("textValue")
                .and_then(|t| t.get("characters"))
                .cloned()
                .or_else(|| iv.get("boolValue").cloned())
                .or_else(|| iv.get("guidValue").and_then(gid).map(Value::String))
                .unwrap_or(Value::Null);
            defs.insert(
                format!("{name}#{id}"),
                serde_json::json!({"type": ty, "defaultValue": default}),
            );
        }
        if !defs.is_empty() {
            o.insert("componentPropertyDefinitions".into(), Value::Object(defs));
        }
        let mut refs = Map::new();
        // Newer files bind component properties through parameterConsumptionMap (PROP_REF).
        for e in n
            .get("parameterConsumptionMap")
            .and_then(|m| m.get("entries"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(def) = e
                .get("variableData")
                .and_then(|d| d.get("value"))
                .and_then(|v| v.get("propRefValue"))
                .and_then(|p| p.get("defId"))
                .and_then(gid)
            else {
                continue;
            };
            let Some(key) = self.doc.prop_keys.get(&def) else {
                continue;
            };
            let field = match e.get("variableField").and_then(Value::as_str) {
                Some("TEXT_DATA") => "characters",
                Some("VISIBLE") => "visible",
                Some("OVERRIDDEN_SYMBOL_ID") => "mainComponent",
                _ => continue,
            };
            refs.insert(field.into(), key.clone().into());
        }
        for r in n
            .get("componentPropRefs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(key) = r
                .get("defID")
                .and_then(gid)
                .and_then(|d| self.doc.prop_keys.get(&d))
            else {
                continue;
            };
            let field = match r.get("componentPropNodeField").and_then(Value::as_str) {
                Some("TEXT_DATA") => "characters",
                Some("VISIBLE") => "visible",
                Some("OVERRIDDEN_SYMBOL_ID") => "mainComponent",
                _ => continue,
            };
            refs.insert(field.into(), key.clone().into());
        }
        if !refs.is_empty() {
            o.insert("componentPropertyReferences".into(), Value::Object(refs));
        }
        if raw_ty == "INSTANCE" {
            let sd = n.get("symbolData").cloned().unwrap_or(Value::Null);
            if let Some(sym) = sd.get("symbolID").and_then(gid) {
                o.insert("componentId".into(), sym.into());
            }
            o.insert(
                "componentProperties".into(),
                Value::Object(self.assignments(n.get("componentPropAssignments"))),
            );
            o.insert(
                "figOverrides".into(),
                sd.get("symbolOverrides")
                    .cloned()
                    .unwrap_or(Value::Array(vec![])),
            );
        }

        if with_children && raw_ty != "INSTANCE" {
            let kids: Vec<Value> = self
                .children
                .get(id)
                .into_iter()
                .flatten()
                .filter(|k| {
                    !matches!(
                        self.doc
                            .nodes
                            .get(*k)
                            .and_then(|n| n.get("type"))
                            .and_then(Value::as_str),
                        Some("VARIABLE" | "VARIABLE_SET")
                    )
                })
                .map(|k| self.node(k, true))
                .collect();
            o.insert("children".into(), Value::Array(kids));
        }
        Value::Object(o)
    }

    /// A node's own style fields can be stale: the referenced text / fill / effect style
    /// nodes hold the real values.
    fn with_styles(&self, n: &Value) -> Value {
        let mut out = n.clone();
        let style = |k: &str| {
            n.get(k)
                .and_then(gid)
                .and_then(|id| self.doc.nodes.get(&id))
        };
        if let Some(o) = out.as_object_mut() {
            if let Some(st) = style("styleIdForText") {
                for k in [
                    "fontName",
                    "fontSize",
                    "letterSpacing",
                    "lineHeight",
                    "textCase",
                    "textDecoration",
                    "paragraphSpacing",
                ] {
                    if let Some(v) = st.get(k) {
                        o.insert(k.into(), v.clone());
                    }
                }
            }
            if let Some(st) = style("styleIdForFill")
                && let Some(v) = st.get("fillPaints")
            {
                o.insert("fillPaints".into(), v.clone());
            }
            if let Some(st) = style("styleIdForStrokeFill")
                && let Some(v) = st.get("fillPaints")
            {
                o.insert("strokePaints".into(), v.clone());
            }
            if let Some(st) = style("styleIdForEffect")
                && let Some(v) = st.get("effects")
            {
                o.insert("effects".into(), v.clone());
            }
            // Character overrides that use a text style.
            if let Some(Value::Array(table)) = o
                .get_mut("textData")
                .and_then(|t| t.get_mut("styleOverrideTable"))
            {
                for entry in table.iter_mut() {
                    let st = entry
                        .get("styleIdForText")
                        .and_then(gid)
                        .and_then(|id| self.doc.nodes.get(&id))
                        .cloned();
                    if let (Some(st), Some(e)) = (st, entry.as_object_mut()) {
                        for k in [
                            "fontName",
                            "fontSize",
                            "letterSpacing",
                            "lineHeight",
                            "textCase",
                            "textDecoration",
                        ] {
                            if let Some(v) = st.get(k) {
                                e.entry(k.to_string()).or_insert(v.clone());
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// componentPropAssignments -> REST componentProperties.
    pub fn assignments(&self, v: Option<&Value>) -> Map<String, Value> {
        let mut out = Map::new();
        for a in v.and_then(Value::as_array).into_iter().flatten() {
            let Some(key) = a
                .get("defID")
                .and_then(gid)
                .and_then(|d| self.doc.prop_keys.get(&d))
            else {
                continue;
            };
            let val = a.get("value").cloned().unwrap_or(Value::Null);
            let (ty, value) = if let Some(t) = val.get("textValue") {
                (
                    "TEXT",
                    t.get("characters").cloned().unwrap_or(Value::from("")),
                )
            } else if let Some(b) = val.get("boolValue") {
                ("BOOLEAN", b.clone())
            } else if let Some(g) = val.get("guidValue").and_then(gid) {
                ("INSTANCE_SWAP", Value::String(g))
            } else {
                continue;
            };
            out.insert(key.clone(), serde_json::json!({"type": ty, "value": value}));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kiwi_numbers() {
        // var uint 300 = 0xAC 0x02; var int -3 = zigzag 5.
        let data = [0xAC, 0x02, 5, 0];
        let mut bb = Bb::new(&data);
        assert_eq!(bb.var_uint().unwrap(), 300);
        assert_eq!(bb.var_int().unwrap(), -3);
        assert_eq!(bb.var_float().unwrap(), 0.0);
        // 1.5f32 = 0x3FC00000, stored with the exponent rotated to the low byte.
        let bits = 1.5f32.to_bits().rotate_right(23).to_le_bytes();
        let mut bb = Bb::new(&bits);
        assert_eq!(bb.var_float().unwrap(), 1.5);
    }

    #[test]
    fn schema_and_message() {
        // Schema: struct Vec { x float = 1 } message Message { name string = 1; v Vec = 2; tags string[] = 3 }
        let mut s = vec![2u8];
        s.extend(b"Vec\0");
        s.push(1); // struct
        s.push(1);
        s.extend(b"x\0");
        s.push(9); // zigzag(-5) = 9 -> float
        s.push(0);
        s.push(1);
        s.extend(b"Message\0");
        s.push(2); // message
        s.push(3);
        s.extend(b"name\0");
        s.push(11); // zigzag(-6) -> string
        s.push(0);
        s.push(1);
        s.extend(b"v\0");
        s.push(0); // definition 0 (Vec)
        s.push(0);
        s.push(2);
        s.extend(b"tags\0");
        s.push(11);
        s.push(1); // array
        s.push(3);
        let schema = Schema::decode(&s).unwrap();
        let mut m = vec![1u8];
        m.extend(b"Hi\0");
        m.push(2);
        m.push(0); // x = 0.0
        m.push(3);
        m.push(2);
        m.extend(b"a\0b\0");
        m.push(0);
        let mut bb = Bb::new(&m);
        let v = schema.decode_def(&mut bb, 1).unwrap();
        assert_eq!(
            v,
            serde_json::json!({"name": "Hi", "v": {"x": 0.0}, "tags": ["a", "b"]})
        );
    }

    #[test]
    fn crafted_schemas_fail_instead_of_crashing() {
        // struct S { s S }   struct E {}   message M { e E[] = 1 }
        let mut s = vec![3u8];
        s.extend(b"S\0");
        s.extend([1, 1]); // struct, one field
        s.extend(b"s\0");
        s.extend([0, 0, 1]); // type: definition 0 (itself), not an array, value 1
        s.extend(b"E\0");
        s.extend([1, 0]); // struct, no field
        s.extend(b"M\0");
        s.extend([2, 1]); // message, one field
        s.extend(b"e\0");
        s.extend([2, 1, 1]); // type: definition 1, array, value 1
        let schema = Schema::decode(&s).unwrap();
        // A struct holding itself reads no byte: without a limit it would recurse forever.
        assert_eq!(schema.decode_def(&mut Bb::new(&[]), 0).unwrap_err(), "kiwi data nested too deep");
        // 4 billion empty structs announced by 5 bytes.
        let m = [1, 0xFF, 0xFF, 0xFF, 0xFF, 0x0F, 0];
        assert_eq!(schema.decode_def(&mut Bb::new(&m), 2).unwrap_err(), "kiwi array longer than its data");
        // As many empty structs as bytes left: read, but each counts against the values the
        // reader may make, so a small file never fills the memory.
        let mut m = vec![1, 0xE8, 0x07]; // e: 1000 items
        m.extend([0; 1000]);
        assert_eq!(schema.decode_def(&mut Bb::new(&m), 2).unwrap()["e"].as_array().unwrap().len(), 1000);
        let mut bb = Bb { values_left: 999, ..Bb::new(&m) };
        assert_eq!(schema.decode_def(&mut bb, 2).unwrap_err(), "kiwi data holds too many values");
    }

    #[test]
    fn a_parent_loop_is_cut_and_a_repeated_node_kept_once() {
        let g = |l: u64| serde_json::json!({"sessionID": 1, "localID": l});
        let node = |l: u64, ty: &str, parent: Option<u64>| {
            let mut n = serde_json::json!({"guid": g(l), "type": ty, "name": format!("n{l}")});
            if let Some(p) = parent {
                n["parentIndex"] = serde_json::json!({"guid": g(p), "position": "a"});
            }
            n
        };
        let changes = vec![
            node(0, "DOCUMENT", None),
            node(1, "CANVAS", Some(0)),
            node(2, "FRAME", Some(1)),
            node(2, "FRAME", Some(1)),
            // 3 and 4 are each other's parent.
            node(3, "FRAME", Some(4)),
            node(4, "FRAME", Some(3)),
        ];
        let file = FigFile { version: 1, message: serde_json::json!({"nodeChanges": changes}), images: HashMap::new(), meta: Value::Null };
        let doc = FigDoc::new(file, "t").unwrap();
        assert_eq!(doc.children["1:1"], ["1:2"]);
        assert!(!doc.parent.contains_key("1:3") && !doc.parent.contains_key("1:4"));

        // A chain deeper than MAX_DEPTH, listed from its deepest node up: cut at MAX_DEPTH.
        let n = MAX_DEPTH as u64 + 50;
        let changes: Vec<Value> = (1..=n).rev().map(|l| node(l, "FRAME", Some(l - 1))).chain([node(0, "DOCUMENT", None)]).collect();
        let file = FigFile { version: 1, message: serde_json::json!({"nodeChanges": changes}), images: HashMap::new(), meta: Value::Null };
        let doc = FigDoc::new(file, "t").unwrap();
        let depth = |id: &str| std::iter::successors(Some(id), |c| doc.parent.get(*c).map(String::as_str)).count() - 1;
        let deepest = doc.parent.keys().map(|id| depth(id)).max().unwrap();
        assert_eq!(deepest, MAX_DEPTH as usize);
    }

    #[test]
    fn unpacking_stops_at_the_limit() {
        let zeros = vec![0u8; 4096];
        assert_eq!(read_capped(&zeros[..], 4096, "t").unwrap().len(), 4096);
        assert_eq!(read_capped(&zeros[..], 4095, "t").unwrap_err(), "t: more than 0 MB once unpacked");
    }

    #[test]
    fn geometry_blob() {
        let mut b = vec![1u8];
        for v in [0f32, 0.0] {
            b.extend(v.to_le_bytes());
        }
        b.push(2);
        for v in [10f32, 5.5] {
            b.extend(v.to_le_bytes());
        }
        b.push(0);
        assert_eq!(blob_to_path(&b).unwrap(), "M0 0L10 5.5Z");
    }

    #[test]
    fn font_styles() {
        assert_eq!(font_style("Semi Bold"), (600, false));
        assert_eq!(font_style("Bold Italic"), (700, true));
        assert_eq!(font_style("Regular"), (400, false));
    }
}
