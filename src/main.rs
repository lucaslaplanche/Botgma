mod components;
mod docs;
mod fig;
mod figma;
mod history;
mod icons;
mod layout;
mod mcp;
mod model;
mod render;
mod rules;
mod server;
mod store;
mod svg;
mod text;
mod tokens_export;
mod vars;

use std::path::PathBuf;
use store::Store;

const HELP: &str = "botgma — lightweight local Figma-like mockup tool for AI agents (MCP)

Usage:
  botgma mcp                 MCP server on stdio (also starts the viewer if the port is free)
  botgma serve               Viewer only: http://localhost:4747
  botgma render <project> [--page <page>] [--id <node>] [--scale <n>] [-o <file.png|file.svg>]
  botgma workspace [path]    Show or set the folder holding the maquettes (a future git repo)
  botgma import <file.fig>   Import a Figma .fig file (Figma > File > Save local copy) or a Figma JSON
  botgma figma-token         Save a Figma personal access token (read from stdin)
  botgma import-figma <url> [--name <project name>] [--page <page name>]... [--refresh] [--detach] [--from-file <figma.json>]
  botgma tokens <project> [--format tailwind|tailwind-v3|css|json]

Environment:
  BOTGMA_WORKSPACE  maquettes folder (default: the one set with `botgma workspace`, else ~/Maquettes)
  BOTGMA_DATA   machine state: history, Figma cache and token (default ~/.botgma)
  BOTGMA_PORT   viewer port (default 4747)";

/// Environment variable `BOTGMA_<name>`, or its pre-rename `MAQUETTE_<name>`.
pub fn env_var(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(format!("BOTGMA_{name}")).or_else(|| std::env::var_os(format!("MAQUETTE_{name}")))
}

fn data_dir() -> PathBuf {
    if let Some(d) = env_var("DATA") {
        return PathBuf::from(d);
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = home.join(".botgma");
    // The project was called "maquette": keep its history, Figma token and settings.
    let legacy = home.join(".maquette");
    if !dir.exists() && legacy.is_dir() && std::fs::rename(&legacy, &dir).is_ok() {
        eprintln!("botgma: moved {} to {}", legacy.display(), dir.display());
    }
    dir
}

fn port() -> u16 {
    env_var("PORT")
        .and_then(|p| p.to_str().and_then(|p| p.parse().ok()))
        .unwrap_or(4747)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let store = Store::open(data_dir());
    text::init(&store.font_dirs());
    match args.first().map(String::as_str) {
        Some("mcp") => {
            if let Some(listener) = server::bind(port()) {
                let s = store.clone();
                std::thread::spawn(move || server::serve(s, listener));
            }
            mcp::run(store, port());
        }
        Some("serve") => match server::bind(port()) {
            Some(listener) => {
                eprintln!(
                    "botgma viewer: http://localhost:{} (maquettes: {})",
                    port(),
                    store.workspace().display()
                );
                server::serve(store, listener);
            }
            None => {
                eprintln!(
                    "port {} is already in use (a viewer is probably already running)",
                    port()
                );
                std::process::exit(1);
            }
        },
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
                Ok(()) => eprintln!("saved to {}", store.root.join("figma-token").display()),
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
            let mut opts = figma::Options {
                name: None,
                pages: vec![],
                refresh: false,
                detach: false,
                from_file: None,
            };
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
            let name = args
                .iter()
                .position(|a| a == "--name")
                .and_then(|i| args.get(i + 1))
                .cloned();
            let mut opts = figma::Options {
                name,
                pages: vec![],
                refresh: false,
                detach: false,
                from_file: Some(store::shellexpand(path)),
            };
            if opts.name.is_none() {
                opts.name = std::path::Path::new(path)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(|s| s.trim_end_matches(" (1)").to_string());
            }
            match figma::import(&store, "local", &opts) {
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
            let format = args
                .iter()
                .position(|a| a == "--format")
                .and_then(|i| args.get(i + 1))
                .map(String::as_str)
                .unwrap_or("tailwind");
            match store.load(project) {
                Ok(p) => match format {
                    "tailwind-v3" => println!("{}", tokens_export::tailwind_v3(&p)),
                    "css" => println!("{}", tokens_export::css(&p)),
                    "json" => println!("{}", tokens_export::dtcg_json(&p)),
                    _ => println!("{}", tokens_export::tailwind_v4(&p)),
                },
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

fn cli_render(store: &Store, args: &[String]) -> Result<(), String> {
    let project = args.first().ok_or("project required")?;
    let opt = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let p = store.load(project)?;
    let r = match opt("--id") {
        Some(id) => render::node(store, &p, &id, svg::Mode::Raster, None)?,
        None => {
            let idx = p.page_index(opt("--page").as_deref())?;
            render::page(store, &p, idx, svg::Mode::Raster, 40.0, true)
        }
    };
    for w in &r.warnings {
        eprintln!("warning: {w}");
    }
    let out = opt("-o").unwrap_or_else(|| format!("{}.png", p.id));
    if out.ends_with(".svg") {
        std::fs::write(&out, &r.svg).map_err(|e| e.to_string())?;
    } else {
        let scale = opt("--scale").and_then(|s| s.parse().ok()).unwrap_or(2.0);
        std::fs::write(&out, render::png(store, &r.svg, scale)?).map_err(|e| e.to_string())?;
    }
    println!("{out}");
    Ok(())
}
