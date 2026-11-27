//! `cargo run --release --bin bench -- <project>`: per page, layout + parse once, then the cost
//! of one view refresh (raster + PNG encode) at "fit" and at 100 %, for a 1440×900 pt Retina view.
use botgma_prism_spike::{open_store, scene};
use std::time::Instant;

fn main() {
    let project = std::env::args().nth(1).unwrap_or_else(|| "kwitzy".into());
    let store = open_store();
    let p = store.load(&project).expect("project");
    let view = (1440.0f32, 900.0f32);
    println!(
        "page | layers | svg KB | layout+emit ms | parse ms | zoom | raster ms | png ms | png KB"
    );
    for (i, page) in p.pages.iter().enumerate() {
        let s = match scene(&store, &p, i) {
            Ok(s) => s,
            Err(e) => {
                println!("{}: {e}", page.name);
                continue;
            }
        };
        let (bx, by, bw, bh) = s.bounds;
        let fit = (view.0 / bw).min(view.1 / bh).min(1.0);
        // A screen: the first layer two levels down (screens in sections), else one level down.
        let screen = s
            .hits
            .iter()
            .find(|h| h.depth == 2)
            .or_else(|| s.hits.iter().find(|h| h.depth == 1));
        let (sx, sy) = screen
            .map(|h| (h.rect.0 + h.rect.2 / 2.0, h.rect.1 + h.rect.3 / 3.0))
            .unwrap_or((bx + bw / 2.0, by + bh / 2.0));
        let at = |z: f32| (sx - view.0 / z / 2.0, sy - view.1 / z / 2.0);
        for (label, zoom, cam) in [
            ("fit", fit, (bx, by)),
            ("100%", 1.0, at(1.0)),
            ("200%", 2.0, at(2.0)),
            ("400%", 4.0, at(4.0)),
        ] {
            let mut best = (f64::MAX, f64::MAX, 0usize);
            for _ in 0..3 {
                let t = Instant::now();
                let pix = s.raster(cam, zoom, 2.0, view).unwrap();
                let r = t.elapsed().as_secs_f64() * 1e3;
                let t = Instant::now();
                let png = pix.encode_png().unwrap();
                let e = t.elapsed().as_secs_f64() * 1e3;
                if r + e < best.0 + best.1 {
                    best = (r, e, png.len());
                }
            }
            println!(
                "{} | {} | {} | {:.0} | {:.0} | {label} {:.0}% | {:.0} | {:.0} | {}",
                page.name,
                s.hits.len(),
                s.svg_len / 1024,
                s.layout_time.as_secs_f64() * 1e3,
                s.parse_time.as_secs_f64() * 1e3,
                zoom * 100.0,
                best.0,
                best.1,
                best.2 / 1024
            );
        }
    }
}
