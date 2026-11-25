# Maquette — mockups as JSON nodes

Workflow: `projects` create → `add` nodes (a whole screen in one call) → look at the PNG (`render`, or `render:true` on add/update) → fix with `update` → `show` to point the user's live viewer at it.
The user watches http://localhost:4747 (read-only, pan/zoom, live refresh). `project` and `page` params are optional: the last used project/page is the default.

## Node
`{"type":"frame","name":"Card", ...props, "children":[...]}` — ids are generated (returned by add, listed by get_tree with computed sizes). Give meaningful `name`s: overrides and the tree use them.
`type` is inferred when omitted: text→text, icon→icon, src→image, of→instance, svg→svg, d→path, x2/y2→line, children/layout→frame, else rect.
Types: frame (container; clips content unless `clip:false`), group, rect, ellipse, text, image, icon, svg, path, line, polygon (`sides`), star (`points`, `innerRadius` 0-1), boolean (`op`: union|subtract|intersect|exclude applied to its child shapes), instance.

## Geometry
- `x`,`y`: relative to the parent (ignored in auto-layout unless `absolute:true`). Also `"center"`, `"50%"`, or `right`/`bottom` offsets from the parent's edges.
- `w`,`h`: number | `"hug"` (fit content) | `"fill"` (share remaining space in auto-layout; full parent size otherwise; `"fill:2"` = grow 2) | `"50%"`. Defaults: text & frames hug, shapes 100, icons 24, images natural size (ratio kept if only one side is set).
- `minW` `maxW` `minH` `maxH`, `rotation` (deg), `flipX`, `flipY`. Top-level frames are artboards: place screens side by side (e.g. x: 0, 480, 960…).

## Auto-layout (frames)
- `layout`: `"row"` | `"column"` | `"grid"`; `gap` (or `"auto"` = space-between), `padding`: n | [v,h] | [t,r,b,l]
- `align` (cross axis): start|center|end|stretch; `justify` (main axis): start|center|end|between|around|evenly; `wrap:true`
- grid: `columns`: 3 | [240,"1fr","2fr","auto"], `rowGap`, `colGap`; children `colSpan`. Cells stretch children horizontally.
- children: `w`/`h` `"fill"`, `alignSelf`, `absolute:true` (overlay positioned with x/y/right/bottom).

## Style
- `fill`: paint or array of paints (bottom → top). Colors: `#rgb`, `#rrggbbaa`, `rgb()`, `hsl()`, CSS names, tokens `$primary`, with opacity `$primary/50` or `#000/10`.
  Gradients: `"linear-gradient(135deg, #6366f1 0%, #ec4899 100%)"`, `"radial-gradient(circle at 30% 30%, #fff, #000)"`, or `{"type":"linear","angle":90,"stops":["#a","#b"]}`. Image paint: `{"type":"image","src":"…","fit":"cover|contain|fill|tile"}`.
- `stroke`: `"1 #e5e7eb"`, `"2 dashed $border outside"`, `{"width":2,"color":"#000","align":"inside|center|outside","dash":[4,2],"cap":"round","sides":["bottom"]}`, or an array. Closed shapes default to inside, lines/paths to center.
- `radius`: n | [tl,tr,br,bl] | `"full"`.
- `shadow`: CSS syntax `"0 4 12 0 rgba(0,0,0,.12)"`, several separated by commas, `"inset 0 1 2 #0002"` for inner shadows; or `{"x","y","blur","spread","color","inset"}`.
- `blur` (layer blur), `backdropBlur` (frosted glass: blurs what is behind, combine with a translucent fill), `opacity` 0-1, `blend`: multiply|screen|overlay|darken|lighten|color-dodge|color-burn|hard-light|soft-light|difference|exclusion|hue|saturation|color|luminosity.
- `visible:false`, `mask:true` (the node becomes an alpha mask for ALL its following siblings — put the mask and the masked layers together in a group), `note` (free text, ignored by rendering).

## Text
- `text` (`\n` = line break) or `spans`: `[{"text":"Bold ","weight":700},{"text":"link","color":"$primary","decoration":"underline"}]`.
- `font` (family; default Helvetica Neue — use `fonts` to install Google Fonts like Inter), `size` (16), `weight` (100-900 or "bold"/"semibold"…), `italic`, `color` (or `fill` for gradient text), `lineHeight` (1.4 | "24px" | "150%"), `letterSpacing` (px | "2%" | "0.05em"), `align` left|center|right, `valign` top|center|bottom (with fixed h), `decoration` underline|line-through, `transform` uppercase|lowercase|capitalize, `maxLines` (ellipsis), `textStyle` (typography token), `stroke` (outline).
- Width hug = one line (only `\n` breaks); fixed or fill width = wraps. In a column with `align:"stretch"` (or text `w:"fill"`) paragraphs wrap to the column width.

## Images, icons, vectors
- image: `src` = local path | https URL | data URI | `"placeholder"`; `fit`: cover|contain|fill|tile; `radius`, `stroke` apply.
- icon: `{"icon":"search","size":20,"color":"#111","strokeWidth":2}` — 2400+ Lucide icons; find names with `icons`.
- svg: `{"svg":"<svg viewBox='0 0 24 24'>…</svg>","w":48,"color":"#f00"}` (raw markup, `color` sets currentColor).
- path: `{"d":"M0 0 C…Z","viewBox":[0,0,24,24],"fill":…,"stroke":…,"fillRule":"evenodd"}`; scaled to w/h.
- line: `{"type":"line","x":0,"y":0,"x2":120,"y2":40,"stroke":"2 #111","arrow":"end|start|both"}`; without x2/y2 it is a horizontal line of width `w` (use `"fill"` for dividers).

## Components
- Main component: any node with `"component":"Button/Primary"` (in add, or `components` action=create). Keep main components on their own page or beside the screens.
- Instance: `{"of":"Button/Primary","w":"fill","overrides":{"Label":"Cancel","Icon":{"icon":"x"},"Bg":{"fill":"$danger"},"Badge":false}}`. Override keys are descendant names (or "Parent/Child" paths); a string sets text (or icon / src), an object merges props (null removes), false hides. Instance props (x, y, w, fill…) override the component root. Instances follow later edits of the main component; `components` action=detach turns one into editable nodes.

## Tokens
`tokens` colors `{"primary":"#4f46e5","text":"#111827"}` → `"$primary"`; typography `{"h1":{"font":"Inter","size":32,"weight":700,"lineHeight":1.2}}` → `"textStyle":"h1"`. A typography token named `default` applies to every text.

## Figma import
`import_figma` with a Figma URL imports the whole file (or the page / node in `node-id`) as a new editable project: auto-layout, sizing, text styles and spans, paints, strokes, effects, images and exact vector shapes. Instances become regular frames (with a `note`), main components keep their `component` name. Fonts are installed from Google Fonts. The user saves a Figma token once with `maquette figma-token` (never ask for the token in chat).

## Tips
- Build a full screen in one `add` with nested children and auto-layout rather than many small calls; then check it with `render`.
- `update` takes many patches at once: `[{"id":"n4","fill":"#fff"},{"id":"n9","text":"Hi"}]`; `"children":[…]` replaces children.
- `history` undoes/redoes whole tool calls. Warnings in tool results flag unknown props, missing fonts/icons/components.
