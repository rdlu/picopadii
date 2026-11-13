//! The game screen's tests: the grids, the label area, the checks, the
//! flow, the scroll, and the drawing in every theme.

use std::vec::Vec;

use super::*;

fn act(input: Option<u8>, place: Place, short: &'static str) -> Action<'static> {
    Action { input, place, short, long: "Long" }
}

fn at(x: u8, y: u8) -> Place {
    Place::At(Pos { x, y })
}

/// The design's table (§6.8.8): the boxes and the grids.
#[test]
fn the_grids_are_the_designs() {
    let want = [
        (LabelFont::Tiny8, Grid { cols: 7, rows: 4, cell_w: 18, cell_h: 8 }),
        (LabelFont::Spleen5x8, Grid { cols: 5, rows: 3, cell_w: 23, cell_h: 10 }),
        (LabelFont::Cozette, Grid { cols: 4, rows: 2, cell_w: 27, cell_h: 12 }),
    ];
    for (font, grid) in want {
        assert_eq!(game_grid(font), grid, "{font:?}");
    }
    assert_eq!(label_area(), (128, 34));
    assert_eq!(game_grid(LabelFont::Tiny8).cells(), MAX_ON_SCREEN);
}

#[test]
fn flow_takes_the_largest_font_with_room() {
    for (n, want) in [
        (0, Some(LabelFont::Cozette)),
        (8, Some(LabelFont::Cozette)),
        (9, Some(LabelFont::Spleen5x8)),
        (15, Some(LabelFont::Spleen5x8)),
        (16, Some(LabelFont::Tiny8)),
        (28, Some(LabelFont::Tiny8)),
        (29, None),
    ] {
        assert_eq!(flow_font(n).map(|(f, _)| f), want, "{n}");
    }
}

/// List order, row by row; the rows and the columns in use centred.
#[test]
fn flow_fills_rows_in_list_order() {
    let g = game_grid(LabelFont::Cozette);
    // 7 actions: two rows of four columns (108 px of 128, 24 of 34).
    let p: Vec<_> = (0..7).map(|k| flow_pos(g, 7, k)).collect();
    assert_eq!(p[0], Pos { x: 10, y: 5 });
    assert_eq!(p[1], Pos { x: 37, y: 5 });
    assert_eq!(p[3], Pos { x: 91, y: 5 });
    assert_eq!(p[4], Pos { x: 10, y: 17 });
    // 2 actions: one row of two, centred.
    assert_eq!(flow_pos(g, 2, 0), Pos { x: 37, y: 11 });
    // A history-only action takes no box; the next one takes its place.
    let actions = [
        act(Some(0), Place::Flow, "A"),
        act(Some(1), Place::HistoryOnly, ""),
        act(Some(2), Place::Flow, "B"),
        act(None, Place::Flow, "C"),
    ];
    let placed = place(None, &actions).unwrap();
    assert_eq!(placed.font, LabelFont::Cozette);
    assert_eq!(placed.len(), 4);
    assert_eq!(placed.pos(0), Some(flow_pos(g, 3, 0)));
    assert_eq!(placed.pos(1), None);
    assert_eq!(placed.pos(2), Some(flow_pos(g, 3, 1)));
    assert_eq!(placed.pos(3), Some(flow_pos(g, 3, 2)));
    assert_eq!(placed.pos(4), None);
}

/// Every flow placement passes the position checks: the same boxes,
/// given as positions, are accepted.
#[test]
fn flow_positions_pass_the_checks() {
    for font in LabelFont::ALL {
        let g = game_grid(font);
        for n in 1..=g.cells() {
            let shorts = ["WWWW", "MMMM", "@@@@", "####"];
            let flowed: Vec<_> = (0..n)
                .map(|k| Action { input: u8::try_from(k).ok(), ..act(None, Place::Flow, shorts[k % 4]) })
                .collect();
            let placed = place(Some(font), &flowed).unwrap();
            let fixed: Vec<_> = flowed
                .iter()
                .enumerate()
                .map(|(i, a)| Action { place: Place::At(placed.pos(i).unwrap()), ..*a })
                .collect();
            assert_eq!(place(Some(font), &fixed), Ok(placed), "{font:?} {n}");
        }
    }
}

#[test]
fn the_checks_refuse_bad_profiles() {
    use LabelError::*;
    let ok = |a: &[Action]| place(Some(LabelFont::Cozette), a);
    let many: Vec<_> = (0..33).map(|_| act(None, Place::HistoryOnly, "")).collect();
    assert_eq!(place(None, &many), Err(TooMany));
    let screen: Vec<_> = (0..29).map(|_| act(None, Place::Flow, "A")).collect();
    assert_eq!(place(None, &screen), Err(TooManyOnScreen));
    // 28 on the screen and 4 in the history only: the most.
    let mut full: Vec<_> = (0..28).map(|_| act(None, Place::Flow, "A")).collect();
    full.extend((0..4).map(|_| act(None, Place::HistoryOnly, "")));
    assert_eq!(place(None, &full).map(|p| p.font), Ok(LabelFont::Tiny8));
    assert_eq!(place(Some(LabelFont::Cozette), &screen[..9]), Err(NoRoom));
    assert_eq!(place(None, &[act(None, at(0, 0), "A")]), Err(NoFont));

    assert_eq!(ok(&[act(None, at(0, 0), "JU\u{e9}")]), Err(NotAscii(0)));
    assert_eq!(ok(&[act(None, at(0, 0), "A\tB")]), Err(NotAscii(0)));
    assert_eq!(ok(&[Action { long: "Caf\u{e9}", ..act(None, at(0, 0), "A") }]), Err(NotAscii(0)));
    assert_eq!(ok(&[act(None, at(0, 0), "Jump")]), Err(NotCapital(0)));
    assert_eq!(ok(&[act(None, at(0, 0), "JUMPS")]), Err(TooWide(0)));
    assert_eq!(ok(&[act(None, at(0, 0), "")]), Err(NoShort(0)));
    assert_eq!(ok(&[Action { long: "Seventeen letters", ..act(None, at(0, 0), "A") }]), Err(LongTooLong(0)));
    assert_eq!(ok(&[Action { long: "", ..act(None, Place::HistoryOnly, "") }]), Err(NoLong(0)));
    // Digits, signs and a space are allowed; small letters in a long label too.
    assert!(ok(&[Action { long: "Drive Parry", ..act(None, at(0, 0), "D+P1") }]).is_ok());

    assert_eq!(ok(&[act(None, at(0, 0), "A"), act(None, Place::Flow, "B")]), Err(NoPosition(1)));
    // History-only actions may mix with both forms.
    assert!(ok(&[act(None, at(0, 0), "A"), act(None, Place::HistoryOnly, "")]).is_ok());
    // Cozette: 27 × 12 in 128 × 34.
    assert!(ok(&[act(None, at(101, 22), "A")]).is_ok());
    assert_eq!(ok(&[act(None, at(102, 22), "A")]), Err(OutOfArea(0)));
    assert_eq!(ok(&[act(None, at(101, 23), "A")]), Err(OutOfArea(0)));
    assert_eq!(ok(&[act(None, at(255, 0), "A")]), Err(OutOfArea(0)));
    // Boxes side by side share no pixel; one pixel more is an overlap.
    assert!(ok(&[act(None, at(0, 0), "A"), act(None, at(27, 0), "B"), act(None, at(0, 12), "C")]).is_ok());
    assert_eq!(ok(&[act(None, at(0, 0), "A"), act(None, at(26, 0), "B")]), Err(Overlap(0, 1)));
    assert_eq!(
        ok(&[act(None, at(0, 0), "A"), act(None, at(30, 0), "B"), act(None, at(26, 11), "C")]),
        Err(Overlap(0, 2))
    );

    // An input has at most one action, on the screen or not.
    let same = [act(Some(3), Place::Flow, "A"), act(Some(4), Place::Flow, "B"), act(Some(3), Place::HistoryOnly, "")];
    assert_eq!(place(None, &same), Err(SameInput(0, 2)));
    // Actions with no input are many.
    assert!(place(None, &[act(None, Place::Flow, "A"), act(None, Place::Flow, "B")]).is_ok());
    assert_eq!(check_labels(None, &same), Err(SameInput(0, 2)));
}

/// The width rule of each label font holds for every printable ASCII
/// character: the ink of `n` characters is at most `max_width(n)`, so
/// any short label of 4 fits its box.
#[test]
#[cfg(all(feature = "modern-b", any(feature = "tiny8", feature = "arcade")))]
fn the_width_rule_holds_for_the_fonts() {
    for font in LabelFont::ALL {
        let f = font.font();
        assert_eq!(f.glyph('M').glyph.advance, font.advance(), "{font:?}");
        let inked: Vec<_> = (' '..='~').map(|c| f.glyph(c).glyph).filter(|g| g.width() > 0).collect();
        let left = inked.iter().map(|g| i32::from(g.x_off)).min().unwrap();
        let right = inked.iter().map(|g| i32::from(g.x_off) + i32::from(g.width())).max().unwrap();
        for n in 1..=SHORT_MAX {
            let most = (n as i32 - 1) * i32::from(font.advance()) + right - left;
            assert!(most <= font.max_width(n) as i32, "{font:?}: {n} characters, {most} px");
        }
        assert!(short_label_fits(font, "WWWW") && !short_label_fits(font, "WWWWW") && !short_label_fits(font, ""));
    }
}

/// The boxes from the fonts, as the doc tool made them: the ink of 4
/// capitals or digits, 1 px each side, a 1 px gap.
#[test]
#[cfg(all(feature = "modern-b", any(feature = "tiny8", feature = "arcade")))]
fn the_cells_come_from_the_fonts() {
    for font in LabelFont::ALL {
        let f = font.font();
        let glyphs: Vec<_> = ('A'..='Z').chain('0'..='9').map(|c| f.glyph(c).glyph).filter(|g| g.width() > 0).collect();
        let left = glyphs.iter().map(|g| i32::from(g.x_off)).min().unwrap();
        let right = glyphs.iter().map(|g| i32::from(g.x_off) + i32::from(g.width())).max().unwrap();
        let up = glyphs.iter().map(|g| i32::from(g.y_off) + i32::from(g.height())).max().unwrap();
        let down = glyphs.iter().map(|g| -i32::from(g.y_off)).max().unwrap().max(0);
        let w = 3 * i32::from(font.advance()) + right - left + 3;
        assert_eq!((w, up + down + 3), (i32::from(font.cell().0), i32::from(font.cell().1)), "{font:?}");
    }
}

/// The short label's signs are exactly the ones whose ink stays in the
/// capitals' rows of the three label fonts.
#[test]
#[cfg(all(feature = "modern-b", any(feature = "tiny8", feature = "arcade")))]
fn the_short_signs_stay_in_the_capitals_rows() {
    let mut fit = std::string::String::new();
    let mut buf = [0u8; 4];
    for c in ' '..='~' {
        let inside = LabelFont::ALL.iter().all(|font| {
            let f = font.font();
            let (cu, cd) = f.ink("ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789");
            let (u, d) = f.ink(c.encode_utf8(&mut buf));
            u <= cu && d <= cd
        });
        if inside && !c.is_ascii_alphanumeric() && c != ' ' {
            fit.push(c);
        }
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            assert!(inside, "{c:?}");
        }
    }
    assert_eq!(fit, SHORT_SIGNS);
    let ok = |s| place(Some(LabelFont::Cozette), &[act(None, at(0, 0), s)]);
    assert_eq!(ok("[A]"), Err(LabelError::TooTall(0)));
    assert_eq!(ok("A/B"), Err(LabelError::TooTall(0)));
    assert!(ok("<=>").is_ok() && ok("@ #").is_ok());
}

