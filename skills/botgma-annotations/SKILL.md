---
name: botgma-annotations
description: Use when the user asks to do, fix or process the annotations, notes or feedback they left in the Botgma app, or answered the agent's own notes there (/botgma-annotations).
---

# Fix the annotations

The user pins notes in the Botgma app instead of writing in the chat. Each one is a request:
make the change, then resolve the note so its pin disappears while the user watches. Your
own notes (proposals, questions) are in the same list; the user's answer to one is a request
too.

## 1. Read them all first

- `botgma.annotations({project})` lists them; while you work, a result that ends "the user
  wrote N new note(s) or replies" means more came in: list them again. It says who wrote each (`user` or `you`), where (a layer
  `node`, a spot `x`,`y`, or the whole maquette), its Markdown text, then its replies
  (`↳ user: …`). Write yours in Markdown too.
- Act on the user's notes and on your notes whose last reply is the user's ("the user
  answered: act on it"). Leave your unanswered notes, and a note "sent to …" another thread
  fixes (unless you are that thread: its first message lists its notes). In T3 Code, the
  user's replies to the notes you sent, added or answered also come to your thread as a message:
  act on them the same way.
- With alternatives, each note names its version and the list says which one is current.
- Read `project.md` (`brief` action=files). A note that contradicts a decision is still the
  user's call: do it, and update the decision.
- Group the notes by version, then by screen or component. Ask about the ones that conflict
  or are unclear (one short question each, by `reply`) and do the others meanwhile.

## 2. One screen at a time

Take the notes of one screen (or component) together: one `update` with every patch, one
`render`, not one per note ("yes" to your proposal means do it, "no" means drop it).

1. **Get ready**: be on the note's version (`versions` action=switch when the list says so);
   `annotations` action=start with the screen's notes (the app rings their pins); `get_tree`
   the layer (`props: true` for its values), or `render` around a spot. A note on `n12/n4` is
   layer `n4` inside instance `n12`: about every instance, change the main; about this one,
   its props or variant.
2. **Decide where it goes**:
   - the maquette (most notes), on the main component when it is shared;
   - the code, when the note says so or when the maquette is right and the code differs: the
     file the layer's `source` names, and keep the maquette in step;
   - both, for a new behavior (draw it, then code it if the project has code);
   - an alternative, for another take or options to compare (`versions` action=create, then
     resolve with a reply naming it).
3. **Fix the pattern, not the layer**: the same thing everywhere it shows, on every screen
   and device page (a note on the mobile header fixes the desktop one), unless it says "only
   here"; a result that says a screen "is also drawn as …" names the others to change. A note on spacing, radius, shadow or alignment changes the rule's variables and
   every container or element that follows it (`botgma-design-system`, Containers and
   elements), then every screen it reaches (`botgma`, Change once). A note on the look
   ("cramped", "cheap") gets the checks of `botgma-design-system`, Check the look. Do only
   what it asks; propose the rest in a note.
4. **Check**: `render` the screen once (and run the project's tests when you changed code);
   fix what it shows.
5. **Write** in `project.md` only what settles a choice (an answer to your proposal, an
   alternative kept, a rule), with "note aN" as where.
6. **Resolve** the screen's notes right away (`annotations` action=resolve), then the next
   screen: the user follows the pins going. A proposal turned down is resolved too.

```js
async () => {
  const project = "kwitzy", ids = ["a3", "a4"];
  await botgma.annotations({project, action: "start", ids});
  await botgma.update({project, updates: [{id: "n42", gap: "$space.gap"}, {id: "n57", text: "Save changes"}]});
  return await botgma.render({project, id: "n12"});
}
// Once the render is right: await botgma.annotations({project, action: "resolve", ids}).
```

A note that needs the web (a logo, a reference): look it up and draw it faithfully (an `svg`
layer with the real paths, not a lookalike).

## 3. Before you finish

- `annotations` again: the user may have added notes while you worked.
- `botgma.audit({project})`, and fix what your changes broke.
- Switch back to the version the maquette was on when you started, and say which versions
  you changed (the user sets the default in the app).
- Tell the user what each note became and what you left open (unresolved, with your question
  as a `reply`), and that the next round can start in a new conversation, which costs less.
