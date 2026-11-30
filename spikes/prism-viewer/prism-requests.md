# Requests for PrismSDK

Needs found by the Botgma viewer spike (`spikes/prism-viewer`). Points 1–7 were checked against
Prism **0.6.0** and filed as one issue, [#343](https://github.com/0xtlt/prismsdk/issues/343)
([prism-issue.md](prism-issue.md)), answered in **0.7.1** (2026-11-28). Points 8–11 come from the
0.7.1 measurements: drafts, **not posted**. Related: [#62](https://github.com/0xtlt/prismsdk/issues/62)
(the web view element), [#342](https://github.com/0xtlt/prismsdk/issues/342) (`svg()` drawing
text, gradients, clip paths, masks…: done in 0.7.0).

| # | Need | Status in 0.7.1 (checked in this spike) |
|---|---|---|
| 1 | `picture_data` leak | Fixed: pictures on screen + a 64 MB LRU; A stays at 520–1,020 MB over 71 renders |
| 2 | Flash on a new picture | Fixed: the previous image stays until the new one is decoded |
| 3 | Pixel density | Fixed: `cx.scale_factor()` (2 here), `on_resize` when it changes |
| 4 | Second window | Declined in #343 (one window per app in the core and every backend) |
| 5 | Updater outside the stores | Declined in #343 (embed Sparkle yourself) |
| 6 | App scheme for web views | Fixed: `Application::web_scheme("app", …)`; the hybrid serves the viewer with no port |
| 7 | Linux web view | Fixed behind the `web-view` feature (WebKitGTK 6.0); not tested here (macOS only) |
| 8 | `svg()` parses its markup on every render | Draft below |
| 9 | `svg()` of a large document: every frame redraws all of it | Draft below |
| 10 | `svg()` blurry on a Retina screen | Draft below |
| 11 | `svg()` and the app's fonts | Not a request: `cx.load_font` does it (82 fonts registered here) |

The 0.6.0 drafts (1–7) are kept below as they were written.

---

## 1. macOS: pictures stay in memory forever, so `picture_data` leaks ~20 MB per new image

**What I'm building**: a design-file viewer (an infinite canvas). The view is rasterized in Rust
(resvg) and shown with `picture_data(png, "image/png")`; after each pan or zoom, a sharp image of
the visible area replaces the previous one.

**What's missing**: `prism-macos` keeps every decoded picture in `image_cache:
HashMap<String, Retained<NSImage>>`, keyed by the whole source (for `picture_data`, the
`data:` URL), and never removes anything (`imp.rs`, `load_picture` / `picture_loaded`).
A picture whose bytes change gets a new key each time, so every image ever shown stays alive.

**Measured** (macOS, release build, a 1440×900 pt view rendered at 2×, PNG of ~350–800 KB):

| | Resident memory |
|---|---|
| 22 view renders, image not shown | 219 → 721 MB (the renderer's own buffers, they stop growing) |
| 22 view renders, shown with `picture_data` | 264 → 1155 MB |
| 57 view renders, shown | 225 MB → 2.1 GB, still growing linearly |

The difference is ~20 MB per image: one 2880×1800 RGBA bitmap.

**What would help**

- Evict pictures no node shows anymore (or keep an LRU with a byte budget), at least for `data:`
  sources.
- Optionally, a way to say a picture is transient (`.cache(false)`).

---

## 2. Changing a picture's source shows nothing until the new one is decoded

**What's missing**: on a cache miss, `load_picture` clears the view's image (`image = None`,
`setNeedsDisplay`) and decodes the new source on a thread. Between the two, the picture is
empty, so replacing one image with the next flashes the background (seen in the code, macOS
0.6.0; I didn't check the other backends).

**What would help**: keep showing the previous image until the new one is decoded (like
`<img>` in a browser), or an option for it (`.keep_while_loading()`).

---

## 3. The display's pixel density (backing scale factor)

**What I'm building**: content rasterized in Rust (a canvas, a chart, a map), shown with
`picture_data`. It must be rendered at the screen's density to be sharp, and not more (a 2×
render on a 1× screen costs 4× the time for nothing).

**What's missing**: `cx.viewport()` gives points, but nothing gives pixels per point, nor tells
when it changes (the window moves to another screen).

**What would help**: `cx.scale_factor() -> f32` and an `on_scale_factor_change` (or have
`on_resize` run). Natively: `NSWindow.backingScaleFactor` (and
`NSWindowDidChangeBackingPropertiesNotification`), `UIScreen.scale` / `traitCollection.displayScale`,
`DisplayMetrics.density`, `GetDpiForWindow`, GTK's `scale_factor`; web: `devicePixelRatio`.

---

## 4. Open a second window

**What I'm building**: a design viewer with a **Present** mode: the screens are shown one by
one in their own window, at their format, beside the main window (like Figma's prototype view).
Desktop apps often need this (an inspector, a preview, a detached panel).

**What's missing**: an app has one window. I found no API to open another one with its own root
view, size and title.

**What would help**: `cx.open_window(WindowOptions { title, size, min_size, … }, |cx| view)` →
a handle to close or focus it; `cx.close_window(id)`. macOS, Windows and Linux at least; iPadOS
scenes and the web (`window.open`) could come later.

---

## 5. Updates for apps distributed outside the stores

**What I'm building**: a macOS app distributed as a notarized `.dmg` (`prism build macos
--direct`) and through Homebrew, not the App Store. Users must get updates.

**What's missing**: nothing checks for, downloads or installs a new version, so each app has
to write its own updater (download, signature check, replace the `.app`, relaunch).

**What would help**: an updater for direct distribution: a feed (JSON or Sparkle's appcast),
signed archives (Ed25519), `cx.check_for_update()` / `cx.install_update()`, ideally with
`prism build --direct` producing the signed archive and the feed entry. On macOS, wrapping
[Sparkle](https://sparkle-project.org) would be enough.

---

## 6. Web view: serve the app's own content without a local port (custom scheme)

**What I'm building**: a desktop app whose main view is an HTML page made by the app (a design
viewer: the page, its JSON API, fonts and images all come from Rust). It works in Prism's
`web_view` today only with a local HTTP server on `127.0.0.1`, which any local process can
query, or with `file://`, whose read access stops at the page's folder (fonts and images live
elsewhere).

**What's missing**: a way to answer the web view's requests from Rust.

**What would help**: `web_view("app://main/")` plus a handler, e.g.
`Application::web_scheme("app", |req: &WebRequest| -> WebResponse)` (method, path, query,
headers → status, content type, headers, body), answered off the main thread.
Natively: `WKURLSchemeHandler` (Apple), `shouldInterceptRequest` (Android),
`WebResourceRequested` (WebView2), `webkit_web_context_register_uri_scheme` (WebKitGTK).

**Measured** (macOS, 0.6.0): messages already carry a 1.6 MB JSON payload in 33–36 ms to the
page and 46 ms back, so request/response over messages works too, but each app has to rebuild
`fetch`, fonts and images on top of it.

---

## 7. Linux: a web view (WebKitGTK)

**What's missing**: on Linux, `web_view` is an empty box (`capabilities().web_view` is false).
An app whose main view is a web page can't ship there, though WebKitGTK exists (Tauri and
wry use it).

