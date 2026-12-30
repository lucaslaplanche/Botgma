# Changelog

Notable changes to Botgma. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
and versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html); the rules are
in [docs/versioning.md](docs/versioning.md). Each release's section becomes its release notes in
the Homebrew tap and in the update manifest.

## [Unreleased]

### Fixed

- A font named in another case (`arial` for Arial) is measured and exported as that font. It could
  take the width of a replacement font, or draw as one in a PNG or a PDF.
- `code` no longer crashes on a gap, a padding or a weight whose variable refers to itself
  (`odd: "$odd"`): the property counts as not set.
- `code` writes components and drawings that compile: a prop named after a JavaScript word
  (`class`, `default`) is left out with a note, one named like a variant property is written once,
  and braces in an `svg` layer are text, not code. A radius that takes a spacing variable uses the
  name this variable has in the exported theme.
- A Figma file import keeps the color and text styles that only an instance's overrides use.
- Importing a Figma file with more than 50 layers one in the other gives a maquette that opens, and
  says what it left out. A maquette nested too deep to be read back is no longer written.
- `execute` reports a rejected promise even when reading its reason rejects others: the code could
  pass as successful.
- Exporting a layer of an absurd size (a height of `1e30`) says that it is too large to draw, instead
  of failing with an internal error.
- `render` no longer warns about missing fonts that only an earlier `code` call used.

## [0.21.1] - 2026-12-10

### Fixed

- Screens that reach past the width of their section can be scrolled to and fit with `0`, and
  a render of the page shows them: the canvas no longer stops at the section's edge.

## [0.21.0] - 2026-12-10

### Added

- Your reply to a note, or its edit, goes to the note's T3 Code thread as its next message: the
  thread it was sent to, or the one the agent wrote or answered it from. The note says *Sent to
  its T3 Code thread*; when T3 Code does not take it, the reply stays saved and the agent still
  reads it through MCP. An agent's note written from T3 Code has **Thread** to open it.
- In annotate mode, a screen's title notes the whole screen: the pointer on it outlines the
  screen with its name.

### Changed

- Sections have no title on the device pages any more: it sat over the screens above. ⌘K
  search still finds them.
- The canvas moves within the screens and half their size more on each side: zoomed out as far
  as it goes, that whole zone fits beside the bars and an open Annotations or Export panel, and
  zoomed in, the view stops at its edges.
- A version's description is one short sentence of at most 12 words, so it reads whole on
  hover and in the toast: a longer one keeps its first 12 words, never cut inside one, with
  its Markdown styles closed, existing ones included, and agents are asked to rewrite theirs.

## [0.20.1] - 2026-12-10

### Changed

- Exporting the code of a screen with many vectors is much faster, and so are pages already
  shown, `.fig` imports, agents naming the project by its folder and `duplicate` of several
  screens.
- Panning, zooming and resizing the window move the titles, the selection and the pins once
  per frame.
- `projects action=delete` takes the project's folder, as the other tools do.
- The shortcuts list says "Previous / next frame" and that ⌥ click also selects the deepest
  layer, in the same order as the docs.

### Fixed

- In a narrow window, button labels no longer spill out of their buttons or the top bars: the
  mockup's name and its version's description shorten with an ellipsis, and under 680 px wide
  the bars' buttons drop their keys (⌘K or Ctrl K, V, T, N) and the version's description,
  and Search, Notes and Export show their icon only.
- A new note never takes the id of a resolved one, so an agent's `resolve` or `reply` on an
  old id no longer reaches a newer note.
- A page file changed in place (an editor, a script) is seen by the app and the agents; an
  agent's save no longer writes over it.
- An undo no longer comes between another process's change and its save, and a top-level
  layer without an id comes back on undo.
- The code export draws `radius` `pill`, `round` or a percentage as `rounded-full`, and writes
  colors with opacity (`#000/10`) and named colors (`navy`) as valid CSS.
- When the list of mockups cannot be read at launch, the app says why with **Retry** instead
  of a blank canvas; a refresh that fails says so with **Retry** and loses none of the agent's
  changes.
- The welcome's MCP command says when it cannot be read; **Copy** waits for it.
- The agent's activity list closes on a click outside it, as the menus do.
- `annotations action=add` and `render` refuse a layer missing from an instance (`n12/n999`)
  with "not found".

## [0.20.0] - 2026-12-10

### Added

- **Done** in the Annotations panel keeps the notes your agent resolved: **Show** goes to
  where each was, **Reopen** puts it back as a new request.
- **Notes** shows, in lavender, how many of the agent's notes wait for your answer.
- `V` and ⇧`V` go to the next and previous version; the version button shows its description.
- A page that cannot be read says why, with **Retry**; an update that fails says why, with
  **Retry**.
- Agents hear of the notes and replies you write while they work: each of their calls on the
  mockup ends with how many are new. In Claude Code, the Botgma `Stop` hook (added only when you
  ask the agent for it) makes an agent about to stop go on to fix your new notes.
- Adding or changing layers of a screen tells the agent where else that screen is drawn (other
  devices, its states), so a fix asked everywhere is not made on Mobile only.
- Agents find layers by name, text, component, type or source file in one call (`find`), with
  the screen and page of each, instead of reading whole trees.
- In code mode, adding layers gives their ids as fields (`added.id`, `added.layers["Home/Title"]`),
  and opening a project its id (`opened.project`), so scripts no longer pick them out of the
  text.

### Changed

- **Notes** (`N`) opens the Annotations panel to read without annotating; **Add on the
  canvas** (`A`) in the panel turns on annotate mode.
- With no agent app to send notes to, the panel says so (**Look again**) instead of hiding
  Send without a word.
- Every version action has its word (**Describe**, **Delete**), and deleting a mockup from its
  card is a red **Delete**, not a ×.
- The keyboard shortcuts list has them all (⇧⌘O, ⌘O, `A`, `V`, the clicks with a key), and
  the one-key shortcuts work right after a click on a button.
- A focused pastel button has a dark contour that stands out, and keys on buttons read better
  in dark mode.
- Adding a screen answers with its first two levels of layers instead of the whole tree, and
  rendering the same image twice in a session sends it once (`force: true` sends it again):
  fewer tokens per session.
- The app looks for an agent's changes less often while its window is hidden, and draws a page
  it showed a moment ago again at once.
- Agents can name a project by its folder (`project: "~/code/kwitzy"`), and a git worktree of a
  project works on the main checkout's mockup instead of making a second one.
- The welcome is centered in the window, as tall as its tiles.
- Dialogs are as wide as their content, and a focused control's contour sits inside its edge.
- Even spacing in the mockup's bar and the Versions menu; mockup cards have the same corners
  as the other controls.
