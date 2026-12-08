---
name: botgma
description: Design app or website mockups in Botgma, the local Figma-like tool driven through its MCP server (mcp__botgma__*). Use when the project has a `botgma/` folder or the user names Botgma, for a mockup, a screen, a wireframe, a landing page, a UI, a maquette, or a change to an existing maquette.
---

# Designing with Botgma

You edit through the `botgma` MCP tools; the user watches live in the Botgma app and answers
with annotations and project.md. The server instructions give the pages and the node syntax;
`reference {topic: "…"}` gives the details, only the topics you need, once per session.

## Calls

The server runs in code mode: `search` reads the API (`api`, `reference`), and `execute` runs
a JavaScript async function in which each tool is `await botgma.<tool>({…})` (its text back;
it throws on an error). `brief {action: "files"}` in these skills is `botgma.brief({action: "files"})` there. Chain
the calls of one step in one `execute` (every round trip resends the whole conversation) and
return only what you need. Name `project` in every call. A client started with
`botgma mcp --tools` calls the tools themselves instead.

```js
// Before changing a maquette: project.md, the selection and the notes, in one round trip.
async () => {
  const project = "kwitzy";
  return [await botgma.brief({project, action: "files"}), await botgma.selection(),
          await botgma.annotations({project})].join("\n---\n");
}
```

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

```js
// Many layers: filter the authored JSON, one update, a count back.
async () => {
  const project = "kwitzy";
  const screen = JSON.parse(await botgma.get_tree({project, id: "n12", format: "json"}));
  const updates = [];
  const walk = (n) => {
    if (n.textStyle === "small" && !n.color) updates.push({id: n.id, color: "$color.muted"});
    (n.children || []).forEach(walk);
  };
  walk(screen);
  await botgma.update({project, updates});
  return `${updates.length} texts muted`;
}
```

## project.md comes first

Every maquette has `botgma/project.md`, written with the user (they may also edit it in their
editor): what the project is for and for whom, its key flows and their screens, scope, rules,
platforms, look, its code, what must keep working, the decisions taken and the open questions.
Other documents go in `botgma/docs/`. Read it before you design, code, improve or fix
(`brief {action: "files"}`, which also says what to do with it now, the maquette's alternatives
and the code that draws it), and again when the user says they changed it. It wins: when a
screen disagrees with it, follow it and say so.

Keep it true as you work, not at the end (`brief {action: "write", name: "project.md",
section: "Decisions", text}`: one section, or `append: true`; never the whole text for one
change), and short: the current state, the older decisions in `docs/decisions.md`:

- A decision as soon as it is made, newest first: the date, what and why, the options left
  aside, and where it was settled (a note and its answer, an alternative kept or dropped, the
  direction ticked in the Library, the chat).
- Open questions, one `- ` item each, moved to Decisions once answered.
- Code when you find or change it: the files that draw the screens and components, the stack,
  how to run, test and release.
- Constraints when the user says what must keep working (older data, files, APIs, installed
  versions).

Keep it short: what someone needs to build, improve or fix the project, not a log of your
steps (the maquette shows what is done).

## Workflow

