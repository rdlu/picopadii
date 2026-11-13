//! Golden frames: the bytes of many screens, as hashes, made with the
//! per-pixel drawing of 2026-11-02 (before the page-byte drawing,
//! design §6.8.6). A change that moves one pixel fails here.
//!
//! The fixture is `golden-frames.txt` next to this file: one line per
//! group of cases, its name and the FNV-1a hash of its frame buffers. To write it
//! again (only for a change that means to move pixels):
//! `PAD_SCREEN_BLESS=1 cargo test -p padii-screen golden`.

use core::fmt::Write as _;
use std::string::String;
use std::vec::Vec;

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use padii_boards::Platform;
use padii_boards::haute42_cosmox::{BOARD, S13, S16};
use padii_boards::haute42_cosmox_m_ultra::{BOARD as M_ULTRA, C16_S};
use padii_core::{Buttons, Dpad, DpadMode, SocdMode};

use crate::buffer::FrameBuffer;
use crate::history::{History, MacroInputs, Presses};
use crate::icons::{QUICK_BAR, WARN_BAR};
use crate::screen::{Dash, Led, MAX_KEYS, MainScreen, View};
use crate::system::WhichKey;
use crate::themes::{HeldMark, SidebarStyle, THEMES, Theme};
use crate::{HEIGHT, Names, WIDTH};

const FIXTURE: &str = include_str!("golden-frames.txt");

const NAMES: [Names; 6] = [
    Names::Neutral,
    Names::Platform(Platform::Xbox),
    Names::Platform(Platform::Ps),
    Names::Platform(Platform::Ps3),
    Names::Platform(Platform::Switch),
    Names::Keys,
];

/// The bar and sidebar variants of a theme.
const STYLES: [(bool, SidebarStyle); 4] = [
    (false, SidebarStyle::Text),
    (true, SidebarStyle::Text),
    (false, SidebarStyle::Icons),
    (true, SidebarStyle::Icons),
];