- A note on the whole mockup has **Cancel** and **Add** inside its field; an empty Annotations
  panel shows only its button.
- Menus, rows and the Annotations panel's send bar are as wide as their content, so nothing is
  cut; spacing and corners follow one rule everywhere.
- One spacing rule across the app: 4 px inside a bar, menu, panel or dialog and between its
  parts, 8 px between a title and its content, every part lined up on the same sides; the same
  corners for every container and for every control in them; buttons at the right or across the
  whole width. The bars are 36 px high.
- Text that sits right in a panel, menu or dialog (titles, paragraphs, a field's name, the
  notes and keyboard shortcuts) is 8 px from its edge, 4 px further in than the controls.
- The Mockups view is a centered panel as tall as its cards, no longer the whole window.
- A mockup's card shows its whole first screen, not only its top.
- **Edit** and **Delete** on your replies sit under the reply's text.
- Every window title (panels, menus, dialogs, Mockups, the welcome) has the same style, in
  capitals; the number of mockups and of an agent's calls show as a count next to the title.
- The Annotations panel's send button names the app it sends to (**Send to T3 Code**).
- Agents get shorter, better split skills: one rule for containers and elements, with spacing,
  radius and shadow in role variables (`space.container`, `radius.element`…) so a change reaches
  every screen; components only for what several screens show; every screen a change reaches
  checked again.
- `audit` lists structures repeated on several screens only (not a list or an illustration
  on one screen), and components used once.

### Removed

- The `botgma-polish` and `botgma-reorganize` skills and their `polish` and `reorganize`
  prompts: their workflows are in `botgma-design-system` and `botgma`; installing the skills
  again removes their old pointers.
- Tailwind v3 tokens: the **Tailwind 3** button of Export, and the `tailwind-v3` format of
  `export_tokens` and `botgma tokens`, which now answer with an error that points to
  `tailwind` (v4).

### Fixed

- A layer inside a component instance, as notes name it (`n12/n3`), is found by `get_tree` and
  `show`.
- In code mode, calling an operation Botgma does not have (`botgma.remove`) names the one meant
  (`delete`) and lists them all, instead of a bare "not a function".
- Adding a hidden layer answers with its id instead of nothing.
- A damaged `config.json` (in `~/.botgma`) is no longer replaced when you open a folder, which
  emptied your list of mockups: Botgma says it needs fixing, and the list comes back once it is.
- The app and agents working at the same time no longer lose each other's changes to the list of
  mockups, the selection or what an agent shows.
- Importing a large `.fig` file no longer pauses the live updates of the open mockup, and
  opening a folder no longer freezes the window while its mockup loads.
- Installing the Claude Code hook never replaces a `settings.json` it cannot read.
- A frame as wide as its content with a `maxW` lays its content out again at that width: its
  text wraps and the frame grows to hold it, instead of running past its edge.

## [0.19.0] - 2026-12-09

### Added

- A Library button opens the Library from the bar at the top center.
- Your replies to the agent have **Edit** and **Delete** (with **Undo**), right in the reply.
- A `botgma-polish` skill: the checks that polish the current look, apart from the `botgma`
  skill.

### Changed

- The top bars' buttons fill their bar, with the same space around them on every side; the
  mockup's name has an arrow, like its version.
- Each version in Versions always shows its buttons (Describe, Set default, Delete), not only
  the version shown.
- The Annotations panel is wider and as high as its notes, up to the bottom of the window, and
  only its list scrolls; each note's buttons have an icon and a color, and **Open thread** is
  now **Thread**.
- The welcome panel fills the window, laid out in tiles.
- The drop zone of a dragged file stays clear of the bars at the top and bottom.
- Export's buttons are as wide as their text.
- The Library shows the design system as tiles, without names or values (the colors in a Light
  and a Dark column, each text style written in its style, the spacing, radius, shadows and
  icons), beside the components. The Inspiration and Icons pages open on their own from ⌘K
  search, and agents still get the detailed Design system page.
- The app icon is the new logo: the B as five colored blocks, without outline.
- A control focused from the keyboard shows a darker contour of its own color instead of a
  blue ring.
- Every button has an icon and a color for what it does (create, send to the agent, show,
  open elsewhere, reply, delete), and shows its keyboard shortcut when it has one: **Open a
  folder…** shows ⇧⌘O, and the dialogs' **Cancel** shows Esc.
- **Mockups** fills the window under the bars, three large cards per row, with **×** (Esc) to go
  back to the canvas and **New or existing folder…** as the last card.
- Dialogs no longer dim the window, and the canvas no longer shows a focus contour.
- Fewer explanatory lines: Export without a selection, the tokens' "for your code", the New
  alternative dialog's hint, the empty Annotations list's instructions and "a click opens one" in
  Mockups are gone. **Show** has an eye icon.
- Search shows each command's key as a key, and the Annotations panel is narrower, with the
  same space between its notes.
- A new note opens beside the layer or spot you clicked instead of in the middle of the
  window, and a pin opens its note at the same place. Replying to the agent and editing a note
  happen in place, in the note, instead of in a dialog.
- Replies are colored like their writer's pin: the agent's lavender, yours yellow.
- Panning a large page stays smooth: a short pan no longer redraws the whole mockup.
- Zooming and panning a large page are faster in the app: zoomed in, each stop takes about a
  third of the time it took.
- Agents spend fewer tokens: `get_tree` gives positions only where no auto-layout places a
  layer, in whole pixels; `components` lists the first sentence of each description; the
  annotations list and the project.md reminders are shorter; the skills render the layer they
  changed rather than its whole screen.
- Agent renders of pages with large images are faster (a section of the Botgma mockup: 0.7 s
  to 0.1 s), and an `update` answers in a fraction of the time (44 ms to 7 ms).
- `history` without `action` is refused instead of undoing a step.

### Fixed

- The light / dark button no longer shows for a mockup whose dark mode holds the same values as
  its light mode.
- A fast two-finger swipe on a trackpad pans the canvas instead of zooming it; a mouse wheel
  pans too, and ⌘ + wheel zooms.
- Zoomed in, screens placed past the edge of their section no longer disappear.
- Zoomed out under 40%, a screen drawn dark with a filter stays dark.

## [0.18.0] - 2026-12-09

### Added

- Annotations can go to a T3 Code thread already started in the project, chosen next to the
  agent app, instead of a new thread each time.
- The agent's activity list starts with its run: how many calls it made, since when, on which
  mockup and version; Search also lists commands.
- ⌘C copies the selection as PNG, WebP or SVG, chosen in Export, which also counts the
  mockup's variables and text styles.
