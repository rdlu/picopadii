//! Mockups of the OLED main screen (§6.8.1) in the §6.8.2 themes.
//!
//! `cargo run -p screen-preview` draws through `padii-screen`, the same code
//! and font tables as the firmware, and writes PNG files to
//! `target/screen-preview/`: per theme and bar variant one at 1:1 and one
//! at ×4 with an OLED-like pixel grid, per theme a sheet of the ways to
//! mark a held history entry, per theme the icon sidebar
//! (`<theme>-icons`), per theme the history names of each platform
//! (`<theme>-names`), a key-states sheet, and three overviews:
//! `overview.png` with the themes that ship, `overview-icons.png` with
//! their icon sidebars, and `overview-preview-only.png` with the rest;
//! for the Fn key's layers (M2 part E), `overview-system.png` (the pad
//! layer's which-key page on the S16 and the S13, the mode picker),
//! `overview-system-pages.png` (the message banner, the unsaved-changes
//! prompt, the variant layer and the Variant page) and `overview-status.png`
//! (the unsaved icon and the pending-mode mark); for the menu (M2 part
//! G), `overview-menu.png` (each page with the theme's own bar: the
//! list, the Theme page, the default mode list, the LEDs page with each
//! row selected, the Maintenance submenu, BOOTSEL, the factory reset),
//! `overview-menu-pages.png` (the same with the
//! other bar), `overview-menu-s13.png` (the list of a model with no
//! Fn key, with the layers: it scrolls), `overview-menu-theme.png`
//! (round 11: the Theme page of each theme, each row selected, both
//! bars, both sidebar styles; it does not depend on the model) and
//! `overview-menu-stats.png` and `overview-menu-credits.png`
//! (2026-11-10: the Stats page of each theme at the top, Device, Memory
//! (2026-11-13), Now and the end; the Credits page at the top with the
//! fonts, Code and the end; one About page before, 2026-11-03),
//! `overview-crash.png`
//! (2026-11-04: the crash page at boot of each theme, a stall and a hard
//! fault),
//! `overview-turbo-zen.png` (round 12: the main screen with turbo marks
//! and, since round 13, the turbo counts in the history, with each bar
//! and the icon sidebar, and the zen screen). Round 13 also adds the
//! quick settings with the other bar (`<theme>-layer-keys-otherbar`),
//! the D-pad and Turbo pages (`<theme>-menu-dpad`, `<theme>-menu-turbo`),
//! and draws every menu page with its icon and the unsaved floppy; round
//! 15 the Turbo page with its Hold row selected (`<theme>-menu-turbo-hold`)
//! and the Zen page with each row selected (`<theme>-menu-zen`,
//! `<theme>-menu-zen-tap`); the quick settings show ZEN on R3. M4 part F
//! (2026-11-03): `overview-c16-s.png`, the C16-S (four pill keys) in
//! each theme, with `pill-states`; `--model <id>` draws only that
//! overview for any model of any board (`--model list` names them). 2026-10-29
//! (owner): the LEDs page at 15 % with the dim warning
//! (`<theme>-menu-leds-dim`), the brightness banner with it
//! (`<theme>-layer-banner-dim`), the Rumble page with each row selected
//! (`<theme>-menu-rumble`, `-rumble-colour`, `-rumble-speed` in HID) and
//! its effect list (`<theme>-menu-list-rumble`). The shipping themes need no
//! downloads; the preview-only ones read their BDF fonts (made by
//! `tools/screen-preview/fetch-fonts.sh`) at run time and are skipped
//! without them. 2026-11-08 (M6 part 3 step 2b): the added controller,
//! `overview-host-mark.png` (the sidebar mark in each state, the
//! banner), `overview-relay.png` (the relay screen) and
//! `overview-controller.png` (the menu's Controller pages). 2026-11-10:
//! `overview-macro.png` and `overview-macro-dots.png`, the macro mark
//! dashed and dotted (`<theme>-macro-<mark>[-dots]`), for the owner to
//! pick.

