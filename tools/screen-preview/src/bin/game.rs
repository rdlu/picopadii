//! The game screen (design §6.8.8): the doc images.
//!
//! `cargo run -p screen-preview --bin game -- <out dir>` (`mise run
//! screen-preview:game` writes them to `docs/design/screen-images/`).
//!
//! A game profile gets its own main screen. The game icon (10 × 10 or
//! 8 × 8, 1 bit) is at the left of the bar, in place of `P1`, and the
//! mode at the right. There is no sidebar. The action labels fill a grid
//! of boxes under the bar, in the order of the profile's list ("flow").
//! The pad uses the largest label font whose grid has a box for every
//! label. A pressed action shows its box inverted.
//!
//! padii-screen draws everything ([`render_game`]) and checks the
//! profile; its tests check that no box touches another box, the bar
//! or the history.

#[path = "../image.rs"]
#[allow(dead_code, reason = "the tool uses part of the image helpers")]
mod image;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use embedded_graphics::mono_font::{MonoTextStyle, ascii::FONT_7X13_BOLD};
use embedded_graphics::prelude::*;
use embedded_graphics::text::{Baseline, Text};
use padii_boards::Platform;
use padii_boards::haute42_cosmox::{BOARD, S16};
use padii_core::{Buttons, Dpad};
use padii_screen::game::{ICON_LARGE_BYTES, ICON_SMALL_BYTES};
use padii_screen::themes::{self, Theme};
use padii_screen::{
    Action, GameData, GameFrame, GameIcon, HEIGHT, History, InputSet, Names, Place, WIDTH, game_grid, place,
    render_game,
};

use image::{LABEL, Mono, PAGE, Rgb};

const SCALE: u32 = 4;

/// One example game profile.
struct Example {
    id: &'static str,
    name: &'static str,
    /// 8 rows of 8 pixels: an original glyph, not the game's art.
    icon: [&'static str; 8],
    /// The same, 10 rows of 10 pixels.
    icon10: [&'static str; 10],
    /// In flow order: (short label, long label).
    actions: &'static [(&'static str, &'static str)],
    /// The short labels pressed in the "pressed" frame.
    pressed: &'static [&'static str],
}

const EXAMPLES: [Example; 4] = [
    Example {
        id: "hollow-knight",
        name: "Hollow Knight",
        // A mask with two eye holes.
        icon: [".######.", "########", "##.##.##", "#..##..#", "########", ".##..##.", "..####..", "...##..."],
        icon10: [
            "..######..",
            ".########.",
            "##########",
            "##..##..##",
            "#...##...#",
            "##########",
            ".###..###.",
            "..######..",
            "...####...",
            "....##....",
        ],
        actions: &[
            ("JUMP", "Jump"),
            ("ATK", "Attack"),
            ("DASH", "Dash"),
            ("FOCS", "Focus / Cast"),
            ("CAST", "Quick Cast"),
            ("SDSH", "Super Dash"),
            ("DRM", "Dream Nail"),
        ],
        pressed: &["JUMP", "ATK"],
    },
    Example {
        id: "silksong",
        name: "Silksong",
        // A harpoon needle over a wave (the Sea of Sorrow expansion).
        icon: [".....###", ".....#.#", "....##..", "#..##...", "#.##....", "###.....", "##...##.", "..###..#"],
        icon10: [
            ".......###",
            ".......#.#",
            "......###.",
            ".....##...",
            "....##....",
            ".#.##.....",
            ".###......",
            ".####.....",
            "##....##..",
            "..####..##",
        ],
        actions: &[
            ("JUMP", "Jump"),
            ("ATK", "Attack"),
            ("DASH", "Dash / Sprint"),
            ("BIND", "Bind"),
            ("TOOL", "Tool/Silk Skill"),
            ("HARP", "Harpoon"),
            ("NDLN", "Needolin"),
        ],
        pressed: &["JUMP", "ATK"],
    },
    Example {
        id: "sf6",
        name: "Street Fighter 6",
        // A fist.
        icon: [".######.", "#.#.#.##", "#.#.#.##", "########", "########", ".#######", "..#####.", "..#####."],
        icon10: [
            "..######..",
            ".#.#.#.###",
            ".#.#.#.###",
            "##.#.#.###",
            "##########",
            "##########",
            ".#########",
            "..#######.",
            "..######..",
            "..######..",
        ],
        // Classic controls: the punches, then Drive Impact (HP+HK); the
        // kicks, then Drive Parry (MP+MK). Two rows of four.
        actions: &[
            ("LP", "Light Punch"),
            ("MP", "Medium Punch"),
            ("HP", "Heavy Punch"),
            ("DI", "Drive Impact"),
            ("LK", "Light Kick"),
            ("MK", "Medium Kick"),
            ("HK", "Heavy Kick"),
            ("PARR", "Drive Parry"),
        ],
        pressed: &["LP", "LK"],
    },
    Example {
        id: "celeste",
        name: "Celeste",
        // A strawberry.
        icon: [".#.##.#.", "..####..", "........", "########", "#.###.##", ".######.", "..##.#..", "...##..."],
        icon10: [
            ".#.#..#.#.",
            "..######..",
            "..........",
            ".########.",
            "##.###.###",
            "##########",
            ".###.####.",
            "..######..",
            "...####...",
            "....##....",
        ],
        actions: &[("JUMP", "Jump"), ("DASH", "Dash"), ("GRAB", "Grab"), ("TALK", "Talk")],
        pressed: &["JUMP", "DASH"],
    },
];

// ---------------------------------------------------------------- the screen

fn history() -> History {
    let mut h = History::default();
    for (t, d, b) in
        [(0, Dpad::DOWN, Buttons::NONE), (100, Dpad::NONE, Buttons::SOUTH), (150, Dpad::NONE, Buttons::NONE)]
    {
        h.update(t, d, b);
    }
    h
}

/// An icon from its rows (`#` lit) to the SSD1306 page layout.
fn icon_bytes<const N: usize>(rows: &[&str]) -> [u8; N] {
    let side = rows.len();
    let mut out = [0u8; N];
    for (y, row) in rows.iter().enumerate() {
        for (x, c) in row.bytes().enumerate() {
            if c == b'#' {
                out[y / 8 * side + x] |= 1 << (y % 8);
            }
        }
    }
    out
}

/// The actions of `ex`: the input of each one is its index in the list.
fn actions(ex: &Example) -> Vec<Action<'static>> {
    (0u8..)
        .zip(ex.actions)
        .map(|(i, (short, long))| Action { input: Some(i), place: Place::Flow, short, long })
        .collect()
}

