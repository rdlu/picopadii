//! The tests of the added controller's screens (owner, 2026-11-08):
//! every theme, both bars, both sidebar styles, the S16, the S13 and the
//! C16-S.

use super::*;
use crate::buffer::FrameBuffer;
use crate::history::History;
use crate::menu::Part;
use crate::menu::controller::{
    BATTERY, DEVICE, FIRMWARE, InfoRow, PRODUCT, RATE_LABEL, STATE, TEST, draw_info_page, draw_test_page, test_area,
};
use crate::menu::tests::theme_variants;
use crate::names::Names;
use crate::screen::{IconText, Led, View};
use crate::system::{banner_title, draw_banner};
use crate::themes::{SidebarStyle, THEMES, Theme};
use padii_boards::Platform;
use padii_boards::haute42_cosmox::{BOARD, S13, S16};
use padii_boards::haute42_cosmox_m_ultra::{BOARD as M_ULTRA, C16_S};
use padii_core::{DpadMode, SocdMode};
use std::vec::Vec;

/// Every button pressed.
const ALL: u32 = (1 << 18) - 1;

fn screens() -> impl Iterator<Item = MainScreen> {
    THEMES.iter().flat_map(|t| {
        [(&BOARD, &S16), (&BOARD, &S13), (&M_ULTRA, &C16_S)].into_iter().flat_map(move |(b, m)| {
            [
                (false, SidebarStyle::Text),
                (true, SidebarStyle::Text),
                (false, SidebarStyle::Icons),
                (true, SidebarStyle::Icons),
            ]
            .into_iter()
            .map(move |(inv, sidebar)| {
                MainScreen::new(b, m, Theme { inverted_bar: inv, sidebar, ..**t }, Names::Platform(Platform::Switch))
            })
        })
    })
}

fn view<'a>(h: &'a History, host: Option<HostMark>) -> View<'a> {
    View {
        profile: 1,
        profile_name: "Tekken",
        unsaved: false,
        mode: "SwPro",
        pending: false,
        socd: SocdMode::LastWins,
        dpad_mode: DpadMode::Digital,
        led: Led::Level(60),
        pressed: 0,
        turbo: 0,
        history: h,
        host,
        name_ms: 0,
        bar_right: "",
    }
}

fn lit(fb: &FrameBuffer) -> Vec<(i32, i32)> {
    (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y))).filter(|&(x, y)| fb.get(x, y)).collect()
}

/// Every mark, with each battery level.
fn marks() -> impl Iterator<Item = HostMark> {
    HostKind::ALL.into_iter().flat_map(|kind| {
        [None, Some(0), Some(2), Some(4)].into_iter().map(move |battery| HostMark { kind, battery, lit: true })
    })
}

