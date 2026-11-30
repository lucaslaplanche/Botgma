//! What the spike measures: lay out a page once, parse its SVG once, then rasterize only the
//! visible part of it at the current zoom (what a native viewer would do on each "commit").

use botgma_core::layout;
use botgma_core::render;
use botgma_core::store::{Project, Store};
use botgma_core::svg::Mode;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;
use std::time::{Duration, Instant};

/// A top-level layer's box, in page coordinates, for hit-testing a click.
#[derive(Clone, Debug)]
pub struct Hit {
    pub id: String,
    pub name: String,
    pub depth: usize,
    pub rect: (f32, f32, f32, f32),
}

pub struct Scene {
    pub tree: usvg::Tree,
    /// The SVG's viewBox origin and size, in page coordinates.
    pub bounds: (f32, f32, f32, f32),
    pub hits: Vec<Hit>,
    pub layout_time: Duration,
    pub parse_time: Duration,
    pub svg_len: usize,
    /// The page's SVG markup, for Prism's native `svg()` (variant B).
    pub markup: std::sync::Arc<String>,
}

pub fn open_store() -> Store {
    let store = Store::open(botgma_core::data_dir());
    botgma_core::text::init(&store.font_dirs());
    store
}

pub fn scene(store: &Store, p: &Project, page_idx: usize) -> Result<Scene, String> {
    let t = Instant::now();
    let (rendered, _frames) = render::page_view(store, p, page_idx, Mode::Raster, 40.0, true);
    let ctx = render::ctx(store, p);
    let generated = layout::generated_nodes(p, page_idx);
    let nodes = generated.as_deref().unwrap_or(&p.pages[page_idx].children);
    let root = layout::page_root_from(p, page_idx, &ctx, nodes);
    let laid = layout::layout_page(&root, &ctx);
    let mut hits = vec![];
    collect(&laid, 0.0, 0.0, 0, &mut hits);
    let layout_time = t.elapsed();

    let t = Instant::now();
    let opts = usvg::Options {
        font_family: botgma_core::text::DEFAULT_FONT.to_string(),
        fontdb: botgma_core::text::db(),
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(&rendered.svg, &opts).map_err(|e| e.to_string())?;
    Ok(Scene {
        tree,
        bounds: rendered.bounds,
        hits,
        layout_time,
        parse_time: t.elapsed(),
        svg_len: rendered.svg.len(),
        markup: std::sync::Arc::new(rendered.svg),
    })
}

// Children are positioned relative to their parent; depth 0 is the page root (skipped).
fn collect(l: &layout::Laid, ox: f32, oy: f32, depth: usize, out: &mut Vec<Hit>) {
    let (x, y) = (ox + l.x, oy + l.y);
    if depth > 0 && l.n.visible() {
        out.push(Hit {
            id: l.n.id.clone(),
            name: l.n.name().to_string(),
            depth,
            rect: (x, y, l.w, l.h),
        });
    }
    for c in l.children.iter() {
        collect(c, x, y, depth + 1, out);
    }
}

impl Scene {
    /// The deepest visible layer under a point (page coordinates).
    pub fn hit(&self, px: f32, py: f32) -> Option<&Hit> {
        self.hits
            .iter()
            .filter(|h| {
                px >= h.rect.0
                    && py >= h.rect.1
                    && px <= h.rect.0 + h.rect.2
                    && py <= h.rect.1 + h.rect.3
            })
            .max_by_key(|h| h.depth)
    }

    /// Rasterize the view: `cam` is the page point at the view's top-left, `zoom` points per
    /// page unit, `dpr` pixels per point, `view` the view size in points.
    pub fn raster(
        &self,
        cam: (f32, f32),
        zoom: f32,
        dpr: f32,
        view: (f32, f32),
    ) -> Result<Pixmap, String> {
        let (w, h) = ((view.0 * dpr).ceil() as u32, (view.1 * dpr).ceil() as u32);
        let mut pix = Pixmap::new(w.max(1), h.max(1)).ok_or("cannot allocate the view")?;
        pix.fill(resvg::tiny_skia::Color::from_rgba8(0xe8, 0xe9, 0xea, 0xff));
        let k = zoom * dpr;
        // The tree is in viewBox coordinates: page point = tree point + viewBox origin.
        let tx = (self.bounds.0 - cam.0) * k;
        let ty = (self.bounds.1 - cam.1) * k;
        let camera = Transform::from_row(k, 0.0, 0.0, k, tx, ty);
        let mut target = pix.as_mut();
        render_visible(
            self.tree.root(),
            camera,
            camera,
            (w as f32, h as f32),
            &mut target,
        );
        Ok(pix)
    }
}

/// Like `resvg::render`, but skips the layers outside the view, and descends into groups that
/// can be drawn child by child (no clip, mask, filter, opacity) so a partly visible section
/// only draws its visible screens. `parent` is the transform the group's children are drawn
/// with; `camera` maps the tree's absolute coordinates to pixels.
fn render_visible(
    group: &usvg::Group,
    parent: Transform,
    camera: Transform,
    view: (f32, f32),
    target: &mut resvg::tiny_skia::PixmapMut,
) {
    for node in group.children() {
        let Some(bbox) = node.abs_layer_bounding_box() else {
            continue;
        };
        let Some(px) = bbox.transform(camera) else {
            continue;
        };
        if px.right() < 0.0 || px.bottom() < 0.0 || px.left() > view.0 || px.top() > view.1 {
            continue;
        }
        match node {
            usvg::Node::Group(g) if !g.should_isolate() => {
                render_visible(g, parent.pre_concat(g.transform()), camera, view, target);
            }
            _ => {
                // render_node draws the node at its own bounding box's origin: undo that shift.
                resvg::render_node(node, parent.pre_translate(bbox.x(), bbox.y()), target);
            }
        }
    }
}
