---
name: botgma-design-system
description: Use when building or changing a Botgma design system or its look: variables, light/dark modes, text styles, components and their states, the spacing, radius and shadow rules, harmonizing containers and elements, polishing or auditing the look, or Tailwind tokens.
---

# Design system in Botgma

Same model as Figma: **variables** (collections with modes) → **text styles** →
**components** (variants and props) → screens of instances. Each look is decided once, in a
variable or a main component, and everything points to it: change it and every screen
follows. Take the colors, fonts, shapes and density from the direction the user kept
(`project.md`, Decisions), and write a choice they make there. Syntax:
`botgma.reference({topic: "variables, text, components"})`; the values below only show the
syntax.

## 1. Variables

Tailwind's defaults (`$space.4`, `$radius.lg`, `$font-size.xl`, `$shadow.md`…) exist without
being defined. Two collections: Primitives (the raw values), and Theme, semantic tokens that
alias them, in light and dark. One `execute` per layer of the system, then a check:

```js
async () => {
  const project = "kwitzy";
  await botgma.variables({project, action: "set", collection: "Primitives", vars: {
    "gray.50": "#f9fafb", "gray.900": "#111827", "gray.950": "#0b0b0f", "brand.600": "#4f46e5",
    "font.sans": "Inter", "shadow.card": "0 8 24 0 #0000001f"}});
  await botgma.variables({project, action: "set", collection: "Theme", modes: ["light", "dark"], vars: {
    "color.bg": {light: "$gray.50", dark: "$gray.950"}, "color.text": {light: "$gray.900", dark: "$gray.50"},
    "color.primary": "$brand.600", "color.on-primary": "#ffffff",
    "space.container": 16, "space.gap": 12, "space.title": 8, "space.inset": 12, "space.text": 4,
    "radius.container": 24, "radius.element": 8, "radius.small": 4,
    "shadow.raised": "$shadow.card", "shadow.overlay": "$shadow.xl"}});
  await botgma.styles({project, text: {default: {font: "$font.sans", color: "$color.text"},
    h1: {size: "$font-size.3xl", weight: 700, lineHeight: 1.2}, body: {size: 15, lineHeight: 1.5}}});
  return await botgma.components({project, action: "states"});
}
```

- Name by category prefix (`color.`, `space.`, `radius.`, `shadow.`, `font.`): the Tailwind
  export maps them. Rename with `variables` action=rename (it updates every reference).
- What changes with the screen size (titles, section spacing) goes in a collection whose
  modes are the devices (`Responsive`: `mobile`, `tablet`, `desktop`).
- Install a font first: `botgma.fonts({action: "add", family: "Inter"})`.

## 2. Containers and elements: one rule

Every layer that draws a box is a **container** (bar, panel, card that groups, menu, dialog,
sheet, toast) or an **element** (button, field, row, chip, bubble, tile). The rule lives in
the role variables, and every container and element uses them, never a raw number:

| Role | Variable | Example |
| --- | --- | --- |
| A container's padding, and the gap between its elements | `space.container`, `space.gap` | 4, 4 |
| A title to its content (padding under the title + the gap) | `space.title` | 8 |
| Text inside an element, from its sides | `space.inset` | 8 |
| Text straight in a container (title, paragraph, label), past its padding | `space.text` | 4 |
| Corners | `radius.container`, `radius.element` (= container − padding), `radius.small` (chips, badges) | 12, 8, 4 |
| Depth | `shadow.raised`, `shadow.overlay` (menus, dialogs, sheets) | |