// The firmware's Credits data: its libraries and thanks.
#[path = "../../../pad-rp/src/about.rs"]
#[allow(dead_code, reason = "the preview shows the lists, not the uptime or the UID")]
mod about;
mod controller;
mod image;
mod screen;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use embedded_graphics::mono_font::{MonoTextStyle, ascii::FONT_7X13_BOLD};
use embedded_graphics::prelude::*;
use embedded_graphics::text::{Baseline, Text};
use padii_boards::haute42_cosmox::{BOARD, S13, S16};
use padii_boards::{Board, Model, Platform};
use padii_screen::bdf::BdfFont;
use padii_screen::themes::{self, Theme};
use padii_screen::{Dash, Font, HEIGHT, HeldMark, Layout, MainScreen, Names, ShapeKind, SidebarStyle, WIDTH};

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
fn keys_note(l: &Layout) -> String {
    let note = match (l.keys_fit, l.shapes) {
        (false, _) => " (TOUCHING: the key area is too short)",
        (true, ShapeKind::CompactNoJumbo) => " (jumbo keys drawn large: no room)",
        _ => "",
    };
    match l.pills.trim() {
        0 => note.to_string(),
        n => format!("{note} (pills {} px shorter: no room)", 2 * n),
    }
}

/// The model with this ID, with or without the `haute42-` start.
fn find_model(id: &str) -> Option<(&'static Board, &'static Model)> {
    padii_boards::BOARDS
        .iter()
        .flat_map(|b| b.models.iter().map(move |m| (*b, *m)))
        .find(|(_, m)| m.id == id || m.id.strip_prefix("haute42-") == Some(id))
}

