//! Mockups of the OLED main screen (§6.8.1) in the §6.8.2 themes.
//!
//! `cargo run -p screen-preview` draws through `pad-screen`, the same code
//! and font tables as the firmware, and writes PNG files to
//! `target/screen-preview/`: per theme and bar variant one at 1:1 and one
//! at ×4 with an OLED-like pixel grid, per theme a sheet of the ways to
//! mark a held history entry, per theme the icon sidebar
//! (`<theme>-icons`), per theme the history names of each platform
//! (`<theme>-names`), a key-states sheet, and three overviews:
//! `overview.png` with the themes that ship, `overview-icons.png` with
//! their icon sidebars, and `overview-preview-only.png` with the rest;
//! for the system layer (M2 part E), `overview-system.png` (the
//! which-key pages on the S16 and the S13), `overview-system-pages.png`
//! (the message banner, the unsaved-changes prompt, the menu's list)
//! and `overview-status.png` (the unsaved icon and the pending-mode
//! mark); for the menu (M2 part G), `overview-menu.png` (the list, the
//! theme picker, the LEDs entry) and `overview-menu-pages.png` (the
//! default mode, the BOOTSEL confirmation, the list with an inverted
//! bar). The shipping themes need no
//! downloads; the preview-only ones read their BDF fonts (made by
//! `tools/screen-preview/fetch-fonts.sh`) at run time and are skipped
//! without them.

mod image;
mod screen;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use embedded_graphics::mono_font::{MonoTextStyle, ascii::FONT_7X13_BOLD};
use embedded_graphics::prelude::*;
use embedded_graphics::text::{Baseline, Text};
use pad_boards::Platform;
use pad_boards::haute42_cosmox::{BOARD, S13, S16};
use pad_screen::bdf::BdfFont;
use pad_screen::themes::{self, Theme};
use pad_screen::{Font, HEIGHT, Layout, MainScreen, Names, ShapeKind, SidebarStyle, WIDTH};

use image::{LABEL, Mono, PAGE, Rgb};

/// A theme whose fonts may not ship (FONTS.md): drawn from BDF files.
struct PreviewOnly {
    id: &'static str,
    title: &'static str,
    /// A BDF file, or the shipped font of that name.
    bar: &'static str,
    small: &'static str,
}

const PREVIEW_ONLY: [PreviewOnly; 2] = [
    PreviewOnly {
        id: "mac-original",
        title: "iPod / Mac: ChiKareGo2 + FindersKeepers",
        bar: "chikarego2.bdf",
        small: "finderskeepers.bdf",
    },
    PreviewOnly {
        id: "commodore-petme",
        title: "Commodore: Pet Me 64 + Pet Me (PET)",
        bar: "petme64.bdf",
        small: "petme.bdf",
    },
];

const SCALE: u32 = 4;
/// The mockups name the actions for the Xbox (the XInput mode).
const XBOX: Names = Names::Platform(Platform::Xbox);
const COLUMNS: u32 = 3;

fn load(dir: &Path, file: &str) -> Result<&'static Font, String> {
    let path = dir.join(file);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    BdfFont::parse(file, &text)?.leak(file, true)
}

/// What the log says about the key shapes when they are not all at their size.
fn keys_note(l: &Layout) -> &'static str {
    match (l.keys_fit, l.shapes) {
        (false, _) => " (TOUCHING: the key area is too short)",
        (true, ShapeKind::CompactNoJumbo) => " (jumbo keys drawn large: no room)",
        _ => "",
    }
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

