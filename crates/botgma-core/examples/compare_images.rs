//! Makes images of drawings with the Rust engine and with the Blood one (`blood-engine/`) and
//! says how far apart their pixels are:
//!
//!     compare_images <blood engine> random <count> [first seed]
//!     compare_images <blood engine> maquette <maquette folder>
//!     compare_images <blood engine> files <svg file>...
//!     compare_images - dump <folder> random|maquette ...
//!
//! The drawings are made-up maquettes, one per seed, a real one, or SVG files; `dump` only
//! writes them, each also as the SVG export of the Rust engine (every style resolved, texts as
//! outlines). `SCALE` is the scale of the images (default 1), `KEEP` a folder that gets both images
//! of what differs and where they do.
mod made_up;

use botgma_core::{render, store::Store, svg, text};
use made_up::{Fallible, Random, write_maquette};
use resvg::tiny_skia::Pixmap;
use serde_json::json;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Instant,
};

/// A pixel this far off (out of 255, on its worst channel) is another color.
const FAR: u8 = 24;
/// The share of such pixels, and the mean difference, that still look the same.
const FEW: f64 = 0.001;
const MEAN: f64 = 0.15;

fn main() -> Fallible<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (engine, rest) = args.split_first().ok_or("usage: compare_images <blood engine> random|maquette|files …")?;
    let dump = (rest.first().map(String::as_str) == Some("dump")).then(|| rest.get(1)).flatten();
    // The drawings name the images of their maquettes, kept with them.
    let work = match dump {
        Some(folder) => Path::new(folder).join("maquettes"),
        None => std::env::temp_dir().join(format!("compare-images-{}", std::process::id())),
    };
    fs::create_dir_all(work.join("data/fonts"))?;
    let work = work.canonicalize()?;
    text::init(&[work.join("data/fonts")]);
    if let Some(folder) = dump {
        for file in drawings(&work, Path::new(folder), &rest[2..])? {
            let flat = render::encode(&fs::read_to_string(&file)?, "svg", 1.0)?;
            fs::write(file.with_extension("flat.svg"), flat)?;
        }
        return Ok(());
    }
    let files = drawings(&work, &work.join("svg"), rest)?;
    let scale: f32 = std::env::var("SCALE").map_or(Ok(1.0), |s| s.parse())?;
    let far = compare(engine, &work, &files, scale)?;
    println!("{} images, {far} look different", files.len());
    fs::remove_dir_all(&work)?;
    if far > 0 { Err("the engines differ".into()) } else { Ok(()) }
}

/// The SVG files to draw, written in `folder` when they are not files already.
fn drawings(work: &Path, folder: &Path, args: &[String]) -> Fallible<Vec<PathBuf>> {
    let arg = |i: usize| args.get(i).map(String::as_str);
    fs::create_dir_all(folder)?;
    Ok(match (arg(0), arg(1)) {
        (Some("files"), Some(_)) => args[1..].iter().map(PathBuf::from).collect(),
        (Some("random"), Some(count)) => {
            let first: u64 = arg(2).map_or(Ok(1), str::parse)?;
            let mut files = vec![];
            for seed in first..first + count.parse::<u64>()? {
                let project = work.join("ws").join(seed.to_string());
                write_maquette(&mut Random::new(seed), &project.join("botgma"))?;
                files.extend(pages(work, &project.join("botgma"), folder, &format!("{seed}-"))?);
            }
            files
        }
        (Some("maquette"), Some(maquette)) => pages(work, Path::new(maquette), folder, "")?,
        _ => return Err("random <count> [first seed] | maquette <folder> | files <svg file>…".into()),
    })
}

