# Using the Botgma app

The app shows your mockups. It does not edit them: changes come from the agent (Claude, Codex,
Cursor… through MCP). You look, select, annotate, export, and compare alternatives.

## Layout

The canvas fills the window under small bars: the mockup (the logo, its name, its version,
**Search**) at the top left, the devices in the middle (under the other bars when the window is
too narrow), **Notes** and **Export** at the top right, and the agent at the bottom left
while it works. In a narrow window, the mockup's name and its version's description shorten
with an ellipsis; under 680 px wide the bars' buttons drop their keys and the version's
description, and **Search**, **Notes** and **Export** show their icon only. Annotations open
on the right with `N`. Menus and panels open under their bar, dialogs in the middle of the
window.

The window has no title bar on macOS: the page fills it and the window buttons sit inside the
first bar. The empty top edge, above and between the bars, moves the window; a double click
there zooms it. Linux keeps its standard title bar.

Every button has an icon, its keyboard shortcut when it has one (⌘ on a Mac, Ctrl elsewhere),
and a color for what it does: lime creates or confirms, lavender sends to the agent, blue shows
something on the canvas, orange opens it outside Botgma, pink replies, red deletes; the others
are gray. A control focused from the keyboard has a darker contour of its own color, inside its
edge (the logo's ink on a pastel button); the canvas has none. Dialogs open in the middle without dimming the window, as wide as
their content; a click outside one cancels it.

## First launch

Each project is a folder of its own: an app you are starting (empty at first, its code comes
later) or an existing project (its code, its README…). Botgma keeps the project's mockups
and its `project.md` in its `botgma/` folder, next to the code, and never changes the project's other
files. A welcome panel in tiles, centered in the window and as tall as its text, says what Botgma is (your agent draws, you annotate,
you compare and export), then the three steps to start: open a folder, give your agent the MCP
command (with a copy button; "✓ Connected" and its name once an agent has used Botgma), and
what to ask it first (in Claude Code, also the Botgma hook); the main shortcuts close it. It stays while there is no mockup, and until an
agent has used Botgma on this Mac (a new Mac still needs its agent connected). Close it with ×; **File › Connect an Agent…** shows it again. While no mockup is
open, only the mockup's bar shows (no views, versions, theme or export). The first mockup an
agent makes opens on the page it edited. A page that cannot be read (a damaged file), or a list
of mockups the app cannot read at launch, never leaves the canvas blank: a panel in its middle
says why, with **Retry** (once the agent or git fixed it) and **Copy the error**.

## Mockups

- **Mockups** (`M`, or the mockup name in the bar) opens a panel under the bars, as tall as its
  cards (it scrolls past the bottom bars), with your projects (their count next to the title),
  three per row, most recently edited first (the open one in yellow), with their first screen
  shown whole, when they were edited, their folder and its git branch (after GitHub's mark when
  the repository is on GitHub, a branch icon for another one); from 6 on, a field filters them by
  name (↩ opens the first one). **×** (`Esc` or `M`) at the top right goes back to the canvas.
- **New or existing folder…** (the last card), **Open a folder…** (top right) or
  **File › Open Folder…** (⇧⌘O): pick a project's folder, or make a new one in the panel. A
  folder without a mockup gets one (`botgma/`, with the template of `project.md`); it opens on
  its first page.
- **Delete** (a red trash) on a card, shown while the pointer or the focus is on it, deletes
  that project's mockup, after a confirmation: its `botgma/` folder moves to Botgma's trash (`~/.botgma/trash`); the project's
  other files stay.
- **File › Import .fig File…** (⌘O) or drop a `.fig` file on the window to import a Figma file.
  The agent can import too (`import_figma`, or a file dropped in `~/.botgma/inbox`).
- Drop images (PNG, JPEG, GIF, WebP, SVG) on an open mockup: they are added to its
  references (r1, r2…), on its **Inspiration** page (⌘K, "Inspiration"). Tell the agent what to take from each one.

## Views

In the order a design is built:

| View | Shows |
| --- | --- |
| **Library** (the first button of the bar at the top center, or ⌘K, "Library") | one canvas, its blocks side by side: the **Design system** as tiles that show the tokens without their names or values (the colors in a Light and a Dark column, each text style written in its style, the spacing, radius, shadows and icons; generated), then the **Components**, every main component with its Mobile, Tablet and Desktop sections titled; each block is titled with its page's name. Any mockup shows it, older ones included: it puts their pages side by side. The **Inspiration** (the inspiration images) and the **Icons** pages open alone from ⌘K search |
| **Screens** | the Mobile, Tablet or Desktop page: a button per device that has screens, after the Library's, in the bar at the top center; the view shown has its name on its button |

The view you are on refreshes when the agent edits it, without moving your camera. A refresh
that fails says why, with **Retry**; the edits it missed come with the next one.

The canvas is plain, in the page's background color. Each screen, frame and component set has a
thin dashed edge around it, its title above it; the edge keeps its size at every zoom. A click
on a title zooms to it. Sections have no title on the canvas (⌘K search finds them); in the
Library, each block keeps its page's name.

The view never gets lost in empty space: it moves within the rectangle holding the screens and
half of it more on each side, the screens at its center. Opening a page and `0` fit the screens;
zoomed out as far as it goes, that whole zone fits the part of the window left free (below the
bars, beside the Annotations or Export panel when it is open); zoomed in, the view stops at its
edges.

Scrolling (two fingers on a trackpad, or a mouse wheel) pans, however fast; a pinch or ⌘ + scroll
zooms.

## Selecting and sharing with the agent

- Click a layer to select it (⌘ click goes inside a component instance). The agent sees the
  selection with the MCP tool `selection`: select something and ask "make this bigger".

## Annotations

An annotation is a note on the mockup: yours for the agent ("more spacing here"), or the
agent's for you (a proposal, a question), which you answer.

- **Notes** (or `N`, in the top right bar) opens the Annotations panel to read every note; a
  click on the canvas still selects. Beside it, the count of every note in yellow, and in
  lavender, after a robot, the agent's notes waiting for your answer (their last word is the
  agent's). **Add on the canvas** (`A`, at the top of the panel, pink while on) turns on
  annotate mode: click a layer, a screen's title (the whole screen, outlined with its name under
  the pointer), or an empty spot, and
  the note opens right there, beside the spot, with its future number and the layer's name
  ("Note on Title"): type it, then **Add** (⌘↩) or **Cancel** (Esc). Once text is typed, a
  click elsewhere keeps it open. ⇧ click notes a spot without taking the layer under it;
  **Whole mockup**, beside it, writes a note on the mockup as a
  whole at the top of the list, without a pin, whatever page is open: **Cancel** and **Add** sit
  inside its field.