/// The mark takes the sidebar's last row and leaves the others as they
/// were; its word and its battery fit, right of the keys and between the
/// bar and the history, in every theme, bar and sidebar style.
#[test]
fn the_mark_fits_the_last_sidebar_row() {
    let h = History::default();
    for s in screens() {
        let l = &s.layout;
        let who = (s.theme.id, s.model.id, s.theme.inverted_bar, s.theme.sidebar);
        let mut plain = FrameBuffer::new();
        s.draw_body(&mut plain, &view(&h, None)).unwrap();
        // The rows above the last one: the same with a mark.
        let last = l.sidebar_lines as i32 - 1;
        let row_top = |i: i32| match l.icon_text {
            None => l.bar_h + 1 + i * l.sidebar_pitch,
            Some(_) => {
                let mid_h = l.hist_top - l.bar_h;
                l.bar_h + (mid_h - ((l.sidebar_lines as i32 - 1) * l.sidebar_pitch + 8)) / 2 + i * l.sidebar_pitch
            }
        };
        let text_x = l.sidebar_x + if l.icon_text.is_some() { icons::ICON_W + icons::ICON_GAP } else { 0 };
        // The ink of the last row may start above its line box (a font
        // whose glyphs are taller than its ascent): the word's own ink.
        let small = s.theme.small;
        let ink_top = |word: &str| match l.icon_text {
            None => l.bar_h + 1 + small.ascent as i32 + last * l.sidebar_pitch - small.ink(word).0,
            Some(_) => row_top(last).min(row_top(last) + 1 + small.ascent as i32 - small.ink(word).0),
        };
        for m in marks() {
            let mut fb = FrameBuffer::new();
            s.draw_body(&mut fb, &view(&h, Some(m))).unwrap();
            let top = ink_top(m.kind.text()).min(ink_top("LED 60%")).min(row_top(last));
            for (x, y) in lit(&fb) {
                if x >= l.sidebar_x && y < top {
                    assert!(plain.get(x, y), "{who:?} {m:?}: a pixel above the mark's row at {x},{y}");
                }
                if x >= l.sidebar_x && y >= l.bar_h {
                    assert!(y < l.hist_top, "{who:?} {m:?}: {x},{y}");
                }
            }
            // The rows above: nothing of them is gone.
            for (x, y) in lit(&plain) {
                if x >= l.sidebar_x && y < top {
                    assert!(fb.get(x, y), "{who:?} {m:?}: a pixel gone at {x},{y}");
                }
            }
            // The word fits; the battery too, but in the narrow icon
            // sidebars (Bars, Short), which leave it out when it does not.
            let word = HostMark { battery: None, ..m };
            assert!(text_x + mark_width(small, &word) <= WIDTH, "{who:?} {m:?}");
            if matches!(l.icon_text, None | Some(IconText::Full)) {
                let w = mark_width(small, &m);
                assert!(text_x + w <= WIDTH, "{who:?} {m:?}: {} px from {text_x}", w);
            }
            // The mark drew something in its row, and a dark half nothing.
            assert!(lit(&fb).iter().any(|&(x, y)| x >= l.sidebar_x && y >= row_top(last)), "{who:?} {m:?}");
            let mut dark = FrameBuffer::new();
            s.draw_body(&mut dark, &view(&h, Some(HostMark { lit: false, ..m }))).unwrap();
            assert!(
                !lit(&dark).iter().any(|&(x, y)| x >= l.sidebar_x && y >= row_top(last) && y < l.hist_top),
                "{who:?} {m:?}: the dark half"
            );
        }
        // Four rows: the mark is on the LED row.
        if l.sidebar_lines == 4 && l.icon_text == Some(IconText::Full) {
            assert_eq!(last, 3);
        }
    }
}

/// The relay screen fits in every theme, bar and sidebar style (owner,
/// 2026-11-09): the live view in the main part with places of at least
/// 15 px, the product under it, the status column on the right. No key
/// map: under the bar, every lit pixel is the live view's, the product
/// line's, or the column's.
#[test]
fn the_relay_screen_fits_in_every_theme() {
    let live = Live { sticks: [127, -128, -128, 127], buttons: 0b10_1010_1010_1010_1010, gyro: 255 };
    for s in screens() {
        let who = (s.theme.id, s.model.id, s.theme.inverted_bar, s.theme.sidebar);
        for (product, battery, live, rate, shape) in [
            ("Pro Controller", Some(4), Some(live), "125/s", PadShape::Symmetric),
            ("", None, None, "0/s", PadShape::Offset),
            ("8BitDo Ultimate 2 Wireless Controller", Some(0), Some(Live::default()), "999/s", PadShape::Symmetric),
        ] {
            let v = RelayView { product, battery, rate, live, shape, unsaved: true, note: None };
            let mut fb = FrameBuffer::new();
            assert!(s.draw_relay(&mut fb, &v).unwrap(), "{who:?} {product}");
            let layout = s.relay_live_layout(shape);
            assert!(layout.fits && layout.d >= 15, "{who:?}: {layout:?}");
            let a = s.relay_area();
            let rule = s.relay_rule_x();
            assert!(a.top_left.x + a.size.width as i32 <= rule, "{who:?}: the area overlaps the column");
            assert!(layout.gyro.bottom_right().unwrap().y < a.top_left.y + a.size.height as i32, "{who:?}");
            // Every lit pixel under the bar has its place.
            let product_top = s.relay_product_baseline() - i32::from(s.theme.small.ascent);
            for (x, y) in lit(&fb) {
                if y <= s.layout.bar_h {
                    continue;
                }
                let in_area = a.contains(Point::new(x, y));
                let in_product = y >= product_top && x < rule;
                let in_column = x >= rule;
                assert!(in_area || in_product || in_column, "{who:?}: a pixel at {x},{y} out of every part");
            }
            // The column's text fits it.
            let f = s.relay_status_font();
            for t in [LINK_LIVE, LINK_WAIT, "999/s"] {
                assert!(f.width(t) <= STATUS_W - 2, "{who:?}: {t}");
            }
        }
    }
}

