//! A native Botgma viewer on Prism: one page of a maquette, pan (wheel, drag), zoom (⌘ + wheel,
//! pinch), click to select a layer. While a gesture runs, the last rendered image is moved and
//! scaled (cheap); 120 ms after it stops, the view is rendered sharp on a background thread.
//!
//! `BOTGMA_SPIKE_PROJECT` (default kwitzy) and `BOTGMA_SPIKE_PAGE` (default Mobile).

use botgma_prism_spike::{Hit, Scene, open_store, scene};
use prism::prelude::*;
use prism::{ClickEvent, DragEvent, DragPhase, MagnifyEvent, WheelEvent, picture_data};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Pixels per point: Prism exposes no backing scale factor, so a Retina screen is assumed.
const DPR: f32 = 2.0;
const SETTLE: Duration = Duration::from_millis(120);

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
}

impl Viewer {
    fn load(cx: &mut Context<Self>) {
        let project = std::env::var("BOTGMA_SPIKE_PROJECT").unwrap_or_else(|_| "kwitzy".into());
        let page = std::env::var("BOTGMA_SPIKE_PAGE").unwrap_or_else(|_| "Mobile".into());
        cx.spawn(async move |this, cx| {
            let t = Instant::now();
            let loaded = cx
                .background(move || -> Result<Scene, String> {
                    let store = open_store();
                    let p = store.load(&project)?;
                    let idx = p.page_index(Some(&page))?;
                    scene(&store, &p, idx)
                })
                .await;
            let ms = t.elapsed().as_millis();
            cx.update_entity(&this, |v, cx| {
                match loaded {
                    Ok(s) => {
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
            for round in 0..rounds {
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
                for (phase, steps) in [("pan right", 60), ("pan left", 60), ("zoom in", 40), ("zoom out", 40), ("zoom out", 40), ("zoom in", 40)] {
                    let (mut worst, mut sum) = (Duration::ZERO, Duration::ZERO);
                    let mut last = Instant::now();
                    for _ in 0..steps {
                        cx.sleep(Duration::from_millis(16)).await;
                        let gap = last.elapsed();
                        last = Instant::now();
                        (worst, sum) = (worst.max(gap), sum + gap);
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
                    eprintln!("[spike] round {round} {phase}: {steps} steps every 16 ms → mean {:.1} ms, worst {:.1} ms",
                        sum.as_secs_f64() * 1e3 / steps as f64, worst.as_secs_f64() * 1e3);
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
        self.generation += 1;
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            cx.sleep(after).await;
            let Some(job) = cx.update_entity(&this, |v, cx| {
                (v.generation == generation).then(|| (v.scene.clone(), v.cam, v.zoom, cx.viewport()))
            }).flatten() else { return };
            let (Some(scene), cam, zoom, view) = job else { return };
            let t = Instant::now();
            let png = cx
                .background(move || -> Result<(Vec<u8>, f64, f64), String> {
                    let t = Instant::now();
                    let pix = scene.raster(cam, zoom, DPR, view)?;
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
                    v.last_render = format!("zoom {:.0} % · raster {raster:.0} ms · png {encode:.0} ms ({} KB) · round trip {total:.0} ms · {n} frames before, {:.2} ms each to build",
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
        if let Some(shot) = self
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
        self.frames.0 += 1;
        self.frames.1 += started.elapsed();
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
                }
            })
        });
}
