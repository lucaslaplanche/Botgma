# Requests for PrismSDK (draft, not posted)

Drafts of GitHub issues for [0xtlt/prismsdk](https://github.com/0xtlt/prismsdk/issues), one need
per issue, from the Botgma viewer spike (`spikes/prism-viewer`). Checked against Prism **0.6.0**
(crates.io sources) and the repo's 203 issues on 2026-11-27: none covers these points.
Related: [#62](https://github.com/0xtlt/prismsdk/issues/62) (the web view element). Already filed: [#342](https://github.com/0xtlt/prismsdk/issues/342) (`svg()` drawing text,
gradients, clip paths, masks…).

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

## Posting

After validation, each block can be posted with:

```sh
gh issue create -R 0xtlt/prismsdk --title "<title>" --body-file <file with the block>
```
