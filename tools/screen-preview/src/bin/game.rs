//! The game screen (design §6.8.8, approved, not built): the doc images.
//!
//! `cargo run -p screen-preview --bin game -- <out dir>` (`mise run
//! screen-preview:game` writes them to `docs/design/screen-images/`).
//!
//! A game profile gets its own main screen. The game icon (10 × 10 or
//! 8 × 8, 1 bit)
//! is at the left of the bar, in place of `P1`, and the mode at the
//! right. There is no sidebar. The action labels fill a grid of cells
//! under the bar, in the order of the profile's list ("flow"). The pad
//! uses the largest label font whose grid has a cell for every label.
//! A pressed action shows its cell inverted.
//!
//! This is a preview: pad-screen does not draw the game screen yet. The
//! tool draws the bar, the history and the fonts with pad-screen, and
//! the rest here. It checks each frame: no two cells, and no cell and
//! the bar or the history, touch.

#[path = "../image.rs"]
#[allow(dead_code, reason = "the tool uses part of the image helpers")]
mod image;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use embedded_graphics::mono_font::{MonoTextStyle, ascii::FONT_7X13_BOLD};
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;
use embedded_graphics::text::{Baseline, Text};
use pad_boards::Platform;
use pad_boards::haute42_cosmox::{BOARD, S16};
use pad_core::{Buttons, Dpad, DpadMode, SocdMode};
use pad_screen::themes::{self, Theme};
use pad_screen::{Font, HEIGHT, History, Led, MainScreen, Names, View, WIDTH, fonts};

use image::{LABEL, Mono, PAGE, Rgb};

const SCALE: u32 = 4;
/// The most characters of a short label.
const LABEL_MAX: i32 = 4;
/// The bar icon's sides: the large one where the bar has room for it
/// and a row above and below, else the small one.
const ICON_LARGE: i32 = 10;
const ICON_SMALL: i32 = 8;
/// The pixels between the icon and the name, and between the name and the mode.
const ICON_GAP: i32 = 3;
const MODE_GAP: i32 = 6;

/// The label fonts, from small to large: the same in every theme.
fn label_fonts() -> [&'static Font; 3] {
    [&fonts::tiny8::FONT, &fonts::spleen_5x8::FONT, &fonts::cozette::FONT]
}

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
        // A needle with its eye at the top right.
        icon: ["......##", ".....#.#", "....###.", "...###..", "..###...", ".###....", "###.....", "#......."],
        icon10: [
            "........##",
            ".......#.#",
            "......#.##",
            ".....###..",
            "....###...",
            "...###....",
            "..###.....",
            ".###......",
            "###.......",
            "#.........",
        ],
        actions: &[
            ("JUMP", "Jump"),
            ("ATK", "Attack"),
            ("DASH", "Dash / Sprint"),
            ("BIND", "Bind"),
            ("TOOL", "Tool / Silk Skill"),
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

// ---------------------------------------------------------------- pixels

fn new_mono() -> Mono {
    Mono::new(WIDTH as u32, HEIGHT as u32)
}

fn set_px(m: &mut Mono, x: i32, y: i32, on: bool) {
    if (0..WIDTH).contains(&x) && (0..HEIGHT).contains(&y) {
        m.px[(y * WIDTH + x) as usize] = on;
    }
}

fn lit(m: &Mono) -> Vec<Point> {
    (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| Point::new(x, y)))
        .filter(|p| m.px[(p.y * WIDTH + p.x) as usize])
        .collect()
}

/// The dark pixels between two sets of pixels: 0 when they touch, -1
/// when they overlap.
fn gap(a: &[Point], b: &[Point]) -> i32 {
    a.iter().flat_map(|p| b.iter().map(move |q| (p.x - q.x).abs().max((p.y - q.y).abs()) - 1)).min().unwrap_or(i32::MAX)
}

// ---------------------------------------------------------------- the screen

/// The game screen of one theme without the labels: the bar (icon,
/// name, mode) and the history. And the free room under the bar.
struct Chrome {
    mono: Mono,
    area: Rectangle,
}

fn history() -> History {
    let mut h = History::default();
    for (t, d, b) in
        [(0, Dpad::DOWN, Buttons::NONE), (100, Dpad::NONE, Buttons::SOUTH), (150, Dpad::NONE, Buttons::NONE)]
    {
        h.update(t, d, b);
    }
    h
}

