---
name: botgma
description: Design app or website mockups in Botgma, the local Figma-like tool driven through its MCP server (mcp__botgma__*). Use when the project has a `botgma/` folder or the user names Botgma, for a mockup, a screen, a wireframe, a landing page, a UI, a maquette, or a change to an existing maquette.
---

# Designing with Botgma

The user watches live in the Botgma app and answers with annotations and project.md.
`reference {topic: "…"}` gives the syntax: only the topics you need, once per session.

## Calls

In code mode, `brief {action: "files"}` in these skills is `await botgma.brief({action:
"files"})` inside `execute` (`botgma mcp --tools` calls the tools directly). Chain the calls
of one step in one `execute` (every round trip resends the whole conversation), name
`project` in every call and return only what you need.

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

## project.md comes first

Every maquette has `botgma/project.md`, written with the user (who may edit it too): what the
project is for and for whom, its key flows and screens, scope, rules, platforms, look, code,
constraints, decisions and open questions; other documents go in `botgma/docs/`. Read it
before you design, code, improve or fix (`brief {action: "files"}`), and again when the user
says they changed it. It wins: when a screen disagrees with it, follow it and say so.

Keep it true as you work, one section at a time (`brief {action: "write", name: "project.md",
section: "Decisions", text}`, or `append: true`), and short: the current state, older
decisions in `docs/decisions.md`, never a log of your steps.

- A decision as soon as it is made, newest first: the date, what and why, the options left
  aside, where it was settled (a note, an alternative kept, the chat).
- Open questions, one `- ` item each, moved to Decisions once answered.
- Code when you find or change it (files that draw the screens, stack, how to run, test and
  release), and the constraints the user names (what must keep working).

## Workflow

1. **Locate**: each project is a folder with its maquette in `botgma/` (only `botgma/` is
   yours to change). `projects {action: "list"}`, then `open` the one the user means (an
   existing code project: `open` its `folder`, then the `botgma-from-code` skill), or `create`
   a new one.
2. **Project**: if `project.md` is still the template, write it with the user (what it is
   for, key flows with their screens and states, devices, scope, rules, code, constraints),
   then ask them to check `botgma/project.md` before you design.
3. **Inspiration**: gather references for what `project.md` says of the look
   (`brief {action: "add", references}`); the Library shows them.
4. **Directions** (new project): at least three graphic directions, each an alternative
   with the key screen in its style, starting from the styles users know: the
   `botgma-directions` skill. The user keeps one; write the choice in Decisions.
5. **Foundations**: in the version kept, variables (light/dark), text styles and
   components with every state: the `botgma-design-system` skill.
6. **Screens**: on a device page, one titled `section` per flow, numbered in the order of the
   journey ("1 · Sign in", "2 · Home"…, no gap), its screens in the order of the steps; each
   screen a named frame built from instances and variables. A state of a screen (empty,
   loading, error, a dialog or toast it opens) is named "Screen · state" and sits right after
   its screen, in its flow: `add` puts it there when you give no `index`; never a catch-all
   section of states. `audit` lists what is out of order. Only the devices `project.md` asks
   for.
7. **Notes and proposals**: fix the user's notes one screen at a time, resolving each as soon
   as it is done (the `botgma-annotations` skill). Your proposals and questions go in notes
   (`annotations {action: "add"}`). One bigger than a tweak (another layout, palette or flow,
   options to compare) goes in an alternative: `versions {action: "create", from: 0,
   description}`, design it there and add its note while it is current; the default version
   stays as it was. Switch back to the user's version when you are done, and write an
   alternative kept or dropped in Decisions.
8. **Check every screen**: `render` each screen of the flows you touched (every screen when
   you changed a component, a variable or a text style: they show everywhere) and read it
   against this list: nothing cut or overlapping, every text fits, the same element looks
   the same on every screen, states and names match their flow. Fix with one `update`
   carrying every patch, render again, then `audit` and fix what it lists (containers placed
   by x/y, structures repeated instead of components, raw values and spacing, missing
   states, texts that do not fit, layers cut by their container…).
9. **Polish**: score the screens and raise them to the bar (below) before you hand them over.
10. **Hand over**: `show` the screen and say what you made and where. Once the user validates
    the screens, the build follows (`botgma-handoff` skill).

## Design choices

- The maquette comes before the code: a new screen or a change of the UI is drawn here and
  validated by the user, then built.
