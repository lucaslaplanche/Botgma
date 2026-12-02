//! The app's page, crates/botgma-core/src/viewer.html: its scripts parse, every element it
//! looks up with `$("id")` exists in the markup, and every command it invokes is answered by the
//! desktop app (an arm of `Shell::invoke`'s match in crates/botgma-app/src/main.rs).

use std::collections::BTreeSet;

/// The quoted names that follow each `open` marker, e.g. `$("` → the ids of `$("id")`.
fn quoted_after(text: &str, open: &str) -> BTreeSet<String> {
    text.match_indices(open)
        .filter_map(|(i, _)| text[i + open.len()..].split('"').next())
        .map(str::to_string)
        .collect()
}

fn ids(markup: &str) -> BTreeSet<String> {
    quoted_after(markup, " id=\"")
}

/// The names of the match arms of `fn invoke` (`"name" =>`, `"a" | "b" =>`), up to the next
/// method: only the arms at the indentation of the first one, not those of a nested match.
fn commands(app: &str) -> BTreeSet<String> {
    let Some((_, body)) = app.split_once("fn invoke(") else {
        return BTreeSet::new();
    };
    let body = body.split("\n    fn ").next().unwrap_or(body);
    let arm = |l: &&str| l.trim_start().starts_with('"') && l.contains("=>");
    let indent = |l: &str| l.len() - l.trim_start().len();
    let Some(depth) = body.lines().find(arm).map(indent) else {
        return BTreeSet::new();
    };
    body.lines()
        .filter(arm)
        .filter(|l| indent(l) == depth)
        .map(str::trim)
        .filter_map(|l| l.split_once("=>").map(|(head, _)| head))
        .flat_map(|head| head.split('|').map(str::trim))
        .filter(|name| name.len() > 2 && name.starts_with('"') && name.ends_with('"'))
        .map(|name| name.trim_matches('"').to_string())
        .collect()
}

#[test]
fn viewer_page_is_consistent() {
    let root = crate::root();
    let html = std::fs::read_to_string(root.join("crates/botgma-core/src/viewer.html")).unwrap();
    let app = std::fs::read_to_string(root.join("crates/botgma-app/src/main.rs")).unwrap();
    // Its scripts (the theme in <head>, the page at the end) and the markup around them.
    let (mut markup, mut scripts) = (String::new(), vec![]);
    let mut rest = html.as_str();
    while let Some((before, after)) = rest.split_once("<script>") {
        let (script, next) = after.split_once("</script>").expect("viewer.html: a <script> without </script>");
        markup.push_str(before);
        scripts.push(script);
        rest = next;
    }
    markup.push_str(rest);
    assert!(!scripts.is_empty(), "viewer.html: no <script> block");
    let script = scripts.join("\n");

    // Each script parses (compiled, not run: it needs the app's window).
    let rt = rquickjs::Runtime::new().unwrap();
    let ctx = rquickjs::Context::full(&rt).unwrap();
    ctx.with(|ctx| {
        for script in &scripts {
            let compiled: rquickjs::Result<rquickjs::Function> = ctx.eval(format!("(function () {{\n{script}\n}})"));
            if let Err(e) = compiled {
                let detail = ctx.catch().into_exception().map(|x| x.to_string()).unwrap_or_default();
                panic!("viewer.html: a script does not parse: {e} {detail}");
            }
        }
    });

    let known = ids(&markup);
    let missing: Vec<_> = quoted_after(&script, "$(\"").into_iter().filter(|id| !known.contains(id)).collect();
    assert!(missing.is_empty(), "viewer.html: $(\"…\") without an element of that id: {missing:?}");
    let registered = commands(&app);
    assert!(!registered.is_empty(), "botgma-app main.rs: no command in `fn invoke`");
    let unknown: Vec<_> = quoted_after(&script, "invoke(\"").into_iter().filter(|c| !registered.contains(c)).collect();
    assert!(unknown.is_empty(), "viewer.html: invoke(\"…\") of commands the app does not register: {unknown:?}");
}

#[test]
fn the_check_catches_mistakes() {
    assert_eq!(ids("<p id=\"a\"><b id=\"b\">"), ["a", "b"].map(String::from).into());
    let app = "fn invoke(&mut self) {\n        match cmd {\n            \"one\" => {}\n            \"two\" | \"three\" => match f {\n                \"png\" => 1,\n            },\n            _ => {}\n        }\n    }\n\n    fn later() {\n        \"four\" => {}\n    }";
    assert_eq!(commands(app), ["one", "three", "two"].map(String::from).into());
    assert_eq!(quoted_after("x $(\"a\") $(\"b\")", "$(\""), ["a", "b"].map(String::from).into());
}
