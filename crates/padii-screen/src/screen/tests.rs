//! The tests of the main screen.

use super::*;
use crate::buffer::FrameBuffer;
use crate::history::MacroInputs;
use crate::themes::THEMES;
use padii_boards::Platform;
use padii_boards::haute42_cosmox::{BOARD, S13, S16};
use padii_boards::haute42_cosmox_m_ultra::{BOARD as M_ULTRA, C16_S};
use padii_core::Buttons;
use std::string::String;
use std::vec::Vec;

const NAMES: [Names; 6] = [
    Names::Neutral,
    Names::Platform(Platform::Xbox),
    Names::Platform(Platform::Ps),
    Names::Platform(Platform::Ps3),
    Names::Platform(Platform::Switch),
    Names::Keys,
];

/// The S16 and the S13 (round keys), and the C16-S (four pills).
fn screens() -> impl Iterator<Item = MainScreen> {
    THEMES.iter().flat_map(|t| {
        [(&BOARD, &S16), (&BOARD, &S13), (&M_ULTRA, &C16_S)].into_iter().flat_map(move |(b, m)| {
            NAMES.into_iter().flat_map(move |p| {
                [(false, SidebarStyle::Text), (true, SidebarStyle::Text), (false, SidebarStyle::Icons)]
                    .into_iter()
                    .map(move |(inv, sidebar)| MainScreen::new(b, m, Theme { inverted_bar: inv, sidebar, ..**t }, p))
            })
        })
    })
}

/// The look of each key of `s`.
fn look(s: &MainScreen, i: usize) -> KeyLook<'_> {
    s.key_look(i).unwrap()
}

#[test]
fn every_theme_fits_without_overlap() {
    assert!(!THEMES.is_empty());
    for s in screens() {
        let l = &s.layout;
        let who = (s.theme.id, s.model.id, s.names);
        // Bar, middle, history: in order.
        let (up, down) = s.theme.bar.ink(BAR_INK);
        assert!(l.bar_baseline - up >= 1 && l.bar_baseline + down.max(1) < l.bar_h, "{who:?}: bar ink");
        assert!(l.bar_h < l.hist_top, "{who:?}");
        assert_eq!(l.hist_baseline + l.hist_ink.1 + s.theme.held.margins().1, HEIGHT, "{who:?}");
        // The keys: in the map, clear of the sidebar, and not touching.
        // Known gap: the S13's six small keys (15 mm apart) need about
        // 43 rows for 5 px shapes with a gap; no theme leaves that, so
        // its keys touch (open: smaller small-key shapes). The C16-S's
        // keys are as close (its small keys 21 mm apart, its pills
        // 24 mm wide: unverified data): they touch in all but one theme.
        // Touch, never overlap: no pixel is inside two keys, but for the
        // C16-S's round keys (below).
        assert!(l.keys_fit || s.model.id == S13.id || s.model.id == C16_S.id, "{who:?}: {l:?}");
        for i in 0..s.model.keys.len() {
            for j in i + 1..s.model.keys.len() {
                let (a, b, d) = (look(&s, i), look(&s, j), l.centres[j] - l.centres[i]);
                let h = a.half();
                let shared = (-h..=h).any(|y| (-h..=h).any(|x| a.inside(x, y) && b.inside(x - d.x, y - d.y)));
                // Known: the C16-S's round Up and L1 overlap in the
                // shortest maps (its guessed small-key row takes rows).
                let round = !a.is_long_pill() && !b.is_long_pill();
                assert!(!shared || round && s.model.id == C16_S.id, "{who:?}: keys {i} and {j} overlap");
            }
        }
        for i in 0..s.model.keys.len() {
            let (rx, ry) = look(&s, i).reach();
            let c = l.centres[i];
            assert!(c.x - rx >= 0 && c.x + rx < l.sidebar_x - 1, "{who:?}: key {i} {c:?}");
            assert!(c.y - ry >= l.bar_h && c.y + ry < l.hist_top, "{who:?}: key {i} {c:?} {l:?}");
        }
        // The sidebar: at least 3 lines, and every pixel of its widest
        // lines between the bar and the history, right of the keys.
        assert!(l.sidebar_lines >= 3, "{who:?}: {l:?}");
        let h = History::default();
        for (mode, led) in [("XInput", Led::Level(88)), ("Switch", Led::Off), ("Kbd", Led::Level(100))] {
            let v = View { mode, led, socd: SocdMode::UpPriority, pending: true, ..view(&h) };
            let mut fb = FrameBuffer::new();
            s.draw_sidebar(&mut fb, &v).unwrap();
            for y in 0..HEIGHT {
                for x in (0..WIDTH).filter(|&x| fb.get(x, y)) {
                    let inside = x >= l.sidebar_x && y >= l.bar_h && y < l.hist_top && x < WIDTH;
                    assert!(inside, "{who:?} {:?}: sidebar pixel at {x},{y}", s.theme.sidebar);
                }
            }
        }
        // Nothing is cut at the right edge.
        let text_x = l.sidebar_x + if l.icon_text.is_some() { ICON_W + ICON_GAP } else { 0 };
        for line in sidebar_samples(l.icon_text).chain(["LED 88%"]) {
            let short = l.icon_text.is_some_and(|t| t != IconText::Full) && line.starts_with("LED");
            assert!(short || text_x + s.theme.small.width(line) <= WIDTH, "{who:?}: {line} cut");
        }
    }
}

