//! Agent apps the user's notes can be sent to: the ones installed on this computer, found by
//! their command. T3 Code starts a thread in the project with its `t3` command, or sends them to
//! one of the project's threads already started, and opens it in the T3 Code app; Claude Code
//! and Codex start a session in a new terminal window, in the
//! project folder, with the notes as their first prompt. The agent reads the notes and fixes
//! them with Botgma's MCP server, as for notes it finds on its own. The user's replies to a note
//! go to its T3 Code thread, as the thread's next message.

use botgma_core::annotations::Annotation;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{OnceLock, mpsc};
use std::time::{Duration, Instant};

/// How an agent app takes the notes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Launch {
    /// A T3 Code thread (`t3 thread start`), opened in the T3 Code app.
    T3,
    /// An interactive session in a terminal: `<command> <prompt>` in the project folder.
    Terminal,
}

/// An agent app Botgma can send notes to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AgentApp {
    pub id: &'static str,
    pub name: &'static str,
    /// The command that finds it on this computer and starts it.
    command: &'static str,
    launch: Launch,
}

/// Every app Botgma knows, in the order the page lists them. The terminal ones take the prompt
/// as their first argument (`claude --help`; `codex [OPTIONS] [PROMPT]`, codex-rs/cli).
const APPS: [AgentApp; 3] = [
    AgentApp { id: "t3code", name: "T3 Code", command: "t3", launch: Launch::T3 },
    AgentApp { id: "claude", name: "Claude Code", command: "claude", launch: Launch::Terminal },
    AgentApp { id: "codex", name: "Codex", command: "codex", launch: Launch::Terminal },
];

/// The agent apps installed here.
pub fn installed() -> Vec<AgentApp> {
    let dirs = search_dirs();
    APPS.iter().filter(|app| locate(app.command, dirs).is_some()).copied().collect()
}

/// The installed app `id`, or an error saying which apps are missing.
pub fn find(id: &str) -> Result<(AgentApp, PathBuf), String> {
    let app = APPS.iter().find(|a| a.id == id).ok_or_else(|| format!("'{id}' is not an agent app Botgma knows"))?;
    let bin = locate(app.command, search_dirs()).ok_or_else(|| format!("{} is not installed on this computer (no `{}` command)", app.name, app.command))?;
    Ok((*app, bin))
}

/// A thread of an agent app the notes can go to.
#[derive(Clone, Debug, PartialEq)]
pub struct Thread {
    pub id: String,
    pub title: String,
}

/// How many threads the page offers: the newest.
const THREADS: usize = 10;

/// The threads of `app` in the project of `folder` the notes can go to, newest first: T3 Code's
/// threads not settled; none for the terminal apps (their sessions take no message from outside)
/// nor for a folder T3 Code does not know yet.
pub fn threads(app: AgentApp, bin: &Path, folder: &Path) -> Result<Vec<Thread>, String> {
    if app.launch != Launch::T3 {
        return Ok(vec![]);
    }
    let out = match run(bin, &["thread", "list", "--project", &folder.to_string_lossy(), "--json"], None) {
        Err(e) if e.contains("No T3 Code project matches") => return Ok(vec![]),
        r => r?,
    };
    let list: Vec<serde_json::Value> = serde_json::from_str(&out).map_err(|e| format!("T3 Code listed no threads: {e}"))?;
    let field = |t: &serde_json::Value, key: &str| t.get(key).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(str::to_string);
    Ok(list
        .iter()
        .filter(|t| t.get("settled").and_then(|v| v.as_bool()) != Some(true))
        .filter_map(|t| Some(Thread { id: field(t, "threadId")?, title: field(t, "title").unwrap_or_else(|| "Untitled thread".into()) }))
        .take(THREADS)
        .collect())
}

/// The thread of an agent app that got the notes.
#[derive(Clone, Debug, PartialEq)]
pub struct Delivered {
    /// The thread's id, where the user's replies go.
    pub thread: String,
    /// Its link, to open it.
    pub link: String,
}

