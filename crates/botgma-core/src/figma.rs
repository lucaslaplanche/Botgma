//! Import a Figma file (or one node of it): a local `.fig` file (`fig.rs`), a Figma JSON file, or
//! the Figma REST API (https://developers.figma.com/docs/rest-api/).
//!
//! Auto-layout, sizing modes, text styles, paints, strokes and effects are converted to
//! maquette props so the result stays editable. Vector shapes keep Figma's exact geometry
//! (`geometry=paths`). Instances stay linked to their components unless `Options::detach`.

use crate::store::{Page, Project, Store};
use crate::text;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const API: &str = "https://api.figma.com/v1";

#[derive(Default)]
pub struct Options {
    pub name: Option<String>,
    /// Download the file again instead of using the local cache.
    pub refresh: bool,
    /// Import instances as plain frames instead of linked instances.
    pub detach: bool,
    /// Import a saved GET /v1/files/:key JSON instead of calling the API.
    pub from_file: Option<std::path::PathBuf>,
    /// Only import these pages (names or ids). Empty = all pages.
    pub pages: Vec<String>,
}

pub struct Report {
    pub project: String,
    pub pages: Vec<(String, usize)>,
    pub nodes: usize,
    pub images: usize,
    pub fonts_installed: Vec<String>,
    pub warnings: Vec<String>,
    pub components: usize,
    pub linked: usize,
    pub detached: usize,
    pub variables: usize,
    pub text_styles: usize,
    pub cached: bool,
    /// ".fig file", "Figma JSON file", "Figma API".
    pub source: &'static str,
}

// --- token -----------------------------------------------------------------------------------

fn token_path(store: &Store) -> std::path::PathBuf {
    store.root.join("figma-token")
}

/// Save the Figma token (readable by the user only); returns the file written.
pub fn save_token(store: &Store, token: &str) -> Result<std::path::PathBuf, String> {
    let path = token_path(store);
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    // Created private: never readable by other users, not even for a moment.
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        opts.mode(0o600);
        // An older file may have been made with wider permissions.
        if path.exists() {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
        }
    }
    std::io::Write::write_all(&mut opts.open(&path).map_err(|e| e.to_string())?, token.trim().as_bytes())
        .map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn token(store: &Store) -> Result<String, String> {
    if let Ok(t) = std::env::var("FIGMA_TOKEN")
        && !t.trim().is_empty()
    {
        return Ok(t.trim().to_string());
    }
    std::fs::read_to_string(token_path(store))
        .map(|t| t.trim().to_string())
        .ok()
        .filter(|t| !t.is_empty())
        .ok_or_else(|| {
            "no Figma token: create a personal access token (scope file_content:read) at \
             https://www.figma.com/settings, then run `botgma figma-token` and paste it"
                .to_string()
        })
}

// --- API -------------------------------------------------------------------------------------

fn get_json(url: &str, token: &str) -> Result<Value, String> {
    // A big file's JSON can take minutes.
    let resp = crate::http_get(url, 300)
        .header("X-Figma-Token", token)
        .config()
        // A redirect would take the token to another server.
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .call()
        .map_err(|e| format!("Figma API request failed: {e}"))?;
    let status = resp.status().as_u16();
    let header = |k: &str| {
        resp.headers()
            .get(k)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
    };
    let retry = header("retry-after").and_then(|v| v.parse::<u64>().ok());
    let tier = header("x-figma-plan-tier");
    let body = resp
        .into_body()
        .with_config()
        .limit(1024 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| format!("Figma API read failed: {e}"))?;
    match status {
        200 => serde_json::from_str(&body).map_err(|e| format!("bad Figma JSON: {e}")),
        403 => Err(
            "Figma refused the token (invalid, expired, or missing the file_content:read scope)"
                .into(),
        ),
        404 => Err(
            "Figma file not found (check the URL, and that the token's account can open the file)"
                .into(),
        ),
        429 => {
            let wait = retry
                .map(|s| {
                    if s > 7200 {
                        format!("{:.1} days", s as f64 / 86400.0)
                    } else {
                        format!("{} min", s.div_ceil(60))
                    }
                })
                .unwrap_or_else(|| "a while".into());
            Err(format!(
                "Figma API rate limit reached (plan: {}). Retry in {wait}. Files on Starter plans only allow a few API calls per month (https://developers.figma.com/docs/rest-api/rate-limits/); Botgma caches each download, so re-import without refresh=true to reuse it.",
                tier.unwrap_or_else(|| "unknown".into())
            ))
        }
        s => Err(format!(
            "Figma API error {s}: {}",
            body.chars().take(300).collect::<String>()
        )),
    }
}

/// GET with a local cache: Figma's rate limits are tight, so every response is kept in
/// <data>/figma-cache and reused unless `refresh` is set.
fn fetch(
    store: &Store,
    token: &str,
    cache_name: &str,
    url: &str,
    refresh: bool,
) -> Result<(Value, bool), String> {
    let path = store.root.join("figma-cache").join(format!(
        "{}.json",
        cache_name.replace([':', '/', ',', '?', '&', '='], "_")
    ));
    if !refresh
        && let Ok(bytes) = std::fs::read(&path)
        && let Ok(v) = serde_json::from_slice(&bytes)
    {
        return Ok((v, true));
    }
    let v = get_json(url, token)?;
    // A cache that cannot be written only costs a request next time.
    let _ = serde_json::to_vec(&v).map_err(|e| e.to_string()).and_then(|bytes| crate::store::write_atomic(&path, &bytes));
    Ok((v, false))
}

/// (file key, optional node id "1:2") from a Figma URL or a bare key.
pub fn parse_url(url: &str) -> Result<(String, Option<String>), String> {
    let url = url.trim();
    let key = ["/design/", "/file/", "/proto/", "/board/"]
        .iter()
        .find_map(|m| url.split(m).nth(1))
        .map(|rest| {
            let mut parts = rest.split(['?', '#']).next().unwrap_or("").split('/');
            let key = parts.next().unwrap_or("");
            // A branch link (/design/KEY/branch/BRANCHKEY/…) names the branch's own file.
            match (parts.next(), parts.next()) {
                (Some("branch"), Some(branch)) if !branch.is_empty() => branch.to_string(),
                _ => key.to_string(),
            }
        })
        .unwrap_or_else(|| url.to_string());
    if key.is_empty() || key.contains(['/', ':', '?']) {
        return Err(format!("cannot read a Figma file key from '{url}'"));
    }
    let node = url
        .split(['?', '&'])
        .find_map(|p| p.strip_prefix("node-id="))
        .map(|n| {
            n.split('&')
                .next()
                .unwrap_or("")
                .replace("%3A", ":")
                .replace('-', ":")
        })
        .filter(|n| !n.is_empty());
    Ok((key, node))
}

// --- conversion helpers ----------------------------------------------------------------------

fn num(v: &Value, k: &str) -> Option<f64> {
    v.get(k).and_then(Value::as_f64)
}

fn r2(x: f64) -> Value {
    json!((x * 100.0).round() / 100.0)
}

/// A Figma color (`{r, g, b, a}`, from 0 to 1) at `opacity`, in CSS ([`Color::css`]).
pub(crate) fn hex(c: &Value, opacity: f64) -> String {
    let ch = |k: &str| (num(c, k).unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8;
    let a = (num(c, "a").unwrap_or(1.0) * opacity).clamp(0.0, 1.0) as f32;
    crate::model::Color { r: ch("r"), g: ch("g"), b: ch("b"), a }.css()
}

fn visible(v: &Value) -> bool {
    v.get("visible").and_then(Value::as_bool).unwrap_or(true)
}

/// Unrotated size of a node.
fn size(n: &Value) -> (f64, f64) {
    if let Some(s) = n.get("size") {
        return (num(s, "x").unwrap_or(0.0), num(s, "y").unwrap_or(0.0));
    }
    let b = n.get("absoluteBoundingBox").cloned().unwrap_or(Value::Null);
    (
        num(&b, "width").unwrap_or(0.0),
        num(&b, "height").unwrap_or(0.0),
    )
}

/// Where a node's children are expressed: frames define a coordinate space, groups and
/// boolean operations reuse their parent's (relativeTransform is relative to the nearest
/// frame-like ancestor).
#[derive(Clone)]
struct Parent {
    /// Origin of the maquette parent, in the coordinate space of the children's transforms.
    origin: (f64, f64),
    /// Absolute position of the maquette parent (fallback when relativeTransform is missing).
    abs: (f64, f64),
    layout: Option<&'static str>,
    /// Inside a main component (property references become "{prop}" placeholders).
    in_main: bool,
    /// Inside an instance (its content comes from its main component).
    in_instance: bool,
}

impl Parent {
    fn child(&self, origin: (f64, f64), abs: (f64, f64), layout: Option<&'static str>) -> Parent {
        Parent {
            origin,
            abs,
            layout,
            in_main: self.in_main,
            in_instance: self.in_instance,
        }
    }
}

#[derive(Clone, Default)]
struct CompMeta {
    name: String,
    variant: Map<String, Value>,
    /// Figma property key ("Label#1:2") -> (maquette prop name, type, default value).
    props: Vec<(String, String, String, Value)>,
}

struct Site {
    id: String,
    /// .fig instances carry their overrides instead of their expanded children.
    fig_overrides: Value,
    comp: String,
    variant: Map<String, Value>,
    props: Map<String, Value>,
    in_main: bool,
    swap_prop: Option<String>,
}

struct Conv<'a> {
    store: &'a Store,
    /// Maquette being created (images are stored in its folder).
    project: String,
    /// Set when importing a .fig file (instances, images and variables come from it).
    fig: Option<&'a crate::fig::FigDoc>,
    key: String,
    token: String,
    image_urls: Option<HashMap<String, String>>,
    images: HashMap<String, String>,
    fonts: BTreeSet<String>,
    warnings: Vec<String>,
    nodes: usize,
    /// Layers around the one being converted.
    depth: usize,
    /// Figma node id -> maquette id.
    ids: HashMap<String, String>,
    next_id: u64,
    comps: HashMap<String, CompMeta>,
    sites: Vec<Site>,
    style_meta: HashMap<String, String>,
    style_vars: BTreeMap<String, Value>,
    bound_vars: BTreeMap<String, Value>,
    text_styles: BTreeMap<String, Value>,
}