/// Draws the game screen of `ex` with padii-screen (its checks included).
fn draw(theme: Theme, ex: &Example, pressed: bool) -> Result<Mono, String> {
    let large: [u8; ICON_LARGE_BYTES] = icon_bytes(&ex.icon10);
    let small: [u8; ICON_SMALL_BYTES] = icon_bytes(&ex.icon);
    let actions = actions(ex);
    let data = GameData {
        name: ex.name,
        icon: GameIcon { large: Some(&large), small: Some(&small) },
        font: None,
        actions: &actions,
    };
    let mut down = InputSet::EMPTY;
    for (i, (short, _)) in (0u8..).zip(ex.actions) {
        if pressed && ex.pressed.contains(short) {
            down.insert(i);
        }
    }
    let h = history();
    let frame = GameFrame { mode: "Xbox", pressed: &down, history: &h, name_ms: 0 };
    let names = Names::Platform(Platform::Xbox);
    let fb = render_game(&BOARD, &S16, theme, names, &data, &frame).map_err(|e| format!("{}: {e:?}", ex.name))?;
    let mut m = Mono::new(WIDTH as u32, HEIGHT as u32);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            m.px[(y * WIDTH + x) as usize] = fb.get(x, y);
        }
    }
    Ok(m)
}

// ---------------------------------------------------------------- output

/// Labelled ×4 images in rows of `cols`.
fn overview(tiles: &[(String, Rgb)], cols: u32, path: &Path) -> Result<(), String> {
    let (tw, th) = (WIDTH as u32 * SCALE, HEIGHT as u32 * SCALE);
    let (pad, label_h) = (24u32, 24u32);
    let rows = tiles.len().div_ceil(cols as usize) as u32;
    let mut ov = Rgb::new(cols * tw + (cols + 1) * pad, rows * (th + label_h + pad) + pad, PAGE);
    let style = MonoTextStyle::new(&FONT_7X13_BOLD, LABEL);
    for (i, (name, img)) in tiles.iter().enumerate() {
        let (col, row) = (i as u32 % cols, i as u32 / cols);
        let (x, y) = (pad + col * (tw + pad), pad + row * (th + label_h + pad));
        Text::with_baseline(name, Point::new(x as i32, y as i32), style, Baseline::Top).draw(&mut ov).expect("text");
        ov.blit(img, Point::new(x as i32, (y + label_h) as i32));
    }
    ov.save(path)
}

fn run(out: &Path) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let modern_b = themes::by_id("modern-b").ok_or("no Modern B theme")?;
    let mut games = Vec::new();
    for ex in &EXAMPLES {
        let placed = place(None, &actions(ex)).map_err(|e| format!("{}: {e:?}", ex.name))?;
        let (font, g) = (placed.font, game_grid(placed.font));
        println!(
            "{}: {} actions, {} grid {}x{}, box {}x{} px",
            ex.name,
            ex.actions.len(),
            font.name(),
            g.cols,
            g.rows,
            g.cell_w,
            g.cell_h
        );
        for (short, long) in ex.actions {
            println!("  {short:<4}  {long}");
        }
        // Draw every theme, both bars, both states (padii-screen's tests check them).
        for theme in themes::THEMES {
            for inverted in [false, true] {
                for pressed in [false, true] {
                    draw(Theme { inverted_bar: inverted, ..**theme }, ex, pressed)
                        .map_err(|e| format!("{} {}: {e}", ex.name, theme.id))?;
                }
            }
        }
        let idle = draw(*modern_b, ex, false)?;
        let down = draw(*modern_b, ex, true)?;
        games.push((format!("{}: {}", ex.name, font.font().name), Rgb::scaled(&idle, SCALE)));
        games.push((format!("pressed: {}", ex.pressed.join(" + ")), Rgb::scaled(&down, SCALE)));
        if ex.id == "silksong" || ex.id == "sf6" {
            Rgb::scaled(&down, SCALE).save(&out.join(format!("game-screen-{}-x4.png", ex.id)))?;
        }
    }
    overview(&games, 2, &out.join("game-screen-games.png"))?;

    // One game in every theme, pressed.
    let ex = &EXAMPLES[1];
    let mut tiles = Vec::new();
    for theme in themes::THEMES {
        let m = draw(**theme, ex, true)?;
        tiles.push((theme.name.to_string(), Rgb::scaled(&m, SCALE)));
    }
    overview(&tiles, 2, &out.join("game-screen-themes.png"))?;
    Ok(())
}

fn main() -> ExitCode {
    let out: PathBuf =
        std::env::args().nth(1).map_or_else(|| PathBuf::from("target/screen-preview/game"), PathBuf::from);
    match run(&out) {
        Ok(()) => {
            println!("{}", out.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("game: {e}");
            ExitCode::FAILURE
        }
    }
}