#[test]
fn the_name_scrolls_hold_move_hold() {
    assert_eq!(name_scroll(123_456, 0), 0);
    assert_eq!(name_scroll(5000, -3), 0);
    // 10 px: hold 1.5 s, 10 × 20 ms, hold 1.5 s; the period is 3.2 s.
    for (t, want) in [(0, 0), (1499, 0), (1500, 0), (1520, 1), (1699, 9), (1700, 10), (3199, 10), (3200, 0), (4720, 1)]
    {
        assert_eq!(name_scroll(t, 10), want, "{t} ms");
    }
    assert_eq!(name_scroll(u32::MAX, 10), name_scroll(u32::MAX % 3200, 10));
}

#[test]
fn input_sets_hold_every_input() {
    let mut s = InputSet::EMPTY;
    for i in [0, 31, 32, 200, 255] {
        assert!(!s.contains(i));
        s.insert(i);
        assert!(s.contains(i));
    }
    assert!(!s.contains(1));
    assert!(InputSet::from_mask(0b101).contains(2) && !InputSet::from_mask(0b101).contains(1));
}

/// The icon size of each theme (§6.8.8): 8 px where the bar is low.
#[test]
fn each_theme_has_its_icon_size() {
    for t in crate::themes::THEMES {
        let want = match t.id {
            "modern-a" | "commodore" | "arcade" => 8,
            _ => 10,
        };
        assert_eq!(icon_side(t), want, "{}", t.id);
    }
}

