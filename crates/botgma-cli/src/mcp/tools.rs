//! What each MCP tool does.

use super::*;

pub(super) fn annotations(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let p = load_project(store, a)?;
    match s(a, "action").unwrap_or("list") {
        "list" => {
            let notes = botgma_core::annotations::list(store, &p.id);
            if notes.is_empty() {
                return Ok(vec![Content::Text(format!("no annotation on {}", p.id))]);
            }
            let lines: Vec<String> = notes
                .iter()
                .map(|n| {
                    let page = p.page(Some(&n.page)).map(|pg| pg.name.clone()).unwrap_or_else(|_| n.page.clone());
                    let on = match (&n.node, &n.node_name) {
                        (Some(id), Some(name)) => format!(" on {name} ({id})"),
                        (Some(id), None) => format!(" on {id}"),
                        _ => String::new(),
                    };
                    format!("{} · page {page}{on}: {}", n.id, n.text)
                })
                .collect();
            Ok(vec![Content::Text(format!(
                "{} annotation(s) on {} — resolve each one once fixed:\n{}",
                notes.len(),
                p.id,
                lines.join("\n")
            ))])
        }
        "add" => {
            // Notes for the user too: the app shows them as pins.
            let text = s(a, "text").ok_or("'text' is required")?;
            let node = s(a, "id").map(|id| {
                let name = p.find(id).and_then(|n| n.get("name")).and_then(Value::as_str).unwrap_or(id);
                (id.to_string(), name.to_string())
            });
            let idx = match node.as_ref() {
                Some((id, _)) => p.page_of(id.split('/').next().unwrap_or(id)).ok_or_else(|| format!("node '{id}' not found"))?,
                None => page_idx(store, &p, a)?,
            };
            let at = match node.as_ref().and_then(|(id, _)| render::bounds(store, &p, id)) {
                Some(b) => ((b.0 + b.2) as f64, b.1 as f64),
                None => (a.get("x").and_then(Value::as_f64).unwrap_or(0.0), a.get("y").and_then(Value::as_f64).unwrap_or(0.0)),
            };
            let n = botgma_core::annotations::add(store, &p.id, &p.pages[idx].id, node, text, at)?;
            Ok(vec![Content::Text(format!("added annotation {} on page {}", n.id, p.pages[idx].name))])
        }
        "resolve" => {
            let ids = id_list(a)?;
            let n = botgma_core::annotations::remove(store, &p.id, &ids)?;
            Ok(vec![Content::Text(format!("resolved {n} annotation(s)"))])
        }
        "update" => {
            let id = id_list(a)?.into_iter().next().ok_or("'ids' needs the note to update")?;
            let text = s(a, "text").ok_or("'text' is required")?;
            let n = botgma_core::annotations::update(store, &p.id, &id, text)?;
            Ok(vec![Content::Text(format!("{}: {}", n.id, n.text))])
        }
        other => Err(format!("unknown action '{other}'")),
    }
}

pub(super) fn selection(store: &Store) -> ToolResult {
    let state = store.state();
    let Some(sel) = state.get("selection").filter(|v| v.get("id").is_some()) else {
        return Ok(vec![Content::Text("nothing is selected in the Botgma app".into())]);
    };
    let project = sel.get("project").and_then(Value::as_str).unwrap_or("");
    let id = sel.get("id").and_then(Value::as_str).unwrap_or("");
    let name = sel.get("name").and_then(Value::as_str).unwrap_or(id);
    let p = store.load(project)?;
    let idx = p.page_of(id.split('/').next().unwrap_or(id)).unwrap_or(0);
    let tree = render::outline(store, &p, idx, Some(id), 6, true).unwrap_or_default();
    Ok(vec![Content::Text(format!(
        "selected in the app: {name} ({id}) · project {project} · page {}\n{tree}",
        p.pages[idx].name
    ))])
}

pub(super) fn skills(a: &Map<String, Value>) -> ToolResult {
    let dir =
        crate::skills::dir().ok_or("the Botgma skills folder was not found (set BOTGMA_SKILLS)")?;
    let text = match s(a, "action").unwrap_or("list") {
        "list" => {
            let lines: Vec<String> = crate::skills::list(&dir)
                .into_iter()
                .map(|(n, d)| format!("- {n}: {d}"))
                .collect();
            format!("Botgma skills in {}:\n{}", dir.display(), lines.join("\n"))
        }
        "install" => {
            let target = s(a, "path").map(botgma_core::store::shellexpand);
            let lines = crate::skills::install(&dir, target)?;
            format!(
                "{}\nThey take effect in the next Claude Code session.",
                lines.join("\n")
            )
        }
        other => return Err(format!("unknown action '{other}'")),
    };
    Ok(vec![Content::Text(text)])
}

pub(super) fn id_list(a: &Map<String, Value>) -> Result<Vec<String>, String> {
    match a.get("ids") {
        Some(Value::Array(v)) => Ok(v
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect()),
        Some(Value::String(s)) => Ok(vec![s.clone()]),
        _ => Err("'ids' is required".into()),
    }
}

