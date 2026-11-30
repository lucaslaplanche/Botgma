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
  folder, most recently edited first, with their first screen and when they were edited; from
  6 maquettes on, a field filters them by name (↩ opens the first one). The folder button (top
  right of the dialog) changes the folder and shows its git branch when the folder is a git
  repository.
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

The view never gets lost in empty space: its center always stays on the content, so any element
(even one at an edge) can be brought to the center when zoomed in, and you cannot zoom out past
"everything fits".

## Selecting and sharing with the agent

- Click a layer to select it (⌘ click goes inside a component instance). The agent sees the
  selection with the MCP tool `selection`: select something and ask "make this bigger".
- **Right click** (or two-finger click): copy the layer id or name, or **Add annotation…**.
- **Inspect** (`I`) shows the properties of the selection; **Copy JSON** copies them.

## Annotations

An annotation is a note pinned on the maquette for the agent ("more spacing here").

- **Annotate** (or `N`) opens the list of every annotation of the maquette (its count shows on
  the button), page by page, with **Show** (goes to it), **Edit** and **Delete**, and turns on
  annotate mode: click a layer, or an empty spot, then type the note and **Add** (⌘↩).
- The layer outlined under the pointer is the deepest one, with its name: a button inside a
  card, a text, a layer inside a component. Hold ⌥ to take the layer holding it instead.
- `Esc`, × or **Annotate** again leaves annotate mode. Right click › **Add annotation…** works
  too.
- Numbered pins show the notes. Click a pin to read, **Edit** or **Delete** it. A deleted note
  can be brought back with **Undo** for 10 seconds (it waits while the pointer is on it).
- **Screens › All** adds no note: annotate mode says to open Mobile, Tablet or Desktop.
- The agent lists them with the MCP tool `annotations` and removes each one once it has made
  the change, so the pins disappear as the work gets done.
- Notes live in `<maquette>/annotations.json`. **Screens › All** (a composite view) lists them
  but adds none: add them on the device page.

## Agent activity

The dot at the bottom left pulses while an agent works and shows its name. Click it to open
the activity panel: what the agent edited or suggested, with a link to go there.

## Export and copy

**Export** saves the selection as PNG, vector PDF or SVG, or the variables as JSON, Tailwind or
CSS: the system's save panel opens for each file, with its name (Botgma writes nothing before
you choose where; the panel asks before replacing a file). **Copy** puts the
selection on the clipboard as PNG, PDF or SVG: ⌘C copies it as PNG, ⇧⌘C opens the menu to
choose. Exports use the theme shown. An error stays on screen until you close it (× or `Esc`),
so it can be read and copied.

## Theme

When the maquette has light and dark variable modes, the theme button (its own button left of
the zoom, `T`) switches the whole maquette between them; without a dark mode it does not show.
The choice is kept per maquette.

## Settings

A click on the logo opens its menu, kept on this Mac:

- The update line, checked at launch then every hour: **Check for updates** with ✓✓ (up to
  date) or ! (the check failed: the reason on hover), a spinner while checking or downloading,
  or **Install Botgma X.Y.Z and restart** (yellow) when a new version is ready. A click checks
  again, or installs.
- **Compact buttons**: smaller bars and buttons.
- **Thin borders** (on by default): 1 px, lighter outlines; off, 1.5 px ink outlines.
- **Hide the buttons**: only the logo stays, for the mockup alone; uncheck it in its menu to
  bring the buttons back. Keyboard shortcuts keep working.

## Updates

Every change merged into Botgma publishes a new version. The app looks for one at launch and
every hour: when there is one, a dot shows at the top right of the logo (and a badge on the app
icon in the Dock), and the logo's menu shows **Install Botgma X.Y.Z and restart**.
**Botgma › Check for Updates…** checks right away. On Linux the menu opens the release page,
where the new `.deb` is.

## Search

⌘K searches pages, other maquettes, and the screens, sections, components and frames of every
page of the maquette: a result on another page opens it.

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
| `N` | annotate: every annotation, and a click annotates a layer or a spot |
| `I` | inspect the selection: its id, size and props (Copy JSON) |
| ⌘K | search |
| ↩ / ⇧↩ | with a layer selected: the first layer inside it / the layer holding it |
| `Tab` / ⇧`Tab` | with a layer selected: the next / previous layer beside it |
| ⌘C, ⇧⌘C | copy the selection as PNG, choose the format |
| `Esc` | close an error, menus, clear the selection |