- `audit` also lists components set to a width around their text, texts that do not fit their
  box, controls of different heights in one row, components drawn alike under different names
  and variables nothing uses.
- A component prop written `"{!showIcon}"` shows a layer when the prop is false, so one
  boolean switches between two layers of a component.
- Naming a `project` in a call keeps the agent's session on it, and a result says when the
  user's app shows another maquette.
- Graphic directions start from the styles most used in web and service apps (minimal, flat,
  soft cards, bento, dark and dense, editorial, bold blocks), shaped to the project, with one
  that plays the field's usual look well and others that change the layout or density, each
  an alternative of the mockup with its key screen (`botgma-directions` skill,
  `/botgma:directions`).
- The design skill checks every flow for its states, dead ends, touch targets, form errors
  and status shown by color alone.
- Agents keep every screen and situation when they restyle a whole maquette or draw an app from
  its code: dialogs, menus, panels, toasts, first launch, empty, loading, error and
  narrow-window cases.
- `audit` also lists containers placed by x/y instead of an auto-layout, spacing off the scale
  (or instead of `$space.*` variables, with the nearest one) and components nothing uses; it
  no longer counts screens as repeated structures, nor asks states of a row of buttons.
- `components` list shows how many instances use each component and what it is for, written
  with `create` and a `description`; the design skill has the agent check every screen of the
  flows it touched and make a component of anything drawn twice.
- Screens stay in order: a state named "Screen · state" lands right after its screen, in that
  screen's flow, and `audit` lists screens outside a section, sections numbered with a gap, a
  catch-all section of states and a state away from its screen.
- The agent skills ask for components that follow their text, variants or props instead of new
  components, fixes made everywhere a note's pattern shows, and nothing the user did not ask
  for.

### Changed

- `botgma mcp` starts in code mode (two tools, `search` and `execute`, that run the agent's
  JavaScript), for far fewer round trips and tokens. A client that writes no code takes
  `botgma mcp --tools` (one tool per operation); `--code-mode` in an older setup still works.
- Each agent skill shows its steps as `execute` code.
- Graphic directions are alternatives of the mockup: compare them in **Versions** and keep
  one.
- Bars, menus, panels and dialogs share one spacing: their text 20 px from the edge, their
  buttons and fields 8, and rounder corners that follow the buttons'. Export is one panel with
  the selection, the tokens and what ⌘C copies.
- The logo in the app is the B as five rounded blocks in brighter colors, without outline or
  handle.
- The welcome is a panel under the mockup's bar that says what Botgma does and the three steps
  to start.
- The Library has no button in the bar any more: open it from Search (⌘K, "Library").
- In code mode, `botgma.<tool>()` returns a promise (`await`, `.then`, `.catch`); a rejection
  nothing handles, or a result that is not plain JSON, fails the run instead of passing
  silently. Agents in code mode get the same rules as with `--tools`.
- An agent that names no mockup works on the one it used last, else its folder's, else the
  one the app shows (now kept up to date when you switch mockup); adding a layer or a page no
  longer switches the mockup the app shows.
- `update` refuses `children: null` (use `delete`) and says how many layers new children
  replaced.
- A Figma import downloads at most 10 missing fonts and lists the others to install.
- "Open thread" opens only T3 Code thread links.
- Skills and agent docs: one spacing rule (Tailwind's scale), one list of component states,
  every call written `await botgma.<tool>()`, and examples that pass `audit`.
- Large mockups, many images, keeping layers apart and agent refreshes are faster.

### Removed

- The zoom buttons: zoom with the trackpad, the wheel or `+`, `-`, `0`, `1`.
- The Library's graphic directions to tick: its Inspiration page shows the inspiration images
  only, and `brief` refuses `directions` and says to make a version instead. An older mockup's
  directions stay in its file, no longer shown.

### Fixed

- Reorganizing keeps the width of a component moved out of a screen, so its texts and its
  instances no longer stretch.
- `variables` delete with `name` deletes that variable only, not its whole collection, and
  refuses an argument it does not read; with both `names` and `name`, it deletes them all.
- `styles` merges the given keys into a text style instead of replacing the whole style.
- `versions` describe reads `version` as the version to describe, instead of describing the
  current one.
- The missing states of `components` action=states and `audit` match whole words of a
  component's name (plurals and compounds such as IconButton or textfield included): a table,
  a tablet or a research page is no longer taken for a tab or a search field.
- The app and agents changing the same mockup, its notes or its versions at once keep each
  other's changes, and a page changed on disk (a git pull) is read again instead of being
  overwritten by the next edit.
- A page or notes file that cannot be read is reported instead of being saved back empty, and
  new layers never reuse an id already in the mockup after a git merge.
- Values written as "inf" or "NaN" (grid columns, gradients, colors, sizes) fall back to their
  defaults instead of breaking the layout or the generated code.
- Agents hear about a missing font on every render; token exports keep each mode's value in
  its own mode; Figma imports no longer lose images to expired links.
- Images whose names have spaces, # or %, or an upper-case extension (PHOTO.JPG), show in the
  app; a component prop whose value contains `{other}` is kept as written; generated code
  keeps component names in any script apart.
- A `parent` given by page name follows the page's rules (generated pages refused, screen
  widths) in `add`, `move` and `duplicate`; `pages set_device` resizes every screen and keeps
  its height; `history` no longer undoes on a misspelled action; a version cannot be described
  empty; a variables collection needs a mode.
- Live updates keep working after an internal error, and the Botgma menus work even if the
  first page fails to load.
- An open note closes when you switch mockup or page, click elsewhere or press Esc, follows
  its pin as the view moves, and Delete removes that note, never one of another mockup.
  "Show" on another version's note waits for the switch, and on an agent's suggestion applies
  its light or dark mode to the mockup it opens.
- Keyboard focus stays in place in the Annotations and Versions lists while the agent works;
  Tab stays inside dialogs; ⌘K no longer opens Search over a dialog; the active search result
  stays in view; the canvas shows a focus ring; keys on lime and yellow buttons and code in
  notes are easier to read; screen readers announce messages reliably.
- Files dropped with a .fig that are not imported are deleted at once; the keyboard shortcuts
  dialog lists panning and says ⌘C copies in the format chosen in Export.

### Security

- A crafted .fig file or image header can no longer make the app run out of memory.
- `export` and `export_tokens` no longer overwrite an existing file outside the mockup's
  `exports/` folder without `overwrite: true`.
- Only a real SVG file is taken as an image: other XML files are no longer copied into the
  mockup.

## [0.17.1] - 2026-12-04

### Changed

- The Mobile / Tablet / Desktop selector sits in the middle of the room between the left and
  right bars, instead of at the window's center.