pub(super) fn projects(store: &Store, a: &Map<String, Value>) -> ToolResult {
    match s(a, "action").unwrap_or("list") {
        "list" => {
            let active = store.active_project();
            let mut out = String::new();
            for (p, _) in store.list() {
                let pages: Vec<String> = p
                    .pages
                    .iter()
                    .map(|pg| format!("{} \"{}\" ({} nodes)", pg.id, pg.name, pg.children.len()))
                    .collect();
                let mark = if active.as_deref() == Some(p.id.as_str()) {
                    " (active)"
                } else {
                    ""
                };
                out += &format!("{} \"{}\"{mark}: {}\n", p.id, p.name, pages.join(", "));
            }
            if out.is_empty() {
                out = "no projects yet".into();
            }
            Ok(vec![Content::Text(format!(
                "{out}\nshown in the Botgma app"
            ))])
        }
        "create" => {
            let name = s(a, "name")
                .or(s(a, "project"))
                .ok_or("'name' is required")?;
            let p = store.create(name)?;
            store.set_active(&p.id, Some("p1"));
            store.set_state(
                "show",
                json!({"project": p.id, "page": "p1", "t": now_ms()}),
            );
            let pages: Vec<String> = p
                .pages
                .iter()
                .map(|pg| match pg.device {
                    Some((w, h)) => format!("{} \"{}\" ({w}×{h})", pg.id, pg.name),
                    None => format!("{} \"{}\"", pg.id, pg.name),
                })
                .collect();
            Ok(vec![Content::Text(format!(
                "created project {} (now active) with the standard pages: {}. Put main components on Components (in the Mobile / Tablet / Desktop section when specific to one media), screens in titled sections on Mobile / Tablet / Desktop; Design system and Icons are generated.",
                p.id,
                pages.join(", ")
            ))])
        }
        "open" => {
            let p = load_project(store, a)?;
            store.set_active(&p.id, Some(&p.pages[0].id));
            store.set_state(
                "show",
                json!({"project": p.id, "page": p.pages[0].id, "t": now_ms()}),
            );
            Ok(vec![Content::Text(format!("active project: {}", p.id))])
        }
        "duplicate" => {
            let p = load_project(store, a)?;
            let name = s(a, "name")
                .map(str::to_string)
                .unwrap_or_else(|| format!("{} copy", p.name));
            let copy = store.duplicate(&p.id, &name)?;
            store.set_active(&copy.id, Some(&copy.pages[0].id));
            Ok(vec![Content::Text(format!(
                "duplicated {} as {} ({})",
                p.id,
                copy.id,
                store.project_dir(&copy.id).display()
            ))])
        }
        "rename" => {
            let mut p = load_project(store, a)?;
            p.name = s(a, "name").ok_or("'name' is required")?.to_string();
            store.save(&p)?;
            Ok(vec![Content::Text(format!(
                "renamed {} to \"{}\"",
                p.id, p.name
            ))])
        }
        "delete" => {
            let id = s(a, "project").ok_or("'project' is required to delete")?;
            let p = store.load(id)?;
            let dest = store.trash(&p.id)?;
            Ok(vec![Content::Text(format!(
                "moved project {} to {}",
                p.id,
                dest.display()
            ))])
        }
        other => Err(format!("unknown action '{other}'")),
    }
}

