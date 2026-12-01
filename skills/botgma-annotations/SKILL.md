---
name: botgma-annotations
description: Work through every open Botgma annotation — the notes the user pinned in the app — fixing each one in the maquette or in the code and resolving it as soon as it is done. Use when the user types /botgma-annotations, asks to "do the annotations", "fix the notes", "process the feedback" of a maquette, or says they left annotations in Botgma.
---

# Fix the annotations

The user pins notes in the Botgma app instead of writing them in the chat. Each one is a
request: make the change, then resolve the note so its pin disappears and the user follows
your progress.

## 1. Read them all first

- `annotations` (action list) on the project of the current folder (or the one the user
  names). Each note has its page, its layer (`node`, or a spot `x`,`y`, or none: a note on the
  whole page or maquette) and its text.
- `brief` action=files: the brief and the plan the notes may refer to.
- Group notes that touch the same screen or component, and spot the ones that conflict or are
  unclear. Ask about those only (one short question each), and do the others meanwhile.

## 2. One note at a time

For each note:

1. Read the layer: `get_tree` with its id (a note on `n12/n4` is layer `n4` inside instance
   `n12`: change the main component when the note is about every instance, the instance's
   overrides when it is about this one). A note at a spot: `render` the screen around it.
2. Decide where the change goes:
   - the maquette (most notes): `update` / `add`, on the main component when it is shared;
   - the code, when the note says so ("in the code", "the app does not match") or when the
     maquette is already right and the project's code differs: change the file named by the
     layer's `source` (or find it), and keep the maquette in step;
   - both, when the note asks for a new behavior (a button, a view): draw it, then code it if
     the project has code.
   A note about the look ("cramped", "hard to read", "looks cheap") gets the Polish checks of
   the `botgma` skill, and a fix that applies to every screen goes in a variable, a text style
   or a main component.
3. Check: `render` the screen (and run the project's tests when you changed code).
4. Resolve it right away: `annotations` action=resolve `ids:[id]`. Not all at the end.

A note that needs the web (a logo, a reference): look it up, then draw it faithfully (an `svg`
layer with the real paths rather than a lookalike shape).

## 3. Before you finish

- `annotations` list again: the user may have added or edited notes while you worked.
- Tell the user, in a few lines, what each note became, and what you left open with why
  (left unresolved, with a reply added by `annotations` action=update when it needs their
  answer).
