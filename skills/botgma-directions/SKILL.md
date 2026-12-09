---
name: botgma-directions
description: Propose the graphic directions of a Botgma maquette — at least three styles, each an alternative version with the project's key screen — starting from the styles most used in web and service apps (minimal, flat, soft cards, bento, dark dense, editorial, bold blocks). Use at the start of a new maquette, when the user asks for directions, a style, a look, a theme or "another direction", or wants to restyle a whole maquette with a new look (refining the current look: botgma, Polish).
---

# Graphic directions

A direction is a look for the whole product, shown as its key screen in an alternative version
of the maquette; the user keeps one and the design system follows it. Syntax:
`botgma.reference({topic: "brief"})` (references, Versions).

## 1. Before drawing

Read `project.md` and the inspiration images (`botgma.brief()`), then settle:

- **Mode**: an app people work in (dashboard, tool, account, back office) or a page that
  persuades (landing, store front). In an app, the style brings only the type, the palette, the
  density and one signature; navigation, controls and layout stay the familiar ones, and each
  direction starts from its shell: navigation, work areas, what the user reads first.
- **Domain**: five concepts of the subject's world and five colors that exist in it (the
  paper and ink of a ledger): they name the palette.
- **Signature**: the one element only this product would have (a way of showing amounts, a
  shape); the rest stays quiet.
- **Rejected**: the three choices you would make for any similar app; do not make them.

## 2. Start from a common style

Users trust what they know: start each direction from one of these styles (values are
starting points), then shape it with the domain.

| Style | Tokens | For | Avoid for |
| --- | --- | --- | --- |
| Minimal / Swiss | neutral surfaces, one accent, radius 0–4, no shadow, borders or space to separate, a strict grid, one sans family | SaaS, tools, docs, finance | playful consumer brands |
| Flat | 4–6 solid colors, no shadow or gradient, radius 2–6, icons in solid shapes | web apps, MVPs, public services | luxury |
| Soft cards | light tinted background, white cards, radius 8–12, one soft two-layer shadow, muted pastels with real contrast | consumer SaaS, health, wellbeing | dense data |
| Bento | grey background (#f5f5f7 family), tiles of several sizes on one grid, gap 12–16, radius 12–20, one light shadow or none | dashboards, overviews, product pages | long tables, real-time data |
| Dark dense | dark surfaces lighter as they rise, desaturated accents, borders rather than shadows, gap 8, 12–13 px text, tabular figures | developer tools, monitoring, pro tools | first-time users, reading |
| Editorial | a contrasted serif for titles with a quiet sans for text, wide margins, rules and columns, little color | content, media, culture, premium | forms-heavy apps |
| Bold blocks | 3–5 saturated blocks, thick borders, flat offset shadows, 32 px+ titles | young brands, campaigns (the bold option) | finance, health, public services |

Pick by the users, how long they stay and how much data a screen holds. Glass, gradients and
clay are effects, not directions: only when the domain calls for them.

## 3. Propose at least three

- One is the category's standard played well; the others differ in structure, not only
  color: another navigation (side rail, top bar, command first), density or way to show the
  key content, so the thumbnails are told apart.
- Each one is a compact plan, then a screen:
  - a name that says the idea (`A · Ledger`, not `Option 1`);
  - 4–6 colors named by role and by the domain (`ink`, `paper`, `stamp` → primary, surface,
    accent), one accent for actions, red, orange and green only for states;
  - one or two font families with their roles;
  - the radius, the depth (borders, soft shadows, layered shadows or tinted surfaces: one of
    them), the spacing step and the density;
  - the signature, and the honest risk (what may not work).
- Check each plan against `project.md` and the generated look below: what you would draw for
  any similar app is a default, not a choice; change it.
- Each direction is an alternative: `botgma.versions({action: "create", from: 0,
  description})`, the description one short sentence (its name and idea); each plan goes in
  `docs/directions.md` (`botgma.brief({action: "write", name: "directions.md", append: true, text})`).
- Variables and text styles belong to each version: in the alternative, first set the Theme
  colors and text styles of the direction, then draw its key screen with them (`$color.*`,
  `textStyle`, `$space.*`), with real content in the user's language and every kind of
  element: titles, text, numbers, badges, a card, a field, buttons, navigation.

```js
async () => {
  const project = "kwitzy";
  await botgma.versions({project, action: "create", from: 0, description: "A · Ledger: paper and ink, amounts in a serif, borders only"});
  await botgma.variables({project, action: "set", collection: "Theme", modes: ["light", "dark"], vars: {
    "color.bg": {light: "#fbfaf7", dark: "#1e1c18"}, "color.text": {light: "#181611", dark: "#f4f1ea"},
    "color.primary": {light: "#b3261e", dark: "#e46b5f"}}});
  await botgma.fonts({action: "add", family: "Newsreader"});
  await botgma.styles({project, text: {h1: {font: "Newsreader", size: 28, weight: 700, lineHeight: 1.2}}});
  return await botgma.add({project, page: "Mobile", render: true, nodes: [{name: "Expenses", w: 390, h: 844,
    layout: "column", padding: "$space.5", gap: "$space.4", fill: "$color.bg",
    children: [{name: "Title", text: "Dépenses", textStyle: "h1"}]}]});
}
```

Switch back to the default (`botgma.versions({action: "switch", id: 0})`) when done. The
user compares them in the app's Versions and keeps one: they make it the default there
(Versions › Set default; agents cannot). Write the choice and why in Decisions, then build the
design system in it. The others stay; a note "Another direction: …" asks for one more.

## 4. The generated look

These read as made by an AI; use them only when `project.md` asks for them:

- a cream background with a terracotta accent, or near-black with one acid accent;
- identical rounded cards with the same soft shadow, a card inside a card, a colored bar on
  one side of a rounded box;
- an uppercase label above every heading, meta joined with middle dots, "01 / 02 / 03"
  section numbers, a monospace face for small labels, "→" after button text, italic accent
  words in headlines, labels written "WORD — fragment";
- a purple-to-blue gradient, gradient text, glass as decoration, an emoji as an icon;
- pill buttons and the same large radius on everything;
- everything centered, a big number with a small label as the only idea.
