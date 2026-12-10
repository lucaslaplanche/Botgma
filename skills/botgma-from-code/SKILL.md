---
name: botgma-from-code
description: Rebuild a Botgma maquette of an existing app from its code — its screens, components and design tokens, plus a project.md that says what the code does and where — without changing the project's own files. Use when the user wants mockups of an app that already exists, to redesign it or plan its next changes, or asks to "make the mockups of this project" or to bring an existing codebase into Botgma.
---

# From code to Botgma

The goal: a maquette that shows the app as it is today, with a `project.md` that says what it
does, how it is made and where its code is, so the user can change the design in Botgma and
any agent can improve or fix the app later; the code then follows (`botgma-handoff` skill).

Botgma writes only in the project's `botgma/` folder. The project's code and its own Markdown
files (README, docs, AGENTS.md…) are the user's: read them, never change them.

## 1. Open the project

`botgma.projects({action: "open", folder})`: it adds `botgma/` (the maquette, with the
template of `project.md`) and lists the project's Markdown files. Its first line names the
project (`active project: shop-2`, not always the folder's name; `opened.project` in code): name
that id in every later call.

```js
async () => {
  const opened = await botgma.projects({action: "open", folder: "~/Code/shop"});
  const project = opened.project;
  return opened + "\n" + await botgma.brief({project, action: "files"});
}
```

## 2. Read the code, only what you need

- The project's Markdown files: what the app is for, its users, its rules, its plans and
  what must keep working (changelog, versioning, migrations).
- The stack and the entry points (`package.json`, `Cargo.toml`, `pubspec.yaml`…), the routes
  or screens (router, `pages/`, `screens/`) and the navigation between them.
- The design tokens: Tailwind config, CSS variables, theme files (colors with their light and
  dark values, fonts, sizes, radius, spacing, shadows).
- The components (buttons, fields, cards, lists…) with their props and states (disabled,
  error, loading, empty).
- The real copy and data: strings, translation files, fixtures, sample data.

## 3. Write project.md

`botgma/project.md` (`botgma.brief({action: "write", name: "project.md", text})`), never the
project's own files. Its sections (`botgma.reference({topic: "brief"})`), filled from the code:
the key flows from the routes, each with its screens and states; the rules from the models
and validations; the Code section with the files that draw the screens and components (the
layers' `source` will point at them) and the tokens' file; the Constraints from the
changelog, migrations and versioning rules; Decisions only where the code or its docs say
why; what you infer in Open questions.

State what the code does. Point to the project's documents (`../README.md`) instead of copying
them. Then give the user its path (`botgma/project.md`) and ask them to check it before you
draw.

## 4. Foundations from the code

Variables (light and dark) named after the code's tokens when it has some, so `export_tokens`
gives the project's own names back; text styles; components with the states and props the
code has (its props become variants; one main per code component): the
`botgma-design-system` skill. Give each main component the file that draws it, `"source": "src/components/Button.tsx"` (a path in the
project). Keep the current style: graphic directions are for a redesign, when the user asks
for one.

## 5. Screens

One screen per route and state, on the devices the app supports, in flow sections ordered as
the `botgma` skill says (Workflow, Screens), built from instances, with the app's real copy
and data. Name each screen after its route
("Expenses", "Expense detail") and set its `source` to the file that draws it
(`src/routes/expenses.tsx`). Say in each layer what it is in code (`as`, `link`, `scroll`).
Routes are not the only screens: list from the code every dialog, menu, panel, toast, first
launch, empty, loading and error state and narrow-window layout, and give each one a
"Screen · state" screen.
Compare with the running app (screenshots from the user, or run it) and fix the differences.

## 6. Keep them in step

The maquette follows the code from now on: after you (or another agent) change a file, update
the layers whose `source` is that file (`botgma.find({project, source: "src/Home.tsx"})`
lists them), or add the new screen or component with its
`source`, in the same session. In Claude Code, the Botgma hook says which layers right after
each edit: offer it once, then `botgma.skills({action: "hook"})`.

## 7. Hand over

`botgma.show({project})` and tell the user: they change the design with annotations or
`project.md`; the code follows with the `botgma-handoff` skill.
