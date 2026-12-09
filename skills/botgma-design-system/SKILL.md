---
name: botgma-design-system
description: Build or extend a design system in Botgma the Figma way — variables with light/dark modes, text styles, and components with variants and properties — then export the tokens to Tailwind. Use when the user asks for a design system, a UI kit, a component library, design tokens, a theme, dark mode, or Tailwind tokens for a maquette.
---

# Design system in Botgma

Same model as Figma: **variables** (in collections, with modes) → **text styles** →
**components** (variants + props) → screens made of instances. Changing a variable or a main
component updates every screen.

Start from the graphic direction the user kept (named in `project.md`'s Decisions): its
colors, fonts, shapes and density become the variables, text styles and components.
`project.md` gives the brand, the platforms and the constraints, and its key flows the
components to make; write a choice the user makes (a palette, a type scale) in its Decisions.
Syntax: `botgma.reference({topic: "variables, text, components"})`. The values below only
illustrate the syntax: take every color, font, radius and shadow from the chosen direction.

## 1. Variables

Spacing, radius, type sizes, weights, line heights, letter spacing, shadows, blur and
breakpoints come from Tailwind's defaults (`$space.4`, `$radius.lg`, `$font-size.xl`,
`$shadow.md`…) without defining them; define one only to change its value. Then two
collections: primitives, and semantic tokens that alias them. One `execute` per layer of the
system, then a check:

```js
async () => {
  const project = "kwitzy";
  await botgma.variables({project, action: "set", collection: "Primitives", vars: {
    "gray.50": "#f9fafb", "gray.500": "#6b7280", "gray.900": "#111827", "gray.950": "#0b0b0f",
    "brand.600": "#4f46e5", "red.600": "#dc2626", "font.sans": "Inter", "shadow.card": "0 8 24 0 #0000001f"}});
  await botgma.variables({project, action: "set", collection: "Theme", modes: ["light", "dark"], vars: {
    "color.bg": {light: "$gray.50", dark: "$gray.950"}, "color.surface": {light: "#ffffff", dark: "#1f2937"},
    "color.text": {light: "$gray.900", dark: "$gray.50"}, "color.muted": {light: "$gray.500", dark: "#9ca3af"},
    "color.border": {light: "#e5e7eb", dark: "#374151"},
    "color.primary": "$brand.600", "color.on-primary": "#ffffff", "color.danger": "$red.600", "color.on-danger": "#ffffff",
    "radius.tile": "$radius.3xl", "radius.card": "$radius.2xl", "radius.inner": "$radius.lg",
    "radius.control": "$radius.lg", "radius.small": "$radius.sm",
    "shadow.raised": "$shadow.card", "shadow.overlay": "$shadow.xl"}});
  await botgma.styles({project, text: {default: {font: "$font.sans", color: "$color.text"},
    h1: {size: "$font-size.3xl", weight: 700, lineHeight: 1.2}, body: {size: 15, lineHeight: 1.5},
    label: {size: 14, weight: 600}}});
  return await botgma.components({project, action: "states"});
}
```

- With several device pages, what changes with the screen size (titles, section spacing)
  goes in a third collection whose modes are the devices (`Responsive`: `mobile`, `tablet`,
  `desktop`); the export turns it into media queries.
- Name by category prefix (`color.`, `radius.`, `font.`…): the Tailwind export maps them.
- Install the font first if needed: `botgma.fonts({action: "add", family: "Inter"})`.
- Rename later with `botgma.variables({action: "rename", name, to})` (updates every
  reference).

## 2. Text styles

A few roles (`display`, `h1`, `h2`, `body`, `small`, `label`) and a `default` with the font
and color. A style can change on larger screens by itself (mobile first: Desktop also gets
the tablet values): `"h2": {"size": 20, "lineHeight": 1.3, "tablet": {"size": 24},
"desktop": {"size": 28, "lineHeight": 1.2}}`.

## 3. Components

