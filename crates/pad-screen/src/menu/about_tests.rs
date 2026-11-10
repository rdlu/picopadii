//! The About page (owner, 2026-11-03) in every theme: every row fits,
//! nothing passes the right edge, the font and the row count do not
//! change with the values that change, and every credit can be reached.

use super::*;
use crate::buffer::FrameBuffer;
use crate::icons::INFO_BAR;
use crate::menu::tests::each_theme;
use crate::system::narrow_font;
use crate::themes::by_id;
use std::string::String;
use std::vec::Vec;

/// Every mode name of the firmware's menu, and learn mode.
const MODES: [&str; 9] =
    ["XInput++", "Switch Pro", "Switch 2 Pro", "Xbox", "HID", "Keyboard", "Switch", "PS3", "Learn"];

/// Libraries in the firmware's style: long names, a long licence, a
/// note.
const CODE: [Credit<'static>; 3] = [
    Credit { name: "embassy-executor", version: "0.10.0", licence: "MIT OR Apache-2.0", note: "" },
    Credit {
        name: "embassy-rp",
        version: "0.10.0",
        licence: "MIT OR Apache-2.0",
        note: "patched copy in the firmware",
    },
    Credit { name: "embedded-graphics", version: "0.8.2", licence: "MIT OR Apache-2.0", note: "" },
];

const THANKS_LINES: [&str; 1] = ["GP2040-CE, the inspiration"];

/// A page with the longest values: a 40-byte name with no space, the
/// longest mode and uptime, a dirty build.
fn longest() -> About<'static> {
    About {
        firmware: "firmware",
        version: "2026.53.10",
        build: "0123456789ab+",
        name: "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW",
        model: "Haute42 COSMOX S16",
        chip: "RP2350",
        uid: "e6614103e7452d2f",
        storage: "88.8/56 KB",
        mode: "Switch 2 Pro",
        modes: &MODES,
        usb: false,
        channel: "2.0",
        uptime: UPTIME_MAX,
        sleep: "999+/999+",
        wakeup: "Off 999+",
        home: "999+/999+",
        signal: "999+/999+",
        reset: COUNT_MAX,
        config: "999+/999+",
        init: COUNT_MAX,
        code: &CODE,
        thanks: &THANKS_LINES,
    }
}

/// Short values of the same page.
fn shortest() -> About<'static> {
    About {
        build: "0123456789ab",
        name: "S16",
        mode: "HID",
        usb: true,
        uptime: "0:00:00",
        sleep: "0/0",
        wakeup: "On 0",
        home: "0/0",
        signal: "0/0",
        reset: "0",
        config: "0/0",
        init: "0",
        ..longest()
    }
}

/// The wake rows' values: short, long, and in between. `8` and `0` are
/// wide digits in most fonts, `1` a narrow one.
const SLEEPS: [&str; 5] = ["0/0", "1/1", "888/880", "999+/999", "999+/999+"];
const WAKEUPS: [&str; 6] = ["On 0", "Off 0", "On 888", "Off 888", "On 999+", "Off 999+"];
const HOMES: [&str; 4] = ["0", "8", "888", COUNT_MAX];

/// N15: the wake rows keep the font and the row count for every count up
/// to `999+`, and they do not change the font of any theme.
#[test]
fn the_wake_rows_keep_the_font_and_the_rows() {
    for theme in each_theme() {
        let base = longest();
        let font = about_layout(&theme, &base).font;
        let n = rows(font, &base).len();
        for sleep in SLEEPS {
            for wakeup in WAKEUPS {
                for home in HOMES {
                    let (pair, reset, init) = (sleep, home, home);
                    let (home, signal, config) = (pair, pair, pair);
                    let a = About { sleep, wakeup, home, signal, reset, config, init, ..base };
                    let l = about_layout(&theme, &a);
                    assert!(core::ptr::eq(l.font, font) && l.fits, "{} {sleep} {wakeup} {home}", theme.id);
                    let all = rows(font, &a);
                    assert_eq!(all.len(), n, "{} {sleep} {wakeup} {home}", theme.id);
                    // Each on its label's row.
                    let pairs = [
                        (SLEEP, sleep),
                        (WAKEUP, wakeup),
                        (HOME, home),
                        (SIGNAL, signal),
                        (RESET, reset),
                        (CONFIG, config),
                        (INIT, init),
                    ];
                    for (label, value) in pairs {
                        assert!(all.iter().any(|r| r.text == label && r.value == value), "{} {label}", theme.id);
                    }
                }
            }
        }
    }
}

fn rows<'a>(font: &Font, about: &About<'a>) -> Vec<AboutRow<'a>> {
    let mut v = Vec::new();
    for_each_row(font, about, |r| v.push(r));
    v
}

fn title() -> Title<'static> {
    Title::new(Some(&INFO_BAR), "About", true)
}

#[test]
fn every_row_fits_in_every_theme() {
    for theme in each_theme() {
        for about in [longest(), shortest()] {
            let l = about_layout(&theme, &about);
            assert!(l.fits, "{}: {l:?}", theme.id);
            for r in rows(l.font, &about) {
                let end = r.x + l.font.width(r.text);
                assert!(end <= RIGHT, "{}: {:?} passes the edge", theme.id, r.text);
                if !r.value.is_empty() {
                    assert!(end + VALUE_GAP <= RIGHT - l.font.width(r.value), "{}: {r:?}", theme.id);
                }
            }
            // Every window: it fits, and no ink right of the text but the
            // scroll mark.
            let last = draw_about_page(&mut FrameBuffer::new(), &theme, title(), &about, 0).unwrap().last_top;
            for top in 0..=last {
                let mut fb = FrameBuffer::new();
                let shown = draw_about_page(&mut fb, &theme, title(), &about, top).unwrap();
                assert!(shown.fits && shown.top == top, "{} {top}", theme.id);
                let bar_h = title_bar_h(&theme);
                for y in bar_h..HEIGHT {
                    assert!(!fb.get(RIGHT, y) && !fb.get(RIGHT + 1, y), "{} {top}: ink at the edge, row {y}", theme.id);
                }
            }
        }
    }
}

