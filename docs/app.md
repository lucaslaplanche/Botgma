# Using the Botgma app

The app shows your maquettes. It never edits them: changes come from the agent (Claude, Codex,
Cursor… through MCP). You look, select, annotate and export.

## First launch

The mockups folder is `~/Maquettes` until you choose another one. A welcome card shows its
path, the MCP command to give your agent (with a copy button) and, once an agent has used
Botgma, "✓ Connected" with its name. It stays while there is no mockup, and until an agent
has used Botgma on this Mac (a new Mac with an existing mockups folder still needs its agent
connected). Close it with ×; **File › Connect an Agent…** shows it again. The first mockup an
agent makes opens on the page it edited.

## Mockups

- **Mockups** (`M`, or the maquette name in the bar) lists the maquettes of your mockups
  folder. The folder button (top right of the dialog) changes the folder and shows its git
  branch when the folder is a git repository.
- **File › Import .fig File…** (⌘O) or drop a `.fig` file on the window to import a Figma file.
  The agent can import too (`import_figma`, or a file dropped in `<mockups folder>/inbox`).
- Drop images (PNG, JPEG, GIF, WebP, SVG) on an open maquette: they are added to its
  **Moodboard** as references (r1, r2…). Tell the agent what to take from each one.

## Views

In the order a design is built:

| View | Shows |
| --- | --- |
| **Moodboard** | the brief (goal, audience, key flows, rules), the design direction (mood, keywords, what to avoid), palette and fonts, and the inspiration images (generated from the brief) |
| **Design system** | variables and text styles (generated) |
| **Icons** | the icons the maquette uses (generated) |
| **Components** | every main component, filtered by media (All, Mobile, Tablet, Desktop) |
| **Screens** | the Mobile, Tablet or Desktop page, or **All** side by side (bar at the bottom) |

The view you are on refreshes when the agent edits it, without moving your camera.

The content always stays in view: zoomed out, all of it stays on screen (you cannot zoom out
past "everything fits"); zoomed in, you cannot pan past its edges.

## Selecting and sharing with the agent

- Click a layer to select it (⌘ click goes inside a component instance). The agent sees the
  selection with the MCP tool `selection`: select something and ask "make this bigger".
- **Right click** (or two-finger click): copy the layer id or name, or **Add annotation…**.
- **Inspect** (`I`) shows the properties of the selection; **Copy JSON** copies them.

## Annotations

An annotation is a note pinned on the maquette for the agent ("more spacing here").

- Click **Annotate** (or press `N`), then click a layer (outlined under the pointer) or an empty
  spot; type the note, then **Add** (⌘↩). `Esc` leaves annotate mode. Right click › **Add
  annotation…** works too.
- Numbered pins show the notes. Click a pin to read, **Edit** or **Delete** it.
- **Notes** (`A`) lists every annotation of the maquette, page by page, with **Show** (goes to
  it), **Edit** and **Delete**.
- The agent lists them with the MCP tool `annotations` and removes each one once it has made
  the change, so the pins disappear as the work gets done.
- Notes live in `<maquette>/annotations.json`. They are not available in **Screens › All**
  (a composite view): add them on the device page.

## Agent activity

The dot at the bottom left pulses while an agent works and shows its name. Click it to open
the activity panel: what the agent edited or suggested, with a link to go there.

## Export and copy

**Export** saves the selection as PNG, vector PDF or SVG where you choose; **Copy** (⌘C) puts
it on the clipboard. Exports use the theme shown.

## Theme

When the maquette has light and dark variable modes, the theme button (zoom bar, `T`) switches
the whole maquette between them. The choice is kept per maquette.

## Search and presentation

- ⌘K searches pages, screens, sections, components and other maquettes.
- **Present** (`P`) opens the screens in their own window, like Figma's presentation view: one
  screen at a time at its format, fitted to the window, on a dark background. It starts on the
  device page you are on (at the selected screen), else on the first device page with screens.
  Screens follow the scenario sections, and the bar shows "Section › Screen".

  | Key | Action |
  | --- | --- |
  | → / space, ← | next / previous screen (`Home` / `End`: first / last) |
  | `0` / `1` | fit / 100% |
  | `T` | light / dark |
  | `F` | full screen |
  | `Esc` | leave full screen, then close the window |

  The bar fades after a moment without moving the mouse; it also picks a screen, the device
  page (staying on the same screen when it exists there under the same name) and the theme.
  Layers with a `link` are clickable, like a Figma prototype: a click opens the target
  screen. The window follows the agent's edits live, and **Present** again points
  it at what the main window shows.

## Undo

There is no undo in the app: it does not edit anything. Ask the agent to undo; it uses the
MCP tool `history`.

## Keyboard

| Key | Action |
| --- | --- |
| arrows | pan |
| `+` / `-`, `0`, `1` | zoom in / out, fit, 100% |
| `[` / `]` | previous / next frame |
| `M` | Mockups |
| `G` | layout grids (when the page has some: the `#` button shows then) |
| `T` | light / dark |
| `N` | annotate mode (then click a layer or a spot) |
| `A` | every annotation |
| `I` | inspect the selection: its id, size and props (Copy JSON) |
| `P` | present the screens (new window) |
| ⌘K | search |
| ⌘C | copy the selection |
| `Esc` | close menus, clear the selection |
