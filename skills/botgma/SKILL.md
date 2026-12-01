---
name: botgma
description: Design app or website mockups in Botgma, the local Figma-like tool driven through its MCP server (mcp__botgma__*). Use when the user asks for a mockup, a screen, a wireframe, a landing page, a UI, a maquette, or to change an existing maquette, and whenever the maquette MCP tools are available for design work.
---

# Designing with Botgma

You edit through the `botgma` MCP tools; the user watches live in the Botgma app and answers
with annotations and the brief. The server instructions give the pages and the node syntax;
`reference {topic: "…"}` gives the details, only the topics you need, once per session.

## The brief documents come first

Every maquette has Markdown documents in `brief/` (folders allowed), which the user edits in
the app's **Brief** view: `brief.md` says what to build, `plan.md` is your plan (its template:
the design, then the build, with a status per component and screen), and any other document
either of you adds. Read them all before designing (`brief {action: "files"}`) and again when
the user says they changed something. They win: when the structured brief, a screen or your
plan disagrees with them, follow them and say so.

## Workflow

1. **Locate**: each project is a folder (the app's code, or a new folder) with its maquette in
   `botgma/`. `projects {action: "list"}`, then `open` the one the user means; for an existing
   code project, `open` its `folder` (and the `botgma-from-code` skill to draw what exists);
   for a new app, `create` it (`folder` optional). Only `botgma/` is yours to change.
2. **Brief**: if `brief.md` is still the template, ask the user what to build (or let them
   write it in the Brief view) and write it with them.
3. **Plan**: fill `plan.md`: one Screens row per screen of each key flow, empty, error and
   confirmation states included, on the devices the brief asks for; the components they need;
   the open questions. `show {page: "brief"}` and ask the user to check it before you design.
   Keep it current: a status per row, answers under Questions, choices under Decisions.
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
8. **Annotations**: fix the user's notes one at a time and resolve each right after its fix
   (`annotations {action: "resolve", ids}`): its pin disappears, so the user follows your
   progress. Read them again before each one: the user may add or edit notes while you work.
9. **Check**: `render` what you changed, fix it with one `update` carrying every patch, then
   `audit` (missing instances, raw values, missing states, symbols written as text).
10. **Hand over**: `show` the screen, set its Design status to `review` in `plan.md`, and say
    what you made and where. Once the plan's screens are `done`, the build follows its Build
    part (`botgma-handoff` skill).

## Design choices

- Ground every choice in the subject: its world, its users, its real content (names, prices,
  dates in the user's language), never lorem ipsum.
- Defaults read as generated, so use them only when the brief asks for them: a cream
  background with a terracotta accent, near-black with one acid accent, identical rounded
  cards with the same soft shadow, an uppercase label above every heading, meta joined with
  middle dots, a monospace face for small labels, "→" after button text.
- Spend boldness in one place; keep the rest quiet. Contrast ≥ 4.5:1 for text, visible focus,
  2–3 type sizes per screen.
- Words are design: buttons say what happens ("Save changes", not "Submit"), one action keeps
  one name through a flow, labels use the user's words, not the system's.
- Symbols are icons (`{"icon": "check"}`, Lucide, search with `icons`), never text glyphs:
  ✓ × + sit on their baseline, off-center in their box.
- The same screen on several devices keeps the same name; `note` on a layer says what it does
  (the handoff reads it). Prefer `update` over delete + add; never edit the maquette's JSON
  files by hand.