/// Sends `notes` of the maquette `project` (in `folder`) to `app`: to its thread `thread`, or to
/// a new thread or session, that fixes them. Returns the thread, when the app has threads.
pub fn send(app: AgentApp, bin: &Path, folder: &Path, project: &str, notes: &[Annotation], thread: Option<&str>) -> Result<Option<Delivered>, String> {
    if notes.is_empty() {
        return Err("no annotation to send".into());
    }
    let text = prompt(app.name, folder, project, notes);
    match app.launch {
        Launch::T3 => {
            let thread = match thread {
                Some(thread) => {
                    t3_send(bin, thread, &text)?;
                    thread.to_string()
                }
                None => t3_start(bin, folder, &text, &title(notes))?,
            };
            let link = thread_link(bin, &thread)?;
            // The thread is running either way: a failure to show it leaves its link in the note.
            let _ = open_link(&link);
            Ok(Some(Delivered { thread, link }))
        }
        Launch::Terminal if thread.is_some() => Err(format!("{} takes notes in a new session only", app.name)),
        Launch::Terminal => {
            open_terminal(&terminal_script(bin, folder, &text)?)?;
            Ok(None)
        }
    }
}

/// The first message of the thread: which notes to fix, and how (the Botgma MCP server).
fn prompt(app: &str, folder: &Path, project: &str, notes: &[Annotation]) -> String {
    let mut out = format!(
        "Fix my Botgma annotations on the maquette of this project ({}), with the Botgma MCP server: \
         read the skill `botgma-annotations` (`skills` action=read), then the notes with the \
         `annotations` tool (project `{project}`). Start each note before you fix it and resolve it \
         once it is done; ask me with a reply when something is unclear. A note about a version of the \
         maquette is fixed in that version: switch to it first (`versions`). The list shows these notes \
         as sent to {app}: that is this thread.\n\nThe notes:\n",
        folder.display()
    );
    for n in notes {
        let place = if n.general {
            "the whole maquette".to_string()
        } else {
            match &n.node_name {
                Some(layer) => format!("on {layer}"),
                None => "a spot on the canvas".to_string(),
            }
        };
        // Fixed on its own version: the agent switches to it first (`versions`).
        let version = n.version.map(|v| format!(", {}", botgma_core::versions::label(v))).unwrap_or_default();
        out.push_str(&format!("- {} ({place}{version}): {}\n", n.id, n.text));
    }
    out
}

/// Sends the user's reply `reply` to `note` of the maquette `project` to the note's T3 Code
/// thread `thread` (`t3` is `bin`): a busy thread gets it as its next turn.
pub fn send_reply(bin: &Path, thread: &str, project: &str, note: &Annotation, reply: &str) -> Result<(), String> {
    t3_send(bin, thread, &reply_message(project, note, reply))
}

/// The message a reply makes in the note's thread: the reply, which note it answers, and how to
/// act on it (the Botgma MCP server).
fn reply_message(project: &str, note: &Annotation, reply: &str) -> String {
    let about = note.text.lines().next().unwrap_or_default();
    format!(
        "My reply to Botgma annotation {} (maquette `{project}`: \"{about}\"):\n\n{reply}\n\n\
         Act on it with the Botgma MCP server: the `annotations` tool lists the note with all its \
         replies. Ask me with a reply when something is unclear, and resolve the note once it is done.",
        note.id
    )
}

/// The thread's title: the first note's first line, shortened.
fn title(notes: &[Annotation]) -> String {
    let first = notes.first().map(|n| n.text.lines().next().unwrap_or_default()).unwrap_or_default();
    let mut t: String = first.chars().take(60).collect();
    if first.chars().count() > 60 {
        t.push('…');
    }
    let more = notes.len().saturating_sub(1);
    if more == 0 { format!("Botgma: {t}") } else { format!("Botgma: {t} (+{more})") }
}

/// Starts a T3 Code thread in the project of `folder` (added to T3 Code when it is not one of its
/// projects yet) and gives its id.
fn t3_start(t3: &Path, folder: &Path, prompt: &str, title: &str) -> Result<String, String> {
    let folder_arg = folder.to_string_lossy();
    let start = || run(t3, &["thread", "start", &folder_arg, "-", "--title", title, "--json"], Some(prompt));
    let out = match start() {
        Err(e) if e.contains("No T3 Code project matches") => {
            run(t3, &["project", "add", &folder_arg], None)?;
            start()?
        }
        r => r?,
    };
    json_field(&out, &["threadId"]).ok_or_else(|| format!("T3 Code started no thread: {}", out.trim()))
}

