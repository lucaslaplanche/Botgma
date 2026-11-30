//! A native Botgma viewer on Prism: one page of a maquette, pan (wheel, drag), zoom (⌘ + wheel,
//! pinch), click to select a layer. While a gesture runs, the last rendered image is moved and
//! scaled (cheap); 120 ms after it stops, the view is rendered sharp on a background thread.
//!
//! Two ways to draw the page:
//! - A (default): the visible area rasterized with resvg at the screen's density
//!   (`cx.scale_factor()`), shown with `picture_data`;
//! - B (`BOTGMA_SPIKE_RENDER=svg`): the whole page given to Prism's `svg()`, drawn as vectors
//!   by the platform (Core Graphics on macOS), no raster of ours. Like A, a gesture only moves
//!   and scales what is shown; 120 ms after it stops, the drawing is laid out again at the new
//!   zoom. It lives in its own entity, so the parent's renders during a gesture reuse it
//!   instead of parsing the markup again (`svg()` takes markup only).
//! - B0 (`BOTGMA_SPIKE_RENDER=svg-every-frame`): `svg()` placed and sized by the camera in
//!   every render: parse, encode and redraw on each frame.
//!
//! `BOTGMA_SPIKE_PROJECT` (default kwitzy) and `BOTGMA_SPIKE_PAGE` (default Mobile).
//! `BOTGMA_SPIKE_STILL=1`: go to the first screen at 100 % and stay there (window captures).
//! `BOTGMA_SPIKE_ONE_SCREEN=1` (variant B): draw only the page's first screen.

use botgma_prism_spike::{Hit, Scene, open_store, scene};
use prism::prelude::*;
use prism::{ClickEvent, DragEvent, DragPhase, MagnifyEvent, WheelEvent, picture_data, svg};
use std::sync::Arc;
use std::time::{Duration, Instant};

const SETTLE: Duration = Duration::from_millis(120);

#[derive(Clone, Copy, PartialEq)]
enum Draw {
    Raster,
    Svg,
    SvgEveryFrame,
}

fn draw_mode() -> Draw {
    match std::env::var("BOTGMA_SPIKE_RENDER").as_deref() {
        Ok("svg") => Draw::Svg,
        Ok("svg-every-frame") => Draw::SvgEveryFrame,
        _ => Draw::Raster,
    }
}

fn native_svg() -> bool {
    draw_mode() != Draw::Raster
}

/// Variant B's drawing: rendered (parsed) only when the zoom it is laid out at changes.
struct SvgLayer {
    markup: Arc<String>,
    width: f32,
    renders: u32,
}

impl Render for SvgLayer {
    fn render(&mut self, _cx: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        svg(self.markup.as_str()).w(self.width)
    }
}

struct Shot {
    png: Arc<Vec<u8>>,
    cam: (f32, f32),
    zoom: f32,
    view: (f32, f32),
}

struct Viewer {
    scene: Option<Arc<Scene>>,
    status: String,
    cam: (f32, f32),
    zoom: f32,
    shot: Option<Shot>,
    generation: u64,
    drag_from: Option<(f32, f32)>,
    selected: Option<Hit>,
    last_render: String,
    /// render() calls since the last sharp render, and the time spent building them.
    frames: (u32, Duration),
    /// render() calls of the running autoplay phase: count, total and slowest build time.
    phase_frames: (u32, Duration, Duration),
    /// Variant B: the drawing, and the camera it is laid out for.
    layer: Option<Entity<SvgLayer>>,
    laid: ((f32, f32), f32),
}