pub(super) fn workspace(store: &Store, a: &Map<String, Value>) -> ToolResult {
    if s(a, "action") == Some("set") {
        let path = s(a, "path").ok_or("'path' is required")?;
        store.set_workspace(&botgma_core::store::shellexpand(path))?;
        text::reload_with(&store.font_dirs());
    }
    let ws = store.workspace();
    let list = store.ids();
    Ok(vec![Content::Text(format!(
        "maquettes folder: {}\n{} maquette(s): {}\ninbox (drop .fig files to import): {}\nfonts: {}\nthe Botgma app shows them (drop a .fig on it to import)\nmachine state (history, Figma cache, token): {}",
        ws.display(),
        list.len(),
        list.iter()
            .map(|(id, _)| id.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        store.inbox_dir().display(),
        store.fonts_dir().display(),
        store.root.display()
    ))])
}

pub(super) fn pages(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    let action = s(a, "action").unwrap_or("list");
    let msg = match action {
        "list" => {
            return Ok(vec![Content::Text(
                p.pages
                    .iter()
                    .map(|pg| {
                        format!(
                            "{} \"{}\"{} — {}{}",
                            pg.id,
                            pg.name,
                            pg.kind
                                .as_ref()
                                .map(|k| format!(" [{k}]"))
                                .unwrap_or_default(),
                            if pg.generated() {
                                "generated from the maquette data".to_string()
                            } else {
                                format!("{} top-level nodes", pg.children.len())
                            },
                            pg.device
                                .map(|(w, h)| format!(", screens {w}×{h}"))
                                .unwrap_or_default()
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            )]);
        }
        "create" => {
            let id = p.new_id("p");
            let name = s(a, "name")
                .map(str::to_string)
                .unwrap_or_else(|| format!("Page {}", p.pages.len() + 1));
            let mut page = Page::new(&id, &name);
            page.background = s(a, "background").map(str::to_string);
            if let Some(kind) = s(a, "kind") {
                let std = botgma_core::store::STANDARD_PAGES
                    .iter()
                    .find(|(k, ..)| *k == kind);
                page.kind = Some(kind.to_string());
                page.device = std.and_then(|s| s.2);
            }
            p.pages.push(page);
            store.set_active(&p.id, Some(&id));
            format!("created page {id} \"{name}\" (now active)")
        }
        "rename" => {
            let i = p.page_index(s(a, "page"))?;
            p.pages[i].name = s(a, "name").ok_or("'name' is required")?.to_string();
            format!("renamed page {}", p.pages[i].id)
        }
        "delete" => {
            if p.pages.len() == 1 {
                return Err("cannot delete the last page".into());
            }
            let i = p.page_index(Some(s(a, "page").ok_or("'page' is required")?))?;
            let pg = p.pages.remove(i);
            format!("deleted page {} \"{}\"", pg.id, pg.name)
        }
        "reorganize" => {
            let changes = botgma_core::rules::reorganize(store, &mut p, true);
            if changes.is_empty() {
                "the maquette is already in order".into()
            } else {
                changes.join("; ")
            }
        }
        "ensure_standard" => {
            let mut changes = p.ensure_standard_pages();
            let moved = botgma_core::rules::consolidate_components(&mut p);
            if moved > 0 {
                let i = botgma_core::rules::components_page(&p).ok_or("no Components page")?;
                botgma_core::rules::arrange_components(store, &mut p, i);
                changes.push(format!("moved {moved} component layers from the device pages to the Components page (one section per media)"));
            }
            if changes.is_empty() {
                "the standard pages are in place".into()
            } else {
                changes.join("; ")
            }
        }
        "set_device" => {
            let i = p.page_index(s(a, "page"))?;
            let w = a
                .get("w")
                .and_then(Value::as_f64)
                .ok_or("'w' is required")? as f32;
            let h = a.get("h").and_then(Value::as_f64).unwrap_or(900.0) as f32;
            p.pages[i].device = Some((w, h));
            // Re-apply the width to the screens already on the page.
            let mut warnings = vec![];
            let page_id = p.pages[i].id.clone();
            let mut kids = std::mem::take(&mut p.pages[i].children);
            for k in kids.iter_mut() {
                if k.get("type").and_then(Value::as_str) == Some("section") {
                    if let Some(Value::Array(screens)) = k.get_mut("children") {
                        botgma_core::rules::prepare_nodes(&p, &page_id, &mut [], &mut warnings)?;
                        for sc in screens.iter_mut() {
                            if sc.get("type").and_then(Value::as_str) == Some("frame")
                                && sc.get("component").is_none()
                            {
                                sc["w"] = json!(w);
                            }
                        }
                    }
                } else if k.get("type").and_then(Value::as_str) == Some("frame")
                    && k.get("component").is_none()
                {
                    k["w"] = json!(w);
                }
            }
            p.pages[i].children = kids;
            format!("page {} screens are now {w}×{h}", p.pages[i].name)
        }
        "set_modes" => {
            let i = p.page_index(s(a, "page"))?;
            p.pages[i].modes = a
                .get("modes")
                .and_then(Value::as_object)
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string())))
                        .collect()
                })
                .unwrap_or_default();
            format!("page {} modes: {:?}", p.pages[i].id, p.pages[i].modes)
        }
        "set_background" => {
            let i = p.page_index(s(a, "page"))?;
            p.pages[i].background = s(a, "background").map(str::to_string);
            format!("page {} background set", p.pages[i].id)
        }
        other => return Err(format!("unknown action '{other}'")),
    };
    store.save(&p)?;
    Ok(vec![Content::Text(msg)])
}

/// Import image sources found anywhere in a node tree into the assets dir.
pub(super) fn import_assets(store: &Store, project: &str, v: &mut Value, warnings: &mut Vec<String>) {
    match v {
        Value::Object(o) => {
            if let Some(Value::String(src)) = o.get("src") {
                let src = src.clone();
                match store.import_asset(project, &src) {
                    Ok(r) => {
                        o.insert("src".into(), Value::String(r));
                    }
                    Err(e) => warnings.push(e),
                }
            }
            for (k, child) in o.iter_mut() {
                if k != "src" {
                    import_assets(store, project, child, warnings);
                }
            }
        }
        Value::Array(items) => {
            for i in items {
                import_assets(store, project, i, warnings);
            }
        }
        _ => {}
    }
}

pub(super) fn check_keys(v: &Value, warnings: &mut Vec<String>) {
    if let Some(o) = v.as_object() {
        let unknown = model::unknown_keys(o);
        if !unknown.is_empty() {
            let who = o
                .get("name")
                .and_then(Value::as_str)
                .or(o.get("id").and_then(Value::as_str))
                .unwrap_or("node");
            warnings.push(format!(
                "{who}: unknown props {} (ignored)",
                unknown.join(", ")
            ));
        }
        for bad in model::bad_values(o) {
            let who = o.get("name").and_then(Value::as_str).or(o.get("id").and_then(Value::as_str)).unwrap_or("node");
            warnings.push(format!("{who}: unsupported {bad}"));
        }
        if let Some(Value::Array(kids)) = o.get("children") {
            for k in kids {
                check_keys(k, warnings);
            }
        }
    }
}

/// Ids of the top-level nodes containing the given nodes.
pub(super) fn top_levels(p: &Project, ids: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for id in ids {
        let mut cur = id.clone();
        while let Some(parent) = p.parent_of(&cur) {
            if p.pages.iter().any(|pg| pg.id == parent) {
                break;
            }
            cur = parent;
        }
        if !out.contains(&cur) {
            out.push(cur);
        }
    }
    out
}

