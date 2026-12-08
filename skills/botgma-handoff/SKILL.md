---
name: botgma-handoff
description: Turn maquette mockups into code — export design tokens to Tailwind, generate the markup of screens and components with `code`, read them with get_tree, and implement them faithfully (HTML/React/Liquid with Tailwind). Use when the user asks to code, integrate, implement or "pass to dev" a maquette screen or component, or wants Tailwind tokens from a maquette.
---

# From Botgma to code

## 1. project.md

`brief {action: "files"}`: `project.md` says what the app must do, its data and rules, its
platforms, how it is built and where its code is, what must keep working, and what was
decided. The code does what it says; the screens show how it looks. Build tokens first, then
components, then the screens flow by flow. As you go, keep it true (`brief {action: "write"}`):
the Code section (the files you create, how to run and test), a choice you make or the user
makes in Decisions, and questions for the user in Open questions.

## 2. Tokens

`export_tokens {format: "tailwind"}` (Tailwind v4, `@theme`) or `"tailwind-v3"`, after the
project's version (`package.json`); copy the file into the CSS entry point. Variables become
utilities: `color.text` → `text-text`, `space.4` → `p-4`, `radius.md` → `rounded-md`, text
style `h1` → `text-h1`, `breakpoint.md` → `md:`. Mode-dependent colors switch with `.dark` /
`[data-theme="dark"]` on an ancestor. Responsive tokens (a device-mode collection, a text
style with `tablet` / `desktop` values) change in the exported media queries: `text-title` or
`py-section` alone follows the screen width, with no `md:` / `lg:` class for them.

## 3. Code from the design

`code {id: "<screen or component id>", format: "jsx"}` (or `"html"`, e.g. for Liquid) gives
markup with those utilities (auto-layout → flex/grid, `as` → elements, `link` → anchors,
`scroll` → `fixed`/`sticky`); on a component, a React function with its props and variants.
A screen drawn on several devices comes merged, mobile first: what changes on tablet has
`md:`, on desktop `lg:`, and a layer of one device only is `hidden` elsewhere. Its header
lists what is left:

- **Code** and **Components** `→ file`: the project already draws them (`source`); edit and
  reuse those files. Generate the other components, or reuse the project's own.
- **Not merged**: what kept the mobile version (a different text, instance props, the
  order of children): handle it by hand, e.g. with `order-*` or a prop per breakpoint.
- **Notes**: what is not translated (gradients, image fills, overrides): read it with
  `get_tree {id, props: true}` (authored props, instances with their variant / props /
  overrides) and
  `render {id}`.

Check the result at each width against `render` of each device version, and with a longer
text than the maquette's (a label, a name): a component sizes itself by its content, as the
maquette's mains do; only the place that uses it sets its width.

It is a faithful start: adapt it to the project (routing, data, state, existing components).

In code mode, the tokens and a screen's code in one `execute`:

```js
async () => {
  const project = "kwitzy";
  const tokens = await botgma.export_tokens({project, format: "tailwind"});
  return tokens + "\n" + await botgma.code({project, id: "n12", format: "jsx"});
}
```

## 4. Rules

- Tokens, never raw hex values, unless the design itself uses a raw value.
- Semantic HTML (buttons, links, headings, lists), labels on inputs, alt on images, visible
  keyboard focus, reduced motion respected: the maquette shows the look, accessibility comes
  from the code.
- Compare the result with `render` of the same screen before saying it is done.
