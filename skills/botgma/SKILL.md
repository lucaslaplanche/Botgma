---
name: botgma
description: Design app or website mockups in Botgma, the local Figma-like tool driven through its MCP server (mcp__botgma__*). Use when the user asks for a mockup, a screen, a wireframe, a landing page, a UI, a maquette, or to change an existing maquette, and whenever the maquette MCP tools are available for design work.
---

# Designing with Botgma

You edit through the `botgma` MCP tools; the user watches live in the Botgma app (pan, zoom,
select, annotate, export, light/dark). The app has no undo: undo is yours (`history`). The
server instructions give the pages and the workflow; `reference {topic: "…"}` gives the prop
syntax, only the topics you need, once per session.

## The brief documents come first

Every maquette has Markdown documents in `brief/`, which the user writes in the app's **Brief**
view (a new mockup opens there):

- `brief.md`: what the user wants: problem and goal, users, key flows, scope (first version,
  later, not planned), content and data, rules, platforms, constraints, look and feel.
- `plan.md`: **your** plan, in two phases. **1. Design**: direction, then a Components table
  and a Screens table (flow, screen, devices) with a Design and a Build status for each row
  (todo · doing · review · done), then what the user reviews. **2. Build**: stack and steps
  (tokens, components, screens flow by flow, data, tests and release). Then Questions and
  Decisions. The user reads it in the app and edits it to change priorities.
- any other document either of you adds (research, copy, data…).

Read them all before designing (`brief {action: "files"}`) and again when the user says they
changed something. They win over everything else: when the structured brief, a screen or your
plan disagrees with them, follow them and say so.

## Workflow

1. **Locate**: `projects {action: "list"}`, then open the maquette the user means (`open`
   suggests it in their viewer and lists its documents), or create one (`create`).
2. **Brief**: read the documents. If `brief.md` is still the empty template, ask the user what
   to build (or let them write it in the Brief view) and write it with them
   (`brief {action: "write", name: "brief.md", text}`).
3. **Plan**: fill `plan.md` from the brief: one Screens row per screen of each key flow,
   including empty, error and confirmation states, with the devices the brief's platforms
   ask for; the components those screens need; the questions the brief leaves open. Ask the
   user to check it (`show {page: "brief"}`) before you design. Keep it up to date as you go:
   a status per row, answers under Questions, choices under Decisions.
4. **Moodboard**: fill the structured brief from `brief.md` (`brief {action: "set", goal,
   audience, flows, rules, direction, keywords, avoid, colors, fonts}`) and gather inspiration
   (`brief {action: "add", references: [{src, note, tag}]}`); the user can drop images on the
   Moodboard view too.
5. **Foundations**: variables (light/dark), text styles and components with every state: the
   `botgma-design-system` skill.
6. **Screens**: on a device page, one titled `section` per scenario, each screen a named frame
   built from instances (`{"of": "Button", "variant": {…}, "props": {…}}`) and variables.
   Only the devices the plan asks for.
7. **Annotations**: when the user pinned notes (`annotations`), fix them one at a time and
   resolve each one right after its fix (`annotations {action: "resolve", ids}`): the pin
   disappears in the app, so the user follows your progress. Read them again before each one:
   the user may add or edit notes while you work.
8. **Check**: `render: true` on `add`/`update` (or `render` a screen `id`), fix with one
   `update` carrying every patch, then `audit` (missing instances, raw values, missing states).
9. **Hand over**: `show` the screen, set its Design status to `review` in `plan.md`, and tell
   the user what you made and where (maquette, page, section, screen). Once every screen of
   the plan is `done`, the build follows the plan's Build part (`botgma-handoff` skill).

## Rules of thumb

- Real content in the user's language (names, prices, dates), never lorem ipsum.
- Spacing 4/8/12/16/24/32/48, radius 6/10/16/24, 2–3 font sizes per screen, body text
  contrast ≥ 4.5:1. Mobile padding 16–24; desktop content ~1200 wide with a 12-column grid.
- Icons: `{"icon": "name"}` (Lucide, search with `icons`); images: `{"type": "image", "src": …}`;
  fonts: system fonts or Google Fonts (`fonts`).
- The same screen on several devices keeps the same name; `note` on a layer says what it does
  (the handoff reads it).
- Prefer `update` over delete + add; never edit the maquette's JSON files by hand.
