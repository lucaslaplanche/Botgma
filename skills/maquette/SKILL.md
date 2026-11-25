---
name: maquette
description: Design app or website mockups in maquette, the local Figma-like tool driven through its MCP server (mcp__maquette__*). Use when the user asks for a mockup, a screen, a wireframe, a landing page, a UI, a maquette, or to change an existing maquette, and whenever the maquette MCP tools are available for design work.
---

# Designing with maquette

maquette is a local design tool: you edit through the `maquette` MCP tools, the user watches
the result live at http://localhost:4747 (read-only: pan, zoom, pick a maquette, `G` for grids).
Maquettes are folders in the user's maquettes workspace (`workspace` tool → path), one per
maquette, meant to be committed to git.

The full prop reference is in the MCP server instructions (or the `reference` tool). Read it
once per session before building anything non-trivial.

## Workflow

1. **Locate**: `projects` action=list (or `workspace` action=info). Open the maquette the user
   means (`projects` action=open shows it in their viewer), or create one.
2. **Foundations first** (for anything bigger than one screen) — see the
   `maquette-design-system` skill: variables (colors with light/dark modes, spacing, radius),
   text styles, then components with variants and props.
3. **Screens**: one `add` call per screen, written as a nested tree with auto-layout
   (`layout: "column"`, `gap`, `padding`, `align: "stretch"`, `w: "fill"`). Use instances
   (`{"of": "Button", "variant": {...}, "props": {...}}`) and variables (`"$color.text"`), not
   raw values. Place screens in a `section` side by side (x: 0, 440, 880…).
4. **Check**: pass `render: true` on `add`/`update` (or call `render`) and look at the PNG.
   Fix what is wrong (overflow, alignment, contrast, spacing rhythm, truncated text) with one
   `update` call carrying several patches. Read the warnings in tool results: unknown props,
   variables, icons, fonts or components mean something will not render as intended.
5. **Show**: `show` with the screen id so the user's viewer zooms on it. Tell the user what you
   made and where (maquette name, page, screen names).

## Rules of thumb

- Mobile screens: frame `w: 390`, `h: 844` (or hug height for long pages), padding 16–24.
  Desktop: `w: 1440`, content max width ~1200, 12-column `grids` overlay.
- Spacing scale 4/8/12/16/24/32/48; radius scale 6/10/16/24; 2–3 font sizes per screen; text
  colors from variables; contrast ≥ 4.5:1 for body text (WCAG AA).
- Real-looking content (names, prices, dates in the user's language), never lorem ipsum.
- Icons: `{"icon": "name"}` from Lucide — search names with the `icons` tool.
- Images: `{"type": "image", "src": "placeholder"}` or a local path / URL.
- Name every meaningful layer (`name`): overrides, `get_tree` and the handoff rely on names.
- Prefer `update` over delete + add, so ids and history stay meaningful; `history` undoes a
  whole tool call if something went wrong.
- Never edit the maquette JSON files by hand while the tools are available.

## Useful calls

```
projects {action: "create", name: "Kwitzy v2"}
add {nodes: [...], render: true}
get_tree {id: "<screen id>", depth: 3}         # ids, computed sizes, props
update {updates: [{id, ...props}], render: true}
duplicate {ids: ["<screen>"]}                    # variant of a screen to the right
components {action: "list"}                     # mains, variants, props
show {id: "<screen id>"}
export {id: "<screen id>", format: "png"}        # file in <maquette>/exports/
```