/// FNV-1a, 64 bits.
pub(crate) fn hash(fb: &FrameBuffer) -> u64 {
    fb.pages().iter().flatten().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

/// ↓ ↘ → A, a pause, ↓+LB held (the preview's history).
fn sample() -> History {
    let (a, lb, none) = (Buttons::SOUTH, Buttons::TL, Buttons::NONE);
    let dr = Dpad(Dpad::DOWN.0 | Dpad::RIGHT.0);
    let mut h = History::default();
    for (t, d, b) in [
        (0, Dpad::DOWN, none),
        (100, dr, none),
        (200, Dpad::RIGHT, none),
        (250, Dpad::NONE, none),
        (300, Dpad::NONE, a),
        (350, Dpad::NONE, none),
        (1500, Dpad::DOWN, lb),
    ] {
        h.update(t, d, b);
    }
    h
}

/// B, A×12 released, ↓+RB×50 held.
fn turbo() -> History {
    let mut h = History::default();
    let mut p = Presses::NONE;
    h.update_counted(0, Dpad::NONE, Buttons::NONE, &p);
    h.update_counted(20, Dpad::NONE, Buttons::EAST, &p);
    h.update_counted(100, Dpad::NONE, Buttons::NONE, &p);
    h.update_counted(200, Dpad::NONE, Buttons::SOUTH, &p);
    p.buttons[0] = 11;
    h.update_counted(1300, Dpad::NONE, Buttons::SOUTH, &p);
    h.update_counted(1320, Dpad::NONE, Buttons::NONE, &p);
    h.update_counted(1400, Dpad::DOWN, Buttons::TR, &p);
    p.buttons[Buttons::TR.0.trailing_zeros() as usize] = 149;
    h.update_counted(1500, Dpad::DOWN, Buttons::TR, &p);
    h
}

/// B released, the macro's ↓ released, the macro's A held, LB held
/// (design §6.8.1, the macro mark).
pub(crate) fn macro_history() -> History {
    let mut h = History::default();
    let p = Presses::NONE;
    let (none, m) = (MacroInputs::NONE, |buttons, dpad| MacroInputs { buttons, dpad });
    let (a, lb) = (Buttons::SOUTH, Buttons::TL);
    h.update_with_macro(0, Dpad::NONE, Buttons::EAST, &p, none);
    h.update_with_macro(60, Dpad::NONE, Buttons::NONE, &p, none);
    h.update_with_macro(200, Dpad::DOWN, Buttons::NONE, &p, m(Buttons::NONE, Dpad::DOWN));
    h.update_with_macro(260, Dpad::NONE, Buttons::NONE, &p, none);
    h.update_with_macro(400, Dpad::NONE, a, &p, m(a, Dpad::NONE));
    h.update_with_macro(500, Dpad::NONE, a | lb, &p, m(a, Dpad::NONE));
    h
}

/// A full history: every arrow, combos, pauses, a turbo count, the
/// newest held.
fn long() -> History {
    let mut h = History::default();
    let mut p = Presses::NONE;
    let d = |a: Dpad, b: Dpad| Dpad(a.0 | b.0);
    let steps = [
        (Dpad::LEFT, Buttons::NONE),
        (d(Dpad::UP, Dpad::LEFT), Buttons::NONE),
        (Dpad::UP, Buttons::NORTH),
        (d(Dpad::UP, Dpad::RIGHT), Buttons::NONE),
        (Dpad::RIGHT, Buttons(Buttons::WEST.0 | Buttons::TR.0)),
        (d(Dpad::DOWN, Dpad::RIGHT), Buttons::NONE),
        (Dpad::DOWN, Buttons::START),
        (d(Dpad::DOWN, Dpad::LEFT), Buttons::TL),
        (Dpad::NONE, Buttons::EAST),
        (Dpad::NONE, Buttons::SOUTH),
    ];
    let mut t = 0;
    h.update_counted(t, Dpad::NONE, Buttons::NONE, &p);
    for (i, (dp, b)) in steps.into_iter().enumerate() {
        t += 100;
        h.update_counted(t, dp, b, &p);
        if i == 4 {
            p.buttons[Buttons::WEST.0.trailing_zeros() as usize] = 7;
            t += 30;
            h.update_counted(t, dp, b, &p);
        }
        t += 60;
        h.update_counted(t, Dpad::NONE, Buttons::NONE, &p);
        if i % 4 == 3 {
            t += 600;
            h.update_counted(t, Dpad::NONE, Buttons::NONE, &p);
        }
    }
    t += 100;
    h.update_counted(t, Dpad::DOWN, Buttons::SOUTH, &p);
    h
}

/// Every named button at once, after one plain press.
fn widest() -> History {
    let mut h = History::default();
    h.update(0, Dpad::NONE, Buttons::SOUTH);
    h.update(100, Dpad(Dpad::DOWN.0 | Dpad::LEFT.0), Buttons((1 << crate::names::NAMED) - 1));
    h
}

/// Learn mode: keys 0, 3 and 1 + 5 held.
fn keys() -> History {
    let mut h = History::default();
    h.update_keys(0, Dpad::NONE, 1);
    h.update_keys(100, Dpad::NONE, 0);
    h.update_keys(200, Dpad::NONE, 1 << 3);
    h.update_keys(300, Dpad::NONE, 0);
    h.update_keys(1000, Dpad::NONE, 1 << 1 | 1 << 5);
    h
}

/// Learn mode: every key at once, a text longer than the history keeps
/// (cut, drawn whole).
fn every_key() -> History {
    let mut h = History::default();
    h.update_keys(0, Dpad::NONE, 1);
    h.update_keys(100, Dpad::NONE, 0);
    h.update_keys(200, Dpad::NONE, u32::MAX);
    h
}

fn view<'a>(h: &'a History, n: usize) -> View<'a> {
    let base = View {
        profile: 1,
        profile_name: "Tekken",
        unsaved: false,
        mode: "XInput",
        pending: false,
        socd: SocdMode::Neutral,
        dpad_mode: DpadMode::Digital,
        led: Led::Off,
        pressed: 0,
        turbo: 0,
        history: h,
        host: None,
        name_ms: 0,
        bar_right: "",
    };
    match n {
        0 => base,
        1 => View {
            unsaved: true,
            pending: true,
            socd: SocdMode::LastWins,
            led: Led::Level(60),
            pressed: 0b101,
            turbo: 0b110,
            ..base
        },
        2 => View {
            profile: 16,
            profile_name: "A very long profile name, cut",
            unsaved: true,
            mode: "Switch",
            socd: SocdMode::UpPriority,
            dpad_mode: DpadMode::LeftStick,
            led: Led::Level(100),
            pressed: 0xFFFF_FFFF,
            turbo: 0x0000_F00F,
            ..base
        },
        _ => View {
            profile: 7,
            profile_name: "",
            mode: "Kbd",
            socd: SocdMode::Off,
            dpad_mode: DpadMode::RightStick,
            led: Led::Level(5),
            pressed: 0x5A5A,
            turbo: 0xFFFF_FFFF,
            ..base
        },
    }
}

