//! `botgma-core` behind a C ABI, for the desktop shell written in Blood (`blood-app/`): the
//! viewer's routes, the page's commands on maquettes and the live events. What touches the
//! system (window, menus, dialogs, clipboard, dropped files) is the shell's.
//!
//! Every answer is an [`Answer`], read with `botgma_answer_*` and dropped with
//! `botgma_answer_free`. A panic becomes an answer with status 500: it never crosses the ABI.

mod commands;

use botgma_core::store::Store;
use botgma_core::{text, viewer};
use serde_json::{Value, json};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Mutex, OnceLock};

struct App {
    store: Store,
    changes: Mutex<viewer::Changes>,
}

static APP: OnceLock<App> = OnceLock::new();

/// What the engine answers: a status (200, or an HTTP error), response headers, and named bodies
/// (a route's content type, a file's name, a clipboard entry's MIME type).
#[derive(Debug)]
pub struct Answer {
    status: u16,
    /// One `Name: value` per line.
    headers: String,
    parts: Vec<(String, Vec<u8>)>,
}

impl Answer {
    fn files(parts: Vec<(String, Vec<u8>)>) -> Answer {
        Answer { status: 200, headers: String::new(), parts }
    }

    fn json(value: &Value) -> Answer {
        Answer::files(vec![("application/json".into(), value.to_string().into_bytes())])
    }

    fn error(message: &str) -> Answer {
        Answer { status: 500, ..Answer::files(vec![("text/plain".into(), message.as_bytes().to_vec())]) }
    }
}

/// An error or a panic of `work` becomes an error answer (`what` names it).
fn guarded(what: &str, work: impl FnOnce() -> Result<Answer, String>) -> Box<Answer> {
    let result = catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err(format!("{what} failed (internal error)")));
    Box::new(result.unwrap_or_else(|e| Answer::error(&e)))
}

/// Runs `work` on the store `botgma_open` opened.
fn answer(what: &str, work: impl FnOnce(&App) -> Result<Answer, String>) -> Box<Answer> {
    guarded(what, || work(APP.get().ok_or("the store is not open")?))
}

fn request(store: &Store, method: &str, url: &str) -> Answer {
    let target = url.strip_prefix("app://main").unwrap_or("/");
    let target = target.split('#').next().unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let path = if path.is_empty() { "/" } else { path };
    let r = viewer::handle(store, &viewer::Request { method, path, query });
    Answer {
        status: r.status,
        headers: r.headers.iter().map(|(name, value)| format!("{name}: {value}\n")).collect(),
        parts: vec![(r.content_type.to_string(), r.body)],
    }
}

/// The text the shell passed. Not UTF-8: an empty one, refused by every route and command.
///
/// # Safety
/// `p` points to `len` readable bytes (any `p` when `len` is 0).
unsafe fn text_of<'a>(p: *const u8, len: usize) -> &'a str {
    if len == 0 {
        return "";
    }
    std::str::from_utf8(unsafe { std::slice::from_raw_parts(p, len) }).unwrap_or_default()
}

/// Opens the store of this machine (`BOTGMA_DATA`, else `~/.botgma`) and loads the fonts. Once,
/// before any other call; false when it could not.
#[unsafe(no_mangle)]
pub extern "C" fn botgma_open() -> bool {
    catch_unwind(|| {
        let store = Store::open(botgma_core::data_dir());
        text::init(&store.font_dirs());
        let changes = Mutex::new(viewer::Changes::new(&store));
        APP.set(App { store, changes }).is_ok()
    })
    .unwrap_or(false)
}

/// A request of the page (`app://main/…`).
///
/// # Safety
/// Each pointer points to as many readable bytes as the length after it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn botgma_request(method: *const u8, method_len: usize, url: *const u8, url_len: usize) -> Box<Answer> {
    let (method, url) = unsafe { (text_of(method, method_len), text_of(url, url_len)) };
    answer("the request", |app| Ok(request(&app.store, method, url)))
}

/// A command on maquettes (`commands::run`), with its arguments as a JSON object.
///
/// # Safety
/// Each pointer points to as many readable bytes as the length after it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn botgma_call(cmd: *const u8, cmd_len: usize, args: *const u8, args_len: usize) -> Box<Answer> {
    let (cmd, args) = unsafe { (text_of(cmd, cmd_len), text_of(args, args_len)) };
    answer(cmd, |app| {
        let args: Value = serde_json::from_str(args).map_err(|e| format!("{cmd}: bad arguments: {e}"))?;
        commands::run(&app.store, cmd, &args)
    })
}

/// The live events since the last call, as a JSON array of the messages the page takes; null
/// when nothing changed.
#[unsafe(no_mangle)]
pub extern "C" fn botgma_events() -> Option<Box<Answer>> {
    let events = catch_unwind(|| {
        let app = APP.get()?;
        // A poll that panicked leaves the lock poisoned: the next one takes it back.
        Some(app.changes.lock().unwrap_or_else(|e| e.into_inner()).poll(&app.store))
    });
    let events: Vec<Value> = events.ok()??.into_iter().map(|e| json!({ "kind": "event", "name": e.name, "data": e.data })).collect();
    (!events.is_empty()).then(|| Box::new(Answer::json(&json!(events))))
}

