//! The Stats and Credits pages (owner, 2026-11-03; split 2026-11-10) in
//! every theme: every row fits, nothing passes the right edge, the font
//! and the row count do not change with the values that change, and
//! every credit can be reached.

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

/// A Stats page with the longest values: a 40-byte name with no space,
/// the longest mode and uptime, a dirty build.
fn longest() -> Stats<'static> {
    Stats {
        firmware: "firmware",
        version: "2026.53.10",
        build: "0123456789ab+",
        name: "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW",
        model: "Haute42 COSMOX S16",
        chip: "RP2350",
        uid: "e6614103e7452d2f",
        program: "3808/3808 KB",
        variants: "99.9/115 KB",
        capture: CAPTURE_RECORDING,
        images: "64.0/64 KB",
        storage: "88.8/56 KB",
        ram: "498/512 KB",
        stack0: "288/290 KB",
        stack1: "31.9/32 KB",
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
    }
}

/// Short values of the same page.
fn shortest() -> Stats<'static> {
    Stats {
        build: "0123456789ab",
        name: "S16",
        mode: "HID",
        usb: true,
        uptime: "0:00:00",
        variants: "0.0/115 KB",
        capture: CAPTURE_EMPTY,
        images: "0.0/64 KB",
        stack0: STORAGE_UNKNOWN,
        stack1: "1.0/32 KB",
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

/// The Stats page with the values `s` (leaked: a test only).
fn stats_of(s: Stats<'static>) -> AboutPage<'static> {
    AboutPage::Stats(std::boxed::Box::leak(std::boxed::Box::new(s)))
}

/// The Credits page in the firmware's style.
fn credits() -> AboutPage<'static> {
    AboutPage::Credits(&Credits { code: &CODE, thanks: &THANKS_LINES })
}

/// Every page of the tests: the Stats page with long and short values,
/// the Credits page.
fn pages() -> [AboutPage<'static>; 3] {
    [stats_of(longest()), stats_of(shortest()), credits()]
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
        let font = about_layout(&theme, &stats_of(base)).font;
        let n = rows(font, &stats_of(base)).len();
        for sleep in SLEEPS {
            for wakeup in WAKEUPS {
                for home in HOMES {
                    let (pair, reset, init) = (sleep, home, home);
                    let (home, signal, config) = (pair, pair, pair);
                    let a = stats_of(Stats { sleep, wakeup, home, signal, reset, config, init, ..base });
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

fn rows<'a>(font: &Font, page: &AboutPage<'a>) -> Vec<AboutRow<'a>> {
    let mut v = Vec::new();
    for_each_row(font, page, |r| v.push(r));
    v
}

/// The page's title, as the firmware gives it.
fn title(page: &AboutPage) -> Title<'static> {
    let text = match page {
        AboutPage::Stats(_) => "Stats",
        AboutPage::Credits(_) => "Credits",
    };
    Title::new(Some(&INFO_BAR), text, true)
}

#[test]
fn every_row_fits_in_every_theme() {
    for theme in each_theme() {
        for page in pages() {
            let l = about_layout(&theme, &page);
            assert!(l.fits, "{}: {l:?}", theme.id);
            for r in rows(l.font, &page) {
                let end = r.x + l.font.width(r.text);
                assert!(end <= RIGHT, "{}: {:?} passes the edge", theme.id, r.text);
                if !r.value.is_empty() {
                    assert!(end + VALUE_GAP <= RIGHT - l.font.width(r.value), "{}: {r:?}", theme.id);
                }
            }
            // Every window: it fits, and no ink right of the text but the
            // scroll mark.
            let last = draw_about_page(&mut FrameBuffer::new(), &theme, title(&page), &page, 0).unwrap().last_top;
            for top in 0..=last {
                let mut fb = FrameBuffer::new();
                let shown = draw_about_page(&mut fb, &theme, title(&page), &page, top).unwrap();
                assert!(shown.fits && shown.top == top, "{} {top}", theme.id);
                let bar_h = title_bar_h(&theme);
                for y in bar_h..HEIGHT {
                    assert!(!fb.get(RIGHT, y) && !fb.get(RIGHT + 1, y), "{} {top}: ink at the edge, row {y}", theme.id);
                }
            }
        }
    }
}

/// The memory rows (2026-11-13) keep the font and the row count for each
/// value they can show: a save, the capture and the stacks change them
/// while the page shows. Each value is on its label's row.
#[test]
fn the_memory_rows_keep_the_font_and_the_rows() {
    // The values of each fit: short, wide digits, at the widest.
    const PROGRAMS: [&str; 4] = ["?", "100/1760 KB", "888/3808 KB", "9999/9999 KB"];
    const KBS: [&str; 5] = ["?", "0.0/115 KB", "88.8/290 KB", "100/128 KB", "999/999 KB"];
    const SMALLS: [&str; 4] = ["?", "0.0/32 KB", "64.0/64 KB", "99.9/99 KB"];
    const CAPTURES: [&str; 6] =
        ["0.1/32 KB", "32.0/32 KB", "99.9/99 KB", CAPTURE_EMPTY, CAPTURE_ARMED, CAPTURE_RECORDING];
    for theme in each_theme() {
        let base = longest();
        let font = about_layout(&theme, &stats_of(base)).font;
        let n = rows(font, &stats_of(base)).len();
        for (i, kb) in KBS.into_iter().enumerate() {
            let (program, small) = (PROGRAMS[i % PROGRAMS.len()], SMALLS[i % SMALLS.len()]);
            for capture in CAPTURES {
                let a = stats_of(Stats {
                    program,
                    variants: kb,
                    capture,
                    images: small,
                    storage: small,
                    ram: kb,
                    stack0: kb,
                    stack1: small,
                    ..base
                });
                let l = about_layout(&theme, &a);
                assert!(core::ptr::eq(l.font, font) && l.fits, "{} {kb} {capture}", theme.id);
                let all = rows(font, &a);
                assert_eq!(all.len(), n, "{} {kb} {capture}", theme.id);
                let pairs = [
                    (PROGRAM, program),
                    (VARIANTS, kb),
                    (CAPTURE, capture),
                    (IMAGES, small),
                    (STORAGE, small),
                    (RAM, kb),
                    (STACK_0, kb),
                    (STACK_1, small),
                ];
                for (label, value) in pairs {
                    let at = all.iter().position(|r| r.text == label && !r.heading).unwrap();
                    let (row, next) = (all[at], all[at + 1]);
                    let under = next.text == value && next.x == INDENT && row.value.is_empty();
                    assert!(row.value == value || under, "{} {label} {value}", theme.id);
                }
            }
        }
    }
}

/// The memory rows that take two rows (their widest value does not fit
/// beside the label): `Firmware`, `Variants` and `Stack 0` in Mac's 7 px
/// font only.
#[test]
fn only_mac_puts_memory_values_under_their_labels() {
    for theme in each_theme() {
        let page = stats_of(longest());
        let all = rows(about_layout(&theme, &page).font, &page);
        let under: Vec<&str> = [PROGRAM, VARIANTS, CAPTURE, IMAGES, STORAGE, RAM, STACK_0, STACK_1]
            .into_iter()
            .filter(|l| all.iter().any(|r| r.text == *l && !r.heading && r.value.is_empty()))
            .collect();
        let expect: &[&str] = if theme.id == "mac" { &[PROGRAM, VARIANTS, STACK_0] } else { &[] };
        assert_eq!(under, expect, "{}", theme.id);
    }
}

/// Each page has its own groups: Firmware, Device, Memory and Now on the
/// Stats page; Fonts, Code and Thanks on the Credits page.
#[test]
fn each_page_has_its_groups() {
    let headings = |page: &AboutPage<'static>| -> Vec<&'static str> {
        rows(narrow_font().unwrap(), page).iter().filter(|r| r.heading).map(|r| r.text).collect()
    };
    assert_eq!(headings(&stats_of(longest())), [FIRMWARE, DEVICE, MEMORY, NOW]);
    assert_eq!(headings(&credits()), [FONTS, CODE_HEADING, THANKS]);
    // No thanks: no Thanks heading.
    assert_eq!(headings(&AboutPage::Credits(&Credits { code: &CODE, thanks: &[] })), [FONTS, CODE_HEADING]);
}

/// The heading `Code` (the tests' own `CODE` is the libraries).
const CODE_HEADING: &str = super::CODE;

/// N15: the font and the row count do not change with the values that
/// change while the page shows (the mode, the USB state, the uptime), and
/// the font does not change with the name or the build either.
#[test]
fn the_font_and_the_rows_stay_for_every_value() {
    for theme in each_theme() {
        let base = longest();
        let font = about_layout(&theme, &stats_of(base)).font;
        let n = rows(font, &stats_of(base)).len();
        for name in ["S16", "Haute42 COSMOX S16 9AB9", base.name] {
            for build in ["0123456789ab", "0123456789ab+", "unknown"] {
                let a = stats_of(Stats { name, build, ..base });
                assert!(core::ptr::eq(about_layout(&theme, &a).font, font), "{} {name} {build}", theme.id);
            }
        }
        for mode in MODES {
            for usb in [false, true] {
                for uptime in ["0:00:00", "9:59:59", "123:45:06", UPTIME_MAX] {
                    let a = stats_of(Stats { mode, usb, uptime, ..base });
                    assert!(core::ptr::eq(about_layout(&theme, &a).font, font), "{} {mode} {uptime}", theme.id);
                    assert_eq!(rows(font, &a).len(), n, "{} {mode} {usb} {uptime}", theme.id);
                }
            }
        }
    }
}

/// The 8 px small fonts do not fit `Mode` with `Switch 2 Pro`: DOS and
/// Commodore use Tiny8 on the Stats page. The other themes keep their
/// own. On the Credits page every theme keeps its own small font: only
/// the headings must fit there.
#[test]
fn dos_and_commodore_use_tiny8_on_the_stats_page_only() {
    let narrow = narrow_font().unwrap();
    for t in crate::themes::THEMES {
        let stats = about_layout(t, &stats_of(longest())).font;
        match t.id {
            "dos" | "commodore" => assert!(core::ptr::eq(stats, narrow), "{}", t.id),
            _ => assert!(core::ptr::eq(stats, t.small), "{}", t.id),
        }
        assert!(core::ptr::eq(about_layout(t, &credits()).font, t.small), "{}", t.id);
    }
    assert!(by_id("dos").is_some() && by_id("commodore").is_some());
}

/// Every word of every font credit, licence, library and thanks is on a
/// row of the Credits page, in order, with nothing cut; and every row
/// can be scrolled to (the last window ends at the last row). The
/// firmware keeps the window's first row in a byte.
#[test]
fn every_credit_can_be_reached() {
    for theme in each_theme() {
        let page = credits();
        let l = about_layout(&theme, &page);
        let all = rows(l.font, &page);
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
        let shown = draw_about_page(&mut FrameBuffer::new(), &theme, title(&page), &page, usize::MAX).unwrap();
        assert_eq!((shown.rows, shown.top), (all.len(), shown.last_top), "{}", theme.id);
        assert_eq!(shown.last_top + l.visible, all.len(), "{}", theme.id);
        assert!(shown.last_top <= usize::from(u8::MAX), "{}: {}", theme.id, shown.last_top);
    }
}

/// The Stats page scrolls to its last row too, with a top in a byte.
#[test]
fn every_stat_can_be_reached() {
    for theme in each_theme() {
        let page = stats_of(longest());
        let l = about_layout(&theme, &page);
        let n = rows(l.font, &page).len();
        let shown = draw_about_page(&mut FrameBuffer::new(), &theme, title(&page), &page, usize::MAX).unwrap();
        assert_eq!((shown.rows, shown.top, shown.last_top + l.visible), (n, shown.last_top, n), "{}", theme.id);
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
    for page in [stats_of(shortest()), credits()] {
        let mut a = FrameBuffer::new();
        let mut b = FrameBuffer::new();
        let last = draw_about_page(&mut a, &theme, title(&page), &page, 1000).unwrap();
        draw_about_page(&mut b, &theme, title(&page), &page, last.last_top).unwrap();
        assert_eq!(last.top, last.last_top);
        assert!(a == b);
    }
}
