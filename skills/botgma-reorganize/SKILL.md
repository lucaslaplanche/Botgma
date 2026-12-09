---
name: botgma-reorganize
description: Put an existing Botgma maquette in order without deleting anything — standard pages with English names, every main component on the Components page (grouped by media), scenario sections on the device pages, component sets arranged — then check the result. Use when the user asks to reorganize, tidy, clean up, restructure or "put in order" a maquette, or after a messy Figma import.
---

# Reorganizing a maquette

The goal is the structure every Botgma maquette follows, with nothing removed:

| Page | After reorganizing |
| --- | --- |
| Components | every main component, in sets: in the section of the device it is specific to (Mobile, Tablet, Desktop), else outside the sections (Shared) |
| Inspiration · Design system · Icons | generated from the references and data (never edited) |
| project.md, docs/ | the project's documents: kept as they are (the user's) |
| Mobile · Tablet · Desktop | screens only, one titled section per flow, numbered 1, 2, 3… in the order of the journey; each state ("Screen · state") right after its screen |

## Steps

1. `projects` action=open on the maquette, then `pages` action=list and `render` the device
   pages and the Components page, to know where things are before changing them.
2. `pages` action=reorganize. In one go it:
   - adds the missing standard pages and gives them their English names;
   - moves the component sections, sets and main components of the device pages to the
     Components page (one section per media);
   - moves the main components drawn inside screens to the Components page and leaves an
     instance in their place (same position and size);
   - puts each component set in the group of the media it appears on (directly, or inside
     other components), whatever page it was drawn on: the section of the device it is
     specific to, else Shared, outside the sections (used on several devices, inside a shared
     component, or not used yet); a media section left empty goes;
   - turns the row titles of the device pages (a loose text above a row of screens, as in
     Figma files) into scenario sections named after them;
   - arranges the component sets (shared ones in rows, each section as wide as its widest
     set).
   Nothing is deleted: titles become section names, mains become instances of themselves.
3. Check: `render` the device pages and the Components page again, `components`
   action=states and `audit`. Fix what looks wrong with `update` / `move` (never `delete`
   unless the user asks for it): under "Screens out of order", move each state right after
   its screen, a state left in a catch-all section to its screen's flow, and number the
   sections 1, 2, 3… in the order of the journey.
4. Tell the user what moved (the reorganize report), and that `history` action=undo reverts
   the whole reorganization if they do not like it.

In code mode, steps 2 and 3 in one `execute`:

```js
async () => {
  const project = "kwitzy";
  const report = await botgma.pages({project, action: "reorganize"});
  return report + "\n" + await botgma.components({project, action: "list"});
}
```

## Rules

- Do not delete layers, pages or variables while reorganizing. If something looks useless
  (an empty frame, a leftover title on the Components page), list it and ask.
- Do not rename screens or components: their names are the user's.