/// The S16's thumb Up key is jumbo: in every shipping theme and
/// sidebar it gets the shape above the large one, and the keys keep
/// their gap.
#[test]
fn the_s16_jumbo_key_is_bigger_in_every_theme() {
    use padii_boards::Size as KeySize;
    use padii_boards::haute42_cosmox::keys;
    let up = S16.keys.iter().position(|k| k.id == keys::UP).unwrap();
    assert_eq!(S16.keys[up].size, KeySize::Jumbo);
    for s in screens().filter(|s| s.model.id == "haute42-s16") {
        let l = &s.layout;
        let who = (s.theme.id, s.theme.inverted_bar, s.theme.sidebar, s.names);
        assert!(l.keys_fit, "{who:?}");
        assert_ne!(l.shapes, ShapeKind::CompactNoJumbo, "{who:?}");
        let set = l.shapes.set();
        assert_eq!(set.shape(KeySize::Jumbo).size(), set.shape(KeySize::Large).size() + 2, "{who:?}");
        // Drawn: pressed, the jumbo key fills its whole shape.
        let mut fb = FrameBuffer::new();
        let h = History::default();
        s.draw(&mut fb, &View { pressed: 1 << up, turbo: 0, ..view(&h) }).unwrap();
        let c = l.centres[up];
        let r = set.shape(KeySize::Jumbo).size() / 2;
        assert!(fb.get(c.x, c.y - r) && fb.get(c.x, c.y + r), "{who:?}");
        assert!(fb.get(c.x - r, c.y) && fb.get(c.x + r, c.y), "{who:?}");
    }
}

/// The S16's Turbo key (GPIO 14): drawn in every shipping theme and
/// sidebar, in the small-key row above Left, the keys still keeping
/// their gap. It sits on the corner of the map's span (Left's x, the
/// row's y), so it does not change the scale.
#[test]
fn the_s16_turbo_key_fits_in_every_theme() {
    use padii_boards::haute42_cosmox::keys;
    let at = |id| S16.keys.iter().position(|k| k.id == id).unwrap();
    let (turbo, left, a2) = (at(keys::TURBO), at(keys::LEFT), at(keys::A2));
    for s in screens().filter(|s| s.model.id == "haute42-s16") {
        let l = &s.layout;
        let who = (s.theme.id, s.theme.inverted_bar, s.theme.sidebar, s.names);
        assert!(l.keys_fit, "{who:?}");
        let (t, lf, a) = (l.centres[turbo], l.centres[left], l.centres[a2]);
        assert_eq!(t.y, a.y, "{who:?}: in the small-key row");
        assert_eq!(t.x, lf.x, "{who:?}: above Left");
        assert!(t.y < lf.y, "{who:?}");
        // Drawn pressed: its centre is lit.
        let mut fb = FrameBuffer::new();
        let h = History::default();
        s.draw(&mut fb, &View { pressed: 1 << turbo, turbo: 0, ..view(&h) }).unwrap();
        assert!(fb.get(t.x, t.y), "{who:?}");
    }
}

/// Turbo marks (round 12): in every theme, sidebar and model, a key
/// with turbo on shows the inner ring, pressed or not, and the ring
/// stays inside the key's own shape (nothing else changes).
#[test]
fn turbo_marks_show_in_every_theme() {
    let h = History::default();
    for s in screens() {
        let l = &s.layout;
        let who = (s.theme.id, s.model.id, s.theme.inverted_bar, s.theme.sidebar);
        let all = (1u32 << s.model.keys.len()) - 1;
        for pressed in [0, all] {
            let draw = |turbo| {
                let mut fb = FrameBuffer::new();
                s.draw(&mut fb, &View { pressed, turbo, ..view(&h) }).unwrap();
                fb
            };
            let (plain, marked) = (draw(0), draw(all));
            assert!(l.centres.len() >= s.model.keys.len(), "{who:?}: a key has no centre");
            for (i, &c) in l.centres.iter().enumerate().take(s.model.keys.len()) {
                let half = look(&s, i).half();
                let mut differs = 0;
                for y in c.y - half..=c.y + half {
                    for x in c.x - half..=c.x + half {
                        differs += i32::from(plain.get(x, y) != marked.get(x, y));
                    }
                }
                assert!(differs > 0, "{who:?}: key {i} pressed {pressed}: no mark");
            }
            // Outside the keys' boxes the two frames are the same.
            for y in 0..HEIGHT {
                for x in 0..WIDTH {
                    if plain.get(x, y) == marked.get(x, y) {
                        continue;
                    }
                    let in_a_key = (0..s.model.keys.len()).any(|i| {
                        let (c, half) = (l.centres[i], look(&s, i).half());
                        (x - c.x).abs() <= half && (y - c.y).abs() <= half
                    });
                    assert!(in_a_key, "{who:?}: mark pixel at {x},{y} outside the keys");
                }
            }
        }
    }
}