impl Conv<'_> {
    fn warn(&mut self, w: String) {
        if !self.warnings.contains(&w) && self.warnings.len() < 40 {
            self.warnings.push(w);
        }
    }

    fn image(&mut self, image_ref: &str) -> Option<String> {
        if let Some(a) = self.images.get(image_ref) {
            return Some(a.clone());
        }
        if let Some(doc) = self.fig {
            let bytes = doc.images.get(image_ref)?;
            return match self.store.import_bytes(&self.project, bytes) {
                Ok(asset) => {
                    self.images.insert(image_ref.to_string(), asset.clone());
                    Some(asset)
                }
                Err(e) => {
                    self.warn(format!("image {image_ref}: {e}"));
                    None
                }
            };
        }
        if self.image_urls.is_none() && (self.key == "local" || self.token.is_empty()) {
            // A JSON file opened without its Figma link (or without a token): no API to ask.
            self.warn("image fills need the file's Figma link and a token: import the link to get them".into());
            self.image_urls = Some(HashMap::new());
        }
        if self.image_urls.is_none() {
            // Never cached: the image URLs are signed links that expire.
            let url = format!("{API}/files/{}/images", self.key);
            let map = match get_json(&url, &self.token) {
                Ok(v) => v
                    .get("meta")
                    .and_then(|m| m.get("images"))
                    .or(v.get("images"))
                    .and_then(Value::as_object)
                    .map(|o| {
                        o.iter()
                            .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                            .collect()
                    })
                    .unwrap_or_default(),
                Err(e) => {
                    self.warn(format!("image list unavailable: {e}"));
                    HashMap::new()
                }
            };
            self.image_urls = Some(map);
        }
        let url = self.image_urls.as_ref()?.get(image_ref)?.clone();
        match self.store.import_asset(&self.project, &url) {
            Ok(asset) => {
                self.images.insert(image_ref.to_string(), asset.clone());
                Some(asset)
            }
            Err(e) => {
                self.warn(format!("image {image_ref}: {e}"));
                None
            }
        }
    }

    fn paint(&mut self, p: &Value, w: f64, h: f64) -> Option<Value> {
        if !visible(p) {
            return None;
        }
        let opacity = num(p, "opacity").unwrap_or(1.0);
        let ty = p.get("type").and_then(Value::as_str).unwrap_or("");
        let stops = |p: &Value, map: &dyn Fn(f64) -> f64| -> Vec<Value> {
            p.get("gradientStops")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .map(|s| {
                            let c = hex(s.get("color").unwrap_or(&Value::Null), opacity);
                            json!([
                                c,
                                r2(map(num(s, "position").unwrap_or(0.0)).clamp(0.0, 1.0))
                            ])
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let handles: Vec<(f64, f64)> = p
            .get("gradientHandlePositions")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|v| (num(v, "x").unwrap_or(0.0), num(v, "y").unwrap_or(0.0)))
                    .collect()
            })
            .unwrap_or_default();
        match ty {
            "SOLID" => Some(Value::String(hex(p.get("color")?, opacity))),
            "GRADIENT_LINEAR" if handles.len() >= 2 => {
                let (p0, p1) = (handles[0], handles[1]);
                let (vx, vy) = ((p1.0 - p0.0) * w, (p1.1 - p0.1) * h);
                let a = vx.atan2(-vy);
                let (dx, dy) = (a.sin(), -a.cos());
                let len = ((w * a.sin()).abs() + (h * a.cos()).abs()).max(0.0001);
                let t = |p: (f64, f64)| {
                    ((p.0 * w - w / 2.0) * dx + (p.1 * h - h / 2.0) * dy) / len + 0.5
                };
                let (t0, t1) = (t(p0), t(p1));
                let map = move |pos: f64| t0 + pos * (t1 - t0);
                Some(
                    json!({"type": "linear", "angle": r2(a.to_degrees()), "stops": stops(p, &map)}),
                )
            }
            "GRADIENT_RADIAL" | "GRADIENT_DIAMOND" | "GRADIENT_ANGULAR" if !handles.is_empty() => {
                if ty != "GRADIENT_RADIAL" {
                    self.warn(format!("{ty} gradients are approximated as radial"));
                }
                let (c, e) = (handles[0], handles.get(1).copied().unwrap_or((1.0, 0.5)));
                let r = ((e.0 - c.0).powi(2) + (e.1 - c.1).powi(2)).sqrt();
                Some(
                    json!({"type": "radial", "cx": r2(c.0), "cy": r2(c.1), "r": r2(r.max(0.01)), "stops": stops(p, &|x| x)}),
                )
            }
            "IMAGE" => {
                let image_ref = p.get("imageRef").and_then(Value::as_str)?;
                let src = self.image(image_ref)?;
                let fit = match p.get("scaleMode").and_then(Value::as_str) {
                    Some("FIT") => "contain",
                    Some("TILE") => "tile",
                    Some("STRETCH") => "fill",
                    _ => "cover",
                };
                Some(json!({"type": "image", "src": src, "fit": fit, "opacity": r2(opacity)}))
            }
            other => {
                self.warn(format!("unsupported paint {other} skipped"));
                None
            }
        }
    }

    fn paints(&mut self, n: &Value, key: &str, w: f64, h: f64) -> Vec<Value> {
        n.get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|p| self.paint(p, w, h))
            .collect()
    }

    fn convert(&mut self, n: &Value, parent: &Parent) -> Option<Value> {
        let ty = n.get("type").and_then(Value::as_str).unwrap_or("");
        if matches!(
            ty,
            "SLICE" | "CONNECTOR" | "WIDGET" | "EMBED" | "LINK_UNFURL" | "STAMP" | "WASHI_TAPE"
        ) {
            return None;
        }
        self.nodes += 1;
        let (w, h) = size(n);
        let mut o = Map::new();
        let fid = n
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let our_id = match self.ids.get(&fid) {
            Some(id) => id.clone(),
            None => {
                self.next_id += 1;
                format!("n{}", self.next_id)
            }
        };
        o.insert("id".into(), our_id.into());
        if let Some(name) = n.get("name").and_then(Value::as_str) {
            o.insert("name".into(), name.into());
        }

        // Position, rotation, flips.
        let rt = n.get("relativeTransform").and_then(Value::as_array);
        let (tl, rot, flip) = match rt {
            Some(m) if m.len() == 2 => {
                let row = |i: usize, j: usize| m[i].get(j).and_then(Value::as_f64).unwrap_or(0.0);
                let (a, c, e, b, d, f) = (
                    row(0, 0),
                    row(0, 1),
                    row(0, 2),
                    row(1, 0),
                    row(1, 1),
                    row(1, 2),
                );
                let center = (e + a * w / 2.0 + c * h / 2.0, f + b * w / 2.0 + d * h / 2.0);
                let flip = a * d - b * c < 0.0;
                let rot = if flip { (-b).atan2(-a) } else { b.atan2(a) }.to_degrees();
                (
                    (
                        center.0 - w / 2.0 - parent.origin.0,
                        center.1 - h / 2.0 - parent.origin.1,
                    ),
                    rot,
                    flip,
                )
            }
            _ => {
                let bb = n.get("absoluteBoundingBox").cloned().unwrap_or(Value::Null);
                let (bx, by) = (num(&bb, "x").unwrap_or(0.0), num(&bb, "y").unwrap_or(0.0));
                ((bx - parent.abs.0, by - parent.abs.1), 0.0, false)
            }
        };
        let abs = {
            let bb = n.get("absoluteBoundingBox").cloned().unwrap_or(Value::Null);
            (num(&bb, "x").unwrap_or(0.0), num(&bb, "y").unwrap_or(0.0))
        };
        let absolute = n.get("layoutPositioning").and_then(Value::as_str) == Some("ABSOLUTE");
        if parent.layout.is_none() || absolute {
            o.insert("x".into(), r2(tl.0));
            o.insert("y".into(), r2(tl.1));
        }
        if absolute && parent.layout.is_some() {
            o.insert("absolute".into(), true.into());
        }
        // Prototype link (Figma's `transitionNodeID`): the target, imported in the same pass,
        // becomes a `link` the code export follows.
        if let Some(target) = n.get("transitionNodeID").and_then(Value::as_str).and_then(|t| self.ids.get(t)) {
            o.insert("link".into(), target.clone().into());
        }
        if rot.abs() > 0.01 && (rot.abs() - 360.0).abs() > 0.01 {
            o.insert("rotation".into(), r2(rot));
        }
        if flip {
            o.insert("flipX".into(), true.into());
        }

        // Common style.
        if !visible(n) {
            o.insert("visible".into(), false.into());
        }
        if let Some(op) = num(n, "opacity").filter(|o| *o < 0.999) {
            o.insert("opacity".into(), r2(op));
        }
        if let Some(b) = n.get("blendMode").and_then(Value::as_str) {
            let b = b.to_ascii_lowercase().replace('_', "-");
            if !["pass-through", "normal", "linear-burn", "linear-dodge"].contains(&b.as_str()) {
                o.insert("blend".into(), b.into());
            }
        }
        if n.get("isMask").and_then(Value::as_bool) == Some(true) {
            o.insert("mask".into(), true.into());
        }
        self.effects(n, &mut o);

        let is_vector = matches!(
            ty,
            "VECTOR" | "BOOLEAN_OPERATION" | "STAR" | "REGULAR_POLYGON"
        ) || (ty == "ELLIPSE" && has_arc(n));
        let value = if is_vector {
            self.vector(n, o, w, h)?
        } else {
            match ty {
                "TEXT" => self.text(n, o, w, h, parent),
                "RECTANGLE" | "ELLIPSE" => {
                    o.insert(
                        "type".into(),
                        if ty == "ELLIPSE" { "ellipse" } else { "rect" }.into(),
                    );
                    self.sizing(n, &mut o, w, h, parent, false);
                    self.box_style(n, &mut o, w, h);
                    Value::Object(o)
                }
                "LINE" => {
                    o.insert("type".into(), "line".into());
                    o.insert("w".into(), r2(w.max(0.01)));
                    if let Some(s) = self.stroke(n, w, h) {
                        o.insert("stroke".into(), s);
                    }
                    let cap = n.get("strokeCap").and_then(Value::as_str).unwrap_or("");
                    if cap.starts_with("ARROW") || cap.starts_with("TRIANGLE") {
                        o.insert("arrow".into(), "end".into());
                    }
                    Value::Object(o)
                }
                "GROUP" => {
                    o.insert("type".into(), "group".into());
                    let here =
                        parent.child((parent.origin.0 + tl.0, parent.origin.1 + tl.1), abs, None);
                    o.insert("children".into(), Value::Array(self.children(n, &here)));
                    Value::Object(o)
                }
                _ => self.frame(n, o, w, h, abs, parent, ty),
            }
        };
        let mut value = value;
        if parent.in_main && !parent.in_instance {
            self.placeholders(n, &mut value);
        }
        self.apply_tokens(n, &mut value);
        Some(value)
    }

    /// Inside a main component, layers bound to component properties get "{prop}" values.
    fn placeholders(&mut self, n: &Value, v: &mut Value) {
        let Some(refs) = n
            .get("componentPropertyReferences")
            .and_then(Value::as_object)
        else {
            return;
        };
        let Some(o) = v.as_object_mut() else { return };
        for (field, r) in refs {
            let Some(r) = r.as_str() else { continue };
            let name = prop_name(r);
            match field.as_str() {
                "characters" => {
                    o.remove("spans");
                    o.insert("text".into(), format!("{{{name}}}").into());
                }
                "visible" => {
                    o.insert("visible".into(), format!("{{{name}}}").into());
                }
                // Instance swap: handled when the nested instance is linked.
                _ => {}
            }
        }
    }

    /// Link fills, strokes, effects, text styles and bound variables to maquette variables
    /// and text styles. A token is only used where its value matches (modes are not known).
    fn apply_tokens(&mut self, n: &Value, v: &mut Value) {
        let Some(o) = v.as_object_mut() else { return };
        let styles = n
            .get("styles")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let is_text = o.get("type").and_then(Value::as_str) == Some("text");
        let style = |k: &str| {
            styles
                .get(k)
                .or(styles.get(&format!("{k}s")))
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        let color_key = if is_text { "color" } else { "fill" };

        // Fill: named style first, else a bound variable on the first visible fill.
        if let Some(val) = o.get(color_key).filter(|v| v.is_string()).cloned() {
            let bound = first_bound_color(n, "fills");
            let name = match (style("fill"), bound) {
                (Some(sid), _) => self.style_var(&sid, "color", &val),
                (None, Some(vid)) => self.bound_var(&vid, "color", &val),
                _ => None,
            };
            if let Some(name) = name {
                o.insert(color_key.into(), format!("${name}").into());
            }
        }
        if let Some(Value::Object(st)) = o.get_mut("stroke")
            && let Some(val) = st.get("color").filter(|v| v.is_string()).cloned()
        {
            let name = match (style("stroke"), first_bound_color(n, "strokes")) {
                (Some(sid), _) => self.style_var(&sid, "color", &val),
                (None, Some(vid)) => self.bound_var(&vid, "color", &val),
                _ => None,
            };
            if let Some(name) = name {
                st.insert("color".into(), format!("${name}").into());
            }
        }
        if let (Some(sid), Some(Value::Array(shadows))) = (style("effect"), o.get("shadow")) {
            let css = shadows
                .iter()
                .map(shadow_css)
                .collect::<Vec<_>>()
                .join(", ");
            if let Some(name) = self.style_var(&sid, "shadow", &Value::String(css)) {
                o.insert("shadow".into(), format!("${name}").into());
            }
        }
        // Numbers bound to variables (spacing, radius).
        if let Some(bv) = n.get("boundVariables").and_then(Value::as_object) {
            let id_of = |k: &str| {
                bv.get(k)
                    .and_then(|b| b.get("id"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
            };
            if let (Some(vid), Some(val)) = (id_of("itemSpacing"), o.get("gap").cloned())
                && let Some(name) = self.bound_var(&vid, "space", &val)
            {
                o.insert("gap".into(), format!("${name}").into());
            }
            if let (Some(vid), Some(val)) = (
                id_of("cornerRadius").or(id_of("topLeftRadius")),
                o.get("radius").cloned(),
            ) && val.is_number()
                && let Some(name) = self.bound_var(&vid, "radius", &val)
            {
                o.insert("radius".into(), format!("${name}").into());
            }
        }
        if is_text && let Some(sid) = style("text") {
            self.text_style_ref(&sid, o);
        }
    }

    fn style_var(&mut self, sid: &str, cat: &str, val: &Value) -> Option<String> {
        let name = self.style_meta.get(sid)?.clone();
        let var = format!("{cat}.{}", token_name(&name));
        match self.style_vars.get(&var) {
            Some(existing) if existing != val => None,
            Some(_) => Some(var),
            None => {
                self.style_vars.insert(var.clone(), val.clone());
                Some(var)
            }
        }
    }

    fn bound_var(&mut self, vid: &str, cat: &str, val: &Value) -> Option<String> {
        if let Some(name) = self.fig.and_then(|d| d.var_names.get(vid)) {
            return Some(name.clone());
        }
        let id: String = vid
            .trim_start_matches("VariableID:")
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let var = format!("{cat}.var-{}", id.trim_matches('-'));
        match self.bound_vars.get(&var) {
            Some(existing) if existing != val => None,
            Some(_) => Some(var),
            None => {
                self.bound_vars.insert(var.clone(), val.clone());
                Some(var)
            }
        }
    }

    /// Move a text node's typography into a named text style.
    fn text_style_ref(&mut self, sid: &str, o: &mut Map<String, Value>) {
        let Some(name) = self.style_meta.get(sid).cloned() else {
            return;
        };
        const KEYS: &[&str] = &[
            "font",
            "size",
            "weight",
            "italic",
            "letterSpacing",
            "lineHeight",
            "transform",
            "decoration",
        ];
        let props: Map<String, Value> = KEYS
            .iter()
            .filter_map(|k| o.get(*k).map(|v| (k.to_string(), v.clone())))
            .collect();
        let style = self
            .text_styles
            .entry(name.clone())
            .or_insert_with(|| Value::Object(props.clone()));
        let Some(st) = style.as_object() else { return };
        // Keep only what differs from the style on the node.
        for k in KEYS {
            match (st.get(*k), o.get(*k)) {
                (Some(a), Some(b)) if a == b => {
                    o.remove(*k);
                }
                (Some(_), None) if *k == "weight" => {
                    o.insert("weight".into(), 400.into());
                }
                _ => {}
            }
        }
        o.insert("textStyle".into(), name.into());
    }

    fn children(&mut self, n: &Value, here: &Parent) -> Vec<Value> {
        let kids = n.get("children").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        if self.depth == MAX_DEPTH && !kids.is_empty() {
            let name = n.get("name").and_then(Value::as_str).unwrap_or("a layer");
            self.warn(format!("'{name}' is {MAX_DEPTH} layers deep: what it holds is left out"));
            return vec![];
        }
        self.depth += 1;
        let out = kids.iter().filter_map(|c| self.convert(c, here)).collect();
        self.depth -= 1;
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn frame(
        &mut self,
        n: &Value,
        mut o: Map<String, Value>,
        w: f64,
        h: f64,
        abs: (f64, f64),
        parent: &Parent,
        ty: &str,
    ) -> Value {
        o.insert(
            "type".into(),
            if ty == "SECTION" { "section" } else { "frame" }.into(),
        );
        let fid = n
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        match ty {
            "COMPONENT" => {
                let meta = self.comps.get(&fid).cloned().unwrap_or_else(|| CompMeta {
                    name: n
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("Component")
                        .to_string(),
                    ..Default::default()
                });
                o.insert("component".into(), meta.name.clone().into());
                if !meta.variant.is_empty() {
                    o.insert("variant".into(), Value::Object(meta.variant.clone()));
                }
                if !meta.props.is_empty() {
                    let defaults: Map<String, Value> = meta
                        .props
                        .iter()
                        .map(|(_, name, _, d)| (name.clone(), d.clone()))
                        .collect();
                    o.insert("props".into(), Value::Object(defaults));
                }
            }
            "INSTANCE" => {
                let comp = n
                    .get("componentId")
                    .and_then(Value::as_str)
                    .and_then(|id| self.comps.get(id))
                    .map(|c| c.name.clone());
                if let Some(c) = comp {
                    o.insert("note".into(), format!("Figma instance of {c}").into());
                }
            }
            "FRAME" | "COMPONENT_SET" | "INSTANCE_SET" | "SECTION" => {}
            other => self.warn(format!("{other} layers imported as frames")),
        }
        let layout = match n.get("layoutMode").and_then(Value::as_str) {
            Some("HORIZONTAL") => Some("row"),
            Some("VERTICAL") => Some("column"),
            Some("GRID") => Some("grid"),
            _ => None,
        };
        self.sizing(n, &mut o, w, h, parent, layout.is_some());
        self.box_style(n, &mut o, w, h);
        if n.get("clipsContent").and_then(Value::as_bool) != Some(true) {
            o.insert("clip".into(), false.into());
        }
        if let Some(l) = layout {
            o.insert("layout".into(), l.into());
            let gap = num(n, "itemSpacing").unwrap_or(0.0);
            if gap != 0.0 {
                o.insert("gap".into(), r2(gap));
            }
            if l == "grid" {
                if let Some(c) = num(n, "gridColumnCount") {
                    o.insert("columns".into(), json!(c as i64));
                }
                if let Some(g) = num(n, "gridRowGap") {
                    o.insert("rowGap".into(), r2(g));
                }
                if let Some(g) = num(n, "gridColumnGap") {
                    o.insert("colGap".into(), r2(g));
                }
            }
            let mut pad = ["paddingTop", "paddingRight", "paddingBottom", "paddingLeft"]
                .map(|k| num(n, k).unwrap_or(0.0));
            // "Strokes included in layout": the border takes room like padding does.
            let has_stroke = n
                .get("strokes")
                .and_then(Value::as_array)
                .map(|a| a.iter().any(visible))
                .unwrap_or(false);
            if has_stroke && n.get("strokesIncludedInLayout").and_then(Value::as_bool) == Some(true)
            {
                let sw = num(n, "strokeWeight").unwrap_or(1.0);
                let side = |k: &str| {
                    n.get("individualStrokeWeights")
                        .and_then(|w| num(w, k))
                        .unwrap_or(sw)
                };
                for (i, k) in ["top", "right", "bottom", "left"].iter().enumerate() {
                    pad[i] += side(k);
                }
            }
            if pad.iter().any(|p| *p != 0.0) {
                o.insert(
                    "padding".into(),
                    json!(pad.map(|p| (p * 100.0).round() / 100.0)),
                );
            }
            let justify = match n.get("primaryAxisAlignItems").and_then(Value::as_str) {
                Some("CENTER") => Some("center"),
                Some("MAX") => Some("end"),
                Some("SPACE_BETWEEN") => Some("between"),
                _ => None,
            };
            if let Some(j) = justify {
                o.insert("justify".into(), j.into());
            }
            let align = match n.get("counterAxisAlignItems").and_then(Value::as_str) {
                Some("CENTER") => Some("center"),
                Some("MAX") => Some("end"),
                _ => None,
            };
            if let Some(a) = align {
                o.insert("align".into(), a.into());
            }
            if n.get("layoutWrap").and_then(Value::as_str) == Some("WRAP") {
                o.insert("wrap".into(), true.into());
                if let Some(g) = num(n, "counterAxisSpacing") {
                    o.insert(if l == "row" { "rowGap" } else { "colGap" }.into(), r2(g));
                }
            }
        }
        // Children of frames are expressed in the frame's own space.
        let mut here = parent.child((0.0, 0.0), abs, layout);
        if ty == "COMPONENT" {
            here.in_main = true;
        }
        if ty == "INSTANCE" {
            here.in_instance = true;
        }
        let mut kids = self.children(n, &here);
        if n.get("itemReverseZIndex").and_then(Value::as_bool) == Some(true) {
            kids.reverse();
        }
        if !kids.is_empty() {
            o.insert("children".into(), Value::Array(kids));
        }
        if ty == "INSTANCE" {
            self.record_site(n, &o, parent);
        }
        Value::Object(o)
    }

    /// Remember an instance so it can be linked to its main component once every page is
    /// converted (its main may come later in the file).
    fn record_site(&mut self, n: &Value, o: &Map<String, Value>, parent: &Parent) {
        let Some(comp) = n.get("componentId").and_then(Value::as_str) else {
            return;
        };
        let mut variant = Map::new();
        let mut props = Map::new();
        if let Some(cp) = n.get("componentProperties").and_then(Value::as_object) {
            for (k, p) in cp {
                let value = p.get("value").cloned().unwrap_or(Value::Null);
                match p.get("type").and_then(Value::as_str) {
                    Some("VARIANT") => {
                        variant.insert(prop_name(k), value);
                    }
                    Some("INSTANCE_SWAP") => {
                        let name = value
                            .as_str()
                            .and_then(|id| self.comps.get(id))
                            .map(|c| c.name.clone());
                        if let Some(name) = name {
                            props.insert(prop_name(k), name.into());
                        }
                    }
                    Some("TEXT") | Some("BOOLEAN") => {
                        props.insert(prop_name(k), value);
                    }
                    _ => {}
                }
            }
        }
        let swap_prop = (parent.in_main && !parent.in_instance)
            .then(|| {
                n.get("componentPropertyReferences")
                    .and_then(|r| r.get("mainComponent"))
                    .and_then(Value::as_str)
                    .map(prop_name)
            })
            .flatten();
        self.sites.push(Site {
            id: o
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            comp: comp.to_string(),
            fig_overrides: n.get("figOverrides").cloned().unwrap_or(Value::Null),
            variant,
            props,
            in_main: parent.in_main && !parent.in_instance,
            swap_prop,
        });
    }

    /// w/h from Figma sizing modes. `auto_layout`: the node itself is an auto-layout frame.
    fn sizing(
        &mut self,
        n: &Value,
        o: &mut Map<String, Value>,
        w: f64,
        h: f64,
        parent: &Parent,
        auto_layout: bool,
    ) {
        let in_layout = parent.layout.is_some()
            && n.get("layoutPositioning").and_then(Value::as_str) != Some("ABSOLUTE");
        let mode = |k: &str| n.get(k).and_then(Value::as_str).map(str::to_string);
        let (mut hs, mut vs) = (mode("layoutSizingHorizontal"), mode("layoutSizingVertical"));
        // Older files: derive the modes from the axis settings.
        if hs.is_none() && vs.is_none() {
            let row = n.get("layoutMode").and_then(Value::as_str) == Some("HORIZONTAL");
            let auto = |k: &str| {
                auto_layout && n.get(k).and_then(Value::as_str).unwrap_or("AUTO") == "AUTO"
            };
            let (main_hug, cross_hug) =
                (auto("primaryAxisSizingMode"), auto("counterAxisSizingMode"));
            let (h_hug, v_hug) = if row {
                (main_hug, cross_hug)
            } else {
                (cross_hug, main_hug)
            };
            let grow = in_layout && num(n, "layoutGrow").unwrap_or(0.0) > 0.0;
            let stretch =
                in_layout && n.get("layoutAlign").and_then(Value::as_str) == Some("STRETCH");
            let parent_row = parent.layout == Some("row");
            let fill_h = if parent_row { grow } else { stretch };
            let fill_v = if parent_row { stretch } else { grow };
            hs = Some(
                if fill_h {
                    "FILL"
                } else if h_hug {
                    "HUG"
                } else {
                    "FIXED"
                }
                .into(),
            );
            vs = Some(
                if fill_v {
                    "FILL"
                } else if v_hug {
                    "HUG"
                } else {
                    "FIXED"
                }
                .into(),
            );
        }
        let dim = |m: Option<&String>, v: f64| -> Option<Value> {
            match m.map(String::as_str) {
                Some("FILL") if in_layout => Some("fill".into()),
                Some("HUG") => None,
                _ => Some(r2(v)),
            }
        };
        if let Some(v) = dim(hs.as_ref(), w) {
            o.insert("w".into(), v);
        }
        if let Some(v) = dim(vs.as_ref(), h) {
            o.insert("h".into(), v);
        }
        for (k, mk) in [
            ("minWidth", "minW"),
            ("maxWidth", "maxW"),
            ("minHeight", "minH"),
            ("maxHeight", "maxH"),
        ] {
            if let Some(v) = num(n, k) {
                o.insert(mk.into(), r2(v));
            }
        }
    }

    fn box_style(&mut self, n: &Value, o: &mut Map<String, Value>, w: f64, h: f64) {
        let fills = self.paints(n, "fills", w, h);
        match fills.len() {
            0 => {}
            1 => {
                o.insert("fill".into(), fills[0].clone());
            }
            _ => {
                o.insert("fill".into(), Value::Array(fills));
            }
        }
        if let Some(s) = self.stroke(n, w, h) {
            o.insert("stroke".into(), s);
        }
        if let Some(Value::Array(r)) = n.get("rectangleCornerRadii") {
            let r: Vec<f64> = r.iter().filter_map(Value::as_f64).collect();
            if r.iter().any(|x| *x > 0.0) {
                o.insert("radius".into(), json!(r));
            }
        } else if let Some(r) = num(n, "cornerRadius").filter(|r| *r > 0.0) {
            o.insert("radius".into(), r2(r));
        }
    }

    fn stroke(&mut self, n: &Value, w: f64, h: f64) -> Option<Value> {
        let paints = self.paints(n, "strokes", w, h);
        let paint = paints.last()?.clone();
        let mut width = num(n, "strokeWeight").unwrap_or(1.0);
        let mut s = Map::new();
        if let Some(iw) = n.get("individualStrokeWeights") {
            let sides: Vec<(&str, f64)> = ["top", "right", "bottom", "left"]
                .iter()
                .map(|k| (*k, num(iw, k).unwrap_or(0.0)))
                .collect();
            width = sides.iter().map(|x| x.1).fold(0.0, f64::max);
            let on: Vec<&str> = sides.iter().filter(|x| x.1 > 0.0).map(|x| x.0).collect();
            if on.len() < 4 {
                s.insert("sides".into(), json!(on));
            }
        }
        if width <= 0.0 {
            return None;
        }
        s.insert("width".into(), r2(width));
        s.insert("color".into(), paint);
        if let Some(a) = n.get("strokeAlign").and_then(Value::as_str) {
            s.insert("align".into(), a.to_ascii_lowercase().into());
        }
        if let Some(Value::Array(d)) = n.get("strokeDashes")
            && !d.is_empty()
        {
            s.insert("dash".into(), Value::Array(d.clone()));
        }
        match n.get("strokeCap").and_then(Value::as_str) {
            Some("ROUND") => {
                s.insert("cap".into(), "round".into());
            }
            Some("SQUARE") => {
                s.insert("cap".into(), "square".into());
            }
            _ => {}
        }
        if let Some(j) = n
            .get("strokeJoin")
            .and_then(Value::as_str)
            .filter(|j| *j != "MITER")
        {
            s.insert("join".into(), j.to_ascii_lowercase().into());
        }
        Some(Value::Object(s))
    }

    fn effects(&mut self, n: &Value, o: &mut Map<String, Value>) {
        let mut shadows = vec![];
        for e in n.get("effects").and_then(Value::as_array).into_iter().flatten() {
            if !visible(e) {
                continue;
            }
            let radius = num(e, "radius").unwrap_or(0.0);
            match e.get("type").and_then(Value::as_str) {
                Some(t @ ("DROP_SHADOW" | "INNER_SHADOW")) => {
                    let off = e.get("offset").cloned().unwrap_or(Value::Null);
                    shadows.push(json!({
                        "x": r2(num(&off, "x").unwrap_or(0.0)),
                        "y": r2(num(&off, "y").unwrap_or(0.0)),
                        "blur": r2(radius),
                        "spread": r2(num(e, "spread").unwrap_or(0.0)),
                        "color": hex(e.get("color").unwrap_or(&Value::Null), 1.0),
                        "inset": t == "INNER_SHADOW",
                    }));
                }
                Some("LAYER_BLUR") => {
                    o.insert("blur".into(), r2(radius));
                }
                Some("BACKGROUND_BLUR") => {
                    o.insert("backdropBlur".into(), r2(radius));
                }
                _ => {}
            }
        }
        if !shadows.is_empty() {
            o.insert("shadow".into(), Value::Array(shadows));
        }
    }

    fn vector(&mut self, n: &Value, mut o: Map<String, Value>, w: f64, h: f64) -> Option<Value> {
        let (vw, vh) = (w.max(0.01), h.max(0.01));
        let geometry = |k: &str| -> (String, bool) {
            let paths = n
                .get(k)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let d = paths
                .iter()
                .filter_map(|p| p.get("path").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join(" ");
            let evenodd = paths
                .iter()
                .any(|p| p.get("windingRule").and_then(Value::as_str) == Some("EVENODD"));
            (d, evenodd)
        };
        let fills = self.paints(n, "fills", w, h);
        let strokes = self.paints(n, "strokes", w, h);
        let (fill_d, fill_eo) = geometry("fillGeometry");
        let (stroke_d, _) = geometry("strokeGeometry");
        let path = |d: &str, evenodd: bool, paints: &[Value]| -> Map<String, Value> {
            let mut p = Map::new();
            p.insert("type".into(), "path".into());
            p.insert("d".into(), d.into());
            p.insert("w".into(), r2(vw));
            p.insert("h".into(), r2(vh));
            p.insert(
                "viewBox".into(),
                json!([
                    0,
                    0,
                    (vw * 100.0).round() / 100.0,
                    (vh * 100.0).round() / 100.0
                ]),
            );
            if evenodd {
                p.insert("fillRule".into(), "evenodd".into());
            }
            match paints.len() {
                0 => {}
                1 => {
                    p.insert("fill".into(), paints[0].clone());
                }
                _ => {
                    p.insert("fill".into(), Value::Array(paints.to_vec()));
                }
            }
            p
        };
        let has_fill = !fills.is_empty() && !fill_d.is_empty();
        let has_stroke = !strokes.is_empty()
            && !stroke_d.is_empty()
            && num(n, "strokeWeight").unwrap_or(1.0) > 0.0;
        match (has_fill, has_stroke) {
            (false, false) => {
                if fill_d.is_empty() && stroke_d.is_empty() {
                    return None;
                }
                let mut p = path(
                    if fill_d.is_empty() {
                        &stroke_d
                    } else {
                        &fill_d
                    },
                    fill_eo,
                    &[],
                );
                p.extend(o);
                Some(Value::Object(p))
            }
            (true, false) | (false, true) => {
                let mut p = if has_fill {
                    path(&fill_d, fill_eo, &fills)
                } else {
                    path(&stroke_d, false, &strokes)
                };
                p.extend(o);
                Some(Value::Object(p))
            }
            (true, true) => {
                // Stroke geometry is already the outlined stroke: draw it as a filled path on top.
                o.insert("type".into(), "group".into());
                let mut f = path(&fill_d, fill_eo, &fills);
                f.insert("x".into(), 0.into());
                f.insert("y".into(), 0.into());
                let mut s = path(&stroke_d, false, &strokes);
                s.insert("x".into(), 0.into());
                s.insert("y".into(), 0.into());
                o.insert(
                    "children".into(),
                    json!([Value::Object(f), Value::Object(s)]),
                );
                Some(Value::Object(o))
            }
        }
    }

    fn text_style(&mut self, s: &Value, o: &mut Map<String, Value>, w: f64, h: f64, is_base: bool) {
        if let Some(f) = s.get("fontFamily").and_then(Value::as_str) {
            self.fonts.insert(f.to_string());
            o.insert("font".into(), f.into());
        }
        if let Some(v) = num(s, "fontSize") {
            o.insert("size".into(), r2(v));
        }
        if let Some(v) = num(s, "fontWeight")
            && (v != 400.0 || !is_base)
        {
            o.insert("weight".into(), json!(v as i64));
        }
        if s.get("italic").and_then(Value::as_bool) == Some(true) {
            o.insert("italic".into(), true.into());
        }
        if let Some(v) = num(s, "letterSpacing").filter(|v| v.abs() > 0.001) {
            o.insert("letterSpacing".into(), r2(v));
        }
        match s.get("textDecoration").and_then(Value::as_str) {
            Some("UNDERLINE") => {
                o.insert("decoration".into(), "underline".into());
            }
            Some("STRIKETHROUGH") => {
                o.insert("decoration".into(), "line-through".into());
            }
            _ => {}
        }
        match s.get("textCase").and_then(Value::as_str) {
            Some("UPPER") => {
                o.insert("transform".into(), "uppercase".into());
            }
            Some("LOWER") => {
                o.insert("transform".into(), "lowercase".into());
            }
            Some("TITLE") => {
                o.insert("transform".into(), "capitalize".into());
            }
            _ => {}
        }
        if is_base {
            // lineHeightPx is Figma's computed line height, also for "auto" (INTRINSIC_%),
            // so using it keeps text blocks exactly as tall as in Figma.
            let pct = num(s, "lineHeightPercentFontSize")
                .filter(|_| s.get("lineHeightUnit").and_then(Value::as_str) == Some("FONT_SIZE_%"));
            if let Some(v) = pct {
                o.insert("lineHeight".into(), r2(v / 100.0));
            } else if let Some(v) = num(s, "lineHeightPx") {
                o.insert(
                    "lineHeight".into(),
                    format!("{}px", (v * 100.0).round() / 100.0).into(),
                );
            }
            match s.get("textAlignHorizontal").and_then(Value::as_str) {
                Some("CENTER") => {
                    o.insert("align".into(), "center".into());
                }
                Some("RIGHT") => {
                    o.insert("align".into(), "right".into());
                }
                _ => {}
            }
            match s.get("textAlignVertical").and_then(Value::as_str) {
                Some("CENTER") => {
                    o.insert("valign".into(), "center".into());
                }
                Some("BOTTOM") => {
                    o.insert("valign".into(), "bottom".into());
                }
                _ => {}
            }
        }
        if let Some(Value::Array(fills)) = s.get("fills") {
            let paints: Vec<Value> = fills
                .clone()
                .iter()
                .filter_map(|p| self.paint(p, w, h))
                .collect();
            if let Some(p) = paints.last() {
                o.insert(
                    if p.is_string() { "color" } else { "fill" }.into(),
                    p.clone(),
                );
            }
        }
    }

    fn text(
        &mut self,
        n: &Value,
        mut o: Map<String, Value>,
        w: f64,
        h: f64,
        parent: &Parent,
    ) -> Value {
        o.insert("type".into(), "text".into());
        let chars = n
            .get("characters")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let style = n.get("style").cloned().unwrap_or(Value::Null);
        let mut base = Map::new();
        // The node's own fills carry the text color.
        let mut style_with_fills = style.clone();
        if let (Some(obj), Some(f)) = (style_with_fills.as_object_mut(), n.get("fills")) {
            obj.insert("fills".into(), f.clone());
        }
        self.text_style(&style_with_fills, &mut base, w, h, true);
        o.extend(base);
        if let Some(m) = num(n, "maxLines").filter(|m| *m > 0.0) {
            o.insert("maxLines".into(), json!(m as i64));
        }
        if let Some(st) = self.stroke(n, w, h) {
            o.insert("stroke".into(), st);
        }

        // Sizing: textAutoResize when the layout sizing modes are absent.
        let mut sized = o.clone();
        if n.get("layoutSizingHorizontal").is_none() {
            match n.get("textAutoResize").and_then(Value::as_str) {
                Some("WIDTH_AND_HEIGHT") => {}
                Some("HEIGHT") => {
                    sized.insert("w".into(), r2(w));
                }
                _ => {
                    sized.insert("w".into(), r2(w));
                    sized.insert("h".into(), r2(h));
                }
            }
            // .fig files only say "fill" through layoutGrow / layoutAlign.
            if parent.layout.is_some()
                && n.get("layoutPositioning").and_then(Value::as_str) != Some("ABSOLUTE")
            {
                let grow = num(n, "layoutGrow").unwrap_or(0.0) > 0.0;
                let stretch = n.get("layoutAlign").and_then(Value::as_str) == Some("STRETCH");
                let (fill_w, fill_h) = if parent.layout == Some("row") {
                    (grow, stretch)
                } else {
                    (stretch, grow)
                };
                if fill_w {
                    sized.insert("w".into(), "fill".into());
                }
                if fill_h {
                    sized.insert("h".into(), "fill".into());
                }
            }
        } else {
            self.sizing(n, &mut sized, w, h, parent, false);
            // Fixed-width text that grows in height.
            if n.get("textAutoResize").and_then(Value::as_str) == Some("HEIGHT")
                && sized.get("h").map(Value::is_number).unwrap_or(false)
            {
                sized.remove("h");
            }
        }
        o = sized;

        // Character style overrides -> spans.
        let overrides: Vec<u64> = n
            .get("characterStyleOverrides")
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|v| v.as_u64().unwrap_or(0)).collect())
            .unwrap_or_default();
        let table = n.get("styleOverrideTable").cloned().unwrap_or(Value::Null);
        if overrides.iter().any(|v| *v != 0) {
            let mut spans: Vec<(u64, String)> = vec![];
            let mut unit = 0usize;
            for c in chars.chars() {
                let id = overrides.get(unit).copied().unwrap_or(0);
                unit += c.len_utf16();
                match spans.last_mut() {
                    Some((last, s)) if *last == id => s.push(c),
                    _ => spans.push((id, c.to_string())),
                }
            }
            let list: Vec<Value> = spans
                .into_iter()
                .map(|(id, text)| {
                    let mut sp = Map::new();
                    sp.insert("text".into(), text.into());
                    if id != 0
                        && let Some(st) = table.get(id.to_string())
                    {
                        self.text_style(st, &mut sp, w, h, false);
                    }
                    Value::Object(sp)
                })
                .collect();
            o.insert("spans".into(), Value::Array(list));
        } else {
            o.insert("text".into(), chars.into());
        }
        Value::Object(o)
    }
}

/// "Label#12:3" -> "Label".
fn prop_name(key: &str) -> String {
    key.split('#').next().unwrap_or(key).trim().to_string()
}

/// "Brand/Primary 500" -> "brand.primary-500".
pub(crate) fn token_name(style: &str) -> String {
    style
        .split('/')
        .map(crate::tokens_export::slug)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(".")
}

fn first_bound_color(n: &Value, key: &str) -> Option<String> {
    let paints = n.get(key)?.as_array()?;
    let p = paints.iter().find(|p| visible(p))?;
    p.get("boundVariables")
        .and_then(|b| b.get("color"))
        .or_else(|| {
            n.get("boundVariables")
                .and_then(|b| b.get(key))
                .and_then(|a| a.get(0))
        })
        .and_then(|b| b.get("id"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn shadow_css(s: &Value) -> String {
    let n = |k: &str| {
        let x = s.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        if x.fract() == 0.0 {
            format!("{}", x as i64)
        } else {
            format!("{x}")
        }
    };
    let inset = if s.get("inset").and_then(Value::as_bool) == Some(true) {
        "inset "
    } else {
        ""
    };
    format!(
        "{inset}{} {} {} {} {}",
        n("x"),
        n("y"),
        n("blur"),
        n("spread"),
        s.get("color")
            .and_then(Value::as_str)
            .unwrap_or("#00000040")
    )
}

/// "Size=Large, State=Hover" -> {"Size": "Large", "State": "Hover"}.
fn parse_variant(name: &str) -> Map<String, Value> {
    name.split(',')
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), Value::String(v.trim().to_string())))
        .collect()
}

fn has_arc(n: &Value) -> bool {
    n.get("arcData")
        .map(|a| {
            num(a, "innerRadius").unwrap_or(0.0) > 0.0
                || (num(a, "endingAngle").unwrap_or(std::f64::consts::TAU)
                    - num(a, "startingAngle").unwrap_or(0.0))
                .abs()
                    < std::f64::consts::TAU - 0.001
        })
        .unwrap_or(false)
}

// --- entry point -----------------------------------------------------------------------------

type Root = (String, Option<String>, Vec<Value>);

struct Fetched {
    file_name: String,
    roots: Vec<Root>,
    components: Map<String, Value>,
    styles: Map<String, Value>,
    cached: bool,
}

fn fetch_file(
    store: &Store,
    token: &str,
    key: &str,
    node_id: Option<&str>,
    opts: &Options,
) -> Result<Fetched, String> {
    let obj = |v: &Value, k: &str| {
        v.get(k)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    };
    match node_id {
        Some(id) => {
            let (v, cached) = fetch(
                store,
                token,
                &format!("{key}-{id}"),
                &format!("{API}/files/{key}/nodes?ids={id}&geometry=paths"),
                opts.refresh,
            )?;
            let entry = v
                .get("nodes")
                .and_then(|n| n.get(id))
                .cloned()
                .unwrap_or(Value::Null);
            let doc = entry
                .get("document")
                .cloned()
                .ok_or_else(|| format!("node {id} not found in the file"))?;
            let file_name = v
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Figma import")
                .to_string();
            let page_name = doc
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Import")
                .to_string();
            let roots = if doc.get("type").and_then(Value::as_str) == Some("CANVAS") {
                let bg = doc.get("backgroundColor").map(|c| hex(c, 1.0));
                vec![(
                    page_name,
                    bg,
                    doc.get("children")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default(),
                )]
            } else {
                // A single node: place it at the origin.
                let mut d = doc.clone();
                if let Some(o) = d.as_object_mut() {
                    o.remove("relativeTransform");
                    if let Some(b) = o.get_mut("absoluteBoundingBox").and_then(Value::as_object_mut) {
                        b.insert("x".into(), json!(0));
                        b.insert("y".into(), json!(0));
                    }
                }
                vec![(page_name, None, vec![d])]
            };
            Ok(Fetched {
                file_name,
                roots,
                components: obj(&entry, "components"),
                styles: obj(&entry, "styles"),
                cached,
            })
        }
        None => {
            let (v, cached) = fetch(
                store,
                token,
                key,
                &format!("{API}/files/{key}?geometry=paths"),
                opts.refresh,
            )?;
            Ok(file_from_value(&v, opts, cached))
        }
    }
}

/// A GET /v1/files/:key response (or a saved copy of it).
fn file_from_value(v: &Value, opts: &Options, cached: bool) -> Fetched {
    let obj = |v: &Value, k: &str| {
        v.get(k)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    };
    let file_name = v
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("Figma import")
        .to_string();
    let roots = v
        .get("document")
        .and_then(|d| d.get("children"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|c| {
            opts.pages.is_empty()
                || opts.pages.iter().any(|p| {
                    Some(p.as_str()) == c.get("id").and_then(Value::as_str)
                        || c.get("name")
                            .and_then(Value::as_str)
                            .map(|n| n.eq_ignore_ascii_case(p))
                            .unwrap_or(false)
                })
        })
        .map(|c| {
            let bg = c.get("backgroundColor").map(|col| hex(col, 1.0));
            let kids = c
                .get("children")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            (
                c.get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("Page")
                    .to_string(),
                bg,
                kids,
            )
        })
        .collect();
    Fetched {
        file_name,
        roots,
        components: obj(v, "components"),
        styles: obj(v, "styles"),
        cached,
    }
}

/// First pass: maquette ids for every Figma node, and component names / variants / props.
fn prepass(conv: &mut Conv, f: &Fetched) {
    fn walk(
        n: &Value,
        conv: &mut Conv,
        set_nodes: &mut HashMap<String, Value>,
        comp_nodes: &mut Vec<Value>,
    ) {
        if let Some(id) = n.get("id").and_then(Value::as_str) {
            conv.next_id += 1;
            conv.ids
                .insert(id.to_string(), format!("n{}", conv.next_id));
            // Without their layers: copying them would copy each nested component again.
            let shallow = || n.as_object().map_or(Value::Null, |o| Value::Object(crate::components::without_children(o)));
            match n.get("type").and_then(Value::as_str) {
                Some("COMPONENT_SET") => {
                    set_nodes.insert(id.to_string(), shallow());
                }
                Some("COMPONENT") => comp_nodes.push(shallow()),
                _ => {}
            }
        }
        for c in n
            .get("children")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            walk(c, conv, set_nodes, comp_nodes);
        }
    }
    let mut set_nodes = HashMap::new();
    let mut comp_nodes = vec![];
    for (_, _, kids) in &f.roots {
        for k in kids {
            walk(k, conv, &mut set_nodes, &mut comp_nodes);
        }
    }
    // Names: a component set gives its name to all its variants; other duplicate names get
    // the Figma id appended so instances stay unambiguous.
    let mut used: BTreeMap<String, String> = BTreeMap::new(); // name -> owner (set id or component id)
    let mut unique = |base: String, owner: &str| -> String {
        match used.get(&base) {
            Some(o) if o != owner => {
                let n = format!("{base} ({owner})");
                used.insert(n.clone(), owner.to_string());
                n
            }
            _ => {
                used.insert(base.clone(), owner.to_string());
                base
            }
        }
    };
    let mut metas = vec![];
    for c in &comp_nodes {
        let id = c
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let set_id = f
            .components
            .get(&id)
            .and_then(|m| m.get("componentSetId"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let own_name = c
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("Component")
            .to_string();
        let (name, variant, defs) = match set_id
            .as_ref()
            .and_then(|s| set_nodes.get(s).map(|n| (s, n)))
        {
            Some((sid, set)) => {
                let set_name = set
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("Component")
                    .to_string();
                (
                    unique(set_name, sid),
                    parse_variant(&own_name),
                    set.get("componentPropertyDefinitions").cloned(),
                )
            }
            None => (
                unique(own_name, &id),
                Map::new(),
                c.get("componentPropertyDefinitions").cloned(),
            ),
        };
        metas.push((id, name, variant, defs));
    }
    for (id, name, variant, defs) in metas {
        let mut props = vec![];
        for (key, d) in defs
            .as_ref()
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            let ty = d
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if ty == "VARIANT" {
                continue;
            }
            props.push((
                key.clone(),
                prop_name(key),
                ty,
                d.get("defaultValue").cloned().unwrap_or(Value::Null),
            ));
        }
        conv.comps.insert(
            id,
            CompMeta {
                name,
                variant,
                props,
            },
        );
    }
    // Instance-swap defaults are component ids: use component names.
    let names: HashMap<String, String> = conv
        .comps
        .iter()
        .map(|(k, v)| (k.clone(), v.name.clone()))
        .collect();
    for meta in conv.comps.values_mut() {
        for (_, _, ty, default) in meta.props.iter_mut() {
            if ty == "INSTANCE_SWAP"
                && let Some(n) = default.as_str().and_then(|id| names.get(id))
            {
                *default = Value::String(n.clone());
            }
        }
    }
    for (id, s) in &f.styles {
        let name = s
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(id)
            .to_string();
        conv.style_meta.insert(id.clone(), name);
    }
}

fn strip_for_compare(v: &Value) -> Value {
    match v {
        Value::Object(o) => Value::Object(
            o.iter()
                .filter(|(k, v)| {
                    !["id", "note"].contains(&k.as_str())
                        && !(k.as_str() == "visible" && **v == Value::Bool(true))
                })
                .map(|(k, v)| (k.clone(), strip_for_compare(v)))
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(strip_for_compare).collect()),
        other => other.clone(),
    }
}

/// Overrides turning the expanded main (`e`, one level) into the detached instance (`d`).
/// Returns false when the difference cannot be expressed with overrides.
fn diff_into(
    e_kids: &[Value],
    d_kids: &[Value],
    prefix: &str,
    ov: &mut Map<String, Value>,
) -> bool {
    if e_kids.len() != d_kids.len() {
        return false;
    }
    for (e, d) in e_kids.iter().zip(d_kids) {
        let (Some(eo), Some(dobj)) = (e.as_object(), d.as_object()) else {
            return false;
        };
        let key = eo
            .get("id")
            .and_then(Value::as_str)
            .and_then(|i| i.strip_prefix(prefix))
            .unwrap_or("")
            .to_string();
        if key.is_empty() {
            return false;
        }
        let e_inst = eo.contains_key("of");
        if e_inst && !dobj.contains_key("of") {
            return false;
        }
        let mut patch = Map::new();
        for (k, v) in dobj {
            if k == "children" || k == "id" {
                continue;
            }
            if eo.get(k) != Some(v) {
                patch.insert(k.clone(), v.clone());
            }
        }
        for (k, v) in eo {
            let default_visible = k == "visible" && v == &Value::Bool(true);
            if k != "children" && k != "id" && !dobj.contains_key(k) && !default_visible {
                patch.insert(k.clone(), Value::Null);
            }
        }
        if !patch.is_empty() {
            ov.insert(key, Value::Object(patch));
        }
        if !e_inst {
            let empty = vec![];
            let ek = eo
                .get("children")
                .and_then(Value::as_array)
                .unwrap_or(&empty);
            let dk = dobj
                .get("children")
                .and_then(Value::as_array)
                .unwrap_or(&empty);
            if !diff_into(ek, dk, prefix, ov) {
                return false;
            }
        }
    }
    true
}

/// Where each layer of a maquette is, by id: its page and its rank at each level. The import's
/// second pass reaches each instance through it rather than searching every page; a layer no
/// longer at its place (inside an instance already built) is searched for.
struct Places(HashMap<String, (usize, Vec<usize>)>);

impl Places {
    fn of(project: &Project) -> Places {
        fn walk(list: &[Value], page: usize, path: &mut Vec<usize>, out: &mut HashMap<String, (usize, Vec<usize>)>) {
            for (i, v) in list.iter().enumerate() {
                path.push(i);
                // The first layer of an id, as a search finds it.
                if let Some(id) = v.get("id").and_then(Value::as_str) {
                    out.entry(id.to_string()).or_insert_with(|| (page, path.clone()));
                }
                if let Some(kids) = v.get("children").and_then(Value::as_array) {
                    walk(kids, page, path, out);
                }
                path.pop();
            }
        }
        let mut out = HashMap::new();
        for (page, pg) in project.pages.iter().enumerate() {
            walk(&pg.children, page, &mut vec![], &mut out);
        }
        Places(out)
    }

    /// The layer at the place of `id`, if it still has that id.
    fn at<'a>(&self, project: &'a Project, id: &str) -> Option<&'a Value> {
        let (page, path) = self.0.get(id)?;
        let (last, above) = path.split_last()?;
        let mut list = &project.pages.get(*page)?.children;
        for i in above {
            list = list.get(*i)?.get("children")?.as_array()?;
        }
        list.get(*last).filter(|v| v.get("id").and_then(Value::as_str) == Some(id))
    }

    /// Layer `id`, as `project.find` gives it.
    fn find<'a>(&self, project: &'a Project, id: &str) -> Option<&'a Value> {
        self.at(project, id).or_else(|| project.find(id))
    }

    /// Layer `id`, as `project.find_mut` gives it.
    fn find_mut<'a>(&self, project: &'a mut Project, id: &str) -> Option<&'a mut Value> {
        if self.at(project, id).is_none() {
            return project.find_mut(id);
        }
        let (page, path) = self.0.get(id)?;
        let (last, above) = path.split_last()?;
        let mut list = &mut project.pages.get_mut(*page)?.children;
        for i in above {
            list = list.get_mut(*i)?.get_mut("children")?.as_array_mut()?;
        }
        list.get_mut(*last)
    }
}

