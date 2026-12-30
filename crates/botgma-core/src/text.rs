//! Font database, glyph measurement and text line breaking.
//! Line breaks are computed here (not by the renderer) so the browser view and the PNG export
//! wrap text identically.

use crate::model::Paint;
use resvg::usvg::fontdb::{Database, Family, ID, Query, Source, Style, Weight};
use skrifa::instance::{LocationRef, Size};
use skrifa::{FontRef, MetadataProvider};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

pub const DEFAULT_FONT: &str = "Helvetica Neue";
const FALLBACKS: &[&str] = &["Helvetica Neue", "Helvetica", "Arial"];

struct FaceMetrics {
    upem: f32,
    ascent: f32,
    descent: f32,
    location: Vec<(String, f32)>,
    advances: HashMap<char, f32>,
}

struct FontState {
    db: Arc<Database>,
    fonts_dirs: Vec<PathBuf>,
    /// The installed families as their fonts write them, by lowercase name: the database only
    /// finds a family by its exact name, while CSS ignores the case.
    names: HashMap<String, String>,
    /// The face found for each (family, weight, italic), and whether the family is missing
    /// (the face is then a fallback): every render using it reports it again.
    faces: HashMap<(String, u16, bool), (Option<ID>, bool)>,
    metrics: HashMap<(ID, u16), FaceMetrics>,
}

static STATE: OnceLock<RwLock<Option<FontState>>> = OnceLock::new();

thread_local! {
    /// Fonts the renders of this thread asked for that are not installed: a render reports its
    /// own, never those of a render running on another thread.
    static MISSING: RefCell<Vec<String>> = RefCell::default();
}

fn state() -> &'static RwLock<Option<FontState>> {
    STATE.get_or_init(|| RwLock::new(None))
}

// The font state is a cache: a panic while it was locked must not make every later render
// panic too (the MCP server would stay broken until restarted), so a poisoned lock is reused.
fn read_state() -> RwLockReadGuard<'static, Option<FontState>> {
    state().read().unwrap_or_else(PoisonError::into_inner)
}

fn write_state() -> RwLockWriteGuard<'static, Option<FontState>> {
    state().write().unwrap_or_else(PoisonError::into_inner)
}

/// Load system fonts plus the fonts installed in the given folders. Call again after adding fonts.
pub fn init(fonts_dirs: &[PathBuf]) {
    let mut db = Database::new();
    db.load_system_fonts();
    for dir in fonts_dirs {
        db.load_fonts_dir(dir);
    }
    // LastResort covers every code point with "?" boxes: if it stays, the renderer picks it
    // as fallback before real fonts such as Apple Color Emoji.
    let last_resort: Vec<ID> = db
        .faces()
        .filter(|f| {
            f.families
                .iter()
                .any(|(n, _)| n.contains("LastResort") || n.contains("Last Resort"))
        })
        .map(|f| f.id)
        .collect();
    for id in last_resort {
        db.remove_face(id);
    }
    // Map font files once. Otherwise every glyph lookup (text measurement, text turned into
    // paths for PNG / PDF) opens and maps the file again: most of the time of a PNG of a page
    // with a lot of text went there.
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mappable = |path: &std::path::Path| {
        fonts_dirs.iter().any(|d| path.starts_with(d)) || home.as_ref().is_none_or(|h| !path.starts_with(h))
    };
    let ids: Vec<ID> = db
        .faces()
        .filter(|f| matches!(&f.source, Source::File(path) if mappable(path)))
        .map(|f| f.id)
        .collect();
    for id in ids {
        // SAFETY: a mapped file must not be truncated (that would crash the process on the
        // next read). Only files nobody rewrites in place are mapped: system fonts, replaced
        // by OS updates, and Botgma's font folders, which it writes by renaming a complete
        // file into place (see `download_google_font`). Other fonts in the home folder (user
        // fonts any tool may overwrite) keep being read on each use.
        unsafe {
            db.make_shared_face_data(id);
        }
    }
    db.set_sans_serif_family(DEFAULT_FONT);
    let names = db.faces().flat_map(|f| &f.families).map(|(n, _)| (n.to_ascii_lowercase(), n.clone())).collect();
    *write_state() = Some(FontState {
        db: Arc::new(db),
        fonts_dirs: fonts_dirs.to_vec(),
        names,
        faces: HashMap::new(),
        metrics: HashMap::new(),
    });
}