/// The C16-S's four pills: in every theme, drawn as pills (longer along
/// the model's angle than across it). `every_theme_fits_without_overlap`
/// checks that they are in the key map and overlap no other key.
#[test]
fn the_c16_s_pills_in_every_theme() {
    let pills: Vec<usize> =
        (0..C16_S.keys.len()).filter(|&i| matches!(C16_S.keys[i].shape, padii_boards::Shape::Pill { .. })).collect();
    assert_eq!(pills.len(), 4);
    let h = History::default();
    let mut trims = Vec::new();
    for s in screens().filter(|s| s.model.id == C16_S.id) {
        let l = &s.layout;
        let who = (s.theme.id, s.theme.inverted_bar, s.theme.sidebar, s.names);
        assert_eq!(l.pills.count(), 2, "{who:?}: two angles, one length");
        let large = l.shapes.set().large.size();
        for (i, k) in C16_S.keys.iter().enumerate() {
            let KeyLook::Pill(p) = look(&s, i) else {
                assert!(!pills.contains(&i), "{who:?}: key {i} is round");
                continue;
            };
            let padii_boards::Shape::Pill { angle, .. } = k.shape else { panic!("{who:?}: key {i} is no pill") };
            let (width, length, a) = p.size();
            assert_eq!((width, a), (large, angle), "{who:?}: key {i}");
            // 39 mm on 24 mm keys: about 1.6 times the width, less the
            // layout's trim (the last resort when keys touch).
            let full = crate::keys::pill::pill_length(width, 390, 240);
            assert_eq!(length, (full - 2 * i32::from(l.pills.trim())).max(width), "{who:?}: key {i}");
            trims.push((s.theme.id, s.names, l.pills.trim(), l.keys_fit));
            // Pressed less normal: the pill's inside. Along the model's
            // axis it reaches near the ends; across it, the width only.
            let draw = |pressed| {
                let mut fb = FrameBuffer::new();
                s.draw(&mut fb, &View { pressed, turbo: 0, ..view(&h) }).unwrap();
                fb
            };
            let (normal, pressed) = (draw(0), draw(1 << i));
            let c = l.centres[i];
            let (cos, sin) = (f64::from(angle).to_radians().cos(), f64::from(angle).to_radians().sin());
            let (mut along, mut across) = (0f64, 0f64);
            for y in 0..HEIGHT {
                for x in (0..WIDTH).filter(|&x| pressed.get(x, y) && !normal.get(x, y)) {
                    let (dx, dy) = (f64::from(x - c.x), f64::from(y - c.y));
                    along = along.max((dx * cos + dy * sin).abs());
                    across = across.max((dy * cos - dx * sin).abs());
                }
            }
            let (length, width) = (f64::from(length), f64::from(width));
            assert!(along >= length / 2.0 - 2.5, "{who:?}: key {i} along {along}");
            assert!(across <= width / 2.0 - 0.5, "{who:?}: key {i} across {across}");
        }
    }
    // Today: full length, or 2 px shorter where a pill would overlap.
    assert!(trims.iter().all(|t| t.2 <= 1), "{trims:?}");
    assert!(trims.iter().any(|t| t.2 == 0), "{trims:?}");
}

/// Every model of every board: each pill key gets a pill bitmap (no
/// more different pills than `MAX_PILLS`), and the screen draws.
#[test]
fn every_model_draws_its_pills() {
    let h = sample_history();
    for board in padii_boards::BOARDS {
        for model in board.models {
            for t in THEMES {
                let s = MainScreen::new(board, model, **t, Names::Platform(Platform::Xbox));
                for (i, k) in model.keys.iter().enumerate().filter(|(_, k)| k.face == padii_boards::Face::Top) {
                    let pill = matches!(k.shape, padii_boards::Shape::Pill { .. });
                    assert_eq!(pill, matches!(look(&s, i), KeyLook::Pill(_)), "{} {} key {i}", t.id, model.id);
                }
                let mut fb = FrameBuffer::new();
                s.draw(&mut fb, &view(&h)).unwrap();
            }
        }
    }
}

/// A model with no jumbo key never gets the no-jumbo fallback, and
/// one whose jumbo key does not fit falls back to it.
#[test]
fn jumbo_fallback() {
    for s in screens().filter(|s| s.model.id == "haute42-s13") {
        // The S13 keys touch anyway (see above): the last resort.
        assert_eq!(s.layout.shapes, ShapeKind::CompactNoJumbo, "{}", s.theme.id);
    }
    for s in screens() {
        let has_jumbo = s.model.keys.iter().any(|k| k.size == padii_boards::Size::Jumbo);
        assert!(has_jumbo || s.layout.shapes != ShapeKind::CompactNoJumbo);
    }
}

