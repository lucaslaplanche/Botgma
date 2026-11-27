# Spike: Botgma's viewer on PrismSDK

Can the desktop app's viewer (today `viewer.html` in a Tauri web view) be a native
[Prism](https://prismsdk.dev) 0.6.0 view? Not meant to be merged: a standalone crate (own
workspace and lockfile) that only reads `botgma-core`.

How it works: a page is laid out once and its SVG parsed once (usvg). Each "sharp" render
rasterizes only the layers in view (resvg, at 2×) on a background thread and shows the PNG with
`picture_data`. During a gesture, the last image is moved and scaled (`offset` + `scale`), like
`apply()` / `commit()` in `viewer.html`. A click is hit-tested against the layout boxes.

## Run

```sh
cargo run --release --bin bench               # render times per page (no window)
cargo run --release --bin leak                # renderer memory without Prism
cargo build --release && ./target/release/botgma-prism-spike
```

`prism run macos --release` (CLI 0.6.0) works too. Environment: `BOTGMA_SPIKE_PROJECT`
(kwitzy), `BOTGMA_SPIKE_PAGE` (Mobile), `BOTGMA_SPIKE_AUTOPLAY=1` (replays pans and zooms at
60 Hz and logs timings, `BOTGMA_SPIKE_ROUNDS`), `BOTGMA_SPIKE_NO_PICTURE=1` (renders without
showing them).

## Results (MacBook, kwitzy maquette, Mobile page: 4 120 layers, 1.5 MB of SVG)

- Load: layout + SVG 97 ms, parse 116 ms, 264 ms in all.
- Sharp render of a 1440×900 pt view at 2×, only the visible layers: 62–759 ms, median 135 ms
  (57 renders), PNG encoding 7 ms. Without culling, 3 s at 400 %.
- During gestures: 60 Hz steps kept (mean 16.7 ms, worst 28 ms), 0.2–2.8 ms per `render()`.
- Selection by click: works (layout boxes).
- Memory: **Prism keeps every picture** (`image_cache` never evicted): +20 MB per sharp
  render, 2.1 GB after 57 renders (22 renders: 1155 MB shown, 721 MB not shown). The
  renderer alone levels off at ~450 MB (`leak`).

## Hybrid: Botgma's own `viewer.html` in Prism's `web_view`

`cargo build --release --bin hybrid && BOTGMA_SPIKE_AUTOPLAY=1 ./target/release/hybrid`

`viewer::handle` is served on 127.0.0.1 (Prism's web view has no custom protocol, and
`file://` only reads the page's folder); `hybrid-shim.js` stands in for `window.__TAURI__`
(commands, live events) over Prism's web messages. The whole viewer works unchanged.

- Page shown 229 ms after its script starts; `/api/page` (1.6 MB) built in 60 ms.
- Gestures (real `wheel` events, frames timed with `requestAnimationFrame`): 60 fps, p95
  17–19 ms while panning and zooming in, 25–33 ms while zooming out; one 50–80 ms frame per
  gesture (the sharp re-render).
- Memory: app ~148 MB + WebContent ~159 MB, stable over 15 gestures.
- Messages: 1.6 MB JSON app → page in 33–36 ms, page → app in 46 ms.
- Not tested: dropping files on the web view, real trackpad input.

What is missing in Prism: [prism-requests.md](prism-requests.md).