/// Every case: its name and its frame.
pub(crate) fn cases(mut each: impl FnMut(&str, &dyn Fn(&mut FrameBuffer))) {
    let histories = [("empty", History::default()), ("sample", sample()), ("turbo", turbo()), ("long", long())];
    let widest = widest();
    let keys = keys();
    let every = every_key();
    let mut name = String::new();
    for t in THEMES {
        // The C16-S: four pill keys (2026-11-03).
        for (board, model) in [(&BOARD, &S16), (&BOARD, &S13), (&M_ULTRA, &C16_S)] {
            for names in NAMES {
                for (inv, sidebar) in STYLES {
                    let s = MainScreen::new(board, model, Theme { inverted_bar: inv, sidebar, ..**t }, names);
                    for (hn, h) in &histories {
                        let h = if names == Names::Keys && *hn == "sample" { &keys } else { h };
                        for v in 0..4 {
                            name.clear();
                            let _ = write!(name, "main {} {} {names:?} {inv} {sidebar:?} / {hn} v{v}", t.id, model.id);
                            each(&name, &|fb| s.draw(fb, &view(h, v)).expect("infallible"));
                        }
                    }
                    for mark in HeldMark::ALL {
                        let last = if names == Names::Keys { ("every", &every) } else { ("widest", &widest) };
                        for (hn, h) in [("long", &histories[3].1), ("turbo", &histories[2].1), last] {
                            name.clear();
                            let _ = write!(
                                name,
                                "history {} {} {names:?} {inv} {sidebar:?} / {mark:?} {hn}",
                                t.id, model.id
                            );
                            each(&name, &|fb| {
                                fb.clear(BinaryColor::Off).expect("infallible");
                                s.draw_history(fb, h, mark, HEIGHT).expect("infallible");
                            });
                        }
                    }
                }
            }
        }
        // The macro mark (2026-11-10): each held mark, dashed and dotted,
        // and the main screen.
        let macros = macro_history();
        for dash in [Dash::MACRO, Dash::DOTS] {
            for mark in HeldMark::ALL {
                let mut s = MainScreen::new(&BOARD, &S16, Theme { held: mark, ..**t }, Names::Platform(Platform::Xbox));
                s.macro_dash = dash;
                name.clear();
                let _ = write!(name, "macro {} / {mark:?} {dash:?}", t.id);
                each(&name, &|fb| s.draw(fb, &view(&macros, 1)).expect("infallible"));
            }
        }
        for (inv, sidebar) in STYLES {
            let theme = Theme { inverted_bar: inv, sidebar, ..**t };
            let tag = |name: &mut String, what: &str| {
                name.clear();
                let _ = write!(name, "pages {} {inv} {sidebar:?} / {what}", t.id);
            };
            let h = &histories[1].1;
            for v in 0..4 {
                tag(&mut name, "zen");
                let _ = write!(name, " v{v}");
                each(&name, &|fb| {
                    crate::draw_zen(fb, &theme, &view(h, v)).expect("infallible");
                });
            }
            let s = MainScreen::new(&BOARD, &S16, theme, Names::Platform(Platform::Xbox));
            tag(&mut name, "banner");
            each(&name, &|fb| {
                s.draw(fb, &view(h, 1)).expect("infallible");
                crate::draw_banner(fb, &theme, "SOCD", "last wins").expect("infallible");
            });
            tag(&mut name, "banner-dim");
            each(&name, &|fb| {
                s.draw(fb, &view(h, 0)).expect("infallible");
                crate::draw_banner_marked(fb, &theme, "LED brightness", "15%", Some(&WARN_BAR)).expect("infallible");
            });
            tag(&mut name, "text-page");
            each(&name, &|fb| {
                crate::draw_text_page(fb, &theme, &["Unsaved changes", "A2: save", "P3 again: discard"])
                    .expect("infallible");
            });
            for model in [&S16, &S13] {
                let texts = ["Col-", "Col+", "Bri-", "Bri+", "Mode", "SOCD", "Dpad", "LED", "Efx", "ZEN", "Save"];
                let mut labels = [""; MAX_KEYS];
                for (i, l) in labels.iter_mut().enumerate().take(model.keys.len()) {
                    *l = texts[i % texts.len()];
                }
                let Some(wk) = WhichKey::new(model, &theme, &labels, Some(&QUICK_BAR), "Quick settings") else {
                    continue;
                };
                tag(&mut name, "which-key");
                let _ = write!(name, " {}", model.id);
                each(&name, &|fb| {
                    wk.draw(fb, &theme, Some(&QUICK_BAR), "Quick settings", true, &labels, 0b1001, 0b10_0100)
                        .expect("infallible");
                    wk.draw_note(fb, "to be defined").expect("infallible");
                });
            }
        }
    }
    // Text off the screen's edges: clipped, not wrapped.
    for t in THEMES {
        for (x, y) in [(-5, 3), (WIDTH - 9, 5), (40, -2), (60, HEIGHT + 3), (3, HEIGHT - 1)] {
            name.clear();
            let _ = write!(name, "edge {} / {x} {y}", t.id);
            each(&name, &|fb| {
                fb.clear(BinaryColor::Off).expect("infallible");
                t.bar.draw(fb, "Hg↖", Point::new(x, y), BinaryColor::On).expect("infallible");
                t.small.draw(fb, "Wy→", Point::new(x, y + 9), BinaryColor::On).expect("infallible");
            });
        }
    }
    #[cfg(all(feature = "modern-b", any(feature = "tiny8", feature = "arcade")))]
    game_cases(&mut name, &mut each, &histories[1].1);
}

