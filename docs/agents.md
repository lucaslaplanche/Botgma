# Botgma for agents (MCP)

Botgma's MCP server is the `botgma` binary run as `botgma mcp` (stdio). Any MCP client works:
Claude Code, Codex, Cursor… The app shows which agent is working (the name comes from the
client, e.g. "Claude Code", "Codex").

## Setup

Add an MCP server named `botgma` whose command is `botgma mcp` (stdio), with your agent's own
command or settings. With Homebrew, `botgma` is on the PATH; otherwise use the binary inside
the app, `/Applications/Botgma.app/Contents/MacOS/botgma` (the app's welcome screen shows the
full command). Most clients take a JSON config like this one (Cursor, Claude Desktop…):

```json
{ "mcpServers": { "botgma": { "command": "botgma", "args": ["mcp"] } } }
```

Claude Code: `claude mcp add --scope user botgma -- botgma mcp`. The server runs in
[code mode](#code-mode); a client that writes no code takes `botgma mcp --tools`.

That is all: the workflows (skills) come through the server, nothing else to install
([Skills](#skills)).

The server instructions are short: the workflow and rules of
[`instructions.md`](../crates/botgma-cli/src/instructions.md) (both modes), then in code mode
how its scripts call the tools (`INSTRUCTIONS` in
[`code_mode.rs`](../crates/botgma-cli/src/mcp/code_mode.rs)), then the task → skill list built
from `skills::ALL`. The prop syntax comes from the `reference` tool by topic (node, layout, variables, text, style, media, components, brief,
code, export, figma, or all): [`reference.md`](../crates/botgma-cli/src/reference.md).

## Code mode

`botgma mcp` offers two tools instead of one per operation, after Cloudflare's
[Code Mode](https://blog.cloudflare.com/code-mode-mcp/). Both take `code`, a JavaScript async
arrow function:

- `search` gets `api` (every tool: name, description, input schema) and `reference` (the prop
  reference), and returns what the agent needs from them.
- `execute` gets `botgma`, one method per tool, each returning a Promise:
  `await botgma.add({page: "Mobile", nodes: […]})` gives the tool's text, and a failed call
  rejects, so `try`/`catch` a step that may fail (`.then` / `.catch` work too); a rejection
  nothing handles fails the run, so await every call. `add`, `update`, `duplicate`, `find` and
  `projects` (open, create, duplicate) also give fields on their text: `added.id` (the first
  node), `.ids`, `.layers` (`add`: the id of each named layer by its path of names,
  `added.layers["Home/Header/Title"]`), `opened.project`, and `find`'s `hits`). Those answers are String objects: the text
  still reads (`.match`, `.includes`, returned as it is), but `typeof` says `"object"` and
  `===` compares objects; `${r}` or `String(r)` is the text. The result must be plain JSON (a string,
  a number, an object of them). Each call is one step of `history`. Images (`render`, `render:true`) are attached after the text and
  read `[image N]` in it; `console.log` output is returned too.

`botgma mcp --tools` lists one tool per operation instead, for clients that write no code
(`--code-mode`, from older setups, changes nothing). The skills show each step's calls as
`execute` code ([Skills](#skills)).

Every tool call is a round trip
that sends the whole conversation to the model again, and a long session of fixes makes
hundreds of them: `execute` chains a task's calls (build a screen, read its tree and render
it) and returns only what the agent asks for. A change to many layers reads them as JSON
(`get_tree` `format: "json"`), filters them in the code and patches them in one `update`, with
no file read and no batch copied back into the conversation:

```js
async () => {
  const ups = [];
  const walk = (n) => { if (n.of === "Button") ups.push({id: n.id, variant: {kind: "primary"}}); (n.children || []).forEach(walk); };
  walk(JSON.parse(await botgma.get_tree({id: "n12", format: "json"})));
  await botgma.update({updates: ups});
  return ups.length;
}
```

`botgma mcp --tools` suits agents that write little code: each call shows on its own.

The code runs in QuickJS without its std/os modules: no file system, network, environment or
timers, a fresh runtime per call, 10 s of JavaScript (time inside the tools not counted),
64 MB, 100 kB of returned text, 200 tool calls and 8 images per `execute`. The tools it calls
act as with `--tools` (`export` still writes its file).

## Everything the app does, the agent can do

| In the app | MCP tool |
| --- | --- |
| Pick a maquette, change view | `projects` action=open, `show` (a suggestion: the user's view never jumps) |
| Theme switch (light / dark) | `show`, `render`, `export` with `mode` |
| Open a project folder (new or existing) | `projects` action=open `folder` (or create with `folder`) |
| Import a `.fig` file | `import_figma` file=… (or a file in `~/.botgma/inbox`) |
| Export PNG / WebP / PDF / SVG | `export` (format, path, scale (default 3), mode; an existing file outside `botgma/exports/` only with `overwrite: true`) |
| See a screen | `render` (returns a PNG) |
| Inspect a layer | `get_tree` (ids, names, texts, sizes; props with `props: true`) |
| Search | `projects` action=list, `pages`, `get_tree` |
| Select a layer | `selection` reads what the user selected |
| Annotations (yours, and the agent's notes you answer) | `annotations` list / start (the note being fixed: its pin rings) / resolve / add / update / reply; the `botgma-annotations` skill does them all |
| A note's version (its tag) | `annotations` list says the version of each note (the one current when it was written, for good); the agent switches to it (`versions`) before fixing it |
| Export design tokens | `export_tokens` (Tailwind v4, CSS, JSON; a Tailwind v3 project takes the CSS variables) |
| Code of a screen or component | `code` (JSX or HTML with Tailwind classes from the tokens; a screen's device versions merged with `md:` / `lg:`) |
| Describe the project (the card of a new project), `project.md` | `brief` files / write (`project.md`, and documents in `docs/`) |
| Versions: the default one and alternatives to compare | `versions` list / create (from a version, with a description) / switch / describe any version (no titles: Default, then numbers; the agent writes the descriptions, never empty, one short sentence of at most 12 words; the user edits them); **Set default** stays the user's; the agent edits the current version, and its `history` starts over at each switch |
| Inspiration page (drop images) | `brief` get / set / add / remove (references) |
| — (no undo in the app) | `history` undo / redo |

The agent also edits: `brief`, `add`, `update`, `delete`, `move`, `duplicate`, `variables`, `styles`,
`components`, `icons`, `fonts`, `pages` (incl. `reorganize`), `audit`, `skills`.

## Working with the user

- **project.md**: the user says what the project is for and how it will be made, in the chat
  or in `botgma/project.md` (in their editor). Every agent reads it first (`brief`
  action=files, which names the other documents without their text) and keeps it current
  (action=write with `section`, e.g. Decisions, or `append`) and short (older decisions in
  `docs/decisions.md`; past 8,000 characters `files` asks to move them): the decisions as
  they are made (the user's answer to a note, an alternative kept or
  dropped), the open
  questions, and the Code section (where the screens and components are drawn, how to run and
  test), so a design agent and a coding agent pick up where the other stopped, and a later one
  can improve or fix the project. After project.md, `files` says what to do with it now (the
  template to fill, older documents to reorganize), the maquette's alternatives and the
  project files that draw its layers. The agent then proposes graphic directions as
  alternatives (`versions` action=create; the `botgma-directions` skill), and keeps the screens
  in line with project.md and the version the user kept. `projects` action=open lists the
  documents and returns the references.
- **Which maquette**: a session keeps the project it works on (the last `project` it named, at
  first the maquette of its folder), even when the user opens another one in the app; a result
  then says which one the app shows. `project` takes the project's id or its folder; a layer
  inside an instance, as a note names it (`n12/n3`), works as an id in `get_tree` and `show`. A git
  worktree of a project (`git worktree add`) has no maquette of its own: opening it, or an agent
  started in it, works on the main checkout's.
- **Selection**: "change this" means the layer returned by `selection`.
- **Annotations**: the user pins notes in the app. List them with `annotations`, make each
  change, and resolve it (`annotations` action=resolve) as soon as it is done, not all at the
  end: its pin goes away, so the user sees the progress live. The app keeps it under **Done**,
  where the user can reopen it: it comes back among the notes, as edited (a new request). The agent leaves its own
  proposals and questions as notes (`annotations` action=add, on a layer, a spot or the whole
  maquette); the app lists them in a tab of their own, where the user answers them. The
  answers show under each note in `annotations` list: the agent acts on them (or answers with
  action=reply), then resolves the note. The user can also hand notes to an agent app installed
  on their computer (T3 Code, Claude Code, Codex: [Annotations](app.md#annotations)): a new
  thread gets them in its first message, and the list marks them "sent to …" so that other
  sessions leave them to it. A note keeps its T3 Code thread (the one it was sent to, or the
  one of the agent that last added or answered it from T3 Code, by `T3CODE_THREAD_ID`): the
  user's replies to it come to that thread as its next message. Notes, replies and version descriptions are Markdown, rendered
  in the app ([Annotations](app.md#annotations)). Every call on a maquette ends with "(the
  user wrote N new note(s) or replies …)" while the user wrote some since the agent last
  listed them, so it hears of them without being told to look.
- **Show, don't move**: `show` offers the user a shortcut ("<agent> suggests …"); the app never
  moves the view by itself.
- **Undo**: only through `history`.
- **Background work**: the MCP server and the app run at a low priority (macOS "utility"
  QoS), one heavy render at a time, and the app refreshes only the view the user is on, less
  often when it is in the background, never when hidden. The Mac stays usable while the agent
  works.

## Few tokens

Every session pays for the server instructions and the tool list (about 25 k characters in
all with `--tools`; far less in [code mode](#code-mode), whose two tools replace the tool
list); the rest is paid only when used:

- the prop syntax comes from `reference` by topic;
- `get_tree` on a page lists its sections and screens; with a screen `id` it gives the layers
  with their names, texts and sizes in whole pixels (a position only where no auto-layout
  places the layer, and the child count of a layer cut by `depth`), and their props with
  `props` (compact: no nulls, whole numbers, overrides by layer name); `format: "json"` gives the authored nodes for code to
  filter ([code mode](#code-mode)). The `get_tree` text (the outline, and with `--tools` the
  JSON too) is cut at 24 k characters with a hint; an `execute` result at 100 kB
  ([code mode](#code-mode));
- `render` returns PNGs at 1× (about w × h / 750 tokens for the model), and a page too large to
  read lists its screens instead of returning a blur; the same image as the session's last
  render of that layer or page is not sent again (`force: true` sends it);
- `find` locates layers by name, text (an instance's props included), component (`of`), type
  or `source` file on every page, one line each with its screen and page, rather than reading
  trees to find them;
- `add` (and `update` with new children) outlines the new layers two levels deep; code mode's
  `layers` names every id;
- `add` / `update` report only the warnings about the layers they touched, and name the other
  drawings of a screen whose layers they changed (the same name on another device page, and
  its states for a screen) that the batch left as they were; an `update` of more
  than 3 layers answers in one line (`outline: true` lists them);
- `history` refuses a call without `action` rather than undo a step;
- `brief` action=files gives project.md and the names of the other documents; action=write
  changes one `section` or appends, so a decision never resends the whole document;
- arguments agents often get wrong are understood rather than refused: `id` for `ids`,
  `variables` action=list, `versions` describe without `id` (the current version) or with
  `version`, `name` for `names` in `variables` delete, a `reference` topic by another word
  (the topic that says it most); `variables` delete refuses an argument it does not read
  rather than delete more than asked;
- `components` list gives one line per component (its instance count and the first sentence of
  what it is for; `name` gives the whole description),
  `export_tokens` the file paths, not their content.

## Skills

Seven workflows, written in [`skills/`](../skills) and built into the `botgma` binary, so they
always match its tools:

| Skill | Prompt | For |
| --- | --- | --- |
| `botgma` | `design` | designing and changing screens, components only where they save work, fixing every screen a change reaches, tidying a messy maquette |
| `botgma-annotations` | `annotations` | fixing every open annotation, resolving each one when done |
| `botgma-design-system` | `design-system` | variables with modes, text styles, components, tokens; one rule for containers and elements (spacing, radius and shadow in role variables), and checking the look against reference products |
| `botgma-directions` | `directions` | proposing graphic directions from the styles most used in web and service apps (minimal, flat, soft cards, bento, dark dense, editorial, bold blocks), each an alternative with its key screen |
| `botgma-figma` | `figma` | importing a `.fig` file or a Figma link |
| `botgma-from-code` | `from-code` | the maquette and project.md of an existing app |
| `botgma-handoff` | `handoff` | turning screens into code with Tailwind |

Every MCP client gets them, with nothing to install:

- **By the agent**: the server instructions map each task to its skill, and the agent reads it
  before starting: `await botgma.skills({action: "read", name})` in `execute` (the `skills`
  tool with `--tools`; action=list lists them).
- **By the user**: each skill is also an MCP prompt, a command that puts the workflow in the
  conversation. Claude Code lists them as `/botgma:annotations (MCP)` (or type
  `/mcp__botgma__annotations`).

In Claude Code, `skills` action=install also adds them to `~/.claude/skills` (or `path`), so
Claude Code picks them by itself and shows them as `/botgma-annotations`, and adds the hook
below. Each installed `SKILL.md` keeps the skill's name and description and reads the
workflow from the server (`botgma.skills({action: "read", name})`), so it always matches the installed app; a
skill linked there by a source install (`mise run install`) is left as is.

## Code and maquette in step

A screen or component built from a project's code names the file that draws it: `source`, a
path in the project (`src/components/Button.tsx`). The `code` tool lists those files, so the
code reuses them, and an agent that changes a project's UI code updates the layers with that
`source` (or adds the new screen or component) right away (MCP instructions).

In Claude Code, `botgma.skills({action: "hook"})` (ask the agent to "add the Botgma hook";
the agent offers it once; also `botgma hook install`, `skills` action=install and
`mise run install`) adds a `PostToolUse`
hook to `~/.claude/settings.json`: after each `Edit` or `Write` of UI code (components,
templates, styles) in a project that has a maquette, `botgma hook` tells the agent
which layers draw that file, or that the maquette does not show it yet, so the maquette is
updated in the same turn. It says nothing for other files and never blocks an edit.

Only when the user asks for it, `botgma.skills({action: "stop_hook"})` (or `botgma hook
install --stop`) adds a `Stop` hook running the same `botgma hook`: when the agent is about to
stop and the user wrote new notes or replies on the maquette of its folder since the session
started (or since the hook last said so), it goes on to read and fix them. Each note is said
once, and a stop the hook already made go on is let through, so the agent can always stop.