- The panel is as high as its notes, never past the bottom of the window: past that, only the
  list scrolls, under the panel's buttons. It lists every note, numbered like its pin. Each one says who wrote it: **You**, with
  a yellow number, or the AI agent (named after it, e.g. **Claude**), with a lavender one like
  its pin. **Show** goes to where the note is; a pin's bubble says where ("On Title, in Home
  (Mobile)", "In Home (Mobile)" for a spot, "On the whole mockup"). Each action has its icon and
  color: **Show** blue, **Thread** orange, **Send** lavender, **Reply** pink, **Edit** gray,
  **Delete** red.
  - Yours have **Show** (goes to it), **Edit** and **Delete**.
  - The agent's (a proposal, a question) have **Reply**, which opens a field under the note:
    **Send** (⌘↩) sends it your answer, and the agent reads it with the MCP tool `annotations`
    and acts on it. A note whose conversation is in a T3 Code thread (you sent it there, or the
    agent wrote or answered it from one) gets your answer in that thread too, as its next
    message (a busy thread is not interrupted): *Sent to its T3 Code thread*. When T3 Code does
    not take it, the reply stays saved, the toast says why, and the agent still reads it through
    MCP. The replies show under each note as full-width message bubbles in their writer's pin
    color (the agent's lavender, yours yellow), each with who wrote it (**You**, or the agent's
    name after a robot), and *Sent to …* once yours is the last.
  - Your replies have, under their text, **Edit**, which turns the bubble into its field
    (**Save**, ⌘↩, or **Cancel**, Esc; the edit goes to the note's T3 Code thread like a
    reply), and **Delete**, with **Undo** for 10 seconds. The
    agent's replies stay as they are.
  - **Edit** on a note turns its text into its field the same way, in the panel or by its pin.
- Notes and replies are Markdown (**bold**, *italic*, `code`, links, `- ` items), shown rendered,
  and their fields render them as you type: a marker turns into its style once closed and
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
- `A` again or `Esc` leaves annotate mode; **Notes** again, `N` or a second `Esc` closes the
  panel.
- Numbered pins show the notes on a layer or a spot. Click a pin and the note opens beside it,
  as it does while you write it: its replies, then **Reply**, **Edit** or **Delete**, each done
  right there. It follows its pin as the view moves, and `Esc`, a click elsewhere or another
  mockup or page closes it. A deleted note can be brought back with
  **Undo** for 10 seconds (it waits while the pointer is on it), replies included.