/// The game screen (design §6.8.8, 2026-11-06): each theme and bar, the
/// flow and positions, idle and pressed, a scrolled name, no icon; the
/// zen logo and a raw splash.
#[cfg(all(feature = "modern-b", any(feature = "tiny8", feature = "arcade")))]
fn game_cases(name: &mut String, each: &mut impl FnMut(&str, &dyn Fn(&mut FrameBuffer)), h: &History) {
    use crate::game::{Action, GameData, GameFrame, GameIcon, GameScreen, InputSet, LabelFont, Place, Pos, place};
    let mut large = [0u8; 20];
    let mut small = [0u8; 8];
    // Rings: the frame of each icon.
    for x in 0..10 {
        let edge = x == 0 || x == 9;
        large[x] = if edge { 0xFF } else { 0x01 };
        large[10 + x] = if edge { 0x03 } else { 0x02 };
    }
    for (x, b) in small.iter_mut().enumerate() {
        *b = if x == 0 || x == 7 { 0xFF } else { 0x81 };
    }
    let a = |input, short, long| Action { input: Some(input), place: Place::Flow, short, long };
    let flow = [
        a(0, "JUMP", "Jump"),
        a(1, "ATK", "Attack"),
        a(2, "DASH", "Dash"),
        a(3, "Q@#", "Quick"),
        Action { place: Place::HistoryOnly, short: "", ..a(4, "", "Map") },
        a(5, "<=>", "Swap"),
        Action { input: None, ..a(6, "8", "Eight") },
    ];
    let at = |x, y| Place::At(Pos { x, y });
    let fixed = [
        Action { place: at(0, 0), ..a(0, "LP", "Light Punch") },
        Action { place: at(110, 26), ..a(1, "HK", "Heavy Kick") },
        Action { place: at(50, 13), ..a(2, "PARR", "Drive Parry") },
        Action { place: Place::HistoryOnly, ..a(3, "", "Pause") },
    ];
    let icon = GameIcon { large: Some(&large), small: Some(&small) };
    let cases: [(&str, GameData, u32, u32); 4] = [
        ("flow", GameData { name: "Hollow Knight", icon, font: None, actions: &flow }, 0, 0),
        ("pressed", GameData { name: "Hollow Knight", icon, font: None, actions: &flow }, 0b10_0011, 0),
        ("scrolled", GameData { name: "A long game name that scrolls", icon, font: None, actions: &flow }, 1, 2000),
        (
            "tiny8",
            GameData { name: "SF6", icon: GameIcon::default(), font: Some(LabelFont::Tiny8), actions: &fixed },
            0b101,
            0,
        ),
    ];
    for t in THEMES {
        for inv in [false, true] {
            let theme = Theme { inverted_bar: inv, ..**t };
            let s = GameScreen::new(&BOARD, &S16, theme, Names::Platform(Platform::Xbox));
            for (what, data, pressed, ms) in &cases {
                name.clear();
                let _ = write!(name, "game {} {inv} / {what}", t.id);
                let placed = place(data.font, data.actions).expect("a valid profile");
                each(name, &|fb| {
                    let pressed = InputSet::from_mask(*pressed);
                    let frame = GameFrame { mode: "XIn++", pressed: &pressed, history: h, name_ms: *ms };
                    s.draw(fb, data, &placed, &frame).expect("infallible");
                });
            }
            let mut logo = [0u8; crate::zen::LOGO_BYTES];
            for (i, b) in logo.iter_mut().enumerate() {
                *b = (i as u8).wrapping_mul(37);
            }
            name.clear();
            let _ = write!(name, "game {} {inv} / zen-logo", t.id);
            each(name, &|fb| {
                crate::zen::draw_zen_logo(fb, &theme, &view(h, 1), &logo).expect("infallible");
            });
        }
    }
    let mut raw = [0u8; crate::buffer::SPLASH_BYTES];
    for (i, b) in raw.iter_mut().enumerate() {
        *b = (i as u8).wrapping_mul(13) ^ 0x5A;
    }
    each("game splash", &|fb| *fb = FrameBuffer::from_raw(&raw));
}

