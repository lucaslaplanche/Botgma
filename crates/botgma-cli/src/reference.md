# Botgma reference — one section per `reference` topic

## node — Node, geometry & constraints
`{"type":"frame","name":"Card", ...props, "children":[...]}` — ids are generated (returned by add, listed by get_tree with computed sizes). Give meaningful `name`s: overrides and the tree use them.
`type` is inferred when omitted: text→text, icon→icon, src→image, of→instance, svg→svg, d→path, x2/y2→line, children/layout→frame, else rect.
Types: frame (container; clips content unless `clip:false`), section (canvas area grouping screens, light fill, no clip), group, rect, ellipse (`arc` for pies/donuts), text, image, icon, svg, path, line, polygon (`sides`), star (`points`, `innerRadius` 0-1), boolean (`op`: union|subtract|intersect|exclude on its child shapes), instance.
- `x`,`y`: relative to the parent (ignored in auto-layout unless `absolute:true`). Also `"center"`, `"50%"` (scale), or `right`/`bottom` offsets from the parent's edges (pin right/bottom). `w:"fill"` with x/right offsets = pin left & right.
- `w`,`h`: number | `"hug"` (fit content) | `"fill"` (share remaining space in auto-layout; full parent size otherwise; `"fill:2"` = grow 2) | `"50%"`. Defaults: text & frames hug, shapes 100, icons 24, images natural size (ratio kept if only one side is set).
- `minW` `maxW` `minH` `maxH` (a hug frame grown by a min size still applies `justify`/`align` to the larger box), `rotation` (deg), `flipX`, `flipY`. Top-level nodes added without x/y are stacked below the existing content.
- `update` patches many nodes at once: `[{"id":"n4","fill":"#fff"},{"id":"n9","text":"Hi"}]`; null removes a prop, `"children":[…]` replaces the children. `note` (free text) documents a layer: what it does, where it leads. Warnings in results flag unknown props, variables, fonts, icons and components; `history` undoes whole tool calls.

## layout — Auto-layout
- `layout`: `"row"` | `"column"` | `"grid"`; `gap` (or `"auto"` = space-between), `padding`: n | [v,h] | [t,r,b,l]
- `align` (cross axis): start|center|end|stretch; `justify` (main axis): start|center|end|between|around|evenly; `wrap:true` (+ `rowGap`)
- grid: `columns`: 3 | [240,"1fr","2fr","auto"], `rowGap`, `colGap`; children `colSpan`. Cells stretch children horizontally.
- children: `w`/`h` `"fill"`, `alignSelf`, `absolute:true` (overlay positioned with x/y/right/bottom).

## variables — Variables and modes
- Collections group variables that share modes: `variables` action=set `{"collection":"Theme","modes":["light","dark"],"vars":{"color.bg":{"light":"#ffffff","dark":"#0b0b0f"},"color.text":{"light":"$gray.900","dark":"$gray.50"}}}`; a primitives collection usually has one mode: `{"collection":"Primitives","vars":{"gray.900":"#111827","space.4":16,"radius.md":8,"font.sans":"Inter","shadow.card":"0 4 12 0 #0000001a"}}`.
- Tailwind CSS defaults are built in, no need to define them: `$space.<n>` (n × 4px, e.g. `$space.4` = 16), `$radius.xs|sm|md|lg|xl|2xl|3xl|4xl|full`, `$font-size.xs…9xl`, `$weight.thin…black`, `$leading.tight|snug|normal|relaxed|loose`, `$tracking.tighter…widest`, `$shadow.2xs…2xl`, `$blur.xs…3xl`, `$breakpoint.sm…2xl`, `$container.3xs…7xl`. Define a variable with the same name only to change its value: the Design system page and the Tailwind export then show only the changes. Colors and fonts are always the maquette's own.
- Types are inferred: color, number, string, boolean. A value `"$other"` is an alias. Optional explicit form: `{"value"|"values":…, "type":…, "scope":"spacing|radius|font-size|…", "description":…}`.
- Use anywhere in props: `"fill":"$color.bg"`, `"gap":"$space.4"`, `"radius":"$radius.md"`, `"padding":["$space.4","$space.6"]`, `"shadow":"$shadow.card"`, `"visible":"$flags.promo"`, `"text":"$copy.cta"`, inside strings `"stroke":"1 $color.border"`, with opacity `"$color.primary/50"`. `$$` writes a literal `$` (`"text":"$$19"`).
- Modes: `"modes":{"Theme":"dark"}` on any frame applies to its subtree (put a light and a dark copy of a screen side by side); `pages` action=set_modes for a whole page. Unset collections use their first mode.
- Name variables with dots by category (`color.*`, `space.*`, `radius.*`, `font.*`, `font-size.*`, `weight.*`, `leading.*`, `tracking.*`, `shadow.*`, `blur.*`, `breakpoint.*`) so `export_tokens` maps them to Tailwind namespaces (`--color-*`, `--spacing-*`, `--radius-*`…). `variables` action=rename updates every reference.