impl Viewer {
    fn load(cx: &mut Context<Self>) {
        let project = std::env::var("BOTGMA_SPIKE_PROJECT").unwrap_or_else(|_| "kwitzy".into());
        let page = std::env::var("BOTGMA_SPIKE_PAGE").unwrap_or_else(|_| "Mobile".into());
        cx.spawn(async move |this, cx| {
            let t = Instant::now();
            let loaded = cx
                .background(move || -> Result<(Scene, Vec<prism::FontFace>), String> {
                    let store = open_store();
                    let p = store.load(&project)?;
                    let idx = p.page_index(Some(&page))?;
                    let mut s = scene(&store, &p, idx)?;
                    if std::env::var_os("BOTGMA_SPIKE_ONE_SCREEN").is_some() {
                        // Only the first screen: what drawing one screen costs (for culling).
                        let id = s.hits.iter().find(|h| h.depth == 2).map(|h| h.id.clone()).ok_or("no screen")?;
                        let r = botgma_core::render::node(&store, &p, &id, botgma_core::svg::Mode::Raster, None)?;
                        eprintln!("[spike] one screen: {id}, {} KB of SVG", r.svg.len() / 1024);
                        s.bounds = r.bounds;
                        s.markup = Arc::new(r.svg);
                    }
                    if native_svg() {
                        // What svg() does on every render(): parse the markup, encode the
                        // drawing for the backend. And what it does not draw.
                        let t = Instant::now();
                        let parsed = prism::svg::parse(&s.markup).ok_or("svg(): no <svg>")?;
                        let parse = t.elapsed();
                        let t = Instant::now();
                        let encoded = parsed.drawing.encode();
                        eprintln!(
                            "[spike] svg(): parse {:.0} ms, encode {:.0} ms ({} KB sent to the backend), {} items; not drawn: {}",
                            parse.as_secs_f64() * 1e3,
                            t.elapsed().as_secs_f64() * 1e3,
                            encoded.len() / 1024,
                            parsed.drawing.items.len(),
                            if parsed.skipped.is_empty() { "nothing".to_string() } else { parsed.skipped.join(", ") }
                        );
                    }
                    // svg() draws text with the platform's fonts: register the maquettes' own
                    // (`BOTGMA_SPIKE_NO_FONTS=1` leaves them out, to compare).
                    let fonts = if native_svg() && std::env::var_os("BOTGMA_SPIKE_NO_FONTS").is_none() {
                        maquette_fonts(&store)
                    } else {
                        vec![]
                    };
                    Ok((s, fonts))
                })
                .await;
            let ms = t.elapsed().as_millis();
            cx.update_entity(&this, |v, cx| {
                match loaded {
                    Ok((s, fonts)) => {
                        let n = fonts.len();
                        for f in fonts {
                            cx.load_font(f);
                        }
                        if n > 0 {
                            eprintln!("[spike] {n} maquette fonts registered");
                        }
                        v.status = format!(
                            "{} layers · layout {} ms · parse {} ms · load {ms} ms",
                            s.hits.len(),
                            s.layout_time.as_millis(),
                            s.parse_time.as_millis()
                        );
                        let view = cx.viewport();
                        let (bx, by, bw, bh) = s.bounds;
                        v.zoom = (view.0 / bw).min(view.1 / bh).min(1.0);
                        v.cam = (bx, by);
                        if draw_mode() == Draw::Svg {
                            let (markup, width) = (s.markup.clone(), bw * v.zoom);
                            v.layer = Some(cx.new_entity(|_| SvgLayer { markup, width, renders: 0 }));
                            v.laid = (v.cam, v.zoom);
                        }
                        v.scene = Some(Arc::new(s));
                    }
                    Err(e) => v.status = format!("cannot load: {e}"),
                }
                v.schedule(cx, Duration::ZERO);
                if std::env::var_os("BOTGMA_SPIKE_AUTOPLAY").is_some() {
                    Viewer::autoplay(cx);
                }
            });
        });
    }