/// The hash of each group of cases (the name before ` / `), in order.
fn groups() -> Vec<String> {
    let mut out: Vec<(String, u64)> = Vec::new();
    cases(|name, draw| {
        let mut fb = FrameBuffer::new();
        draw(&mut fb);
        let group = name.split(" / ").next().unwrap_or(name);
        let h = hash(&fb);
        match out.last_mut() {
            Some((g, acc)) if g == group => *acc = (*acc ^ h).wrapping_mul(0x100_0000_01b3),
            _ => out.push((String::from(group), h)),
        }
    });
    out.into_iter().map(|(g, h)| std::format!("{g} {h:016x}")).collect()
}

#[test]
fn golden_frames() {
    let got = groups();
    if std::env::var_os("PAD_SCREEN_BLESS").is_some() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/golden-frames.txt");
        let mut text = got.join("\n");
        text.push('\n');
        std::fs::write(path, text).expect("write the fixture");
        return;
    }
    let want: Vec<&str> = FIXTURE.lines().collect();
    assert_eq!(got.len(), want.len(), "the number of groups");
    let wrong: Vec<_> = got.iter().zip(&want).filter(|(g, w)| g.as_str() != **w).map(|(g, _)| g).collect();
    assert!(wrong.is_empty(), "{} of {} groups differ, first: {:?}", wrong.len(), got.len(), wrong.first());
}