/// Text summary (+ optional renders) after a mutation.
pub(super) fn report(
    store: &Store,
    p: &Project,
    ids: &[String],
    mut warnings: Vec<String>,
    with_render: bool,
    outline_depth: usize,
) -> ToolResult {
    let mut text = String::new();
    let mut images = vec![];
    for id in ids {
        if let Some(idx) = p.page_of(id) {
            text +=
                &render::outline(store, p, idx, Some(id), outline_depth, false).unwrap_or_default();
        }
    }
    // Rendering the pages surfaces warnings (unknown icons, bad colors, missing fonts...).
    let mut pages: Vec<usize> = ids.iter().filter_map(|id| p.page_of(id)).collect();
    // Each page once, even when the ids alternate between pages.
    pages.sort_unstable();
    pages.dedup();
    for idx in pages {
        warnings.extend(render::page(store, p, idx, Mode::Web, 0.0, false).warnings);
    }
    if with_render {
        for top in top_levels(p, ids).into_iter().take(4) {
            match render::node(store, p, &top, Mode::Raster, None).and_then(|r| {
                let scale = auto_scale(r.bounds.2, r.bounds.3);
                render::png(&r.svg, scale)
            }) {
                Ok(png) => images.push(Content::Image(png)),
                Err(e) => warnings.push(format!("render failed for {top}: {e}")),
            }
        }
    }
    warnings.dedup();
    if !warnings.is_empty() {
        text += &format!("\nWarnings:\n- {}", warnings.join("\n- "));
    }
    let mut out = vec![Content::Text(text)];
    out.extend(images);
    Ok(out)
}

pub(super) fn auto_scale(w: f32, h: f32) -> f32 {
    (1600.0 / w.max(h).max(1.0)).clamp(0.05, 2.0)
}

pub(super) fn add(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    let mut nodes = match a.get("nodes") {
        Some(Value::Array(n)) => n.clone(),
        Some(Value::Object(o)) => vec![Value::Object(o.clone())],
        _ => return Err("'nodes' must be an array of node objects".into()),
    };
    let mut warnings = vec![];
    for n in &mut nodes {
        if !n.is_object() {
            return Err(format!("node must be an object, got {n}"));
        }
        import_assets(store, &p.id, n, &mut warnings);
        p.assign_ids(n, false);
        check_keys(n, &mut warnings);
    }
    let parent = match s(a, "parent") {
        Some(par) => par.to_string(),
        None => p.pages[page_idx(store, &p, a)?].id.clone(),
    };
    botgma_core::rules::prepare_nodes(&p, &parent, &mut nodes, &mut warnings)?;
    let adds_components = botgma_core::rules::has_component(&nodes);
    let ids: Vec<String> = nodes
        .iter()
        .filter_map(|n| n.get("id").and_then(Value::as_str).map(str::to_string))
        .collect();
    {
        let list = p.children_mut(&parent)?;
        let at = a
            .get("index")
            .and_then(Value::as_u64)
            .map(|i| (i as usize).min(list.len()))
            .unwrap_or(list.len());
        for (k, n) in nodes.into_iter().enumerate() {
            list.insert(at + k, n);
        }
    }
    if let Some(idx) = p.pages.iter().position(|pg| pg.id == parent) {
        botgma_core::rules::place_new(store, &mut p, idx, &ids);
    }
    if let Some(idx) = ids.first().and_then(|id| p.page_of(id)) {
        if p.pages[idx].kind.as_deref() == Some("components") && adds_components {
            botgma_core::rules::arrange_components(store, &mut p, idx);
        } else if adds_components
            && p.pages
                .iter()
                .any(|pg| pg.kind.as_deref() == Some("components"))
        {
            warnings.push("main components belong on the Components page, in the section of their media when they are specific to one (components are arranged there in sets with all their variants)".into());
        }
    }
    store.save(&p)?;
    if let Some(idx) = ids.first().and_then(|id| p.page_of(id)) {
        store.set_active(&p.id, Some(&p.pages[idx].id));
    }
    report(
        store,
        &p,
        &ids,
        warnings,
        a.get("render").and_then(Value::as_bool).unwrap_or(false),
        50,
    )
}

/// Device size if the node is a screen of a device page (top-level or in a scenario section).
pub(super) fn screen_device(p: &Project, id: &str) -> Option<(f32, f32)> {
    let page = &p.pages[p.page_of(id)?];
    let size = page.device?;
    let parent = p.parent_of(id)?;
    if parent == page.id {
        return Some(size);
    }
    let parent_node = p.find(&parent)?;
    (parent_node.get("type").and_then(Value::as_str) == Some("section")
        && p.parent_of(&parent)? == page.id)
        .then_some(size)
}

