---
name: botgma-from-code
description: Rebuild a Botgma maquette of an existing app from its code — its screens, components and design tokens, plus a brief.md and a plan.md that match what the code does — without changing the project's own files. Use when the user wants mockups of an app that already exists, to redesign it or plan its next changes, or asks to "make the mockups of this project" or to bring an existing codebase into Botgma.
---

# From code to Botgma

The goal: a maquette that shows the app as it is today, with a brief and a plan that say what
it does, so the user can change the design and the plan in Botgma; the code then follows
(`botgma-handoff` skill).

Botgma writes only in the project's `botgma/` folder. The project's code and its own Markdown
files (README, docs, AGENTS.md…) are the user's: read them, never change them. The app shows
those files in the Brief view, read only.

## 1. Open the project

`projects {action: "open", folder: "<the project's folder>"}`: it adds `botgma/` (the maquette,
with the brief and plan templates) and lists the project's Markdown files. Later calls in this
folder use this maquette without naming it.

## 2. Read the code, only what you need

- The project's Markdown files: what the app is for, its users, its rules, its plan.
- The stack and the entry points (`package.json`, `Cargo.toml`, `pubspec.yaml`…), the routes
  or screens (router, `pages/`, `screens/`) and the navigation between them.
- The design tokens: Tailwind config, CSS variables, theme files (colors with their light and
  dark values, fonts, sizes, radius, spacing, shadows).
- The components (buttons, fields, cards, lists…) with their props and states (disabled,
  error, loading, empty).
- The real copy and data: strings, translation files, fixtures, sample data.

## 3. Write the brief and the plan

In `botgma/brief/` (`brief {action: "write"}`), never in the project's own files:

- `brief.md`: problem and goal, users, key flows (from the routes), scope (what exists),
  content and data (the models), rules (validations, business logic), platforms, constraints
  (the stack), look and feel (the current style). State what the code does; what you infer
  goes under questions. Point to the project's documents (`../README.md`) instead of copying
  them.
- `plan.md`: the Components and Screens tables from the code, one Screens row per route and
  state (empty, error, loading). Build is `done` (the code exists), Design is `todo` until the
  screen is drawn. Gaps and doubts go under Questions.

Then `show {page: "brief"}` and ask the user to check both before you draw.

## 4. Foundations from the code

Variables (light and dark) named after the code's tokens when it has some, so `export_tokens`
gives the project's own names back; text styles; components with the states and props the
code has (its props become variants): the `botgma-design-system` skill. Give each main
component the file that draws it, `"source": "src/components/Button.tsx"` (a path in the
project). Keep the current style: graphic directions are for a redesign, when the user asks
for one.

## 5. Screens

One screen per route and state, on the devices the app supports, in a section per flow,
built from instances, with the app's real copy and data. Name each screen after its route
("Expenses", "Expense detail") and set its `source` to the file that draws it
(`src/routes/expenses.tsx`). Say in each layer what it is in code (`as`, `link`, `scroll`).
Compare with the running app (screenshots from the user, or run it) and fix the differences.

## 6. Keep them in step

The maquette follows the code from now on: after you (or another agent) change a file, update
the layers whose `source` is that file, or add the new screen or component with its
`source`, in the same session. In Claude Code, the hook installed with the skills
(`botgma hook`) says which layers right after each edit.

## 7. Hand over

Set each screen's Design status to `review` in `plan.md`, `show` the maquette, and tell the
user: they change the design with annotations, the brief or the plan; the code follows with
the `botgma-handoff` skill.