pub fn reload() {
    let dir = read_state()
        .as_ref()
        .map(|s| s.fonts_dirs.clone());
    if let Some(dirs) = dir {
        init(&dirs);
    }
}

pub fn db() -> Arc<Database> {
    read_state()
        .as_ref()
        .expect("fonts not initialised")
        .db
        .clone()
}

pub fn families() -> Vec<String> {
    let db = db();
    let mut v: Vec<String> = db
        .faces()
        .filter_map(|f| f.families.first().map(|(n, _)| n.clone()))
        .filter(|n| !n.starts_with('.'))
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Fonts requested by a design that are not installed (reported back to Claude as warnings).
pub fn take_missing() -> Vec<String> {
    MISSING.take()
}

/// The family as its font writes it (`arial` is `Arial`), or as given when it is not installed.
pub fn family_name(family: &str) -> String {
    read_state().as_ref().and_then(|st| st.names.get(&family.to_ascii_lowercase())).map_or(family, String::as_str).to_string()
}

fn note_missing(family: &str) {
    MISSING.with_borrow_mut(|missing| {
        if !missing.iter().any(|m| m.eq_ignore_ascii_case(family)) {
            missing.push(family.to_string());
        }
    });
}

/// System font aliases (CSS generic names and Apple names) -> installed family names.
pub fn system_alias(family: &str) -> Option<&'static [&'static str]> {
    let f = family.trim().trim_matches(['\'', '"']).to_ascii_lowercase();
    Some(match f.as_str() {
        "system-ui" | "-apple-system" | "blinkmacsystemfont" | "system" | "ui-sans-serif" | "sf pro" | "sf pro text"
        | "sf pro display" | "san francisco" | "system font" => &[".SF NS", "SF Pro", "SF Pro Text", "Segoe UI", "Roboto", "Helvetica Neue"],
        "ui-monospace" | "sf mono" | "monospace" => &[".SF NS Mono", "SF Mono", "Menlo", "Consolas"],
        "ui-rounded" | "sf pro rounded" => &[".SF NS Rounded", "SF Pro Rounded"],
        "ui-serif" | "new york" | "serif" => &["New York", ".New York", "Georgia", "Times New Roman"],
        _ => return None,
    })
}

/// CSS font stack for a system alias (browser side and code export).
pub fn system_stack(family: &str) -> Option<&'static str> {
    let first = system_alias(family)?.first()?;
    Some(match *first {
        ".SF NS" => "system-ui, -apple-system, BlinkMacSystemFont, \"Segoe UI\", Roboto, sans-serif",
        ".SF NS Mono" => "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
        ".SF NS Rounded" => "ui-rounded, system-ui, sans-serif",
        _ => "ui-serif, \"New York\", Georgia, serif",
    })
}

fn resolve_face(st: &mut FontState, family: &str, weight: u16, italic: bool) -> Option<ID> {
    let key = (family.to_ascii_lowercase(), weight, italic);
    if let Some(&(id, missing)) = st.faces.get(&key) {
        if missing {
            note_missing(family);
        }
        return id;
    }
    let style = if italic { Style::Italic } else { Style::Normal };
    let query = |name: &str| {
        st.db.query(&Query {
            families: &[Family::Name(name)],
            weight: Weight(weight),
            style,
            ..Default::default()
        })
    };
    let mut id = match st.names.get(&key.0) {
        Some(name) => query(name),
        None => system_alias(family).and_then(|names| names.iter().find_map(|n| query(n))),
    };
    let missing = id.is_none();
    if missing {
        note_missing(family);
        id = FALLBACKS.iter().find_map(|f| query(f));
    }
    st.faces.insert(key, (id, missing));
    id
}

