---
name: botgma-design-system
description: Build or extend a design system in Botgma the Figma way — variables with light/dark modes, text styles, and components with variants and properties — then export the tokens to Tailwind. Use when the user asks for a design system, a UI kit, a component library, design tokens, a theme, dark mode, or Tailwind tokens for a maquette.
---

# Design system in Botgma

Same model as Figma: **variables** (in collections, with modes) → **text styles** →
**components** (variants + props) → screens made of instances. Changing a variable or a main
component updates every screen.

Start from the brief (`brief {action: "get"}`): its `colors` and `fonts` become variables and
text styles, its `direction`, `keywords` and `avoid` set the tone (radius, density, contrast),
and its references (`render {page: "Moodboard"}`) show what to aim for. Syntax:
`reference {topic: "variables, text, components"}`.

## 1. Variables

Spacing, radius, type sizes, weights, line heights, letter spacing, shadows, blur and
breakpoints come from Tailwind's defaults: use `$space.4`, `$radius.lg`, `$font-size.xl`,
`$shadow.md`… without defining them. Define one only to change its value (here the radii):
the Design system page and the Tailwind export show just those changes.

Two collections, primitives then semantic tokens that alias them:

```
variables {action: "set", collection: "Primitives", vars: {
  "gray.50": "#f9fafb", "gray.500": "#6b7280", "gray.900": "#111827", "gray.950": "#0b0b0f",
  "brand.500": "#6366f1", "brand.600": "#4f46e5", "red.600": "#dc2626",
  "radius.md": 10, "radius.lg": 16,
  "font.sans": "Inter", "shadow.card": "0 8 24 0 #0000001f"}}

variables {action: "set", collection: "Theme", modes: ["light", "dark"], vars: {
  "color.bg":      {"light": "$gray.50",  "dark": "$gray.950"},
  "color.surface": {"light": "#ffffff",   "dark": "#1f2937"},
  "color.text":    {"light": "$gray.900", "dark": "$gray.50"},
  "color.muted":   {"light": "$gray.500", "dark": "#9ca3af"},
  "color.border":  {"light": "#e5e7eb",   "dark": "#374151"},
  "color.primary": "$brand.600", "color.danger": "$red.600"}}
```

- Name by category prefix (`color.`, `space.`, `radius.`, `font.`, `font-size.`, `weight.`,
  `leading.`, `tracking.`, `shadow.`, `blur.`, `breakpoint.`): the Tailwind export maps them to
  `--color-*`, `--spacing-*`, `--radius-*`, `--font-*`… Others stay plain CSS variables.
- Install the font first if needed: `fonts {action: "add", family: "Inter"}`.
- Rename later with `variables {action: "rename", name, to}` (updates every reference).

## 2. Text styles

```
styles {text: {
  "default": {"font": "$font.sans", "color": "$color.text"},
  "display": {"size": 40, "weight": 800, "lineHeight": 1.1, "letterSpacing": "-2%"},
  "h1": {"size": 28, "weight": 700, "lineHeight": 1.2}, "h2": {"size": 20, "weight": 600, "lineHeight": 1.3},
  "body": {"size": 15, "lineHeight": 1.5}, "small": {"size": 13, "lineHeight": 1.4, "color": "$color.muted"},
  "label": {"size": 14, "weight": 600}}}
```

## 3. Components

Add mains to the **Components** page (`add {page: "Components", nodes: [...]}`; a component for one media only goes in that media's section of the page): Botgma
arranges them into Figma-like sets, one column per value of the last variant property. One
main per variant, sharing the component name; props declared on the main and used as
`{placeholders}`:

```
{"name": "Button/primary/md", "component": "Button", "variant": {"kind": "primary", "size": "md"},
 "props": {"label": "Button", "icon": "arrow-right", "showIcon": true},
 "layout": "row", "gap": "$space.2", "padding": ["$space.3", "$space.4"], "radius": "$radius.md",
 "fill": "$color.primary", "align": "center", "justify": "center",
 "children": [{"name": "Label", "text": "{label}", "textStyle": "label", "color": "#fff"},
              {"name": "Icon", "icon": "{icon}", "size": 16, "color": "#fff", "visible": "{showIcon}"}]}
```

- Make **every state** of an interactive component, as the last variant property `state`:
  buttons default/hover/pressed/focus/disabled, inputs default/hover/focus/filled/error/disabled,
  toggles and checkboxes off/on/disabled. Other axes (kind, size) only for the combinations
  that are used. `components {action: "states"}` lists missing combinations and states.
- Compose bigger components from instances (a Card containing a Button instance); override
  nested layers with paths: `"overrides": {"Action/Label": {"color": "$color.danger"}}`.
- `components {action: "list"}` to review; render the Components page and check every variant.
- The **Design system** page is generated from the variables and text styles (one column per
  mode) and **Icons** from the icons: never add nodes there, they refresh themselves.
- Fonts: system fonts work (`"font.sans": "system-ui"` → San Francisco on macOS,
  `ui-monospace`, `ui-rounded`, `ui-serif`); a brand font comes from Google Fonts (`fonts`).

## 4. Modes on screens

Show light and dark side by side: duplicate a screen and set `"modes": {"Theme": "dark"}` on
the copy (or `pages {action: "set_modes"}` for a whole page). Boolean variables can drive
visibility per mode (`"visible": "$flags.promo"`).

## 5. Export for code

```
export_tokens {format: "tailwind"}      # Tailwind v4: @theme + dark custom variant
export_tokens {format: "tailwind-v3"}   # tailwind.config.js + tokens.css
export_tokens {format: "css"}           # CSS variables, one block per mode
export_tokens {format: "json"}          # W3C design tokens
```

Files go to `<maquette>/exports/`; the user can also download them from the viewer's Export menu. Mode-dependent variables become CSS variables switched by
`.dark` / `[data-theme="dark"]`, so `bg-bg`, `text-text`, `dark:` utilities follow the mode.
