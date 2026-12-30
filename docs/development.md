# Development

| Crate | Role |
| --- | --- |
| `crates/botgma-core` | Engine: store, layout, SVG / PNG / PDF rendering, rules, Figma import, tokens, annotations, code-to-maquette links (`sync.rs`: `source` props, the Claude Code hook), the app's viewer page (`viewer.html`), its bridge to the app (`bridge.js`: commands, live events, file drops) and its routes (`viewer.rs`) |
| `crates/botgma-cli` | `botgma` binary: CLI (with `botgma hook`, run by Claude Code after each edit, and `botgma fig-dump`, a .fig file's decoded message as JSON to debug the import), skills built in from `skills/` (`skills.rs`, served by the `skills` tool and as MCP prompts), MCP server (`mcp/mod.rs` protocol, `mcp/schema.rs` tool descriptions, `mcp/tools.rs` tool code, `mcp/code_mode.rs` the JavaScript sandbox of code mode, the default; `--tools` serves `schema.rs`'s tools one by one) |
| `crates/botgma-app` | Desktop app ([PrismSDK](https://prismsdk.dev)): the viewer page in a native window's web view, served through `app://main/`, the page's commands, live events and dropped files (`main.rs`), menus, dialogs, clipboard, updater (`updater.rs`), sending notes to the agent apps installed (`agent_apps.rs`: T3 Code through its `t3` command, Claude Code and Codex in a terminal) |
| `blood-app`, `blood-cli`, `blood-engine` | Trial of the whole tool for macOS in [Blood](https://github.com/anomalyco/blood), without Rust: [the app](#the-blood-app), the `botgma` command and [the engine](#the-blood-engine) under both. One Blood workspace (`workspace.blood`) |
| `crates/xtask` | Project tasks, `cargo xtask …`: versioning, the Homebrew cask and update manifest of a release; its tests check the viewer page and the versioning rules |

The app's own maquette is in `botgma/` (open this repository's folder in Botgma): its screens
and components follow `viewer.html`, and its `project.md` says what the app is for, how it is
made, what must keep working and what was decided. A change to the app's interface updates
them in the same pull request. A test checks that the colors (light and dark), corners and bar
height of `viewer.html`'s `:root` are the maquette's Theme variables.

## Run and test

Tools and commands go through [mise](https://mise.jdx.dev) (`mise.toml`); Rust comes from
rustup, at the release `rust-toolchain.toml` names (the CI workflow uses it too).

```sh
mise install                     # bun (runs the Tauri CLI's `signer` for update archives)
cargo run -p botgma-app          # the app (debug); on Linux: libgtk-4-dev, libwebkitgtk-6.0-dev
mise run test                    # cargo test: engine, viewer routes, live events, MCP tools,
                                 # viewer.html check (scripts compile, no function declared
                                 # twice, ids and app commands exist),
                                 # versioning rules (docs/versioning.md)
mise run lint                    # clippy on the workspace, warnings as errors
mise run version                 # current version (cargo xtask version; `-- bump minor` for a release)
mise run app -- --out /Applications   # Botgma.app for this Mac
mise run install                 # botgma CLI, MCP server in Claude Code, skills
mise tasks ls                    # every task
```

A branch is checked locally with `mise run test` and `mise run lint` before its pull request.
Each push to `main` runs them again in the [CI workflow](../.github/workflows/ci.yml) on Linux
(Ubuntu 24.04) and macOS: clippy with warnings as errors and `cargo test`. Each merge into `main`
with lines under Unreleased also publishes a version, from the same workflow (`mise run release`
and `mise run publish` from a Mac: [Versioning › Release a version](versioning.md#release-a-version)).

Environment: `BOTGMA_WORKSPACE` (folder for new projects), `BOTGMA_DATA` (machine state, default
`~/.botgma`).

## Window

The macOS window has no title bar (`WindowChrome::Custom`, traffic lights at 16, 19). The page
asks the room they take (`window_chrome`) to place its bars, and reports the empty parts of its
top edge (`drag_regions`): the app lays transparent `.window_drag()` views over the web view
there, which move and zoom the window.

## The Blood app

`blood-app/` is a trial of the desktop app in Blood 0.0.28, a language whose versions break one
another before 1.0. It shows the same page as `botgma-app`, over the engine of `blood-engine/`,
and is not released. Blood calls AppKit, WebKit and the Objective-C runtime itself: there is no
Objective-C or Swift file.

| File | Role |
| --- | --- |
| `main.blood` | Start: the menus, the window |
| `shell.blood` | The Objective-C object behind the page's requests and commands, the menus, the dialogs, the clipboard, the live updates and the app's own updates. A thread answers the page's requests in turn with one viewer; each command, the live updates and the inbox have their own |
| `window.blood`, `menus.blood` | The window without a title bar and its drag views; the menu bar |
| `page.blood`, `drops.blood` | The page's messages as values; dropped files. Tested by `mise run blood-test` |
| `mac.blood` | What Blood calls of the system |
| `smoke.blood` | A second entry that runs part of the page's commands in the real app and writes what they answered in a note; run it with `BOTGMA_DATA` on a copy of a maquette, never yours |

```sh
mise run blood-test               # this one and the engine; needs Blood in ~/.blood/bin or on the PATH
mise run blood-app                # "Botgma Blood.app", next to Botgma.app
```

A symbol, class or selector that Blood calls must be listed in `package.blood`. The app needs
macOS 15. It installs no update: the published ones are Botgma.app's, which it would become. The CI
does not build it.

An error that Blood does not let a program catch (an overflow, an index out of a list) ends the
app, where `botgma-app` answers the page with the error (`guarded`).

## The Blood engine

`blood-engine/` does what `botgma-core`, the `botgma` command and the app's updater and notes to
agent apps do: the same answers, the same files on disk and the same locks, so both can change one
maquette at the same time, and the same SVG for a page as `render::page_parts`, character for
character. PNG, WebP and PDF files come from its own painter, whose pixels are those of `resvg` but
for a few. `blood-cli/` is the command. Texts, icons, skills and the page are files of a
folder that `scripts/blood-resources.sh` puts together: `BOTGMA_RESOURCES`, `Resources/engine` in
the app, or `resources` beside the program.

| File | Role |
| --- | --- |
| `json.blood`, `keys.blood`, `bytes.blood` | A maquette's JSON, kept in one store its copies share; the names the engine reads; bytes |
| `vars.blood`, `tailwind.blood` | Variables, modes, and the Tailwind defaults |
| `components.blood`, `nodes.blood` | Components and instances; the tree of a page's layers |
| `fonts.blood`, `text.blood`, `case.blood` | The fonts installed and their widths; lines of text; upper and lower case |
| `layout.blood`, `files.blood` | Auto-layout; the maquette's images and the icon set |
| `values.blood`, `path.blood`, `shapes.blood`, `markup.blood` | Colors, paints, strokes, shadows; path data; the outline of a layer; SVG an agent wrote |
| `svg.blood`, `write.blood` | The markup of a layer, its numbers and texts |
| `page.blood` | A page: its box, its titles, its parts |
| `typed.blood`, `project.blood`, `brief.blood` | Reading and writing `maquette.json` and its pages, older ones brought up to date |
| `disk.blood`, `git.blood`, `store.blood`, `history.blood` | Files; worktrees; the maquettes on disk, their locks and undo steps |
| `versions.blood`, `notes.blood`, `documents.blood`, `templates.blood`, `find.blood` | Alternatives; annotations; `project.md` and `docs/`; layers found by what they hold |
| `docs.blood`, `studio.blood`, `outline.blood` | The pages made from the maquette's data; any page or layer laid out and drawn; the outline of a tree |
| `rules.blood`, `arrange.blood`, `audit.blood`, `warnings.blood` | What each save repairs and where components go; the audit; what is wrong in a drawing |
| `mcp.blood`, `server.blood` | The MCP server over standard input and output; an agent's session and how a tool runs |
| `layer_tools.blood`, `style_tools.blood`, `project_tools.blood`, `note_tools.blood`, `export_tools.blood` | The tools |
| `sandbox.blood`, `sandbox.c`, `vendor/quickjs` | Code mode: the agent's JavaScript in [QuickJS-ng](https://github.com/quickjs-ng/quickjs) 0.18.0 (MIT), whose C is part of the program |
| `codegen.blood`, `classes.blood`, `elements.blood`, `responsive.blood`, `tokens.blood` | JSX and HTML of a layer: its Tailwind classes, its elements, the device versions of a screen in one; the tokens files |
| `sync.blood` | Which layers draw a project file, and the hook of Claude Code |
| `figma.blood`, `figma_convert.blood`, `figma_link.blood`, `figma_values.blood`, `figma_api.blood`, `inbox.blood` | The Figma import: its passes, layers, instances and values; the REST API; files dropped in the inbox |
| `fig.blood`, `kiwi.blood`, `unpack.blood`, `object.blood` | Reading a `.fig`: its layers, its binary format, the zip around it; a JSON object made field by field |
| `web.blood` | Downloads, by the system's `curl` |
| `reading.blood`, `svg_*.blood`, `painting.blood` | An SVG document read as a painting (what `usvg` does): its tree, styles, shapes, paints, effects, images, texts |
| `letters.blood`, `font_choice.blood`, `typefaces.blood`, `cff.blood`, `shaping.blood`, `opentype.blood`, `aat.blood`, `scripts.blood`, `unicode.blood`, `text_path.blood` | Texts as outlines: the fonts, their glyphs placed as OpenType says, the shape of each (`rustybuzz`, `ttf-parser`) |
| `paint.blood`, `coverage.blood`, `track.blood`, `curves.blood`, `clipping.blood`, `stroke.blood`, `dash.blood`, `hairline.blood`, `matrices.blood`, `extents.blood`, `dye.blood`, `texture.blood`, `blend.blood`, `cutout.blood` | A painting on pixels (`resvg`, `tiny-skia`): paths and strokes, colors and pictures, layers and masks |
| `effects.blood`, `effect_steps.blood`, `blurs.blood`, `lights.blood`, `noise.blood` | Filters on pixels |
| `pictures.blood`, `encoders.blood` | Image files read, by Blood's own package `image`; PNG and WebP written |
| `pdf.blood`, `pdf_fonts.blood`, `svg_file.blood` | A painting as a PDF, its fonts cut to the glyphs used; as an SVG file |
| `images.blood`, `render_tools.blood` | The images and files made of a drawing, for the agents and for the user |
| `viewer.blood`, `page_commands.blood`, `changes.blood` | The app: the routes of its page, its commands on maquettes, what changed on disk |
| `agent_apps.blood`, `updater.blood` | Notes sent to T3 Code, Claude Code and Codex; the signed updates of the app |
| `desktop.blood` | What the app calls of all this |
| `cli.blood`, `program.blood` | The `botgma` command; the program, and what the comparisons run |
| `commands.blood` | The store behind one JSON command a line |

```sh
mise run blood-compare random 100              # made-up maquettes, both engines
mise run blood-compare maquette botgma 15      # a real one, 15 times, with the time of each page
mise run blood-compare store                   # the scripts of blood-engine/fixtures/store, both stores
mise run blood-compare store random 100        # made-up scripts
mise run blood-compare store together 100      # both stores changing one maquette at once
mise run blood-compare store time botgma       # how long the usual commands take on a copy
mise run blood-compare tools random 100        # made-up sessions of tool calls, both MCP servers
mise run blood-compare tools code 100          # made-up JavaScript for code mode
mise run blood-compare tools commands 2        # the terminal, the inbox, imports, images by address
mise run blood-compare code random 100         # the code and tokens of made-up maquettes
mise run blood-compare code maquette botgma    # of a real one
mise run blood-compare figma fig 100           # made-up .fig files (`rest`: answers of the API; `broken`: cut ones)
mise run blood-compare app random 100          # what the app asks: the page's routes, commands and live events
mise run blood-compare images random 100       # the pixels of the images of made-up maquettes
```

What it leaves out: `<style>` sheets in an `svg` layer (dropped, where the Rust engine applies
them), the natural size of an image that is not PNG, JPEG, GIF, WebP or SVG, variable fonts whose
widths are only in their `gvar` table or that use version 2 of `avar`, and, in images and files, the
reordering of Indic, Khmer and Myanmar letters. Numbers too large for a drawing come out as 0 on
purpose, rather than `NaN` or `inf`.

## How the app stays live

- The app polls the projects' maquettes every 250 ms, every 2 s while the page is hidden (it
  says so with `page_visible`; a page shown again is polled at once) (`viewer::Changes`): file stamps of each
  maquette, its annotations, its `project.md` and `state.json` (`show`, and `agent`: the MCP
  server writes it on each tool call with what the call works on, its maquette and version,
  page, screen, note or document, and `calls`: the agent's operations so far). It emits
  `change` (with the edited page), `annotations`, `project_doc`, `show` and `agent` events.
- The viewer refreshes only the view on screen (debounced, slower when the window is in the
  background, skipped when hidden), with one heavy render at a time.
- A page reaches the viewer as parts: one self-contained SVG group per top-level layer
  (`render::Part`, ids prefixed from the layer id), each with a fingerprint. A refresh sends the
  fingerprints it shows (`/api/page?…&have=`) and gets the markup of the changed parts only;
  `drawParts` moves only the groups that are out of place, so an unchanged part keeps its laid
  out text.
- The viewer's SVG covers the view and one view around it. Panning and zooming move it with a
  CSS transform; once the view stops, `commit` draws it again at the new zoom (a new viewBox
  lays every layer and text out again), but a pan at the same zoom that stays inside that
  margin keeps its transform. On a page of 40 frames or more, `cull` takes the sections and
  screens outside that area out of the document, a section's area including the frames it
  holds; an empty group with the frame's `data-*` attributes holds its place (`setAway`).
  Hidden with `display: none`, WebKit would still lay their text out again on each zoom.
  Labels (screen and section names) are placed only in that area (`drawnArea`), from a size
  of the window read once per resize (`viewSize`).
- Zoomed out, the viewer draws less (`#layer.lod-fx`, `#layer.lod-text`): no blurs or shadows
  below 40% (their filter ids carry `fx`; a color filter such as a dark screenshot's stays),
  and below 25% each text shows as bars of its lines (`.mq-bars`, emitted for the viewer only
  by `Emitter::with_text_bars`).
- Images load at the width they are drawn at: the viewer's SVG asks for 256 px
  (`/assets/<maquette>/<file>?w=256`), and the page asks for 512, 1024, 2048 px or the original
  as the view zooms in (`sizeImages`, ×2 on a Retina screen). `render::resized_file` makes
  each size once, from the next larger one and one image at a time, and caches it in
  `~/.botgma/thumbs/images/<project>/`, outside the projects. PNG renders (`render`, exports)
  take the same copies: a raster image's href carries the size of its box, and
  `render::load_image` reads the smallest copy that covers it at the render's scale.
- The `/api/projects` list reads each project's git state in a thread of its own.
- `/api/page` keeps the parts of the last 8 pages drawn, by maquette copy (the store's, the
  same until a file changes), page, mode and fonts: going back to a page or a mode draws
  nothing again, and waits for no other render.
- Changes are found by polling, not by a file watcher: a few `stat` calls per maquette, no
  extra dependency, the same behavior on every file system. A maquette's stamp
  (`store::Stamp`) is the time and size of `maquette.json` and of each page file, and the time
  of the `pages/` folder: a page written over in place (an editor, a script) is seen too, and
  the size tells apart two writes within one tick of a coarse clock. The store reads again only
  the page files whose stamp changed.

## A maquette on disk

Each project is a folder of its own (an app's repository, or a new folder): its maquette is
`<project>/botgma/`, and Botgma never writes elsewhere in the project.

```
<project>/
  …                      the project's code and Markdown files (agents read them, never change them)
  botgma/
    maquette.json        name, pages, variables, text styles, inspiration references (Inspiration page)
    project.md           the project's document (goal, flows, platforms, code, constraints, decisions, questions), read and written over MCP
    docs/                other documents (folders of .md), read and written over MCP
    pages/<page>.json    the layers of each page
    annotations.json     the notes of the user and of the agent, with their replies (while there are any)
    versions/            alternatives: index.json (versions, descriptions, the current one), default.json and <id>.json (the whole maquette of each version but the current one)
    assets/  exports/
```

`~/.botgma/config.json` lists the projects (`projects`: id → folder; `Store::open_folder` adds
one) and the folder where new projects go (`workspace`). Maquettes of the older layout, one
folder each in that folder, still open: opening one of them (or a project's `botgma/`) gives
back its project, and that folder itself is refused, so one maquette never has two ids. An
agent's calls without `project` use the project its session named last, else the one of the
folder it was started in (`Store::project_at`), else the one the app shows (the page records it
with `show_project`); without `page`, the page of that maquette the session worked on last. An
agent's `add`, `pages create` and `show` never change the maquette the app shows. Machine state
lives in `~/.botgma` too: undo history, Figma cache, thumbnails, app state, the fonts every
project shares (`fonts/`), the `.fig` inbox (`inbox/`, imported in a loop of its own so a long
import never holds back the live updates) and one lock file per maquette (`locks/<id>.lock`):
the app and the agents' MCP servers are separate processes, so each change of a maquette, its
notes or its versions (read, change, save), an undo or redo, and the move of an older brief to
`project.md` hold that lock. `config.json` (the project list)
and `state.json` (what the app shows, the selection, the agent's last call) have one each
(`locks/.config.json.lock`, `locks/.state.json.lock`), and a `config.json` that is not a JSON
object is never written over.

## Dependencies

`resvg`, `imagesize` and `svgtypes` follow the `usvg` version that `svg2pdf` uses, and `skrifa`
the one of its subsetter, so one copy of usvg, tiny-skia, fontdb, svgtypes and skrifa is built.
Update them together with `svg2pdf`. (kurbo stays twice: usvg and the subsetter use different
versions.)

Dependabot (`.github/dependabot.yml`) opens weekly pull requests: one for the workflows'
actions (pinned by commit, the version in a comment), one for the minor and patch Cargo updates,
one per major update; it leaves the four crates above to be updated with `svg2pdf`.

Code mode runs JavaScript with `rquickjs` (QuickJS, MIT): about 1 MB in the release binary,
against about 7 MB for boa, the pure-Rust engine.

Icons: [Lucide](https://lucide.dev) (ISC). UI font: JetBrains Mono (OFL).