- **Send to** (at the top of the panel) hands your notes to an agent app installed on this
  computer: **T3 Code** (found by its `t3` command), **Claude Code** (`claude`) or **Codex**
  (`codex`); the list shows only the ones found, and the choice is remembered. For T3 Code, the
  list next to it picks the thread: **New thread**, or one of the project's ten newest threads
  not settled, which gets the notes as its next message (a busy thread is not interrupted).
  **Send to T3 Code** (named after the app chosen) sends every note not sent yet to that
  thread, **Send** on a note sends it alone, and **Add and send to …** beside **Add** adds the note and sends it at once. T3
  Code starts a thread in the project (added to T3 Code if it is not one of its projects yet),
  or messages the chosen one, and opens it in the T3 Code app; Claude Code and Codex start in a new terminal window, in the project folder
  (Terminal on macOS, or your app for `.command` files). The thread gets the notes and fixes them
  with the Botgma MCP server, so that server must be connected in that app. A sent note shows
  *Sent to …* (and **Thread**, which opens its T3 Code thread) until you edit it. An agent's
  note written from a T3 Code thread has **Thread** too. With no agent
  app found, a line says so where the Send bar would be (your agent still reads the notes
  through MCP), and **Look again** looks for one installed since.
- The agent lists them with the MCP tool `annotations`. The note it is fixing gets a pulsing
  lavender ring and "Claude Code is on it" in the panel, while it works; it resolves each one
  once it has made the change, so the pins disappear as the work gets done. In Claude Code, `/botgma-annotations`
  asks it to do them all.
- **Done**, folded under the open notes (its arrow unfolds it, kept per mockup), lists the
  resolved notes, newest first: who resolved each and when, its first line, **Show** and
  **Reopen**, which puts it back with the open notes, as a new request for the agent. The last
  100 are kept.
- Notes live in the project's `botgma/annotations.json`, the resolved ones in
  `botgma/annotations-done.json`.

## project.md

`botgma/project.md` is the project's document, written with your agent: its goal, users and
key flows (with their screens), scope, content and rules, platforms, look and feel, its code
(where the screens and components are drawn, how to run, test and release it), its
constraints (what must keep working), the decisions taken (when, why, the options left aside,
and where: a note, an alternative) and the open questions. Your agent reads it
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
(**Brief (former Moodboard: …)**, one per brief, naming the versions of the mockup that held
it), for your agent to move into its sections; the Moodboard's
images move to the Inspiration page.

## Graphic directions

At the start of a project, your agent proposes at least three graphic directions, each an
alternative of the mockup (**Versions**) holding a type screen of your app (titles, text,
numbers, badges, a card, a field, buttons, navigation in that style). Each starts from a style common in web and service apps
(minimal, flat, soft cards, bento, dark and dense, editorial, bold blocks), shaped to your
project; one plays your field's usual look well, the others change the layout or density. Switch between them in **Versions** and
tell your agent which one you keep: it builds the design system there; the others stay, so you
can switch. For another one, leave a note: describe a style or a reference.

## Agent activity

While an agent works, a bar at the bottom left turns lime: a robot and the agent's name
(Claude Code, Codex, Cursor, Gemini, GitHub Copilot, Windsurf, Zed, or the name its MCP client
gives) with a spinner, then what it does, down to the screen its last call targets ("Editing
Expenses in Mobile", "Checking Profile in Mobile", "Fixing note 2 on Expenses", "Writing
project.md", "Working"), the mockup it works on (always, even the one open: an agent can edit
another) and for how long. It hides 10 seconds after the agent's last call. Click it to open
the activity list: at the top, the agent's run (its name with how many calls it made, counted
by its MCP server, since when, on which mockup and version), then what agents edited or suggested, newest
first, with **Show** to go there. A click outside the list closes it, like the menus.

## Versions

Versions are for **alternatives**: other takes on the mockup to compare (a layout, a palette,
a flow), proposed by you or the agent, not releases. Every mockup has its **default version**:
the mockup as it always was, untouched until you or the agent switch to an alternative. The
mockup is always one of its versions, like a branch: the button after its name shows a tag
with **Default** or the alternative's number, then the start of its description. `V` shows the
next version, ⇧`V` the previous one, without the menu. Its menu:

- **New alternative…** opens a dialog: **From** picks the version it starts from (the current
  one, or any other). **Create** (⌘↩) makes the mockup that new alternative, numbered after the
  others; the version left keeps its state.