/// Sends `message` to the T3 Code thread `thread`: a busy one gets it as its next turn.
fn t3_send(t3: &Path, thread: &str, message: &str) -> Result<(), String> {
    run(t3, &["thread", "send", thread_id(thread)?, "-"], Some(message)).map(|_| ())
}

/// The link of T3 Code thread `thread` (`https://app.t3.codes/threads/<environment>/<thread>`),
/// to open it (`t3` is its command).
pub fn thread_link(t3: &Path, thread: &str) -> Result<String, String> {
    let shown = run(t3, &["thread", "show", thread_id(thread)?, "--json"], None)?;
    json_field(&shown, &["thread", "link"]).ok_or_else(|| format!("T3 Code gave no link for thread {thread}"))
}

/// A thread id as `t3` takes it (`3f2a0460-07ca…`, `mcp:ec5d…`): it comes from the notes'
/// file, which agents and commits change, so nothing in it may read as an option or a path.
fn thread_id(thread: &str) -> Result<&str, String> {
    let safe = !thread.starts_with('-') && thread.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'));
    if thread.is_empty() || !safe {
        return Err(format!("'{thread}' is not a T3 Code thread id"));
    }
    Ok(thread)
}

/// A string field of a JSON document, by its path.
fn json_field(json: &str, path: &[&str]) -> Option<String> {
    let mut v: &serde_json::Value = &serde_json::from_str(json).ok()?;
    for key in path {
        v = v.get(key)?;
    }
    v.as_str().filter(|s| !s.is_empty()).map(str::to_string)
}

/// How long a `t3` command may take: starting a thread waits for the T3 Code server.
const T3_TIMEOUT: Duration = Duration::from_secs(60);

/// Runs a command (with `input` on its stdin) and gives its output, or its error message.
fn run(bin: &Path, args: &[&str], input: Option<&str>) -> Result<String, String> {
    let name = bin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut command = Command::new(bin);
    command.args(args);
    let out = output_within(command, input, T3_TIMEOUT).map_err(|e| format!("{name} {}: {e}", args.first().copied().unwrap_or_default()))?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        return Ok(stdout);
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let why = [stderr.trim(), stdout.trim()].into_iter().find(|s| !s.is_empty()).unwrap_or("no message");
    Err(format!("{name} {} failed: {why}", args.first().copied().unwrap_or_default()))
}

/// Runs `command` with `input` on its stdin and gives its output, or an error when it cannot
/// start or is still running after `timeout` (it is then stopped). Its stdin is written and its
/// output read on their own threads: a command that writes a lot before reading stays unblocked.
fn output_within(mut command: Command, input: Option<&str>, timeout: Duration) -> Result<std::process::Output, String> {
    let mut child = command
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not start: {e}"))?;
    if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
        let text = text.to_string();
        // A command that exits without reading closes the pipe: nothing to report then.
        std::thread::spawn(move || stdin.write_all(text.as_bytes()));
    }
    let (stdout, stderr) = (drain(child.stdout.take()), drain(child.stderr.take()));
    let Some(status) = wait_within(&mut child, timeout)? else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("no answer after {} s", timeout.as_secs()));
    };
    // A process it left running in the background (`t3` starting its server) may keep the pipes
    // open: what was written by the exit is read within a moment, the rest is not waited for.
    let until = Instant::now() + Duration::from_millis(500);
    Ok(std::process::Output { status, stdout: stdout.take(until), stderr: stderr.take(until) })
}

/// A pipe read on a thread of its own, its chunks sent as they come.
struct Drain(mpsc::Receiver<Vec<u8>>);

impl Drain {
    /// What was read once the pipe ends, or at `until` if it is still open.
    fn take(self, until: Instant) -> Vec<u8> {
        let mut out = vec![];
        while let Ok(chunk) = self.0.recv_timeout(until.saturating_duration_since(Instant::now())) {
            out.extend(chunk);
        }
        out
    }
}