/// N15: the font and the row count do not change with the values that
/// change while the page shows (the mode, the USB state, the uptime), and
/// the font does not change with the name or the build either.
#[test]
fn the_font_and_the_rows_stay_for_every_value() {
    for theme in each_theme() {
        let base = longest();
        let font = about_layout(&theme, &base).font;
        let n = rows(font, &base).len();
        for name in ["S16", "Haute42 COSMOX S16 9AB9", base.name] {
            for build in ["0123456789ab", "0123456789ab+", "unknown"] {
                let a = About { name, build, ..base };
                assert!(core::ptr::eq(about_layout(&theme, &a).font, font), "{} {name} {build}", theme.id);
            }
        }
        for mode in MODES {
            for usb in [false, true] {
                for uptime in ["0:00:00", "9:59:59", "123:45:06", UPTIME_MAX] {
                    let a = About { mode, usb, uptime, ..base };
                    assert!(core::ptr::eq(about_layout(&theme, &a).font, font), "{} {mode} {uptime}", theme.id);
                    assert_eq!(rows(font, &a).len(), n, "{} {mode} {usb} {uptime}", theme.id);
                }
            }
        }
    }
}

/// The 8 px small fonts do not fit `Mode` with `Switch 2 Pro`: DOS and
/// Commodore use Tiny8 on this page. The other themes keep their own.
#[test]
fn dos_and_commodore_use_tiny8() {
    let narrow = narrow_font().unwrap();
    for t in crate::themes::THEMES {
        let font = about_layout(t, &longest()).font;
        match t.id {
            "dos" | "commodore" => assert!(core::ptr::eq(font, narrow), "{}", t.id),
            _ => assert!(core::ptr::eq(font, t.small), "{}", t.id),
        }
    }
    assert!(by_id("dos").is_some() && by_id("commodore").is_some());
}

/// Every word of every font credit, licence, library and thanks is on a
/// row, in order, with nothing cut; and every row can be scrolled to
/// (the last window ends at the last row). The firmware keeps the
/// window's first row in a byte.
#[test]
fn every_credit_can_be_reached() {
    for theme in each_theme() {
        let about = longest();
        let l = about_layout(&theme, &about);
        let all = rows(l.font, &about);
        let text: String = all.iter().flat_map(|r| [r.text, r.value]).collect::<Vec<_>>().concat();
        let squeeze = |s: &str| s.chars().filter(|c| *c != ' ').collect::<String>();
        let text = squeeze(&text);
        let mut at = 0;
        let mut expect: Vec<&str> = Vec::new();
        for f in crate::fonts::shipped() {
            expect.extend([f.credit, f.licence]);
        }
        for c in CODE {
            expect.extend([c.name, c.version, c.licence, c.note]);
        }
        expect.extend(THANKS_LINES);
        for e in expect {
            let found = text[at..].find(&squeeze(e)).unwrap_or_else(|| panic!("{}: {e:?} not on the page", theme.id));
            at += found;
        }
        let shown = draw_about_page(&mut FrameBuffer::new(), &theme, title(), &about, usize::MAX).unwrap();
        assert_eq!((shown.rows, shown.top), (all.len(), shown.last_top), "{}", theme.id);
        assert_eq!(shown.last_top + l.visible, all.len(), "{}", theme.id);
        assert!(shown.last_top <= usize::from(u8::MAX), "{}: {}", theme.id, shown.last_top);
    }
}

/// The wrap: at a space, else after `-`, `/` or `,`, else at the last
/// character that fits; never a lost character.
#[test]
fn the_wrap_breaks_where_it_can() {
    let font = narrow_font().unwrap();
    let w = font.width("abcdefgh");
    assert_eq!(split(font, "abc def ghij", w), ("abc def", "ghij"));
    assert_eq!(split(font, "abc-defghij", w), ("abc-", "defghij"));
    assert_eq!(split(font, "abcdefghij", w), ("abcdefgh", "ij"));
    assert_eq!(split(font, "abc", w), ("abc", ""));
    let mut out = Vec::new();
    wrap(font, "LicenseRef-misc-fixed-public-domain", w, &mut |r| out.push(r.text), 0);
    assert_eq!(out.concat(), "LicenseRef-misc-fixed-public-domain");
    assert!(out.iter().all(|t| font.width(t) <= w), "{out:?}");
}

/// A top past the end shows the last window.
#[test]
fn a_top_past_the_end_shows_the_last_window() {
    let theme = **crate::themes::THEMES.first().unwrap();
    let about = shortest();
    let mut a = FrameBuffer::new();
    let mut b = FrameBuffer::new();
    let last = draw_about_page(&mut a, &theme, title(), &about, 1000).unwrap();
    draw_about_page(&mut b, &theme, title(), &about, last.last_top).unwrap();
    assert_eq!(last.top, last.last_top);
    assert!(a == b);
}