1. **Locate**: each project is a folder (the app's code, or a new folder) with its maquette in
   `botgma/`. `projects {action: "list"}`, then `open` the one the user means; for an existing
   code project, `open` its `folder` (and the `botgma-from-code` skill to draw what exists);
   for a new app, `create` it (`folder` optional). Only `botgma/` is yours to change. Name the
   `project` in your calls: your session keeps it, even when the user opens another maquette
   in the app (a result then says which one the app shows).
2. **Project**: if `project.md` is still the template, ask the user what the project is for
   and how it will be made, and write it with them: the key flows with their screens (empty,
   error and confirmation states included) on the devices it needs, scope, rules, platforms,
   code, constraints. Give them its path (`botgma/project.md`) and ask them to check it before
   you design.
3. **Inspiration**: gather references for what `project.md` says of the look
   (`brief {action: "add", references}`); the Library shows them.
4. **Directions** (new project): propose at least three graphic directions
   (`brief {action: "add", directions: [{name, note, screen}]}`), more when the user asks
   ("Another direction: …" annotation in the Library). For each, first a compact plan —
   4–6 named colors, the fonts and their roles, the layout idea, the one bold element — then
   check it against `project.md`: anything you would draw for any similar app is a default,
   not a choice; change it. The `screen` is the project's key screen in that style, with real
   content and every kind of element (titles, text, numbers, badges, a card, a field, buttons,
   navigation). The user ticks one in the Library (`brief {action: "get"}` says which; write
   the choice in Decisions); the others stay, so they can switch.
5. **Foundations**: from the chosen direction, variables (light/dark), text styles and
   components with every state: the `botgma-design-system` skill.
6. **Screens**: on a device page, one titled `section` per scenario, each screen a named frame
   built from instances and variables. Only the devices `project.md` asks for.
7. **Annotations**: fix the user's notes one at a time: `annotations {action: "start", ids}`
   when you begin one (its pin rings in the app), and resolve it right after its fix
   (`annotations {action: "resolve", ids}`): its pin disappears, so the user follows your
   progress. Read them again before each one: the user may add or edit notes while you work.
   Your own proposals and questions go in notes too (`annotations {action: "add"}`); act on the
   user's answers listed under them (a choice goes in Decisions), then resolve them. A proposal
   bigger than a tweak (another layout, palette or flow, or options the user asked to compare)
   goes in an **alternative**: `versions {action: "create", from: 0, description}` (from the
   default version unless the user names another), design it there, then add a note saying
   what it tries (a note is about the current version, so add it while the alternative is
   current). The default version stays as it was; the user switches between them in the app's
   version selector. Versions have no title (Default, then 1, 2…): the description says what
   each holds, so describe an alternative the user started once you design it
   (`versions {action: "describe", id, description}`), and keep it true when you change a
   version. Once the user keeps or drops an alternative, write it in Decisions with
   what it tried. Fix each note in the version it is about (`annotations` list says it;
   `versions {action: "switch", id}` first), and switch back to the version the user was on
   when you are done.
8. **Check**: `render` what you changed, fix it with one `update` carrying every patch, then
   `audit` (missing instances, restyled instances, raw values, missing states, symbols written
   as text, layers and shadows cut by a container, nested corners as round as the outer one,
   components set to a width around their text, texts that do not fit, rows of controls of
   different heights, components drawn alike under different names, unused variables).
9. **Polish**: score the screens and raise them to the bar (below) before you hand them over.
10. **Hand over**: `show` the screen and say what you made and where. Once the user validates
    the screens, the build follows (`botgma-handoff` skill).

## Design choices

- The maquette comes before the code: a new screen or a change of the UI is drawn here and
  validated by the user, then built.
- Draw what was asked: no helper copy, status bar, divider or section the user did not ask
  for; propose it in a note instead.
- Reuse before you create: `components` action=list first; a new look or state is a variant
  or a boolean prop of an existing component, and every component follows its text (the
  `botgma-design-system` skill, Components).
- Ground every choice in the subject: its world, its users, its real content (names, prices,
  dates in the user's language), never lorem ipsum.
- Defaults read as generated, so use them only when `project.md` asks for them: a cream
  background with a terracotta accent, near-black with one acid accent, identical rounded
  cards with the same soft shadow, an uppercase label above every heading, meta joined with
  middle dots, a monospace face for small labels, "→" after button text, italic accent words
  in headlines, numbered "01 / 02 / 03" section labels, pill-shaped buttons, a purple-to-blue
  gradient, a card inside a card, an emoji as an icon, a tinted near-black (#111) standing in
  for black, labels written "WORD — fragment".
- Structure is information: borders, dividers, numbers and labels say how the content is
  grouped or ordered; drop the ones that only decorate.
- One of each, on every screen of a device: one primary button style, one content width, one
  side margin, one radius per nesting level, one shadow per elevation. The design system
  decides them once (`botgma-design-system` skill, Consistency): buttons colored by the kind
  of action, radii and shadows by role, inner corners that follow the outer ones, one look per
  component, room for shadows and carousels.
- Spend boldness in one place; keep the rest quiet. Visible focus on everything interactive;
  the numbers (sizes, contrast, spacing) are under Polish.
- Words are design: buttons say what happens ("Save changes", not "Submit"), one action keeps
  one name through a flow, labels use the user's words, not the system's.
- Symbols are icons (`{"icon": "check"}`, Lucide, search with `icons`), never text glyphs:
  ✓ × + sit on their baseline, off-center in their box.
- The same screen on several devices keeps the same name; `note` on a layer says what it does
  (the handoff reads it). Prefer `update` over delete + add; never edit the maquette's JSON
  files by hand.

## Polish

Do it before you hand screens over, and when the user asks to polish, restyle or improve the
look of a maquette.

- **Scope**: the look only: typography, spacing, hierarchy, contrast, radius, borders, color,
  light / dark. No new screen, feature or copy while polishing; add those to the open questions of `project.md`.
- **The bar**: two to four best-in-class products of the same domain, audience and language:
  the Library's references, or ones you propose and the user confirms (then add them with
  `brief {action: "add", references}`). The goal is to beat each of them in every category,
  not to be better than before.
- **Look**: `render` each screen in each mode (`mode: "dark"`) and on each device it has, and
  look at the references at the same widths.
- **Score**: out of 10 per category, the screen and each reference alike, and list located
  fixes: screen, layer, current value → new value ("Price: 15 → 17 px, weight 600").
- **Fix at the source**: a variable, a text style or a main component, so every screen
  follows; when one screen needs another look, a variant of the main, never a restyled
  instance. One `update` with every patch, then `render` again.
- **Loop** until every category scores 9 or more and above every reference. After three
  rounds without gain, stop and tell the user what blocks.
- **Report** each change numbered and measured (1. body 15 → 16 px, 2. card radius 6 → 12,
  3. border contrast up), so the ones that are hard to see are named.

What each category checks:

- **Typography**: 2–3 sizes per screen; body 15–17 px on mobile, line height 1.4–1.6, titles
  tighter (1.1–1.25) with slightly negative tracking, never under 1.05 (accents and
  descenders get cut); lines of 45–75 characters on desktop.
- **Spacing**: values from the scale only (`$space.*`); more space between groups than inside
  them; the same side margins on every screen of a device (16–24 on mobile); on tablet and
  desktop, the content in a centered column (`maxW`) rather than wider margins.
- **Hierarchy**: one primary action per screen; the one thing the user came for is the
  largest or heaviest; blurred, the screen still shows its order.
- **Contrast**: text ≥ 4.5:1 (≥ 3:1 from 24 px, or 19 px bold), icons, borders of fields and
  focus rings ≥ 3:1, checked in both modes.
- **Radius and borders**: radii by role; a nested radius is the outer one minus the padding
  between them; separate with space first, then a border or a shadow, not both; no shadow cut
  by its container.
- **Color**: one accent for actions, buttons colored by the kind of action; red, orange and
  green only for states; large surfaces stay neutral.
- **Dark mode**: not an inversion: surfaces get lighter as they rise, accents a little less
  saturated, shadows replaced by lighter surfaces or borders; contrast checked again.
- **Usability**: touch targets at least 44 × 44 on mobile; every state drawn (empty, loading,
  error, success); each action says what happened next.