## [0.17.0] - 2026-12-04

### Added

- `brief` action=write changes one `section` of a document (Decisions, Open questions…) or
  adds to its end (`append`), so an agent never sends the whole of project.md again for one
  decision.
- `get_tree` `format: "json"` gives the authored layers, for code mode's scripts to filter and
  patch many layers in one call.

### Changed

- The logo has no menu any more: a click checks for an update, or installs the one waiting,
  and where things stand shows beside it (checking, up to date, **Install X.Y.Z** in yellow,
  or the failure with its reason on hover). The new version's notes show on hover.
- The Mobile / Tablet / Desktop selector moves to the top of the window, between the other
  bars (under them when the window is too narrow).
- The Library shows the graphic directions to choose from and the inspiration images, on its
  new Inspiration page, next to the design system, icons and components. A new project opens
  on the Library, with its **Describe the project** card; images dropped on a mockup become
  references there.
- Agents spend fewer tokens: an `update` of more than 3 layers answers in one line
  (`outline: true` lists them; new children are always listed with their ids); `get_tree` on
  a layer gives names, texts and sizes, its props only with `props: true`; `brief`
  action=files gives project.md and only the names of the other documents, and asks to move
  older decisions to docs/decisions.md once project.md passes 8,000 characters.
- The `botgma-annotations` skill fixes the notes screen by screen: one `update` and one
  `render` per screen, its notes resolved together once checked, and a word that the next
  round of notes costs less in a new conversation.
- Code mode (`botgma mcp --code-mode`) is the setup the docs give for Claude Code, and
  `mise run install` registers it that way (an existing registration gets the command to
  switch): a task's calls run in one round trip.
- Arguments agents often get wrong are understood instead of failing the call: `id` where
  `ids` is expected (annotations, delete, move…), `variables` action=list, a variable deleted
  without its collection, `versions` describe without `id` (the current version), and a
  `reference` topic by another word (the topic that says it most).

### Removed

- The settings of the logo's menu: the themes, light / dark (the app follows the system), the
  translucent and transparent backgrounds, hiding the buttons and hiding views from the bar.
  Compact buttons and thin borders are now the app's only look.
- The Moodboard view and the brief fields it showed (goal, audience, flows, rules, mood,
  keywords, avoid, palette and fonts): `project.md` holds them. An older mockup's Moodboard
  becomes its Inspiration page, and the text of its brief is added once at the end of its
  `project.md` (**Brief (former Moodboard: …)**, naming the versions that held it) for the
  agent to move into its sections.

### Fixed

- A note added in the Library goes on the page of the block it is in (Design system, Icons,
  Inspiration), not on Components.
- `variables` delete with one name written as text deletes that variable, not its whole
  collection.

## [0.16.0] - 2026-12-04

### Added

- `audit` also lists instances restyled instead of using a variant, radii and shadows typed
  by hand instead of variables, layers and shadows cut by their container (a carousel that
  stops at the padding, a clipped shadow), and rounded layers as round as the corner around
  them, with the radius to use.
- Each annotation says where it is under who wrote it, in the panel and in its pin's bubble:
  its layer, the screen holding it and the page ("On Title, in Home (Mobile)").

### Changed

- The design skills keep a maquette consistent: buttons colored by the kind of action
  (primary, secondary, ghost, danger), radii and shadows by role, inner corners that follow
  the outer ones, one look per component on every screen, and room for shadows and
  carousels. Their list of generated-looking defaults to avoid is longer.

### Fixed

- The agent activity button at the bottom left no longer runs under the Mobile / Tablet /
  Desktop bar: it stops before it, what the agent does cut short; in a narrow window the bar
  moves to the top.
- Screens no longer end up under one another when an agent edits them: a screen, section or
  component set that grows into its neighbour pushes it (and what follows it) down or to the
  right, keeping the gap they had (the Components page is arranged again); the agent is told
  what moved.

## [0.15.0] - 2026-12-04

### Added

- Notes, replies and version descriptions show their Markdown rendered (bold, italic, code,
  links, bullet lists), and the fields you type them in render it as you type.

### Changed

- The activity button at the bottom left names the mockup the agent works on, even the one
  open, with the tag of the version it edits, and says what it does down to the screen or the note: "Claude Code · editing Expenses
  in Mobile", "fixing note 2 on Expenses", "writing project.md".
- Agents show as Botgma's robot followed by their name, in the activity button and in the
  notes, instead of their brand logos.
- A focused button, field or menu shows it by its border, in the text color, instead of a blue
  ring.

### Fixed

- The "New or existing folder…" card in Mockups keeps its plus icon and its label on one
  line at any window width.

## [0.14.0] - 2026-12-03

### Added

- In the versions menu, under each alternative: **Set default** makes it the default version,
  and **Delete** moves it to Botgma's trash (after a confirmation).
- A **Background** choice in the logo's menu (macOS): Opaque, Translucent or Transparent. The
  last two show the desktop through the canvas, blurred.

### Changed

- The Moodboard lays its cards on one row; the Library puts the Design system, the Icons and
  the Components side by side, the Design system in one column.
- Component sets have no purple dashed border and the canvas no dots under screens, frames and
  sets: a thin dashed edge marks each one.
- In the Annotations panel, the replies and the Note on the whole mockup button take the
  panel's full width.
- The versions menu is wider and lists each version by its tag (green on the current one) and
  age, its description on hover; **Describe** is a button under each version.

### Fixed

- The Annotations panel lists the notes again, with its Send to bar for agent apps.

## [0.13.0] - 2026-12-03

### Added

- When a new version is ready, the logo's menu shows what's new in it under its install line.

### Changed

- The MCP tool `pages` acts on the active page when `page` is left out (rename, set_device,
  set_modes, set_background), like the other tools, instead of the first page.
- `botgma render -o` writes the format of the file's extension: PNG, WebP, SVG or PDF.
- In code mode, one `execute` calls at most 200 operations and attaches at most 8 images.

### Fixed

- A component holding an instance of itself, through its name or one of its variants, is drawn
  once with a warning instead of freezing the app; components that multiply stop at 20,000
  instances, and HTML code of such a component no longer crashes the MCP server.
- Variables that refer to themselves, or to others many times over, no longer freeze a render.
- Styled SVG icons keep the layer's color for `currentColor`.
- Renaming a variable onto an existing name is refused instead of losing the other's value, and
  the Moodboard's type screens follow the rename.
