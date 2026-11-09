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
use pad_boards::Platform;
use pad_boards::haute42_cosmox::{BOARD, S13, S16};
use pad_boards::haute42_cosmox_m_ultra::{BOARD as M_ULTRA, C16_S};
use pad_core::{DpadMode, SocdMode};
use std::vec::Vec;

/// The Switch Pro's buttons in the firmware's row (18).
const COUNT: u8 = 18;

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
/// 2026-11-09): the live view in the main part with circles of at least
/// 15 px, the product under it, the status column on the right. No key
/// map: under the bar, every lit pixel is the live view's, the product
/// line's, or the column's.
#[test]
fn the_relay_screen_fits_in_every_theme() {
    let live = Live { sticks: [127, -128, -128, 127], buttons: 0b10_1010_1010_1010_1010, gyro: 255 };
    for s in screens() {
        let who = (s.theme.id, s.model.id, s.theme.inverted_bar, s.theme.sidebar);
        for (product, battery, live, rate) in [
            ("Pro Controller", Some(4), Some(live), "125/s"),
            ("", None, None, "0/s"),
            ("8BitDo Ultimate 2 Wireless Controller", Some(0), Some(Live::default()), "999/s"),
        ] {
            let v = RelayView { product, battery, rate, live, count: COUNT, unsaved: true };
            let mut fb = FrameBuffer::new();
            assert!(s.draw_relay(&mut fb, &v).unwrap(), "{who:?} {product}");
            let layout = s.relay_live_layout(COUNT);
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
        let wait = RelayView { product: "", battery: None, rate: "0/s", live: None, count: COUNT, unsaved: false };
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

/// A stick at its ends puts the dot inside its ring.
#[test]
fn the_stick_dot_stays_inside() {
    let area = Rectangle::new(Point::new(0, 0), Size::new(41, 36));
    let l = live_layout(area, COUNT);
    let mut rings = FrameBuffer::new();
    draw_live(&mut rings, area, COUNT, None).unwrap();
    let r = l.d / 2;
    for sticks in [[127, 127, -128, -128], [-128, 127, 127, -128], [0, 0, 0, 0], [127, 0, 0, -128]] {
        let mut fb = FrameBuffer::new();
        draw_live(&mut fb, area, COUNT, Some(&Live { sticks, buttons: 0, gyro: 0 })).unwrap();
        // The dots: what the rings alone do not have, above the buttons.
        let dots: Vec<_> = lit(&fb).into_iter().filter(|&(x, y)| y < l.left.y + l.d && !rings.get(x, y)).collect();
        assert!(dots.len() >= 6, "{sticks:?}: {dots:?}");
        for (x, y) in dots {
            let cx = if x < l.left.x + l.d { l.left.x + r } else { l.left.x + l.d + 3 + r };
            let (dx, dy) = (x - cx, y - (l.left.y + r));
            assert!(dx * dx + dy * dy < r * r, "{sticks:?}: {x},{y}");
        }
    }
}

/// A pressed button fills its cell; the gyro bar fills with the size.
#[test]
fn buttons_and_gyro_show() {
    let area = Rectangle::new(Point::new(0, 0), Size::new(128, 40));
    let l = live_layout(area, COUNT);
    let mut none = FrameBuffer::new();
    draw_live(&mut none, area, COUNT, Some(&Live::default())).unwrap();
    let mut a = FrameBuffer::new();
    draw_live(&mut a, area, COUNT, Some(&Live { buttons: 1 << 3, gyro: 255, ..Live::default() })).unwrap();
    let cell = l.buttons + Point::new(3 * 3, 0);
    assert!(a.get(cell.x, cell.y) && a.get(cell.x + 1, cell.y + 1) && !none.get(cell.x, cell.y));
    let g = l.gyro.top_left + Point::new(l.gyro.size.width as i32 - 2, 1);
    assert!(a.get(g.x, g.y) && !none.get(g.x, g.y));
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
        let live = Live { sticks: [100, 0, 0, -100], buttons: u32::MAX, gyro: 128 };
        assert!(draw_test_page(&mut fb, &theme, title, COUNT, Some(&live), &footer).unwrap(), "{who:?}");
        assert!(live_layout(test_area(&theme, &footer), COUNT).d >= 15, "{who:?}");
        for product in ["Pro Controller", "8BitDo Ultimate 2 Wireless Controller"] {
            let rows = [
                InfoRow { label: PRODUCT, value: product },
                InfoRow { label: STATE, value: "Not a controller" },
                InfoRow { label: BATTERY, value: "Charging" },
                InfoRow { label: FIRMWARE, value: "3.72" },
                InfoRow { label: RATE_LABEL, value: "125/s" },
            ];
            let title = Title::new(Some(&PAD_LINK_BAR), DEVICE, false);
            let mut fb = FrameBuffer::new();
            assert!(draw_info_page(&mut fb, &theme, title, &rows, &[]).unwrap(), "{who:?} {product}");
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
    use crate::menu::controller::{MODE, MODE_VALUES};
    use crate::menu::{Item, Row, draw_list_page, draw_titled_menu_list};
    let items = [
        Item { icon: &PAD_LINK, label: MODE, value: "Relay" },
        Item { icon: &INFO, label: DEVICE, value: "Not a controller" },
        Item { icon: &DPAD, label: TEST, value: "" },
    ];
    let note = [Part::Text("Relay on or off restarts")];
    for theme in theme_variants() {
        let who = (theme.id, theme.inverted_bar, theme.sidebar);
        for at in 0..3 {
            let mut fb = FrameBuffer::new();
            let title = Title::new(Some(&PAD_LINK_BAR), "Controller", true);
            assert!(draw_titled_menu_list(&mut fb, &theme, title, &items, at, 0).unwrap(), "{who:?}");
            let rows = MODE_VALUES.map(|v| Row {
                text: v,
                font: None,
                tag: if v == "Merge" { "later" } else { "" },
                checked: v == "Off",
            });
            let mut fb = FrameBuffer::new();
            let title = Title::new(Some(&PAD_LINK_BAR), MODE, true);
            assert!(draw_list_page(&mut fb, &theme, title, &rows, at, 0, &note).unwrap(), "{who:?}");
        }
    }
}