fn with_metrics<T>(
    id: ID,
    weight: u16,
    f: impl FnOnce(&mut FaceMetrics, &Database) -> T,
) -> Option<T> {
    let mut guard = write_state();
    let st = guard.as_mut()?;
    if !st.metrics.contains_key(&(id, weight)) {
        let m = st.db.with_face_data(id, |data, index| {
            let font = FontRef::from_index(data, index).ok()?;
            let has_wght = font
                .axes()
                .iter()
                .any(|a| a.tag() == skrifa::Tag::new(b"wght"));
            let location: Vec<(String, f32)> = if has_wght {
                vec![("wght".into(), weight as f32)]
            } else {
                vec![]
            };
            let loc = font
                .axes()
                .location(location.iter().map(|(t, v)| (t.as_str(), *v)));
            let m = font.metrics(Size::unscaled(), &loc);
            let upem = m.units_per_em as f32;
            Some(FaceMetrics {
                upem,
                ascent: m.ascent / upem,
                descent: -m.descent / upem,
                location,
                advances: HashMap::new(),
            })
        })??;
        st.metrics.insert((id, weight), m);
    }
    let db = st.db.clone();
    let m = st.metrics.get_mut(&(id, weight))?;
    Some(f(m, &db))
}

#[derive(Clone, Debug)]
pub struct RunStyle {
    pub family: String,
    pub size: f32,
    pub weight: u16,
    pub italic: bool,
    pub letter_spacing: f32,
    pub decoration: Option<String>,
    pub fill: Vec<Paint>,
}

struct Measurer {
    face: Option<ID>,
    weight: u16,
}

impl Measurer {
    fn new(s: &RunStyle) -> Self {
        let mut guard = write_state();
        let st = guard.as_mut().expect("fonts not initialised");
        Measurer {
            face: resolve_face(st, &s.family, s.weight, s.italic),
            weight: s.weight,
        }
    }

    /// Width of `text` in em units (without letter spacing).
    fn em_width(&self, text: &str) -> f32 {
        let Some(id) = self.face else {
            return text.chars().count() as f32 * 0.55;
        };
        with_metrics(id, self.weight, |m, db| {
            let mut total = 0.0;
            let mut todo = vec![];
            for c in text.chars() {
                match m.advances.get(&c) {
                    Some(a) => total += a,
                    None => todo.push(c),
                }
            }
            if !todo.is_empty() {
                let found: Vec<(char, f32)> = db
                    .with_face_data(id, |data, index| {
                        let font = FontRef::from_index(data, index).ok()?;
                        let loc = font
                            .axes()
                            .location(m.location.iter().map(|(t, v)| (t.as_str(), *v)));
                        let gm = font.glyph_metrics(Size::unscaled(), LocationRef::from(&loc));
                        let cmap = font.charmap();
                        Some(
                            todo.iter()
                                .map(|&c| {
                                    let adv = cmap
                                        .map(c)
                                        .and_then(|g| gm.advance_width(g))
                                        .map(|a| a / m.upem)
                                        .unwrap_or(if (c as u32) > 0x2000 { 1.1 } else { 0.55 });
                                    (c, adv)
                                })
                                .collect(),
                        )
                    })
                    .flatten()
                    .unwrap_or_default();
                for (c, a) in found {
                    total += a;
                    m.advances.insert(c, a);
                }
            }
            total
        })
        .unwrap_or(0.0)
    }

    fn ascent_descent(&self) -> (f32, f32) {
        self.face
            .and_then(|id| with_metrics(id, self.weight, |m, _| (m.ascent, m.descent)))
            .unwrap_or((0.9, 0.22))
    }
}