fn drain<R: std::io::Read + Send + 'static>(mut pipe: Option<R>) -> Drain {
    let (send, chunks) = mpsc::channel();
    std::thread::spawn(move || {
        let mut chunk = [0; 8192];
        while let Some(n) = pipe.as_mut().and_then(|p| p.read(&mut chunk).ok()).filter(|n| *n > 0) {
            if send.send(chunk[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    Drain(chunks)
}

/// The exit status of `child`, or None when it is still running after `timeout`.
pub fn wait_within(child: &mut std::process::Child, timeout: Duration) -> Result<Option<std::process::ExitStatus>, String> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return Ok(Some(status));
        }
        if Instant::now() > deadline {
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Opens a T3 Code thread's link: in the T3 Code app (its `t3code://` form), else, when that app
/// is not here, in the browser. Any other link is refused: it comes from `annotations.json`,
/// which a cloned repository can bring.
pub fn open_link(link: &str) -> Result<(), String> {
    let app_link = t3_app_link(link).ok_or_else(|| format!("not a T3 Code thread link: {link}"))?;
    crate::system_open(app_link.as_ref()).or_else(|_| crate::system_open(link.as_ref()))
}

/// The T3 Code app's link for a thread of T3 Code's web app (`t3code://threads/<env>/<thread>`).
/// Ids stay percent-encoded as T3 Code gives them (a thread started over MCP is `mcp%3A…`).
fn t3_app_link(link: &str) -> Option<String> {
    let rest = link.strip_prefix("https://app.t3.codes/threads/")?;
    let mut parts = rest.split('/');
    let (env, thread) = (parts.next()?, parts.next()?);
    let safe = |s: &str| {
        !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '%' | ':'))
    };
    (safe(env) && safe(thread) && parts.all(str::is_empty)).then(|| format!("t3code://threads/{env}/{thread}"))
}

/// Writes the script a terminal runs: it deletes itself, goes to the project folder and starts
/// the agent with the prompt. Gives its path.
fn terminal_script(bin: &Path, folder: &Path, prompt: &str) -> Result<PathBuf, String> {
    let body = format!(
        "#!/bin/sh\nrm -f -- \"$0\"\ncd -- {} || exit 1\nexec {} {}\n",
        shell_quote(&folder.to_string_lossy()),
        shell_quote(&bin.to_string_lossy()),
        shell_quote(prompt)
    );
    // A file of its own, made here and only the user's: never one that is already there (on
    // Linux the temporary folder is shared, and a name made in advance could be a link).
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o700);
    // `.command`: the file type macOS opens in the user's terminal.
    let path = std::env::temp_dir().join(format!("botgma-agent-{}-{}.command", std::process::id(), crate::unique()));
    let mut file = options.open(&path).map_err(|e| format!("could not write {}: {e}", path.display()))?;
    file.write_all(body.as_bytes()).map_err(|e| format!("could not write {}: {e}", path.display()))?;
    Ok(path)
}

/// A word for `sh`, whatever it holds (quotes, newlines, `$`).
fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Runs `script` in a new terminal window: the user's app for `.command` files on macOS
/// (Terminal unless they chose another), the first terminal found on Linux.
fn open_terminal(script: &Path) -> Result<(), String> {
    if cfg!(target_os = "macos") {
        return crate::system_open(script.as_os_str()).inspect_err(|_| {
            let _ = std::fs::remove_file(script);
        });
    }
    let terminals: [(&str, &str); 4] = [("x-terminal-emulator", "-e"), ("gnome-terminal", "--"), ("konsole", "-e"), ("xterm", "-e")];
    let dirs = search_dirs();
    for (terminal, flag) in terminals {
        if let Some(bin) = locate(terminal, dirs) {
            Command::new(bin).arg(flag).arg(script).spawn().map_err(|e| format!("could not open {terminal}: {e}"))?;
            return Ok(());
        }
    }
    let _ = std::fs::remove_file(script);
    Err("no terminal found (x-terminal-emulator, gnome-terminal, konsole or xterm)".into())
}

/// The folders where commands are looked for: the app's PATH, the one of the user's login shell
/// (an app opened from the Finder or the Dock gets a short PATH, without ~/.local/bin or
/// Homebrew), then the usual install folders. Found once per run.
fn search_dirs() -> &'static [PathBuf] {
    static DIRS: OnceLock<Vec<PathBuf>> = OnceLock::new();
    DIRS.get_or_init(|| {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let mut dirs: Vec<PathBuf> = vec![];
        for path in [std::env::var("PATH").ok(), login_shell_path()].into_iter().flatten() {
            dirs.extend(std::env::split_paths(&path));
        }
        if let Some(home) = &home {
            // ~/.t3/bin: the `t3` the T3 Code app installs.
            dirs.extend([".local/bin", ".t3/bin"].map(|d| home.join(d)));
        }
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
        let mut seen = std::collections::HashSet::new();
        dirs.retain(|d| d.is_absolute() && seen.insert(d.clone()));
        dirs
    })
}

