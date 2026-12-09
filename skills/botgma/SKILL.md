---
name: botgma
description: Design app or website mockups in Botgma, the local Figma-like tool driven through its MCP server (mcp__botgma__*). Use when the project has a `botgma/` folder or the user names Botgma, for a mockup, a screen, a wireframe, a landing page, a UI, a maquette, a change to one, or to polish, audit or improve the look of the current design (a new look altogether: botgma-directions).
---

# Designing with Botgma

The user watches live in the Botgma app and answers with annotations and project.md.
`botgma.reference({topic: "…"})` gives the syntax: only the topics you need, once per session.

## Calls

These skills write calls as `botgma.<tool>({...})`: in code mode, `await` them inside
`execute`; a failed call throws, so wrap a step that may fail in `try`/`catch` (with
`botgma mcp --tools`, call the tool with the same arguments). Chain the calls of one step in
one `execute` (every round trip resends the whole conversation) and return only what you
need. Name `project` in every call: the id a result gives (`active project: <id>`), which can
differ from the folder's name.

```js
// One step in one round trip: a screen in one add, then its render (attached as an image).
async () => {
  const project = "kwitzy";
  try {
    const added = await botgma.add({project, page: "Mobile", nodes: [{name: "Expenses", w: 390, h: 844,
      layout: "column", padding: "$space.4", gap: "$space.4", fill: "$color.bg", children: [
        {name: "Title", text: "Expenses", textStyle: "h1"},
        {name: "Dinner", of: "Expense row", props: {label: "Dinner", amount: "42,00 €"}, w: "fill"}]}]});
    return await botgma.render({project, id: added.match(/n\d+/)[0]});
  } catch (e) {
    return `failed: ${e.message}`;
  }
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
   or a text style): `render` them, at most 8 per `execute`, and read each against this list:
   nothing cut or overlapping, every text fits, the same element looks the same on every
   screen, states and names match their flow. Fix with one `update` carrying every patch,
   render again, then `botgma.audit()` and fix what it lists.
9. **Polish** (below) before you hand them over.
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

## Polish

Do it before you hand screens over, and when the user asks to polish, audit or improve the
current look (choosing a new look is `botgma-directions`).

- **Scope**: the look only; a new screen, feature or copy goes in the open questions.
- **References**: two to four best-in-class products of the same domain and audience (the
  Library's, or ones the user confirms, added with `botgma.brief({action: "add",
  references})`). `render` page Inspiration once to see them.
- **Look**: `render` each screen in each mode (`mode: "dark"`) and device, at most 8 per
  `execute`.
- **Check**: go through the categories below; for each failed check, a located fix: screen,
  layer, current value → new value ("Price: 15 → 17 px, weight 600"). Where a reference does
  better (density, hierarchy, type), say what and copy the principle, not the product.
- **Fix at the source**: a variable, a text style or a main component, so every screen
  follows; when one screen needs another look, a variant of the main. One `update` with every
  patch, then `render` again.
- **Loop** until every check passes. After three rounds without fewer failures, stop and
  tell the user what blocks.
- **Report** each change numbered and measured (1. body 15 → 16 px, 2. card radius 6 → 12).

The categories:

- **Typography**: 2–3 sizes per screen; body 15–17 px on mobile, line height 1.4–1.6, titles
  tighter (1.1–1.25) with slightly negative tracking, never under 1.05 (accents and
  descenders get cut); lines of 45–75 characters on desktop.
- **Spacing**: on the scale (`botgma.reference({topic: "layout"})`, Spacing); more space
  between groups than inside them; the same side margins on every screen of a device (16–24
  on mobile); on tablet and desktop, the content in a centered column (`maxW`) rather than
  wider margins.
- **Hierarchy**: the one thing the user came for is the largest or heaviest; weight and color
  before size.
- **Contrast**: text ≥ 4.5:1 (≥ 3:1 from 24 px, or 19 px bold), icons, borders of fields and
  focus rings ≥ 3:1, in both modes. Nothing measures it for you: compute the WCAG ratio of
  each text/background pair from `botgma.variables({action: "get"})`.
- **Radius, borders, color, dark mode**: `botgma-design-system`, Consistency.
- **Usability**:
  - every screen of a flow has its states: empty (saying what to do first), loading, error
    with a way out, success, and full or very long content; no dead end: each screen offers
    the next step or a way back, and each action says what happened;
  - one focal point and one primary action per screen, one or two secondary ones, the rest in
    a menu; five entries at most in a tab bar;
  - targets at least 44 × 44 on mobile and 24 on desktop, 8 apart;
  - forms: a visible label on every field, the error next to its field saying how to fix it,
    a loading button that keeps its label; a destructive action asks or can be undone;
  - status never by color alone (an icon or a word too);
  - real content: long names and translations, large numbers (tabular figures when they are
    compared), missing values.