/// The history the preview shows: ↓ ↘ → A, a pause, ↓+LB held.
fn sample_history() -> History {
    let (a, lb, none) = (Buttons::SOUTH, Buttons::TL, Buttons::NONE);
    let mut h = History::default();
    let dr = Dpad(Dpad::DOWN.0 | Dpad::RIGHT.0);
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

fn view(h: &History) -> View<'_> {
    View {
        profile: 1,
        profile_name: "Tekken",
        unsaved: true,
        mode: "XInput",
        pending: true,
        socd: SocdMode::LastWins,
        dpad_mode: DpadMode::Digital,
        led: Led::Level(60),
        pressed: 0b101,
        turbo: 0b110,
        history: h,
        host: None,
        name_ms: 0,
        bar_right: "",
    }
}

fn texts(names: Names, h: &History) -> Vec<String> {
    let s = MainScreen::new(&BOARD, &S16, *THEMES[0], names);
    h.entries().iter().map(|e| String::from(s.entry_text(e).as_str())).collect()
}

#[test]
fn history_text_names_the_actions_for_the_platform() {
    let h = sample_history();
    assert_eq!(texts(Names::Platform(Platform::Xbox), &h), ["↓", "↘", "→", "A", "↓+LB"]);
    assert_eq!(texts(Names::Platform(Platform::Switch), &h), ["↓", "↘", "→", "B", "↓+L"]);
    assert_eq!(texts(Names::Platform(Platform::Ps), &h), ["↓", "↘", "→", "X", "↓+L1"]);
    assert_eq!(texts(Names::Neutral, &h), ["↓", "↘", "→", "B1", "↓+L1"]);
    assert!(h.entries()[4].held && h.entries()[4].after_pause);
}

/// The S16's two L3 keys send the same action: the history names the
/// action, so both show as `LS`; learn mode names the keys apart.
#[test]
fn history_text_names_the_action_not_the_key() {
    let mut h = History::default();
    h.update(0, Dpad::NONE, Buttons::THUMBL);
    h.update(100, Dpad::NONE, Buttons::NONE);
    h.update(200, Dpad::NONE, Buttons::SELECT | Buttons::START);
    assert_eq!(texts(Names::Platform(Platform::Xbox), &h), ["LS", "Back+Start"]);
    assert_eq!(texts(Names::Platform(Platform::Switch), &h), ["LS", "(-)+(+)"]);
    // A bit with no name (the `measure` build's virtual button) shows nothing.
    let mut h = History::default();
    h.update(0, Dpad::NONE, Buttons(1 << 31 | Buttons::MODE.0));
    assert_eq!(texts(Names::Platform(Platform::Xbox), &h), ["Guide"]);

    let key = |name: &str| {
        let id = BOARD.input_by_name(name).unwrap().id;
        1 << S16.keys.iter().position(|k| k.id == id).unwrap()
    };
    let mut h = History::default();
    h.update_keys(0, Dpad::NONE, key("l3"));
    h.update_keys(100, Dpad::NONE, 0);
    h.update_keys(200, Dpad::NONE, key("l3b"));
    assert_eq!(texts(Names::Keys, &h), ["L3", "L3B"]);
}

/// Every button at once, the longest entry of each platform: the
/// newest entry still shows, cut at the right edge, and its ink stays
/// in the band.
#[test]
fn the_longest_entry_shows_cut() {
    for names in NAMES.into_iter().filter(|&n| n != Names::Keys) {
        for t in THEMES {
            let s = MainScreen::new(&BOARD, &S16, **t, names);
            let mut h = History::default();
            h.update(0, Dpad::NONE, Buttons::SOUTH);
            h.update(100, Dpad(Dpad::DOWN.0 | Dpad::LEFT.0), Buttons((1 << crate::names::NAMED) - 1));
            let mut fb = FrameBuffer::new();
            s.draw_history(&mut fb, &h, t.held, HEIGHT).unwrap();
            let (top, _) = s.history_band(t.held, HEIGHT);
            let lit = (0..WIDTH).filter(|&x| (top + 1..HEIGHT).any(|y| fb.get(x, y))).count();
            assert!(lit > WIDTH as usize / 2, "{} {names:?}: {lit}", t.id);
            // Nothing above the band's rule.
            assert!((0..top).all(|y| (0..WIDTH).all(|x| !fb.get(x, y))), "{} {names:?}", t.id);
        }
    }
}

#[test]
fn draws_every_theme() {
    let h = sample_history();
    for s in screens() {
        let mut fb = FrameBuffer::new();
        s.draw(&mut fb, &view(&h)).unwrap();
        let l = &s.layout;
        // The history rule is a full row, the row under it dark.
        assert!((0..WIDTH).all(|x| fb.get(x, l.hist_top)), "{}", s.theme.id);
        assert!((0..WIDTH).all(|x| !fb.get(x, l.hist_top + 1)), "{}", s.theme.id);
        // A pressed key is filled at its centre, a normal one is not.
        assert!(fb.get(l.centres[0].x, l.centres[0].y));
        assert!(!fb.get(l.centres[3].x, l.centres[3].y));
    }
}

