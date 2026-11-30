//! The app's page, crates/botgma-core/src/viewer.html: its script parses, every element it
//! looks up with `$("id")` exists in the markup, and every Tauri command it invokes is
//! registered by the desktop app (`generate_handler!` in crates/botgma-app/src/main.rs).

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

fn commands(app: &str) -> BTreeSet<String> {
    app.split_once("generate_handler![")
        .and_then(|(_, rest)| rest.split_once(']'))
        .map(|(list, _)| list.split(',').map(str::trim).filter(|c| !c.is_empty()).map(str::to_string).collect())
        .unwrap_or_default()
}

#[test]
fn viewer_page_is_consistent() {
    let root = crate::root();
    let html = std::fs::read_to_string(root.join("crates/botgma-core/src/viewer.html")).unwrap();
    let app = std::fs::read_to_string(root.join("crates/botgma-app/src/main.rs")).unwrap();
    let start = html.find("<script>").expect("viewer.html: no <script> block");
    let end = html.rfind("</script>").expect("viewer.html: no </script>");
    let (markup, script) = (&html[..start], &html[start + "<script>".len()..end]);

    // The script parses (compiled, not run: it needs the app's window).
    let rt = rquickjs::Runtime::new().unwrap();
    let ctx = rquickjs::Context::full(&rt).unwrap();
    ctx.with(|ctx| {
        let compiled: rquickjs::Result<rquickjs::Function> = ctx.eval(format!("(function () {{\n{script}\n}})"));
        if let Err(e) = compiled {
            let detail = ctx.catch().into_exception().map(|x| x.to_string()).unwrap_or_default();
            panic!("viewer.html: the script does not parse: {e} {detail}");
        }
    });

    let known = ids(markup);
    let missing: Vec<_> = quoted_after(script, "$(\"").into_iter().filter(|id| !known.contains(id)).collect();
    assert!(missing.is_empty(), "viewer.html: $(\"…\") without an element of that id: {missing:?}");
    let registered = commands(&app);
    assert!(!registered.is_empty(), "botgma-app main.rs: no generate_handler!");
    let unknown: Vec<_> = quoted_after(script, "invoke(\"").into_iter().filter(|c| !registered.contains(c)).collect();
    assert!(unknown.is_empty(), "viewer.html: invoke(\"…\") of commands the app does not register: {unknown:?}");
}

#[test]
fn the_check_catches_mistakes() {
    assert_eq!(ids("<p id=\"a\"><b id=\"b\">"), ["a", "b"].map(String::from).into());
    assert_eq!(commands("generate_handler![one,\n  two\n])"), ["one", "two"].map(String::from).into());
    assert_eq!(quoted_after("x $(\"a\") $(\"b\")", "$(\""), ["a", "b"].map(String::from).into());
}
