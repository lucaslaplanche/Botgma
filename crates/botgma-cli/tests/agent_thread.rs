//! The MCP server inside T3 Code: the notes its agent adds or answers keep the agent's thread
//! (`T3CODE_THREAD_ID`, which T3 Code gives the MCP servers it starts), where the user's replies
//! go. Runs the real `botgma mcp`, since the thread comes from its environment.

use botgma_core::annotations;
use botgma_core::store::Store;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

/// Runs `botgma mcp --tools` on the data folder `data` with `thread` in its environment, calls
/// each tool of `calls` in turn and gives their texts.
fn mcp(data: &Path, thread: Option<&str>, calls: &[(&str, Value)]) -> Vec<String> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_botgma"));
    command.args(["mcp", "--tools"]).env("BOTGMA_DATA", data).env_remove("BOTGMA_WORKSPACE").env_remove("T3CODE_THREAD_ID");
    if let Some(thread) = thread {
        command.env("T3CODE_THREAD_ID", thread);
    }
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut ask = |id: usize, method: &str, params: Value| -> Value {
        writeln!(stdin, "{}", json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})).unwrap();
        serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap()
    };
    ask(0, "initialize", json!({"clientInfo": {"name": "claude-code"}}));
    let texts = calls
        .iter()
        .enumerate()
        .map(|(i, (name, args))| ask(i + 1, "tools/call", json!({"name": name, "arguments": args}))["result"]["content"][0]["text"].as_str().unwrap_or_default().to_string())
        .collect();
    drop(stdin);
    child.wait().unwrap();
    texts
}

#[test]
fn the_agents_notes_keep_its_t3_code_thread() {
    let dir = std::env::temp_dir().join(format!("botgma-agent-thread-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let texts = mcp(&dir, Some("mcp:t-1"), &[
        ("projects", json!({"action": "create", "name": "Demo"})),
        ("annotations", json!({"project": "demo", "action": "add", "text": "Proposal: bolder titles"})),
    ]);
    assert!(texts[1].starts_with("added annotation a1"), "{texts:?}");
    let store = Store::open_at(dir.clone(), dir.join("workspace"));
    let thread = |id: usize| annotations::list(&store, "demo")[id].thread.clone();
    assert_eq!(thread(0).as_deref(), Some("mcp:t-1"));
    // Outside T3 Code, a note keeps no thread; an agent of another thread answering it takes it.
    let texts = mcp(&dir, None, &[("annotations", json!({"project": "demo", "action": "add", "text": "Darker?"}))]);
    assert!(texts[0].starts_with("added annotation a2"), "{texts:?}");
    assert_eq!(thread(1), None);
    let texts = mcp(&dir, Some("t-2"), &[("annotations", json!({"project": "demo", "action": "reply", "ids": "a2", "text": "Or lighter?"}))]);
    assert!(texts[0].starts_with("replied to a2"), "{texts:?}");
    assert_eq!(thread(1).as_deref(), Some("t-2"));
    let _ = std::fs::remove_dir_all(dir);
}
