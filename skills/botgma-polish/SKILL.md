---
name: botgma-polish
description: Polish the look of a Botgma maquette against best-in-class products, check by check, until every check passes. Use before handing screens over, and when the user asks to polish, audit or improve the current look (a new look altogether: botgma-directions).
---

# Polishing a Botgma maquette

Do it before you hand screens over (the `botgma` skill, Workflow), and when the user asks to
polish, audit or improve the current look (choosing a new look is `botgma-directions`).

- **Scope**: the look only; a new screen, feature or copy goes in the open questions.
- **References**: two to four best-in-class products of the same domain and audience (the
  Library's, or ones the user confirms, added with `botgma.brief({action: "add",
  references})`). `render` page Inspiration once to see them.
- **Look**: `render` each screen in each mode (`mode: "dark"`) and device, at most 8 per
  `execute`.
- **Check**: go through the categories below; for each failed check, a located fix: screen,
  layer, current value → new value ("Price: 15 → 17 px, weight 600"). Where a reference does
  better (density, hierarchy, type), say what and copy the principle, not the product.
- **Fix at the source**: a variable, a text style or a main component, so every screen
  follows; when one screen needs another look, a variant of the main. One `update` with every
  patch, then `render` the layers you changed (their `id`), and each screen once at the end.
- **Loop** until every check passes. After three rounds without fewer failures, stop and
  tell the user what blocks.
- **Report** each change numbered and measured (1. body 15 → 16 px, 2. card radius 6 → 12).

```js
// One fix at the source, then the layer it changes, in one round trip.
async () => {
  const project = "kwitzy";
  await botgma.styles({project, text: {body: {size: 16, lineHeight: 1.5}}});
  return await botgma.render({project, id: "n42"});
}
```

The categories:

- **Typography**: 2–3 sizes per screen; body 15–17 px on mobile, line height 1.4–1.6, titles
  tighter (1.1–1.25) with slightly negative tracking, never under 1.05 (accents and
  descenders get cut); lines of 45–75 characters on desktop.
- **Spacing**: on the scale (`botgma.reference({topic: "layout"})`, Spacing); more space
  between groups than inside them; the same side margins on every screen of a device (16–24
  on mobile); on tablet and desktop, the content in a centered column (`maxW`) rather than
  wider margins.
- **Hierarchy**: the one thing the user came for is the largest or heaviest; weight and color
  before size.
- **Contrast**: text ≥ 4.5:1 (≥ 3:1 from 24 px, or 19 px bold), icons, borders of fields and
  focus rings ≥ 3:1, in both modes. Nothing measures it for you: compute the WCAG ratio of
  each text/background pair from `botgma.variables({action: "get"})`.
- **Radius, borders, color, dark mode**: `botgma-design-system`, Consistency.
- **Usability**:
  - every screen of a flow has its states: empty (saying what to do first), loading, error
    with a way out, success, and full or very long content; no dead end: each screen offers
    the next step or a way back, and each action says what happened;
  - one focal point and one primary action per screen, one or two secondary ones, the rest in
    a menu; five entries at most in a tab bar;
  - targets at least 44 × 44 on mobile and 24 on desktop, 8 apart;
  - forms: a visible label on every field, the error next to its field saying how to fix it,
    a loading button that keeps its label; a destructive action asks or can be undone;
  - status never by color alone (an icon or a word too);
  - real content: long names and translations, large numbers (tabular figures when they are
    compared), missing values.
