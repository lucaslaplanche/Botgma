# Using the Botgma app

The app shows your mockups. It does not edit them: changes come from the agent (Claude, Codex,
Cursor… through MCP). You look, select, annotate, export, and compare alternatives.

The window has no title bar on macOS: the page fills it, the window buttons sit left of the top
bar, and the empty parts of the top edge (above and between the bars) move the window; a
double click there zooms it. Linux keeps its standard title bar.

## First launch

Each project is a folder of its own: an app you are starting (empty at first, its code comes
later) or an existing project (its code, its README…). Botgma keeps the project's mockups
and its `project.md` in its `botgma/` folder, next to the code, and never changes the project's other
files. A welcome card offers to open a folder, gives the MCP command to give your agent (with a
copy button), what to ask it first (in Claude Code, also the Botgma hook) and, once an agent
has used Botgma, "✓ Connected" with its name. It stays while there is no mockup, and until an
agent has used Botgma on this Mac (a new Mac still needs its agent connected). Close it with ×; **File › Connect an Agent…** shows it again. While no mockup is
open, only the logo and the Mockups button show (no zoom, theme or export). The first mockup an
agent makes opens on the page it edited.

## Mockups

- **Mockups** (`M`, or the mockup name in the bar) lists your projects, most recently edited
  first, with their first screen, when they were edited, their folder and its git branch (after
  GitHub's mark when the repository is on GitHub, a branch icon for another one); from
  6 on, a field filters them by name (↩ opens the first one).
- **New or existing folder…** (the first card), **Open a folder…** (top right of the dialog) or
  **File › Open Folder…** (⇧⌘O): pick a project's folder, or make a new one in the panel. A
  folder without a mockup gets one (`botgma/`, with the template of `project.md`); it opens on
  its first page.
- **×** on a card (when the pointer is on it) deletes that project's mockup, after a
  confirmation: its `botgma/` folder moves to Botgma's trash (`~/.botgma/trash`); the project's
  other files stay.
- **File › Import .fig File…** (⌘O) or drop a `.fig` file on the window to import a Figma file.
  The agent can import too (`import_figma`, or a file dropped in `~/.botgma/inbox`).
- Drop images (PNG, JPEG, GIF, WebP, SVG) on an open mockup: they are added to its
  references (r1, r2…), in the **Library**. Tell the agent what to take from each one.

## Views

In the order a design is built:

| View | Shows |
| --- | --- |
| **Library** | one canvas, its blocks side by side: the **Inspiration** (the graphic directions to choose from, then the inspiration images, generated), the **Design system** (variables and text styles in one column, generated), the **Icons** the mockup uses (generated), then the **Components**, every main component with its Mobile, Tablet and Desktop sections titled; each block is titled with its page's name. Any mockup shows it, older ones included: it puts their pages side by side |
| **Screens** | the Mobile, Tablet or Desktop page (bar at the top, between the other bars; under them when the window is too narrow) |

The view you are on refreshes when the agent edits it, without moving your camera.

The canvas is plain, in the page's background color. Each screen, frame and component set has a
thin dashed edge around it, its title above it; the edge keeps its size at every zoom.

The view never gets lost in empty space: its center always stays on the content, so any element
(even one at an edge) can be brought to the center when zoomed in, and you cannot zoom out past
"everything fits".

## Selecting and sharing with the agent

- Click a layer to select it (⌘ click goes inside a component instance). The agent sees the
  selection with the MCP tool `selection`: select something and ask "make this bigger".

## Annotations

An annotation is a note on the mockup: yours for the agent ("more spacing here"), or the
agent's for you (a proposal, a question), which you answer.

- **Annotate** (or `N`) opens the Annotations panel (the count of every note shows on the
  button) and turns on annotate mode: click a layer, or an empty spot, then type the note and
  **Add** (⌘↩). ⇧ click notes a spot without taking the layer under it; the **Note on the whole
  mockup** button, at the top of the panel, notes the mockup as a whole, without a pin, whatever
  page is open.
- The panel lists every note, numbered like its pin. Each one says who wrote it: **You**, with
  a yellow number, or the AI agent (named after it, e.g. **Claude**), with a lavender one like
  its pin. Under that, where the note is: its layer, the screen holding it and the page ("On
  Title, in Home (Mobile)", "In Home (Mobile)" for a spot, "On the whole mockup"); **Show**
  goes there. A pin's bubble says the same.
  - Yours have **Show** (goes to it), **Edit** and **Delete**.
  - The agent's (a proposal, a question) have **Reply**, which sends it your answer: the agent
    reads it with the MCP tool `annotations` and acts on it. The replies show under each note
    as full-width message bubbles, each with who wrote it (**You**, or the agent's name after
    a robot), and *Sent to …* once yours is the last.
- Notes and replies are Markdown (**bold**, *italic*, `code`, links, `- ` items), shown rendered,
  and the note dialog renders them as you type: a marker turns into its style once closed and
  disappears, `- ` at the start of a line becomes a bullet (Enter goes on with the list, Enter
  on an empty item or ⌫ at its start ends it). The text kept, the one agents read, is the
  Markdown. Version descriptions work the same way.
- Each note is about a version of the mockup ([Versions](#versions)): the one shown when it
  was written, for good. Once the mockup has alternatives, each note shows its version in a tag
  (**All** for a note written before versions, **Default** or the alternative's number). Only the
  pins of the version shown (and of **All**) sit on the canvas; **Show** on a note of another
  version switches to it first. The agent fixes each note in its version.
- The layer outlined under the pointer is the deepest one, with its name: a button inside a
  card, a text, a layer inside a component. Hold ⌥ to take the layer holding it instead.
- **Annotate** again, `N` or `Esc` closes the panel and leaves annotate mode.
- Numbered pins show the notes on a layer or a spot. Click a pin to read it, then **Edit** (or
  **Reply** to one of the agent's) or **Delete** it. A deleted note can be brought back with
  **Undo** for 10 seconds (it waits while the pointer is on it), replies included.
- **Send to** (at the top of the panel) hands your notes to an agent app installed on this
  computer: **T3 Code** (found by its `t3` command), **Claude Code** (`claude`) or **Codex**
  (`codex`); the list shows only the ones found, and the choice is remembered. **Send N notes**
  starts one new thread with every note not sent yet, **Send** on a note sends it alone, and
  **Add and send to …** in the note dialog adds the note and sends it at once. T3 Code starts a
  thread in the project (added to T3 Code if it is not one of its projects yet) and opens it in
  the T3 Code app; Claude Code and Codex start in a new terminal window, in the project folder
  (Terminal on macOS, or your app for `.command` files). The thread gets the notes and fixes them
  with the Botgma MCP server, so that server must be connected in that app. A sent note shows
  *Sent to …* (and **Open thread** for T3 Code) until you edit it.
- The agent lists them with the MCP tool `annotations`. The note it is fixing gets a pulsing
  lavender ring and "Claude Code is on it" in the panel, while it works; it removes each one
  once it has made the change, so the pins disappear as the work gets done. In Claude Code, `/botgma-annotations`
  asks it to do them all.
- Notes live in the project's `botgma/annotations.json`.

## project.md

`botgma/project.md` is the project's document, written with your agent: its goal, users and
key flows (with their screens), scope, content and rules, platforms, look and feel, its code
(where the screens and components are drawn, how to run, test and release it), its
constraints (what must keep working), the decisions taken (when, why, the options left aside,
and where: a note, an alternative, a direction ticked) and the open questions. Your agent reads it
before it designs, codes, improves or fixes anything and keeps it current as you decide; edit
it in your editor whenever you like. Other documents go in `botgma/docs/` (folders allowed).

A new project opens on its **Library**. While `project.md` is still the template, a
**Describe the project** card there gives the prompt to give your agent (**Copy the prompt**)
and **Open project.md** (in the system's app for Markdown files); × hides it for that project.

A mockup made by an earlier Botgma kept `botgma/brief/brief.md` and `plan.md`: the first time
it is opened, Botgma merges them word for word into `project.md` (your agent then reorganizes
it into its sections) and moves the other documents of `brief/` to `docs/`. A file it cannot
merge or move (not readable as text, or already in `docs/`) stays in `brief/`, and your agent
is told to look at it: nothing is lost. The goal, audience, flows, rules, mood, palette and
fonts that an earlier Botgma kept in its Moodboard are added once at the end of `project.md`
(**Brief (former Moodboard)**), for your agent to move into its sections; the Moodboard's
directions and images move to the Library.

## Graphic directions

At the start of a project, your agent proposes at least three graphic directions in the
Library (Inspiration, above the inspiration images), each as a type screen of your app (titles, text, numbers, badges, a card, a field,
buttons, navigation in that style). Tick the box above one to choose it: your agent builds the
design system from it; the others stay, so you can switch. **Another direction** opens a note
for your agent: describe a style or a reference, or leave it as is to get its own idea.

## Agent activity

While an agent works, a button at the bottom left shows the mockup it works on (always, even
the one open: an agent can edit another) and the tag of the version its edits go to, then a robot and the agent's name (Claude Code,
Codex, Cursor, Gemini, GitHub Copilot, Windsurf, Zed, or the name its MCP client gives) and
what it is doing, down to the screen its last call targets: "Claude Code · editing Expenses in
Mobile", "checking Profile in Mobile", "fixing note 2 on Expenses", "writing project.md",
"working". Its dot pulses. It hides 10 seconds after the agent's last call. Click it to open
the activity panel: what the agent edited or suggested, with a link to go there. It stops
before the Mobile / Tablet / Desktop bar, what the agent does cut short with "…"; in a
window too narrow to show the mockup's name and a few words of it there, that bar moves to
the top, under the top bars.

## Versions

Versions are for **alternatives**: other takes on the mockup to compare (a layout, a palette,
a flow), proposed by you or the agent, not releases. Every mockup has its **default version**:
the mockup as it always was, untouched until you or the agent switch to an alternative. The
mockup is always one of its versions, like a branch: the button after its name shows a tag
with **Default** or the alternative's number. Its menu:

- **New alternative…** opens a dialog: **From** picks the version it starts from (the current
  one, or any other). **Create** (⌘↩) makes the mockup that new alternative, numbered after the
  others; the version left keeps its state.
- The versions: the default one first, then the alternatives, newest first, each with its tag
  (green on the current one) and when it was made; its description shows beside the menu
  while the pointer is on the version or its buttons. Click one to switch to it: the mockup
  becomes that version, and the version left keeps its state, so nothing is lost.
- Under each version, buttons on one line: **Describe** edits its description; on an
  alternative, **Set default** makes it the default version (the former default takes its
  number, as an alternative, with its notes) and **Delete**, after a confirmation, moves it to
  Botgma's trash (`~/.botgma/trash`) with its notes (the mockup shows the default version if it
  was that one).
  With the last alternative gone, the mockup is its default version again, without a
  `versions/` folder.

A version has no title: it is **Default** or a number. Its description says what it holds; the
agent writes it (for an alternative you started too, once it designs it), and you change it at
will.

The agent makes alternatives too (MCP tool `versions`): when you ask it for another take or
options, it creates an alternative, designs it there and leaves you a note. Its edits go to the
current version.

A mockup without alternatives has no `versions/` folder: older Botgma apps and agents read it
as before. Each version other than the current one is a copy of the whole mockup (pages,
variables, text styles) in the project's `botgma/versions/`, next to the mockup: they go into
git with it. Images and the list of annotations are shared by every version, each note saying
the version it is about ([Annotations](#annotations)). Switching starts a new undo
history for the agent: its steps belong to the version left.

## Export

**Export** saves the selection as PNG, WebP (lossless, smaller), vector PDF or SVG, or the
variables as JSON, Tailwind or CSS: the system's save panel opens for each file, with its name
(Botgma writes nothing before you choose where; the panel asks before replacing a file). PNG and
WebP are drawn at 3× (a very large page at the largest scale that fits 120 megapixels). The PDF
keeps text as text with its fonts; the SVG turns text into outlines and embeds images, so it
looks the same on a computer without the fonts. ⌘C copies the selection to the clipboard as
PNG. Exports use the mockup's light or dark mode shown. An error stays on screen
until you close it (× or `Esc`), so it can be read and copied.

## The mockup's light and dark

When the mockup has light and dark variable modes, the moon / sun button (left of the zoom,
`T`) switches the whole mockup between them; without a dark mode it does not show. The choice
is kept per mockup. The app's own colors are a setting: [Theme](#settings).

## Settings

A click on the logo opens its menu, kept on this Mac:

- The update line, checked at launch then every hour: **Check for updates** with ✓✓ (up to
  date) or ! (the check failed: the reason on hover), a spinner while checking or downloading,
  or **Install Botgma X.Y.Z and restart** (yellow) when a new version is ready (on Linux:
  **Download Botgma X.Y.Z**, which opens the release page), with that version's notes under it
  (**What's new in X.Y.Z**). A click checks again, or installs.
- **Compact buttons**: smaller bars and buttons.
- **Thin borders** (on by default): 1 px, lighter outlines; off, 1.5 px ink outlines.
- **Hide the buttons**: only the logo stays, for the mockup alone; uncheck it in its menu to
  bring the buttons back. Keyboard shortcuts keep working.
- **Views in the bar**: uncheck a view (Library, Screens) to take it out of the bar; the view on screen stays in the bar while it is shown
  (from search or a suggestion of the agent), and one view at least stays.
- **Theme**: the app's colors, the logo's included. **Botgma** (the default), **Minimal**
  (black, white and greys), and four from VS Code themes that have a light and a dark variant:
  **Catppuccin** (Latte / Mocha), **Rosé Pine** (Dawn / Main), **Tokyo Night** (Light / Night)
  and **GitHub** (Light / Dark). Where a theme's color would leave text under 4.5:1, it is
  lightened or darkened until the text reads (WCAG 2.2 AA).
- **Light / dark**: **System** (the default: follows macOS), **Light** or **Dark**, for the
  theme chosen. The mockup itself keeps its own light or dark (`T`).
- **Background** (macOS): the canvas behind every view. **Opaque** (the default),
  **Translucent** (half its colour) or **Transparent** (none). With the last two, the desktop and
  the windows behind Botgma show through, blurred. The bars, panels and the mockup's screens
  stay opaque.

## Updates

Every change merged into Botgma publishes a new version. When one is out, a dot shows on the
logo (and a badge on the app icon in the Dock), and the logo's menu installs it (see
[Settings](#settings)); **Botgma › Check for Updates…** checks right away. How updates work:
[Install, update, release](install.md#in-app-updates).

## Search

⌘K (Ctrl+K on Linux), or the search button after the logo, searches pages, other mockups,
and the screens, sections, components and frames of every page of the mockup: a result on
another page opens it. Buttons with a shortcut show it (⌘ on a Mac, Ctrl elsewhere).

## Undo

There is no undo in the app: the only change it makes to the mockup is switching versions,
which keeps the version left ([Versions](#versions)). Ask the agent to undo; it uses the MCP
tool `history`.

## Keyboard

| Key | Action |
| --- | --- |
| arrows | pan |
| `+` / `-`, `0`, `1` | zoom in / out, fit, 100% |
| `[` / `]` | previous / next frame |
| `M` | Mockups |
| `T` | light / dark |
| `N` | annotate: the Annotations panel, and a click annotates a layer or a spot (again: close) |
| ⌘K | search |
| `?` | the keyboard shortcuts |
| ↩ / ⇧↩ | with a layer selected: the first layer inside it / the layer holding it |
| `Tab` / ⇧`Tab` | with a layer selected: the next / previous layer beside it |
| ⌘C | copy the selection as PNG |
| `Esc` | close an error, menus, clear the selection |
