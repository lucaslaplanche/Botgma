//! The MCP tools as the agent sees them: names, descriptions and input schemas. Every session
//! pays for this text: descriptions say what a tool is for, the prop syntax lives in the
//! reference (`reference` tool, by topic).

use serde_json::{Value, json};

pub(super) fn tools() -> Value {
    // project and page default to the last used (said once, in the instructions).
    let project = json!({"type": "string"});
    let page = json!({"type": "string"});
    let ids = json!({"type": "array", "items": {"type": "string"}});
    let mode = json!({"type": "string", "description": "Variable mode, e.g. dark"});
    let render = json!({"type": "boolean", "description": "Also return a PNG of the edited screens"});
    let overwrite = json!({"type": "boolean", "description": "Replace a file that already exists at `path` (refused otherwise, except in the maquette's exports/)"});
    json!([
        {
            "name": "workspace",
            "description": "Where projects are: info lists each project and its folder (its maquette in <folder>/botgma/), the folder new projects go to, the inbox (.fig files dropped there are imported); set `path`: the folder for new projects.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["info", "set"]},
                "path": {"type": "string"}
            }, "required": ["action"]}
        },
        {
            "name": "projects",
            "description": "Projects, each a folder with its maquette in botgma/ (next to the code): list, create (`name`, optional `folder`: a new folder, or an existing project's), open (a maquette, or a project `folder`: an existing code project gets its maquette, its own files untouched; returns its documents and brief), rename, duplicate (as `name`), delete (its botgma/ folder to the trash, never the code).",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["list", "create", "open", "rename", "duplicate", "delete"]},
                "project": project, "name": {"type": "string"},
                "folder": {"type": "string", "description": "create, open: the project's folder, e.g. ~/code/my-app (made when missing)"}
            }, "required": ["action"]}
        },
        {
            "name": "brief",
            "description": "The project's documents and its inspiration. project.md (botgma/project.md, written with the user: goal, flows, scope, rules, platforms, look, code, constraints, decisions, open questions; read it before you design, code, improve or fix, and keep it current: each decision as soon as it is made, the code you find or change) and other documents in botgma/docs/ (folders allowed): files (project.md, then what to do with it now, the maquette's alternatives, the code that draws it and the names of the other documents; `name` reads one); write (`name`, `text`; `section` or `append` changes part of it). Inspiration images, shown on the Inspiration page: get; set (replaces the list, null clears); add (appends `references`); remove (`ids`). Another look to compare is an alternative (`versions` action=create), not a brief field. Syntax: `reference` topic=brief.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["files", "write", "get", "set", "add", "remove"]},
                "name": {"type": "string", "description": "files, write: project.md, or a document in docs/, e.g. research.md or research/notes.md (folders made when missing)"},
                "text": {"type": "string", "description": "write: the Markdown text (the whole document, unless `section` or `append`)"},
                "section": {"type": "string", "description": "write: the heading whose section `text` replaces (e.g. Decisions; added at the end when missing)"},
                "append": {"type": "boolean", "description": "write: add `text` at the end"},
                "project": project,
                "references": {"type": "array", "description": "{src, note, tag, source}"},
                "ids": ids
            }}
        },
        {
            "name": "pages",
            "description": "Pages: list, create, rename, delete, set_background, set_modes, set_device (screen w×h), ensure_standard (add missing standard pages), reorganize (also move components to Components, in the section of the device they are specific to, else Shared, and rows into scenario sections; deletes nothing).",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["list", "create", "rename", "delete", "set_background", "set_modes", "set_device", "ensure_standard", "reorganize"]},
                "kind": {"type": "string", "description": "create: components, mobile, tablet, desktop…"},
                "w": {"type": "number"}, "h": {"type": "number"},
                "project": project, "page": page, "name": {"type": "string"}, "background": {"type": "string"},
                "modes": {"type": "object"}
            }, "required": ["action"]}
        },
        {
            "name": "get_tree",
            "description": "Layers with id, type, name, text, computed size, and position (`@x,y`) unless an auto-layout places them. A page: its sections and screens (depth 2). A node (`id`): its whole subtree.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "page": page,
                "id": {"type": "string"},
                "depth": {"type": "integer"},
                "props": {"type": "boolean", "description": "Also each layer's authored props (fill, layout, padding…)"},
                "format": {"type": "string", "enum": ["outline", "json"], "description": "json: the authored nodes of `id` (or of the page), never cut: for code (code mode) to read and filter"}
            }}
        },
        {
            "name": "find",
            "description": "Find layers by name, text (a text layer's, or a prop an instance gives), component (`of`), type or `source` file: each field given must match, ignoring case, as part of the value. Every page drawn on unless `page` or `within` (a layer id) narrows it. One line per layer: id, type, name, component, text, screen, page; code mode reads `ids`, `hits` (each line's fields) and `total` too. Cheaper than reading trees to locate layers.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "page": page,
                "within": {"type": "string", "description": "Only this layer and the layers inside it"},
                "name": {"type": "string"},
                "text": {"type": "string"},
                "of": {"type": "string", "description": "Instances of this component (its name)"},
                "type": {"type": "string", "description": "frame, text, instance, icon, image…; component for main components"},
                "source": {"type": "string", "description": "Layers drawn by this project file (part of its path)"},
                "limit": {"type": "integer", "description": "Most layers listed (default 50)"}
            }}
        },
        {
            "name": "add",
            "description": "Add nodes with nested children to a page or a `parent`. Build a whole screen in one call. Returns the outline of the new layers and their children, with ids (deeper ones: `find`, `get_tree`); in code mode the result also has `id` (the first node), `ids` and `layers` (id by path of names: `layers[\"Home/Header/Title\"]`). Props: `reference`.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "page": page,
                "parent": {"type": "string"},
                "index": {"type": "integer", "description": "Position among siblings (default: on top; a screen named \"Screen · state\" on a device page goes right after its screen, in that screen's section)"},
                "nodes": {"type": "array", "items": {"type": "object"}},
                "render": render
            }, "required": ["nodes"]}
        },
        {
            "name": "update",
            "description": "Patch nodes: [{\"id\":\"n3\",\"fill\":\"#fff\"},…]. null removes a prop; \"children\" replaces every layer inside with new ones (new ids; `children: null` is refused: `delete` removes layers). Returns the outline of up to 3 patched layers; a larger batch gets one line, unless it gives new children (then each layer is outlined with them, two levels, as `add` does). In code mode the result also has `ids`, and `layers` (id by path of names) with new children.",
            "inputSchema": {"type": "object", "properties": {
                "project": project,
                "updates": {"type": "array", "items": {"type": "object"}},
                "outline": {"type": "boolean", "description": "Outline every patched layer, whatever the batch size"},
                "render": render
            }, "required": ["updates"]}
        },
        {
            "name": "delete",
            "description": "Delete nodes and their children.",
            "inputSchema": {"type": "object", "properties": {"project": project, "ids": ids}, "required": ["ids"]}
        },
        {
            "name": "move",
            "description": "Reparent or reorder nodes: `parent` (node or page), `index` (0 = bottom).",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "ids": ids,
                "parent": {"type": "string"}, "index": {"type": "integer"}
            }, "required": ["ids"]}
        },
        {
            "name": "duplicate",
            "description": "Copy nodes (new ids) after the originals; top-level frames go to the right.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "ids": ids,
                "dx": {"type": "number"}, "dy": {"type": "number"},
                "parent": {"type": "string"}
            }, "required": ["ids"]}
        },
        {
            "name": "render",
            "description": "PNG of a node (`id`, at 1×) or of a page, to check the design. A page too large to read lists its screens instead. The same image as your last render of it is not sent again (the text says unchanged) unless `force`.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "page": page,
                "id": {"type": "string"},
                "scale": {"type": "number", "description": "Pixel ratio, e.g. 2 to read small details"},
                "background": {"type": "string", "description": "With `id`: the color behind the node (a page renders on its own background)"},
                "mode": mode,
                "force": {"type": "boolean", "description": "Send the image even when it is the same as your last render of it"}
            }}
        },
        {
            "name": "export",
            "description": "Write a node or page to a PNG, WebP (lossless), SVG (text as outlines) or PDF file (default: <maquette>/exports/). PNG and WebP at `scale` (default 3).",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "page": page, "id": {"type": "string"},
                "path": {"type": "string"},
                "overwrite": overwrite,
                "format": {"type": "string", "enum": ["png", "webp", "svg", "pdf"]},
                "scale": {"type": "number"},
                "mode": mode
            }}
        },
        {
            "name": "variables",
            "description": "Figma-like variables. get; set {collection, modes?, vars:{name: value | {mode: value} | \"$alias\" | null}}; delete (`names` or `name`: those variables; `collection` alone: the whole collection); rename `name` → `to` (updates references). Syntax: `reference` topic=variables.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["get", "set", "delete", "rename"]},
                "project": project,
                "collection": {"type": "string"},
                "modes": {"type": "array", "items": {"type": "string"}, "description": "First = default"},
                "vars": {"type": "object"},
                "names": {"type": "array", "items": {"type": "string"}},
                "name": {"type": "string"}, "to": {"type": "string"}
            }, "required": ["action"]}
        },
        {
            "name": "styles",
            "description": "Text styles: no args reads them; `text` {name: {font, size, weight, lineHeight, letterSpacing, color…, tablet?: {…}, desktop?: {…}} | null} merges into each style, key by key (a null key removes it, a null style deletes it). Used with \"textStyle\"; \"default\" applies to all text.",
            "inputSchema": {"type": "object", "properties": {"project": project, "text": {"type": "object"}}}
        },
        {
            "name": "export_tokens",
            "description": "Write variables and text styles for code: tailwind (v4 @theme, default), css, json (W3C). Returns the file path.",
            "inputSchema": {"type": "object", "properties": {
                "project": project,
                "format": {"type": "string", "enum": ["tailwind", "css", "json"]},
                "path": {"type": "string", "description": "A folder (default: <maquette>/exports/), or a file for a one-file format"},
                "overwrite": overwrite
            }}
        },
        {
            "name": "code",
            "description": "Code of a screen, a component or any layer: JSX (default; a component gives a React function with its props and variants) or HTML, with Tailwind classes from the theme of export_tokens (auto-layout → flex/grid, $variables → utilities, text styles → text-<style>, `as` → element, `link` → anchor, `scroll` → fixed/sticky, vectors → inline SVG). A screen designed on several devices (same name on Mobile / Tablet / Desktop) gives one mobile-first markup: what changes gets md: (tablet) / lg: (desktop), layers of one device only are hidden elsewhere. The header gives the project file of the screen and of each component (`source`: edit or reuse it), what could not be merged and what is not translated. A faithful start: then adapt it to the project (its components, routing, accessibility) and compare with render.",
            "inputSchema": {"type": "object", "properties": {
                "project": project,
                "id": {"type": "string", "description": "Screen, component or layer id (from get_tree)"},
                "format": {"type": "string", "enum": ["jsx", "html"]},
                "responsive": {"type": "boolean", "description": "Merge the device versions of a screen (default true); false gives this version only"}
            }, "required": ["id"]}
        },
        {
            "name": "components",
            "description": "list (one line per component, with its instance count and the first sentence of its description; `name` for all of it, its variants and ids); create (node `id` becomes component `name`, with `variant` / `props` and a `description`: what it is for, when to use it rather than a similar one); states (missing variants and states); arrange (Components page sets); detach (instance `id`).",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["list", "create", "states", "arrange", "detach"]},
                "page": page,
                "project": project, "id": {"type": "string"}, "name": {"type": "string"},
                "variant": {"type": "object"}, "props": {"type": "object"},
                "description": {"type": "string", "description": "create: what the component is for and when to use it (stored as the main's `note`)"}
            }, "required": ["action"]}
        },
        {
            "name": "icons",
            "description": "Search the 2400+ Lucide icon names ({\"icon\":\"name\"}).",
            "inputSchema": {"type": "object", "properties": {
                "query": {"type": "string"},
                "limit": {"type": "integer"}
            }, "required": ["query"]}
        },
        {
            "name": "fonts",
            "description": "list installed families (`query` filters) or add a Google Font `family`.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["list", "add"]},
                "family": {"type": "string"}, "query": {"type": "string"}
            }, "required": ["action"]}
        },
        {
            "name": "history",
            "description": "Undo or redo whole operations: each tool call is one step (in code mode, each botgma.<tool>() inside `execute`, not the whole `execute`). The app has no undo.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["undo", "redo"]},
                "project": project, "steps": {"type": "integer"}
            }, "required": ["action"]}
        },
        {
            "name": "versions",
            "description": "The maquette's default version and its alternatives: other takes to propose or compare (a layout, a palette, a flow) without touching the default. list them (the current one marked); create an alternative `from` a version (default: the current one) with a `description` of what it tries (required): the maquette becomes it, in the user's app too; switch to version `id` (0 = default); describe version `id`, any of them: versions have no title (Default, then 1, 2…), their description says what each holds, so write it for one the user started and keep it true when you change a version. Your edits go to the current version; switching swaps the whole maquette and starts a new undo history.",
            "inputSchema": {"type": "object", "properties": {
                "project": project,
                "action": {"type": "string", "enum": ["list", "create", "switch", "describe"]},
                "from": {"type": "integer", "description": "create: the version it starts from (0 = default)"},
                "id": {"type": "integer", "description": "switch, describe: the version (0 = default; `version` is read the same)"},
                "description": {"type": "string", "description": "create, describe: what the version tries or holds, in one short sentence of at most 12 words (Markdown, rendered in the app)"}
            }}
        },
        {
            "name": "show",
            "description": "Suggest a maquette, page or node to the user (the app offers a shortcut; the view never jumps).",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "page": page, "id": {"type": "string"},
                "mode": mode
            }}
        },
        {
            "name": "import_figma",
            "description": "Import Figma into a new maquette: a .fig `file` (Figma › File › Save local copy; preferred, no API quota) or a `url` (REST API, cached; `refresh` only when the file changed; token saved with `botgma figma-token`, never asked in chat).",
            "inputSchema": {"type": "object", "properties": {
                "file": {"type": "string"},
                "url": {"type": "string"},
                "refresh": {"type": "boolean"},
                "detach": {"type": "boolean", "description": "Instances as plain frames"},
                "name": {"type": "string"},
                "pages": {"type": "array", "items": {"type": "string"}}
            }}
        },
        {
            "name": "audit",
            "description": "Check a maquette: screens without instances, structures repeated on several screens, instances restyled instead of using a variant, raw colors, radii and shadows, unstyled texts, symbols written as text, layers and shadows cut by a container, nested corners as round as the outer one, components set to a width around their text, texts that do not fit, rows of controls of different heights, components drawn alike under different names, unused variables, missing component states, containers placed by x/y instead of an auto-layout, spacing off the scale or instead of $space.* variables, components nothing uses or used once, screens out of order (outside a section, sections numbered with a gap, a catch-all section, a state away from its screen).",
            "inputSchema": {"type": "object", "properties": {"project": project}}
        },
        {
            "name": "annotations",
            "description": "Notes on the maquette: the user's, pinned in the app, and yours, which the user answers there (how to work through them: the `botgma-annotations` skill). list shows both with their replies; start `ids` when you begin fixing one (the app shows you on its pin); resolve `ids` as soon as each one is fixed (the user sees its pin go; the app keeps it under Done, where the user can reopen it as a new request); add a note (a proposal or a question: `text` on layer `id`, at `x`,`y` of `page`, or with neither on the whole maquette); reply `text` to note `ids[0]` (in T3 Code, a note you add or answer keeps your thread: the user's replies come there as a message); update the `text` of note `ids[0]`. A note belongs to the version current when it was written: list names it when there are alternatives.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "page": page,
                "action": {"type": "string", "enum": ["list", "start", "resolve", "add", "update", "reply"]},
                "ids": ids,
                "text": {"type": "string", "description": "Markdown, rendered in the app: **bold**, *italic*, `code`, [links](url), \"- \" items"},
                "id": {"type": "string"},
                "x": {"type": "number"}, "y": {"type": "number"}
            }}
        },
        {
            "name": "selection",
            "description": "The layer the user selected in the app (\"this\"), with its tree.",
            "inputSchema": {"type": "object", "properties": {}}
        },
        {
            "name": "skills",
            "description": "Botgma's workflows (skills): list them, or read one (`name`) before its task, as the server instructions say. install copies them into ~/.claude/skills (or `path`) only when the user asks, for Claude Code to load them by itself, with the hook; hook adds only the Claude Code hook that, after each edit of UI code, says which layers of the maquette to update; stop_hook, only when the user asks, the one that makes the agent go on when it stops while the user wrote new notes.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["list", "read", "install", "hook", "stop_hook"]},
                "name": {"type": "string", "description": "read: the skill, e.g. botgma-annotations"},
                "path": {"type": "string"}
            }}
        },
        {
            "name": "reference",
            "description": format!("Prop syntax by topic: {}, or all. No topic lists them.", super::reference_topics().join(", ")),
            "inputSchema": {"type": "object", "properties": {
                "topic": {"type": "string", "description": "One or more topics, comma-separated"}
            }}
        }
    ])
}