fn chrome(theme: Theme, ex: &Example) -> Chrome {
    let mode = "Xbox";
    let mut screen = MainScreen::new(&BOARD, &S16, theme, Names::Platform(Platform::Xbox));
    screen.layout.drawn = 0;
    let l = screen.layout.clone();
    let h = history();
    let view = View {
        profile: 1,
        profile_name: "",
        unsaved: false,
        mode,
        pending: false,
        socd: SocdMode::LastWins,
        dpad_mode: DpadMode::Digital,
        led: Led::Level(60),
        pressed: 0,
        turbo: 0,
        history: &h,
    };
    let mut m = new_mono();
    screen.draw(&mut m, &view).expect("infallible");
    // The bar's background, from its right end (no text there); the
    // rows under the bar dark: no sidebar.
    let text_rows = l.bar_h - 1;
    for y in 0..HEIGHT {
        let bg = y < text_rows && m.px[(y * WIDTH + WIDTH - 1) as usize];
        if y < text_rows || (l.bar_h..l.hist_top).contains(&y) {
            (0..WIDTH).for_each(|x| set_px(&mut m, x, y, bg));
        }
    }
    let ink = !theme.inverted_bar;
    let color = if ink { BinaryColor::On } else { BinaryColor::Off };
    // The icon, centred on the bar's rows: no scaling, one of two sizes.
    let large = text_rows - 2 >= ICON_LARGE;
    let (side, rows): (i32, &[&str]) = if large { (ICON_LARGE, &ex.icon10) } else { (ICON_SMALL, &ex.icon) };
    let top = (text_rows - side) / 2;
    for (y, row) in rows.iter().enumerate() {
        for (x, c) in row.bytes().enumerate() {
            if c == b'#' {
                set_px(&mut m, 2 + x as i32, top + y as i32, ink);
            }
        }
    }
    // The mode at the right, in the small font, on the bar's baseline.
    let small = theme.small;
    let (ma, mb) = small.ink_x(mode).unwrap_or((0, 0));
    let mode_x = WIDTH - 2 - (mb - ma);
    small.draw(&mut m, mode, Point::new(mode_x - ma, l.bar_baseline), color).expect("infallible");
    // The name, cut before the mode (a long name scrolls on the pad).
    let name_x = 2 + side + ICON_GAP;
    let cut = mode_x - MODE_GAP;
    let mut name = new_mono();
    theme.bar.draw(&mut name, ex.name, Point::new(name_x, l.bar_baseline), BinaryColor::On).expect("infallible");
    for p in lit(&name).into_iter().filter(|p| p.x < cut && p.y < text_rows) {
        set_px(&mut m, p.x, p.y, ink);
    }
    // One dark row under the bar's rule, one above the history's.
    let area = Rectangle::new(Point::new(0, l.bar_h + 1), Size::new(WIDTH as u32, (l.hist_top - l.bar_h - 2) as u32));
    Chrome { mono: m, area }
}

// ---------------------------------------------------------------- the grid

/// The label grid of one font: its cells and how many fit.
#[derive(Clone, Copy, Debug)]
struct Grid {
    cell_w: i32,
    cell_h: i32,
    cols: i32,
    rows: i32,
}

/// A cell: the ink of [`LABEL_MAX`] characters (capitals and digits),
/// 1 px of the pressed box on each side, and a 1 px gap after it.
fn cell(font: &Font) -> (i32, i32) {
    let glyphs = ('A'..='Z').chain('0'..='9').map(|c| font.glyph(c).glyph).filter(|g| g.width() > 0);
    let advance = font.glyph('M').glyph.advance as i32;
    let left = glyphs.clone().map(|g| g.x_off as i32).min().unwrap_or(0);
    let right = glyphs.clone().map(|g| g.x_off as i32 + g.width() as i32).max().unwrap_or(0);
    let up = glyphs.clone().map(|g| g.y_off as i32 + g.height() as i32).max().unwrap_or(0);
    let down = glyphs.map(|g| -(g.y_off as i32)).max().unwrap_or(0).max(0);
    ((LABEL_MAX - 1) * advance + right - left + 3, up + down + 3)
}

/// The grid of `font` that fits in every theme: the same cells
/// everywhere, so one profile looks the same in each theme.
fn grid(font: &Font, ex: &Example) -> Grid {
    let (cell_w, cell_h) = cell(font);
    let (w, h) = themes::THEMES
        .iter()
        .map(|t| chrome(**t, ex).area.size)
        .fold((i32::MAX, i32::MAX), |(w, h), s| (w.min(s.width as i32), h.min(s.height as i32)));
    // The last cell of a row or a column needs no gap.
    Grid { cell_w, cell_h, cols: (w + 1) / cell_w, rows: (h + 1) / cell_h }
}