## text — Text and text styles
- `text` (`\n` = line break) or `spans`: `[{"text":"Bold ","weight":700},{"text":"link","color":"$color.primary","decoration":"underline"}]`.
- `font` (family; default Helvetica Neue; system fonts: `system-ui` / `-apple-system` (San Francisco), `ui-monospace`, `ui-rounded`, `ui-serif`; `fonts` installs Google Fonts like Inter), `size` (16), `weight` (100-900 or "bold"/"semibold"…), `italic`, `color` (or `fill` for gradient text), `lineHeight` (1.4 | "24px" | "150%"), `letterSpacing` (px | "2%" | "0.05em"), `align` left|center|right, `valign` top|center|bottom (with fixed h), `decoration` underline|line-through, `transform` uppercase|lowercase|capitalize, `maxLines` (ellipsis), `paragraphSpacing` (px after each line break), `list` "bullet"|"number" (one item per line), `textStyle`, `stroke` (outline).
- Width hug = one line (only `\n` breaks); fixed or fill width = wraps. In a column with `align:"stretch"` (or text `w:"fill"`) paragraphs wrap to the column width.
- Text styles: `styles` text `{"h1":{"font":"Inter","size":32,"weight":700,"lineHeight":1.2,"letterSpacing":"-1%"},"body":{"size":15,"lineHeight":1.5,"color":"$color.text"}}` → `"textStyle":"h1"`. A style named `default` applies to every text. Node props override the style.

## style — Fills, strokes, effects
- `fill`: paint or array of paints (bottom → top). Colors: `#rgb`, `#rrggbbaa`, `rgb()`, `hsl()`, CSS names, variables `$name`, with opacity `$name/50` or `#000/10`.
  Gradients: `"linear-gradient(135deg, #6366f1 0%, #ec4899 100%)"`, `"radial-gradient(circle at 30% 30%, #fff, #000)"`, or `{"type":"linear","angle":90,"stops":["#a","#b"]}`. Image paint: `{"type":"image","src":"…","fit":"cover|contain|fill|tile"}`.
- `stroke`: `"1 #e5e7eb"`, `"2 dashed $color.border outside"`, `{"width":2,"color":"#000","align":"inside|center|outside","dash":[4,2],"cap":"round","sides":["bottom"]}`, or an array. Closed shapes default to inside, lines/paths to center.
- `radius`: n | [tl,tr,br,bl] | `"full"`; `cornerSmoothing` 0-1 (iOS-like squircle corners, 0.6 ≈ iOS).
- `shadow`: CSS syntax `"0 4 12 0 rgba(0,0,0,.12)"`, several separated by commas, `"inset 0 1 2 #0002"` for inner shadows; or `{"x","y","blur","spread","color","inset"}`.
- `blur` (layer blur), `backdropBlur` (frosted glass: blurs what is behind, combine with a translucent fill), `filter` (CSS-like image adjustments: `"saturate(1.2) contrast(1.1) brightness(0.9) grayscale(1) sepia(.5) hue-rotate(30deg) invert(1) opacity(.5) blur(4)"`), `opacity` 0-1, `blend`: multiply|screen|overlay|darken|lighten|color-dodge|color-burn|hard-light|soft-light|difference|exclusion|hue|saturation|color|luminosity.
- `visible:false`, `mask:true` (the node becomes an alpha mask for ALL its following siblings — put the mask and the masked layers together in a group), `note` (free text, ignored by rendering).

