//! pad-layout: draws a pad's key layout as SVG (`README.md`).
//!
//! ```text
//! pad-layout [--out DIR]          write the guide's drawings (default: docs/guide/images/layout)
//! pad-layout models               list the models
//! pad-layout draw MODEL [--title TEXT] [--note TEXT]... [--mark KEYS=TINT[:TEXT]]... [--out FILE]
//! ```

use pad_layout::figures::{self, short_id};
use pad_layout::svg::{self, Mark, Tint};
use padii_boards::Model;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage:
  pad-layout [--out DIR]       write the guide's drawings (default: docs/guide/images/layout)
  pad-layout models            list the models
  pad-layout draw MODEL [--title TEXT] [--note TEXT]... [--mark KEYS=TINT[:TEXT]]... [--out FILE]
      MODEL: a model ID (haute42-s16) or its short name (s16)
      KEYS: input names with commas (b1,b2); TINT: plain, held, combo or accent
      without --out, the SVG goes to stdout";

fn model(name: &str) -> Option<&'static Model> {
    figures::models().find(|m| m.id == name || short_id(m) == name)
}

/// `KEYS=TINT[:TEXT]` as marks.
fn parse_mark(arg: &str) -> Result<Vec<(padii_boards::KeyId, Mark)>, String> {
    let (keys, rest) = arg.split_once('=').ok_or_else(|| format!("--mark {arg}: no '='"))?;
    let (tint, text) = rest.split_once(':').unwrap_or((rest, ""));
    let tint = Tint::from_class(tint).ok_or_else(|| format!("--mark {arg}: unknown tint {tint}"))?;
    keys.split(',')
        .map(|k| {
            let id = svg::key_id(k.trim()).ok_or_else(|| format!("--mark {arg}: unknown key {k}"))?;
            Ok((id, Mark { tint, text: text.to_string() }))
        })
        .collect()
}

fn draw(args: &[String]) -> Result<(), String> {
    let (name, rest) = args.split_first().ok_or("draw: no model")?;
    let model = model(name).ok_or_else(|| format!("draw: unknown model {name} (see `pad-layout models`)"))?;
    let mut fig = figures::plain(model);
    let mut out = None;
    let mut own_notes = false;
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| format!("{a}: no value"));
        match a.as_str() {
            "--title" => fig.title = value()?,
            "--note" => {
                if !own_notes {
                    fig.notes.clear();
                }
                own_notes = true;
                fig.notes.push(value()?);
            }
            "--mark" => {
                fig.prints = false;
                fig.marks.extend(parse_mark(&value()?)?);
            }
            "--out" => out = Some(PathBuf::from(value()?)),
            other => return Err(format!("draw: unknown option {other}")),
        }
    }
    let text = svg::render(&fig);
    match out {
        Some(p) => std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display())),
        None => {
            print!("{text}");
            Ok(())
        }
    }
}

fn guide(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for o in figures::guide() {
        let path = dir.join(&o.file);
        std::fs::write(&path, svg::render(&o.figure)).map_err(|e| format!("{}: {e}", path.display()))?;
        println!("{}", path.display());
    }
    Ok(())
}

fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        None => guide(Path::new(pad_layout::GUIDE_DIR)),
        Some("--out") => guide(Path::new(args.get(1).ok_or("--out: no directory")?)),
        Some("models") => {
            for m in figures::models() {
                println!("{:<12} {:<22} {}", short_id(m), m.id, m.name);
            }
            Ok(())
        }
        Some("draw") => draw(&args[1..]),
        Some("-h" | "--help") => {
            println!("{USAGE}");
            Ok(())
        }
        Some(other) => Err(format!("unknown command {other}\n{USAGE}")),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("pad-layout: {e}");
            ExitCode::FAILURE
        }
    }
}
