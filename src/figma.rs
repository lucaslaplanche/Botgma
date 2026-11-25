//! Import a Figma file (or one node of it) through the Figma REST API.
//! Docs: https://developers.figma.com/docs/rest-api/
//!
//! Auto-layout, sizing modes, text styles, paints, strokes and effects are converted to
//! maquette props so the result stays editable. Vector shapes keep Figma's exact geometry
//! (`geometry=paths`). Instances are imported as regular frames (detached).

use crate::store::{Page, Store};
use crate::text;
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashMap};

const API: &str = "https://api.figma.com/v1";

pub struct Options {
    pub name: Option<String>,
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
}

// --- token -----------------------------------------------------------------------------------

fn token_path(store: &Store) -> std::path::PathBuf {
    store.root.join("figma-token")
}

pub fn save_token(store: &Store, token: &str) -> Result<(), String> {
    let path = token_path(store);
    std::fs::write(&path, token.trim()).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn token(store: &Store) -> Result<String, String> {
    if let Ok(t) = std::env::var("FIGMA_TOKEN") {
        if !t.trim().is_empty() {
            return Ok(t.trim().to_string());
        }
    }
    std::fs::read_to_string(token_path(store))
        .map(|t| t.trim().to_string())
        .ok()
        .filter(|t| !t.is_empty())
        .ok_or_else(|| {
            "no Figma token: create a personal access token (scope file_content:read) at \
             https://www.figma.com/settings, then run `maquette figma-token` and paste it"
                .to_string()
        })
}

// --- API -------------------------------------------------------------------------------------

fn get_json(url: &str, token: &str) -> Result<Value, String> {
    let resp = ureq::get(url)
        .header("X-Figma-Token", token)
        .config()
        .http_status_as_error(false)
        .build()
        .call()
        .map_err(|e| format!("Figma API request failed: {e}"))?;
    let status = resp.status().as_u16();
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
        429 => Err("Figma rate limit reached, try again in a minute".into()),
        s => Err(format!(
            "Figma API error {s}: {}",
            body.chars().take(300).collect::<String>()
        )),
    }
}

