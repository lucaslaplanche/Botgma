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

What is missing in Prism: [prism-requests.md](prism-requests.md).