/// A history with turbo counts: B (plain), A held as turbo with 12
/// pulses, then ↓+RB with 150 (shown `50`), still held.
pub(crate) fn turbo_history() -> History {
    use crate::history::Presses;
    let mut h = History::default();
    let mut p = Presses::NONE;
    h.update_counted(0, Dpad::NONE, Buttons::NONE, &p);
    h.update_counted(20, Dpad::NONE, Buttons::EAST, &p);
    h.update_counted(100, Dpad::NONE, Buttons::NONE, &p);
    h.update_counted(200, Dpad::NONE, Buttons::SOUTH, &p);
    p.buttons[0] = 11;
    h.update_counted(1300, Dpad::NONE, Buttons::SOUTH, &p);
    h.update_counted(1320, Dpad::NONE, Buttons::NONE, &p);
    let rb = Buttons::TR;
    h.update_counted(1400, Dpad::DOWN, rb, &p);
    p.buttons[rb.0.trailing_zeros() as usize] = 149;
    h.update_counted(1500, Dpad::DOWN, rb, &p);
    h
}

/// Round 13 (owner): a held turbo key is one entry with its count,
/// `A×12`, `↓+RB×50` (150 wraps); a plain press has none. In every theme and
/// held mark: the ink stays in the band, the newest entry ends on
/// the screen, and the × is drawn (the fonts have none).
#[test]
fn turbo_counts_fit_in_every_theme() {
    let h = turbo_history();
    for t in THEMES {
        let s = MainScreen::new(&BOARD, &S16, **t, Names::Platform(Platform::Xbox));
        let e = h.entries();
        let counts: Vec<Option<String>> =
            e.iter().map(|e| s.entry_count(e).map(|c| String::from(c.as_str()))).collect();
        assert_eq!(counts, [None, Some("12".into()), Some("50".into())], "{}", t.id);
        assert_eq!(texts(Names::Platform(Platform::Xbox), &h), ["B", "A", "↓+RB"]);
        let font = s.theme.small;
        for (i, text) in ["B", "A", "↓+RB"].into_iter().enumerate() {
            let extra = s.entry_width(&e[i]) - font.width(text);
            assert_eq!(extra > 0, i > 0, "{} {text}", t.id);
        }
        for mark in HeldMark::ALL {
            let mut fb = FrameBuffer::new();
            s.draw_history(&mut fb, &h, mark, HEIGHT).unwrap();
            let (top, _) = s.history_band(mark, HEIGHT);
            assert!((0..top).all(|y| (0..WIDTH).all(|x| !fb.get(x, y))), "{} {mark:?}", t.id);
            // All three fit, the newest ends before the edge.
            let used = 2 + e.iter().map(|e| s.entry_width(e)).sum::<i32>() + 2 * ENTRY_GAP;
            assert!(used + 2 <= WIDTH, "{} {mark:?}: {used}", t.id);
            // The × of A×12: ink in its columns, between the A and the 1.
            let x = 2 + s.entry_width(&e[0]) + ENTRY_GAP + font.width("A");
            let m = times(font);
            // A is released: drawn lit in every mark.
            let lit = (x + 1..x + 1 + m.w).filter(|&c| (top + 1..HEIGHT).any(|y| fb.get(c, y))).count();
            assert!(lit as i32 >= m.w - 1, "{} {mark:?}: the × ({lit})", t.id);
        }
    }
}

#[test]
fn a_long_history_keeps_the_newest_on_the_screen() {
    for t in THEMES {
        let s = MainScreen::new(&BOARD, &S16, **t, Names::Platform(Platform::Ps));
        let tri = Buttons::NORTH;
        let mut h = History::default();
        for i in 0..12 {
            h.update(i * 100, Dpad::NONE, tri);
            h.update(i * 100 + 50, Dpad::NONE, Buttons::NONE);
        }
        h.update(1300, Dpad::NONE, tri);
        let mut fb = FrameBuffer::new();
        s.draw_history(&mut fb, &h, HeldMark::Framed, HEIGHT).unwrap();
        // The newest (held) entry's frame ends on the screen.
        let right = (0..WIDTH).rev().find(|&x| fb.get(x, HEIGHT - 1)).unwrap();
        assert!(right < WIDTH - 1, "{}: {right}", t.id);
    }
}

/// The unsaved icon sits in the profile bar, after the name, in the
/// bar's colour; nothing of it without unsaved changes.
#[test]
fn the_unsaved_icon_is_in_the_bar() {
    let h = History::default();
    for s in screens() {
        let l = &s.layout;
        let who = (s.theme.id, s.model.id, s.theme.inverted_bar, s.theme.sidebar);
        let name = "Tekken";
        let end = 2 + s.theme.bar.width(&std::format!("P1 {name}"));
        let x0 = end + MARK_GAP;
        let draw = |unsaved| {
            let mut fb = FrameBuffer::new();
            s.draw(&mut fb, &View { unsaved, profile_name: name, ..view(&h) }).unwrap();
            fb
        };
        let (with, without) = (draw(true), draw(false));
        let lit = !s.theme.inverted_bar;
        let mut changed = 0;
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                if with.get(x, y) != without.get(x, y) {
                    changed += 1;
                    let w = UNSAVED_BAR.for_cap(s.theme.bar.cap_height()).w;
                    assert!(x >= x0 && x < x0 + w && y < l.bar_h - 1, "{who:?}: {x},{y}");
                    assert_eq!(with.get(x, y), lit, "{who:?}");
                }
            }
        }
        assert!(changed >= 20, "{who:?}: {changed}");
    }
}