## media — Images, icons, vectors
- image: `src` = local path | https URL | data URI | `"placeholder"`; `fit`: cover|contain|fill|tile; `radius`, `stroke`, `filter` apply.
- icon: `{"icon":"search","size":20,"color":"#111","strokeWidth":2}` — 2400+ Lucide icons; find names with `icons`. Symbols (✓ × + arrows) are icons, never text: a text glyph sits on its baseline, off-center in its box (`audit` lists them).
- svg: `{"svg":"<svg viewBox='0 0 24 24'>…</svg>","w":48,"color":"#f00"}` (raw markup, `color` sets currentColor).
- path: `{"d":"M0 0 C…Z","viewBox":[0,0,24,24],"fill":…,"stroke":…,"fillRule":"evenodd"}`; scaled to w/h.
- line: `{"type":"line","x":0,"y":0,"x2":120,"y2":40,"stroke":"2 #111","arrow":"end|start|both"}`; without x2/y2 it is a horizontal line of width `w` (use `"fill"` for dividers).
- ellipse arc: `"arc":{"start":-90,"end":180,"inner":0.6}` (degrees, 0 = 3 o'clock, clockwise; `inner` = donut hole ratio).

## components — Components, variants, properties
- Main component: any node with `"component":"Button"`, added to the Components page (or to its Mobile / Tablet / Desktop section). **Variants** share the name and differ by `"variant":{"size":"md","state":"hover"}` (one main per combination; the last variant property becomes the set's columns). Make every state: buttons default/hover/pressed/focus/disabled, inputs default/hover/focus/filled/error/disabled, toggles off/on/disabled.
- **Component properties**: declare defaults on the main `"props":{"label":"Button","showIcon":true,"icon":"Icon/Plus"}` and use placeholders inside it: `"text":"{label}"`, `"visible":"{showIcon}"`, `"of":"{icon}"` (instance swap), or inside strings `"Hello {name}"`. The main itself renders with the defaults.
- Instance: `{"of":"Button","variant":{"size":"lg"},"props":{"label":"Sign in","showIcon":false},"w":"fill","overrides":{"Badge":false,"Icon":{"color":"$color.danger"}}}`. Override keys are descendant names, "Parent/Child" paths or ids; they reach into nested instances ("Card/Action/Label", or `{"Action":{"props":{"label":"Open"},"variant":{"kind":"ghost"}}}` to change a nested instance). A string sets text (or icon / src), an object merges props (null removes), false hides. Instance props (x, y, w, fill…) override the component root.
- Instances follow later edits of the main component. `components` action=list shows variants and props; action=create turns a node into a main (with `variant` / `props`); action=detach turns an instance into editable nodes.

## brief — Brief and moodboard
- Brief documents: Markdown files in `<maquette>/brief/` (and its folders: `research/notes.md`) that the user writes and edits in the app's Brief view: `brief.md` (what to build), `plan.md` (your plan: 1. Design: direction, Components and Screens tables with a Design and a Build status per row (todo, doing, review, done); 2. Build: stack and steps; Questions; Decisions), and any other. `brief` action=files reads them all (or `name`); action=write `{"name":"plan.md","text":"# Plan\n…"}` writes one, whole. They come first: when the structured brief or a screen disagrees with them, follow the documents.
- The structured brief says what the app is for and how it should look; the Moodboard page shows it. Fill it from the documents. `brief` action=get reads it (also shown by `projects` open).
- action=set replaces the given fields (null clears one); action=add appends to the lists; action=remove drops references (`ids`):
  `{"goal":"Split expenses between friends","audience":"Students sharing a flat","flows":["Add an expense","Settle up"],"rules":["Amounts in euros, 2 decimals","A friend can be removed only when settled"],"direction":"Warm, playful, generous spacing","keywords":["warm","friendly"],"avoid":["banking look"],"colors":["Terracotta #c2410c","#f5e6d3"],"fonts":["Fraunces (titles)","Inter (body)"]}`
- References (inspiration): `brief` action=add `{"references":[{"src":"~/Downloads/shot.png","note":"Card density and soft shadows","tag":"layout","source":"https://…"}]}` — `src` = local path, URL or data URI (copied into the maquette), or only `source`/`note` for a link. Ids r1, r2… The user can drop images on the Moodboard view too.
- Graphic directions (start of a project): `brief` action=add `{"directions":[{"name":"A · Neo-brutal","note":"paper, ink, lime; mono amounts","screen":{"type":"frame","w":390,"h":844,"layout":"column","children":[…]}}]}` (give the screen its `w` and `h`) — at least three (more when the user asks: an annotation "Another direction: …" on the Moodboard), ids d1, d2…. Each `screen` is the project's key screen in that style, showing every kind of element (titles, text, numbers, badges, a card, a field, buttons, navigation), as nodes (no instances: the design system comes after). The Moodboard shows them side by side; the user ticks one (`brief` get says "chosen"), then the design system follows it. The others stay: the user can switch.
- Before designing: read the documents, write the plan, fill the structured brief, turn colors and fonts into variables and text styles, and follow `rules` and `flows` in the screens. `render` page=Moodboard to look at the references.

## code — Handoff to code
- `as`: the element the layer is in code — `button`, `a`, `input`, `textarea`, `select`, `label`, `nav`, `header`, `footer`, `main`, `section`, `article`, `aside`, `form`, `ul`, `ol`, `li`, `h1`…`h6`, `p`, `span`, `img`. Give it to interactive and landmark layers (buttons, fields, nav, headings): accessibility and the `code` export rely on it. An `input` frame's first text is its placeholder.
- `link`: where a click goes — a screen id or a screen name (`"link":"Checkout"`), or a URL. `code` makes it an anchor.
- `scroll`: `"fixed"` (stays on screen, e.g. a tab bar with `bottom:0`) or `"sticky"` (sticks once scrolled to, e.g. a header) — a hint for code (`fixed` / `sticky` classes) like Figma's scroll behavior.
- The same screen on several devices: give it the same `name` on Mobile, Tablet and Desktop. `code` lists its other versions.
- `code` {id, format: jsx|html}: markup + Tailwind classes of a screen, a component (a React function with its props and variants) or any layer, with the tokens of `export_tokens`. Start the implementation from it, then adapt it to the project and compare with `render`.

## export — Export for code and the maquettes folder
The user can also save the tokens from the app's Export menu. `export_tokens` format `tailwind` (v4: `@theme` with `--color-*`, `--spacing-*`, `--radius-*`, `--text-*` + `--text-*--line-height`…, mode-dependent variables through CSS variables with `.dark` / `[data-theme="dark"]` selectors and a `dark` custom variant), `tailwind-v3` (tailwind.config.js + tokens.css), `css`, `json` (W3C design tokens with modes and aliases).
Maquettes live in the user's workspace folder (`workspace` action=info), one sub-folder each (`maquette.json`, `pages/*.json`, `assets/`, `exports/`), meant to be versioned with git. `projects` lists, creates, opens (also suggests it in the viewer), renames, duplicates and deletes them. The user picks the maquette to look at in the viewer (`M`).

## figma — Figma import
Best: a `.fig` file — `import_figma {file: "…/x.fig"}` (Figma → File → Save local copy; the user can also drop it on the viewer or into `<workspace>/inbox/`). No API call, real variable names, components with variants and props, linked instances with overrides. Otherwise `import_figma {url}` through the REST API (cached locally; Figma allows very few API calls per month on Starter plans — only pass `refresh:true` when the user changed the file; the token is saved once with `botgma figma-token`, never ask for it in chat). Imports bring auto-layout, sizing, text styles, color/effect styles and variables, paints, strokes, effects, images and exact vector shapes; fonts are installed from Google Fonts.
