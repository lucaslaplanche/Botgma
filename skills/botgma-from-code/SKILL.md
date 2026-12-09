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

`projects {action: "open", folder: "<the project's folder>"}`: it adds `botgma/` (the maquette,
with the template of `project.md`) and lists the project's Markdown files. Later calls in this
folder use this maquette without naming it.

In code mode:

```js
async () => {
  const opened = await botgma.projects({action: "open", folder: "~/Code/shop"});
  return opened + "\n" + await botgma.brief({project: "shop", action: "files"});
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

`botgma/project.md` (`brief {action: "write", name: "project.md"}`), never the project's own
files. Its sections, from the code:

- Goal, users, key flows (from the routes, each with its screens and states: empty, error,
  loading), scope (what exists), content and rules (the models, validations, business logic),
  platforms, look and feel (the current style).
- Code: the stack, where the screens and components are drawn (folders and main files: the
  layers' `source` will point at them), the design tokens' file, how to run, test and release.
- Constraints: what must keep working (data formats, public APIs, installed versions, the
  project's versioning rules).
- Decisions: the choices the code and its docs show, when they say why (a changelog entry, a
  comment); Open questions: what you infer, gaps and doubts.

State what the code does. Point to the project's documents (`../README.md`) instead of copying
them. Then give the user its path (`botgma/project.md`) and ask them to check it before you
draw.

## 4. Foundations from the code

Variables (light and dark) named after the code's tokens when it has some, so `export_tokens`
gives the project's own names back; text styles; components with the states and props the
code has (its props become variants; one main per code component, sized by its content as
the code sizes it, not by the width it had on one screen): the `botgma-design-system` skill.
Give each main
component the file that draws it, `"source": "src/components/Button.tsx"` (a path in the
project). Keep the current style: graphic directions are for a redesign, when the user asks
for one.

## 5. Screens

One screen per route and state, on the devices the app supports, in a section per flow,
built from instances, with the app's real copy and data. Name each screen after its route
("Expenses", "Expense detail") and set its `source` to the file that draws it
(`src/routes/expenses.tsx`). Say in each layer what it is in code (`as`, `link`, `scroll`).
Routes are not the only screens: list from the code every dialog, menu, panel, toast, first
launch, empty, loading and error state and narrow-window layout, and give each one a screen,
named "Screen · state" right after the screen it belongs to, in that screen's flow section.
Compare with the running app (screenshots from the user, or run it) and fix the differences.

## 6. Keep them in step

The maquette follows the code from now on: after you (or another agent) change a file, update
the layers whose `source` is that file, or add the new screen or component with its
`source`, in the same session. In Claude Code, the Botgma hook (`botgma hook install`)
says which layers right after each edit.

## 7. Hand over

`show` the maquette and tell the user: they change the design with annotations or
`project.md`; the code follows with the `botgma-handoff` skill.