/// Second pass: turn detached instances into linked ones ({"of", "variant", "props",
/// "overrides"}) when the result renders exactly the same; inner instances first.
fn link_instances(project: &mut Project, conv: &mut Conv) -> (usize, usize) {
    let (mut linked, mut detached) = (0, 0);
    let mut lib = project.components();
    let places = Places::of(project);
    let sites = std::mem::take(&mut conv.sites);
    for site in &sites {
        let Some(meta) = conv.comps.get(&site.comp).cloned() else {
            detached += 1; // main component not in the imported pages (library or other page)
            continue;
        };
        let Some(node) = places.find(project, &site.id).cloned() else {
            continue;
        };
        let Some(dobj) = node.as_object() else {
            continue;
        };
        let mut inst = Map::new();
        for (k, v) in dobj {
            if !["children", "type", "note"].contains(&k.as_str()) {
                inst.insert(k.clone(), v.clone());
            }
        }
        inst.insert("of".into(), meta.name.clone().into());
        if !site.variant.is_empty() {
            inst.insert("variant".into(), Value::Object(site.variant.clone()));
        }
        // Root props the main has but this instance does not (e.g. x/y of a main placed on
        // the canvas, for an instance inside an auto-layout) must be removed.
        if let Some(Value::Object(main)) =
            crate::components::pick(&lib, &meta.name, Some(&site.variant))
        {
            for k in main.keys() {
                if !dobj.contains_key(k)
                    && ![
                        "children",
                        "id",
                        "component",
                        "variant",
                        "props",
                        "name",
                        "type",
                        "note",
                    ]
                    .contains(&k.as_str())
                {
                    inst.insert(k.clone(), Value::Null);
                }
            }
        }
        if !site.props.is_empty() {
            inst.insert("props".into(), Value::Object(site.props.clone()));
        }
        let mut sink = |_w: String| {};
        let Some(expected) = crate::components::expand(&inst, &site.id, &lib, &mut sink) else {
            detached += 1;
            continue;
        };
        // The expanded root takes the instance's own props; compare the content.
        let empty = vec![];
        let ek = expected
            .get("children")
            .and_then(Value::as_array)
            .unwrap_or(&empty);
        let dk = dobj
            .get("children")
            .and_then(Value::as_array)
            .unwrap_or(&empty);
        let mut ov = Map::new();
        let prefix = format!("{}/", site.id);
        if !diff_into(ek, dk, &prefix, &mut ov) {
            detached += 1;
            continue;
        }
        if !ov.is_empty() {
            inst.insert("overrides".into(), Value::Object(ov));
        }
        let candidate = Value::Object(inst.clone());
        let a = strip_for_compare(&crate::components::expand_all(&candidate, &lib, &mut sink));
        let b = strip_for_compare(&crate::components::expand_all(&node, &lib, &mut sink));
        if a != b {
            detached += 1;
            continue;
        }
        // Drop root props that just repeat the main component.
        if let Some(Value::Object(main)) =
            crate::components::pick(&lib, &meta.name, Some(&site.variant))
        {
            inst.retain(|k, v| {
                ["id", "of", "variant", "props", "overrides", "name"].contains(&k.as_str())
                    || main.get(k) != Some(v)
            });
        }
        if let Some(prop) = &site.swap_prop {
            inst.insert("of".into(), format!("{{{prop}}}").into());
        }
        if let Some(slot) = places.find_mut(project, &site.id) {
            *slot = Value::Object(inst);
            linked += 1;
            if site.in_main {
                lib = project.components();
            }
        }
    }
    (linked, detached)
}