- Figma branch links import the branch.
- A note that fails to save keeps its text in its dialog; a double click no longer adds it twice.
- The selection no longer jumps to a layer of the same id in another mockup.
- Saving a mockup no longer deletes files other than stale pages in its `pages/` folder.
- An undo step that cannot be read is dropped instead of blocking every undo behind it.
- Deleting a mockup works when Botgma's trash is on another disk.
- Images resized for the canvas no longer mix up between two projects with close names.
- Very large grids, stars with absurd point counts and component variant reports stay fast.

### Security

- SVG markup written by agents is rebuilt with drawing elements only: no scripts, style sheets,
  event handlers or outside links reach the app, whatever their letter case.
- Code and token exports keep names, links and values from agents inside comments and values:
  they cannot add code or CSS rules.
- Crafted `.fig` files can no longer crash Botgma (deep trees, loops, huge archives), and every
  download has a time limit.
- Project, page and image names that would leave their folder are refused, and images are
  imported only from image files under 30 MB.
- An update archive must be the version the update announces: an older signed version is not
  installed.
- The Figma token file is readable by you only.

## [0.12.0] - 2026-12-02

### Added

- **WebP** export of the selection (lossless, smaller than PNG), in the app's Export menu and the
  MCP tool `export`.
- **Send to** in the Annotations panel: your notes go to an agent app installed on your
  computer (T3 Code, Claude Code or Codex), which starts a new thread that fixes them. Send them
  all, one at a time, or with **Add and send** as you write a note; a T3 Code thread opens in
  the T3 Code app, Claude Code and Codex in a terminal window.
- **Alternatives** of a mockup, from the tag after its name: next to its default version (the
  mockup as it was), start an alternative from any version to try another take, and switch
  between them; the version left keeps its state. Versions have no title, only Default and a
  number: the agent describes each one, and you edit any description with its pencil. AI agents
  make alternatives too, with the MCP tool `versions`, when you ask for another take or options.
  Each annotation says, in a tag, the version it was written on; the canvas shows the pins of
  the version shown, and the agent fixes each note in its version.
- **Themes** for the app, in the logo's menu: Botgma, Minimal, Catppuccin, Rosé Pine, Tokyo Night
  and GitHub, each light and dark (following macOS, or chosen); the logo takes the theme's
  colors.

### Changed

- The canvas is plain: each screen, frame and component set lies on its own dotted sheet with a
  thin dashed edge, instead of dots across the whole canvas.
- Sharper exports: PNG at 3× (2× before), shadows and blurs in PDF at twice the resolution, and
  SVG text as outlines with images embedded, so it looks the same without the fonts. A very
  large page exports at the largest scale that fits instead of failing.
- Replies under an annotation are message bubbles, each with who wrote it: **You**, or the AI
  agent with its logo.
- **project.md** replaces the brief and the plan: one document in `botgma/project.md` that says
  what the project is for, how it is made (platforms, code), what must keep working, the
  decisions taken and the open questions. AI agents read it before they design, code or fix,
  and keep it current as you decide. Mockups made by an earlier Botgma keep every word: their
  `brief/brief.md` and `plan.md` are merged into `project.md` when first opened, and their
  other documents move to `botgma/docs/`.
- The Annotations panel lists your notes and the AI agent's in one list, each marked **You** or
  with the agent's name, without tabs; **Note on the whole mockup** is a button at its top.
- macOS keeps the permissions you grant Botgma (Documents folder, Accessibility) across updates:
  grant them once more after this one, then they stay.

### Removed

- The **Plan** panel (`P`): the agent keeps the decisions and open questions in `project.md`,
  open it in your editor.
- The **Copy** button: ⌘C still copies the selection as PNG, and **Export** saves PNG, WebP,
  PDF or SVG.

### Fixed

- A layer with odd values from an agent (`fill:0`, an empty list of grid columns, a color or
  gradient with its parentheses in the wrong order) no longer stops the mockup from drawing.
- A layer's `source` starting with a space and `~` is refused like any path outside the project.

## [0.11.0] - 2026-12-02

### Added

- **Plan** (`P`): **What's left** lists the rows of `plan.md` not done yet (in progress, then
  to review, then to do), the first five, then how many more.

### Changed

- The selection is a plain outline, without the corner squares that made a layer look
  resizable.

### Removed

- The right-click menu on the canvas (Copy ID, Copy name, Add annotation…): annotate with
  **Annotate** (`N`).

## [0.10.1] - 2026-12-02

### Changed

- **Skills**: the `botgma` skill is for projects with a `botgma/` folder or when you name
  Botgma, so a connected server no longer takes over every mockup request; it also names more
  default styles to avoid, and the design-system examples say their values only show the syntax.
- **Skills**: `botgma-figma` is for importing a Figma design into Botgma, not for every Figma
  link or file you mention.

## [0.10.0] - 2026-12-02

### Changed

- **Library**: Design system, Icons and Components are one view, one canvas (the design system
  and the icons on the left, the components on the right with their Mobile, Tablet and Desktop
  sections titled), so the bar has three views: Moodboard, Library, Screens. Every maquette
  shows it, older ones included, with nothing to convert.

### Removed

- The bar that showed the Components page one group at a time (Shared, Mobile, Tablet,
  Desktop): the Library shows them all.

## [0.9.0] - 2026-12-01

### Added

- The activity button recognizes more agents: Gemini, GitHub Copilot (VS Code), Windsurf and
  Zed show their own logo.
- In the Mockups dialog, a project on GitHub shows GitHub's mark before its folder and branch
  (another git repository shows a branch icon).
- **Plan** (`P`): a panel with how far the design and the build are (from `plan.md`'s
  statuses), your agent's open questions, and `brief.md` and `plan.md`, opened in your editor
  with **Open**.
- A new project opens on its Moodboard, with a **Start with the brief** card while `brief.md`
  is still the template (or empty): the prompt to give your agent, to copy.
- The activity button says what the agent is doing ("Gemini · editing Mobile"), and the note
  it is fixing has a pulsing ring and "… is on it" in the Annotations panel (agents call
  `annotations` action=start).
- `?` lists the keyboard shortcuts.

### Changed

- The close and delete buttons (toast, welcome, mockup cards) are icons.
- The Mockups dialog refreshes faster with many projects: each folder's git state is kept for
  30 seconds.

### Removed

- The Brief view. Your agent writes the brief and the plan (`botgma/brief/brief.md` and
  `plan.md`) and reads them before it designs: tell it what to change, or open them in your
  editor. The Moodboard still shows the brief. `show` page=`brief` now suggests the Moodboard.

### Fixed

- An agent whose MCP client name starts with an accented letter no longer stops the server.

## [0.8.0] - 2026-12-01

### Added

