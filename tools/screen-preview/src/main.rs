//! Mockups of the OLED main screen (§6.8.1) in four font styles.
//!
//! `cargo run -p screen-preview` reads the BDF fonts made by
//! `tools/screen-preview/fetch-fonts.sh` and writes PNG files to
//! `target/screen-preview/`: per style and variant one at 1:1 and one at
//! ×4 with an OLED-like pixel grid, a key-states sheet, and
//! `overview.png` with all of them labelled.

mod bdf;
mod image;
mod keys;
mod screen;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use embedded_graphics::mono_font::{MonoTextStyle, ascii::FONT_7X13_BOLD};
use embedded_graphics::prelude::*;
use embedded_graphics::text::{Baseline, Text};

use bdf::BdfFont;
use image::{LABEL, Mono, PAGE, Rgb};
use screen::{Fonts, HEIGHT, WIDTH};

struct Style {
    id: &'static str,
    title: &'static str,
    bar: &'static str,
    small: &'static str,
}

const STYLES: [Style; 4] = [
    Style {
        id: "mac",
        title: "iPod / classic Mac: ChiKareGo2 + FindersKeepers",
        bar: "chikarego2.bdf",
        small: "finderskeepers.bdf",
    },
    Style { id: "dos", title: "DOS: IBM VGA 8x14 + IBM BIOS 8x8", bar: "ibm-vga-8x14.bdf", small: "ibm-bios-8x8.bdf" },
    Style { id: "commodore", title: "Commodore: Pet Me 64 + Pet Me (PET)", bar: "petme64.bdf", small: "petme.bdf" },
    Style {
        id: "unix",
        title: "Unix: misc-fixed 6x13B + 5x8",
        bar: "misc-fixed-6x13B.bdf",
        small: "misc-fixed-5x8.bdf",
    },
];

const SCALE: u32 = 4;

fn load(dir: &Path, file: &str) -> Result<BdfFont, String> {
    let path = dir.join(file);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    BdfFont::parse(file, &text)
}

fn render(f: impl FnOnce(&mut Mono)) -> Mono {
    let mut m = Mono::new(WIDTH as u32, HEIGHT as u32);
    f(&mut m);
    m
}

fn save_pair(out: &Path, name: &str, m: &Mono) -> Result<Rgb, String> {
    Rgb::from_mono(m).save(&out.join(format!("{name}.png")))?;
    let big = Rgb::scaled(m, SCALE);
    big.save(&out.join(format!("{name}-x{SCALE}.png")))?;
    Ok(big)
}

fn run() -> Result<PathBuf, String> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fonts_dir = here.join("fonts/bdf");
    let out = here.ancestors().nth(2).unwrap_or(here).join("target/screen-preview");
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;

    // (label, ×4 image) for the overview.
    let mut tiles: Vec<(String, Rgb)> = Vec::new();
    let mut missing = 0;
    for style in &STYLES {
        let (bar, small) = match (load(&fonts_dir, style.bar), load(&fonts_dir, style.small)) {
            (Ok(b), Ok(s)) => (b, s),
            (b, s) => {
                for e in [b.err(), s.err()].into_iter().flatten() {
                    eprintln!("skip {}: {e}", style.id);
                }
                missing += 1;
                continue;
            }
        };
        let fonts = Fonts { bar: &bar, small: &small };
        for inverted in [false, true] {
            let s = screen::sample(inverted);
            let mut layout = None;
            let m = render(|m| layout = Some(screen::draw(m, &s, &fonts).unwrap()));
            let variant = if inverted { "inverted" } else { "normal" };
            let big = save_pair(&out, &format!("{}-{variant}", style.id), &m)?;
            let l = layout.unwrap();
            println!(
                "{}-{variant}: bar {} px, history from y {}, sidebar x {} ({} lines), keys {:?}{}",
                style.id,
                l.bar_h,
                l.hist_top,
                l.sidebar_x,
                l.sidebar_lines,
                l.shapes,
                if small.fallback_arrows { ", 5x5 fallback arrows" } else { "" }
            );
            tiles.push((format!("{}, {variant} bar", style.title), big));
        }
    }
    if missing == STYLES.len() {
        return Err("no fonts found; run tools/screen-preview/fetch-fonts.sh first".into());
    }

    let states = render(|m| screen::draw_key_states(m).unwrap());
    let big = save_pair(&out, "key-states", &states)?;
    tiles.push(("Key states: normal, pressed, turbo, turbo+pressed; sizes 11, 9, 7, 5".into(), big));

    // The overview: two columns of labelled ×4 images.
    let (tw, th) = (WIDTH as u32 * SCALE, HEIGHT as u32 * SCALE);
    let (pad, label_h) = (24u32, 24u32);
    let rows = tiles.len().div_ceil(2) as u32;
    let mut ov = Rgb::new(2 * tw + 3 * pad, rows * (th + label_h + pad) + pad, PAGE);
    let label = MonoTextStyle::new(&FONT_7X13_BOLD, LABEL);
    for (i, (name, img)) in tiles.iter().enumerate() {
        let (col, row) = (i as u32 % 2, i as u32 / 2);
        let x = pad + col * (tw + pad);
        let y = pad + row * (th + label_h + pad);
        Text::with_baseline(name, Point::new(x as i32, y as i32), label, Baseline::Top).draw(&mut ov).unwrap();
        ov.blit(img, Point::new(x as i32, (y + label_h) as i32));
    }
    let path = out.join("overview.png");
    ov.save(&path)?;
    Ok(path)
}

fn main() -> ExitCode {
    match run() {
        Ok(p) => {
            println!("wrote {}", p.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("screen-preview: {e}");
            ExitCode::FAILURE
        }
    }
}
