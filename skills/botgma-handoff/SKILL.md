---
name: botgma-handoff
description: Turn maquette mockups into code — export design tokens to Tailwind, generate the markup of screens and components with `code`, read them with get_tree, and implement them faithfully (HTML/React/Liquid with Tailwind). Use when the user asks to code, integrate, implement or "pass to dev" a maquette screen or component, or wants Tailwind tokens from a maquette.
---

# From Botgma to code

## 1. Tokens first

`export_tokens {format: "tailwind"}` (Tailwind v4, `@theme`) or `"tailwind-v3"` depending on
the project's Tailwind version (check `package.json`). Copy the file into the project's CSS
entry point (or import it). Variable names map to utilities:

| Botgma variable | Tailwind |
| --- | --- |
| `color.text` | `text-text`, `bg-…`, `border-…` |
| `space.4` | `p-4`, `gap-4` (16px) |
| `radius.md` | `rounded-md` |
| text style `h1` | `text-h1` (size + line height + weight + tracking) |
| `shadow.card` | `shadow-card` |
| `breakpoint.md` | `md:` |

Mode-dependent colors switch with `.dark` / `[data-theme="dark"]` on an ancestor.

## 2. Start from the generated code

`code {id: "<screen or component id>", format: "jsx"}` (or `"html"`, e.g. for Liquid) gives
markup with the Tailwind classes of these tokens: auto-layout → flex/grid, `$variables` →
utilities, text styles → `text-<style>`, `as` → elements, `link` → anchors, `scroll` →
`fixed`/`sticky`, vectors → inline SVG. On a component it gives a React function with its
props and variants. Its header says what is left to do:

- **Also designed for**: the same screen on other devices — get their code too and merge them
  mobile first with `md:` / `lg:`;
- **Components**: generate each one (`code` on its id) and reuse the project's own components
  when they exist;
- **Notes**: what is not translated (gradients, image fills, overrides).

Then adapt it to the project (routing, data, state, existing components) — it is a faithful
start, not the final code.

## 3. Read the design

- The brief first: the documents (`brief {action: "files"}`: `brief.md` says what the app must
  do, its data and rules; `plan.md` gives the stack, the build steps and the Components and
  Screens tables) and the structured brief (`brief {action: "get"}`). The code does what they
  say; the screens show how it looks. Build in the plan's order and set each row's Build
  status in `plan.md` (`brief {action: "write"}`) as you go; a question for the user goes
  under Questions.
- `get_tree {id: "<screen id>"}`: names, computed sizes and positions, and the
  authored props (layout, gap, padding, fills as `$variables`, text styles, instances with
  their variant / props / overrides).
- `render {id: "<screen id>"}` to look at it; `components {action: "list", name}` for the
  component API (variants → component props, `{placeholders}` → props).

## 4. Translate what `code` left out

| Botgma | CSS / Tailwind |
| --- | --- |
| `layout: "row"` / `"column"` | `flex` / `flex flex-col` |
| `gap`, `padding` | `gap-*`, `p-*` / `px-* py-*` |
| `align` start/center/end/stretch | `items-start/center/end/stretch` |
| `justify` between/center/end | `justify-between/center/end` |
| `w: "fill"` in a row | `flex-1` (`min-w-0` if text can shrink) |
| `w: "fill"` in a column, `align: "stretch"` | default stretch / `w-full` |
| `w: "hug"` | content width (no class) |
| fixed `w`/`h` | `w-[…]`/`h-[…]` only when the design really fixes it |
| `layout: "grid"`, `columns: 3` | `grid grid-cols-3` |
| `absolute: true` + x/y/right/bottom | `absolute` + `top/left/right/bottom` in a `relative` parent |
| `radius`, `stroke "1 $color.border"` | `rounded-*`, `border border-border` |
| `shadow` | `shadow-*` (token) or `shadow-[…]` |
| `maxLines: 1` | `truncate`; `maxLines: n` → `line-clamp-n` |
| `textStyle: "body"` | `text-body` |
| instance of a component | a component in code with the same props (`variant` → prop values) |

## 5. Rules

- Use tokens, never the raw hex values, unless the design itself uses a raw value.
- Semantic HTML (buttons, links, headings, lists), labels on inputs, alt on images,
  keyboard focus styles — the maquette shows the look, accessibility comes from the code.
- Responsive: the maquette usually has mobile and desktop frames; implement mobile first and
  use the breakpoint tokens.
- Compare your result with `render` of the same screen before saying it is done.
