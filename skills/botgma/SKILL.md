---
name: botgma
description: Design app or website mockups in Botgma, the local Figma-like tool driven through its MCP server (mcp__botgma__*). Use when the user asks for a mockup, a screen, a wireframe, a landing page, a UI, a maquette, or to change an existing maquette, and whenever the maquette MCP tools are available for design work.
---

# Designing with Botgma

Botgma is a local design tool: you edit through the `botgma` MCP tools, the user watches
the result live in the Botgma desktop app (read-only: pan, zoom, pick a maquette, select,
annotate, export, light/dark switch, `G` for grids). The app has no undo: undo is yours
(`history`).
Maquettes are folders in the user's maquettes workspace (`workspace` tool → path), one per
maquette, meant to be committed to git.

The server instructions give the workflow; the prop syntax comes from the `reference` tool, by
topic (`reference {topic: "node, layout, components"}`): read only the topics you need, once
per session.

## Structure of a maquette

Every maquette is created with seven standard pages (`pages` action=ensure_standard adds the
missing ones to an older maquette):

| Page | Content |
|---|---|
| Moodboard | generated from the brief: goal, audience, flows, rules, design direction, palette, fonts and inspiration images (read-only: change it with `brief`) |
| Components | every main component, auto-arranged in Figma-like sets (dashed purple frame, one column per state); components specific to one media go in its section (Mobile / Tablet / Desktop) |
| Design system | generated: variables per collection and mode, text styles, spacing, radius, shadows (read-only) |
| Icons | generated: icon components and the Lucide icons used (read-only) |
| Mobile / Tablet / Desktop | screens only, at 390 / 768 / 1440 px wide, grouped by scenario |

Device pages may stay empty: only fill the sizes the user asked for.

## What the user points at

- `selection`: the layer the user selected in the app. "Change this", "make it bigger" mean it.
- `annotations`: notes the user pinned on the maquette ("more spacing here"). Read them when
  you start on a maquette, make each change, then `annotations` action=resolve with the ids you
  fixed: the pins disappear in the app. `annotations` action=add pins a question for the user.

## Workflow

1. **Locate**: `projects` action=list (or `workspace` action=info). Open the maquette the user
   means (`projects` action=open suggests it in their viewer and returns its brief), or create
   one.
2. **Brief and moodboard**: before the first screen, make sure the brief answers what the app
   is for (`goal`), for whom (`audience`), its key `flows`, its business `rules` and
   behaviours, and the design `direction` (`keywords`, `avoid`, `colors`, `fonts`). Ask the
   user what is missing, then `brief` action=set. Gather inspiration with `brief` action=add
   `references` (image paths or URLs, each with a `note` on what to take from it and a `tag`);
   the user can also drop images on the Moodboard view. `render {page: "Moodboard"}` shows
   them. Every later choice follows the brief: screens cover the flows and respect the rules.
3. **Foundations** — see the `botgma-design-system` skill: variables (colors with
   light/dark modes, spacing, radius), text styles, then components on **Components**.
4. **Components with every state**: a component that has states gets one main per state
   (`"variant": {"state": "hover"}`…): buttons default/hover/pressed/focus/disabled, inputs
   default/hover/focus/filled/error/disabled, toggles off/on/disabled. Run `components`
   action=states to see what is missing.
5. **Screens from instances**: on a device page, add one titled `section` per scenario
   (`{"type":"section","name":"Onboarding","children":[screens…]}`), each screen a named frame.
   Screens get the page width automatically (390 / 768 / 1440) and at least its height; their
   content is built from instances (`{"of": "Button", "variant": {...}, "props": {...}}`) and
   variables (`"$color.text"`), not raw values. Sections lay their screens out side by side
   and stack below each other.
6. **Check**: pass `render: true` on `add`/`update` (or call `render` with the screen `id`)
   and look at the PNG.
   Fix what is wrong with one `update` call carrying several patches. Read the warnings.
   Run `audit` before handing over: screens without instances, repeated structures that
   should be components, raw colors, texts without style, missing states.
7. **Show**: `show` with the screen id: the user's viewer offers a shortcut that zooms on it. Tell the user what you
   made and where (maquette name, page, scenario and screen names).

## Rules of thumb

- Screen height: hug (long pages) or the device height; padding 16–24 on mobile. Desktop:
  content max width ~1200, 12-column `grids` overlay.
- Spacing scale 4/8/12/16/24/32/48; radius scale 6/10/16/24; 2–3 font sizes per screen; text
  colors from variables; contrast ≥ 4.5:1 for body text (WCAG AA).
- System fonts work: `"font": "system-ui"` (San Francisco on macOS), `ui-monospace`,
  `ui-rounded`, `ui-serif`. Google Fonts are installed with the `fonts` tool.
- Real-looking content (names, prices, dates in the user's language), never lorem ipsum.
- Icons: `{"icon": "name"}` from Lucide — search names with the `icons` tool.
- Images: `{"type": "image", "src": "placeholder"}` or a local path / URL.
- Name every meaningful layer (`name`): overrides, `get_tree` and the handoff rely on names.
- Say what layers are in code: `as` on buttons, fields, nav, headings; `link` from a button to
  the screen it opens (the presentation becomes clickable); `scroll: "sticky"` on headers,
  `"fixed"` on tab bars. Same screen on several devices = same `name` on each device page.
- Prefer `update` over delete + add, so ids and history stay meaningful; `history` undoes a
  whole tool call if something went wrong.
- Never edit the maquette JSON files by hand while the tools are available.
- `note` on a layer says what it does or where it leads ("opens Expense detail"); the handoff
  reads it.

## Spend few tokens

- `get_tree` on a page lists its sections and screens; pass a screen `id` for its layers and
  props. Never dump a whole page with `depth`.
- `render` one screen (`id`, 1×); `scale: 2` only to read small details. A whole page renders
  only when it stays readable.
- Build a screen in one `add`, fix it with one `update` carrying every patch.
- `components {action: "list"}` gives one line per component; add `name` for its variants.

## Useful calls

```
projects {action: "create", name: "Kwitzy v2"}
brief {action: "set", goal, audience, flows: [...], rules: [...], direction, keywords: [...], colors: ["Ink #111"], fonts: ["Inter (body)"]}
brief {action: "add", references: [{src: "~/Downloads/shot.png", note: "Card density", tag: "layout"}]}
reference {topic: "node, layout"}                # prop syntax, only the topics needed
add {page: "Mobile", nodes: [{type: "section", name: "Onboarding", children: [...]}], render: true}
get_tree {id: "<screen id>"}                    # ids, computed sizes, props
update {updates: [{id, ...props}], render: true}
duplicate {ids: ["<screen>"]}                    # variant of a screen to the right
components {action: "list"}                     # mains, variants, props
components {action: "states"}                   # missing variants / states
audit {}                                         # component usage, raw values, states
selection {}                                     # what the user selected in the app
annotations {}                                   # the user's notes; then action: "resolve", ids
render {id: "<screen>", mode: "dark"}           # check the dark theme
show {id: "<screen id>"}
export {id: "<screen id>", format: "png"}        # file in <maquette>/exports/
```