/// One model's main screen in each theme (`overview-<model>.png`): no
/// key pressed, the four key states, and the icon sidebar; with the
/// pill states for a model with pills.
fn model_overview(out: &Path, board: &'static Board, model: &'static Model) -> Result<PathBuf, String> {
    let short = model.id.strip_prefix("haute42-").unwrap_or(model.id);
    let history = screen::history();
    let mut tiles = Vec::new();
    for theme in themes::THEMES {
        let theme = **theme;
        let icons = Theme { sidebar: SidebarStyle::Icons, ..theme };
        for (name, t, v) in [("keys", theme, 0), ("states", theme, 1), ("icons", icons, 1)] {
            let s = MainScreen::new(board, model, t, XBOX);
            let m = render(|m| s.draw(m, &screen::model_view(&s, &history, v)).unwrap());
            let big = save_pair(out, &format!("{}-{short}-{name}", theme.id), &m)?;
            println!("{}-{short}-{name}: keys {:?}{}", theme.id, s.layout.shapes, keys_note(&s.layout));
            let label = match name {
                "keys" => format!("{}: {}", theme.id, model.name),
                "states" => "pressed, turbo, both".into(),
                _ => "icon sidebar".into(),
            };
            tiles.push((label, big));
        }
    }
    if model.keys.iter().any(|k| matches!(k.shape, padii_boards::Shape::Pill { .. })) {
        let states = render(|m| screen::draw_pill_states(m).unwrap());
        let big = save_pair(out, "pill-states", &states)?;
        tiles.push(("Pill states; width/angle".into(), big));
    }
    let path = out.join(format!("overview-{short}.png"));
    overview(&tiles, &path)?;
    Ok(path)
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

    // `--model <id>`: that model's overview only.
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [] => {}
        [flag, id] if flag == "--model" => {
            let ids = || padii_boards::BOARDS.iter().flat_map(|b| b.models.iter().map(|m| m.id));
            if id == "list" {
                ids().for_each(|id| println!("{id}"));
                return Ok(Vec::new());
            }
            let (board, model) = find_model(id).ok_or_else(|| format!("no model {id} (`--model list`)"))?;
            return Ok(vec![model_overview(&out, board, model)?]);
        }
        _ => return Err("usage: screen-preview [--model <id> | --model list]".into()),
    }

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

    // The Fn key's layers (M2 part E): the which-key pages, the other pages,
    // and the status marks on the main screen.
    let (mut system, mut pages, mut status) = (Vec::new(), Vec::new(), Vec::new());
    for theme in themes::THEMES {
        let theme = **theme;
        let mut fonts = Vec::new();
        let other = Theme { inverted_bar: !theme.inverted_bar, ..theme };
        for (name, model, t, page, marked, title) in [
            ("keys", &S16, theme, &screen::KEYS_PAGE[..], &[][..], "Quick settings"),
            ("keys-otherbar", &S16, other, &screen::KEYS_PAGE[..], &[][..], "Quick settings"),
            ("picker", &S16, theme, &screen::PICKER_PAGE[..], &["b2"][..], "Input mode"),
            ("keys-s13", &S13, theme, &screen::KEYS_PAGE[..], &[][..], "Quick settings"),
            ("profiles", &S16, theme, &screen::PROFILES_PAGE[..], &["b3"][..], "Profiles"),
            ("profiles-otherbar", &S16, other, &screen::PROFILES_PAGE[..], &["b3"][..], "Profiles"),
            ("profiles-s13", &S13, theme, &screen::PROFILES_PAGE[..], &["b3"][..], "Profiles"),
        ] {
            let mut font = ("", "");
            let m = render(|m| font = screen::draw_which_key(m, model, t, page, marked, title, None).unwrap());
            fonts.push(format!("{} (bar {})", font.1, font.0));
            let big = save_pair(&out, &format!("{}-layer-{name}", theme.id), &m)?;
            let label = match name {
                "keys" => format!("{}: Fn + Start, quick settings, S16", theme.id),
                "picker" => "input mode picker, S16".into(),
                "profiles" => "Fn + Capture, profiles, S16".into(),
                "profiles-otherbar" => "profiles, the other bar".into(),
                "keys-otherbar" => "quick settings, the other bar".into(),
                "profiles-s13" => "profiles, S13 (no P16)".into(),
                _ => "quick settings, S13".into(),
            };
            system.push((label, big));
        }
        println!("{}-layer: labels in {}", theme.id, fonts.join(", "));
        let s = MainScreen::new(&BOARD, &S16, theme, XBOX);
        let history = screen::history();
        for (name, m) in [
            ("banner", render(|m| screen::draw_banner(m, &s, &history).unwrap())),
            ("banner-dim", render(|m| screen::draw_banner_dim(m, &s, &history).unwrap())),
            ("prompt", render(|m| screen::draw_prompt(m, theme).unwrap())),
            ("variants", render(|m| screen::draw_variant_layer(m, &S16, theme).unwrap())),
            ("variant-page", render(|m| screen::draw_variant_page(m, theme).unwrap())),
        ] {
            let big = save_pair(&out, &format!("{}-layer-{name}", theme.id), &m)?;
            let label = match name {
                "banner" => format!("{}: after an adjust key", theme.id),
                "banner-dim" => "Bright- to 15 %: the warning".into(),
                "prompt" => "switch with unsaved changes".into(),
                "variants" => "Fn + Select, the variant layer".into(),
                _ => "Up: the Variant page".into(),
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

    // The menu (M2 part G): the list and each entry's page, with the
    // theme's own bar and with the other one; the list of a model with
    // no Fn key.
    let (mut menu, mut menu_pages, mut menu_s13, mut menu_theme) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    // The Stats and Credits pages of the Maintenance submenu (owner,
    // 2026-11-10; one About page before) of each theme: the top, each
    // group, the end.
    let (mut menu_stats, mut menu_credits) = (Vec::new(), Vec::new());
    for theme in themes::THEMES.iter() {
        let theme = **theme;
        for (name, group, label) in [
            ("stats", 0, format!("{}: Stats, the top", theme.id)),
            ("stats-device", 1, "Stats: Device".to_string()),
            ("stats-memory", 2, "Stats: Memory".to_string()),
            ("stats-now", 3, "Stats: Now".to_string()),
            ("stats-end", 4, "Stats: the end".to_string()),
        ] {
            let m = render(|m| screen::draw_menu_stats(m, theme, group).unwrap());
            let big = save_pair(&out, &format!("{}-menu-{name}", theme.id), &m)?;
            menu_stats.push((label, big));
        }
        for (name, group, label) in [
            ("credits", 0, format!("{}: Credits, Fonts", theme.id)),
            ("credits-code", 1, "Credits: Code".to_string()),
            ("credits-end", 3, "Credits: the end, Thanks".to_string()),
        ] {
            let m = render(|m| screen::draw_menu_credits(m, theme, group).unwrap());
            let big = save_pair(&out, &format!("{}-menu-{name}", theme.id), &m)?;
            menu_credits.push((label, big));
        }
    }
    // The crash page at boot (2026-11-04) of each theme: a stall, and a
    // hard fault.
    let mut crash = Vec::new();
    for theme in themes::THEMES.iter() {
        let theme = **theme;
        for (name, hard_fault, label) in [
            ("crash-stall", false, format!("{}: crash, a stall", theme.id)),
            ("crash-hardfault", true, "crash, a hard fault".to_string()),
        ] {
            let m = render(|m| screen::draw_crash(m, theme, hard_fault).unwrap());
            crash.push((label, save_pair(&out, &format!("{}-{name}", theme.id), &m)?));
        }
    }
    for theme in themes::THEMES.iter() {
        for (tiles, inverted_bar) in [(&mut menu, theme.inverted_bar), (&mut menu_pages, !theme.inverted_bar)] {
            let theme = Theme { inverted_bar, ..**theme };
            let bar = if inverted_bar { "inverted bar" } else { "normal bar" };
            let suffix = if inverted_bar == theme_default_bar(&theme) { "" } else { "-otherbar" };
            for (name, m, label) in [
                (
                    "menu-list",
                    render(|m| screen::draw_menu(m, theme, 1, 0, true, false).unwrap()),
                    format!("{}: menu, unsaved, {bar}", theme.id),
                ),
                (
                    "menu-theme",
                    render(|m| screen::draw_menu_theme(m, theme, 0, usize::from(inverted_bar) + 1, 0).unwrap()),
                    "Theme: the page in the chosen look".into(),
                ),
                ("menu-mode", render(|m| screen::draw_menu_mode(m, theme).unwrap()), "Default mode".into()),
                ("menu-profiles", render(|m| screen::draw_menu_profiles(m, theme).unwrap()), "Profiles".into()),
                ("menu-input", render(|m| screen::draw_menu_input(m, theme).unwrap()), "Input mode".into()),
                ("menu-socd", render(|m| screen::draw_menu_socd(m, theme).unwrap()), "SOCD".into()),
                ("menu-dpad", render(|m| screen::draw_menu_dpad(m, theme).unwrap()), "D-pad".into()),
                ("menu-turbo", render(|m| screen::draw_menu_turbo(m, theme, 0).unwrap()), "Turbo: the rate".into()),
                (
                    "menu-turbo-hold",
                    render(|m| screen::draw_menu_turbo(m, theme, 1).unwrap()),
                    "Turbo: the menu hold".into(),
                ),
                ("menu-zen", render(|m| screen::draw_menu_zen(m, theme, 0).unwrap()), "Zen: the state now".into()),
                ("menu-zen-tap", render(|m| screen::draw_menu_zen(m, theme, 1).unwrap()), "Zen: the tap".into()),
                (
                    "menu-leds",
                    render(|m| screen::draw_menu_leds(m, theme, 0, false).unwrap()),
                    "LEDs: the effect".into(),
                ),
                (
                    "menu-leds-colours",
                    render(|m| screen::draw_menu_leds(m, theme, 1, false).unwrap()),
                    "LEDs: the colours".into(),
                ),
                (
                    "menu-leds-level",
                    render(|m| screen::draw_menu_leds(m, theme, 2, false).unwrap()),
                    "LEDs: the brightness".into(),
                ),
                (
                    "menu-leds-dim",
                    render(|m| screen::draw_menu_leds(m, theme, 2, true).unwrap()),
                    "LEDs: 15 %, the warning".into(),
                ),
                (
                    "menu-rumble",
                    render(|m| screen::draw_menu_rumble(m, theme, 0, true).unwrap()),
                    "Rumble: the style".into(),
                ),
                (
                    "menu-rumble-colour",
                    render(|m| screen::draw_menu_rumble(m, theme, 1, true).unwrap()),
                    "Rumble: the blink".into(),
                ),
                (
                    "menu-rumble-speed",
                    render(|m| screen::draw_menu_rumble(m, theme, 2, false).unwrap()),
                    "Rumble: the speed, in HID".into(),
                ),
                (
                    "menu-list-rumble",
                    render(|m| screen::draw_menu_value_list(m, theme, screen::ValueList::RumbleEffects).unwrap()),
                    "A on Style: the list".into(),
                ),
                (
                    "menu-list-effect",
                    render(|m| screen::draw_menu_value_list(m, theme, screen::ValueList::Effects).unwrap()),
                    "A on Effect: the list".into(),
                ),
                (
                    "menu-list-colours",
                    render(|m| screen::draw_menu_value_list(m, theme, screen::ValueList::Colours).unwrap()),
                    "A on Colours: the list".into(),
                ),
                (
                    "menu-list-theme",
                    render(|m| screen::draw_menu_value_list(m, theme, screen::ValueList::Themes).unwrap()),
                    "A on Theme: the list".into(),
                ),
                (
                    "menu-maintenance",
                    render(|m| screen::draw_menu_maintenance(m, theme, 0).unwrap()),
                    "Maintenance: the submenu".into(),
                ),
                (
                    "menu-bootsel",
                    render(|m| screen::draw_menu_bootsel(m, theme).unwrap()),
                    "BOOTSEL, Start held 1 s".into(),
                ),
                (
                    "menu-factory-reset",
                    render(|m| screen::draw_menu_factory_reset(m, theme).unwrap()),
                    "Factory reset, Start held 2.5 s".into(),
                ),
                ("menu-stats", render(|m| screen::draw_menu_stats(m, theme, 0).unwrap()), "Stats: the top".into()),
                (
                    "menu-credits",
                    render(|m| screen::draw_menu_credits(m, theme, 0).unwrap()),
                    "Credits: the top".into(),
                ),
            ] {
                let big = save_pair(&out, &format!("{}-{name}{suffix}", theme.id), &m)?;
                tiles.push((label, big));
            }
        }
        // The Theme page (round 11): the theme's own look ("Auto" for
        // the bar and the sidebar), then the other bar and the other
        // sidebar style, set, each with its row selected.
        let own = **theme;
        let other_sidebar = match own.sidebar {
            SidebarStyle::Text => SidebarStyle::Icons,
            SidebarStyle::Icons => SidebarStyle::Text,
        };
        let sidebar_value = |s: SidebarStyle| if s == SidebarStyle::Icons { 2 } else { 1 };
        let bar_value = |inverted: bool| if inverted { 2 } else { 1 };
        for (name, t, selected, bar, sidebar, label) in [
            ("menu-theme-own", own, 0, 0, 0, format!("{}: Theme, its own look", own.id)),
            (
                "menu-theme-bar",
                Theme { inverted_bar: !own.inverted_bar, ..own },
                1,
                bar_value(!own.inverted_bar),
                0,
                "Bar: the other one".into(),
            ),
            (
                "menu-theme-sidebar",
                Theme { sidebar: other_sidebar, ..own },
                2,
                0,
                sidebar_value(other_sidebar),
                "Sidebar: the other style".into(),
            ),
            (
                "menu-theme-both",
                Theme { inverted_bar: !own.inverted_bar, sidebar: other_sidebar, ..own },
                2,
                bar_value(!own.inverted_bar),
                sidebar_value(other_sidebar),
                "both set".into(),
            ),
        ] {
            let m = render(|m| screen::draw_menu_theme(m, t, selected, bar, sidebar).unwrap());
            let big = save_pair(&out, &format!("{}-{name}", own.id), &m)?;
            menu_theme.push((label, big));
        }
        let theme = **theme;
        let other = Theme { inverted_bar: !theme.inverted_bar, ..theme };
        for (name, t, cursor, top, label) in [
            ("menu-s13", theme, 0, 0, format!("{}: menu with no Fn key", theme.id)),
            ("menu-s13-scrolled", theme, 13, 9, "scrolled to the end".into()),
            ("menu-s13-otherbar", other, 3, 0, "the other bar".into()),
        ] {
            let m = render(|m| screen::draw_menu(m, t, cursor, top, false, true).unwrap());
            let big = save_pair(&out, &format!("{}-{name}", theme.id), &m)?;
            menu_s13.push((label, big));
        }
    }

    // Round 12: the turbo marks on the main screen, with the turbo counts
    // in the history (round 13), and the zen screen.
    let mut turbo_zen = Vec::new();
    for theme in themes::THEMES {
        let theme = **theme;
        let history = screen::turbo_history();
        for (name, t) in [
            ("turbo", theme),
            ("turbo-otherbar", Theme { inverted_bar: !theme.inverted_bar, ..theme }),
            ("turbo-icons", Theme { sidebar: SidebarStyle::Icons, ..theme }),
        ] {
            let s = MainScreen::new(&BOARD, &S16, t, XBOX);
            let m = render(|m| s.draw(m, &screen::turbo_view(&s, &history)).unwrap());
            let big = save_pair(&out, &format!("{}-{name}", theme.id), &m)?;
            let label = match name {
                "turbo" => format!("{}: turbo on B1, B2, Left, Up; A×12", theme.id),
                "turbo-otherbar" => "turbo, the other bar".into(),
                _ => "turbo, icon sidebar".into(),
            };
            turbo_zen.push((label, big));
        }
        let s = MainScreen::new(&BOARD, &S16, theme, XBOX);
        for (name, title, pending, label) in [
            ("zen", "Tekken", false, format!("{}: zen", theme.id)),
            ("zen-long", "Street Fighter 6", true, "zen, a long name, mode pending".to_string()),
            ("zen-noname", "", false, "zen, a profile with no name".to_string()),
        ] {
            let mut fits = true;
            let m = render(|m| {
                fits = padii_screen::draw_zen(m, &theme, &screen::zen_view(&s, &history, title, pending)).unwrap()
            });
            if !fits {
                println!("{}-{name}: does NOT fit", theme.id);
            }
            let big = save_pair(&out, &format!("{}-{name}", theme.id), &m)?;
            turbo_zen.push((label, big));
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

    // 2026-11-10: the macro mark, dashed and dotted, for the owner to
    // pick: each shipping theme with its own held mark, and Modern B
    // with the other three marks.
    let mut macro_dash = Vec::new();
    let mut macro_dots = Vec::new();
    let history = screen::macro_history();
    for (dash, suffix, tiles) in [(Dash::MACRO, "", &mut macro_dash), (Dash::DOTS, "-dots", &mut macro_dots)] {
        let modern_b = themes::default_theme().ok_or("no theme in this build")?;
        let others = HeldMark::ALL.into_iter().filter(|m| *m != modern_b.held).map(|held| Theme { held, ..*modern_b });
        for theme in themes::THEMES.iter().map(|t| **t).chain(others) {
            let mut s = MainScreen::new(&BOARD, &S16, theme, XBOX);
            s.macro_dash = dash;
            let m = render(|m| s.draw(m, &screen::macro_view(&s, &history)).unwrap());
            let name = format!("{}-macro-{}{suffix}", theme.id, theme.held.name());
            let big = save_pair(&out, &name, &m)?;
            tiles.push((format!("{}, {}: macro A held", theme.id, theme.held.name()), big));
        }
    }

    // M4 part F: the first model with pill keys.
    let (board, c16_s) = find_model("c16-s").ok_or("no C16-S model")?;
    let mut written = vec![model_overview(&out, board, c16_s)?];
    // M6 part 3 step 2b: the added controller.
    let [host_mark, relay, controller] = controller::tiles(&out)?;
    for (tiles, name) in [
        host_mark,
        relay,
        controller,
        (ships, "overview.png"),
        (icons, "overview-icons.png"),
        (preview, "overview-preview-only.png"),
        (system, "overview-system.png"),
        (pages, "overview-system-pages.png"),
        (status, "overview-status.png"),
        (menu, "overview-menu.png"),
        (menu_pages, "overview-menu-pages.png"),
        (menu_s13, "overview-menu-s13.png"),
        (menu_theme, "overview-menu-theme.png"),
        (menu_stats, "overview-menu-stats.png"),
        (menu_credits, "overview-menu-credits.png"),
        (crash, "overview-crash.png"),
        (turbo_zen, "overview-turbo-zen.png"),
        (macro_dash, "overview-macro.png"),
        (macro_dots, "overview-macro-dots.png"),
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

/// The theme's own bar choice (the factory one).
fn theme_default_bar(theme: &Theme) -> bool {
    themes::by_id(theme.id).map_or(theme.inverted_bar, |t| t.inverted_bar)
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
