---
name: botgma
description: Use when designing or changing mockups in Botgma (a project with a `botgma/` folder, or the user names Botgma): a screen, a flow, a wireframe, a landing page, a UI change, or tidying a maquette whose pages became messy.
---

# Designing with Botgma

The user watches live in the app and answers with annotations and `project.md`.
`botgma.reference({topic})` gives the syntax: only the topics you need, once per session.
Chain the calls of one step in one `execute` and return only what you need:

```js
// A screen in one add, then its render (attached as an image).
async () => {
  const project = "kwitzy";
  const added = await botgma.add({project, page: "Mobile", nodes: [{name: "Expenses", w: 390, h: 844,
    layout: "column", padding: "$space.container", gap: "$space.gap", fill: "$color.bg", children: [
      {name: "Title", text: "Expenses", textStyle: "h1"},
      {name: "Dinner", of: "Expense row", props: {label: "Dinner", amount: "42,00 €"}, w: "fill"}]}]});
  return await botgma.render({project, id: added.id});
}
```

## 1. Before you draw

- **project.md wins**: read it (`botgma.brief({action: "files"})`) before you design, code or
  fix, and again when the user says they changed it; when a screen disagrees with it, follow
  it and say so. Keep it true, one section at a time (`brief` action=write with `section`):
  each decision as soon as it is made, newest first (date, what and why, options left aside,
  where it was settled); open questions, one `- ` item each; the code you find or change; the
  constraints the user names. The current state, never a log of your steps.
- **Locate**: `botgma.projects({action: "list"})`, then `open` the one the user means (a code
  project: `open` its `folder`, then the `botgma-from-code` skill), or `create` one. Only
  `botgma/` is yours to change. A `project.md` still the template: write it with the user and
  ask them to check it before you draw.
- **New project**: references for the look (`brief` action=add), then the `botgma-directions`
  skill (the user keeps one), then the `botgma-design-system` skill in the version kept.

## 2. Screens

- On a device page, one titled `section` per flow, numbered in the order of the journey
  ("1 · Sign in", "2 · Home"…, no gap), its screens in the order of the steps. A state of a
  screen (empty, loading, error, a dialog or toast it opens) is named "Screen · state" and
  sits right after its screen (`add` puts it there when you give no `index`). Only the
  devices `project.md` asks for; the same screen keeps its name on every device.
- Build from instances and variables; `note` on a layer says what it does (the handoff reads
  it). Change layers with `update` (a patch with `children` replaces them all; add a layer
  with `add` and `parent`, `index`); never edit the maquette's JSON files by hand.
- Draw what was asked: no helper copy, status bar, divider or section the user did not ask
  for; propose it in a note. Real content in the user's language (names, prices, dates),
  never lorem ipsum. Words are design: a button says what happens ("Save changes"), one
  action keeps one name through a flow. Symbols are icons (`{"icon": "check"}`), never text
  glyphs. Borders, dividers and labels only where they say how content is grouped.
- One of each on every screen of a device: one primary button style, one content width, one
  side margin. Spend boldness in one place. Avoid the generated look
  (`botgma-directions`) unless `project.md` asks for it.
- A new layout for the whole maquette (a mode removed, another navigation) keeps every
  screen and situation: list them first (each section's screens, plus every dialog, menu,
  panel, toast, first launch, empty, loading, error and narrow-window case, from the code
  when there is some), carry each one over, delete an old screen only once its replacement
  exists, then compare the two lists.

## 3. Components only where they save work

`botgma.components({action: "list"})` first: reuse, and grow what exists with a variant or a
prop. A component is for an element that two screens or more show, or a control with states.
A part drawn on one screen stays in that screen, and a row or grid that only arranges
instances stays a frame: `audit` lists the structures repeated on several screens and the
components used once. How to build one: the `botgma-design-system` skill.

## 4. Change once, then fix every screen

A change to a variable, a text style, a main component or the spacing, radius or shadow rule
reaches every screen:

1. Find what it reaches: `components` action=list gives each component's instances; for raw
   values, filter `get_tree({id, format: "json"})`.
2. Change it at the source (the variable, the style, the main); what still holds a raw value
   gets the variable, every patch in one `update`.
3. While fixing, `render` the layer you changed (its `id`, a smaller image); then `render`
   every screen it reaches, once, at most 8 per `execute`, and `botgma.audit()`.
4. Check each one: nothing cut or overlapping, every text fits, the same element looks the
   same on every screen, states and names match their flow. Fix with one `update`.

## 5. Notes, proposals and alternatives

The user's notes: the `botgma-annotations` skill. Your proposals and questions go in notes
(`botgma.annotations({action: "add", text})`). One bigger than a tweak (another layout,
palette or flow, options to compare) goes in an alternative:
`botgma.versions({action: "create", from: 0, description})` (one short sentence, 80
characters at most); design it there, add its note while it is current, then switch back to
the version you started on. The user keeps one by
making it the default in the app (Versions › Set default); write the choice in Decisions.

## 6. Hand over

Check the look (`botgma-design-system`, Check the look), then `show` the screen and say what
you made and where. Once the user validates the screens, the build follows
(`botgma-handoff`).

## Tidy a messy maquette

When the user asks to reorganize or tidy, nothing is deleted or renamed:

```js
async () => {
  const project = "kwitzy";
  const report = await botgma.pages({project, action: "reorganize"});
  const states = await botgma.components({project, action: "states"});
  return [report, states, await botgma.audit({project})].join("\n---\n");
}
```

`reorganize` adds the standard pages with their English names, moves every main component to
the Components page (a main drawn in a screen leaves an instance in its place) in the section
of the device it is specific to (else Shared), turns the row titles of the device pages into
scenario sections and arranges the sets. Then `render` the device pages and the Components
page, fix what looks wrong with `update` / `move` ("Screens out of order": move them in the
order of Screens above), list what looks useless and ask. Tell the user what moved, and that
`botgma.history({action: "undo"})` reverts it all.