Add mains to the **Components** page (`botgma.add({page: "Components", nodes})`; a component
for one media only goes in that media's section of the page): Botgma arranges them into
Figma-like sets, one column per value of the last variant property. One main per variant,
sharing the component name; props declared on the main and used as `{placeholders}`:

```
{"name": "Button/primary/md", "component": "Button", "variant": {"kind": "primary", "size": "md", "state": "default"},
 "props": {"label": "Button", "icon": "arrow-right", "showIcon": true},
 "layout": "row", "gap": "$space.2", "padding": ["$space.3", "$space.4"], "radius": "$radius.control",
 "fill": "$color.primary", "align": "center", "justify": "center",
 "children": [{"name": "Label", "text": "{label}", "textStyle": "label", "color": "$color.on-primary"},
              {"name": "Icon", "icon": "{icon}", "size": 16, "color": "$color.on-primary", "visible": "{showIcon}"}]}
```

- **Every state** of an interactive component, as the last variant property `state`: the
  list per kind of component is in `botgma.reference({topic: "components"})`. Other axes
  (kind, size): only the combinations the screens use. `botgma.components({action:
  "states"})` lists missing states, and every missing combination: draw only those a screen
  needs and ignore the rest.
- **Reuse before you create**: `botgma.components({action: "list"})` first. A new look or
  state of a control is a variant (`kind`, `size`, `state`) or a boolean prop of the one that
  exists, never a copy under another name (`audit` lists components drawn alike and
  components nothing uses).
- **Say what each component is for**: `botgma.components({action: "create", id, name,
  description})` turns a node into a main, its description saying what it is and when to use
  it rather than a similar one ("A short status next to a title; use Badge for counts").
- **A component follows its text**: the main hugs its content with padding (`minW` for a
  minimum), never a set `w` or `h` around a label; only an instance fills; a long text gets
  `"w": "fill"` and `maxLines`, a row of actions `wrap: true`. Draw the main with its longest
  real label (French and German run long).
- **One look per component**: an instance changes its content (props, text, icon, image,
  variant, size), never its look (fill, stroke, radius, shadow, text color): another look is
  a variant of the main (`kind: "danger"`).
- **One height per size**: controls side by side (a field and its button, a toolbar) take the
  same `size` variant, so they line up.
- **Props instead of components**: a boolean switches two layers (`"visible": "{showIcon}"` on
  one, `"visible": "{!showIcon}"` on the other), and a prop drives the instances inside
  (`"variant": {"size": "{size}"}`, `"props": {"label": "{action}"}`).
- Compose bigger components from instances; set nested instances with paths:
  `"overrides": {"Action": {"props": {"label": "Delete"}, "variant": {"kind": "danger"}}}`.
- Render the Components page and check every variant. The **Design system** and **Icons**
  pages are generated: never add nodes there.

## 4. Consistency

Each look is decided once, in a variable or a main component, and everything else points to
it: change `color.danger` and every delete button, error text and error border follows.

- **Colors by role**: components and screens use the semantic tokens, never a primitive or a
  hex (raw values live only in Primitives). The roles: `bg`, `surface`, `text`, `muted`,
  `border`, `primary` / `on-primary`, `accent`, `danger` / `on-danger`, `ring` (focus), and
  success and warning when states need them; 60 % neutral, 30 % surface, 10 % accent.
- **Buttons by action**: one `kind` per type of action, each with its pair of tokens (fill,
  and text on it), all with the same shape and sizes: `primary` (the main action, one per
  screen: `color.primary`), `secondary` (other actions: the surface with a border), `ghost`
  (light actions in toolbars, lists and cards: the text only), `danger` (what destroys or
  cannot be undone: `color.danger`, set apart from the primary). Another kind only when
  `project.md` needs it. Links, focus rings, selected tabs and checked controls reuse
  `color.primary`, errors `color.danger`.
- **Radius by role**: `radius.tile` (sheets, dialogs, large tiles), `radius.card`,
  `radius.inner` (corners inside a card), `radius.control` (buttons, fields, chips),
  `radius.small` (badges, checkboxes), each an alias of the scale; every layer takes one of
  them. A pill (`full`) only when the direction asks for it, then on every control of that
  kind.
- **Nested corners**: inner = outer − the padding between them (a card of 16 with 8 of
  padding holds corners of 8: `radius.inner`).
- **Depth**: one way to lift layers in the whole maquette, from the direction: borders only,
  soft shadows, layered shadows or tinted surfaces, never mixed. With shadows, two or three by
  role (`shadow.raised`, `shadow.overlay` for menus, sheets and dialogs), with the same light
  direction; room for them and for carousels: `botgma.reference({topic: "style"})` and
  `"layout"`.
- **Dark mode** is composed, not inverted: surfaces lighter as they rise, accents a little
  less saturated, borders or lighter surfaces instead of shadows, secondary text tinted
  toward the surface rather than plain grey; check contrast in both modes.

`botgma.audit()` lists what breaks these rules.

## 5. Modes and export

- Dark on a screen: `botgma.duplicate({ids: [id]})`, then
  `botgma.update({updates: [{id: copy, modes: {Theme: "dark"}}]})` on the copy (or
  `botgma.pages({action: "set_modes"})` for a page); `render` with `mode: "dark"` checks a
  mode.
- `botgma.export_tokens({format: "tailwind"})` (or `tailwind-v3`, `css`, `json`) writes to
  `<maquette>/exports/` (the code side: the `botgma-handoff` skill).