/// The draw time on the host, per theme: the main screen with a long
/// history (as `Main::draw` in the firmware: `MainScreen::draw` and the `USB`
/// text), and one history update. Run it in a release build:
/// `cargo test --release -p padii-screen bench -- --ignored --nocapture`.
#[test]
#[ignore = "a timing, not a check"]
fn bench_main_screen() {
    use std::time::Instant;
    const N: u32 = 2000;
    let h = long();
    let mut fb = FrameBuffer::new();
    let mut total = 0.0;
    for t in THEMES {
        let s = MainScreen::new(&BOARD, &S16, **t, Names::Platform(Platform::Xbox));
        let v = view(&h, 1);
        let start = Instant::now();
        for _ in 0..N {
            s.draw(&mut fb, core::hint::black_box(&v)).expect("infallible");
            let x = WIDTH - 1 - t.small.width("USB");
            t.small.draw(&mut fb, "USB", Point::new(x, s.layout.bar_baseline), BinaryColor::On).expect("infallible");
            core::hint::black_box(&fb);
        }
        let draw = start.elapsed().as_nanos() as f64 / f64::from(N) / 1000.0;
        total += draw;
        let start = Instant::now();
        for _ in 0..N {
            s.draw_history(&mut fb, core::hint::black_box(&h), t.held, HEIGHT).expect("infallible");
            core::hint::black_box(&fb);
        }
        let history = start.elapsed().as_nanos() as f64 / f64::from(N) / 1000.0;
        std::println!("{:10} draw {draw:7.2} us, of it the history line {history:7.2} us", t.id);
    }
    std::println!("mean       draw {:7.2} us", total / THEMES.len() as f64);
    let mut h = long();
    let p = Presses::NONE;
    let start = Instant::now();
    for i in 0..N * 10 {
        h.update_counted(core::hint::black_box(10_000 + i * 20), Dpad::DOWN, Buttons::SOUTH, &p);
    }
    let update = start.elapsed().as_nanos() as f64 / f64::from(N * 10) / 1000.0;
    std::println!("history update {update:7.3} us");
}

/// The draw time on the host of the game screen (design §6.8.8): 28
/// and 9 Tiny8 labels with some pressed, the long history with labels, a
/// scrolled name; compare it with the main screen's
/// (`bench_main_screen`). Run it in a release build:
/// `cargo test --release -p padii-screen bench -- --ignored --nocapture`.
#[test]
#[ignore = "a timing, not a check"]
#[cfg(all(feature = "modern-b", any(feature = "tiny8", feature = "arcade")))]
fn bench_game_screen() {
    use crate::game::{Action, GameData, GameFrame, GameIcon, GameScreen, InputSet, LabelFont, Place, place};
    use std::time::Instant;
    const N: u32 = 2000;
    const SHORT: [&str; 4] = ["JUMP", "ATK", "DASH", "Q@#"];
    let h = long();
    let icon = [0xA5u8; 20];
    let pressed = InputSet::from_mask(0x0F0F);
    for n in [28u8, 9] {
        let actions: Vec<Action> = (0..n)
            .map(|i| Action {
                input: Some(i),
                place: Place::Flow,
                short: SHORT[usize::from(i) % 4],
                long: "A long label 16c",
            })
            .collect();
        let placed = place(Some(LabelFont::Tiny8), &actions).expect("a valid profile");
        let data = GameData {
            name: "A long game name that scrolls",
            icon: GameIcon { large: Some(&icon), small: None },
            font: Some(LabelFont::Tiny8),
            actions: &actions,
        };
        let mut fb = FrameBuffer::new();
        let mut total = 0.0;
        for t in THEMES {
            let s = GameScreen::new(&BOARD, &S16, **t, Names::Platform(Platform::Xbox));
            let frame = GameFrame { mode: "Xbox", pressed: &pressed, history: &h, name_ms: 2000 };
            let start = Instant::now();
            for _ in 0..N {
                s.draw(&mut fb, core::hint::black_box(&data), &placed, &frame).expect("infallible");
                core::hint::black_box(&fb);
            }
            let draw = start.elapsed().as_nanos() as f64 / f64::from(N) / 1000.0;
            total += draw;
            std::println!("{:10} game draw, {n} labels {draw:7.2} us", t.id);
        }
        std::println!("mean       game draw, {n} labels {:7.2} us", total / THEMES.len() as f64);
    }
}