/// The status column's link word follows the fresh report, and its rate
/// row shows the rate: the column differs between a live and a waiting
/// view, and the main part keeps no key map in either.
#[test]
fn the_status_column_follows_the_link() {
    for s in screens() {
        let wait = RelayView {
            product: "",
            battery: None,
            rate: "0/s",
            live: None,
            shape: PadShape::Symmetric,
            unsaved: false,
            note: None,
        };
        let live = RelayView { rate: "83/s", live: Some(Live::default()), battery: Some(4), ..wait };
        let (mut a, mut b) = (FrameBuffer::new(), FrameBuffer::new());
        s.draw_relay(&mut a, &wait).unwrap();
        s.draw_relay(&mut b, &live).unwrap();
        let rule = s.relay_rule_x();
        let column = |fb: &FrameBuffer| lit(fb).into_iter().filter(|&(x, y)| x > rule && y > s.layout.bar_h).count();
        assert!(column(&a) > 0 && column(&b) > 0, "{}", s.theme.id);
        let differs = (s.layout.bar_h + 1..HEIGHT).any(|y| (rule + 1..WIDTH).any(|x| a.get(x, y) != b.get(x, y)));
        assert!(differs, "{}: the column does not change", s.theme.id);
    }
}

/// The note in the product's place (2026-11-12, finding T8 of the stage 2
/// round: the relay screen hid the capture's mark): each note shows whole
/// in every theme, bar and sidebar style, in one font for every note, on
/// the product's line; the product does not show with it.
#[test]
fn the_relay_screens_note_fits_in_every_theme() {
    let notes = ["REC 1", "REC 4075", "REC full 8191", "REC save 8191", "REC fail", "REC next"];
    for s in screens() {
        let who = (s.theme.id, s.model.id, s.theme.inverted_bar, s.theme.sidebar);
        let f = s.relay_note_font();
        let width = s.relay_rule_x() - 2;
        for n in NOTE_SAMPLES {
            assert!(f.width(n) <= width, "{who:?}: {n}");
        }
        // The note's font is not taller than the product's: the line keeps
        // its place under the live view.
        assert!(f.ascent <= s.theme.small.ascent, "{who:?}");
        let product_top = s.relay_product_baseline() - i32::from(s.theme.small.ascent);
        let line = |fb: &FrameBuffer| {
            lit(fb).into_iter().filter(|&(x, y)| y >= product_top && x < s.relay_rule_x()).collect::<Vec<_>>()
        };
        let plain = RelayView {
            product: "Pro Controller",
            battery: Some(4),
            rate: "83/s",
            live: None,
            shape: PadShape::Symmetric,
            unsaved: false,
            note: None,
        };
        let mut a = FrameBuffer::new();
        assert!(s.draw_relay(&mut a, &plain).unwrap(), "{who:?}");
        for n in notes.iter().chain(NOTE_SAMPLES.iter()) {
            let mut b = FrameBuffer::new();
            assert!(s.draw_relay(&mut b, &RelayView { note: Some(n), ..plain }).unwrap(), "{who:?} {n}");
            assert_ne!(line(&a), line(&b), "{who:?}: {n} in the product's place");
            // The note whole: the last pixel of its text is where the font
            // ends it.
            let right = line(&b).iter().map(|&(x, _)| x).max().unwrap();
            assert!(right < 1 + f.width(n), "{who:?}: {n}");
            assert!(right >= f.width(n) - 4, "{who:?}: {n} is cut");
        }
    }
}

/// The places of each shape: the sticks' circles.
fn stick_places(l: &LiveLayout, shape: PadShape) -> [Point; 2] {
    let at = |part: PadPart| {
        let i = shape.places().iter().position(|p| *p == part).unwrap();
        l.places[i]
    };
    [at(PadPart::LeftStick), at(PadPart::RightStick)]
}