- Draw what was asked: no helper copy, status bar, divider or section the user did not ask
  for; propose it in a note.
- Reuse before you create: `components` action=list first (it says what each one is for and
  how often it is used); a new look or state is a variant or a boolean prop of an existing
  component, and every component follows its text (the `botgma-design-system` skill,
  Components). Anything drawn a second time becomes a component, so one change of the main
  reaches every screen.
- Auto-layout everywhere, like CSS flex: every screen and component is a row, column or grid
  with gap and padding, its layers hug or fill; nothing is placed by x/y in the flow, and
  nothing is cut. Only an overlay (a dialog, a toast, a floating bar) is `absolute`, anchored
  by `right`, `bottom` or `center`.
- Ground every choice in the subject and its real content (names, prices, dates in the
  user's language), never lorem ipsum.
- Avoid the generated look (cream and terracotta, identical rounded cards, uppercase labels
  over headings…: `botgma-directions`, 4) unless `project.md` asks for it.
- Structure is information: borders, dividers, numbers and labels say how content is grouped;
  drop the ones that only decorate.
- One of each on every screen of a device: one primary button style, one content width, one
  side margin, one radius per nesting level, one shadow per elevation, decided once in the
  design system (`botgma-design-system` skill, Consistency).
- Spend boldness in one place; keep the rest quiet. Visible focus on everything interactive.
- Words are design: buttons say what happens ("Save changes", not "Submit"), one action keeps
  one name through a flow, labels use the user's words, not the system's.
- Symbols are icons (`{"icon": "check"}`, Lucide, search with `icons`), never text glyphs:
  ✓ × + sit on their baseline, off-center in their box.
- A new look or layout for the whole maquette (a restyle, a mode removed, another layout)
  keeps every screen and situation: list them first (each section's screens, plus every
  dialog, menu, panel, toast, first-launch, empty, loading, error and narrow-window case the
  app has, from its code when it has some), carry each one over, delete an old screen only
  once its replacement exists, then compare the two lists. Its notes and names follow: none
  still describes the old layout.
- The same screen on several devices keeps the same name; `note` on a layer says what it does
  (the handoff reads it). Prefer `update` over delete + add; never edit the maquette's JSON
  files by hand.

## Polish

Do it before you hand screens over, and when the user asks to polish, restyle or improve the
look of a maquette.

- **Scope**: the look only; a new screen, feature or copy goes in the open questions.
- **The bar**: two to four best-in-class products of the same domain and audience (the
  Library's references, or ones the user confirms, then added with `brief {action: "add",
  references}`): beat each of them in every category, not just the previous version.
- **Look**: `render` each screen in each mode (`mode: "dark"`) and device, next to the
  references at the same widths.
- **Score**: out of 10 per category, the screen and each reference alike, and list located
  fixes: screen, layer, current value → new value ("Price: 15 → 17 px, weight 600").
- **Fix at the source**: a variable, a text style or a main component, so every screen
  follows; when one screen needs another look, a variant of the main, never a restyled
  instance. One `update` with every patch, then `render` again.
- **Loop** until every category scores 9 or more and above every reference. After three
  rounds without gain, stop and tell the user what blocks.
- **Report** each change numbered and measured (1. body 15 → 16 px, 2. card radius 6 → 12).

What each category checks:

- **Typography**: 2–3 sizes per screen; body 15–17 px on mobile, line height 1.4–1.6, titles
  tighter (1.1–1.25) with slightly negative tracking, never under 1.05 (accents and
  descenders get cut); lines of 45–75 characters on desktop.
- **Spacing**: values from the scale only (`$space.*`); more space between groups than inside
  them; the same side margins on every screen of a device (16–24 on mobile); on tablet and
  desktop, the content in a centered column (`maxW`) rather than wider margins.
- **Hierarchy**: the one thing the user came for is the largest or heaviest; weight and color
  before size; blurred, the screen still shows its order.
- **Contrast**: text ≥ 4.5:1 (≥ 3:1 from 24 px, or 19 px bold), icons, borders of fields and
  focus rings ≥ 3:1, checked in both modes.
- **Radius, borders, color, dark mode**: the design system's rules (`botgma-design-system`,
  Consistency): radii and shadows by role, nested corners smaller, space before a border or a
  shadow, one accent, status colors only for states, neutral large surfaces, dark mode
  composed apart rather than inverted.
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