/// (file key, optional node id "1:2") from a Figma URL or a bare key.
pub fn parse_url(url: &str) -> Result<(String, Option<String>), String> {
    let url = url.trim();
    let key = ["/design/", "/file/", "/proto/", "/board/"]
        .iter()
        .find_map(|m| url.split(m).nth(1))
        .map(|rest| rest.split(['/', '?', '#']).next().unwrap_or("").to_string())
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

fn hex(c: &Value, opacity: f64) -> String {
    let ch = |k: &str| (num(c, k).unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8;
    let a = (num(c, "a").unwrap_or(1.0) * opacity).clamp(0.0, 1.0);
    if a >= 0.999 {
        format!("#{:02x}{:02x}{:02x}", ch("r"), ch("g"), ch("b"))
    } else {
        format!(
            "#{:02x}{:02x}{:02x}{:02x}",
            ch("r"),
            ch("g"),
            ch("b"),
            (a * 255.0).round() as u8
        )
    }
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
}

struct Conv<'a> {
    store: &'a Store,
    key: String,
    token: String,
    image_urls: Option<HashMap<String, String>>,
    images: HashMap<String, String>,
    components: HashMap<String, String>,
    used_component_names: BTreeSet<String>,
    fonts: BTreeSet<String>,
    warnings: Vec<String>,
    nodes: usize,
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
        if self.image_urls.is_none() {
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
        match self.store.import_asset(&url) {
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
            .cloned()
            .unwrap_or_default()
            .iter()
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
                    let here = Parent {
                        origin: (parent.origin.0 + tl.0, parent.origin.1 + tl.1),
                        abs,
                        layout: None,
                    };
                    o.insert("children".into(), Value::Array(self.children(n, &here)));
                    Value::Object(o)
                }
                _ => self.frame(n, o, w, h, tl, abs, parent, ty),
            }
        };
        Some(value)
    }

    fn children(&mut self, n: &Value, here: &Parent) -> Vec<Value> {
        n.get("children")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter_map(|c| self.convert(c, here))
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn frame(
        &mut self,
        n: &Value,
        mut o: Map<String, Value>,
        w: f64,
        h: f64,
        tl: (f64, f64),
        abs: (f64, f64),
        parent: &Parent,
        ty: &str,
    ) -> Value {
        o.insert("type".into(), "frame".into());
        match ty {
            "COMPONENT" => {
                let base = n
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("Component")
                    .to_string();
                let name = self.component_name(&base, n);
                o.insert("component".into(), name.into());
            }
            "INSTANCE" => {
                let comp = n
                    .get("componentId")
                    .and_then(Value::as_str)
                    .and_then(|id| self.components.get(id))
                    .cloned();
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
        let here = Parent {
            origin: (0.0, 0.0),
            abs,
            layout,
        };
        let _ = tl;
        let mut kids = self.children(n, &here);
        if n.get("itemReverseZIndex").and_then(Value::as_bool) == Some(true) {
            kids.reverse();
        }
        if !kids.is_empty() {
            o.insert("children".into(), Value::Array(kids));
        }
        Value::Object(o)
    }

    fn component_name(&mut self, base: &str, n: &Value) -> String {
        let set = n
            .get("componentSetId")
            .and_then(Value::as_str)
            .and_then(|id| self.components.get(id))
            .cloned();
        let mut name = match set {
            Some(s) => format!("{s}/{base}"),
            None => base.to_string(),
        };
        if self.used_component_names.contains(&name) {
            name = format!(
                "{name} ({})",
                n.get("id").and_then(Value::as_str).unwrap_or("?")
            );
        }
        self.used_component_names.insert(name.clone());
        name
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
        if let Some(Value::Array(d)) = n.get("strokeDashes") {
            if !d.is_empty() {
                s.insert("dash".into(), Value::Array(d.clone()));
            }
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
        for e in n
            .get("effects")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            if !visible(&e) {
                continue;
            }
            let radius = num(&e, "radius").unwrap_or(0.0);
            match e.get("type").and_then(Value::as_str) {
                Some(t @ ("DROP_SHADOW" | "INNER_SHADOW")) => {
                    let off = e.get("offset").cloned().unwrap_or(Value::Null);
                    shadows.push(json!({
                        "x": r2(num(&off, "x").unwrap_or(0.0)),
                        "y": r2(num(&off, "y").unwrap_or(0.0)),
                        "blur": r2(radius),
                        "spread": r2(num(&e, "spread").unwrap_or(0.0)),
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
        if let Some(v) = num(s, "fontWeight") {
            if v != 400.0 || !is_base {
                o.insert("weight".into(), json!(v as i64));
            }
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
        } else {
            self.sizing(n, &mut sized, w, h, parent, false);
            // Fixed-width text that grows in height.
            if n.get("textAutoResize").and_then(Value::as_str) == Some("HEIGHT") {
                if sized.get("h").map(Value::is_number).unwrap_or(false) {
                    sized.remove("h");
                }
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
                    if id != 0 {
                        if let Some(st) = table.get(id.to_string()) {
                            self.text_style(st, &mut sp, w, h, false);
                        }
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

pub fn import(store: &Store, url: &str, opts: &Options) -> Result<Report, String> {
    let token = token(store)?;
    let (key, node_id) = parse_url(url)?;
    let (file_name, roots, components): (
        String,
        Vec<(String, Option<String>, Vec<Value>)>,
        Map<String, Value>,
    ) = match &node_id {
        Some(id) => {
            let v = get_json(
                &format!("{API}/files/{key}/nodes?ids={id}&geometry=paths"),
                &token,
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
            let mut comps = entry
                .get("components")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            comps.extend(
                entry
                    .get("componentSets")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default(),
            );
            let name = v
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Figma import")
                .to_string();
            let page_name = doc
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Import")
                .to_string();
            if doc.get("type").and_then(Value::as_str) == Some("CANVAS") {
                let bg = doc.get("backgroundColor").map(|c| hex(c, 1.0));
                let kids = doc
                    .get("children")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                (name, vec![(page_name, bg, kids)], comps)
            } else {
                // A single node: place it at the origin.
                let mut d = doc.clone();
                if let Some(o) = d.as_object_mut() {
                    o.remove("relativeTransform");
                    if let Some(bb) = o.get("absoluteBoundingBox").cloned() {
                        let mut b = bb.clone();
                        b["x"] = json!(0);
                        b["y"] = json!(0);
                        o.insert("absoluteBoundingBox".into(), b);
                        let _ = bb;
                    }
                }
                (name, vec![(page_name, None, vec![d])], comps)
            }
        }
        None => {
            let v = get_json(&format!("{API}/files/{key}?geometry=paths"), &token)?;
            let mut comps = v
                .get("components")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            comps.extend(
                v.get("componentSets")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default(),
            );
            let name = v
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Figma import")
                .to_string();
            let pages = v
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
            (name, pages, comps)
        }
    };
    if roots.is_empty() {
        return Err("no page matched".into());
    }

    let mut conv = Conv {
        store,
        key: key.clone(),
        token,
        image_urls: None,
        images: HashMap::new(),
        components: components
            .iter()
            .filter_map(|(id, c)| {
                c.get("name")
                    .and_then(Value::as_str)
                    .map(|n| (id.clone(), n.to_string()))
            })
            .collect(),
        used_component_names: BTreeSet::new(),
        fonts: BTreeSet::new(),
        warnings: vec![],
        nodes: 0,
    };

    let mut project = store.create(opts.name.as_deref().unwrap_or(&file_name))?;
    project.pages.clear();
    let root_parent = Parent {
        origin: (0.0, 0.0),
        abs: (0.0, 0.0),
        layout: None,
    };
    let mut page_counts = vec![];
    for (i, (name, bg, kids)) in roots.iter().enumerate() {
        let before = conv.nodes;
        let mut nodes: Vec<Value> = kids
            .iter()
            .filter_map(|k| conv.convert(k, &root_parent))
            .collect();
        for n in &mut nodes {
            project.assign_ids(n, false);
        }
        let id = format!("p{}", i + 1);
        project.pages.push(Page {
            id,
            name: name.clone(),
            background: bg.clone(),
            children: nodes,
        });
        page_counts.push((name.clone(), conv.nodes - before));
    }
    // Page ids p1..pN must not collide with later generated ids.
    project.next_id = project.next_id.max(roots.len() as u64 + 1);

    // Install missing fonts from Google Fonts so text measures like in Figma.
    let mut installed = vec![];
    let mut changed = false;
    for f in &conv.fonts.clone() {
        if text::families().iter().any(|x| x.eq_ignore_ascii_case(f)) {
            continue;
        }
        match crate::mcp::download_google_font(store, f) {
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
    })
}

pub fn report_text(r: &Report) -> String {
    let mut s = format!(
        "imported into project {} — {} layers, {} images\npages: {}",
        r.project,
        r.nodes,
        r.images,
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