/// A stick at its ends puts the dot inside its ring, in each shape.
#[test]
fn the_stick_dot_stays_inside() {
    let area = Rectangle::new(Point::new(0, 0), Size::new(98, 38));
    for shape in PadShape::ALL {
        let l = live_layout(area, shape);
        assert!(l.fits, "{shape:?}: {l:?}");
        let mut rings = FrameBuffer::new();
        draw_live(&mut rings, area, shape, None).unwrap();
        let r = l.d / 2;
        let circles = stick_places(&l, shape);
        for sticks in [[127, 127, -128, -128], [-128, 127, 127, -128], [0, 0, 0, 0], [127, 0, 0, -128]] {
            let mut fb = FrameBuffer::new();
            draw_live(&mut fb, area, shape, Some(&Live { sticks, buttons: 0, gyro: 0 })).unwrap();
            // The dots: what the rings alone do not have.
            let dots: Vec<_> = lit(&fb).into_iter().filter(|&(x, y)| !rings.get(x, y)).collect();
            assert_eq!(dots.len(), 10, "{shape:?} {sticks:?}: {dots:?}");
            for (x, y) in dots {
                let inside = circles.iter().any(|c| {
                    let (dx, dy) = (x - (c.x + r), y - (c.y + r));
                    dx * dx + dy * dy < (r - 1) * (r - 1)
                });
                assert!(inside, "{shape:?} {sticks:?}: {x},{y}");
            }
        }
    }
}

/// The parts do not overlap: the four places, the shoulders, the small
/// buttons and the gyro bar, in areas of the relay's and the Test page's
/// sizes.
#[test]
fn the_parts_do_not_overlap() {
    for (w, h) in [(98, 38), (98, 33), (128, 40), (128, 30)] {
        let area = Rectangle::new(Point::new(1, 12), Size::new(w, h));
        let l = live_layout(area, PadShape::Symmetric);
        let size = Size::new(l.d as u32, l.d as u32);
        let mut parts: Vec<Rectangle> = l.places.iter().map(|p| Rectangle::new(*p, size)).collect();
        parts.extend(l.shoulders);
        parts.extend(l.small);
        parts.push(l.gyro);
        for (i, a) in parts.iter().enumerate() {
            let inside = area.intersection(a) == *a;
            assert!(!l.fits || inside, "{w}x{h}: part {i} {a:?} out of the area");
            for (j, b) in parts.iter().enumerate().skip(i + 1) {
                assert!(a.intersection(b).is_zero_sized(), "{w}x{h}: parts {i} and {j} overlap: {a:?} {b:?}");
            }
        }
    }
}

/// Each button shows in a place of its own when pressed, and only then;
/// the gyro bar fills with the value. Both shapes.
#[test]
fn each_button_shows_in_its_place() {
    let area = Rectangle::new(Point::new(0, 0), Size::new(128, 40));
    for shape in PadShape::ALL {
        let mut none = FrameBuffer::new();
        draw_live(&mut none, area, shape, Some(&Live::default())).unwrap();
        let mut seen: Vec<Vec<(i32, i32)>> = Vec::new();
        for b in PadButton::ALL {
            let mut fb = FrameBuffer::new();
            draw_live(&mut fb, area, shape, Some(&Live { buttons: b.bit(), ..Live::default() })).unwrap();
            let new: Vec<_> = lit(&fb).into_iter().filter(|&(x, y)| !none.get(x, y)).collect();
            assert!(!new.is_empty(), "{shape:?} {b:?}: nothing shows");
            for other in &seen {
                assert!(new.iter().all(|p| !other.contains(p)), "{shape:?} {b:?}: shares pixels");
            }
            seen.push(new);
        }
        let l = live_layout(area, shape);
        let mut full = FrameBuffer::new();
        draw_live(&mut full, area, shape, Some(&Live { gyro: 255, ..Live::default() })).unwrap();
        let g = l.gyro.top_left + Point::new(l.gyro.size.width as i32 - 2, 1);
        assert!(full.get(g.x, g.y) && !none.get(g.x, g.y), "{shape:?}");
    }
}

