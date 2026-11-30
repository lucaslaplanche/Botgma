# Botgma on PrismSDK (test build)

The desktop app on [Prism](https://prismsdk.dev) 0.7.1 instead of Tauri, to try it side by side
with the Homebrew app. Hybrid: the same viewer page (`botgma_core::viewer`) in Prism's web view,
served from Rust through the web view's own scheme (`app://main/`, no local port); `bridge.js`
stands in for `window.__TAURI__` (commands, live events, file drops) over Prism's web messages.
Measurements behind this choice: `spikes/prism-viewer` on `lucas/prism-071-spike`.

Standalone crate (own workspace and `Cargo.lock`): Botgma's workspace, `mise run test` and the
release workflow do not build it. macOS only (the clipboard is the Tauri app's, macOS only).

## Run

```sh
mise run prism
```

Same mockups folder and machine state as the installed app (`BOTGMA_WORKSPACE`, `BOTGMA_DATA`
to try another one). If the window stays blank at launch, click in it: the web view draws once
the app is active, and macOS does not activate an app started from a process in the background.

## What works like the Tauri app

The whole viewer (views, selection shared with the agent, Inspect, Annotate, search), live
updates from the agent and the inbox import, File menu (Import .fig File… ⌘O, Change Mockups
Folder…, Connect an Agent…), Copy as PNG / PDF / SVG, Export of the selection and of the
variables, `.fig` and image drops.

## What differs

- **No updates**: Prism has no updater (declined in [#343](https://github.com/0xtlt/prismsdk/issues/343)).
  The logo's menu says so.
- **System title bar**: the viewer's top strip moves the window in Tauri through an HTML drag
  region; Prism's web view has none, so the window keeps its title bar.
- **Exports** go through the system's save panel (one per file; it asks before replacing a
  file) instead of a folder dialog; the folder dialogs cannot open on a given folder, and the
  folder picker reads the whole folder it is given before answering.
- **Dropped files** are copied to a temporary folder first (the web view gives their bytes, not
  their paths).