/// The flow rule: the largest label font whose grid has a cell for each action.
fn flow(ex: &Example) -> Option<(&'static Font, Grid)> {
    let n = ex.actions.len() as i32;
    label_fonts().into_iter().rev().map(|f| (f, grid(f, ex))).find(|(_, g)| g.cols * g.rows >= n)
}

/// Draws the game screen of `ex`; an error when a label is too wide for
/// its cell, or when a cell touches another cell, the bar or the history.
fn draw(theme: Theme, ex: &Example, font: &Font, g: Grid, pressed: bool) -> Result<Mono, String> {
    let c = chrome(theme, ex);
    let mut m = Mono { width: c.mono.width, height: c.mono.height, px: c.mono.px.clone() };
    let n = ex.actions.len() as i32;
    // The cells in use, in flow order, centred in the free room.
    let (cols, rows) = (n.min(g.cols), (n + g.cols - 1) / g.cols);
    let a = c.area;
    let x0 = a.top_left.x + (a.size.width as i32 + 1 - cols * g.cell_w) / 2;
    let y0 = a.top_left.y + (a.size.height as i32 + 1 - rows * g.cell_h) / 2;
    let (box_w, box_h) = (g.cell_w - 1, g.cell_h - 1);
    let mut boxes: Vec<Vec<Point>> = Vec::new();
    for (i, (short, _)) in ex.actions.iter().enumerate() {
        let (col, row) = (i as i32 % g.cols, i as i32 / g.cols);
        let (x, y) = (x0 + col * g.cell_w, y0 + row * g.cell_h);
        let corner = |px: i32, py: i32| (px == 0 || px == box_w - 1) && (py == 0 || py == box_h - 1);
        let cell_box: Vec<Point> = (0..box_h)
            .flat_map(|py| (0..box_w).map(move |px| (px, py)))
            .filter(|&(px, py)| !corner(px, py))
            .map(|(px, py)| Point::new(x + px, y + py))
            .collect();
        let down = pressed && ex.pressed.contains(short);
        if down {
            cell_box.iter().for_each(|p| set_px(&mut m, p.x, p.y, true));
        }
        let (up, below) = font.ink(short);
        let (ia, ib) = font.ink_x(short).unwrap_or((0, 0));
        if ib - ia > box_w - 2 {
            return Err(format!("{short} is too wide for a {} cell", font.name));
        }
        let pen = Point::new(x + (box_w - (ib - ia)) / 2 - ia, y + (box_h - (up + below)) / 2 + up);
        let color = if down { BinaryColor::Off } else { BinaryColor::On };
        font.draw(&mut m, short, pen, color).expect("infallible");
        boxes.push(cell_box);
    }
    let fixed = lit(&c.mono);
    for (i, b) in boxes.iter().enumerate() {
        let touch = boxes[i + 1..].iter().any(|o| gap(b, o) < 1) || gap(b, &fixed) < 1;
        if touch {
            return Err(format!("{}: a cell touches", ex.actions[i].0));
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
        let (font, g) = flow(ex).ok_or_else(|| format!("{}: the actions do not fit", ex.name))?;
        println!(
            "{}: {} actions, {} grid {}x{}, cell {}x{} px",
            ex.name,
            ex.actions.len(),
            font.name,
            g.cols,
            g.rows,
            g.cell_w,
            g.cell_h
        );
        for (short, long) in ex.actions {
            println!("  {short:<4}  {long}");
        }
        // Check every theme, both bars, both states.
        for theme in themes::THEMES {
            for inverted in [false, true] {
                for pressed in [false, true] {
                    draw(Theme { inverted_bar: inverted, ..**theme }, ex, font, g, pressed)
                        .map_err(|e| format!("{} {}: {e}", ex.name, theme.id))?;
                }
            }
        }
        let idle = draw(*modern_b, ex, font, g, false)?;
        let down = draw(*modern_b, ex, font, g, true)?;
        games.push((format!("{}: {}", ex.name, font.name), Rgb::scaled(&idle, SCALE)));
        games.push((format!("pressed: {}", ex.pressed.join(" + ")), Rgb::scaled(&down, SCALE)));
        if ex.id == "silksong" || ex.id == "sf6" {
            Rgb::scaled(&down, SCALE).save(&out.join(format!("game-screen-{}-x4.png", ex.id)))?;
        }
    }
    overview(&games, 2, &out.join("game-screen-games.png"))?;

    // One game in every theme, pressed.
    let ex = &EXAMPLES[1];
    let (font, g) = flow(ex).ok_or("Silksong does not fit")?;
    let mut tiles = Vec::new();
    for theme in themes::THEMES {
        let m = draw(**theme, ex, font, g, true)?;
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
