//! The Rumble page and the dim warning (owner, 2026-10-29) in every
//! theme: the page fits with every value it can show and keeps its font;
//! the warning shows on the LEDs page and in the banner, and fits.

use super::tests::{COLOUR_NAMES, KEEP, assert_footer, each_theme, t};
use super::*;
use crate::buffer::FrameBuffer;
use crate::system::{draw_banner, draw_banner_marked};
use crate::themes::THEMES;
use std::string::String;
use std::vec::Vec;

/// Every style name of pad-rp's Rumble page (`menu::style_names`): the
/// six plain styles, a blink to each colour set, the fast effects.
fn style_names() -> Vec<String> {
    let mut v: Vec<String> =
        ["Off", "Dim", "Colour", "Blink off", "Blink dim", "Blink colour"].iter().map(|s| (*s).into()).collect();
    // The colour sets: COLOUR_NAMES from "Four Colours" on.
    v.extend(COLOUR_NAMES[3..].iter().map(|s| std::format!("Blink {s}")));
    v.extend(["Rainbow", "Chase", "Ripple"].iter().map(|e| std::format!("Fast {e}")));
    v
}

const BLINK_BYS: [&str; 4] = ["Both", "Rate", "Depth", "-"];
const XINPUT_ONLY: [Part<'static>; 1] = [Part::Text("Rumble: XInput only")];

fn rumble_rows<'a>(style: &'a str, by: &'a str, styles: &'a [&'a str]) -> [ValueRow<'a>; 2] {
    [
        ValueRow { label: STYLE, value: style, choices: styles },
        ValueRow { label: BLINK_BY, value: by, choices: &BLINK_BYS },
    ]
}

#[test]
fn the_rumble_page_fits_in_every_theme() {
    let names = style_names();
    assert_eq!(names.len(), 26);
    let styles: Vec<&str> = names.iter().map(String::as_str).collect();
    for theme in each_theme() {
        for footer in [&KEEP[..], &XINPUT_ONLY[..]] {
            for style in &styles {
                for (speed, cells) in [("0", 0), ("50", 5), ("100", 10)] {
                    for selected in 0..3 {
                        let mut fb = FrameBuffer::new();
                        let who = std::format!("{} {style} {speed} {selected}", theme.id);
                        let rows = rumble_rows(style, "Depth", &styles);
                        let level = Level::speed(speed, cells);
                        let ok = draw_level_page(&mut fb, &theme, t("Rumble", true), selected, &rows, &level, footer);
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

/// N15: the labels' pixels stay the same for every style, blink and
/// speed (the font fits them all).
#[test]
fn the_rumble_page_keeps_its_font_for_every_choice() {
    let names = style_names();
    let styles: Vec<&str> = names.iter().map(String::as_str).collect();
    for theme in each_theme() {
        let mut first: Option<Vec<bool>> = None;
        for style in &styles {
            for by in BLINK_BYS {
                for speed in ["0", "50", "100"] {
                    let mut fb = FrameBuffer::new();
                    let rows = rumble_rows(style, by, &styles);
                    draw_level_page(&mut fb, &theme, t("Rumble", false), 0, &rows, &Level::speed(speed, 5), &KEEP)
                        .unwrap();
                    let px: Vec<bool> =
                        (0..HEIGHT).flat_map(|y| (0..30).map(move |x| (x, y))).map(|(x, y)| fb.get(x, y)).collect();
                    match &first {
                        None => first = Some(px),
                        Some(f) => assert_eq!(f, &px, "{} {style} {by} {speed}", theme.id),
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
        ValueRow { label: COLOURS, value: "Default", choices: &["Default"] },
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

/// The Style row's value list fits in every theme at every cursor (the
/// window as pad-rp scrolls it).
#[test]
fn the_style_list_fits_in_every_theme() {
    let names = style_names();
    let rows: Vec<Row> =
        names.iter().enumerate().map(|(i, n)| Row { text: n, font: None, tag: "", checked: i == 3 }).collect();
    for theme in each_theme() {
        for cursor in 0..rows.len() {
            let top = cursor.saturating_sub(VISIBLE - 1);
            let mut fb = FrameBuffer::new();
            let ok = draw_list_page(&mut fb, &theme, t("Style", false), &rows, cursor, top, &[]).unwrap();
            assert!(ok, "{} {cursor}", theme.id);
        }
    }
}