- The skills come with the MCP server: any agent (Claude Code, Codex, Cursor…) reads the
  workflow of its task (`skills` action=read) without installing anything, and they always
  match the installed version. The user can also run each one as a command: in Claude Code,
  `/botgma:design`, `/botgma:annotations`, `/botgma:design-system`…
- Polish: the `botgma` skill now scores screens against two to four reference products,
  category by category (typography, spacing, hierarchy, contrast, radius, borders, color, dark
  mode, usability), and fixes them in the variables, text styles and components until they
  reach 9/10.
- In Claude Code, ask the agent to "add the Botgma hook" (`skills` action=hook) to get the
  hook that keeps the maquette in step with your code, without installing the skills.
- Answer your agent in the app: the notes it leaves you (proposals, questions) have a tab of
  their own in the Annotations panel, with lavender pins, and **Reply** sends it your answer.
  The agent reads the replies with `annotations` list, acts on them and can answer back
  (`annotations` action=reply); the `botgma-annotations` skill now covers them.

### Changed

- **Note on the whole maquette…** (was "Note on the page…") leaves a note that covers the
  whole maquette, shown whatever page is open; the notes you wrote on a whole page do too. For
  the agent, `annotations` action=add without a layer or a spot does the same, and `page` is
  needed only for a spot.
- The Annotations panel has no title bar or × any more: click **Annotate** again (or press `N`
  or `Esc`) to close it.
- Installing the skills in Claude Code (`skills` action=install) is optional, and the welcome
  screen no longer asks for it. Installed skills now read their workflow from the server, so
  they follow app updates: install them again once to switch the copies installed before.
- `pages` action=reorganize (and ensure_standard when it moves components) puts each main
  component in the group of the media it appears on, directly or inside other components: one
  specific to a device goes to that device's section (Mobile, Tablet or Desktop); one used on
  several devices, inside a shared component, or not used yet goes to **Shared**. It used to
  follow the page the component was drawn on.
- The Components page arrangement lays the shared sets out in rows instead of one tall column,
  and widens a media section to its widest set.

### Fixed

- The Components view no longer shows a **Shared** button with an empty group when a set is
  wider than its section: groups follow the layers' sections, not their position.

## [0.7.0] - 2026-12-01

### Added

- The maquette follows the code: screens and components name the file that draws them
  (`source`), and in Claude Code a hook installed with the skills (`botgma hook`) tells the
  agent, right after each edit of UI code, which layers to update or that the maquette does not
  show that file yet. Other agents get the same rule from the MCP instructions.
- `/botgma-annotations`: a skill that works through every open annotation, in the maquette or
  in the code, and resolves each one as soon as it is done.
- Notes on the whole page (**Note on the page…** in the Annotations panel) and on a spot
  without its layer (⇧ click in annotate mode); the agent sees where each note is.
- Hide views you do not use from the bar: **Views in the bar** in the logo's menu.
- A responsive design system: a variable collection whose modes are devices (mobile, tablet,
  desktop) gives each device page its own values, and text styles take per-device values
  (`"tablet": {"size": 36}`). The tokens export turns them into media queries, so a class like
  `text-title` or `p-section` is responsive in code without `md:` / `lg:`; the Design system
  page shows the values per device.

- `code` merges the Mobile, Tablet and Desktop versions of a screen into one mobile-first
  markup (`md:` / `lg:` classes, layers shown only where they are designed), and lists what it
  could not merge; `responsive: false` gives one version. Its header names the project files
  that already draw the screen and its components (`source`), to reuse them.

### Changed

- Dialogs open in the middle of the window over a dimmed background; a click on it cancels
  (a note being written stays open). Search stays near the top.
- Shortcuts on buttons show ⌘ and ↩ as centered icons, with a space between the keys.
- The Brief view: its two blocks are spaced as in the mockup and go down to the bottom of the
  window, the **New file…** and **New folder…** buttons sit side by side, and a pinch or a key
  no longer zooms or moves the hidden canvas.
- The welcome card shows `botgma/` inline and its buttons on their own line.
- `code` translates more of the design faithfully: text style overrides, strokes given as
  objects (sides, dashes), alignment values, vertical alignment, paragraph spacing, spans,
  shadows, rotation, blur and blend; what it cannot translate is listed in its header instead
  of being dropped.
- The agents' logos: Claude Code's mascot, and the Codex and Cursor logos.
- The `.dmg` and the `.deb` of each version are also on the releases of the Botgma repository,
  linked from the README, which now shows the app.

## [0.6.0] - 2026-12-01

### Added

- Each project is a folder of its own, with its mockups, brief and plan in `botgma/`, next to the
  code: open a new or existing project folder (**Open a folder…**, **File › Open Folder…**,
  `projects` action=open `folder`, `botgma open <folder>`); the Brief view shows the project's
  own Markdown files, read only. Agents started in a project's folder use its maquette. Older
  maquettes still open.
- The `botgma-from-code` skill: the maquette, brief and plan of an existing app, from its code.
- Graphic directions: at the start of a project, the agent proposes at least three type screens
  of your app at the top of the Moodboard (`brief` action=add `directions`); tick one to choose
  the style, or ask for another one.
- Folders in the Brief view: the documents show as a tree, like an editor's file explorer, with
  **New folder…**; agents write `research/notes.md` with `brief` action=write.
- A search button after the logo (⌘K, Ctrl+K on Linux). Buttons with a shortcut show it: ⌘ on
  a Mac, Ctrl elsewhere (e.g. **Add ⌘↩** on an annotation).

- `audit` lists symbols written as text (✓, ×, +, arrows): they belong in icons, a text glyph
  is not centered in its box.

### Changed

- The window has no title bar on macOS: the page fills it, the window buttons sit beside the top
  bar, and the empty top edge moves the window.
- Images stay sharp at any zoom and large pictures keep pages light: the app loads each image
  at the size it draws it at.
- The Botgma skills start a project with graphic directions and steer away from generic
  designs (defaults, copy, symbols as text); the handoff skill is shorter and starts from the
  brief and the plan.
- Agents resolve each annotation as soon as it is fixed (skills and MCP instructions): its pin
  disappears in the app while the agent works through the others.
- The Brief view's editor is the text alone: **Save** (or **Saved**) sits at its top right.
- The agent activity button shows only while an agent works, with the agent's logo and name
  (Claude, Codex, Cursor have their own logo, other agents a generic one).
- Without an open mockup, the zoom, theme and export buttons are hidden.

### Removed

- Layout grids: the `#` button, the `G` shortcut and the `grids` property of frames.
- The mockups folder and its button in the Mockups dialog (**File › Change Mockups Folder…**):
  `workspace` action=set now picks where new projects go; fonts and the `.fig` inbox move to
  `~/.botgma`.

## [0.5.1] - 2026-11-30