- Elements line up on their container's sides: none gets its own extra inset. Text with no box
  of its own (a title, a paragraph, a field's label) goes `space.text` further in. The same gap
  between every element of a container; more space between groups than inside them.
- Buttons sit at the right of their row, or take the whole width; never alone on the left.
- A container hugs its content (padding around it, `maxW` when it must stop); only a screen
  or a fill sets its size.
- Every window title (panel, menu, dialog) takes one text style; a count goes next to its
  title as a chip, never in a line of text under it.
- Changing the rule is setting these variables. A maquette with raw values: bind them first,
  one `update` over every component and screen, then `render` and `audit`:

```js
async () => {
  const project = "kwitzy", role = {16: "$space.container", 12: "$space.gap"}, updates = [];
  for (const page of ["Components", "Mobile"]) {
    const walk = (n) => {
      if (n.type !== "instance" && role[n.padding]) updates.push({id: n.id, padding: role[n.padding]});
      (n.children || []).forEach(walk);
    };
    JSON.parse(await botgma.get_tree({project, page, format: "json"})).forEach(walk);
  }
  await botgma.update({project, updates});
  return `${updates.length} layers bound\n` + await botgma.audit({project});
}
```

## 3. Text styles

A few roles (`display`, `h1`, `h2`, `body`, `small`, `label`) and a `default` with the font and
color. A style can change by device, mobile first: `"h2": {"size": 20, "tablet": {"size":
24}, "desktop": {"size": 28}}`.

## 4. Components

Mains go on the **Components** page (`add` with `page: "Components"`; one for a single device
in that device's section); Botgma arranges them in sets. One main per variant, sharing the
name; props are `{placeholders}`. `reference` topic=components gives the rest (states per
kind of control, a component that follows its text, one look per component, one height per
size, props and nested instances):

```
{"name": "Button/primary/md", "component": "Button", "variant": {"kind": "primary", "size": "md", "state": "default"},
 "props": {"label": "Button", "icon": "arrow-right", "showIcon": true},
 "layout": "row", "gap": "$space.gap", "padding": ["$space.2", "$space.inset"], "radius": "$radius.element",
 "fill": "$color.primary", "align": "center", "justify": "center",
 "children": [{"name": "Label", "text": "{label}", "textStyle": "label", "color": "$color.on-primary"},
              {"name": "Icon", "icon": "{icon}", "size": 16, "color": "$color.on-primary", "visible": "{showIcon}"}]}
```

- Fewer, better components: one for what two screens or more show, or for a control with
  states (the `botgma` skill, Components). Another look or state is a variant (`kind`,
  `size`, `state`) or a boolean prop of the one that exists, never a copy under another name.
- Every state of a control, as the last variant property `state`; other axes only in the
  combinations the screens use (`components` action=states lists what is missing).
- Say what each one is for: `components` action=create with a `description` ("A short status
  next to a title; use Badge for counts").
- Render the Components page and check every variant. Design system and Icons pages are
  generated: never add nodes there.

## 5. Consistency

- **Colors by role**: screens and components use semantic tokens, never a primitive or a
  hex: `bg`, `surface`, `text`, `muted`, `border`, `primary` / `on-primary`, `accent`,
  `danger` / `on-danger`, `ring` (focus), success and warning when states need them.
- **Buttons by action**, one shape and set of sizes: `primary` (the main action, one per
  screen), `secondary`, `ghost` (toolbars, lists, cards), `danger` (what destroys or cannot be
  undone). Links, focus rings, selected tabs and checked controls reuse `primary`.
- **Depth**: one way to lift layers in the whole maquette (borders, soft shadows, layered
  shadows or tinted surfaces), never mixed; room for shadows: `reference` topic=style.
- **Dark mode** is composed, not inverted: surfaces lighter as they rise, accents a little
  less saturated, borders instead of shadows; check contrast in both modes.

## 6. Check the look

Before screens are handed over, and when the user asks to polish, audit or improve the look
(a new look altogether: `botgma-directions`). The look only; a new screen or copy goes in the
open questions.

1. Two to four best-in-class products of the same domain as references (`brief` action=add).
2. `render` each screen in each mode (`mode: "dark"`) and device, at most 8 per `execute`.
3. Go through the checks below; each failure gets a located fix (screen, layer, value → new
   value). Where a reference does better, copy the principle, not the product.
4. Fix at the source (a variable, a style, a main; a variant for another look), one `update`,
   `render` the layers changed, then each screen once. Loop until every check passes; after
   three rounds without fewer failures, tell the user what blocks.
5. Report each change numbered and measured (1. body 15 → 16 px, 2. card radius 6 → 12).

- **Type**: 2–3 sizes per screen; body 15–17 px on mobile, line height 1.4–1.6, titles
  1.1–1.25 (never under 1.05) with slightly negative tracking; lines of 45–75 characters.
- **Spacing**: the rule of section 2 everywhere; the same side margins on every screen of a
  device (16–24 on mobile); on tablet and desktop, content in a centered column (`maxW`).
- **Hierarchy**: the one thing the user came for is the largest or heaviest; weight and
  color before size.
- **Contrast**: text ≥ 4.5:1 (≥ 3:1 from 24 px, or 19 px bold); icons, field borders and focus
  rings ≥ 3:1, in both modes; compute it from `variables` action=get.
- **Usability**: every flow has its empty, loading, error (with a way out), success and long
  content states, and no dead end; one primary action per screen, five tab bar entries at
  most; targets ≥ 44 × 44 on mobile and 24 on desktop, 8 apart; a visible label on every
  field and its error next to it; a destructive action asks or can be undone; status never by
  color alone; visible focus on everything interactive.

## 7. Modes and export

Dark on a screen: `duplicate` it, then `update` the copy with `modes: {Theme: "dark"}` (or
`pages` action=set_modes); `render` with `mode: "dark"` checks a mode.
`botgma.export_tokens({format: "tailwind"})` (or `css`, `json`) writes to `exports/`; the
code side is the `botgma-handoff` skill.
