//! `cargo run --release --bin leak`: 60 view renders of the Mobile page in a plain process
//! (no Prism), printing the resident memory every 10, to tell the renderer's memory from Prism's.
use botgma_prism_spike::{open_store, scene};

fn rss_mb() -> u64 {
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<u64>()
        .unwrap_or(0)
        / 1024
}

fn main() {
    let store = open_store();
    let p = store.load("kwitzy").expect("project");
    let s = scene(&store, &p, p.page_index(Some("Mobile")).unwrap()).unwrap();
    let screens: Vec<_> = s.hits.iter().filter(|h| h.depth == 2).collect();
    println!("start: {} MB", rss_mb());
    for i in 0..60 {
        let h = screens[i % screens.len()];
        let zoom = [1.0, 2.0, 0.5][i % 3];
        let png = s
            .raster((h.rect.0, h.rect.1), zoom, 2.0, (1440.0, 900.0))
            .unwrap()
            .encode_png()
            .unwrap();
        std::hint::black_box(png);
        if i % 10 == 9 {
            println!("after {} renders: {} MB", i + 1, rss_mb());
        }
    }
}