#[cfg(all(feature = "modern-b", any(feature = "tiny8", feature = "arcade")))]
mod drawing {
    use std::collections::BTreeSet;
    use std::vec::Vec;

    use embedded_graphics::prelude::*;
    use embedded_graphics::primitives::Rectangle;
    use padii_boards::Platform;
    use padii_boards::haute42_cosmox::{BOARD, S16};
    use padii_core::{Buttons, Dpad};

    use super::super::draw::{GameData, GameFrame, GameIcon, GameScreen, render_game};
    use super::*;
    use crate::buffer::FrameBuffer;
    use crate::history::History;
    use crate::names::Names;
    use crate::themes::{THEMES, Theme};
    use crate::{HEIGHT, WIDTH};

    const NAMES: [Names; 6] = [
        Names::Neutral,
        Names::Platform(Platform::Xbox),
        Names::Platform(Platform::Ps),
        Names::Platform(Platform::Ps3),
        Names::Platform(Platform::Switch),
        Names::Keys,
    ];

    fn lit(fb: &FrameBuffer) -> BTreeSet<(i32, i32)> {
        (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y))).filter(|&(x, y)| fb.get(x, y)).collect()
    }

    fn themes() -> impl Iterator<Item = Theme> {
        THEMES.iter().flat_map(|t| [false, true].map(|inverted_bar| Theme { inverted_bar, ..**t }))
    }

    pub(crate) fn history() -> History {
        let mut h = History::default();
        for (t, d, b) in
            [(0, Dpad::DOWN, Buttons::NONE), (100, Dpad::NONE, Buttons::SOUTH), (150, Dpad::NONE, Buttons::NONE)]
        {
            h.update(t, d, b);
        }
        h
    }

    /// The label area: the smallest free room of every theme, bar style
    /// and history names; centred in each one.
    #[test]
    fn the_label_area_is_the_smallest_room() {
        let mut smallest = (i32::MAX, i32::MAX);
        for theme in themes() {
            for names in NAMES {
                let s = GameScreen::new(&BOARD, &S16, theme, names);
                let (room, area) = (s.layout.room, s.layout.area);
                smallest = (smallest.0.min(room.size.width as i32), smallest.1.min(room.size.height as i32));
                let (dx, dy) = (area.top_left.x - room.top_left.x, area.top_left.y - room.top_left.y);
                let (sx, sy) = (room.size.width - area.size.width, room.size.height - area.size.height);
                assert!(dx == sx as i32 / 2 && dy == sy as i32 / 2, "{} {names:?}: not centred", theme.id);
                // One dark row at each rule.
                assert_eq!(room.top_left.y, s.main.layout.bar_h + 1);
                assert_eq!(room.top_left.y + room.size.height as i32, s.main.layout.hist_top - 1);
            }
        }
        let (w, h) = label_area();
        assert_eq!(smallest, (i32::from(w), i32::from(h)));
    }

    /// A game with `n` flow actions of 4 wide characters in `font`.
    fn full(font: LabelFont) -> Vec<Action<'static>> {
        let shorts = ["WWWW", "MMMM", "@@@@", "JQGY", "8888", "~_#*"];
        (0..game_grid(font).cells())
            .map(|k| Action {
                input: u8::try_from(k).ok(),
                place: Place::Flow,
                short: shorts[k % shorts.len()],
                long: "L",
            })
            .collect()
    }

    /// Every theme, both bars, every font's full grid, idle and pressed:
    /// a box keeps a dark pixel to the bar, the history and the other
    /// boxes, and a label stays in its box.
    #[test]
    fn the_boxes_fit_in_every_theme() {
        let h = history();
        let large = [0xFFu8; 20];
        let small = [0xFFu8; 8];
        for theme in themes() {
            for names in [Names::Platform(Platform::Xbox), Names::Platform(Platform::Ps), Names::Keys] {
                let s = GameScreen::new(&BOARD, &S16, theme, names);
                for font in LabelFont::ALL {
                    let actions = full(font);
                    let placed = place(Some(font), &actions).unwrap();
                    let data = GameData {
                        name: "Street Fighter 6 Turbo",
                        icon: GameIcon { large: Some(&large), small: Some(&small) },
                        font: Some(font),
                        actions: &actions,
                    };
                    let frame = GameFrame { mode: "XIn++", pressed: &InputSet::EMPTY, history: &h, name_ms: 0 };
                    // The chrome: the bar, and the history with the labels.
                    let mut chrome = FrameBuffer::new();
                    s.draw_bar(&mut chrome, &data, &frame).unwrap();
                    s.draw_history(&mut chrome, &h, &actions).unwrap();
                    let chrome = lit(&chrome);
                    for pressed in [InputSet::EMPTY, InputSet([u32::MAX; 8])] {
                        let mut fb = FrameBuffer::new();
                        s.draw(&mut fb, &data, &placed, &GameFrame { pressed: &pressed, ..frame }).unwrap();
                        let boxes: Vec<Rectangle> = (0..actions.len())
                            .map(|i| {
                                let r = s.cell_rect(font, placed.pos(i).unwrap());
                                Rectangle::new(r.top_left, r.size - Size::new(1, 1))
                            })
                            .collect();
                        for (i, b) in boxes.iter().enumerate() {
                            // The box and 1 px around it: no pixel of the chrome.
                            let around = b.offset(1);
                            let hit = chrome.iter().find(|&&(x, y)| around.contains(Point::new(x, y)));
                            assert!(hit.is_none(), "{} {names:?} {font:?}: box {i} at {hit:?}", theme.id);
                            for (j, o) in boxes.iter().enumerate().skip(i + 1) {
                                assert!(around.intersection(o).is_zero_sized(), "{} {font:?}: {i} {j}", theme.id);
                            }
                        }
                        // Every pixel that is not the chrome is in a box.
                        for &(x, y) in lit(&fb).difference(&chrome) {
                            let p = Point::new(x, y);
                            assert!(boxes.iter().any(|b| b.contains(p)), "{} {font:?}: ({x}, {y})", theme.id);
                        }
                        // A box with no lit pixel at an edge when idle: the
                        // label keeps 1 px from the pressed box's edge.
                        if pressed == InputSet::EMPTY {
                            for b in &boxes {
                                let inner = b.offset(-1);
                                let out = lit(&fb).into_iter().any(|(x, y)| {
                                    let p = Point::new(x, y);
                                    b.contains(p) && !inner.contains(p)
                                });
                                assert!(!out, "{} {font:?}: a label touches its box edge", theme.id);
                            }
                        }
                    }
                }
            }
        }
    }

    /// A pressed box: lit with the corners cut, the label dark. A
    /// history-only action and an action with no input never show.
    #[test]
    fn a_pressed_box_is_inverted() {
        let h = History::default();
        let theme = **crate::themes::by_id("modern-b").as_ref().unwrap();
        let actions = [
            act(Some(5), Place::Flow, "A"),
            act(None, Place::Flow, "B"),
            Action { long: "Map", ..act(Some(6), Place::HistoryOnly, "") },
        ];
        let data = GameData { name: "Game", icon: GameIcon::default(), font: None, actions: &actions };
        let draw = |mask: u32| {
            let pressed = InputSet::from_mask(mask);
            let frame = GameFrame { mode: "Xbox", pressed: &pressed, history: &h, name_ms: 0 };
            render_game(&BOARD, &S16, theme, Names::Neutral, &data, &frame).unwrap()
        };
        let idle = draw(0);
        assert!(idle == draw(1 << 6), "a history-only action has no box");
        let down = draw(1 << 6 | 1 << 5);
        let s = GameScreen::new(&BOARD, &S16, theme, Names::Neutral);
        let placed = place(None, &actions).unwrap();
        let cell = s.cell_rect(placed.font, placed.pos(0).unwrap());
        let (x0, y0) = (cell.top_left.x, cell.top_left.y);
        let (x1, y1) = (x0 + cell.size.width as i32 - 2, y0 + cell.size.height as i32 - 2);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let corner = (x == x0 || x == x1) && (y == y0 || y == y1);
                // The label's ink is dark in a lit box.
                assert_eq!(down.get(x, y), !corner && !idle.get(x, y), "({x}, {y})");
            }
        }
        // The gap stays dark; the other box does not change.
        assert!((x0..=x1 + 1).all(|x| !down.get(x, y1 + 1)));
        let other = s.cell_rect(placed.font, placed.pos(1).unwrap());
        assert!(other.points().all(|p| down.get(p.x, p.y) == idle.get(p.x, p.y)));
    }

    /// The icon of the theme's size, from its page bytes, with no
    /// scaling; none when the profile has no icon of that size.
    #[test]
    fn the_icon_of_the_themes_size_shows() {
        let h = History::default();
        let mut large = [0u8; 20];
        let mut small = [0u8; 8];
        // A diagonal: column x lit on row x.
        for x in 0..10 {
            large[x / 8 * 10 + x] |= 1 << (x % 8);
        }
        for (x, b) in small.iter_mut().enumerate() {
            *b = 1 << x;
        }
        for theme in themes() {
            let s = GameScreen::new(&BOARD, &S16, theme, Names::Neutral);
            let side = s.layout.icon_side;
            let top = (s.layout.bar_rows - side) / 2;
            let ink = !theme.inverted_bar;
            for icon in [GameIcon { large: Some(&large), small: Some(&small) }, GameIcon::default()] {
                let data = GameData { name: "", icon, font: None, actions: &[] };
                let frame = GameFrame { mode: "", pressed: &InputSet::EMPTY, history: &h, name_ms: 0 };
                let mut fb = FrameBuffer::new();
                s.draw(&mut fb, &data, &place(None, &[]).unwrap(), &frame).unwrap();
                for y in 0..side {
                    for x in 0..side {
                        let want = if icon.large.is_some() { (x == y) == ink } else { !ink };
                        assert_eq!(fb.get(2 + x, top + y), want, "{} {side}: ({x}, {y})", theme.id);
                    }
                }
            }
            // One size only: no icon in the themes of the other size.
            let one = if side == 10 {
                GameIcon { large: None, small: Some(&small) }
            } else {
                GameIcon { large: Some(&large), small: None }
            };
            let frame = GameFrame { mode: "", pressed: &InputSet::EMPTY, history: &h, name_ms: 0 };
            let a = render_game(
                &BOARD,
                &S16,
                theme,
                Names::Neutral,
                &GameData { name: "", icon: one, font: None, actions: &[] },
                &frame,
            );
            let b = render_game(
                &BOARD,
                &S16,
                theme,
                Names::Neutral,
                &GameData { name: "", icon: GameIcon::default(), font: None, actions: &[] },
                &frame,
            );
            assert!(a.unwrap() == b.unwrap(), "{}", theme.id);
        }
    }

    /// A long name: cut 6 px before the mode, then it moves; the mode,
    /// the icon and the rule stay.
    #[test]
    fn a_long_name_scrolls_in_its_room() {
        let h = History::default();
        let large = [0xFFu8; 20];
        let small = [0xFFu8; 8];
        for theme in themes() {
            let s = GameScreen::new(&BOARD, &S16, theme, Names::Neutral);
            let name = "The Legend of Zelda Breath";
            let data = GameData {
                name,
                icon: GameIcon { large: Some(&large), small: Some(&small) },
                font: None,
                actions: &[],
            };
            let placed = place(None, &[]).unwrap();
            let frame = |ms| GameFrame { mode: "Switch", pressed: &InputSet::EMPTY, history: &h, name_ms: ms };
            let draw = |ms| {
                let mut fb = FrameBuffer::new();
                s.draw(&mut fb, &data, &placed, &frame(ms)).unwrap();
                fb
            };
            let (start, moved, end) = (draw(0), draw(2000), draw(0));
            assert!(start == end);
            assert!(start != moved, "{}: the name does not move", theme.id);
            let small_font = theme.small;
            let (ma, mb) = small_font.ink_x("Switch").unwrap();
            let mode_x = WIDTH - 2 - (mb - ma);
            let name_x = 2 + s.layout.icon_side + 3;
            let bg = theme.inverted_bar;
            for fb in [&start, &moved] {
                // The gap before the mode and the gap after the icon are background.
                for y in 0..s.layout.bar_rows {
                    for x in (mode_x - 6..mode_x).chain(2 + s.layout.icon_side..name_x) {
                        assert_eq!(fb.get(x, y), bg, "{}: ({x}, {y})", theme.id);
                    }
                }
                // Everything outside the name's room is the same in both.
                for y in 0..HEIGHT {
                    for x in 0..WIDTH {
                        let in_room = (name_x..mode_x - 6).contains(&x) && y < s.layout.bar_rows;
                        if !in_room {
                            assert_eq!(fb.get(x, y), start.get(x, y), "{}: ({x}, {y})", theme.id);
                        }
                    }
                }
            }
        }
    }

    /// The history shows the labels of the actions (step 4): the long
    /// label, else the short one; a history-only action's too. An input
    /// with no action keeps its name; a diagonal shows the arrow unless
    /// both directions have a label.
    #[test]
    fn the_history_shows_the_labels() {
        let theme = **crate::themes::by_id("modern-b").as_ref().unwrap();
        let s = GameScreen::new(&BOARD, &S16, theme, Names::Platform(Platform::Xbox));
        let actions = [
            Action { long: "Jump", ..act(Some(0), Place::Flow, "JUMP") },
            Action { long: "", ..act(Some(1), Place::Flow, "ATK") },
            Action { long: "Map", ..act(Some(9), Place::HistoryOnly, "") },
            Action { long: "Look down", ..act(Some(INPUT_DPAD + 1), Place::HistoryOnly, "") },
        ];
        let mut h = History::default();
        let dr = Dpad(Dpad::DOWN.0 | Dpad::RIGHT.0);
        for (t, d, b) in [
            (0, Dpad::DOWN, Buttons::NONE),
            (100, Dpad::NONE, Buttons::NONE),
            (200, Dpad::NONE, Buttons(Buttons::SOUTH.0 | Buttons::TL.0)),
            (300, Dpad::NONE, Buttons::NONE),
            (400, Dpad::NONE, Buttons::EAST),
            (500, Dpad::NONE, Buttons::START),
            (600, dr, Buttons::NONE),
        ] {
            h.update(t, d, b);
        }
        let texts = |labels: &[Action]| -> Vec<std::string::String> {
            h.entries()
                .iter()
                .map(|e| std::string::String::from(s.main.entry_text_labelled(e, labels).as_str()))
                .collect()
        };
        assert_eq!(texts(&actions), ["Look down", "Jump+LB", "ATK", "Map", "\u{2198}"]);
        assert_eq!(texts(&[]), ["\u{2193}", "A+LB", "B", "Start", "\u{2198}"], "no labels: the names");
        let right = Action { long: "Run", ..act(Some(INPUT_DPAD + 3), Place::HistoryOnly, "") };
        let both = [actions[3], right];
        assert_eq!(texts(&both)[4], "Look down+Run", "a diagonal with two labels");

        // The band draws them: the game screen's history differs from the
        // main screen's, and only in the band.
        let draw = |labels: &[Action]| {
            let mut fb = FrameBuffer::new();
            s.draw_history(&mut fb, &h, labels).unwrap();
            fb
        };
        let (named, labelled) = (draw(&[]), draw(&actions));
        assert!(named != labelled);
        let top = s.main.layout.hist_top;
        assert!(lit(&labelled).iter().all(|p| p.1 >= top), "the labels stay in the band");
    }
}
