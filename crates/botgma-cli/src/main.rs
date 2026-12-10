// The tool catalog is one `json!` literal (mcp/schema.rs), deeper than the default limit.
#![recursion_limit = "256"]

mod mcp;
mod skills;

use botgma_core::store::{self, Store};
use botgma_core::{data_dir, fig, figma, render, svg, text, tokens_export, viewer};

const HELP: &str = "Botgma — lightweight local Figma-like mockup tool for AI agents (MCP)

Usage:
  botgma mcp [--tools]       MCP server on stdio (the Botgma app shows the maquettes): two
                             tools, search and execute, that run the agent's JavaScript;
                             --tools: one tool per operation, for clients that write no code
  botgma render <project> [--page <page>] [--id <node>] [--scale <n>] [-o <file.png|file.webp|file.svg|file.pdf>]
  botgma open <folder>       Open a project folder (new or existing): its maquette is <folder>/botgma/
  botgma workspace [path]    Show or set the folder where new projects go
  botgma import <file.fig>   Import a Figma .fig file (Figma > File > Save local copy) or a Figma JSON
  botgma figma-token         Save a Figma personal access token (read from stdin)
  botgma import-figma <url> [--name <project name>] [--page <page name>]... [--refresh] [--detach] [--from-file <figma.json>]
  botgma tokens <project> [--format tailwind|tailwind-v3|css|json]
  botgma hook                Claude Code hook (reads its JSON on stdin). PostToolUse: after an
                             edit of UI code, tells the agent which layers of the project's
                             maquette to update. Stop: an agent about to stop while the user
                             wrote new notes on its folder's maquette goes on to fix them
  botgma hook install        Add the PostToolUse hook to ~/.claude/settings.json
  botgma hook install --stop Add the Stop hook (only when the user wants it)
  botgma --version