fn is_fig_file(path: &std::path::Path) -> bool {
    let mut head = [0u8; 8];
    std::fs::File::open(path)
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head))
        .map(|_| head.starts_with(b"PK") || crate::fig::is_canvas(&head))
        .unwrap_or(false)
}

impl Conv<'_> {
    /// Convert a node without side effects on the import (sites, counters).
    fn convert_quiet(&mut self, rest: &Value, parent: &Parent) -> Option<Value> {
        let (sites, nodes) = (self.sites.len(), self.nodes);
        let v = self.convert(rest, parent);
        self.sites.truncate(sites);
        self.nodes = nodes;
        v
    }

    /// One .fig symbol override -> (override key, maquette props patch).
    fn fig_override(
        &mut self,
        doc: &crate::fig::FigDoc,
        ov: &Value,
    ) -> Option<(String, Map<String, Value>)> {
        let guids: Vec<String> = ov
            .get("guidPath")?
            .get("guids")?
            .as_array()?
            .iter()
            .filter_map(crate::fig::gid)
            .collect();
        let target = guids.last()?;
        let raw = doc.nodes.get(target)?;
        // A path ending on a component's root targets the instance itself (at that level).
        let root_override = raw.get("type").and_then(Value::as_str) == Some("SYMBOL");
        let path = if root_override {
            &guids[..guids.len() - 1]
        } else {
            &guids[..]
        };
        let key = path
            .iter()
            .map(|g| self.ids.get(g).cloned())
            .collect::<Option<Vec<_>>>()?
            .join("/");
        let mut merged = raw.clone();
        let mo = merged.as_object_mut()?;
        for (k, v) in ov.as_object()? {
            if ![
                "guidPath",
                "overrideLevel",
                "name",
                "componentPropAssignments",
                "overriddenSymbolID",
            ]
            .contains(&k.as_str())
            {
                mo.insert(k.clone(), v.clone());
            }
        }
        let ctx = doc.ctx();
        let layout = doc
            .parent
            .get(target)
            .and_then(|p| doc.nodes.get(p))
            .and_then(|p| p.get("stackMode"))
            .and_then(Value::as_str)
            .and_then(|m| match m {
                "HORIZONTAL" => Some("row"),
                "VERTICAL" => Some("column"),
                "GRID" => Some("grid"),
                _ => None,
            });
        let parent = Parent {
            origin: (0.0, 0.0),
            abs: (0.0, 0.0),
            layout,
            in_main: false,
            in_instance: false,
        };
        let a = self.convert_quiet(&ctx.node_from(target, raw, false), &parent)?;
        let b = self.convert_quiet(&ctx.node_from(target, &merged, false), &parent)?;
        let (a, b) = (a.as_object()?, b.as_object()?);
        let mut patch = Map::new();
        for (k, v) in b {
            if !["id", "children", "name", "note"].contains(&k.as_str()) && a.get(k) != Some(v) {
                patch.insert(k.clone(), v.clone());
            }
        }
        for k in a.keys() {
            if !["id", "children", "name", "note"].contains(&k.as_str()) && !b.contains_key(k) {
                patch.insert(k.clone(), Value::Null);
            }
        }
        if root_override {
            // The instance node already carries its own geometry and sizing.
            for k in [
                "w", "h", "x", "y", "minW", "maxW", "minH", "maxH", "absolute",
            ] {
                patch.remove(k);
            }
        }
        if let Some(sym) = ov.get("overriddenSymbolID").and_then(crate::fig::gid)
            && let Some(meta) = self.comps.get(&sym)
        {
            patch.insert("of".into(), meta.name.clone().into());
            if !meta.variant.is_empty() {
                patch.insert("variant".into(), Value::Object(meta.variant.clone()));
            }
        }
        let assigned = ctx.assignments(ov.get("componentPropAssignments"));
        if !assigned.is_empty() {
            let mut props = Map::new();
            for (k, p) in assigned {
                let mut v = p.get("value").cloned().unwrap_or(Value::Null);
                if p.get("type").and_then(Value::as_str) == Some("INSTANCE_SWAP")
                    && let Some(name) = v
                        .as_str()
                        .and_then(|id| self.comps.get(id))
                        .map(|m| m.name.clone())
                {
                    v = name.into();
                }
                props.insert(prop_name(&k), v);
            }
            patch.insert("props".into(), Value::Object(props));
        }
        (!patch.is_empty()).then_some((key, patch))
    }
}