    /// Replays gestures through the same code as the real handlers, one step per 16 ms (a
    /// 60 Hz trackpad), and reports how late the steps ran: a busy UI thread delays them.
    fn autoplay(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.sleep(Duration::from_millis(800)).await;
            let rounds: u32 = std::env::var("BOTGMA_SPIKE_ROUNDS").ok().and_then(|s| s.parse().ok()).unwrap_or(3);
            let still = std::env::var_os("BOTGMA_SPIKE_STILL").is_some();
            for round in 0..if still { 1 } else { rounds } {
                // Each round starts on a screen at 100 % (a different screen each round), so
                // every sharp render shows real content.
                cx.update_entity(&this, |v, cx| {
                    let view = cx.viewport();
                    let screens: Vec<_> = v.scene.as_ref().map(|s| s.hits.iter().filter(|h| h.depth == 2).cloned().collect()).unwrap_or_default();
                    if let Some(h) = screens.get(round as usize % screens.len().max(1)) {
                        v.zoom = 1.0;
                        v.cam = (h.rect.0 + h.rect.2 / 2.0 - view.0 / 2.0, h.rect.1 + 200.0 - view.1 / 2.0);
                    }
                    v.schedule(cx, Duration::ZERO);
                });
                cx.sleep(Duration::from_millis(700)).await;
                if still {
                    eprintln!("[spike] still on the first screen at 100 %");
                    return;
                }
                for (phase, steps) in [("pan right", 60), ("pan left", 60), ("zoom in", 40), ("zoom out", 40), ("zoom out", 40), ("zoom in", 40)] {
                    let mut gaps = Vec::with_capacity(steps);
                    cx.update_entity(&this, |v, _| v.phase_frames = Default::default());
                    let mut last = Instant::now();
                    for _ in 0..steps {
                        cx.sleep(Duration::from_millis(16)).await;
                        gaps.push(last.elapsed());
                        last = Instant::now();
                        cx.update_entity(&this, |v, cx| {
                            let view = cx.viewport();
                            let at = (view.0 / 2.0, view.1 / 2.0);
                            match phase {
                                "pan right" => { v.cam.0 += 6.0 / v.zoom; v.cam.1 += 2.0 / v.zoom; }
                                "pan left" => { v.cam.0 -= 6.0 / v.zoom; v.cam.1 -= 2.0 / v.zoom; }
                                "zoom in" => v.zoom_at(1.035, at),
                                _ => v.zoom_at(1.0 / 1.035, at),
                            }
                            v.schedule(cx, SETTLE);
                            cx.notify();
                        });
                    }
                    gaps.sort();
                    let ms = |d: Duration| d.as_secs_f64() * 1e3;
                    let mean = ms(gaps.iter().sum::<Duration>()) / steps as f64;
                    let (n, built, slowest) = cx.update_entity(&this, |v, _| v.phase_frames).unwrap_or_default();
                    eprintln!("[spike] round {round} {phase}: {steps} steps every 16 ms → mean {mean:.1} ms, p95 {:.1} ms, worst {:.1} ms; {n} render() {:.1} ms each, slowest {:.1} ms",
                        ms(gaps[steps * 95 / 100]), ms(gaps[steps - 1]), ms(built) / n.max(1) as f64, ms(slowest));
                    cx.sleep(Duration::from_millis(700)).await; // let the sharp render land
                }
            }
            cx.update_entity(&this, |v, cx| {
                let view = cx.viewport();
                let e = ClickEvent { position: Some(prism::Point { x: view.0 / 3.0, y: view.1 / 3.0 }), ..Default::default() };
                v.on_click(&e, cx);
                cx.notify();
            });
            eprintln!("[spike] autoplay done");
        });
    }

    /// Render sharp once the view has not moved for `after`.
    fn schedule(&mut self, cx: &mut Context<Self>, after: Duration) {
        if draw_mode() == Draw::SvgEveryFrame {
            // The platform draws the vectors at every frame: nothing to render here.
            return;
        }
        if draw_mode() == Draw::Svg {
            self.generation += 1;
            let generation = self.generation;
            cx.spawn(async move |this, cx| {
                cx.sleep(after).await;
                let laid = cx.update_entity(&this, |v, cx| {
                    if v.generation != generation {
                        return false;
                    }
                    let (Some(layer), Some(scene)) = (v.layer, v.scene.clone()) else { return false };
                    v.laid = (v.cam, v.zoom);
                    let width = scene.bounds.2 * v.zoom;
                    layer.update(cx, |l, cx| {
                        l.width = width;
                        cx.notify();
                    });
                    cx.notify();
                    true
                });
                if laid != Some(true) {
                    return;
                }
                // The new layout is parsed, encoded and drawn on the main thread: a 4 ms tick
                // sees how long it stays busy.
                let mut stall = Duration::ZERO;
                let mut last = Instant::now();
                for _ in 0..150 {
                    cx.sleep(Duration::from_millis(4)).await;
                    stall = stall.max(last.elapsed());
                    last = Instant::now();
                }
                cx.update_entity(&this, |v, cx| {
                    let n = v.layer.as_ref().map(|l| l.read(cx).renders).unwrap_or(0);
                    v.last_render = format!("zoom {:.0} % · laid out again, main thread busy up to {:.0} ms · {n} layer renders", v.zoom * 100.0, stall.as_secs_f64() * 1e3);
                    eprintln!("[spike] {}", v.last_render);
                });
            });
            return;
        }
        self.generation += 1;
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            cx.sleep(after).await;
            let Some(job) = cx.update_entity(&this, |v, cx| {
                (v.generation == generation).then(|| (v.scene.clone(), v.cam, v.zoom, cx.viewport(), cx.scale_factor()))
            }).flatten() else { return };
            let (Some(scene), cam, zoom, view, dpr) = job else { return };
            let t = Instant::now();
            let png = cx
                .background(move || -> Result<(Vec<u8>, f64, f64), String> {
                    let t = Instant::now();
                    let pix = scene.raster(cam, zoom, dpr, view)?;
                    let raster = t.elapsed().as_secs_f64() * 1e3;
                    let t = Instant::now();
                    let png = pix.encode_png().map_err(|e| e.to_string())?;
                    Ok((png, raster, t.elapsed().as_secs_f64() * 1e3))
                })
                .await;
            let total = t.elapsed().as_secs_f64() * 1e3;
            cx.update_entity(&this, |v, _| match png {
                Ok((png, raster, encode)) => {
                    let (n, spent) = std::mem::take(&mut v.frames);
                    v.last_render = format!("zoom {:.0} % · {dpr}× · raster {raster:.0} ms · png {encode:.0} ms ({} KB) · round trip {total:.0} ms · {n} frames before, {:.2} ms each to build",
                        zoom * 100.0, png.len() / 1024, spent.as_secs_f64() * 1e3 / n.max(1) as f64);
                    eprintln!("[spike] {}", v.last_render);
                    v.shot = Some(Shot { png: Arc::new(png), cam, zoom, view });
                }
                Err(e) => v.last_render = format!("render failed: {e}"),
            });
        });
    }

    fn zoom_at(&mut self, factor: f32, at: (f32, f32)) {
        let z = (self.zoom * factor).clamp(0.02, 64.0);
        // Keep the page point under the pointer in place.
        self.cam.0 += at.0 / self.zoom - at.0 / z;
        self.cam.1 += at.1 / self.zoom - at.1 / z;
        self.zoom = z;
    }

    fn on_wheel(&mut self, e: &WheelEvent, cx: &mut Context<Self>) {
        if e.modifiers.meta || e.modifiers.control {
            self.zoom_at((-e.delta.y / 200.0).exp(), (e.position.x, e.position.y));
        } else {
            self.cam.0 += e.delta.x / self.zoom;
            self.cam.1 += e.delta.y / self.zoom;
        }
        self.schedule(cx, SETTLE);
    }

    fn on_magnify(&mut self, e: &MagnifyEvent, cx: &mut Context<Self>) {
        self.zoom_at(e.scale, (e.position.x, e.position.y));
        self.schedule(cx, SETTLE);
    }

    fn on_drag(&mut self, e: &DragEvent, cx: &mut Context<Self>) {
        let start = *self.drag_from.get_or_insert(self.cam);
        self.cam = (
            start.0 - e.translation.x / self.zoom,
            start.1 - e.translation.y / self.zoom,
        );
        if matches!(e.phase, DragPhase::End | DragPhase::Cancel) {
            self.drag_from = None;
        }
        self.schedule(cx, SETTLE);
    }

    fn on_click(&mut self, e: &ClickEvent, _cx: &mut Context<Self>) {
        let (Some(scene), Some(p)) = (&self.scene, e.position) else {
            return;
        };
        let page = (self.cam.0 + p.x / self.zoom, self.cam.1 + p.y / self.zoom);
        self.selected = scene.hit(page.0, page.1).cloned();
        eprintln!(
            "[spike] click at page {page:?} -> {:?}",
            self.selected.as_ref().map(|h| (&h.name, &h.id, h.rect))
        );
    }
}