### Changed

- Maintenance: internal changes only.

## [0.5.0] - 2026-11-30

### Added

- The **Brief** view: the maquette's documents (`brief/*.md`), edited in the app. `brief.md`
  says what you want to build, `plan.md` is the agent's plan, the design then the build, with
  the status of each component and screen; every new maquette starts with both. Agents read
  and write them with `brief` action=files / write, and the Botgma skills start from them.
- **New mockup** and delete (to Botgma's trash) in the Mockups dialog; a new mockup opens on
  its Brief.

### Changed

- The Components view shows one group at a time: **Shared** (the components for every media),
  then Mobile, Tablet, Desktop.
- The Botgma skills are shorter and start from the brief documents.

### Removed

- **Inspect** and its `I` shortcut.
- **All** in the Screens and Components views (side-by-side media; every component at once).
  For agents, `show` page=all now suggests the first device page with screens, and `show`
  page=brief the Brief view.

### Fixed

- `Tab` on the canvas no longer cycles through the layers forever: past the last one it leaves
  the canvas, as `Esc` does.
- A failure inside an import, export, copy or update shows an error instead of leaving the app
  waiting; live updates keep running after one.
- Cancelling the second save panel of a multi-file export still reports the files saved.
- An update that cannot be installed (no write access to the app's folder) says how to update
  instead of failing with "Permission denied"; Botgma says so if it cannot restart itself after
  an update.
- Files dropped on the window no longer pile up in the temporary folder.
- An error of the File › Import panel is shown.

## [0.4.1] - 2026-11-30

### Fixed

- Homebrew no longer warns about the cask's macOS requirement when installing or upgrading.

## [0.4.0] - 2026-11-30

### Added

- Keyboard selection inside the drawing: with a layer selected, ↩ selects the first layer inside
  it, ⇧↩ the layer holding it, `Tab` and ⇧`Tab` the next and previous layer beside it.
- **Undo** after deleting an annotation (10 seconds, longer while the pointer is on it).
- ⌘K finds the screens, sections, components and frames of every page of the maquette, not only
  of the page shown.
- The Mockups dialog shows when each maquette was edited, and a filter from 6 maquettes on.

### Changed

- The desktop app runs on [PrismSDK](https://prismsdk.dev) instead of Tauri: the same viewer
  in a native window, with the system's title bar, menus and save panel (exports ask where to
  save each file). Installed apps on Apple silicon update to it by themselves (it needs macOS 14
  or later: on an older macOS, keep 0.3.0). The viewer's settings and saved views start
  afresh. On Linux the app is a `.deb` (GTK 4, WebKitGTK 6.0); when a version is out, its menu
  opens the release page.
- ⌘C copies the selection as PNG at once; ⇧⌘C opens the Copy menu to choose the format.
- Errors stay on screen until closed (× or `Esc`), and their text can be selected.
- **Inspect** and **Copy** stay in the bar, disabled without a selection, so the bar no longer
  moves when a layer is selected.
- Maquette thumbnails show the first screen instead of a whole page of screens.
- Accessibility: thin borders reach 3:1 contrast, annotation pins and small buttons are 24 px,
  no text is smaller than 11 px, the annotation and search dialogs keep the keyboard inside,
  and canvas titles use the logo's warm ink and orange instead of grey and violet.
- Annotate mode on **Screens › All** says where notes go; a media without screens says why it is
  disabled; an empty page says what to ask the agent; the theme button is colored only in dark.

### Removed

- The Intel Mac app: Botgma now needs a Mac with Apple silicon and macOS 14 or later.
- The Linux `.AppImage` and in-app updates on Linux: install each release's `.deb`.

## [0.3.0] - 2026-11-30

### Added

- The logo's menu: the update line (checked at launch: ✓✓ up to date, a spinner, ! when the
  check failed, or "Install Botgma X.Y.Z and restart"; no notification), compact buttons, thin
  and lighter borders (the default), and a view with no buttons but the logo.

- Botgma is always up to date: every change merged into it publishes a new version. The app
  looks for one at launch and every hour; a dot on the logo (and a badge on the app icon) shows
  an update is ready, and the logo's menu installs it and restarts Botgma.
- Annotate the layers inside an element: in annotate mode the outline follows the deepest layer
  under the pointer (a button in a card, a text, a layer of a component instance) and shows its
  name; hold ⌥ for the layer holding it. The `annotations` MCP tool tells the agent which
  instance holds an annotated layer.

### Changed

- **Annotate** (`N`) now both shows every annotation of the maquette and annotates; its count
  shows on the button. The **Notes** button and the `A` key are gone. Annotate mode stays on
  after a note, until `Esc`, × or **Annotate** again.
- **Export** asks for the folder first (opening on the last one used) and writes nothing
  before; an existing file of the same name is never replaced.
- The light / dark switch is its own button left of the zoom, shown only when the maquette has
  a dark mode.
- The view keeps its center on the content instead of the whole content on screen: zoomed in,
  any element (even at an edge) can be brought to the center.
- New design drawn from the logo: bars are blocks of segments under one ink outline, the active
  view, tab and media take a color of the logo's B, the selection gets square handles with its
  size, and annotation pins are the yellow nodes of its vector handle (light and dark, visible
  focus ring).
- `botgma tokens --format` with an unknown format fails instead of writing Tailwind v4.
- When an agent edits a page, the app redraws only the top-level layers that changed (a
  section, a screen, a component set) instead of the whole page: a refresh of Kwitzy's Screens ›
  All went from 5.3 MB to 11 kB when nothing on screen changed.
- Zoomed out, the app draws a lighter view: no shadows or blurs below 40%, and texts too small
  to read show as bars of their lines below 25% (about a third less drawing time on a page of
  13,000 layers).

### Fixed

- The app's **Export › Tailwind v3** also writes the `tokens.css` its config points to, like the
  `export_tokens` MCP tool.
- Exporting from a maquette whose name has a `/` no longer fails.
- A click on an item of the Export, Copy or settings menu no longer just closes the menu.

### Removed

- Presentation mode (**Present**, `P`) and its window. `link` stays: the `code` export makes it
  an anchor.
- The undocumented `tokens` MCP tool left from 0.1: use `variables` and `styles`.

## [0.2.0] - 2026-11-27

### Added

- `botgma mcp --code-mode`: two MCP tools, `search` and `execute`, that run the agent's
  JavaScript in a sandbox against Botgma's tools. A whole screen takes one round trip, and the
  tools and instructions take about 2.5 kB instead of 30 kB. `botgma` is about 1 MB larger.
- `code` MCP tool: JSX or HTML with Tailwind classes of a screen, a component (a React
  function with its props and variants) or any layer, from the maquette's tokens; its header
  lists the other device versions, the components used and what is left to do.
- `as` (element in code: button, input, nav, h1…), `link` (prototype link to a screen or a
  URL) and `scroll` (`fixed` / `sticky`) on layers; Figma prototype links are imported as
  `link`.
- The presentation window follows `link`s like a Figma prototype, and keeps the same screen
  (same name) when switching device.
- Annotations: **Annotate** (`N`) enters annotate mode, then a click on a layer or a spot adds
  the note; notes can be edited (pin › Edit); **Notes** (`A`) lists every annotation with Show,
  Edit and Delete. The `annotations` MCP tool gains `update`.
- **Brief and Moodboard**: each maquette keeps a brief (what the app is for, its audience, key
  flows, business rules and behaviours, design direction, keywords, what to avoid, palette,
  fonts) and inspiration references (images or links, each with a note and a tag). Agents read
  and write it with the new `brief` MCP tool, `projects` open returns it, and the skills fill it
  before the first screen. The new **Moodboard** page and view show it; older maquettes get the
  page with their first brief (or `pages` ensure_standard).
- Drop images on an open maquette in the app to add them to its Moodboard.

- First launch: the welcome shows the mockups folder and "✓ Connected" once an agent has used
  Botgma; it also shows on a new Mac whose mockups folder already has mockups, until an agent
  connects. Close it with ×, **File › Connect an Agent…** shows it again.
- Install from the `.dmg`: how to get past Gatekeeper and put `botgma` on the PATH.

### Changed

- The media of the Screens view (All, Mobile, Tablet, Desktop) and the groups of Components
  are a bar at the bottom center instead of a menu.
- Screens › All loads about 40% faster (each device page is laid out once) and repaints only
  what is near the view.
- Agents spend far fewer tokens (measured on a 2,800-layer maquette): the server instructions
  went from 13.7 k to 1.8 k characters and the tool list from 15.4 k to 10.3 k, the prop syntax
  now comes from `reference` by topic; `get_tree` on a page lists sections and screens (2 k
  characters instead of 160 k) and gives props only for a node, without nulls or decimals,
  with overrides by layer name; `render` returns screens at 1× (about 4× fewer image tokens)
  and lists the screens of a page too large to read instead of a blurred image; `add` and
  `update` report only the warnings about what they touched; `components` list is one line per
  component (`name` for the details); `export_tokens` returns the file paths, not the files.
- `reference` takes a `topic`; without one it lists the topics.

- Views follow the order a design is built: Design system, Icons, Components, Screens.
- **Present** opens a separate window, like Figma's presentation view: one screen at a time at
  its format, fitted to the window or at 100%, in scenario order, with the theme switch, full
  screen and live updates. The main view stays where it was.

- Smaller app and `botgma` command (about a third lighter): optimized release builds, and two
  unused or duplicated dependencies removed.

- The canvas keeps the content in view: no more panning or zooming out into empty space.
- The layout grids button (`#`, `G`) only shows on pages that have layout grids; elsewhere it
  did nothing.
- The logo in the window has the vector handle of the app icon again.

### Security

- A mockup can no longer run scripts or load anything from the network in the app: its pages
  now have a Content Security Policy. Before, SVG markup in a mockup (from an agent or a shared
  repository) could run JavaScript with access to the app's commands.

### Fixed

- The first mockup an agent makes opens on the page it edited instead of an empty Components
  page.
- Large maquettes render much faster: nested groups and grids no longer cost twice per level
  (a 14-level nest went from 13 ms to 0.01 ms), a page of 50 screens lays out in 15 ms instead
  of 90 ms, and layers with `backdropBlur` no longer copy every screen painted before them
  (a page of 20 frosted screens: 1.4 MB of SVG instead of 97 MB).
- PNG / PDF exports, `render` and the app's thumbnails with a lot of text: system fonts and
  the fonts of the maquettes folder are mapped once instead of reopened for every glyph
  (thumbnail of a 50-screen page: 0.5 s instead of 10 s; a page of 600 texts: 3.5 s →
  0.17 s). Downloaded fonts are written aside then moved into place.
- Rendering, outlining or measuring one layer lays out only its top-level layer when the rest
  of the page cannot change it; `get_tree` of a whole page no longer searches the page for
  every layer.

## [0.1.0] - 2026-11-27

First release.

### Added

- Maquette engine driven by AI agents through an MCP server: frames, auto-layout, components
  with variants and props, instances, variables with light / dark modes, text styles.
- Standard pages (Components, Design system, Icons, Mobile / Tablet / Desktop), component
  states, `audit` and a `reorganize` command that keeps every layer.
- Botgma desktop app (Tauri v2): live view of the maquettes, layer selection, annotations for
  the agent, agent activity, light / dark switch, ⌘K search and presentation mode.
- Export as PNG, vector PDF or SVG; design tokens to Tailwind v4 / v3, CSS variables or W3C
  JSON.
- Figma import from a `.fig` file or a Figma URL.
- Skills for agents: `botgma`, `botgma-design-system`, `botgma-figma`, `botgma-handoff`,
  `botgma-reorganize`.
- Install with Homebrew (`brew install --cask lucaslaplanche/tap/botgma`) and in-app updates
  signed with the release key.
- `botgma --version`.

[Unreleased]: https://github.com/lucaslaplanche/Botgma/compare/v0.21.1...HEAD
[0.21.1]: https://github.com/lucaslaplanche/Botgma/compare/v0.21.0...v0.21.1
[0.21.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.20.1...v0.21.0
[0.20.1]: https://github.com/lucaslaplanche/Botgma/compare/v0.20.0...v0.20.1
[0.20.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.19.0...v0.20.0
[0.19.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.18.0...v0.19.0
[0.18.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.17.1...v0.18.0
[0.17.1]: https://github.com/lucaslaplanche/Botgma/compare/v0.17.0...v0.17.1
[0.17.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.16.0...v0.17.0
[0.16.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.15.0...v0.16.0
[0.15.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.14.0...v0.15.0
[0.14.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.13.0...v0.14.0
[0.13.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.12.0...v0.13.0
[0.12.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.11.0...v0.12.0
[0.11.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.10.1...v0.11.0
[0.10.1]: https://github.com/lucaslaplanche/Botgma/compare/v0.10.0...v0.10.1
[0.10.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.5.1...v0.6.0
[0.5.1]: https://github.com/lucaslaplanche/Botgma/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.4.1...v0.5.0
[0.4.1]: https://github.com/lucaslaplanche/Botgma/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/lucaslaplanche/Botgma/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/lucaslaplanche/Botgma/tree/v0.1.0