/// The PATH of the user's login shell, or None when it does not answer within 3 seconds.
fn login_shell_path() -> Option<String> {
    if cfg!(windows) {
        return None;
    }
    let shell = std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/sh".into());
    const MARK: &str = "__BOTGMA_PATH__";
    let mut command = Command::new(shell);
    command.args(["-ilc", &format!("printf '\\n{MARK}%s\\n' \"$PATH\"")]);
    let out = output_within(command, None, Duration::from_secs(3)).ok()?;
    String::from_utf8_lossy(&out.stdout).lines().find_map(|l| l.strip_prefix(MARK)).map(str::to_string)
}

/// The executable `command` in `dirs`, if any.
fn locate(command: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter().map(|d| d.join(command)).find(|p| is_executable(p))
}

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn note(id: &str, text: &str, layer: Option<&str>, general: bool) -> Annotation {
        serde_json::from_value(serde_json::json!({
            "id": id, "page": if general { "" } else { "p1" }, "node": layer.map(|_| "n1"), "node_name": layer,
            "text": text, "x": 0.0, "y": 0.0, "general": general, "created": 1
        }))
        .unwrap()
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("botgma-agent-apps-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn executable(path: &Path, body: &str) {
        std::fs::write(path, body).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn the_prompt_names_each_note_and_the_way_to_fix_it() {
        let on = |mut n: Annotation, version| {
            n.version = Some(version);
            n
        };
        let notes = [note("a1", "Three theme directions", None, true), on(note("a3", "Bigger", Some("Header"), false), 2), on(note("a4", "Air here", None, false), 0)];
        let p = prompt("T3 Code", Path::new("/work/app"), "app", &notes);
        assert!(p.contains("(/work/app)") && p.contains("project `app`") && p.contains("`botgma-annotations`") && p.contains("sent to T3 Code: that is this thread"), "{p}");
        assert!(p.contains("switch to it first (`versions`)"), "{p}");
        assert!(p.ends_with("- a1 (the whole maquette): Three theme directions\n- a3 (on Header, alternative 2): Bigger\n- a4 (a spot on the canvas, the default version): Air here\n"), "{p}");
        assert_eq!(title(&notes[..1]), "Botgma: Three theme directions");
        assert_eq!(title(&notes), "Botgma: Three theme directions (+2)");
        let long = note("a5", &format!("{}\nsecond line", "é".repeat(70)), None, true);
        assert_eq!(title(&[long]), format!("Botgma: {}…", "é".repeat(60)));
    }

    #[test]
    fn t3_links_open_in_the_app() {
        let web = "https://app.t3.codes/threads/4965d9f3-566a/3f2a0460-07ca";
        assert_eq!(t3_app_link(web).as_deref(), Some("t3code://threads/4965d9f3-566a/3f2a0460-07ca"));
        assert_eq!(t3_app_link(&format!("{web}/")).as_deref(), Some("t3code://threads/4965d9f3-566a/3f2a0460-07ca"));
        let mcp = "https://app.t3.codes/threads/4965d9f3-566a/mcp%3Aec5d457c-62b9-4cc2-a5f8-2f52021262bc";
        assert_eq!(t3_app_link(mcp).as_deref(), Some("t3code://threads/4965d9f3-566a/mcp%3Aec5d457c-62b9-4cc2-a5f8-2f52021262bc"));
        for other in ["https://app.t3.codes/threads/a b/c", "https://app.t3.codes/threads/a/b#c", "https://app.t3.codes/threads/a", "https://app.t3.codes/threads/a/b/c", "https://example.com/threads/a/b", "https://app.t3.codes/threads/a/b?x=1"] {
            assert_eq!(t3_app_link(other), None, "{other}");
        }
        // Only T3 Code thread links open: nothing else reaches the system's opener.
        for other in ["file:///etc/passwd", "javascript:alert(1)", "https://example.com/x", "t3code://threads/a/b", "https://app.t3.codes/threads/a/b?x=1"] {
            assert!(open_link(other).is_err(), "{other}");
        }
    }

    #[test]
    fn the_terminal_script_starts_the_agent_with_the_prompt_as_is() {
        let dir = temp("script");
        let folder = dir.join("My project's folder");
        std::fs::create_dir_all(&folder).unwrap();
        // A stand-in agent: writes where it runs and its first argument.
        let agent = dir.join("agent");
        executable(&agent, "#!/bin/sh\npwd > \"$(dirname \"$0\")/ran\"\nprintf '%s' \"$1\" >> \"$(dirname \"$0\")/ran\"\n");
        let prompt = "Fix 'a1': it's \"$HOME\" `pwd`\nsecond line";
        let script = terminal_script(&agent, &folder, prompt).unwrap();
        assert_eq!(script.extension().unwrap(), "command");
        assert!(Command::new("/bin/sh").arg(&script).status().unwrap().success());
        let ran = std::fs::read_to_string(dir.join("ran")).unwrap();
        let (cwd, arg) = ran.split_once('\n').unwrap();
        assert_eq!(std::fs::canonicalize(cwd).unwrap(), std::fs::canonicalize(&folder).unwrap());
        assert_eq!(arg, prompt);
        assert!(!script.exists(), "the script deletes itself");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_t3_thread_starts_in_the_project_added_when_missing() {
        let dir = temp("t3");
        let log = dir.join("calls");
        // A stand-in `t3`: the folder is no project until `project add`; it logs each call and
        // the message it reads.
        let t3 = dir.join("t3");
        executable(
            &t3,
            &format!(
                r#"#!/bin/sh
log='{log}'
echo "$*" >> "$log"
case "$1 $2" in
  "project add") touch "$log.added" ;;
  "thread start")
    [ -f "$log.added" ] || {{ echo "No T3 Code project matches '$3'. Pass a project id." >&2; exit 1; }}
    cat >> "$log"; echo '{{"threadId":"t-1","resumed":false}}' ;;
  "thread show") echo '{{"thread":{{"threadId":"t-1","link":"https://app.t3.codes/threads/env-1/t-1"}}}}' ;;
esac
"#,
                log = log.display()
            ),
        );
        // `send` would open the thread in the T3 Code app: its steps are checked one by one.
        assert_eq!(t3_start(&t3, Path::new("/work/app"), "Fix a1", "Botgma: a1").unwrap(), "t-1");
        assert_eq!(thread_link(&t3, "t-1").unwrap(), "https://app.t3.codes/threads/env-1/t-1");
        let calls = std::fs::read_to_string(&log).unwrap();
        let start = "thread start /work/app - --title Botgma: a1 --json";
        assert_eq!(calls, format!("{start}\nproject add /work/app\n{start}\nFix a1thread show t-1 --json\n"));
        // T3 Code not running: its message comes back.
        executable(&t3, "#!/bin/sh\necho 'Could not reach the T3 Code server.' >&2\nexit 1\n");
        let err = t3_start(&t3, Path::new("/work/app"), "x", "y").unwrap_err();
        assert_eq!(err, "t3 thread failed: Could not reach the T3 Code server.");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn notes_go_to_a_t3_thread_already_started() {
        let dir = temp("t3-threads");
        let log = dir.join("calls");
        // A stand-in `t3`: the project's threads, newest first (one settled), and a thread that
        // takes a message.
        let t3 = dir.join("t3");
        executable(
            &t3,
            &format!(
                r#"#!/bin/sh
log='{log}'
echo "$*" >> "$log"
case "$1 $2" in
  "thread list") echo '[{{"threadId":"t-2","title":"Library bento","settled":false}},{{"threadId":"t-1","title":"Old work","settled":true}},{{"threadId":"t-0","title":"","settled":false}}]' ;;
  "thread send") cat >> "$log"; echo ;;
  "thread show") echo '{{"thread":{{"threadId":"t-2","link":"https://app.t3.codes/threads/env-1/t-2"}}}}' ;;
esac
"#,
                log = log.display()
            ),
        );
        let t3_app = APPS[0];
        let listed = threads(t3_app, &t3, Path::new("/work/app")).unwrap();
        let expected = [Thread { id: "t-2".into(), title: "Library bento".into() }, Thread { id: "t-0".into(), title: "Untitled thread".into() }];
        assert_eq!(listed, expected);
        t3_send(&t3, "t-2", "Fix a1").unwrap();
        assert_eq!(thread_link(&t3, "t-2").unwrap(), "https://app.t3.codes/threads/env-1/t-2");
        let calls = std::fs::read_to_string(&log).unwrap();
        assert_eq!(calls, "thread list --project /work/app --json\nthread send t-2 -\nFix a1thread show t-2 --json\n");
        // A folder T3 Code does not know has no threads yet; the terminal apps have none.
        executable(&t3, "#!/bin/sh\necho \"No T3 Code project matches '/work/app'. Pass a project id.\" >&2\nexit 1\n");
        assert_eq!(threads(t3_app, &t3, Path::new("/work/app")).unwrap(), []);
        assert_eq!(threads(APPS[1], &t3, Path::new("/work/app")).unwrap(), []);
        let notes = [note("a1", "Bigger", None, true)];
        assert_eq!(send(APPS[1], &t3, Path::new("/work/app"), "app", &notes, Some("t-2")).unwrap_err(), "Claude Code takes notes in a new session only");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_reply_goes_to_the_notes_t3_thread() {
        let dir = temp("t3-reply");
        let log = dir.join("calls");
        let t3 = dir.join("t3");
        executable(&t3, &format!("#!/bin/sh\necho \"$*\" >> '{log}'\ncat >> '{log}'\n", log = log.display()));
        let note = note("a3", "Proposal: bolder titles\nand a darker header", Some("Title"), false);
        send_reply(&t3, "mcp:t-9", "kwitzy", &note, "Yes, and bigger").unwrap();
        let calls = std::fs::read_to_string(&log).unwrap();
        assert_eq!(
            calls,
            "thread send mcp:t-9 -\nMy reply to Botgma annotation a3 (maquette `kwitzy`: \"Proposal: bolder titles\"):\n\nYes, and bigger\n\n\
             Act on it with the Botgma MCP server: the `annotations` tool lists the note with all its replies. \
             Ask me with a reply when something is unclear, and resolve the note once it is done."
        );
        // An id that would read as an option never reaches `t3`.
        for bad in ["--project=/other", "", "a b", "../x"] {
            assert_eq!(send_reply(&t3, bad, "kwitzy", &note, "Yes").unwrap_err(), format!("'{bad}' is not a T3 Code thread id"));
            assert!(thread_link(&t3, bad).is_err());
        }
        assert_eq!(std::fs::read_to_string(&log).unwrap(), calls, "t3 was not called again");
        // T3 Code not running: its message comes back, for the page to say.
        executable(&t3, "#!/bin/sh\necho 'Could not reach the T3 Code server.' >&2\nexit 1\n");
        assert_eq!(send_reply(&t3, "t-9", "kwitzy", &note, "Yes").unwrap_err(), "t3 thread failed: Could not reach the T3 Code server.");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_command_that_hangs_is_stopped_and_big_outputs_do_not_block() {
        let mut slow = Command::new("/bin/sh");
        slow.args(["-c", "sleep 5"]);
        let started = Instant::now();
        assert_eq!(output_within(slow, None, Duration::from_millis(200)).unwrap_err(), "no answer after 0 s");
        assert!(started.elapsed() < Duration::from_secs(2));
        // Writes 200 kB before reading its 200 kB of input: neither pipe may fill up and block.
        let mut chatty = Command::new("/bin/sh");
        chatty.args(["-c", "head -c 200000 /dev/zero; wc -c"]);
        let out = output_within(chatty, Some(&"x".repeat(200_000)), Duration::from_secs(10)).unwrap();
        assert!(out.stdout[..200_000].iter().all(|b| *b == 0));
        assert_eq!(String::from_utf8_lossy(&out.stdout[200_000..]).trim(), "200000");
        assert!(output_within(Command::new("/nonexistent/agent"), None, Duration::from_secs(1)).unwrap_err().starts_with("could not start"));
        // A process left in the background holds the pipes: the output comes all the same.
        let mut starter = Command::new("/bin/sh");
        starter.args(["-c", "echo started; sleep 5 &"]);
        let started = Instant::now();
        let out = output_within(starter, None, Duration::from_secs(10)).unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "started");
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn apps_are_found_by_their_command() {
        let dir = temp("locate");
        executable(&dir.join("codex"), "#!/bin/sh\n");
        std::fs::write(dir.join("claude"), "not executable").unwrap();
        let dirs = [dir.join("missing"), dir.clone()];
        assert_eq!(locate("codex", &dirs), Some(dir.join("codex")));
        assert_eq!(locate("claude", &dirs), None);
        assert!(find("cursor-agent-x").unwrap_err().contains("not an agent app"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