/// Every title a bar shows, with its icon (the firmware's screen): the
/// layers, the menu and its pages, and the main screen's profile.
pub(crate) const BAR_TITLES: [(&str, Option<&BarIcon>); 23] = {
    use crate::icons::*;
    [
        ("Menu", Some(&MENU_BAR)),
        ("Quick settings", Some(&QUICK_BAR)),
        ("User layer", Some(&USER_BAR)),
        ("Profiles", Some(&PROFILES_BAR)),
        ("LEDs", Some(&SUN_BAR)),
        ("Theme", Some(&DISPLAY_BAR)),
        ("Input mode", Some(&PAD_BAR)),
        ("SOCD", Some(&SOCD_BAR)),
        ("D-pad", Some(&DPAD_BAR)),
        ("Turbo", Some(&BOLT_BAR)),
        ("Default mode", Some(&PAD_BAR)),
        ("Save", Some(&UNSAVED_BAR)),
        ("BOOTSEL", Some(&CHIP_BAR)),
        ("Maintenance", Some(&WRENCH_BAR)),
        ("Stats", Some(&INFO_BAR)),
        ("Credits", Some(&INFO_BAR)),
        ("Effect", Some(&SUN_BAR)),
        ("Colours", Some(&SUN_BAR)),
        ("Controller", Some(&PAD_LINK_BAR)),
        ("Mode", Some(&PAD_LINK_BAR)),
        ("Device", Some(&PAD_LINK_BAR)),
        ("Test", Some(&PAD_LINK_BAR)),
        ("P1 Tekken", None),
    ]
};

/// The test's titles are [`TITLES`] (all of which the title font
/// fits) and the main screen's profile.
#[test]
fn the_test_titles_are_the_bar_titles() {
    let layer: Vec<&str> = BAR_TITLES.iter().filter(|(_, i)| i.is_some()).map(|(t, _)| *t).collect();
    assert_eq!(layer, TITLES);
}

/// Round 14 (owner: the User layer's and the menu's titles were big,
/// the other layers' small): in every theme, with either bar and
/// sidebar style, on the S16 and the S13, the main screen's profile
/// bar is in the theme's bar font, and the one title font of the
/// layers and the menu is the theme's small font or Tiny8, its bar
/// lower than the profile bar. (menu.rs and system.rs check that each
/// page draws its bar at [`title_bar_h`].)
#[test]
fn layer_and_menu_bars_are_small_and_the_main_bar_big() {
    for s in screens() {
        let t = &s.theme;
        let f = title_font(t);
        let narrow = crate::system::narrow_font().is_some_and(|n| core::ptr::eq(f, n));
        assert!(core::ptr::eq(f, t.small) || narrow, "{}: {}", t.id, f.name);
        assert!(title_bar_h(t) < bar_metrics(t.bar).0, "{}: the title bar is not lower", t.id);
        assert_eq!((s.layout.bar_h, s.layout.bar_baseline), bar_metrics(t.bar), "{} {}", t.id, s.model.id);
        // The rule (or the inverted bar's last lit row) where the
        // profile bar ends.
        let mut fb = FrameBuffer::new();
        let h = History::default();
        s.draw(&mut fb, &view(&h)).unwrap();
        let rule = s.layout.bar_h - if t.inverted_bar { 2 } else { 1 };
        assert!((0..WIDTH).all(|x| fb.get(x, rule)), "{} {}: the bar's last row", t.id, s.model.id);
    }
}

/// The rows (top, bottom) of the ink of a bar in columns `x0..x1`;
/// `None` for none.
fn ink_rows(fb: &FrameBuffer, inverted: bool, bar_h: i32, x0: i32, x1: i32) -> Option<(i32, i32)> {
    let ink = |x: i32, y: i32| fb.get(x, y) != (inverted && y < bar_h - 1);
    let rows: Vec<i32> = (0..bar_h - 1).filter(|&y| (x0..x1).any(|x| ink(x, y))).collect();
    Some((*rows.first()?, *rows.last()?))
}

