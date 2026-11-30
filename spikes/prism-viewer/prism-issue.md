<!-- Posted as https://github.com/0xtlt/prismsdk/issues/343 (closed: answered in 0.7.1). -->

Desktop apps with a zoomable canvas: gaps found prototyping on 0.6.0

## Context

I prototyped a desktop app whose main view is a zoomable canvas: a large vector document
(thousands of shapes, text, images, clip paths) that users pan and zoom with the trackpad,
click to select, and present full screen. Prism 0.6.0 on macOS (release builds, M-series
MacBook, Retina), two ways:

- **A. Native**: the visible area is rasterized in Rust (resvg / tiny-skia) on a background
  thread and shown with `picture_data(png, "image/png")`. While a gesture runs, the last image
  is moved and scaled (`offset` + `scale`); 120 ms after it stops, a sharp image replaces it.
  (`svg()` can't draw such documents yet: #342.)
- **B. Hybrid**: the canvas is an HTML page made by the app, shown in `web_view` (#62), talking
  to Rust through web messages.

Both work, and the event side is good: `on_wheel`, `on_magnify`, `on_drag`, `on_click` with
positions, `cx.background` and `post_web_message` covered everything. What blocked or forced
workarounds is below, one point per section.

## 1. macOS: pictures stay in memory forever (`picture_data` leaks)

`prism-macos` keeps every decoded picture in `image_cache: HashMap<String, Retained<NSImage>>`,
keyed by the whole source (for `picture_data`, the `data:` URL), and never removes anything
(`imp.rs`, `load_picture` / `picture_loaded`). A picture whose bytes change gets a new key each
time, so every image ever shown stays alive.

Reproduction: show a `picture_data` whose bytes change (a 2880×1800 PNG, a new one after each
gesture) and watch the resident memory.

| 2880×1800 renders | Resident memory |
|---|---|
| 22, not shown | 219 → 721 MB (the renderer's own buffers, they level off) |
| 22, shown with `picture_data` | 264 → 1,155 MB |
| 57, shown | 225 MB → 2.1 GB, still growing linearly |

About 20 MB per image: one decoded 2880×1800 RGBA bitmap.

**Would help**: evict pictures no node shows anymore (or an LRU with a byte budget), at least
for `data:` sources; optionally `.cache(false)` for transient pictures.

## 2. Changing a picture's source shows nothing until the new one is decoded

On a cache miss, `load_picture` clears the view's image (`image = None`, `setNeedsDisplay`) and
decodes the new source on a thread, so replacing one image with the next flashes the background
in between. (Read in the macOS code; I didn't check the other backends.)

**Would help**: keep showing the previous image until the new one is ready, like `<img>` in a
browser (or an option for it).

## 3. No pixel density (backing scale factor)

Content rasterized in Rust must be rendered at the screen's density: sharp on Retina, and not
4× the work on a 1× screen. `cx.viewport()` gives points, but nothing gives pixels per point or
tells when it changes (the window moves to another screen), so I had to assume 2×.

**Would help**: `cx.scale_factor() -> f32`, and `on_resize` (or a dedicated event) when it
changes. Natively `NSWindow.backingScaleFactor`, `UIScreen.scale`, `DisplayMetrics.density`,
`GetDpiForWindow`, GTK's scale factor; web `devicePixelRatio`.

## 4. Web view: no way to serve the app's own content without a local port

For approach B, the page, its JSON API, fonts and images all come from Rust. Today:

- `file://` loads with read access to the page's folder only
  (`loadFileURL(url, allowingReadAccessTo: url.deletingLastPathComponent())`), so fonts and
  images stored elsewhere don't load;
- so the page has to be served over HTTP on `127.0.0.1`, which any local process can query;
- or everything goes through web messages. They are fast enough (a 1.6 MB JSON payload in
  33–36 ms app → page, 46 ms page → app), but each app then rebuilds `fetch`, fonts and images
  on top of them.

**Would help**: a custom scheme answered from Rust, e.g. `web_view("app://main/")` with
`Application::web_scheme("app", |req: &WebRequest| -> WebResponse)` (method, path, query,
headers → status, content type, headers, body), run off the main thread. Natively
`WKURLSchemeHandler`, `shouldInterceptRequest` (Android), `WebResourceRequested` (WebView2),
`webkit_web_context_register_uri_scheme` (WebKitGTK).

For reference, once served this way the hybrid view behaves well: 60 fps while panning and
zooming a 1.6 MB SVG (p95 17–33 ms), memory stable (~150 MB app + ~160 MB web content).

## 5. Linux: no web view

On Linux, `web_view` is an empty box (`capabilities().web_view` is false), so an app whose main
view is a web page can't ship there, though WebKitGTK exists.

**Would help**: `web_view` on GTK 4 with WebKitGTK 6.0, with the same messages as the other
platforms.

## 6. Only one window

A present mode, an inspector, a preview or a detached panel needs a second window beside the
main one. I found no API to open another window with its own root view, size and title.

**Would help**: `cx.open_window(WindowOptions { title, size, min_size, … }, |cx| view)`
returning a handle to focus or close it. macOS, Windows and Linux first.

## 7. No updates outside the stores

A macOS app shipped as a notarized `.dmg` (`prism build macos --direct`) or through Homebrew has
nothing to check for, download, verify and install a new version, so each app writes its own
updater (download, signature check, replace the `.app`, relaunch).

**Would help**: an updater for direct distribution: a feed (JSON or Sparkle's appcast), signed
archives (Ed25519), `cx.check_for_update()` / `cx.install_update()`, ideally with
`prism build --direct` producing the signed archive and the feed entry. On macOS, wrapping
[Sparkle](https://sparkle-project.org) would be enough.

## Priority, from this prototype

1 (the leak) blocks approach A. 4 and 6 are what approach B needs to replace an existing
Tauri/wry shell; 5 and 7 are needed to ship it everywhere and keep it up to date. 2 and 3 are
smaller, but every app rendering its own pixels will hit them.
