//! Draws maquettes with the Rust engine and with the Blood one (`blood-engine/`) and compares
//! what they write, character for character:
//!
//!     compare_blood <blood engine> random <count> [first seed]
//!     compare_blood <blood engine> maquette <maquette folder> [runs]
//!
//! The first draws made-up maquettes, one per seed, with every kind of layer and values of the
//! wrong kind; the second one a real one, and times both (in a release build). When the project
//! of a real one has an `expected.txt`, what the Rust engine draws is written there: it is what
//! the tests of the Blood engine expect.
mod made_up;

use botgma_core::{render, store::Store, svg, text};
use made_up::{Fallible, Random, write_maquette};
use serde_json::json;
use std::{fmt::Write, fs, path::Path, process::Command, time::Instant};


fn main() -> Fallible<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str);
    let (Some(engine), Some(what), Some(subject)) = (arg(0), arg(1), arg(2)) else {
        return Err("usage: compare_blood <blood engine> random <count> [first seed] | maquette <folder> [runs]".into());
    };
    let number = |i: usize, other: u64| arg(i).map_or(Ok(other), str::parse);
    let work = std::env::temp_dir().join(format!("compare-blood-{}", std::process::id()));
    fs::create_dir_all(work.join("data/fonts"))?;
    text::init(&[work.join("data/fonts")]);
    let mut different = 0;
    if what == "random" {
        let first = number(3, 1)?;
        let count: u64 = subject.parse()?;
        for seed in first..first + count {
            let folder = work.join("ws/random");
            let _ = fs::remove_dir_all(&folder);
            write_maquette(&mut Random::new(seed), &folder.join("botgma"))?;
            let found = compare(engine, &work, &folder.join("botgma"), 1)?;
            if found > 0 {
                println!("seed {seed}: {found} pages differ");
            }
            different += found;
        }
        println!("{count} maquettes drawn by both engines, {different} pages differ");
    } else {
        different = compare(engine, &work, Path::new(subject), number(3, 1)? as usize)?;
    }
    fs::remove_dir_all(&work)?;
    if different > 0 { Err("the engines differ".into()) } else { Ok(()) }
}

/// Draws the maquette in `folder` with both engines; how many of its pages differ.
fn compare(engine: &str, work: &Path, folder: &Path, runs: usize) -> Fallible<usize> {
    let folder = &folder.canonicalize()?;
    let project = folder.parent().ok_or("a maquette is in a project's folder")?;
    let name = project.file_name().ok_or("a project's folder has a name")?.to_string_lossy().into_owned();
    let data = work.join("data");
    fs::write(data.join("config.json"), json!({"projects": {name.as_str(): project}}).to_string())?;
    let store = Store::open_at(data.clone(), work.join("ws"));
    let p = store.load(&name)?;
    let out = work.join("out");
    let _ = fs::remove_dir_all(&out);
    fs::create_dir_all(&out)?;
    let icons = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/lucide-icons.tsv");
    let done = Command::new(engine).arg("draw").args([folder.as_path(), Path::new(&name), &data.join("fonts"), &icons, &out]).arg(runs.to_string()).output()?;
    if !done.status.success() {
        return Err(format!("the Blood engine stopped: {}", String::from_utf8_lossy(&done.stderr)).into());
    }
    if runs > 1 {
        print!("Blood\n{}Rust\n", String::from_utf8_lossy(&done.stdout));
    }
    let mut different = 0;
    let mut all = String::new();
    for (i, page) in p.pages.iter().enumerate().filter(|(_, page)| !page.generated() && !page.children.is_empty()) {
        let mut times = vec![];
        let mut rust = String::new();
        for _ in 0..runs {
            let start = Instant::now();
            let v = render::page_parts(&store, &p, i);
            times.push(start.elapsed().as_secs_f64() * 1e3);
            rust = written(&v)?;
        }
        for warning in render::page(&store, &p, i, svg::Mode::Web, 0.0, false).warnings {
            writeln!(rust, "warning {warning}")?;
        }
        times.sort_by(f64::total_cmp);
        if runs > 1 {
            println!("{}\t{} bytes\tmedian {} ms", page.id, rust.len(), times[runs / 2]);
        }
        let blood = fs::read_to_string(out.join(format!("{}.txt", page.id)))?;
        if let Some((line, (r, b))) = rust.lines().zip(blood.lines().chain(std::iter::repeat(""))).enumerate().find(|(_, (r, b))| r != b) {
            let at = r.bytes().zip(b.bytes()).take_while(|(r, b)| r == b).count();
            let around = |s: &str| String::from_utf8_lossy(&s.as_bytes()[at.saturating_sub(120).min(s.len())..(at + 80).min(s.len())]).into_owned();
            println!("page {} line {}\n  Rust  {}\n  Blood {}", page.id, line + 1, around(r), around(b));
            different += 1;
        } else if rust != blood {
            println!("page {}: the Blood engine draws more", page.id);
            different += 1;
        }
        all += &rust;
    }
    let expected = project.join("expected.txt");
    if expected.exists() {
        fs::write(expected, all)?;
    }
    Ok(different)
}

/// What `blood-engine/program.blood` writes for a page.
fn written(v: &render::PageParts) -> Fallible<String> {
    let mut out = String::new();
    let (x, y, w, h) = v.bounds;
    writeln!(out, "bounds {x} {y} {w} {h}")?;
    for f in &v.frames {
        writeln!(out, "frame {f}")?;
    }
    for part in &v.parts {
        writeln!(out, "part {}\n{}", part.id, part.svg)?;
    }
    Ok(out)
}