pub(super) fn update(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    let updates = match a.get("updates") {
        Some(Value::Array(u)) => u.clone(),
        Some(Value::Object(o)) => vec![Value::Object(o.clone())],
        _ => return Err("'updates' must be an array of {id, ...props}".into()),
    };
    let mut warnings = vec![];
    let mut ids = vec![];
    for mut u in updates {
        let id = u
            .get("id")
            .and_then(Value::as_str)
            .ok_or("each update needs an 'id'")?
            .to_string();
        import_assets(store, &p.id, &mut u, &mut warnings);
        let mut patch = u.as_object().cloned().unwrap_or_default();
        patch.remove("id");
        if let Some(mut kids) = patch.remove("children") {
            if let Value::Array(list) = &mut kids {
                for k in list.iter_mut() {
                    check_keys(k, &mut warnings);
                    p.assign_ids(k, false);
                }
            }
            let node = p
                .find_mut(&id)
                .ok_or_else(|| format!("node '{id}' not found"))?;
            node.as_object_mut()
                .unwrap()
                .insert("children".into(), kids);
        }
        let device = screen_device(&p, &id);
        let node = p
            .find_mut(&id)
            .ok_or_else(|| format!("node '{id}' not found"))?;
        let obj = node.as_object_mut().ok_or("bad node")?;
        for (k, v) in patch {
            if v.is_null() {
                obj.remove(&k);
            } else {
                obj.insert(k, v);
            }
        }
        // Screens of device pages keep the page width.
        if obj.contains_key("w") {
            if let Some((w, _)) = device {
                if obj
                    .get("w")
                    .and_then(Value::as_f64)
                    .map(|x| (x as f32 - w).abs() > 0.5)
                    .unwrap_or(true)
                    && model::node_type(obj) == "frame"
                    && !obj.contains_key("component")
                {
                    warnings.push(format!(
                        "{id}: screens of this page are {w} wide; width kept"
                    ));
                    obj.insert("w".into(), json!(w));
                }
            }
        }
        let unknown = model::unknown_keys(obj);
        if !unknown.is_empty() {
            warnings.push(format!(
                "{id}: unknown props {} (ignored)",
                unknown.join(", ")
            ));
        }
        for bad in model::bad_values(obj) {
            warnings.push(format!("{id}: unsupported {bad}"));
        }
        ids.push(id);
    }
    store.save(&p)?;
    report(
        store,
        &p,
        &ids,
        warnings,
        a.get("render").and_then(Value::as_bool).unwrap_or(false),
        1,
    )
}

pub(super) fn move_nodes(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    let ids = id_list(a)?;
    let mut msgs = vec![];
    let mut index = a.get("index").and_then(Value::as_u64).map(|i| i as usize);
    for id in &ids {
        let (node, old_parent, old_idx) = p
            .remove(id)
            .ok_or_else(|| format!("node '{id}' not found"))?;
        let parent = s(a, "parent")
            .map(str::to_string)
            .unwrap_or(old_parent.clone());
        if botgma_core::store::find_in(std::slice::from_ref(&node), &parent).is_some() {
            return Err(format!("cannot move '{id}' inside itself"));
        }
        let list = p.children_mut(&parent)?;
        let at = index
            .unwrap_or(if parent == old_parent {
                old_idx
            } else {
                list.len()
            })
            .min(list.len());
        list.insert(at, node);
        if let Some(i) = index.as_mut() {
            *i += 1;
        }
        msgs.push(format!("{id} → {parent}[{at}]"));
    }
    store.save(&p)?;
    Ok(vec![Content::Text(format!("moved {}", msgs.join(", ")))])
}

pub(super) fn duplicate(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    let ids = id_list(a)?;
    let mut new_ids = vec![];
    for id in &ids {
        let mut copy = p
            .find(id)
            .cloned()
            .ok_or_else(|| format!("node '{id}' not found"))?;
        let parent = p.parent_of(id).unwrap();
        let top_level = p.pages.iter().any(|pg| pg.id == parent);
        // Top-level copies go to the right of everything on the page, so they never overlap.
        let dx = a
            .get("dx")
            .and_then(Value::as_f64)
            .map(|v| v as f32)
            .unwrap_or_else(|| {
                if top_level && s(a, "parent").is_none() {
                    let idx = p.page_of(id).unwrap_or(0);
                    let page_right = render::page(store, &p, idx, Mode::Web, 0.0, false).bounds;
                    let right_edge = page_right.0 + page_right.2;
                    render::bounds(store, &p, id)
                        .map(|b| right_edge + 80.0 - b.0)
                        .unwrap_or(40.0)
                } else {
                    0.0
                }
            });
        let dy = a.get("dy").and_then(Value::as_f64).unwrap_or(0.0) as f32;
        p.assign_ids(&mut copy, false);
        if let Some(o) = copy.as_object_mut() {
            o.remove("component");
            for (k, d) in [("x", dx), ("y", dy)] {
                if d != 0.0 {
                    let cur = o.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
                    o.insert(k.into(), json!(cur + d));
                }
            }
        }
        let new_id = copy["id"].as_str().unwrap().to_string();
        let target = s(a, "parent").map(str::to_string).unwrap_or(parent.clone());
        let list = p.children_mut(&target)?;
        let pos = list
            .iter()
            .position(|v| v.get("id").and_then(Value::as_str) == Some(id))
            .map(|i| i + 1)
            .unwrap_or(list.len());
        list.insert(pos, copy);
        new_ids.push(new_id);
    }
    store.save(&p)?;
    report(store, &p, &new_ids, vec![], false, 1)
}

/// The maquette in the variable mode asked (`mode`: light, dark…), like the app's theme switch.
fn in_mode(p: Project, a: &Map<String, Value>) -> std::sync::Arc<Project> {
    botgma_core::viewer::themed(std::sync::Arc::new(p), s(a, "mode"))
}

