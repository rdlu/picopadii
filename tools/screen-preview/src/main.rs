//! Mockups of the OLED main screen (§6.8.1) in the §6.8.2 themes.
//!
//! `cargo run -p screen-preview` reads the BDF fonts made by
//! `tools/screen-preview/fetch-fonts.sh` and writes PNG files to
//! `target/screen-preview/`: per theme and bar variant one at 1:1 and one
//! at ×4 with an OLED-like pixel grid, per theme a sheet of the ways to
//! mark a held history entry, a key-states sheet, and two overviews:
//! `overview.png` with the themes whose fonts may ship, and
//! `overview-preview-only.png` with the rest.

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
use screen::{Fonts, HEIGHT, Held, WIDTH};

struct Theme {
    id: &'static str,
    title: &'static str,
    bar: &'static str,
    small: &'static str,
    /// Whether both fonts have a licence that allows them in the MIT
    /// firmware (FONTS.md). The others are drawn for comparison only.
    ships: bool,
    /// The built-in 5×5 history arrows even where the small font has its
    /// own (owner feedback: Tiny5's arrows look odd).
    builtin_arrows: bool,
}

const fn theme(id: &'static str, title: &'static str, bar: &'static str, small: &'static str, ships: bool) -> Theme {
    Theme { id, title, bar, small, ships, builtin_arrows: false }
}

const fn with_builtin_arrows(t: Theme) -> Theme {
    Theme { builtin_arrows: true, ..t }
}

const THEMES: [Theme; 8] = [
    theme("mac", "iPod / Mac: ChiKareGo2 + Pixel Operator 8", "chikarego2.bdf", "pixel-operator-8.bdf", true),
    theme("dos", "DOS: IBM VGA 8x14 + IBM BIOS 8x8", "ibm-vga-8x14.bdf", "ibm-bios-8x8.bdf", true),
    theme("unix", "Unix: misc-fixed 6x13B + 5x8", "misc-fixed-6x13B.bdf", "misc-fixed-5x8.bdf", true),
    with_builtin_arrows(theme(
        "modern-a",
        "Modern A: Departure Mono + Tiny5",
        "departure-mono-11.bdf",
        "tiny5.bdf",
        true,
    )),
    theme("modern-b", "Modern B: Cozette + Spleen 5x8", "cozette.bdf", "spleen-5x8.bdf", true),
    theme("commodore", "Commodore: BESCII Mono", "bescii-mono.bdf", "bescii-mono.bdf", true),
    theme("mac-original", "iPod / Mac: ChiKareGo2 + FindersKeepers", "chikarego2.bdf", "finderskeepers.bdf", false),
    theme("commodore-petme", "Commodore: Pet Me 64 + Pet Me (PET)", "petme64.bdf", "petme.bdf", false),
];

/// How the main-screen mockups mark a held history entry; the held-styles
/// sheet shows all four.
const HELD: Held = Held::Framed;

const SCALE: u32 = 4;
const COLUMNS: u32 = 3;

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

/// Labelled ×4 images in rows of [`COLUMNS`].
fn overview(tiles: &[(String, Rgb)], path: &Path) -> Result<(), String> {
    let (tw, th) = (WIDTH as u32 * SCALE, HEIGHT as u32 * SCALE);
    let (pad, label_h) = (24u32, 24u32);
    let rows = tiles.len().div_ceil(COLUMNS as usize) as u32;
    let mut ov = Rgb::new(COLUMNS * tw + (COLUMNS + 1) * pad, rows * (th + label_h + pad) + pad, PAGE);
    let label = MonoTextStyle::new(&FONT_7X13_BOLD, LABEL);
    for (i, (name, img)) in tiles.iter().enumerate() {
        let (col, row) = (i as u32 % COLUMNS, i as u32 / COLUMNS);
        let x = pad + col * (tw + pad);
        let y = pad + row * (th + label_h + pad);
        Text::with_baseline(name, Point::new(x as i32, y as i32), label, Baseline::Top).draw(&mut ov).unwrap();
        ov.blit(img, Point::new(x as i32, (y + label_h) as i32));
    }
    ov.save(path)
}

fn run() -> Result<Vec<PathBuf>, String> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fonts_dir = here.join("fonts/bdf");
    let out = here.ancestors().nth(2).unwrap_or(here).join("target/screen-preview");
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;

    // Per overview: one row of three tiles per theme.
    let (mut ships, mut preview): (Vec<(String, Rgb)>, Vec<_>) = (Vec::new(), Vec::new());
    let mut missing = 0;
    for theme in &THEMES {
        let (bar, small) = match (load(&fonts_dir, theme.bar), load(&fonts_dir, theme.small)) {
            (Ok(b), Ok(mut s)) => {
                if theme.builtin_arrows {
                    s.use_builtin_arrows();
                }
                (b, s)
            }
            (b, s) => {
                for e in [b.err(), s.err()].into_iter().flatten() {
                    eprintln!("skip {}: {e}", theme.id);
                }
                missing += 1;
                continue;
            }
        };
        let tiles = if theme.ships { &mut ships } else { &mut preview };
        let fonts = Fonts { bar: &bar, small: &small };
        for inverted in [false, true] {
            let s = screen::sample(inverted, HELD);
            let mut layout = None;
            let m = render(|m| layout = Some(screen::draw(m, &s, &fonts).unwrap()));
            let variant = if inverted { "inverted" } else { "normal" };
            let big = save_pair(&out, &format!("{}-{variant}", theme.id), &m)?;
            let l = layout.unwrap();
            println!(
                "{}-{variant}: bar {} px, history from y {}, sidebar x {} ({} lines), keys {:?}{}{}",
                theme.id,
                l.bar_h,
                l.hist_top,
                l.sidebar_x,
                l.sidebar_lines,
                l.shapes,
                if l.keys_fit { "" } else { " (TOUCHING: the key area is too short)" },
                if small.fallback_arrows { ", 5x5 built-in arrows" } else { "" }
            );
            let label = if inverted { "inverted bar".into() } else { theme.title.to_string() };
            tiles.push((label, big));
        }
        let held = render(|m| screen::draw_held_styles(m, &small).unwrap());
        let big = save_pair(&out, &format!("{}-held", theme.id), &held)?;
        tiles.push(("held entry: tight, pad, frame, line".into(), big));
    }
    if missing == THEMES.len() {
        return Err("no fonts found; run tools/screen-preview/fetch-fonts.sh first".into());
    }

    let states = render(|m| screen::draw_key_states(m).unwrap());
    let big = save_pair(&out, "key-states", &states)?;
    ships.push(("Key states; sizes 11, 9, 7, 5".into(), big));

    let mut written = Vec::new();
    for (tiles, name) in [(ships, "overview.png"), (preview, "overview-preview-only.png")] {
        if tiles.is_empty() {
            continue;
        }
        let path = out.join(name);
        overview(&tiles, &path)?;
        written.push(path);
    }
    Ok(written)
}

fn main() -> ExitCode {
    match run() {
        Ok(paths) => {
            for p in paths {
                println!("wrote {}", p.display());
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("screen-preview: {e}");
            ExitCode::FAILURE
        }
    }
}
