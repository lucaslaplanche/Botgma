---
name: botgma-handoff
description: Turn maquette mockups into code — export design tokens to Tailwind, generate the markup of screens and components with `code`, read them with get_tree, and implement them faithfully (HTML/React/Liquid with Tailwind). Use when the user asks to code, integrate, implement or "pass to dev" a maquette screen or component, or wants Tailwind tokens from a maquette.
---

# From Botgma to code

## 1. project.md

`botgma.brief({action: "files"})`: the code does what `project.md` says; the screens show how
it looks. Build tokens first, then components, then the screens flow by flow. Keep
`project.md` true as you go (the `botgma` skill, project.md comes first), its Code section
above all: the files you create, how to run and test.

## 2. Tokens

`botgma.export_tokens({format: "tailwind"})` (Tailwind v4, `@theme`) or `"tailwind-v3"`,
after the project's version (`package.json`); copy the file into the CSS entry point (a
`path` over an existing file needs `overwrite: true`). Variables become
utilities: `color.text` → `text-text`, `space.4` → `p-4`, `radius.md` → `rounded-md`, text
style `h1` → `text-h1`, `breakpoint.md` → `md:`. Mode-dependent colors switch with `.dark` /
`[data-theme="dark"]` on an ancestor. Responsive tokens (a device-mode collection, a text
style with `tablet` / `desktop` values) change in the exported media queries: `text-title` or
`py-section` alone follows the screen width, with no `md:` / `lg:` class for them.

## 3. Code from the design

`botgma.code({id, format: "jsx"})` (or `"html"`, e.g. for Liquid) on a screen or component gives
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
  `botgma.get_tree({id, props: true})` (authored props, instances with their variant / props
  / overrides) and `botgma.render({id})`.

Check the result at each width against `render` of each device version, and with a longer
text than the maquette's (a label, a name): components size themselves as the maquette's mains
do (the `botgma-design-system` skill, Components).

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