**What would help**: `web_view` on GTK 4 with WebKitGTK 6.0, same messages as the other
platforms.

---

## 8. `svg()`: keep a parsed document instead of parsing it on every render

**What I'm building**: a canvas that shows a large SVG document (1.5 MB, 4,120 layers) and is
re-rendered at 60 Hz while the user pans (the camera changes, the document does not).

**What's missing**: `svg(markup)` takes markup only and parses it in the builder: on this
document, 16 ms to parse and 11 ms to encode 1.9 MB for the backend, on every `render()` that
builds it. `Picture` is not `Clone` and no element takes a parsed `Svg` or `Drawing`, so the only
way out is to put the drawing in its own entity (cached while it is not notified).

**What would help**: an element from a parsed document (`svg_parsed(&Svg)` or
`Shape::drawing(Drawing)`), reusing its encoded form while it is the same.

---

## 9. `svg()`: a large document redraws all of it on every frame of a zoom

**What I'm building**: the same canvas; during a pinch, a container around the drawing gets
`.scale(k)` (and `.offset`), like a CSS transform.

**What's missing**: on macOS each frame of the scale draws the whole document again on the main
thread: ~480 ms per frame for 4,120 layers (about 2 fps), and laying it out at a new size blocks
the main thread 500–595 ms. Panning (offset only) stays at 60 Hz. One screen of the same document
(7 KB) zooms at 60 Hz.

**What would help**: draw only what is in the view (cull items by their bounds), and/or keep the
last rasterized image while a transform animates and redraw once it settles (a
`shouldRasterize`-like option), so large documents can be zoomed.

---

## 10. `svg()` looks blurry on a Retina screen

**What's missing**: on a MacBook (scale factor 2), the document's text and edges are drawn at
1× density and scaled up: next to the same SVG rasterized with resvg at 2× and shown with
`picture_data`, its text is soft (window captures of the same screen at 100 %). The labels Prism
draws itself next to it are sharp. Cause not found (a group with a shadow is drawn into bitmaps
"at the context's pixels per point": maybe 1 there).

**What would help**: draw `svg()` at the window's `scale_factor()`.

---

## Posting

After validation, each block can be posted with:

```sh
gh issue create -R 0xtlt/prismsdk --title "<title>" --body-file <file with the block>
```

One issue per need (asked in #343).
