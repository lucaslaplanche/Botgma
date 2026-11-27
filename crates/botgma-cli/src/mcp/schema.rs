//! The MCP tools as the agent sees them: names, descriptions and input schemas.

use serde_json::{Value, json};

pub(super) fn tools() -> Value {
    let project =
        json!({"type": "string", "description": "Project id or name (default: last used)"});
    let page = json!({"type": "string", "description": "Page id or name (default: last used / first page)"});
    let ids = json!({"type": "array", "items": {"type": "string"}});
    json!([
        {
            "name": "workspace",
            "description": "The folder holding the user's maquettes (one sub-folder per maquette, meant to be a git repo), and the inbox where .fig files are auto-imported (while the Botgma app runs). info: show it. set: switch to another folder (created if needed; existing maquettes stay where they are).",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["info", "set"]},
                "path": {"type": "string"}
            }, "required": ["action"]}
        },
        {
            "name": "projects",
            "description": "Maquettes (projects): list, create, open (make active and show it in the viewer), rename, duplicate (copy under `name`), or delete (moved to ~/.botgma/trash). Creating one makes it active with the standard pages.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["list", "create", "open", "rename", "duplicate", "delete"]},
                "project": project, "name": {"type": "string"}
            }, "required": ["action"]}
        },
        {
            "name": "pages",
            "description": "Pages. Every maquette has standard pages: Components (all main components, arranged in sets; components specific to one media go in its section: Mobile, Tablet or Desktop), Design system and Icons (generated from variables, text styles and icons — read-only), Mobile / Tablet / Desktop (screens only; every screen gets the page's width: 390, 768, 1440). Actions: list, create, rename, delete, set_background, set_modes (variable modes for a page), set_device (screen size w×h of a device page), ensure_standard (add missing standard pages, give them their English names and move components found on device pages to the Components page), reorganize (ensure_standard, plus: main components drawn inside screens move to Components and leave an instance, row titles of device pages become scenario sections, sets are arranged — nothing is deleted).",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["list", "create", "rename", "delete", "set_background", "set_modes", "set_device", "ensure_standard", "reorganize"]},
                "kind": {"type": "string", "description": "create: page role (components, mobile, tablet, desktop…)"},
                "w": {"type": "number"}, "h": {"type": "number"},
                "project": project, "page": page, "name": {"type": "string"}, "background": {"type": "string"},
                "modes": {"type": "object"}
            }, "required": ["action"]}
        },
        {
            "name": "get_tree",
            "description": "Outline of a page (or of one node): id, type, name, computed size and absolute position, and authored props. Use it to find ids before update.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "page": page,
                "id": {"type": "string", "description": "Only this node's subtree"},
                "depth": {"type": "integer", "description": "Max depth (default 50)"},
                "props": {"type": "boolean", "description": "Include authored props (default true)"}
            }}
        },
        {
            "name": "add",
            "description": "Add nodes (with nested children) to a page or inside a parent node. Write whole screens in one call using auto-layout. See the reference in the server instructions (or the `reference` tool) for all props. Returns the created ids with computed geometry.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "page": page,
                "parent": {"type": "string", "description": "Parent node id (default: page root)"},
                "index": {"type": "integer", "description": "Insert position among siblings (default: end = on top)"},
                "nodes": {"type": "array", "items": {"type": "object"}, "description": "Node specs, e.g. {\"type\":\"frame\",\"name\":\"Home\",\"w\":390,\"h\":844,\"layout\":\"column\",\"children\":[…]}"},
                "render": {"type": "boolean", "description": "Also return a PNG of the affected top-level frame(s)"}
            }, "required": ["nodes"]}
        },
        {
            "name": "update",
            "description": "Patch props of one or many nodes: [{\"id\":\"n3\",\"fill\":\"#fff\",\"text\":\"Hi\"}]. null removes a prop; \"children\" replaces the children.",
            "inputSchema": {"type": "object", "properties": {
                "project": project,
                "updates": {"type": "array", "items": {"type": "object"}},
                "render": {"type": "boolean", "description": "Also return a PNG of the affected top-level frame(s)"}
            }, "required": ["updates"]}
        },
        {
            "name": "delete",
            "description": "Delete nodes (with their children).",
            "inputSchema": {"type": "object", "properties": {"project": project, "ids": ids}, "required": ["ids"]}
        },
        {
            "name": "move",
            "description": "Reparent and/or reorder nodes. parent = node id or page id/name (top level). index = position among siblings (0 = bottom). To change coordinates use update.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "ids": ids,
                "parent": {"type": "string"}, "index": {"type": "integer"}
            }, "required": ["ids"]}
        },
        {
            "name": "duplicate",
            "description": "Duplicate nodes (deep copy with new ids), inserted right after the originals. Top-level frames are placed to the right by default.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "ids": ids,
                "dx": {"type": "number"}, "dy": {"type": "number"},
                "parent": {"type": "string", "description": "Put the copies in another parent"}
            }, "required": ["ids"]}
        },
        {
            "name": "render",
            "description": "Render a node (cropped to it) or a whole page to PNG and return the image so you can check the result.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "page": page,
                "id": {"type": "string", "description": "Node to render (default: whole page)"},
                "scale": {"type": "number", "description": "Pixel ratio (default: auto, max 2, longest side ≤ 1600px)"},
                "background": {"type": "string", "description": "Background color behind a node render"},
                "mode": {"type": "string", "description": "Variable mode to render in (e.g. dark), like the app's theme switch"}
            }}
        },
        {
            "name": "export",
            "description": "Export a node or a page to a PNG, SVG or PDF file on disk.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "page": page, "id": {"type": "string"},
                "path": {"type": "string", "description": "Output file (.png, .svg or .pdf). Default: <maquette>/exports/"},
                "format": {"type": "string", "enum": ["png", "svg", "pdf"]},
                "scale": {"type": "number", "description": "PNG / PDF pixel ratio (default 2)"},
                "mode": {"type": "string", "description": "Variable mode to export in (e.g. dark)"}
            }}
        },
        {
            "name": "variables",
            "description": "Figma-like variables. get: list collections, modes and values. set: create/merge a collection {collection, modes?, vars:{name: value | {mode: value} | null}} (values: color, number, string, boolean, or \"$alias\"). delete: a collection, or `names` in it. rename: variable `name` -> `to`, updating every reference. Use in any prop as \"$name\" (\"$color.primary/50\" adds opacity); pick modes per frame with \"modes\": {\"Theme\": \"dark\"}.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["get", "set", "delete", "rename"]},
                "project": project,
                "collection": {"type": "string"},
                "modes": {"type": "array", "items": {"type": "string"}, "description": "Modes of the collection, first = default (e.g. [\"light\",\"dark\"])"},
                "vars": {"type": "object"},
                "names": {"type": "array", "items": {"type": "string"}},
                "name": {"type": "string"}, "to": {"type": "string"}
            }, "required": ["action"]}
        },
        {
            "name": "styles",
            "description": "Read or merge text styles: text {name: {font,size,weight,lineHeight,letterSpacing,color,transform…} | null}, used with \"textStyle\":\"name\" (a style named \"default\" applies to all text). Values may reference variables. Call with no args to read.",
            "inputSchema": {"type": "object", "properties": {"project": project, "text": {"type": "object"}}}
        },
        {
            "name": "export_tokens",
            "description": "Export variables + text styles for code: tailwind (v4 CSS @theme, default), tailwind-v3 (tailwind.config.js + tokens.css), css (CSS variables with mode selectors), json (W3C design tokens). Writes the file(s) and returns their content.",
            "inputSchema": {"type": "object", "properties": {
                "project": project,
                "format": {"type": "string", "enum": ["tailwind", "tailwind-v3", "css", "json"]},
                "path": {"type": "string", "description": "Output file or folder (default: <data>/exports/)"}
            }}
        },
        {
            "name": "code",
            "description": "Code of a screen, a component or any layer: JSX (default; a component gives a React function with its props and variants) or HTML, with Tailwind classes from the theme of export_tokens (auto-layout → flex/grid, $variables → utilities, text styles → text-<style>, `as` → element, `link` → anchor, `scroll` → fixed/sticky, vectors → inline SVG). The header lists the other device versions of a screen, the components used and what is not translated. A faithful start: then adapt it to the project (its components, routing, accessibility) and compare with render.",
            "inputSchema": {"type": "object", "properties": {
                "project": project,
                "id": {"type": "string", "description": "Screen, component or layer id (from get_tree)"},
                "format": {"type": "string", "enum": ["jsx", "html"]}
            }, "required": ["id"]}
        },
        {
            "name": "components",
            "description": "list main components (variants, props, ids); create = make node `id` a main component `name` (optional `variant` {prop: value} to add it as a variant of that name, optional `props` defaults used inside as \"{prop}\" placeholders); states = missing variant combinations and interaction states (hover, pressed, focus, disabled, error…); arrange = group the Components page into Figma-like sets, one column per media section (done automatically when mains are added there); detach = turn instance `id` into regular nodes.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["list", "create", "states", "arrange", "detach"]},
                "page": page,
                "project": project, "id": {"type": "string"}, "name": {"type": "string"},
                "variant": {"type": "object"}, "props": {"type": "object"}
            }, "required": ["action"]}
        },
        {
            "name": "icons",
            "description": "Search the 2400+ built-in Lucide icon names (use with {\"icon\":\"name\"}).",
            "inputSchema": {"type": "object", "properties": {
                "query": {"type": "string", "description": "Words, e.g. \"arrow right\", \"user\", \"cart\""},
                "limit": {"type": "integer"}
            }, "required": ["query"]}
        },
        {
            "name": "fonts",
            "description": "list installed font families (optionally filtered by query) or add a Google Font family (downloads all weights), e.g. Inter, Poppins, DM Sans.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["list", "add"]},
                "family": {"type": "string"}, "query": {"type": "string"}
            }, "required": ["action"]}
        },
        {
            "name": "history",
            "description": "Undo or redo previous tool calls on a project.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["undo", "redo"]},
                "project": project, "steps": {"type": "integer"}
            }, "required": ["action"]}
        },
        {
            "name": "show",
            "description": "Suggest a project/page/node to the user: the Botgma app offers a \"suggests …\" shortcut that goes there when clicked (the view never moves by itself, so the user is not disturbed). page \"all\" = every device page side by side; mode = light / dark theme to show it in.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "page": page, "id": {"type": "string"},
                "mode": {"type": "string", "description": "Variable mode to show (e.g. light, dark)"}
            }}
        },
        {
            "name": "import_figma",
            "description": "Import Figma into a new maquette. Prefer a .fig file (`file`): Figma > main menu > File > Save local copy — it needs no API call and keeps variables with their real names. Otherwise a Figma URL (all pages, or the page/node in node-id) through the REST API: auto-layout, components (variants, props, linked instances with overrides), text styles, color/effect styles as variables, fills, strokes, effects, images and exact vector shapes. The Figma file is cached locally (Figma allows only a few API calls per month on Starter plans): pass refresh=true to download it again. Missing fonts are installed from Google Fonts. The user must have saved a Figma token once with `botgma figma-token`.",
            "inputSchema": {"type": "object", "properties": {
                "refresh": {"type": "boolean", "description": "Download the file again instead of using the local cache"},
                "detach": {"type": "boolean", "description": "Import instances as plain frames"},
                "file": {"type": "string", "description": "Import a local file instead of calling the API: a .fig file (Figma > File > Save local copy; no API quota, keeps variables with their names) or a saved Figma REST JSON"},
                "url": {"type": "string", "description": "Figma file or node URL (https://www.figma.com/design/<key>/...?node-id=1-2); not needed with `file`"},
                "name": {"type": "string", "description": "Project name (default: the Figma file name)"},
                "pages": {"type": "array", "items": {"type": "string"}, "description": "Only these page names/ids (default: all)"}
            }}
        },
        {
            "name": "audit",
            "description": "Check a maquette against its own rules: screens without component instances, repeated structures that should become components, raw colors instead of variables, texts without text style, components missing variants or interaction states. Run it after building screens.",
            "inputSchema": {"type": "object", "properties": {"project": project}}
        },
        {
            "name": "annotations",
            "description": "Notes the user pinned on the maquette in the Botgma app (on a layer or a spot), for you to act on. list: every note with its page, layer id/name and text. resolve: remove notes once you have made the change (pass their `ids`) — always resolve what you fixed. add: pin a note for the user (`text`, on layer `id` or at `x`,`y` of `page`), e.g. a question about a screen. update: change the `text` of note `ids[0]`.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "page": page,
                "action": {"type": "string", "enum": ["list", "resolve", "add", "update"]},
                "ids": {"type": "array", "items": {"type": "string"}},
                "text": {"type": "string"},
                "id": {"type": "string", "description": "add: the layer the note is about"},
                "x": {"type": "number"}, "y": {"type": "number"}
            }}
        },
        {
            "name": "selection",
            "description": "The layer the user has selected in the Botgma app (\"change this\" means it): project, page, id, name and its tree. Empty when nothing is selected.",
            "inputSchema": {"type": "object", "properties": {}}
        },
        {
            "name": "skills",
            "description": "Botgma skills for Claude Code (how to design, build design systems, import Figma and hand off with Botgma). list = the skills shipped with Botgma and their folder; install = copy them into ~/.claude/skills (or `path`) when the user asks for them. They take effect in the next Claude Code session.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["list", "install"]},
                "path": {"type": "string", "description": "Install folder (default ~/.claude/skills)"}
            }}
        },
        {
            "name": "reference",
            "description": "Full reference of node types and props (same as the server instructions).",
            "inputSchema": {"type": "object", "properties": {}}
        }
    ])
}