/// One row of three tiles: the main screen with a normal and with an
/// inverted bar, and the held-entry sheet.
fn theme_tiles(out: &Path, theme: Theme, tiles: &mut Vec<(String, Rgb)>) -> Result<(), String> {
    for inverted in [false, true] {
        let s = MainScreen::new(&BOARD, &S16, Theme { inverted_bar: inverted, ..theme }, XBOX);
        let history = screen::history();
        let m = render(|m| s.draw(m, &screen::view(&s, &history)).unwrap());
        let variant = if inverted { "inverted" } else { "normal" };
        let big = save_pair(out, &format!("{}-{variant}", theme.id), &m)?;
        let l = &s.layout;
        println!(
            "{}-{variant}: bar {} px, history from y {}, sidebar x {} ({} lines), keys {:?}{}{}",
            theme.id,
            l.bar_h,
            l.hist_top,
            l.sidebar_x,
            l.sidebar_lines,
            l.shapes,
            keys_note(l),
            if theme.small.has_arrows() { "" } else { ", 5x5 built-in arrows" }
        );
        let label = if inverted { "inverted bar".into() } else { theme.name.to_string() };
        tiles.push((label, big));
    }
    let s = MainScreen::new(&BOARD, &S16, theme, XBOX);
    let history = screen::history();
    let held = render(|m| screen::draw_held_styles(m, &s, &history).unwrap());
    let big = save_pair(out, &format!("{}-held", theme.id), &held)?;
    tiles.push(("held entry: tight, pad, frame, line".into(), big));
    let names = render(|m| screen::draw_names(m, theme).unwrap());
    save_pair(out, &format!("{}-names", theme.id), &names)?;
    Ok(())
}