/// The pages of a maquette that hold layers of their own, as an export draws them.
fn pages(work: &Path, maquette: &Path, folder: &Path, prefix: &str) -> Fallible<Vec<PathBuf>> {
    let maquette = maquette.canonicalize()?;
    let project = maquette.parent().ok_or("a maquette is in a project's folder")?;
    let name = project.file_name().ok_or("a project's folder has a name")?.to_string_lossy().into_owned();
    let data = work.join("data");
    fs::write(data.join("config.json"), json!({"projects": {name.as_str(): project}}).to_string())?;
    let store = Store::open_at(data, work.join("ws"));
    let p = store.load(&name)?;
    let mut files = vec![];
    for (i, page) in p.pages.iter().enumerate().filter(|(_, page)| !page.generated() && !page.children.is_empty()) {
        let file = folder.join(format!("{prefix}{}.svg", page.id));
        fs::write(&file, render::page(&store, &p, i, svg::Mode::Raster, 0.0, true).svg)?;
        files.push(file);
    }
    Ok(files)
}

fn compare(engine: &str, work: &Path, files: &[PathBuf], scale: f32) -> Fallible<usize> {
    let mut blood = Command::new(engine).arg("images").arg(work.join("data/fonts")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let mut ask = blood.stdin.take().ok_or("no stdin")?;
    let mut answers = BufReader::new(blood.stdout.take().ok_or("no stdout")?);
    let keep = std::env::var_os("KEEP").map(PathBuf::from);
    let out = work.join("blood.rgba");
    let mut different = 0;
    for file in files {
        writeln!(ask, "{}\trgba\t{scale}\t{}", file.display(), out.display())?;
        let mut answer = String::new();
        if answers.read_line(&mut answer)? == 0 {
            return Err(format!("the Blood engine stopped on {}", file.display()).into());
        }
        let answer = answer.trim().trim_start_matches("error: ");
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let start = Instant::now();
        let rust = match render::encode(&fs::read_to_string(file)?, "png", scale) {
            Ok(rust) => rust,
            Err(why) => {
                println!("{} {name}: Rust says {why:?}, Blood {answer:?}", if answer == why { "same     " } else { "DIFFERENT" });
                different += usize::from(answer != why);
                continue;
            }
        };
        let took = start.elapsed().as_secs_f64() * 1e3;
        let rust = Pixmap::decode_png(&rust)?;
        if answer.parse::<f64>().is_err() {
            println!("{name}: {answer}");
            different += 1;
            continue;
        }
        let pixels = fs::read(&out)?;
        if pixels.len() != rust.data().len() {
            println!("{name}: {} bytes of pixels, not {}", pixels.len(), rust.data().len());
            different += 1;
            continue;
        }
        let (mut total, mut worst, mut far) = (0u64, 0, 0u64);
        // What differs, in red over a faint picture.
        let mut map = Pixmap::new(rust.width(), rust.height()).ok_or("too large")?;
        for ((r, b), m) in rust.data().chunks(4).zip(pixels.chunks(4)).zip(map.data_mut().chunks_mut(4)) {
            let gap = r.iter().zip(b).map(|(r, b)| r.abs_diff(*b)).max().unwrap_or(0);
            total += r.iter().zip(b).map(|(r, b)| u64::from(r.abs_diff(*b))).sum::<u64>();
            worst = worst.max(gap);
            far += u64::from(gap > FAR);
            let pale = 200 + r[1] / 5;
            m.copy_from_slice(&if gap > FAR { [255, 0, 0, 255] } else { [pale, pale, pale, 255] });
        }
        let count = (pixels.len() / 4).max(1) as f64;
        let (mean, share) = (total as f64 / (count * 4.0), far as f64 / count);
        let same = mean <= MEAN && share <= FEW;
        println!(
            "{} {name} {}×{}: mean {mean:.4}, worst {worst}, {far} pixels far off ({:.4} %); Rust {took:.0} ms, Blood {answer} ms",
            if same { "same     " } else { "DIFFERENT" },
            rust.width(),
            rust.height(),
            share * 100.0
        );
        if let (Some(keep), false) = (&keep, same) {
            fs::create_dir_all(keep)?;
            rust.save_png(keep.join(format!("{name}-rust.png")))?;
            let mut other = Pixmap::new(rust.width(), rust.height()).ok_or("too large")?;
            other.data_mut().copy_from_slice(&pixels);
            other.save_png(keep.join(format!("{name}-blood.png")))?;
            map.save_png(keep.join(format!("{name}-where.png")))?;
        }
        different += usize::from(!same);
    }
    drop(ask);
    blood.wait()?;
    Ok(different)
}