/// The face buttons are the Nintendo diamond (X top, A right, B bottom,
/// Y left) in the top right place; the D-pad is top left in the Pro 3's
/// shape and lower in the Pro Controller's.
#[test]
fn the_diamonds_are_where_the_controller_has_them() {
    let area = Rectangle::new(Point::new(0, 0), Size::new(98, 38));
    let centre_of = |shape: PadShape, b: PadButton| {
        let mut none = FrameBuffer::new();
        draw_live(&mut none, area, shape, Some(&Live::default())).unwrap();
        let mut fb = FrameBuffer::new();
        draw_live(&mut fb, area, shape, Some(&Live { buttons: b.bit(), ..Live::default() })).unwrap();
        let new: Vec<_> = lit(&fb).into_iter().filter(|&(x, y)| !none.get(x, y)).collect();
        let n = new.len() as i32;
        (new.iter().map(|p| p.0).sum::<i32>() / n, new.iter().map(|p| p.1).sum::<i32>() / n)
    };
    for shape in PadShape::ALL {
        let [x, a, b, y] = [PadButton::X, PadButton::A, PadButton::B, PadButton::Y].map(|k| centre_of(shape, k));
        assert!(x.1 < a.1 && a.1 < b.1 && y.0 < x.0 && x.0 < a.0, "{shape:?}: X {x:?} A {a:?} B {b:?} Y {y:?}");
        assert!(a.0 > 98 * 3 / 4, "{shape:?}: the face buttons at the right");
    }
    let up = |shape| centre_of(shape, PadButton::Up);
    let (sym, off) = (up(PadShape::Symmetric), up(PadShape::Offset));
    assert!(sym.0 < off.0 && sym.1 < off.1, "the D-pad: top left (Pro 3) {sym:?}, lower (Pro) {off:?}");
}

/// The Test page and the Device page fit in every theme, bar and sidebar
/// style; a product too long for the Device page is cut.
#[test]
fn the_controller_pages_fit_in_every_theme() {
    let footer = [Part::Text("A rumble "), Part::Dot, Part::Text(" Back")];
    for theme in theme_variants() {
        let who = (theme.id, theme.inverted_bar, theme.sidebar);
        let title = Title::new(Some(&PAD_LINK_BAR), TEST, true);
        let mut fb = FrameBuffer::new();
        let live = Live { sticks: [100, 0, 0, -100], buttons: ALL, gyro: 128 };
        for shape in PadShape::ALL {
            assert!(draw_test_page(&mut fb, &theme, title, shape, Some(&live), &footer).unwrap(), "{who:?}");
            assert!(live_layout(test_area(&theme, &footer), shape).d >= 15, "{who:?}");
        }
        let states = ["Not a controller", WAIT_FOR_LINK, PRESS_A_BUTTON];
        for (product, state) in
            ["Pro Controller", "8BitDo Ultimate 2 Wireless Controller"].into_iter().flat_map(|p| states.map(|s| (p, s)))
        {
            let rows = [
                InfoRow { label: PRODUCT, value: product },
                InfoRow { label: STATE, value: state },
                InfoRow { label: BATTERY, value: "Charging" },
                InfoRow { label: FIRMWARE, value: "3.72" },
                InfoRow { label: RATE_LABEL, value: "125/s" },
            ];
            let title = Title::new(Some(&PAD_LINK_BAR), DEVICE, false);
            let mut fb = FrameBuffer::new();
            assert!(draw_info_page(&mut fb, &theme, title, &rows, &[]).unwrap(), "{who:?} {product} {state}");
        }
    }
}

/// The banners' texts fit every theme: "Pro Controller linked" whole, a
/// long product cut to fit.
#[test]
fn the_banners_fit_in_every_theme() {
    for theme in THEMES.iter().copied() {
        assert_eq!(banner_title(theme, "Pro Controller"), "Pro Controller", "{}", theme.id);
        for (title, value) in [
            ("Pro Controller", "linked"),
            ("8BitDo Ultimate 2 Wireless Controller", "linked"),
            ("Controller", "lost"),
            ("Relay", "on"),
            ("Relay", "off"),
        ] {
            let t = banner_title(theme, title);
            let mut fb = FrameBuffer::new();
            assert!(draw_banner(&mut fb, theme, t, value).unwrap(), "{}: {title}", theme.id);
        }
    }
}

#[test]
fn cut_on_a_boundary() {
    let f = THEMES[0].small;
    assert_eq!(cut_to(f, "Pro Controller", 1000), "Pro Controller");
    assert_eq!(cut_to(f, "Pro Controller", 0), "");
    let w = f.width("Pro");
    assert_eq!(cut_to(f, "Pro Controller", w), "Pro");
    assert_eq!(cut_to(f, "Ünï", f.width("Ü")), "Ü");
}

