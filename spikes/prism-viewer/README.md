# Spike: Botgma's viewer on PrismSDK

Can the desktop app's viewer (today `viewer.html` in a Tauri web view) be a native
[Prism](https://prismsdk.dev) view? Measured on Prism 0.6.0 (2026-11-27), then again on **0.7.1**
(2026-11-30), which fixed most of what 0.6.0 lacked ([#343](https://github.com/0xtlt/prismsdk/issues/343)).
Not meant to be merged: a standalone crate (own workspace and lockfile) that only reads
`botgma-core` (this branch's, the one of the 0.6.0 measurements, so both runs compare).

Three ways to show a page:

- **A. Native, raster**: a page is laid out once and its SVG parsed once (usvg). Each "sharp"
  render rasterizes only the layers in view (resvg, at the screen's density, `cx.scale_factor()`)
  on a background thread and shows the PNG with `picture_data`. During a gesture, the last
  image is moved and scaled (`offset` + `scale`), like `apply()` / `commit()` in `viewer.html`.
  A click is hit-tested against the layout boxes.
- **B. Native, vectors** (0.7.1): the page's SVG given to Prism's `svg()`, drawn by the
  platform (Core Graphics and Core Text on macOS). The drawing lives in its own entity, laid out
  again only 120 ms after a gesture; during it, a container is moved and scaled. (B0: `svg()`
  placed and sized by the camera on every frame.)
- **Hybrid**: Botgma's own `viewer.html` in Prism's `web_view`, served from Rust through
  `web_scheme("app")` (0.7.1; a 127.0.0.1 server in 0.6.0); `hybrid-shim.js` stands in for
  `window.__TAURI__` (commands, live events) over Prism's web messages.

## Run

```sh
cargo run --release --bin bench               # render times per page (no window)
cargo run --release --bin leak                # renderer memory without Prism
cargo build --release && ./target/release/botgma-prism-spike   # A
BOTGMA_SPIKE_RENDER=svg ./target/release/botgma-prism-spike    # B (svg-every-frame: B0)
cargo build --release --bin hybrid && ./target/release/hybrid  # hybrid
```

`prism run macos --release` (CLI) works too. Environment: `BOTGMA_SPIKE_PROJECT` (kwitzy),
`BOTGMA_SPIKE_PAGE` (Mobile), `BOTGMA_SPIKE_AUTOPLAY=1` (replays pans and zooms at 60 Hz and logs
timings, `BOTGMA_SPIKE_ROUNDS`), `BOTGMA_SPIKE_NO_PICTURE=1` (A: renders without showing them),
`BOTGMA_SPIKE_STILL=1` (first screen at 100 %, for captures), `BOTGMA_SPIKE_ONE_SCREEN=1` (B:
only the first screen), `BOTGMA_SPIKE_NO_FONTS=1` (B: without the maquettes' fonts).

## Results

MacBook (Apple silicon, Retina, scale factor 2), release builds, kwitzy maquette, Mobile page:
4,120 layers, 1.5 MB of SVG. A gesture step is a 16 ms timer on the main thread: a step that
comes late means the main thread was busy (drawing included).

| | 0.6.0 (2026-11-27) | 0.7.1 (2026-11-30) |
|---|---|---|
| A: load (layout + SVG, parse) | 264 ms | 259 ms |
| A: sharp render of a 1440×900 pt view | 62–759 ms, median 135 ms (57) | 54–783 ms, median 160 ms (71) |
| A: gestures | 60 Hz, worst 28 ms | 60 Hz, p95 ≤ 18.4 ms, worst 23.7 ms; `render()` 1.7 ms |
| A: memory, renders shown | 2.1 GB after 57 renders, linear (leak) | 520–1,020 MB, no growth (756 MB after 71) |
| A: memory, renders not shown | 721 MB after 22 | 440–790 MB |
| B0: `svg()` every frame | (no `svg()` for such documents) | 9–14 fps: steps 71–115 ms, p95 476–551 ms; `render()` 26 ms |
| B: pan | | 60 Hz, p95 17 ms |
| B: zoom | | ~2 fps: steps 470–490 ms (270 ms zooming in from far) |
| B: laid out again after a gesture | | main thread busy 495–595 ms (31–51 ms when the zoom did not change) |
| B: one screen only (2 items, 7 KB) | | 60 Hz pan and zoom in, 76 ms steps zooming out; laid out in 5–21 ms |
| B: memory | | 380–610 MB, stable (same numbers with and without the maquettes' fonts) |
| Hybrid: page shown | 229 ms after the script starts | 229 ms; `/api/page` (1.6 MB) built in 61–65 ms |
| Hybrid: gestures | p95 17–19 ms (25–33 zooming out), one 50–80 ms frame per gesture | p95 18 ms (24–31 zooming out), one 68–93 ms frame per gesture |
| Hybrid: messages (1.6 MB JSON) | 33–36 ms to the page, 46 ms back | 28–31 ms to the page, 45 ms back |
| Hybrid: memory | app ~148 MB + WebContent ~159 MB | app 151 MB, stable; WebContent ~160 MB (every WebContent process of the Mac) |

What 0.7.1 changed for each:

- **A** works: the picture leak is gone (Prism keeps the pictures on screen and an LRU of 64 MB of
  the others: ~100–250 MB over the renderer's own), no flash between two images, and the density
  comes from `cx.scale_factor()`. What remains is ours: a sharp image takes 160 ms (median) to
  replace the scaled one, and the resvg renderer holds 0.4–0.8 GB.
- **B** is not usable for a whole page. `svg()` draws everything it was given, on the main
  thread: each new zoom (every frame of a zoom gesture, since scaling the container redraws the
  vectors) costs ~0.5 s for 4,120 layers. `svg()` also takes markup only, so each call parses the
  1.5 MB document again (16 ms) and encodes 1.9 MB for the backend (11 ms): an app has to keep
  it in a separate entity to avoid that on every render. It draws everything kwitzy uses
  (`Svg::skipped` is empty), but on a Retina screen its text and edges are drawn at 1× (blurry
  next to A, captures checked; cause not found), and the maquettes' fonts must be registered
  with `cx.load_font` (82 files) or Core Text falls back to system fonts. One screen is fast
  (5–21 ms), so B could work with a culling of our own (one `svg()` per top-level layer in view)
  and a raster fallback when zoomed out (what `viewer.html` does with `lod-fx` / `lod-text`).
- **Hybrid** runs the whole viewer unchanged with no local port (`app://main/`, fonts and
  images served by the handler). Same engine as the Tauri app (WKWebView), same numbers.

What Prism still lacks for Botgma: an updater (declined in #343: Sparkle to embed ourselves) and
a second window (declined: not needed today, the app has one). Details and the new drafts:
[prism-requests.md](prism-requests.md).

## Recommendation

**Stay on Tauri.** On these numbers, no Prism variant is better for users than today's app:

- **Hybrid** is the same web view as Tauri, with the same frame times and memory. Moving costs
  the app shell (`crates/botgma-app/src/main.rs` on `main`, ~550 lines: menus, file dialogs, clipboard,
  file drops, updater, live events) and, with no updater in Prism, Sparkle plus a new signing,
  appcast and Homebrew pipeline. It buys nothing visible.
- **Native rewrite** means the canvas (A works today: ~470 lines in the 0.6.0 spike, sharp
  after ~160 ms, but 0.5–1 GB of memory against ~310 MB for the web view) plus every panel of
  `viewer.html` (on `main`: ~1,500 lines of JS and ~370 of CSS: bars, menus, Mockups dialog,
  search, annotations, inspector, welcome, activity) rebuilt as Prism elements, plus the shell
  and Sparkle. Rough
  estimate, not measured: several weeks for one developer, on a framework 8 days old (12
  versions since 2026-11-22, a breaking change in 0.7.0).

Worth another look when Prism has an updater and B can draw a large document fast (culling to
the visible area, or rasterizing once while a transform animates), or if Botgma needs what only
native gives (iPad app, system text rendering in the canvas).