/// .fig instances have no expanded children: build maquette instances from the component,
/// the instance's own props, its property values and its overrides.
fn build_fig_instances(project: &mut Project, conv: &mut Conv) -> (usize, usize) {
    let Some(doc) = conv.fig else { return (0, 0) };
    let (mut built, mut missing) = (0, 0);
    let lib = project.components();
    let places = Places::of(project);
    let sites = std::mem::take(&mut conv.sites);
    for site in &sites {
        let Some(node) = places.find(project, &site.id) else {
            continue;
        };
        let Some(meta) = conv.comps.get(&site.comp).cloned() else {
            missing += 1;
            conv.warn(format!(
                "{}: component {} is not in this file (kept as an empty frame)",
                site.id, site.comp
            ));
            continue;
        };
        let Some(dobj) = node.as_object() else {
            continue;
        };
        let variant = if site.variant.is_empty() {
            meta.variant.clone()
        } else {
            site.variant.clone()
        };
        let mut inst = Map::new();
        for (k, v) in dobj {
            if !["children", "type", "note"].contains(&k.as_str()) {
                inst.insert(k.clone(), v.clone());
            }
        }
        inst.insert("of".into(), meta.name.clone().into());
        if !variant.is_empty() {
            inst.insert("variant".into(), Value::Object(variant.clone()));
        }
        if !site.props.is_empty() {
            inst.insert("props".into(), Value::Object(site.props.clone()));
        }
        let mut overrides = Map::new();
        for ov in site.fig_overrides.as_array().into_iter().flatten() {
            if let Some((key, patch)) = conv.fig_override(doc, ov) {
                if key.is_empty() {
                    // Root overrides win over the instance node's own (possibly stale) fields.
                    inst.extend(patch);
                    continue;
                }
                match overrides.get_mut(&key) {
                    Some(Value::Object(existing)) => existing.extend(patch),
                    _ => {
                        overrides.insert(key, Value::Object(patch));
                    }
                }
            }
        }
        if !overrides.is_empty() {
            inst.insert("overrides".into(), Value::Object(overrides));
        }
        // Keep only what differs from the main component's root.
        if let Some(Value::Object(main)) = crate::components::pick(&lib, &meta.name, Some(&variant))
        {
            for k in main.keys() {
                if !inst.contains_key(k)
                    && ![
                        "children",
                        "id",
                        "component",
                        "variant",
                        "props",
                        "name",
                        "type",
                        "note",
                    ]
                    .contains(&k.as_str())
                {
                    inst.insert(k.clone(), Value::Null);
                }
            }
            inst.retain(|k, v| {
                ["id", "of", "variant", "props", "overrides", "name"].contains(&k.as_str())
                    || main.get(k) != Some(v)
            });
        }
        if let Some(prop) = &site.swap_prop {
            inst.insert("of".into(), format!("{{{prop}}}").into());
        }
        if let Some(slot) = places.find_mut(project, &site.id) {
            *slot = Value::Object(inst);
            built += 1;
        }
    }
    (built, missing)
}