#[derive(Clone, Copy, Debug)]
pub enum LineHeight {
    Auto,
    Mult(f32),
    Px(f32),
}

#[derive(Clone, Debug)]
pub struct TextLine {
    /// (style index, text)
    pub runs: Vec<(usize, String)>,
    pub baseline: f32,
    /// Advance width of the line's text.
    pub width: f32,
}

#[derive(Clone, Debug)]
pub struct TextLayout {
    pub styles: Vec<RunStyle>,
    pub lines: Vec<TextLine>,
    pub width: f32,
    pub height: f32,
}

enum Piece {
    Word(usize, String),
    Space(usize, String),
    Break(usize),
}

fn pieces(runs: &[(RunStyle, String)]) -> Vec<Piece> {
    let mut out = vec![];
    for (i, (_, text)) in runs.iter().enumerate() {
        let mut cur = String::new();
        let mut cur_space = false;
        let flush = |cur: &mut String, space: bool, out: &mut Vec<Piece>| {
            if !cur.is_empty() {
                let s = std::mem::take(cur);
                out.push(if space {
                    Piece::Space(i, s)
                } else {
                    Piece::Word(i, s)
                });
            }
        };
        for c in text.chars() {
            if c == '\n' {
                flush(&mut cur, cur_space, &mut out);
                out.push(Piece::Break(i));
            } else {
                let is_space = c == ' ' || c == '\t';
                if is_space != cur_space {
                    flush(&mut cur, cur_space, &mut out);
                    cur_space = is_space;
                }
                cur.push(if c == '\t' { ' ' } else { c });
                // Allow breaks after hyphens and slashes inside long words.
                if !is_space && (c == '-' || c == '/') {
                    flush(&mut cur, false, &mut out);
                }
            }
        }
        flush(&mut cur, cur_space, &mut out);
    }
    out
}