- The versions: the default one first, then the alternatives, newest first, each with its tag
  (green on the current one) and when it was made; its description shows beside the menu
  while the pointer is on the version or its buttons. Click one to switch to it: the mockup
  becomes that version, and the version left keeps its state, so nothing is lost.
- Under each version, always shown, buttons on one line: **Describe** edits its description;
  on an alternative, **Set default** makes it the default version (the former default takes
  its number, as an alternative, with its notes) and **Delete**, after a confirmation, moves it
  to Botgma's trash (`~/.botgma/trash`) with its notes (when it is the version shown, the
  mockup shows the default version).
  With the last alternative gone, the mockup is its default version again, without a
  `versions/` folder.

A version has no title: it is **Default** or a number. Its description says what it holds in
one short sentence of at most 12 words (a longer one keeps its first 12 words, its bold,
italic, code or link closed, then "…"); the agent writes it (for an alternative you started
too, once it designs it), and you change it at will.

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

**Export** opens a panel under its button that shows the selection (its view,
size and mode) and how many variables and text styles the mockup has. It saves the selection as
PNG, WebP (lossless, smaller), vector PDF or SVG, or the variables and text styles as JSON,
Tailwind or CSS: the system's save panel opens for each file, with its name
(Botgma writes nothing before you choose where; the panel asks before replacing a file). PNG and
WebP are drawn at 3× (a very large page at the largest scale that fits 120 megapixels). The PDF
keeps text as text with its fonts; the SVG turns text into outlines and embeds images, so it
looks the same on a computer without the fonts. ⌘C copies the selection to the clipboard in
the format chosen beside **⌘C copies** (kept on this Mac): PNG, WebP or SVG (as an image and as
its markup, which design tools and code editors paste). Exports use the mockup's light or dark mode shown. An error stays on screen
until you close it (× or `Esc`), so it can be read and copied.

## The mockup's light and dark

When the mockup has light and dark variable modes, the moon / sun button (at the end of the views
bar, `T`) switches the mockup's screens and its canvas between them, never the app around them; without
a dark mode, or with one whose values are all the light mode's, it does not show. The choice is kept per mockup. The app itself follows the system,
light or dark.

## Updates

Every change merged into Botgma publishes a new version; the app looks for one at launch, then
every hour. A click on the logo checks right away (so does **Botgma › Check for Updates…**),
and where things stand shows beside the logo: a spinner while checking, then **Up to date**
with ✓✓ for a few seconds, or **Update failed** with ! (the reason on hover) until the next
check; an update you asked for that fails also says why in a message, with **Retry**. When a new version is ready, **Install X.Y.Z** shows beside the logo in yellow (and a
badge on the app icon in the Dock), with that version's notes on hover: a click on the logo
then downloads it and restarts Botgma (on Linux: **Download X.Y.Z**, which opens the release
page). How updates work: [Install, update, release](install.md#in-app-updates).

## Search

⌘K (Ctrl+K on Linux), or **Search** after the logo, searches commands (Notes, Add a note on the canvas, light / dark, the keyboard shortcuts, each with its key; the Library), pages, other mockups, and the screens,
sections, components and frames of every page of the mockup: a result on another page opens
it.

## Undo

There is no undo in the app: the only change it makes to the mockup is switching versions,
which keeps the version left ([Versions](#versions)). Ask the agent to undo; it uses the MCP
tool `history`.

## Keyboard

In the order of the app's list of shortcuts (`?`):

| Key | Action |
| --- | --- |
| ⌘K | search |
| `M` | Mockups |
| ⇧⌘O, ⌘O | open a project folder, import a .fig file |
| `N` | notes: the Annotations panel (again: close) |
| `A` | annotate: a click adds a note on a layer or a spot, the panel open (again: stop) |
| `V` / ⇧`V` | next / previous version |
| `T` | light / dark |
| ⌘C | copy the selection (PNG, WebP or SVG, chosen in Export) |
| arrows | pan |
| `+` / `-`, `0`, `1` | zoom in / out, fit, 100% |
| `[` / `]` | previous / next frame |
| ↩ / ⇧↩ | with a layer selected: the first layer inside it / the layer holding it |
| `Tab` / ⇧`Tab` | with a layer selected: the next / previous layer beside it |
| ⌘ click | the deepest layer under the pointer (⌥ click too) |
| ⌥ click, ⇧ click | annotating: a note on the layer holding it, on a spot |
| ⌘ scroll | zoom at the pointer |
| `Esc` | close an error, an open note, annotate mode, the notes, menus, the activity list, clear the selection |
| `?` | the keyboard shortcuts |

The one-key shortcuts work from the canvas and right after a click on a button, never while
you type in a field.
