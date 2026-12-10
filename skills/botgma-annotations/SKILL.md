---
name: botgma-annotations
description: Work through every open Botgma annotation — the notes the user pinned in the app, and the user's answers to the agent's own notes — fixing each one in the maquette or in the code and resolving it as soon as it is done. Use when the user types /botgma-annotations, asks to "do the annotations", "fix the notes", "process the feedback" of a maquette, or says they left annotations in Botgma.
---

# Fix the annotations

The user pins notes in the Botgma app instead of writing them in the chat. Each one is a
request: make the change, then resolve the note so its pin disappears and the user follows
your progress. Your own notes (proposals, questions: `botgma.annotations({action: "add", text})`) are in the same
list in the app, marked with your name, and the user answers them there: each answer is a
request too.

## 1. Read them all first

- `botgma.annotations({project})` lists them; while you work, a result that ends "the user
  wrote N new note(s) or replies" means more came in: list them again. Each note says who wrote it (`user` or
  `you`), where it is (a layer `node`, a spot `x`,`y`, or the whole maquette), its text, then
  its replies (`↳ user: …`). Texts are Markdown, rendered in the app: write yours the same way.
- Your notes to act on are those whose last reply is the user's (marked "the user answered:
  act on it"). Your notes without an answer wait for the user: leave them.
- A note marked "sent to …" was handed from the app to a thread of that agent app (T3 Code,
  Claude Code, Codex): that thread fixes it. Leave it, unless you are that thread (its first
  message lists the notes it got).
- Once the maquette has alternatives, each note names its version ("· alternative 2";
  "every version" for older notes) and the list says which one is current.
- `botgma.brief({project, action: "files"})`: `project.md`, what the project is for, how it is
  made and what was already decided. A note that contradicts a decision there is still the user's call: do it,
  and update the decision.
- Group notes by version, then by screen or component. Ask only about the ones that conflict
  or are unclear (one short question each), and do the others meanwhile.

## 2. One screen at a time

Take the notes of one screen (or one component) together: each render and each call costs the
whole conversation again, so one `update` with every patch of the screen and one `render` of
it, not one per note. For each note (a note of the user, or the user's answer to yours: "yes"
means do what you proposed, "no" means drop it, anything else says what to do instead):

1. Get ready:
   - Be on its version (`botgma.versions({action: "switch", id})` when the list says so):
     never fix a note in another version. A note about every version: the current one, the
     others only when it says so.
   - Say you are on them: `botgma.annotations({action: "start", ids})` with the notes of the
     screen (the app rings their pins and shows your name on them while you work).
   - Read the layer: `get_tree` with its id (`props: true` for its values). A note at a spot:
     `render` the screen around it.
   - A note on `n12/n4` is layer `n4` inside instance `n12`: about every instance, change the
     main component; about this one, the instance's props or variant (the `botgma-design-system`
     skill, Components).
2. Decide where the change goes:
   - the maquette (most notes): `update` / `add`, on the main component when it is shared;
   - the code, when the note says so ("in the code", "the app does not match") or when the
     maquette is already right and the project's code differs: change the file named by the
     layer's `source` (or find it), and keep the maquette in step;
   - both, when the note asks for a new behavior (a button, a view): draw it, then code it if
     the project has code;
   - an alternative, when the note asks for another take or options to compare ("try a darker
     version", "show me two layouts"): `botgma.versions({action: "create", from, description})`
     (from the default version, or the one the note names), design it there, then resolve the
     note with a reply saying which alternative holds it. When you change a version, keep its
     description true (`botgma.versions({action: "describe", id, description})`).
   A note about the look ("cramped", "hard to read", "looks cheap") gets the checks of the
   `botgma-polish` skill, and a fix that applies to every screen goes in a variable, a text style
   or a main component.
   A note is about a pattern, not one layer: fix the same thing everywhere it shows, on every
   screen and every device page (a note on the mobile header fixes the tablet and desktop
   headers too), unless it says "only here"; a result that says a screen "is also drawn as …"
   names the others to change. Do only what it asks: no copy, status bar,
   divider or section it did not ask for (propose those in a note).
3. Check, once the screen's notes are done: `render` the screen, once (and run the project's
   tests when you changed code). Fix what it shows before you resolve.
4. Write what it settled in `project.md` (the `botgma` skill, project.md comes first), only
   when it settles a choice (an answer to your proposal, an alternative kept or dropped, a
   rule, a change in the code's structure), with "note aN" as where. A tweak (more spacing, a
   color) needs none.
5. Resolve the screen's notes right away: `botgma.annotations({action: "resolve", ids})`, then the next
   screen. Not all at the end: the user follows the pins going, screen by screen. A proposal the
   user turned down is resolved too, with nothing changed.

In code mode, the notes of one screen take one `execute`, then one more to resolve them once
the render is right:

```js
async () => {
  const project = "kwitzy", ids = ["a3", "a4"];
  await botgma.annotations({project, action: "start", ids});
  await botgma.update({project, updates: [{id: "n42", gap: "$space.6"}, {id: "n57", text: "Save changes"}]});
  return await botgma.render({project, id: "n12"});
}
// After checking the render: await botgma.annotations({project, action: "resolve", ids}).
```

A note that needs the web (a logo, a reference): look it up and draw it faithfully (an `svg`
layer with the real paths, not a lookalike).

## 3. Before you finish

- `botgma.annotations({project})` again: the user may have added or edited notes while you
  worked.
- `botgma.audit({project})` and fix what your changes broke (a text that no longer fits, controls
  of different heights in one row).
- If you switched versions, switch back to the version the maquette was on when you started
  (the user's app shows the current one), and say which versions you changed. A version the
  user keeps becomes the default in the app (Versions › Set default), not by you.
- Tell the user, in a few lines, what each note became, and what you left open with why
  (left unresolved, with your question added by `botgma.annotations({action: "reply", ids: [id], text})` when it
  needs their answer: they answer it in the app).
- Say once that the next round of notes can start in a new conversation (the notes and
  project.md hold all it needs), which costs far less.