pub fn layout_text(
    runs: Vec<(RunStyle, String)>,
    wrap: Option<f32>,
    line_height: LineHeight,
    max_lines: Option<usize>,
    paragraph_spacing: f32,
) -> TextLayout {
    let measurers: Vec<Measurer> = runs.iter().map(|(s, _)| Measurer::new(s)).collect();
    let styles: Vec<RunStyle> = runs.iter().map(|(s, _)| s.clone()).collect();
    let width_of = |i: usize, t: &str| {
        measurers[i].em_width(t) * styles[i].size
            + styles[i].letter_spacing * t.chars().count() as f32
    };
    let wrap = wrap.map(|w| w + 0.01);

    let mut lines: Vec<(Vec<(usize, String)>, usize)> = vec![]; // runs + style index for empty lines
    let mut cur: Vec<(usize, String)> = vec![];
    let mut cur_w = 0.0;
    let push_text = |cur: &mut Vec<(usize, String)>, i: usize, t: &str| match cur.last_mut() {
        Some((j, s)) if *j == i => s.push_str(t),
        _ => cur.push((i, t.to_string())),
    };
    let mut last_style = 0;
    for p in pieces(&runs) {
        match p {
            Piece::Break(i) => {
                lines.push((std::mem::take(&mut cur), i));
                cur_w = 0.0;
                last_style = i;
            }
            Piece::Space(i, s) => {
                last_style = i;
                if cur.is_empty()
                    && !lines.is_empty()
                    && wrap.is_some()
                    && lines_ended_by_wrap(&lines)
                {
                    continue; // drop leading spaces on wrapped lines
                }
                cur_w += width_of(i, &s);
                push_text(&mut cur, i, &s);
            }
            Piece::Word(i, s) => {
                last_style = i;
                let w = width_of(i, &s);
                if let Some(max) = wrap {
                    if cur_w + w > max && has_content(&cur) {
                        trim_trailing(&mut cur);
                        lines.push((std::mem::take(&mut cur), usize::MAX));
                        cur_w = 0.0;
                    }
                    if w > max {
                        // Break a word that is wider than the box, character by character.
                        for c in s.chars() {
                            let cw = width_of(i, &c.to_string());
                            if cur_w + cw > max && has_content(&cur) {
                                lines.push((std::mem::take(&mut cur), usize::MAX));
                                cur_w = 0.0;
                            }
                            cur_w += cw;
                            push_text(&mut cur, i, &c.to_string());
                        }
                        continue;
                    }
                }
                cur_w += w;
                push_text(&mut cur, i, &s);
            }
        }
    }
    lines.push((cur, last_style));

    if let Some(max) = max_lines.filter(|m| *m > 0)
        && lines.len() > max
    {
        lines.truncate(max);
        let last = &mut lines[max - 1].0;
        trim_trailing(last);
        let limit = wrap.unwrap_or(f32::MAX);
        loop {
            let w: f32 = last.iter().map(|(i, t)| width_of(*i, t)).sum::<f32>()
                + last.last().map(|(i, _)| width_of(*i, "…")).unwrap_or(0.0);
            if w <= limit || last.is_empty() {
                break;
            }
            if let Some((_, t)) = last.last_mut() {
                t.pop();
                if t.is_empty() {
                    last.pop();
                }
            }
        }
        trim_trailing(last);
        match last.last_mut() {
            Some((_, t)) => t.push('…'),
            None => last.push((0, "…".into())),
        }
    }

    let mut out = vec![];
    let mut y = 0.0;
    let mut max_w: f32 = 0.0;
    let count = lines.len();
    for (index, (mut runs_in_line, empty_style)) in lines.into_iter().enumerate() {
        // A line ended by "\n" closes a paragraph.
        let ends_paragraph = empty_style != usize::MAX && index + 1 < count;
        if wrap.is_some() {
            trim_trailing(&mut runs_in_line);
        }
        let used: Vec<usize> = if runs_in_line.is_empty() {
            vec![if empty_style == usize::MAX {
                0
            } else {
                empty_style.min(styles.len().saturating_sub(1))
            }]
        } else {
            runs_in_line.iter().map(|(i, _)| *i).collect()
        };
        let mut height: f32 = 0.0;
        let mut asc: f32 = 0.0;
        let mut desc: f32 = 0.0;
        for &i in &used {
            if styles.is_empty() {
                break;
            }
            let (a, d) = measurers[i].ascent_descent();
            let size = styles[i].size;
            let lh = match line_height {
                LineHeight::Auto => (a + d) * size,
                LineHeight::Mult(m) => m * size,
                LineHeight::Px(p) => p,
            };
            height = height.max(lh);
            asc = asc.max(a * size);
            desc = desc.max(d * size);
        }
        let width: f32 = runs_in_line.iter().map(|(i, t)| width_of(*i, t)).sum();
        max_w = max_w.max(width);
        let baseline = y + (height - (asc + desc)) / 2.0 + asc;
        out.push(TextLine {
            runs: runs_in_line,
            baseline,
            width,
        });
        y += height;
        if ends_paragraph {
            y += paragraph_spacing;
        }
    }
    TextLayout {
        styles,
        lines: out,
        width: max_w.ceil(),
        height: y,
    }
}

fn has_content(line: &[(usize, String)]) -> bool {
    line.iter().any(|(_, t)| !t.trim().is_empty())
}

fn lines_ended_by_wrap(lines: &[(Vec<(usize, String)>, usize)]) -> bool {
    lines.last().map(|(_, s)| *s == usize::MAX).unwrap_or(false)
}

fn trim_trailing(line: &mut Vec<(usize, String)>) {
    while let Some((_, t)) = line.last_mut() {
        let trimmed = t.trim_end().len();
        t.truncate(trimmed);
        if t.is_empty() {
            line.pop();
        } else {
            break;
        }
    }
}