fn run() -> Result<Vec<PathBuf>, String> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fonts_dir = here.join("fonts/bdf");
    let out = here.ancestors().nth(2).unwrap_or(here).join("target/screen-preview");
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;

    let mut ships = Vec::new();
    for theme in themes::THEMES {
        theme_tiles(&out, **theme, &mut ships)?;
    }
    let states = render(|m| screen::draw_key_states(m).unwrap());
    let big = save_pair(&out, "key-states", &states)?;
    ships.push(("Key states; sizes 11, 9, 7, 5".into(), big));

    // The icon sidebar in every theme.
    let mut icons = Vec::new();
    for theme in themes::THEMES {
        let theme = Theme { sidebar: SidebarStyle::Icons, ..**theme };
        let s = MainScreen::new(&BOARD, &S16, theme, XBOX);
        let history = screen::history();
        let m = render(|m| s.draw(m, &screen::view(&s, &history)).unwrap());
        let big = save_pair(&out, &format!("{}-icons", theme.id), &m)?;
        let l = &s.layout;
        println!(
            "{}-icons: text {:?}, sidebar x {} ({} lines), keys {:?}{}",
            theme.id,
            l.icon_text,
            l.sidebar_x,
            l.sidebar_lines,
            l.shapes,
            keys_note(l)
        );
        icons.push((format!("{}, icon sidebar", theme.id), big));
    }

    // The system layer (M2 part E): the which-key pages, the other pages,
    // and the status marks on the main screen.
    let (mut system, mut pages, mut status) = (Vec::new(), Vec::new(), Vec::new());
    for theme in themes::THEMES {
        let theme = **theme;
        let mut fonts = Vec::new();
        for (name, model, page, marked) in [
            ("keys", &S16, &screen::KEYS_PAGE[..], &["b3"][..]),
            ("picker", &S16, &screen::PICKER_PAGE[..], &["b2"][..]),
            ("keys-s13", &S13, &screen::KEYS_PAGE[..], &["b3"][..]),
        ] {
            let mut font = "";
            let m = render(|m| font = screen::draw_which_key(m, model, theme, page, marked).unwrap());
            fonts.push(font);
            let big = save_pair(&out, &format!("{}-layer-{name}", theme.id), &m)?;
            let label = match name {
                "keys" => format!("{}: system layer, S16", theme.id),
                "picker" => "input mode picker, S16".into(),
                _ => "system layer, S13".into(),
            };
            system.push((label, big));
        }
        println!("{}-layer: labels in {}", theme.id, fonts.join(", "));
        let s = MainScreen::new(&BOARD, &S16, theme, XBOX);
        let history = screen::history();
        for (name, m) in [
            ("banner", render(|m| screen::draw_banner(m, &s, &history).unwrap())),
            ("prompt", render(|m| screen::draw_prompt(m, theme).unwrap())),
            ("menu", render(|m| screen::draw_menu(m, theme, 0, false).unwrap())),
        ] {
            let big = save_pair(&out, &format!("{}-layer-{name}", theme.id), &m)?;
            let label = match name {
                "banner" => format!("{}: after a cycle key", theme.id),
                "prompt" => "switch with unsaved changes".into(),
                _ => "the menu (A1)".into(),
            };
            pages.push((label, big));
        }
        for (name, inverted, sidebar) in [
            ("status", false, SidebarStyle::Text),
            ("status-inverted", true, SidebarStyle::Text),
            ("status-icons", theme.inverted_bar, SidebarStyle::Icons),
        ] {
            let s = MainScreen::new(&BOARD, &S16, Theme { inverted_bar: inverted, sidebar, ..theme }, XBOX);
            let m = render(|m| s.draw(m, &screen::status_view(&s, &history)).unwrap());
            let big = save_pair(&out, &format!("{}-{name}", theme.id), &m)?;
            let label = match name {
                "status" => format!("{}: unsaved, mode pending", theme.id),
                "status-inverted" => "inverted bar".into(),
                _ => "icon sidebar".into(),
            };
            status.push((label, big));
        }
    }

    // The menu (M2 part G): the list, and each entry with its picker line.
    let (mut menu, mut menu_pages) = (Vec::new(), Vec::new());
    for (at, theme) in themes::THEMES.iter().enumerate() {
        let theme = **theme;
        let s = MainScreen::new(&BOARD, &S16, theme, XBOX);
        let history = screen::history();
        let n = themes::THEMES.len();
        let inverted = Theme { inverted_bar: !theme.inverted_bar, ..theme };
        for (name, m, label) in [
            (
                "menu-list",
                render(|m| screen::draw_menu(m, theme, 1, true).unwrap()),
                format!("{}: menu, unsaved", theme.id),
            ),
            (
                "menu-theme",
                render(|m| screen::draw_menu_theme(m, &s, &history, at, n).unwrap()),
                "Theme: the live preview".into(),
            ),
            ("menu-leds", render(|m| screen::draw_menu_leds(m, &s, &history).unwrap()), "LEDs: two axes".into()),
        ] {
            let big = save_pair(&out, &format!("{}-{name}", theme.id), &m)?;
            menu.push((label, big));
        }
        for (name, m, label) in [
            ("menu-mode", render(|m| screen::draw_menu_mode(m, theme).unwrap()), format!("{}: default mode", theme.id)),
            ("menu-bootsel", render(|m| screen::draw_menu_bootsel(m, theme).unwrap()), "BOOTSEL, A1 held 1 s".into()),
            (
                "menu-list-inverted",
                render(|m| screen::draw_menu(m, inverted, 3, false).unwrap()),
                format!("list, bar {}", if inverted.inverted_bar { "inverted" } else { "normal" }),
            ),
        ] {
            let big = save_pair(&out, &format!("{}-{name}", theme.id), &m)?;
            menu_pages.push((label, big));
        }
    }

    let mut preview = Vec::new();
    for p in &PREVIEW_ONLY {
        let (bar, small) = match (load(&fonts_dir, p.bar), load(&fonts_dir, p.small)) {
            (Ok(b), Ok(s)) => (b, s),
            (b, s) => {
                for e in [b.err(), s.err()].into_iter().flatten() {
                    eprintln!("skip {}: {e} (run `mise run screen-preview:fonts`)", p.id);
                }
                continue;
            }
        };
        let base = themes::default_theme().ok_or("no theme in this build")?;
        let theme = Theme { id: p.id, short: p.id, name: p.title, bar, small, ..*base };
        theme_tiles(&out, theme, &mut preview)?;
    }

    let mut written = Vec::new();
    for (tiles, name) in [
        (ships, "overview.png"),
        (icons, "overview-icons.png"),
        (preview, "overview-preview-only.png"),
        (system, "overview-system.png"),
        (pages, "overview-system-pages.png"),
        (status, "overview-status.png"),
        (menu, "overview-menu.png"),
        (menu_pages, "overview-menu-pages.png"),
    ] {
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
