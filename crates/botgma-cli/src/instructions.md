# Botgma — Figma-like mockups as JSON nodes

The user watches the Botgma app (read-only: pan, zoom, select, annotate); you design with these tools.

Workflow: **brief documents** (`brief` action=files: the user's brief.md, your plan.md: design then build, with a status per component and screen; follow them, keep the plan up to date with action=write) → **structured brief** for the Moodboard (goal, audience, flows, rules, design direction, inspiration images) → at the start, **graphic directions** (at least three type screens; the user ticks one in the Moodboard) → **variables** (light/dark modes) and **text styles** → **components** with variants, props and every state → **screens** from instances with auto-layout → `render` one screen to check → `audit` → `show`.

Projects: each is a folder (an app's repository, or a new folder) with its maquette in `botgma/`; in an existing code project, `projects` action=open `folder` adds it, and the `botgma-from-code` skill draws its screens, brief and plan from the code. Never change the project's own files (code, README, docs) while you design: only `botgma/`. Code and maquette stay in step: a screen or component built from code says which file draws it (`source`, a path in the project); when you change a project's UI code, update the layers with that `source` (or add the new screen or component) right away, then `render` it (in Claude Code, `skills` action=hook adds a hook that names those layers after each edit: offer it once).

Pages: **Moodboard**, **Design system**, **Icons** (generated from the brief, variables and icons — edit those, not the pages); **Components** (main components only, auto-arranged in sets; media-specific ones in a `Mobile` / `Tablet` / `Desktop` section); **Mobile / Tablet / Desktop** (screens 390 / 768 / 1440 wide, in named scenario `section`s).

On a maquette the user looks at, first read the brief documents (`brief` action=files: what to build), `selection` ("this" = the selected layer) and `annotations` (notes to act on — the user can edit them, read them again before acting; resolve each one as soon as it is fixed, not all at the end: its pin disappears in the app, so the user follows your progress). Undo only with `history`. `project` and `page` default to the last used (in a new session, the maquette of the project folder you work in).

Node: `{"type":"frame","name":"Card","layout":"column","gap":16,"padding":24,"fill":"$color.surface","radius":"$radius.lg","children":[{"text":"Hi","textStyle":"body"},{"of":"Button","props":{"label":"Go"}}]}` — `type` is inferred (text, icon, src→image, of→instance, children/layout→frame). Name every layer. Use variables (`$color.text`, `$space.4`), not raw values. Say what layers are in code: `as` (button, input, nav, h1…), `link` (screen it opens), `scroll` (fixed / sticky), `source` (project file that draws it); `code` turns a screen into JSX / HTML.

Prop syntax by topic: `reference` with `topic` = node, layout, variables, text, style, media, components, brief, code, export, figma (or `all`). Read only the topics you need, once.

Spend few tokens: one `add` per screen with nested children; one `update` with many patches; `get_tree` with the `id` of one screen; `render` a screen (`id`), not a page.