pub fn apply_transform(text: &str, transform: Option<&str>) -> String {
    match transform {
        Some("uppercase") | Some("upper") => text.to_uppercase(),
        Some("lowercase") | Some("lower") => text.to_lowercase(),
        Some("capitalize") | Some("title") => text
            .split(' ')
            .map(|w| {
                let mut c = w.chars();
                match c.next() {
                    Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
        _ => text.to_string(),
    }
}

/// Downloads every weight and style of a Google Fonts family into the fonts folder.
/// Returns the number of font files present for it.
pub fn download_google_font(store: &crate::store::Store, family: &str) -> Result<usize, String> {
    // A family name goes into a URL and into file names: letters, digits and spaces only.
    let family = family.trim();
    if family.is_empty() || !family.chars().all(|c| c.is_alphanumeric() || c == ' ') {
        return Err(format!("'{family}' is not a Google Fonts family name (letters, digits and spaces)"));
    }
    let fam = family.replace(' ', "+");
    // The CSS API rejects a request if any asked weight is missing, and families cover
    // different weight ranges: ask for each weight/style separately (in parallel).
    let variants: Vec<String> = (0..2)
        .flat_map(|ital| {
            let fam = fam.clone();
            (1..=9).map(move |w| format!("{fam}:ital,wght@{ital},{}", w * 100))
        })
        .collect();
    let bodies: Vec<String> = std::thread::scope(|s| {
        let handles: Vec<_> = variants
            .iter()
            .map(|v| {
                s.spawn(move || {
                    let url = format!("https://fonts.googleapis.com/css2?family={v}");
                    crate::http_get(&url, 30)
                        .header("User-Agent", "curl/8.0")
                        .call()
                        .ok()
                        .and_then(|r| r.into_body().read_to_string().ok())
                })
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().ok().flatten())
            .collect()
    });
    if bodies.is_empty() {
        return Err(format!("Google Fonts has no family '{family}'"));
    }
    let css = bodies.join("\n");
    let mut count = 0;
    for block in css.split("@font-face").skip(1) {
        let get = |key: &str| {
            block.find(key).map(|i| {
                let rest = &block[i + key.len()..];
                rest[..rest.find(';').unwrap_or(rest.len())]
                    .trim()
                    .to_string()
            })
        };
        let style = get("font-style:").unwrap_or_else(|| "normal".into());
        let weight = get("font-weight:").unwrap_or_else(|| "400".into());
        let Some(src) = block.find("url(").map(|i| {
            let rest = &block[i + 4..];
            rest[..rest.find(')').unwrap_or(0)].to_string()
        }) else {
            continue;
        };
        let file = format!(
            "{}-{}{}.ttf",
            family.replace(' ', ""),
            weight.replace(' ', "_"),
            if style == "italic" { "i" } else { "" }
        );
        let dest = store.fonts_dir().join(file);
        if dest.exists() {
            count += 1;
            continue;
        }
        let bytes = crate::http_get(&src, 60)
            .call()
            .map_err(|e| e.to_string())?
            .into_body()
            .with_config()
            .limit(20 * 1024 * 1024)
            .read_to_vec()
            .map_err(|e| e.to_string())?;
        // Written aside then renamed: the file appears complete, and a font already mapped by
        // a running app (see `init`) is never truncated.
        crate::store::write_atomic(&dest, &bytes)?;
        count += 1;
    }
    if count == 0 {
        return Err(format!("no font files found for '{family}'"));
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_font_family_cannot_name_another_place() {
        let dir = std::env::temp_dir().join(format!("botgma-text-fonts-{}", std::process::id()));
        let store = crate::store::Store::open_at(dir.join("machine"), dir.join("workspace"));
        // Refused before any request: nothing reaches the network or the file system.
        for family in ["../Inter", "Inter&display=swap", "Inter/x", "", "  "] {
            assert!(super::download_google_font(&store, family).is_err_and(|e| e.contains("not a Google Fonts family")), "{family:?}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