/// The maquettes' font files (`Inter-600.ttf`, `Inter-400i.ttf`: family, weight, italic).
fn maquette_fonts(store: &botgma_core::store::Store) -> Vec<prism::FontFace> {
    let mut out = vec![];
    for dir in store.font_dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let path = e.path();
            let ext = path.extension().and_then(|x| x.to_str()).unwrap_or_default().to_ascii_lowercase();
            if !["ttf", "otf", "ttc"].contains(&ext.as_str()) {
                continue;
            }
            let stem = path.file_stem().and_then(|x| x.to_str()).unwrap_or_default();
            let (family, style) = stem.rsplit_once('-').unwrap_or((stem, "400"));
            let italic = style.ends_with('i');
            let weight = style.trim_end_matches('i').parse().unwrap_or(400);
            let Ok(bytes) = std::fs::read(&path) else { continue };
            let face = prism::FontFace::bytes(family, bytes).weight(weight);
            out.push(if italic { face.italic() } else { face });
        }
    }
    out
}

impl Render for Viewer {
    fn render(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let started = Instant::now();
        let view = cx.viewport();
        let mut canvas = div()
            .size_full()
            .clip()
            .bg(rgb(0xe8e9ea))
            .on_wheel(cx.listener(Self::on_wheel))
            .on_magnify(cx.listener(Self::on_magnify))
            .on_drag(cx.listener(Self::on_drag))
            .on_click(cx.listener(Self::on_click));
        // BOTGMA_SPIKE_NO_PICTURE: same renders, not shown (to tell Prism's memory from ours).
        if let (Some(scene), Some(layer)) = (self.scene.as_ref(), self.layer.as_ref()) {
            // Laid out for `laid`, moved and scaled to the camera like a shot.
            let ((lx, ly), lz) = self.laid;
            let k = self.zoom / lz;
            let (cx0, cy0) = (view.0 / 2.0, view.1 / 2.0);
            let tx = (lx - self.cam.0) * self.zoom + (k - 1.0) * cx0;
            let ty = (ly - self.cam.1) * self.zoom + (k - 1.0) * cy0;
            let (bx, by, _, _) = scene.bounds;
            canvas = canvas.child(
                div()
                    .absolute()
                    .left(0.)
                    .top(0.)
                    .w(view.0)
                    .h(view.1)
                    .offset(tx, ty)
                    .scale(k)
                    .child(
                        div()
                            .absolute()
                            .left((bx - lx) * lz)
                            .top((by - ly) * lz)
                            .child(*layer),
                    ),
            );
        } else if let Some(scene) = self.scene.as_ref().filter(|_| native_svg()) {
            // The whole page, placed and sized by the camera: the platform redraws its vectors
            // at the new size on every frame, and clips what is outside the view.
            let (bx, by, bw, _) = scene.bounds;
            canvas = canvas.child(
                svg(scene.markup.as_str())
                    .absolute()
                    .left((bx - self.cam.0) * self.zoom)
                    .top((by - self.cam.1) * self.zoom)
                    .w(bw * self.zoom),
            );
        } else if let Some(shot) = self
            .shot
            .as_ref()
            .filter(|_| std::env::var_os("BOTGMA_SPIKE_NO_PICTURE").is_none())
        {
            // The shot drawn where the camera now puts it: scaled by k around the top-left,
            // written as Prism's scale-around-center plus an offset.
            let k = self.zoom / shot.zoom;
            let (cx0, cy0) = (shot.view.0 / 2.0, shot.view.1 / 2.0);
            let tx = (shot.cam.0 - self.cam.0) * self.zoom + (k - 1.0) * cx0;
            let ty = (shot.cam.1 - self.cam.1) * self.zoom + (k - 1.0) * cy0;
            canvas = canvas.child(
                picture_data(shot.png.as_slice(), "image/png")
                    .absolute()
                    .left(0.)
                    .top(0.)
                    .w(shot.view.0)
                    .h(shot.view.1)
                    .offset(tx, ty)
                    .scale(k),
            );
        }
        if let Some(h) = &self.selected {
            let (x, y) = (
                (h.rect.0 - self.cam.0) * self.zoom,
                (h.rect.1 - self.cam.1) * self.zoom,
            );
            canvas = canvas.child(
                div()
                    .absolute()
                    .left(x)
                    .top(y)
                    .w(h.rect.2 * self.zoom)
                    .h(h.rect.3 * self.zoom)
                    .border(2.)
                    .border_color(rgb(0x0d99ff)),
            );
        }
        let selected = self
            .selected
            .as_ref()
            .map(|h| format!("selected: {} ({})", h.name, h.id))
            .unwrap_or_default();
        let canvas = canvas.child(
            div()
                .absolute()
                .left(12.)
                .top(12.)
                .p(8.)
                .gap(2.)
                .bg(rgba(0xffffff, 0.85))
                .child(text(self.status.clone()).text_size(11.))
                .child(text(self.last_render.clone()).text_size(11.))
                .child(
                    text(format!("view {:.0}×{:.0} pt · {selected}", view.0, view.1))
                        .text_size(11.),
                ),
        );
        let built = started.elapsed();
        self.frames.0 += 1;
        self.frames.1 += built;
        self.phase_frames.0 += 1;
        self.phase_frames.1 += built;
        self.phase_frames.2 = self.phase_frames.2.max(built);
        canvas
    }
}

fn main() {
    prism::Application::new()
        .title("Botgma on Prism (spike)")
        .size(1440., 900.)
        .run(|cx| {
            cx.new_entity(|cx| {
                Viewer::load(cx);
                Viewer {
                    scene: None,
                    status: "loading…".into(),
                    cam: (0., 0.),
                    zoom: 1.,
                    shot: None,
                    generation: 0,
                    drag_from: None,
                    selected: None,
                    last_render: String::new(),
                    frames: (0, Duration::ZERO),
                    phase_frames: Default::default(),
                    layer: None,
                    laid: ((0., 0.), 1.),
                }
            })
        });
}