/// Most layers one in the other an import keeps: a maquette's files are read back up to about 60
/// (`Store::write`), and its pages can put screens in sections.
const MAX_DEPTH: usize = 50;

/// Most fonts an import downloads (each family asks Google Fonts for 18 styles at once).
const MAX_FONT_DOWNLOADS: usize = 10;

pub fn import(store: &Store, url: &str, opts: &Options) -> Result<Report, String> {
    let mut fig_doc: Option<crate::fig::FigDoc> = None;
    let (token, key, fetched) = match &opts.from_file {
        Some(path) if is_fig_file(path) => {
            let (file, _) = crate::fig::read(path)?;
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Figma import")
                .to_string();
            let file_name = file
                .meta
                .get("file_name")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or(name);
            let doc = crate::fig::FigDoc::new(file, &file_name)?;
            let fetched = file_from_value(&doc.rest, opts, true);
            fig_doc = Some(doc);
            ("".to_string(), "local".to_string(), fetched)
        }
        Some(path) => {
            let bytes =
                std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            let v: Value =
                serde_json::from_slice(&bytes).map_err(|e| format!("bad Figma JSON: {e}"))?;
            // Images still need the API (and a token) when the file has image fills.
            let key = parse_url(url)
                .map(|k| k.0)
                .unwrap_or_else(|_| "local".into());
            (
                token(store).unwrap_or_default(),
                key,
                file_from_value(&v, opts, true),
            )
        }
        None => {
            let token = token(store)?;
            let (key, node_id) = parse_url(url)?;
            let f = fetch_file(store, &token, &key, node_id.as_deref(), opts)?;
            (token, key, f)
        }
    };
    if fetched.roots.is_empty() {
        return Err("no page matched".into());
    }
    let mut conv = Conv {
        store,
        project: String::new(),
        fig: fig_doc.as_ref(),
        key: key.clone(),
        token,
        image_urls: None,
        images: HashMap::new(),
        fonts: BTreeSet::new(),
        warnings: vec![],
        nodes: 0,
        depth: 0,
        ids: HashMap::new(),
        next_id: 0,
        comps: HashMap::new(),
        sites: vec![],
        style_meta: HashMap::new(),
        style_vars: BTreeMap::new(),
        bound_vars: BTreeMap::new(),
        text_styles: BTreeMap::new(),
    };
    prepass(&mut conv, &fetched);

    let mut project = store.create(opts.name.as_deref().unwrap_or(&fetched.file_name))?;
    conv.project = project.id.clone();
    project.pages.clear();
    let root_parent = Parent {
        origin: (0.0, 0.0),
        abs: (0.0, 0.0),
        layout: None,
        in_main: false,
        in_instance: false,
    };
    let mut page_counts = vec![];
    for (i, (name, bg, kids)) in fetched.roots.iter().enumerate() {
        let before = conv.nodes;
        let nodes: Vec<Value> = kids
            .iter()
            .filter_map(|k| conv.convert(k, &root_parent))
            .collect();
        let mut page = Page::new(&format!("p{}", i + 1), name);
        page.background = bg.clone();
        page.children = nodes;
        project.pages.push(page);
        page_counts.push((name.clone(), conv.nodes - before));
    }
    project.next_id = conv.next_id.max(fetched.roots.len() as u64) + 1;
    // Same structure as maquettes made in Botgma: roles for recognised pages + standard pages.
    project.ensure_standard_pages();

    let components = conv.comps.len();
    let (linked, detached) = if conv.fig.is_some() {
        build_fig_instances(&mut project, &mut conv)
    } else if opts.detach {
        (0, conv.sites.len())
    } else {
        link_instances(&mut project, &mut conv)
    };

    // Variables and text styles from Figma styles / bound variables, those that only an
    // instance's overrides use included.
    let mut vars_count = 0;
    for (name, vars) in [
        ("Figma styles", &conv.style_vars),
        ("Figma variables", &conv.bound_vars),
    ] {
        if !vars.is_empty() {
            vars_count += vars.len();
            project.variables.push(crate::store::Collection {
                name: name.into(),
                modes: vec!["default".into()],
                vars: vars.clone(),
            });
        }
    }
    project.styles.text = conv.text_styles.clone();
    if let Some(doc) = conv.fig {
        vars_count += doc.variables.iter().map(|c| c.vars.len()).sum::<usize>();
        let mut cols = doc.variables.clone();
        cols.append(&mut project.variables);
        project.variables = cols;
    }

    // Install missing fonts from Google Fonts so text measures like in Figma.
    let mut installed = vec![];
    let mut changed = false;
    let have: HashSet<String> = text::families().iter().map(|f| f.to_lowercase()).collect();
    let missing: Vec<String> = conv.fonts.iter().filter(|f| !have.contains(&f.to_lowercase())).cloned().collect();
    for (i, f) in missing.iter().enumerate() {
        if i >= MAX_FONT_DOWNLOADS {
            conv.warn(format!("font '{f}' is not installed and not downloaded ({MAX_FONT_DOWNLOADS} fonts per import): install it with fonts action=add"));
            continue;
        }
        match text::download_google_font(store, f) {
            Ok(_) => {
                installed.push(f.clone());
                changed = true;
            }
            Err(_) => conv.warn(format!(
                "font '{f}' is not installed and not on Google Fonts (fallback used)"
            )),
        }
    }
    if changed {
        text::reload();
    }

    // Every main component ends up on the Components page (one section per media), row titles
    // of device pages become scenario sections.
    crate::rules::reorganize(store, &mut project, false);

    store.write(&project)?;
    store.set_active(&project.id, Some("p1"));
    store.set_state(
        "show",
        json!({"project": project.id, "page": "p1", "t": crate::store::now_ms()}),
    );
    Ok(Report {
        project: project.id.clone(),
        pages: page_counts,
        nodes: conv.nodes,
        images: conv.images.len(),
        fonts_installed: installed,
        warnings: conv.warnings,
        components,
        linked,
        detached,
        variables: vars_count,
        text_styles: project.styles.text.len(),
        cached: fetched.cached,
        source: match &opts.from_file {
            Some(_) if conv.fig.is_some() => ".fig file",
            Some(_) => "Figma JSON file",
            None => "Figma API",
        },
    })
}