/// The Controller submenu and its Mode page fit in every theme, bar and
/// sidebar style, with each line selected.
#[test]
fn the_controller_lists_fit_in_every_theme() {
    use crate::icons::{DPAD, INFO, PAD_LINK};
    use crate::menu::controller::{
        BUTTONS, DEAD_ZONE, DEAD_ZONE_SAMPLE, GYRO, MODE, MODE_VALUES, OFF, RUMBLE, STICKS, STICKS_VALUES,
    };
    use crate::menu::{Item, Row, draw_list_page, draw_titled_menu_list};
    let items = |state| {
        [
            Item { icon: &PAD_LINK, label: MODE, value: "Relay" },
            Item { icon: &INFO, label: DEVICE, value: state },
            Item { icon: &DPAD, label: TEST, value: "" },
            Item { icon: &DPAD, label: BUTTONS, value: OFF },
            Item { icon: &DPAD, label: STICKS, value: STICKS_VALUES[2] },
            Item { icon: &DPAD, label: DEAD_ZONE, value: DEAD_ZONE_SAMPLE },
            Item { icon: &DPAD, label: GYRO, value: OFF },
            Item { icon: &DPAD, label: RUMBLE, value: OFF },
        ]
    };
    let note = [Part::Text("Relay on or off restarts")];
    for theme in theme_variants() {
        let who = (theme.id, theme.inverted_bar, theme.sidebar);
        // The merge's lines scroll: the top keeps the cursor in view.
        for at in 0..8usize {
            for state in ["Not a controller", WAIT_FOR_LINK, PRESS_A_BUTTON] {
                let mut fb = FrameBuffer::new();
                let title = Title::new(Some(&PAD_LINK_BAR), "Controller", true);
                let items = items(state);
                let top = at.saturating_sub(crate::menu::VISIBLE - 1);
                assert!(draw_titled_menu_list(&mut fb, &theme, title, &items, at, top).unwrap(), "{who:?} {state}");
            }
            // The merge's values show when the Device line has no value:
            // the firmware drops a long state where it hides them.
            assert!(crate::menu::list_layout(&theme, &items("")).values, "{who:?}");
        }
        for at in 0..3 {
            let rows = MODE_VALUES.map(|v| Row { text: v, font: None, tag: "", checked: v == "Off" });
            let mut fb = FrameBuffer::new();
            let title = Title::new(Some(&PAD_LINK_BAR), MODE, true);
            assert!(draw_list_page(&mut fb, &theme, title, &rows, at, 0, &note).unwrap(), "{who:?}");
        }
    }
}

/// The small buttons (−, +, Capture, Home) are squares of 5 px, and a
/// press fills at least 3 × 3 pixels (owner, 2026-11-09: the 3 px squares
/// changed one pixel). On the relay screen and on the Test page, in every
/// theme, bar and sidebar style, both shapes; two rows above the lower
/// places, with no overlap.
#[test]
fn the_small_buttons_show_a_press() {
    let footer = [Part::Text("A rumble "), Part::Dot, Part::Text(" Back")];
    let relay = screens().map(|s| (s.theme.id, s.relay_area()));
    let test = theme_variants().map(|t| (t.id, test_area(&t, &footer)));
    let small = [PadButton::Minus, PadButton::Plus, PadButton::Capture, PadButton::Home];
    for (who, area) in relay.chain(test) {
        for shape in PadShape::ALL {
            let l = live_layout(area, shape);
            assert!(l.fits, "{who} {area:?}: {l:?}");
            for r in l.small {
                assert_eq!(r.size, Size::new(5, 5), "{who}");
            }
            // Two rows: − and + above Capture and Home, under the bar.
            assert_eq!(l.small[0].top_left.y, l.small[1].top_left.y, "{who}");
            assert!(l.small[2].top_left.y > l.small[0].top_left.y + 5, "{who}");
            assert!(l.small[0].top_left.y > l.gyro.bottom_right().unwrap().y, "{who}");
            let mut none = FrameBuffer::new();
            draw_live(&mut none, area, shape, Some(&Live::default())).unwrap();
            for (b, r) in small.into_iter().zip(l.small) {
                let mut fb = FrameBuffer::new();
                draw_live(&mut fb, area, shape, Some(&Live { buttons: b.bit(), ..Live::default() })).unwrap();
                let new: Vec<_> = lit(&fb).into_iter().filter(|&(x, y)| !none.get(x, y)).collect();
                assert_eq!(new.len(), 9, "{who} {b:?}: {new:?}");
                assert!(new.iter().all(|&(x, y)| r.contains(Point::new(x, y))), "{who} {b:?}");
            }
        }
    }
}