pub(super) fn render_tool(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let p = in_mode(load_project(store, a)?, a);
    let r = match s(a, "id") {
        Some(id) => render::node(store, &p, id, Mode::Raster, s(a, "background"))?,
        None => {
            let idx = page_idx(store, &p, a)?;
            render::page(store, &p, idx, Mode::Raster, 40.0, true)
        }
    };
    let scale = a
        .get("scale")
        .and_then(Value::as_f64)
        .map(|v| v as f32)
        .unwrap_or_else(|| auto_scale(r.bounds.2, r.bounds.3));
    let png = render::png(&r.svg, scale)?;
    let mut text = format!(
        "{}×{} at {}x",
        r.bounds.2.round(),
        r.bounds.3.round(),
        (scale * 100.0).round() / 100.0
    );
    if !r.warnings.is_empty() {
        text += &format!("\nWarnings:\n- {}", r.warnings.join("\n- "));
    }
    Ok(vec![Content::Image(png), Content::Text(text)])
}

pub(super) fn export(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let p = in_mode(load_project(store, a)?, a);
    let id = s(a, "id");
    let format = s(a, "format")
        .map(str::to_string)
        .or_else(|| {
            s(a, "path")
                .and_then(|p| p.rsplit('.').next())
                .map(str::to_ascii_lowercase)
        })
        .unwrap_or_else(|| "png".into());
    let idx = match id {
        Some(_) => 0,
        None => page_idx(store, &p, a)?,
    };
    let scale = a.get("scale").and_then(Value::as_f64).unwrap_or(2.0) as f32;
    let (bytes, _, ext) = render::export(store, &p, id, idx, &format, scale)?;
    let path = match s(a, "path") {
        Some(path) => botgma_core::store::shellexpand(path),
        None => store
            .exports_dir(&p.id)
            .join(format!("{}.{ext}", id.unwrap_or("page").replace('/', "_"))),
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(vec![Content::Text(format!("exported {}", path.display()))])
}

pub(super) fn variables_summary(p: &Project) -> String {
    if p.variables.is_empty() {
        return "no variables yet (variables action=set)".into();
    }
    let vars = botgma_core::vars::Vars::new(&p.variables);
    let mut out = String::new();
    for c in &p.variables {
        out += &format!("{} — modes: {}\n", c.name, c.modes.join(", "));
        for (name, def) in &c.vars {
            let values: Vec<String> = c
                .modes
                .iter()
                .map(|m| botgma_core::vars::Vars::raw(def, c, m).to_string())
                .collect();
            let shown = if values.windows(2).all(|w| w[0] == w[1]) {
                values[0].clone()
            } else {
                c.modes
                    .iter()
                    .zip(&values)
                    .map(|(m, v)| format!("{m}: {v}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            out += &format!("  ${name} ({}) = {shown}\n", vars.type_of(name));
        }
    }
    out
}

/// Replace "$old" references (not "$old.more") in every string.
pub(super) fn rename_refs(v: &mut Value, old: &str, new: &str) -> usize {
    match v {
        Value::String(s) if s.contains(old) => {
            let needle = format!("${old}");
            let mut out = String::new();
            let mut rest = s.as_str();
            let mut n = 0;
            while let Some(i) = rest.find(&needle) {
                let after = &rest[i + needle.len()..];
                let boundary = after
                    .chars()
                    .next()
                    .map(|c| {
                        !(c.is_ascii_alphanumeric()
                            || c == '_'
                            || c == '-'
                            || (c == '.'
                                && after[1..].starts_with(|d: char| d.is_ascii_alphanumeric())))
                    })
                    .unwrap_or(true);
                out.push_str(&rest[..i]);
                if boundary {
                    out.push('$');
                    out.push_str(new);
                    n += 1;
                } else {
                    out.push_str(&needle);
                }
                rest = after;
            }
            out.push_str(rest);
            *s = out;
            n
        }
        Value::Array(a) => a.iter_mut().map(|x| rename_refs(x, old, new)).sum(),
        Value::Object(o) => o.values_mut().map(|x| rename_refs(x, old, new)).sum(),
        _ => 0,
    }
}

pub(super) fn variables(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    match s(a, "action").unwrap_or("get") {
        "get" => Ok(vec![Content::Text(variables_summary(&p))]),
        "set" => {
            let name = s(a, "collection").unwrap_or("Tokens").to_string();
            let modes: Option<Vec<String>> = a.get("modes").and_then(Value::as_array).map(|m| {
                m.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            });
            if p.collection_mut(&name).is_none() {
                p.variables.push(botgma_core::store::Collection {
                    name: name.clone(),
                    modes: modes.clone().unwrap_or_else(|| vec!["default".into()]),
                    vars: Default::default(),
                });
            }
            let c = p.collection_mut(&name).unwrap();
            if let Some(m) = modes.filter(|m| !m.is_empty()) {
                c.modes = m;
            }
            let mut warnings = vec![];
            if let Some(Value::Object(vars)) = a.get("vars") {
                for (k, v) in vars {
                    if k.starts_with('$') || k.contains(char::is_whitespace) {
                        return Err(format!(
                            "bad variable name '{k}': use letters, digits, '.', '-' or '_'"
                        ));
                    }
                    if v.is_null() {
                        c.vars.remove(k);
                        continue;
                    }
                    if let Value::Object(o) = v {
                        let unknown: Vec<&String> = o
                            .keys()
                            .filter(|m| {
                                !c.modes.contains(m)
                                    && !["value", "values", "type", "scope", "description"]
                                        .contains(&m.as_str())
                            })
                            .collect();
                        if !unknown.is_empty() {
                            warnings.push(format!(
                                "{k}: unknown modes {:?} (collection modes: {})",
                                unknown,
                                c.modes.join(", ")
                            ));
                        }
                    }
                    c.vars.insert(k.clone(), v.clone());
                }
            }
            // Check aliases.
            let vars = botgma_core::vars::Vars::new(&p.variables);
            let mut unknown = vec![];
            for c in &p.variables {
                for v in c.vars.values() {
                    vars.unknown_refs(v, &mut unknown);
                }
            }
            for u in unknown {
                warnings.push(format!("alias to unknown variable '${u}'"));
            }
            store.save(&p)?;
            let mut text = variables_summary(&p);
            if !warnings.is_empty() {
                text += &format!("\nWarnings:\n- {}", warnings.join("\n- "));
            }
            Ok(vec![Content::Text(text)])
        }
        "delete" => {
            let name = s(a, "collection")
                .ok_or("'collection' is required")?
                .to_string();
            match a.get("names").and_then(Value::as_array) {
                Some(names) => {
                    let c = p
                        .collection_mut(&name)
                        .ok_or_else(|| format!("collection '{name}' not found"))?;
                    for n in names.iter().filter_map(Value::as_str) {
                        c.vars.remove(n);
                    }
                }
                None => {
                    let before = p.variables.len();
                    p.variables.retain(|c| !c.name.eq_ignore_ascii_case(&name));
                    if p.variables.len() == before {
                        return Err(format!("collection '{name}' not found"));
                    }
                }
            }
            store.save(&p)?;
            Ok(vec![Content::Text(variables_summary(&p))])
        }
        "rename" => {
            let old = s(a, "name")
                .ok_or("'name' is required")?
                .trim_start_matches('$')
                .to_string();
            let new = s(a, "to")
                .ok_or("'to' is required")?
                .trim_start_matches('$')
                .to_string();
            let mut found = false;
            for c in p.variables.iter_mut() {
                if let Some(v) = c.vars.remove(&old) {
                    c.vars.insert(new.clone(), v);
                    found = true;
                }
            }
            if !found {
                return Err(format!("variable '{old}' not found"));
            }
            let mut n = 0;
            for c in p.variables.iter_mut() {
                for v in c.vars.values_mut() {
                    n += rename_refs(v, &old, &new);
                }
            }
            for v in p.styles.text.values_mut() {
                n += rename_refs(v, &old, &new);
            }
            for pg in p.pages.iter_mut() {
                for c in pg.children.iter_mut() {
                    n += rename_refs(c, &old, &new);
                }
            }
            store.save(&p)?;
            Ok(vec![Content::Text(format!(
                "renamed ${old} to ${new} ({n} references updated)"
            ))])
        }
        other => Err(format!("unknown action '{other}'")),
    }
}

pub(super) fn styles(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    if let Some(Value::Object(text)) = a.get("text") {
        for (k, v) in text {
            if v.is_null() {
                p.styles.text.remove(k);
            } else if v.is_object() {
                p.styles.text.insert(k.clone(), v.clone());
            } else {
                return Err(format!("text style '{k}' must be an object"));
            }
        }
        store.save(&p)?;
    }
    Ok(vec![Content::Text(
        serde_json::to_string_pretty(&p.styles).unwrap_or_default(),
    )])
}

/// HTML or JSX + Tailwind for a screen, a component or any layer.
pub(super) fn code(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let p = load_project(store, a)?;
    let id = s(a, "id").ok_or("missing `id`: a screen, a component or any layer (ids from get_tree)")?;
    let format = botgma_core::codegen::Format::parse(s(a, "format"))?;
    Ok(vec![Content::Text(botgma_core::codegen::generate(store, &p, id, format)?)])
}

pub(super) fn export_tokens(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let p = load_project(store, a)?;
    let format = s(a, "format").unwrap_or("tailwind");
    let files: Vec<(&str, String)> = match format {
        "tailwind" | "tailwind-v4" | "tw" => {
            vec![("theme.css", botgma_core::tokens_export::tailwind_v4(&p))]
        }
        "tailwind-v3" | "tw3" => vec![
            (
                "tailwind.config.js",
                botgma_core::tokens_export::tailwind_v3(&p),
            ),
            ("tokens.css", botgma_core::tokens_export::css(&p)),
        ],
        "css" => vec![("tokens.css", botgma_core::tokens_export::css(&p))],
        "json" | "dtcg" => vec![("tokens.json", botgma_core::tokens_export::dtcg_json(&p))],
        other => {
            return Err(format!(
                "unknown format '{other}' (tailwind, tailwind-v3, css, json)"
            ));
        }
    };
    let target = s(a, "path").map(botgma_core::store::shellexpand);
    let mut text = String::new();
    for (name, content) in &files {
        let path = match &target {
            Some(t) if files.len() == 1 && t.extension().is_some() => t.clone(),
            Some(t) => t.join(name),
            None => store.exports_dir(&p.id).join(name),
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, content).map_err(|e| e.to_string())?;
        let shown: String = content.chars().take(6000).collect();
        text += &format!(
            "── {} ──\n{shown}{}\n",
            path.display(),
            if content.chars().count() > 6000 {
                "\n… (truncated)"
            } else {
                ""
            }
        );
    }
    Ok(vec![Content::Text(text)])
}

pub(super) fn components(store: &Store, a: &Map<String, Value>) -> ToolResult {
    let mut p = load_project(store, a)?;
    match s(a, "action").unwrap_or("list") {
        "list" => {
            let mut out = String::new();
            let lib = p.components();
            let ids: Vec<String> = lib
                .iter()
                .filter(|(k, m)| m[0].get("component").and_then(Value::as_str) == Some(k.as_str()))
                .flat_map(|(_, m)| {
                    m.iter()
                        .filter_map(|v| v.get("id").and_then(Value::as_str).map(str::to_string))
                })
                .collect();
            let sizes = render::sizes(store, &p, &ids);
            for (key, mains) in lib {
                let name = mains[0]
                    .get("component")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if key != name {
                    continue;
                }
                out += &format!("{name}\n");
                for m in &mains {
                    let id = m.get("id").and_then(Value::as_str).unwrap_or("?");
                    let size = sizes
                        .get(id)
                        .map(|b| format!(" {}×{}", b.0.round(), b.1.round()))
                        .unwrap_or_default();
                    let variant = m
                        .get("variant")
                        .map(|v| format!(" variant {v}"))
                        .unwrap_or_default();
                    let props = m
                        .get("props")
                        .map(|v| format!(" props {v}"))
                        .unwrap_or_default();
                    out += &format!("  id {id}{size}{variant}{props}\n");
                }
            }
            Ok(vec![Content::Text(if out.is_empty() {
                "no components".into()
            } else {
                out
            })])
        }
        "create" => {
            let id = s(a, "id").ok_or("'id' is required")?;
            let name = s(a, "name").ok_or("'name' is required")?.to_string();
            let node = p
                .find_mut(id)
                .ok_or_else(|| format!("node '{id}' not found"))?;
            let o = node.as_object_mut().unwrap();
            if o.contains_key("of") {
                return Err(format!("'{id}' is an instance: detach it first"));
            }
            o.insert("component".into(), Value::String(name.clone()));
            for k in ["variant", "props"] {
                if let Some(v) = a.get(k).filter(|v| v.is_object()) {
                    o.insert(k.into(), v.clone());
                }
            }
            store.save(&p)?;
            Ok(vec![Content::Text(format!(
                "{id} is now component \"{name}\"; place instances with {{\"of\":\"{name}\"}}"
            ))])
        }
        "arrange" => {
            let idx = match s(a, "page") {
                Some(pg) => p.page_index(Some(pg))?,
                None => botgma_core::rules::components_page(&p)
                    .ok_or("no Components page (pages action=ensure_standard)")?,
            };
            let n = botgma_core::rules::arrange_components(store, &mut p, idx);
            store.save(&p)?;
            Ok(vec![Content::Text(format!(
                "arranged {n} component set(s) on page {}",
                p.pages[idx].name
            ))])
        }
        "states" => Ok(vec![Content::Text(botgma_core::rules::states_report(&p))]),
        "detach" => {
            let id = s(a, "id").ok_or("'id' is required")?;
            let ctx = render::ctx(store, &p);
            let raw = p
                .find(id)
                .and_then(|v| v.as_object().cloned())
                .ok_or_else(|| format!("node '{id}' not found"))?;
            if !raw.contains_key("of") {
                return Err(format!("'{id}' is not an instance"));
            }
            let mut warnings = vec![];
            let mut expanded =
                botgma_core::components::expand(&raw, id, &ctx.components, &mut |w| {
                    warnings.push(w)
                })
                .ok_or("component not found")?;
            if let Some(Value::Array(kids)) = expanded.get_mut("children") {
                for k in kids.iter_mut() {
                    p.assign_ids(k, false);
                }
            }
            *p.find_mut(id).unwrap() = expanded;
            store.save(&p)?;
            report(store, &p, &[id.to_string()], warnings, false, 50)
        }
        other => Err(format!("unknown action '{other}'")),
    }
}

pub(super) fn fonts(store: &Store, a: &Map<String, Value>) -> ToolResult {
    match s(a, "action").unwrap_or("list") {
        "list" => {
            let q = s(a, "query").map(str::to_ascii_lowercase);
            let fams: Vec<String> = text::families()
                .into_iter()
                .filter(|f| {
                    q.as_ref()
                        .map(|q| f.to_ascii_lowercase().contains(q.as_str()))
                        .unwrap_or(true)
                })
                .collect();
            Ok(vec![Content::Text(format!(
                "{} families: {}",
                fams.len(),
                fams.join(", ")
            ))])
        }
        "add" => {
            let family = s(a, "family").ok_or("'family' is required")?;
            let files = text::download_google_font(store, family)?;
            text::reload();
            Ok(vec![Content::Text(format!(
                "installed {} ({} files)",
                family, files
            ))])
        }
        other => Err(format!("unknown action '{other}'")),
    }
}