/// Imports the .fig files left in the inbox.
#[unsafe(no_mangle)]
pub extern "C" fn botgma_import_inbox() {
    // A failed import is retried at the next call.
    let _ = catch_unwind(|| APP.get().map(|app| viewer::import_inbox(&app.store)));
}

/// Lowers the priority of the calling thread, for work the user does not wait for.
#[unsafe(no_mangle)]
pub extern "C" fn botgma_background_priority() {
    botgma_core::background_priority();
}

#[unsafe(no_mangle)]
pub extern "C" fn botgma_answer_status(a: &Answer) -> u16 {
    a.status
}

#[unsafe(no_mangle)]
pub extern "C" fn botgma_answer_headers(a: &Answer, len: &mut usize) -> *const u8 {
    *len = a.headers.len();
    a.headers.as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn botgma_answer_parts(a: &Answer) -> usize {
    a.parts.len()
}

/// The name of part `i`, null past the last one. Valid until the answer is freed.
#[unsafe(no_mangle)]
pub extern "C" fn botgma_answer_name(a: &Answer, i: usize, len: &mut usize) -> *const u8 {
    let name = a.parts.get(i).map(|(name, _)| name.as_bytes());
    *len = name.map_or(0, <[u8]>::len);
    name.map_or(std::ptr::null(), <[u8]>::as_ptr)
}

/// The bytes of part `i`, null past the last one. Valid until the answer is freed.
#[unsafe(no_mangle)]
pub extern "C" fn botgma_answer_body(a: &Answer, i: usize, len: &mut usize) -> *const u8 {
    let body = a.parts.get(i).map(|(_, body)| body.as_slice());
    *len = body.map_or(0, <[u8]>::len);
    body.map_or(std::ptr::null(), <[u8]>::as_ptr)
}

#[unsafe(no_mangle)]
pub extern "C" fn botgma_answer_free(a: Box<Answer>) {
    drop(a);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A store of its own for a test, deleted with it.
    pub(crate) struct TestStore {
        pub store: Store,
        dir: std::path::PathBuf,
    }

    impl TestStore {
        pub fn new(name: &str) -> TestStore {
            let dir = std::env::temp_dir().join(format!("botgma-ffi-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            TestStore { store: Store::open_at(dir.join("machine"), dir.join("workspace")), dir }
        }

        pub fn folder(&self) -> &std::path::Path {
            &self.dir
        }
    }

    impl Drop for TestStore {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// What the shell reads of an answer, through the ABI.
    fn read(a: Box<Answer>) -> (u16, String, Vec<(String, Vec<u8>)>) {
        let mut len = 0;
        let bytes = |p: *const u8, len: usize| unsafe { std::slice::from_raw_parts(p, len) }.to_vec();
        let text = |b| String::from_utf8(b).unwrap();
        let headers = text(bytes(botgma_answer_headers(&a, &mut len), len));
        let parts = (0..botgma_answer_parts(&a))
            .map(|i| {
                let name = text(bytes(botgma_answer_name(&a, i, &mut len), len));
                (name, bytes(botgma_answer_body(&a, i, &mut len), len))
            })
            .collect();
        let past = botgma_answer_parts(&a);
        assert!(botgma_answer_name(&a, past, &mut len).is_null() && len == 0);
        assert!(botgma_answer_body(&a, past, &mut len).is_null() && len == 0);
        let status = botgma_answer_status(&a);
        botgma_answer_free(a);
        (status, headers, parts)
    }

    #[test]
    fn a_request_reaches_the_viewer_routes() {
        let t = TestStore::new("routes");
        for url in ["app://main/", "app://main", "app://main/#kwitzy/p1"] {
            let (status, headers, parts) = read(Box::new(request(&t.store, "GET", url)));
            assert_eq!((status, parts[0].0.as_str()), (200, "text/html; charset=utf-8"), "{url}");
            assert!(headers.lines().any(|l| l.starts_with("content-security-policy: ")), "{headers}");
        }
        assert_eq!(request(&t.store, "GET", "app://main/no/such/route").status, 404);
    }

    #[test]
    fn errors_and_panics_are_answers() {
        // The store of the process is never opened in the tests.
        let (cmd, args) = ("agent_apps", "{}");
        let (status, _, parts) = read(unsafe { botgma_call(cmd.as_ptr(), cmd.len(), args.as_ptr(), args.len()) });
        assert_eq!((status, parts), (500, vec![("text/plain".to_string(), b"the store is not open".to_vec())]));
        assert!(botgma_events().is_none());
        botgma_import_inbox();
        assert_eq!(unsafe { text_of(std::ptr::null(), 0) }, "");
        assert_eq!(unsafe { text_of([0xff, 0xfe].as_ptr(), 2) }, "");
        let caught = guarded("the test", || panic!("boom"));
        assert_eq!((caught.status, caught.parts[0].1.as_slice()), (500, b"the test failed (internal error)".as_slice()));
    }
}
