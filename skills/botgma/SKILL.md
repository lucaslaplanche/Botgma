---
name: botgma
description: Design app or website mockups in Botgma, the local Figma-like tool driven through its MCP server (mcp__botgma__*). Use when the project has a `botgma/` folder or the user names Botgma, for a mockup, a screen, a wireframe, a landing page, a UI, a maquette, or a change to an existing maquette.
---

# Designing with Botgma

You edit through the `botgma` MCP tools; the user watches live in the Botgma app and answers
with annotations and the brief. The server instructions give the pages and the node syntax;
`reference {topic: "…"}` gives the details, only the topics you need, once per session.

## The brief documents come first

Every maquette has Markdown documents in `botgma/brief/` (folders allowed), which you write
with the user (they may also edit them in their editor): `brief.md` says what to build, `plan.md` is your plan (its template:
the design, then the build, with a status per component and screen), and any other document
either of you adds. Read them all before designing (`brief {action: "files"}`) and again when
the user says they changed something. They win: when the structured brief, a screen or your
plan disagrees with them, follow them and say so.

## Workflow

1. **Locate**: each project is a folder (the app's code, or a new folder) with its maquette in
   `botgma/`. `projects {action: "list"}`, then `open` the one the user means; for an existing
   code project, `open` its `folder` (and the `botgma-from-code` skill to draw what exists);
   for a new app, `create` it (`folder` optional). Only `botgma/` is yours to change.
2. **Brief**: if `brief.md` is still the template, ask the user what to build and write it with
   them.
3. **Plan**: fill `plan.md`: one Screens row per screen of each key flow, empty, error and
   confirmation states included, on the devices the brief asks for; the components they need;
   the open questions. Give the user its path (`botgma/brief/plan.md`) and ask them to check it
   before you design.
   Keep it current: a status per row (todo, doing, review, done), each open question as a `- `
   item under `## Questions` (removed once answered), choices under Decisions. The user reads
   them in plan.md, in their editor.
4. **Moodboard**: fill the structured brief from `brief.md` (`brief {action: "set"}`) and
   gather inspiration (`brief {action: "add", references}`).
5. **Directions** (new project): propose at least three graphic directions
   (`brief {action: "add", directions: [{name, note, screen}]}`), more when the user asks
   ("Another direction: …" annotation on the Moodboard). For each, first a compact plan —
   4–6 named colors, the fonts and their roles, the layout idea, the one bold element — then
   check it against the brief: anything you would draw for any similar app is a default, not
   a choice; change it. The `screen` is the project's key screen in that style, with real
   content and every kind of element (titles, text, numbers, badges, a card, a field, buttons,
   navigation). The user ticks one in the Moodboard (`brief {action: "get"}` says which); the
   others stay, so they can switch.
6. **Foundations**: from the chosen direction, variables (light/dark), text styles and
   components with every state: the `botgma-design-system` skill.
7. **Screens**: on a device page, one titled `section` per scenario, each screen a named frame
   built from instances and variables. Only the devices the plan asks for.
8. **Annotations**: fix the user's notes one at a time: `annotations {action: "start", ids}`
   when you begin one (its pin rings in the app), and resolve it right after its fix
   (`annotations {action: "resolve", ids}`): its pin disappears, so the user follows your
   progress. Read them again before each one: the user may add or edit notes while you work.
   Your own proposals and questions go in notes too (`annotations {action: "add"}`); act on the
   user's answers listed under them, then resolve them. A proposal bigger than a tweak (another
   layout, palette or flow, or options the user asked to compare) goes in an **alternative**:
   `versions {action: "create", from: 0, description}` (from the default version unless the
   user names another), design it there, then add a note saying what it tries (a note is about
   the current version, so add it while the alternative is current). The default version stays
   as it was; the user switches between them in the app's version selector. Fix each note in
   the version it is about (`annotations` list says it; `versions {action: "switch", id}`
   first), and switch back to the version the user was on when you are done.
9. **Check**: `render` what you changed, fix it with one `update` carrying every patch, then
   `audit` (missing instances, raw values, missing states, symbols written as text).
10. **Polish**: score the screens and raise them to the bar (below) before you hand them over.
11. **Hand over**: `show` the screen, set its Design status to `review` in `plan.md`, and say
    what you made and where. Once the plan's screens are `done`, the build follows its Build
    part (`botgma-handoff` skill).

## Design choices

- Ground every choice in the subject: its world, its users, its real content (names, prices,
  dates in the user's language), never lorem ipsum.
- Defaults read as generated, so use them only when the brief asks for them: a cream
  background with a terracotta accent, near-black with one acid accent, identical rounded
  cards with the same soft shadow, an uppercase label above every heading, meta joined with
  middle dots, a monospace face for small labels, "→" after button text, italic accent words
  in headlines, numbered "01 / 02 / 03" section labels, pill-shaped buttons.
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
  light / dark. No new screen, feature or copy while polishing; note those for the plan.
- **The bar**: two to four best-in-class products of the same domain, audience and language:
  the Moodboard's references, or ones you propose and the user confirms (then add them with
  `brief {action: "add", references}`). The goal is to beat each of them in every category,
  not to be better than before.
- **Look**: `render` each screen in each mode (`mode: "dark"`) and on each device it has, and
  look at the references at the same widths.
- **Score**: out of 10 per category, the screen and each reference alike, and list located
  fixes: screen, layer, current value → new value ("Price: 15 → 17 px, weight 600").
- **Fix at the source**: a variable, a text style or a main component, so every screen
  follows; an override only when one screen must differ. One `update` with every patch, then
  `render` again.
- **Loop** until every category scores 9 or more and above every reference. After three
  rounds without gain, stop and tell the user what blocks.
- **Report** each change numbered and measured (1. body 15 → 16 px, 2. card radius 6 → 12,
  3. border contrast up), so the ones that are hard to see are named.

What each category checks:

- **Typography**: 2–3 sizes per screen; body 15–17 px on mobile, line height 1.4–1.6, titles
  tighter (1.1–1.25) with slightly negative tracking; lines of 45–75 characters on desktop.
- **Spacing**: values from the scale only (`$space.*`); more space between groups than inside
  them; the same side margins on every screen of a device (16–24 on mobile).
- **Hierarchy**: one primary action per screen; the one thing the user came for is the
  largest or heaviest; blurred, the screen still shows its order.
- **Contrast**: text ≥ 4.5:1 (≥ 3:1 from 24 px, or 19 px bold), icons, borders of fields and
  focus rings ≥ 3:1, checked in both modes.
- **Radius and borders**: one radius family; a nested radius is the outer one minus the
  padding between them; separate with space first, then a border or a shadow, not both.
- **Color**: one accent for actions; red, orange and green only for states; large surfaces
  stay neutral.
- **Dark mode**: not an inversion: surfaces get lighter as they rise, accents a little less
  saturated, shadows replaced by lighter surfaces or borders; contrast checked again.
- **Usability**: touch targets at least 44 × 44 on mobile; every state drawn (empty, loading,
  error, success); each action says what happened next.