pub fn report_text(r: &Report) -> String {
    let mut s = format!(
        "imported into project {} — {} layers, {} images, {} components ({} instances linked, {} detached), {} variables, {} text styles{}\npages: {}",
        r.project,
        r.nodes,
        r.images,
        r.components,
        r.linked,
        r.detached,
        r.variables,
        r.text_styles,
        match (r.source, r.cached) {
            ("Figma API", true) => " (from the local Figma cache)".to_string(),
            ("Figma API", false) => String::new(),
            (src, _) => format!(" (from a {src})"),
        },
        r.pages
            .iter()
            .map(|(n, c)| format!("{n} ({c})"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    if !r.fonts_installed.is_empty() {
        s += &format!("\nfonts installed: {}", r.fonts_installed.join(", "));
    }
    if !r.warnings.is_empty() {
        s += &format!("\nwarnings:\n- {}", r.warnings.join("\n- "));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_urls() {
        let (k, n) = parse_url(
            "https://www.figma.com/design/KMo9NyPHNPyWHJWTJRxbaM/Kwitzy?node-id=2055-4910&p=f",
        )
        .unwrap();
        assert_eq!(k, "KMo9NyPHNPyWHJWTJRxbaM");
        assert_eq!(n.as_deref(), Some("2055:4910"));
        let (k, n) = parse_url("https://www.figma.com/file/ABC123/Name").unwrap();
        assert_eq!(k, "ABC123");
        assert!(n.is_none());
        // A branch link names the branch's file, not the main one.
        let (k, n) = parse_url("https://www.figma.com/design/MAIN1/branch/BRANCH2/Name?node-id=1-2").unwrap();
        assert_eq!(k, "BRANCH2");
        assert_eq!(n.as_deref(), Some("1:2"));
    }

    #[test]
    fn an_import_downloads_a_bounded_number_of_fonts() {
        let dir = std::env::temp_dir().join(format!("botgma-figma-fonts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        crate::text::init(&store.font_dirs());
        // Texts in more families than an import downloads. The names are no Google Fonts names
        // (a hyphen), so nothing goes to the network.
        let texts: Vec<Value> = (0..MAX_FONT_DOWNLOADS + 3)
            .map(|i| json!({"id": format!("2:{i}"), "type": "TEXT", "name": "T", "characters": "Hi",
                "absoluteBoundingBox": {"x": 0, "y": i * 20, "width": 40, "height": 20}, "style": {"fontFamily": format!("Botgma-Missing-{i:02}"), "fontSize": 12}}))
            .collect();
        let file = json!({"name": "Fonts", "document": {"id": "0:0", "type": "DOCUMENT", "children": [
            {"id": "0:1", "type": "CANVAS", "name": "Page", "children": texts}]}});
        let path = dir.join("fonts.json");
        std::fs::write(&path, file.to_string()).unwrap();
        let opts = Options { name: Some("Fonts".into()), pages: vec![], refresh: false, detach: false, from_file: Some(path) };
        let report = import(&store, "local", &opts).unwrap();
        let tried = report.warnings.iter().filter(|w| w.contains("not on Google Fonts")).count();
        let left = report.warnings.iter().filter(|w| w.contains("not downloaded")).count();
        assert_eq!((tried, left), (MAX_FONT_DOWNLOADS, 3), "{:?}", report.warnings);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Imports `file`, a Figma API answer or a .fig, in a store of its own.
    fn imported(name: &str, file: std::path::PathBuf) -> (std::path::PathBuf, Store, Report) {
        let dir = std::env::temp_dir().join(format!("botgma-figma-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        crate::text::init(&store.font_dirs());
        let opts = Options { name: Some(name.into()), pages: vec![], refresh: false, detach: false, from_file: Some(file) };
        let report = import(&store, "local", &opts).unwrap();
        (dir, store, report)
    }

    #[test]
    fn styles_only_an_override_uses_are_kept() {
        // An instance whose text override takes the color style "Danger" and the text style "Big",
        // which no other layer uses.
        let fixture = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/figma-override-styles.fig");
        let (dir, store, report) = imported("override-styles", fixture);
        let p = store.load(&report.project).unwrap();
        assert!(p.variables.iter().any(|c| c.vars.contains_key("color.danger")));
        assert!(p.styles.text.contains_key("Big"), "{:?}", p.styles.text);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_deep_file_is_cut_where_it_can_be_read_back() {
        // 70 frames one in the other; a maquette's files are read back up to about 60.
        let fixture = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/figma-70-deep.fig");
        let (dir, store, report) = imported("deep", fixture);
        assert!(report.warnings.iter().any(|w| w.contains("layers deep")), "{:?}", report.warnings);
        // Read back from its files, not from the memory of the store that wrote them.
        drop(store);
        Store::open_at(dir.join("machine"), dir.join("workspace")).load(&report.project).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn linked_instances_render_like_detached() {
        let dir = std::env::temp_dir().join(format!("botgma-figma-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open_at(dir.join("machine"), dir.join("workspace"));
        crate::text::init(&store.font_dirs());
        let fixture = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/figma-components.json");
        let opts = |name: &str, detach: bool| Options {
            name: Some(name.into()),
            pages: vec![],
            refresh: false,
            detach,
            from_file: Some(fixture.clone()),
        };
        let linked = import(&store, "local", &opts("linked", false)).unwrap();
        let detached = import(&store, "local", &opts("detached", true)).unwrap();
        assert_eq!(linked.linked, 4, "{:?}", linked.warnings);
        assert_eq!(linked.variables, 2);
        assert_eq!(linked.text_styles, 1);
        let png = |id: &str, page: usize| {
            let p = store.load(id).unwrap();
            let r = crate::render::page(&store, &p, page, crate::svg::Mode::Raster, 0.0, false);
            crate::render::png(&r.svg, 1.0).unwrap()
        };
        // Compare the imported pages (generated ones show the maquette name).
        let p = store.load(&linked.project).unwrap();
        let imported: Vec<usize> = (0..p.pages.len()).filter(|i| p.pages[*i].kind.is_none() || p.pages[*i].kind.as_deref() == Some("components")).collect();
        assert_eq!(imported.len(), 2);
        for &page in &imported {
            assert!(
                png(&linked.project, page) == png(&detached.project, page),
                "page {page} differs"
            );
        }
        let screens = p.pages.iter().position(|pg| pg.name == "Screens").unwrap();
        let submit = p.pages[screens].children[0]["children"][0].clone();
        assert_eq!(submit["of"], "Button");
        assert_eq!(submit["variant"]["Size"], "lg");
        assert_eq!(submit["props"]["Label"], "Sign in");
        // A prototype link (transitionNodeID) points at the imported target.
        let card = &p.pages[screens].children[0]["children"][1];
        assert_eq!(card["link"], p.pages[screens].children[0]["id"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn colors() {
        assert_eq!(
            hex(&json!({"r":1.0,"g":0.0,"b":0.0,"a":1.0}), 1.0),
            "#ff0000"
        );
        assert_eq!(
            hex(&json!({"r":0.0,"g":0.0,"b":0.0,"a":1.0}), 0.5),
            "#00000080"
        );
    }
}
