---
name: botgma
description: Design app or website mockups in Botgma, the local Figma-like tool driven through its MCP server (mcp__botgma__*). Use when the project has a `botgma/` folder or the user names Botgma, for a mockup, a screen, a wireframe, a landing page, a UI, a maquette, or a change to one (polishing the current look: botgma-polish; a new look altogether: botgma-directions).
---

# Designing with Botgma

The user watches live in the Botgma app and answers with annotations and project.md.
`botgma.reference({topic: "…"})` gives the syntax: only the topics you need, once per session.
Chain the calls of one step in one `execute` and return only what you need:

```js
// A screen in one add, then its render (attached as an image).
async () => {
  const project = "kwitzy";
  const added = await botgma.add({project, page: "Mobile", nodes: [{name: "Expenses", w: 390, h: 844,
    layout: "column", padding: "$space.4", gap: "$space.4", fill: "$color.bg", children: [
      {name: "Title", text: "Expenses", textStyle: "h1"},
      {name: "Dinner", of: "Expense row", props: {label: "Dinner", amount: "42,00 €"}, w: "fill"}]}]});
  return await botgma.render({project, id: added.match(/n\d+/)[0]});
}
```

## project.md comes first

Every maquette has `botgma/project.md`, written with the user (who may edit it too); its
sections: `botgma.reference({topic: "brief"})`. Read it before you design, code, improve or
fix (`botgma.brief({action: "files"})`), and again when the user says they changed it. It
wins: when a screen disagrees with it, follow it and say so.

Keep it true as you work, one section at a time (`botgma.brief({action: "write", name:
"project.md", section: "Decisions", text})`, or `append: true`), and short: the current
state, never a log of your steps.

- A decision as soon as it is made, newest first: the date, what and why, the options left
  aside, where it was settled (a note, an alternative kept, the chat).
- Open questions, one `- ` item each, moved to Decisions once answered.
- Code when you find or change it, and the constraints the user names.

## Workflow

1. **Locate**: `botgma.projects({action: "list"})`, then `open` the one the user means (an
   existing code project: `open` its `folder`, then the `botgma-from-code` skill), or
   `create` one. Only `botgma/` is yours to change.
2. **Project**: if `project.md` is still the template, write it with the user, then ask them
   to check `botgma/project.md` before you design.
3. **Inspiration**: references for the look `project.md` describes
   (`botgma.brief({action: "add", references})`); the Inspiration page shows them.
4. **Directions** (new project): the `botgma-directions` skill. The user keeps one.
5. **Foundations**: in the version kept, variables (light/dark), text styles and components
   with every state: the `botgma-design-system` skill.
6. **Screens**: on a device page, one titled `section` per flow, numbered in the order of the
   journey ("1 · Sign in", "2 · Home"…, no gap), its screens in the order of the steps; each
   screen a named frame built from instances and variables. A state of a screen (empty,
   loading, error, a dialog or toast it opens) is named "Screen · state" and sits right after
   its screen, in its flow: `add` puts it there when you give no `index`; never a catch-all
   section of states. Only the devices `project.md` asks for.
7. **Notes and proposals**: fix the user's notes with the `botgma-annotations` skill. Your
   proposals and questions go in notes (`botgma.annotations({action: "add", text})`). One
   bigger than a tweak (another layout, palette or flow, options to compare) goes in an
   alternative: `botgma.versions({action: "create", from: 0, description})`, design it there
   and add its note while it is current. Switch back to the version you started on when you
   are done. When the user keeps an alternative, they make it the default in the app
   (Versions › Set default); write it, or its drop, in Decisions.
8. **Check every screen** you touched (all of them after a change to a component, a variable
   or a text style) against this list: nothing cut or overlapping, every text fits, the same
   element looks the same on every screen, states and names match their flow. While you fix,
   `render` the layer you changed (its `id`: a card, a header), not its whole screen: a
   smaller image costs fewer tokens. Then `render` each screen once, at most 8 per
   `execute`, and `botgma.audit()`, and fix what they show with one `update` carrying every
   patch.
9. **Polish** (the `botgma-polish` skill) before you hand them over.
10. **Hand over**: `show` the screen and say what you made and where. Once the user validates
    the screens, the build follows (`botgma-handoff` skill).

## Design choices

- The maquette comes before the code: a new screen or a change of the UI is drawn here and
  validated by the user, then built.
- Draw what was asked: no helper copy, status bar, divider or section the user did not ask
  for; propose it in a note.
- Reuse before you create: `botgma.components({action: "list"})` first; anything drawn a
  second time becomes a component. How components grow (variants, props, following their
  text): the `botgma-design-system` skill, Components.
- Auto-layout everywhere and spacing on the scale: `botgma.reference({topic: "layout"})`.
- Change layers with `update`: a patch with `children` replaces them all, so add a layer to a
  frame with `botgma.add({parent, index, nodes})`. Prefer `update` over delete + add; never
  edit the maquette's JSON files by hand.
- Ground every choice in the subject and its real content (names, prices, dates in the
  user's language), never lorem ipsum.
- Avoid the generated look (`botgma-directions`, The generated look) unless `project.md` asks
  for it.
- Structure is information: borders, dividers, numbers and labels say how content is grouped;
  drop the ones that only decorate.
- One of each on every screen of a device: one primary button style, one content width, one
  side margin; radii, shadows and colors by role (`botgma-design-system`, Consistency).
- Spend boldness in one place; keep the rest quiet. Visible focus on everything interactive.
- Words are design: buttons say what happens ("Save changes", not "Submit"), one action keeps
  one name through a flow, labels use the user's words, not the system's.
- Symbols are icons (`{"icon": "check"}`, Lucide, search with `icons`), never text glyphs.
- A new layout for the whole maquette (a mode removed, another navigation) keeps every
  screen and situation: list them first (each section's screens, plus every dialog, menu,
  panel, toast, first-launch, empty, loading, error and narrow-window case, from the code
  when there is some), carry each one over, delete an old screen only once its replacement
  exists, then compare the two lists. Notes and names follow: none describes the old layout.
- The same screen on several devices keeps the same name; `note` on a layer says what it does
  (the handoff reads it).