Environment:
  BOTGMA_WORKSPACE  folder for new projects (default: the one set with `botgma workspace`, else ~/Maquettes)
  BOTGMA_DATA   machine state: history, Figma cache and token (default ~/.botgma)";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if matches!(args.first().map(String::as_str), Some("--version" | "-V")) {
        println!("botgma {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    // Runs after every file edit of the agent, in any folder: no store or fonts unless needed.
    if args.first().map(String::as_str) == Some("hook") {
        return cli_hook(&args[1..]);
    }
    let store = Store::open(data_dir());
    text::init(&store.font_dirs());
    match args.first().map(String::as_str) {
        Some("mcp") => {
            // Claude's edits and renders never slow the computer down.
            botgma_core::background_priority();
            // .fig files dropped in the inbox (~/.botgma/inbox) are imported even when the app is closed.
            let inbox_store = store.clone();
            std::thread::spawn(move || {
                botgma_core::background_priority();
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    botgma_core::viewer::import_inbox(&inbox_store);
                }
            });
            mcp::run(store, mcp::code_mode(&args[1..]))
        }
        Some("figma-token") => {
            eprintln!(
                "Paste your Figma personal access token (scope file_content:read), then Enter:"
            );
            let mut t = String::new();
            let _ = std::io::stdin().read_line(&mut t);
            if t.trim().is_empty() {
                eprintln!("no token given");
                std::process::exit(1);
            }
            match figma::save_token(&store, &t) {
                Ok(path) => eprintln!("saved to {}", path.display()),
                Err(e) => {
                    eprintln!("error: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("import-figma") => {
            let Some(url) = args.get(1) else {
                eprintln!("usage: botgma import-figma <url> [--name <name>] [--page <page>]...");
                std::process::exit(1);
            };
            let mut opts = figma::Options::default();
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--name" => {
                        opts.name = args.get(i + 1).cloned();
                        i += 1;
                    }
                    "--page" => {
                        opts.pages.extend(args.get(i + 1).cloned());
                        i += 1;
                    }
                    "--refresh" => opts.refresh = true,
                    "--from-file" => {
                        opts.from_file = args.get(i + 1).map(std::path::PathBuf::from);
                        i += 1;
                    }
                    "--detach" => opts.detach = true,
                    other => eprintln!("ignored argument '{other}'"),
                }
                i += 1;
            }
            match figma::import(&store, url, &opts) {
                Ok(r) => println!("{}", figma::report_text(&r)),
                Err(e) => {
                    eprintln!("error: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("open") => {
            let Some(path) = args.get(1) else {
                eprintln!("usage: botgma open <folder>");
                std::process::exit(2);
            };
            match store.open_folder(&store::shellexpand(path)) {
                Ok(p) => println!("{} \"{}\": {}", p.id, p.name, store.project_dir(&p.id).display()),
                Err(e) => {
                    eprintln!("error: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("workspace") => {
            if let Some(path) = args.get(1)
                && let Err(e) = store.set_workspace(&store::shellexpand(path))
            {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            println!("{}", store.workspace().display());
        }
        Some("import") => {
            let Some(path) = args.get(1) else {
                eprintln!("usage: botgma import <file.fig | figma.json> [--name <name>]");
                std::process::exit(1);
            };
            let name = opt(&args, "--name").cloned();
            match viewer::import_file(&store, &store::shellexpand(path), name) {
                Ok(r) => println!(
                    "{}\nfolder: {}",
                    figma::report_text(&r),
                    store.project_dir(&r.project).display()
                ),
                Err(e) => {
                    eprintln!("error: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("fig-dump") => {
            let Some(path) = args.get(1) else {
                eprintln!("usage: botgma fig-dump <file.fig> [--schema]");
                std::process::exit(1);
            };
            match fig::read(std::path::Path::new(path)) {
                Ok((f, schema)) => {
                    if args.iter().any(|a| a == "--schema") {
                        println!("{}", schema.describe());
                    } else {
                        eprintln!("version {}, {} images", f.version, f.images.len());
                        println!("{}", serde_json::to_string(&f.message).unwrap_or_default());
                    }
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("tokens") => {
            let Some(project) = args.get(1) else {
                eprintln!(
                    "usage: botgma tokens <project> [--format tailwind|tailwind-v3|css|json]"
                );
                std::process::exit(1);
            };
            let format = opt(&args, "--format").map_or("tailwind", String::as_str);
            // The main file (for Tailwind v3, the config); the others are named on stderr.
            match store.load(project).and_then(|p| tokens_export::files(&p, format)) {
                Ok(files) => {
                    println!("{}", files[0].1);
                    for (name, _) in &files[1..] {
                        eprintln!("note: {} also needs {name}: run `botgma tokens {project} --format css`", files[0].0);
                    }
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("render") => {
            if let Err(e) = cli_render(&store, &args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
        }
        _ => println!("{HELP}"),
    }
}

fn cli_hook(args: &[String]) {
    if args.first().map(String::as_str) == Some("install") {
        let hook = if args.iter().any(|a| a == "--stop") { skills::Hook::Stop } else { skills::Hook::Edits };
        match skills::install_hook(hook, None) {
            Ok(line) => println!("{line}"),
            Err(e) => {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let mut input = String::new();
    let _ = std::io::Read::read_to_string(&mut std::io::stdin(), &mut input);
    // A hook never fails the agent's edit: no answer when there is nothing to say.
    if let Some(out) = botgma_core::sync::hook(&input, || Store::open(data_dir())) {
        println!("{out}");
    }
}

/// The value after option `name` (`--name value`) in the command's arguments.
fn opt<'a>(args: &'a [String], name: &str) -> Option<&'a String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1))
}

fn cli_render(store: &Store, args: &[String]) -> Result<(), String> {
    let project = args.first().ok_or("project required")?;
    let p = store.load(project)?;
    let r = match opt(args, "--id").cloned() {
        Some(id) => render::node(store, &p, &id, svg::Mode::Raster, None)?,
        None => {
            let idx = p.page_index(opt(args, "--page").map(String::as_str))?;
            render::page(store, &p, idx, svg::Mode::Raster, 40.0, true)
        }
    };
    for w in &r.warnings {
        eprintln!("warning: {w}");
    }
    let out = opt(args, "-o").cloned().unwrap_or_else(|| format!("{}.png", p.id));
    // The format the file name asks for (a PNG without an extension).
    let format = render::format_of(&out).unwrap_or_else(|| "png".into());
    let scale = opt(args, "--scale").and_then(|s| s.parse().ok()).unwrap_or(2.0);
    let bytes = render::encode(&r.svg, &format, scale)?;
    std::fs::write(&out, bytes).map_err(|e| e.to_string())?;
    println!("{out}");
    Ok(())
}
