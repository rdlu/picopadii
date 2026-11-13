//! The Rumble page and the dim warning (owner, 2026-10-29) in every
//! theme: the page fits with every value it can show and keeps its font;
//! the warning shows on the LEDs page and in the banner, and fits.

use super::tests::{KEEP, assert_footer, each_theme, t};
use super::*;
use crate::buffer::FrameBuffer;
use crate::system::{draw_banner, draw_banner_marked};
use crate::themes::THEMES;
use std::vec::Vec;

/// Every name of the firmware's Effect row and list (`menu::effect_names`):
/// padii-config's effects, the blink by rate and by depth, an unknown
/// code.
const EFFECTS: [&str; 14] = [
    "Off",
    "Dim",
    "Colour",
    "Blink",
    "Blink rate",
    "Blink depth",
    "Blink dim",
    "Fast rainbow",
    "Fast chase",
    "Earthquake",
    "Lightning",
    "Fire",
    "Glacier melt",
    "Unknown",
];

/// Every text of the firmware's Colour row and list (`menu::colour_names`,
/// `menu::COLOUR_TEXTS`): the own colour, none, an exact colour, the
/// solid colours, an unknown code, `-` (not used).
const COLOURS: [&str; 16] = [
    "Default", "None", "Custom", "Teal", "White", "Red", "Orange", "Yellow", "Green", "Cyan", "Blue", "Indigo",
    "Purple", "Pink", "Unknown", "-",
];

const NO_RUMBLE: [Part<'static>; 1] = [Part::Text("Mode has no rumble")];

fn rumble_rows<'a>(effect: &'a str, colour: &'a str) -> [ValueRow<'a>; 2] {
    [
        ValueRow { label: EFFECT, value: effect, choices: &EFFECTS },
        ValueRow { label: COLOUR, value: colour, choices: &COLOURS },
    ]
}

#[test]
fn the_rumble_page_fits_in_every_theme() {
    for theme in each_theme() {
        for footer in [&KEEP[..], &NO_RUMBLE[..]] {
            for effect in EFFECTS {
                for colour in COLOURS {
                    for (speed, cells) in [("0", 0), ("100", 10)] {
                        for selected in 0..3 {
                            let mut fb = FrameBuffer::new();
                            let who = std::format!("{} {effect} {colour} {speed} {selected}", theme.id);
                            let rows = rumble_rows(effect, colour);
                            let level = Level::speed(speed, cells);
                            let title = t("Rumble", true);
                            let ok = draw_level_page(&mut fb, &theme, title, selected, &rows, &level, footer);
                            assert!(ok.unwrap(), "{who}");
                            assert_footer(&fb, footer_height(&theme, footer), &who);
                            let bar_h = title_bar_h(&theme);
                            let frame_rows = (bar_h..HEIGHT).filter(|&y| (0..WIDTH).all(|x| fb.get(x, y))).count();
                            assert_eq!(frame_rows, 2, "{who}");
                        }
                    }
                }
            }
        }
    }
}

/// N15: the labels' pixels stay the same for every effect, colour and
/// speed (the font fits them all).
#[test]
fn the_rumble_page_keeps_its_font_for_every_choice() {
    for theme in each_theme() {
        let mut first: Option<Vec<bool>> = None;
        for effect in EFFECTS {
            for colour in COLOURS {
                for speed in ["0", "50", "100"] {
                    let mut fb = FrameBuffer::new();
                    let rows = rumble_rows(effect, colour);
                    draw_level_page(&mut fb, &theme, t("Rumble", false), 0, &rows, &Level::speed(speed, 5), &KEEP)
                        .unwrap();
                    let px: Vec<bool> =
                        (0..HEIGHT).flat_map(|y| (0..30).map(move |x| (x, y))).map(|(x, y)| fb.get(x, y)).collect();
                    match &first {
                        None => first = Some(px),
                        Some(f) => assert_eq!(f, &px, "{} {effect} {colour} {speed}", theme.id),
                    }
                }
            }
        }
    }
}

/// The pixels that differ from the same page with no warning (`fb` has
/// the level row selected).
fn warning_pixels(fb: &FrameBuffer, theme: &Theme, rows: &[ValueRow], level: &Level) -> usize {
    let mut plain = FrameBuffer::new();
    let no_warn = Level { warn: false, ..*level };
    draw_level_page(&mut plain, theme, t("LEDs", false), rows.len(), rows, &no_warn, &KEEP).unwrap();
    (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y))).filter(|&(x, y)| fb.get(x, y) != plain.get(x, y)).count()
}

/// The warning shows before a dim level on the LEDs page, inside the
/// screen, in every theme; the rest of the page does not move.
#[test]
fn the_dim_warning_shows_on_the_leds_page() {
    let rows = [
        ValueRow { label: EFFECT, value: "Pressed", choices: &["Pressed"] },
        ValueRow { label: COLOURS_LABEL, value: "Default", choices: &["Default"] },
    ];
    for theme in each_theme() {
        for text in DIM_TEXTS {
            let mut fb = FrameBuffer::new();
            let level = Level::brightness(text, 1, true);
            assert!(draw_level_page(&mut fb, &theme, t("LEDs", false), 2, &rows, &level, &KEEP).unwrap(), "{text}");
            let changed = warning_pixels(&fb, &theme, &rows, &level);
            // The 5 × 5 warning has 16 lit pixels, the 7 × 7 one 28.
            assert!(changed == 16 || changed == 28, "{} {text}: {changed}", theme.id);
        }
    }
}

/// The LEDs page's label, beside this file's list of rumble colours.
const COLOURS_LABEL: &str = super::COLOURS;

/// The brightness banner with the warning fits in every theme, with
/// each dim level, and has more lit pixels than the plain one.
#[test]
fn the_dim_banner_fits_in_every_theme() {
    for theme in THEMES {
        for text in DIM_TEXTS {
            let mut marked = FrameBuffer::new();
            let ok = draw_banner_marked(&mut marked, theme, "LED brightness", text, Some(&icons::WARN_BAR)).unwrap();
            assert!(ok, "{} {text}", theme.id);
            let mut plain = FrameBuffer::new();
            draw_banner(&mut plain, theme, "LED brightness", text).unwrap();
            let lit = |fb: &FrameBuffer| {
                (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y))).filter(|&(x, y)| fb.get(x, y)).count()
            };
            assert!(lit(&marked) > lit(&plain), "{} {text}", theme.id);
        }
    }
}

/// The Effect and Colour value lists fit in every theme at every cursor
/// (the window as the firmware scrolls it).
#[test]
fn the_rumble_lists_fit_in_every_theme() {
    for (title, names) in [("Effect", &EFFECTS[..]), ("Colour", &COLOURS[..COLOURS.len() - 1])] {
        let rows: Vec<Row> =
            names.iter().enumerate().map(|(i, n)| Row { text: n, font: None, tag: "", checked: i == 3 }).collect();
        for theme in each_theme() {
            for cursor in 0..rows.len() {
                let top = cursor.saturating_sub(VISIBLE - 1);
                let mut fb = FrameBuffer::new();
                let ok = draw_list_page(&mut fb, &theme, t(title, false), &rows, cursor, top, &[]).unwrap();
                assert!(ok, "{} {title} {cursor}", theme.id);
            }
        }
    }
}