/// Round 13 (owner: the icons sat low; in Tiny8 the gauge touched the
/// rule): in every theme, with the bar either way, in the font each
/// bar uses (round 14: the main screen's profile in the theme's bar
/// font, every layer and menu title in [`title_font`]), for every
/// title: the lead icon and the unsaved floppy are centred on the
/// title's capitals (cap height to baseline, descenders aside; in
/// Tiny8 all of its ink) within ±1 px, inside the bar, and clear of
/// its rule (a blank row between, as the letters keep).
#[test]
fn every_bar_icon_is_centred_on_the_capitals() {
    let mut checked = 0;
    for t in THEMES {
        {
            for (text, icon) in BAR_TITLES {
                let font = if icon.is_none() { t.bar } else { title_font(t) };
                assert!(bar_width(font, icon.map(BarIcon::max_w), text) <= WIDTH, "{} {text}: cut", t.id);
                for inverted in [false, true] {
                    let theme = Theme { bar: font, inverted_bar: inverted, ..**t };
                    let (bar_h, baseline) = bar_metrics(font);
                    let mut fb = FrameBuffer::new();
                    draw_bar_lead(&mut fb, &theme, (bar_h, baseline), Title::new(icon, text, true)).unwrap();
                    let who = (t.id, font.name, text, inverted);
                    // The title's capitals and digits: their ink above
                    // the baseline.
                    let caps: String = text.chars().filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit()).collect();
                    let cap = font.ink(&caps).0;
                    let (ctop, cbot) = (baseline - cap, baseline - 1);
                    let mut x = 2;
                    let mut spans = Vec::new();
                    if let Some(i) = icon {
                        let m = i.for_cap(font.cap_height());
                        spans.push((x, x + m.w));
                        x += m.w + MARK_GAP + 1;
                    }
                    let end = x + font.width(text);
                    let floppy = UNSAVED_BAR.for_cap(font.cap_height());
                    spans.push((end + MARK_GAP, end + MARK_GAP + floppy.w));
                    // The title's own ink: the capitals' rows.
                    let (ttop, _) = ink_rows(&fb, inverted, bar_h, x, end).unwrap();
                    assert!(ttop <= ctop, "{who:?}: the title's top {ttop}, capitals {ctop}");
                    for (x0, x1) in spans {
                        let (itop, ibot) = ink_rows(&fb, inverted, bar_h, x0, x1).expect("the icon's ink");
                        let off = (itop + ibot) - (ctop + cbot);
                        assert!(off.abs() <= 2, "{who:?}: icon rows {itop}..={ibot}, capitals {ctop}..={cbot}");
                        assert!(itop >= 1, "{who:?}: the icon at the top edge");
                        assert!(ibot <= bar_h - 3, "{who:?}: the icon touches the rule at {}", bar_h - 1);
                    }
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, THEMES.len() * BAR_TITLES.len() * 2);
}

/// The pending mark: after the mode in the text sidebar, the inverted
/// gamepad in the icon sidebar; inside the sidebar either way.
#[test]
fn the_pending_mode_mark() {
    let h = History::default();
    for s in screens() {
        let l = &s.layout;
        let draw = |pending| {
            let mut fb = FrameBuffer::new();
            s.draw_sidebar(&mut fb, &View { pending, mode: "Switch", ..view(&h) }).unwrap();
            fb
        };
        let (with, without) = (draw(true), draw(false));
        let diff: std::vec::Vec<_> = (0..HEIGHT)
            .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
            .filter(|&(x, y)| with.get(x, y) != without.get(x, y))
            .collect();
        assert!(!diff.is_empty(), "{}", s.theme.id);
        for (x, y) in diff {
            assert!(x >= l.sidebar_x && x < WIDTH && y >= l.bar_h && y < l.hist_top, "{} {x},{y}", s.theme.id);
        }
    }
}

#[test]
fn helpers() {
    assert_eq!(led_line(Led::Level(60)).as_str(), "LED 60%");
    assert_eq!(led_line(Led::Level(100)).as_str(), "LED max");
    assert_eq!(led_line(Led::Off).as_str(), "LED off");
    assert_eq!(arrow(Dpad(Dpad::UP.0 | Dpad::DOWN.0 | Dpad::LEFT.0)), Some('←'));
    assert_eq!(arrow(Dpad::NONE), None);
    assert_eq!(key_mask(&S16, 1 << S16.keys[2].gpio | 1 << 40), 0b100);
}

/// The macro mark (2026-11-10, design §6.8.1), by the rule: a held macro
/// entry has its held mark dashed (a dashed frame 1 px from the ink for
/// the filled marks), a released one a dashed underline, a released live
/// entry no mark. In every theme and mark, with dashes and dots. The
/// expected pixels come from the pattern (on, off from the corner), not
/// from the drawing.
#[test]
fn a_macro_entry_has_the_dashed_mark() {
    let h = crate::golden::macro_history();
    let e = h.entries();
    let summary: Vec<_> = e.iter().map(|e| (e.held, e.from_macro)).collect();
    assert_eq!(summary, [(false, false), (false, true), (true, true), (true, false)]);
    for t in THEMES {
        for mark in HeldMark::ALL {
            for dash in [Dash::MACRO, Dash::DOTS] {
                let mut s = MainScreen::new(&BOARD, &S16, **t, Names::Platform(Platform::Xbox));
                s.macro_dash = dash;
                let who = (t.id, mark, dash);
                let mut fb = FrameBuffer::new();
                s.draw_history(&mut fb, &h, mark, HEIGHT).unwrap();
                let (up, down) = s.layout.hist_ink;
                let (top, baseline) = s.history_band(mark, HEIGHT);
                let (ink_top, ink_bottom) = (baseline - up, baseline + down - 1);
                let times = times(s.theme.small);
                // Each entry's ink columns.
                let mut x = 2;
                let mut ink = Vec::new();
                for e in e {
                    let m = s.measure(e, &[], times);
                    let (a, b) = m.ink.unwrap();
                    ink.push((x + a, x + b - 1));
                    x += m.width + ENTRY_GAP;
                }
                assert!(x - ENTRY_GAP + 2 <= WIDTH, "{who:?}: all four fit");
                let row = |y: i32, l: i32, r: i32| (l..=r).map(|x| fb.get(x, y)).collect::<Vec<_>>();
                let period = i32::from(dash.on + dash.off);
                let want = |n: i32| (0..n).map(|i| i % period < i32::from(dash.on)).collect::<Vec<_>>();
                let line_y = (ink_bottom + 2).min(HEIGHT - 1);
                // B: released, live: nothing under it.
                let (l, r) = ink[0];
                assert!(row(line_y, l, r).iter().all(|p| !p), "{who:?}: B");
                // ↓: released, the macro's: a dashed underline.
                let (l, r) = ink[1];
                assert_eq!(row(line_y, l, r), want(r - l + 1), "{who:?}: ↓");
                // A: held, the macro's.
                let (l, r) = ink[2];
                let pad = match mark {
                    HeldMark::Underlined => {
                        assert_eq!(row(line_y, l, r), want(r - l + 1), "{who:?}: A");
                        continue;
                    }
                    HeldMark::Tight | HeldMark::Padded => 1,
                    HeldMark::Framed => 2,
                };
                let (x0, x1, y0, y1) = (l - pad, r + pad, ink_top - pad, ink_bottom + pad);
                assert!(y0 > top && y1 < HEIGHT, "{who:?}: the frame in the band");
                // The top side from the top-left corner, the bottom side
                // from the bottom-right corner, the left side from the
                // bottom-left corner.
                assert_eq!(row(y0, x0, x1 - 1), want(x1 - x0), "{who:?}: top");
                let mut bottom = row(y1, x0 + 1, x1);
                bottom.reverse();
                assert_eq!(bottom, want(x1 - x0), "{who:?}: bottom");
                let left: Vec<_> = (y0 + 1..=y1).rev().map(|y| fb.get(x0, y)).collect();
                assert_eq!(left, want(y1 - y0), "{who:?}: left");
                // The text is lit, not inverted: inside the frame, the
                // pixels of A released.
                let mut released = h.clone();
                released.update_with_macro(520, Dpad::NONE, Buttons::TL, &crate::Presses::NONE, MacroInputs::NONE);
                let mut fr = FrameBuffer::new();
                s.draw_history(&mut fr, &released, mark, HEIGHT).unwrap();
                for y in y0 + 1..y1 {
                    for x in x0 + 1..x1 {
                        assert_eq!(fb.get(x, y), fr.get(x, y), "{who:?}: no fill at {x}, {y}");
                    }
                }
            }
        }
    }
}

/// The bar's rows of `fb` (the rule too).
fn bar_rows(fb: &FrameBuffer, bar_h: i32) -> Vec<bool> {
    (0..bar_h).flat_map(|y| (0..WIDTH).map(move |x| (x, y))).map(|(x, y)| fb.get(x, y)).collect()
}

/// A name that fits draws as before the turns (2026-11-11): `P1 Tekken`
/// and the unsaved icon after it, in every theme and both bars.
#[test]
fn a_name_that_fits_draws_as_before() {
    let h = History::default();
    for s in screens() {
        for unsaved in [false, true] {
            let v = View { unsaved, ..view(&h) };
            let mut new = FrameBuffer::new();
            s.draw_bar(&mut new, &v).unwrap();
            let mut old = FrameBuffer::new();
            let l = &s.layout;
            let title = Title::new(None, "P1 Tekken", unsaved);
            draw_bar_lead(&mut old, &s.theme, (l.bar_h, l.bar_baseline), title).unwrap();
            assert_eq!(bar_rows(&new, l.bar_h), bar_rows(&old, l.bar_h), "{} {unsaved}", s.theme.id);
        }
    }
}

/// A long name (24 characters) is cut before the right text and
/// scrolls; its turn lasts one whole scroll. A name that fits stays
/// 3 s.
#[test]
fn a_long_name_scrolls_and_its_turn_lasts_one_scroll() {
    let h = History::default();
    let long = "Ultimate Mortal Kombat 3";
    for s in screens() {
        let still = s.bar_name_ms(1, "Tekken", true, "USB");
        assert_eq!(still, NAME_STILL_MS, "{}", s.theme.id);
        let turn = s.bar_name_ms(1, long, true, "USB");
        assert!(turn > 2 * crate::game::SCROLL_HOLD_MS, "{}: {turn}", s.theme.id);
        let v = View { profile_name: long, bar_right: "USB", ..view(&h) };
        let (mut a, mut b) = (FrameBuffer::new(), FrameBuffer::new());
        s.draw_bar(&mut a, &v).unwrap();
        s.draw_bar(&mut b, &View { name_ms: turn - crate::game::SCROLL_HOLD_MS, ..v }).unwrap();
        assert_ne!(bar_rows(&a, s.layout.bar_h), bar_rows(&b, s.layout.bar_h), "{}: it moved", s.theme.id);
    }
}
