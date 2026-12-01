---
name: botgma-handoff
description: Turn maquette mockups into code — export design tokens to Tailwind, generate the markup of screens and components with `code`, read them with get_tree, and implement them faithfully (HTML/React/Liquid with Tailwind). Use when the user asks to code, integrate, implement or "pass to dev" a maquette screen or component, or wants Tailwind tokens from a maquette.
---

# From Botgma to code

## 1. The brief and the plan

`brief {action: "files"}`: `brief.md` says what the app must do, its data and rules; `plan.md`
gives the stack, the build steps and the Components and Screens tables. The code does what
they say; the screens show how it looks. Build in the plan's order, set each row's Build
status in `plan.md` (`brief {action: "write"}`) as you go, and put questions for the user under
Questions.

## 2. Tokens

`export_tokens {format: "tailwind"}` (Tailwind v4, `@theme`) or `"tailwind-v3"`, after the
project's version (`package.json`); copy the file into the CSS entry point. Variables become
utilities: `color.text` → `text-text`, `space.4` → `p-4`, `radius.md` → `rounded-md`, text
style `h1` → `text-h1`, `breakpoint.md` → `md:`. Mode-dependent colors switch with `.dark` /
`[data-theme="dark"]` on an ancestor.

## 3. Code from the design

`code {id: "<screen or component id>", format: "jsx"}` (or `"html"`, e.g. for Liquid) gives
markup with those utilities (auto-layout → flex/grid, `as` → elements, `link` → anchors,
`scroll` → `fixed`/`sticky`); on a component, a React function with its props and variants.
Its header lists what is left:

- **Also designed for**: the same screen on other devices; get their code and merge them
  mobile first with `md:` / `lg:`.
- **Components**: generate each one, or reuse the project's own when they exist.
- **Notes**: what is not translated (gradients, image fills, overrides): read it with
  `get_tree {id}` (authored props, instances with their variant / props / overrides) and
  `render {id}`.

It is a faithful start: adapt it to the project (routing, data, state, existing components).

## 4. Rules

- Tokens, never raw hex values, unless the design itself uses a raw value.
- Semantic HTML (buttons, links, headings, lists), labels on inputs, alt on images, visible
  keyboard focus, reduced motion respected: the maquette shows the look, accessibility comes
  from the code.
- Compare the result with `render` of the same screen before saying it is done.
