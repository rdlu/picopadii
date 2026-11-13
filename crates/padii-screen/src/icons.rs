//! The icons of the icon sidebar (design §6.8.2): a gamepad for the
//! mode, arrows meeting for SOCD, a cross for the D-pad, a sun for the
//! LEDs, and five bars for the LED level; the status marks of M2 part E
//! (owner, 2026-10-26): the unsaved icon of the profile bar (a floppy
//! disk) and the pending-mode mark (an hourglass); and the menu icons of
//! part G (a display for the theme, a chip for BOOTSEL, a bolt for
//! turbo); the icon of each layer of the Fn key (owner, 2026-10-26: a
//! gauge for the quick settings, a person for the user layer, a list for
//! the profiles, ≡ in the menu's bar): 8 × 8 in the menu's list, and as
//! a [`BarIcon`] left of the title in the bar of its which-key page or
//! menu page (round 13); the Rumble page's icon and the dim warning
//! (owner, 2026-10-29); the wrench of the menu's Maintenance entry
//! (owner, 2026-11-05); the gamepad with a link of the added controller
//! and its battery (owner, 2026-11-08: the sidebar mark and the menu's
//! Controller entry).
//!
//! Drawn by hand, MIT, except the Cozette glyphs: U+F254 (the
//! hourglass), U+F108 (the display), U+F2DB (the chip), U+F0E7 (the
//! bolt), U+F0E4 (the gauge), U+F007 (the person), U+F03A (the list),
//! U+F071 (the warning triangle) and U+2630 (≡) of
//! Cozette 1.30.0 by Ines (Copyright (c) 2020, Ines <ines@moonwit.ch>),
//! copied by hand from tools/screen-preview/fonts/bdf/cozette.bdf (the
//! hourglass cut from 10 rows to 8, the pending mark redrawn at 5 × 5
//! from it, ≡ and the warning also at 5 × 5 for the short bars). Those are under
//! Cozette's MIT licence; its text is in
//! crates/padii-screen/fonts-licences/Cozette-LICENSE.txt.

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;

use crate::buffer::Canvas;

/// 8×8, one row per byte, the most significant bit on the left.
pub type Icon = [u8; 8];

/// The icon column: the icons are at most 8 wide, then a gap.
pub const ICON_W: i32 = 8;
pub const ICON_GAP: i32 = 3;
/// The LED bars' width.
pub const BARS_W: i32 = 9;

/// A gamepad: the body, a D-pad hole on the left, two buttons, the grips.
pub const PAD: Icon =
    [0b0000_0000, 0b0111_1110, 0b1101_1101, 0b1000_1011, 0b1101_1111, 0b1111_1111, 0b1100_0011, 0b0000_0000];
/// SOCD: two arrowheads meeting at a bar, 7 wide.
pub const SOCD: Icon =
    [0b0000_0000, 0b1001_0010, 0b1101_0110, 0b1111_1110, 0b1101_0110, 0b1001_0010, 0b0000_0000, 0b0000_0000];
/// The D-pad: an outlined plus, 7×7.
pub const DPAD: Icon =
    [0b0011_1000, 0b0010_1000, 0b1110_1110, 0b1000_0010, 0b1110_1110, 0b0010_1000, 0b0011_1000, 0b0000_0000];
/// LEDs: a sun, 7×7.
pub const SUN: Icon =
    [0b0001_0000, 0b0100_0100, 0b0011_1000, 0b1011_1010, 0b0011_1000, 0b0100_0100, 0b0001_0000, 0b0000_0000];

/// An hourglass, 7 × 8 (Cozette U+F254, cut to 8 rows): in the icon
/// sidebar in place of the gamepad while the mode is pending (the active
/// profile asks for another mode at the next plug-in, §7.4).
pub const HOURGLASS: Icon =
    [0b1111_1110, 0b1111_1110, 0b0111_1100, 0b0011_1000, 0b0011_1000, 0b0111_1100, 0b1111_1110, 0b1111_1110];
/// A display, 7 × 7 (Cozette U+F108): the theme (the menu, part G).
pub const DISPLAY: Icon =
    [0b1111_1110, 0b1000_0010, 0b1000_0010, 0b1000_0010, 0b1111_1110, 0b1111_1110, 0b0011_1000, 0b0000_0000];
/// A chip, 6 × 7 (Cozette U+F2DB): BOOTSEL (the menu, part G).
pub const CHIP: Icon =
    [0b0111_1000, 0b1111_1100, 0b0111_1000, 0b1111_1100, 0b0111_1000, 0b1111_1100, 0b0111_1000, 0b0000_0000];

/// An icon from eight rows of `#` and `.`, the left column first.
const fn icon(rows: [&str; 8]) -> Icon {
    let mut out = [0u8; 8];
    let mut y = 0;
    while y < 8 {
        let r = rows[y].as_bytes();
        let mut x = 0;
        while x < r.len() && x < 8 {
            if r[x] == b'#' {
                out[y] |= 1 << (7 - x);
            }
            x += 1;
        }
        y += 1;
    }
    out
}

/// A gauge, 7 × 6 (Cozette U+F0E4): the quick settings layer.
pub const QUICK: Icon =
    icon(["........", "..###...", ".#.#.#..", "#######.", "#.###.#.", "####.##.", ".##.##..", "........"]);
/// A person, 6 × 8 (Cozette U+F007): the user layer.
pub const USER: Icon =
    icon(["..##....", ".####...", ".####...", "..##....", "........", ".####...", "######..", "######.."]);
/// A list, 7 × 7 (Cozette U+F03A): the profiles layer.
pub const PROFILES: Icon =
    icon(["#.#####.", "........", "#.#####.", "........", "#.#####.", "........", "#.#####.", "........"]);

/// The floppy disk of [`UNSAVED`] as an icon: the menu's Save entry
/// (round 9).
pub const SAVE: Icon =
    icon(["######..", "#.#..##.", "#.#..#.#", "#.####.#", "#......#", "#.####.#", "#.#..#.#", "########"]);

/// A small drawing of any size up to 16 × 8: one row per entry, `w`
/// bits from the most significant of the `u16`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub w: i32,
    pub h: i32,
    pub rows: [u16; 8],
}

pub(crate) const fn mark(w: i32, rows: &[&str]) -> Mark {
    let mut m = Mark { w, h: rows.len() as i32, rows: [0; 8] };
    let mut y = 0;
    while y < rows.len() {
        let r = rows[y].as_bytes();
        let mut x = 0;
        while x < r.len() {
            if r[x] == b'#' {
                m.rows[y] |= 1 << (15 - x);
            }
            x += 1;
        }
        y += 1;
    }
    m
}

/// The unsaved icon of the profile bar (owner, 2026-10-26): a floppy
/// disk, 8 × 8 (the corner cut, the shutter, the label). The RAM config
/// differs from the flash until the save key.
pub const UNSAVED: Mark =
    mark(8, &["######..", "#.#..##.", "#.#..#.#", "#.####.#", "#......#", "#.####.#", "#.#..#.#", "########"]);

/// The pending-mode mark after the mode's name in the text sidebar: the
/// hourglass at 5 × 5 (the 8-row one is taller than some themes' sidebar
/// lines), solid as Cozette's.
pub const PENDING: Mark = mark(5, &["#####", ".###.", "..#..", ".###.", "#####"]);

/// The gamepad of [`PAD`] at 8 × 5 (its grips' row left out): the
/// Theme page's sign of the icon sidebar, before the Sidebar row's value.
pub const PAD_SMALL: Mark = mark(8, &[".######.", "##.###.#", "#...#.##", "##.#####", "##....##"]);

/// ≡, 5 × 7 (Cozette U+2630): the menu, before the title in its bar.
pub const MENU: Mark = mark(5, &["#####", ".....", ".....", "#####", ".....", ".....", "#####"]);
/// ≡ at 5 × 5, for a bar whose letters are shorter than 7 rows.
pub const MENU_SMALL: Mark = mark(5, &["#####", ".....", "#####", ".....", "#####"]);

/// An icon in a bar (owner, 2026-10-26: the menu's ≡, each layer's icon
/// and each menu page's icon left of its title; the unsaved floppy after
/// it): the same drawing at a few heights, the tallest first. A bar
/// draws the tallest one that is no taller than its font's capitals,
/// centred on them ([`BarIcon::for_cap`], round 13: the icons sat a row
/// low and could touch the bar's rule). The last one is at most 5 rows:
/// every bar font's capitals are at least 5 tall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarIcon {
    pub marks: &'static [Mark],
}

impl BarIcon {
    /// The mark for a bar whose capitals are `cap` rows tall: the tallest
    /// that fits, else the smallest.
    pub fn for_cap(&self, cap: i32) -> &Mark {
        let last = &self.marks[self.marks.len() - 1];
        self.marks.iter().find(|m| m.h <= cap).unwrap_or(last)
    }

    /// The widest one: what a title must leave room for.
    pub fn max_w(&self) -> i32 {
        self.marks.iter().map(|m| m.w).max().unwrap_or(0)
    }
}

/// ≡ in the menu's bar.
pub const MENU_BAR: BarIcon = BarIcon { marks: &[MENU, MENU_SMALL] };
/// The gauge in the quick settings' bar: Cozette's U+F0E4 rows 1–6
/// (7 × 6), and a 7 × 5 redraw (the dial, the needle up right, the hub).
pub const QUICK_BAR: BarIcon = BarIcon {
    marks: &[
        mark(7, &["..###..", ".#.#.#.", "#######", "#.###.#", "####.##", ".##.##."]),
        mark(7, &["..###..", ".#...#.", "#...#.#", "#..#..#", "#.###.#"]),
    ],
};
/// The person in the user layer's bar: 6 × 7 (Cozette U+F007 with a
/// three-row head) and 5 × 5.
pub const USER_BAR: BarIcon = BarIcon {
    marks: &[
        mark(6, &["..##..", ".####.", "..##..", "......", ".####.", "######", "######"]),
        mark(5, &[".###.", ".###.", ".....", ".###.", "#####"]),
    ],
};
/// The list in the profiles layer's and the Profiles page's bar:
/// Cozette U+F03A, 7 × 7, and three lines at 6 × 5.
pub const PROFILES_BAR: BarIcon = BarIcon {
    marks: &[
        mark(7, &["#.#####", ".......", "#.#####", ".......", "#.#####", ".......", "#.#####"]),
        mark(6, &["#.####", "......", "#.####", "......", "#.####"]),
    ],
};
/// The floppy disk: the unsaved icon after a bar's title, and the Save
/// entry's. [`UNSAVED`] (8 × 8), the same without the row between the
/// shutter and the label (8 × 7), and 6 × 5.
pub const UNSAVED_BAR: BarIcon = BarIcon {
    marks: &[
        UNSAVED,
        mark(8, &["######..", "#.#..##.", "#.#..#.#", "#.####.#", "#.####.#", "#.#..#.#", "########"]),
        mark(6, &["#####.", "#.#.##", "#....#", "#.##.#", "######"]),
    ],
};
/// The display of the Theme page's bar: [`DISPLAY`]'s 7 × 7, and 7 × 5.
pub const DISPLAY_BAR: BarIcon = BarIcon {
    marks: &[
        mark(7, &["#######", "#.....#", "#.....#", "#.....#", "#######", "#######", "..###.."]),
        mark(7, &["#######", "#.....#", "#.....#", "#######", "..###.."]),
    ],
};
/// The sun of the LEDs page's bar: [`SUN`]'s 7 × 7, and 5 × 5.
pub const SUN_BAR: BarIcon = BarIcon {
    marks: &[
        mark(7, &["...#...", ".#...#.", "..###..", "#.###.#", "..###..", ".#...#.", "...#..."]),
        mark(5, &["#.#.#", ".###.", "#####", ".###.", "#.#.#"]),
    ],
};
/// The gamepad of the Input mode and Default mode pages' bar: [`PAD`]'s
/// 8 × 6, and [`PAD_SMALL`].
pub const PAD_BAR: BarIcon =
    BarIcon { marks: &[mark(8, &[".######.", "##.###.#", "#...#.##", "##.#####", "########", "##....##"]), PAD_SMALL] };
/// SOCD's arrowheads in the SOCD page's bar: [`SOCD`]'s 7 × 5.
pub const SOCD_BAR: BarIcon = BarIcon { marks: &[mark(7, &["#..#..#", "##.#.##", "#######", "##.#.##", "#..#..#"])] };
/// The D-pad page's bar: [`DPAD`]'s outlined plus, 7 × 7, and a plus at
/// 5 × 5.
pub const DPAD_BAR: BarIcon = BarIcon {
    marks: &[
        mark(7, &["..###..", "..#.#..", "###.###", "#.....#", "###.###", "..#.#..", "..###.."]),
        mark(5, &["..#..", "..#..", "#####", "..#..", "..#.."]),
    ],
};
/// The chip of the BOOTSEL page's bar: [`CHIP`]'s 6 × 7, and 5 × 5.
pub const CHIP_BAR: BarIcon = BarIcon {
    marks: &[
        mark(6, &[".####.", "######", ".####.", "######", ".####.", "######", ".####."]),
        mark(5, &[".###.", "#####", ".###.", "#####", ".###."]),
    ],
};
/// A bolt, 6 × 8 (Cozette U+F0E7): the menu's Turbo entry (round 13).
pub const BOLT: Icon =
    icon(["..####..", "..###...", ".###....", ".##.....", "#####...", "..##....", "..#.....", ".#......"]);
/// The bolt of the Turbo page's bar: [`BOLT`]'s 6 × 8, 6 × 7 (its second
/// row left out) and 5 × 5.
pub const BOLT_BAR: BarIcon = BarIcon {
    marks: &[
        mark(6, &["..####", "..###.", ".###..", ".##...", "#####.", "..##..", "..#...", ".#...."]),
        mark(6, &["..####", ".###..", ".##...", "#####.", "..##..", "..#...", ".#...."]),
        mark(5, &["..###", ".##..", "#####", "..##.", ".#..."]),
    ],
};

/// A crescent moon, 6 × 7 (after Cozette U+F186): the menu's Zen entry
/// (round 15).
pub const MOON: Icon =
    icon(["..####..", ".###....", "###.....", "###.....", "###.....", ".###....", "..####..", "........"]);
/// The moon of the Zen page's bar: [`MOON`]'s 6 × 7, and 5 × 5.
pub const MOON_BAR: BarIcon = BarIcon {
    marks: &[
        mark(6, &["..####", ".###..", "###...", "###...", "###...", ".###..", "..####"]),
        mark(5, &[".####", "##...", "##...", "##...", ".####"]),
    ],
};

/// Rumble, 8 × 7, drawn by hand (owner, 2026-10-29: the menu's Rumble
/// entry): a pad's body with a zigzag on each side, the usual sign of a
/// device that vibrates.
pub const RUMBLE: Icon =
    icon(["..####..", "#.#..#.#", ".##..##.", "#.#..#.#", ".##..##.", "#.#..#.#", "..####..", "........"]);
/// The Rumble page's bar: [`RUMBLE`]'s 8 × 7, and 7 × 5.
pub const RUMBLE_BAR: BarIcon = BarIcon {
    marks: &[
        mark(8, &["..####..", "#.#..#.#", ".##..##.", "#.#..#.#", ".##..##.", "#.#..#.#", "..####.."]),
        mark(7, &["..###..", "#.#.#.#", ".##.##.", "#.#.#.#", "..###.."]),
    ],
};

/// The dim warning (owner, 2026-10-29): a solid triangle with a "!" cut
/// out, 7 × 7 (Cozette U+F071, the same as its U+26A0), and a 5 × 5
/// redraw. Before a brightness below 20 % on the LEDs page and in the
/// brightness banner.
pub const WARN_BAR: BarIcon = BarIcon {
    marks: &[
        mark(7, &["...#...", "..###..", "..#.#..", ".##.##.", ".#####.", "###.###", "#######"]),
        mark(5, &["..#..", ".#.#.", "##.##", "#####", "##.##"]),
    ],
};

/// The warning sign of [`WARN_BAR`] as an icon, 7 × 7 (Cozette
/// U+F071): the menu's Factory reset entry (owner, 2026-11-05).
pub const WARN: Icon =
    icon(["...#....", "..###...", "..#.#...", ".##.##..", ".#####..", "###.###.", "#######.", "........"]);

/// Information, 7 × 7, drawn by hand (owner, 2026-11-03: the menu's
/// About entry; since 2026-11-10 the Stats and Credits entries of the
/// Maintenance submenu): a solid circle with an "i" cut out.
pub const INFO: Icon =
    icon(["..###...", ".##.##..", "#######.", "##..###.", "###.###.", ".#...#..", "..###...", "........"]);
/// The Stats and Credits pages' bar: [`INFO`]'s 7 × 7, and a 5 × 5 redraw.
pub const INFO_BAR: BarIcon = BarIcon {
    marks: &[
        mark(7, &["..###..", ".##.##.", "#######", "##..###", "###.###", ".#...#.", "..###.."]),
        mark(5, &[".###.", "##.##", "#####", "##.##", ".#.#."]),
    ],
};

/// A wrench, 6 × 7, drawn by hand (owner, 2026-11-05: the menu's
/// Maintenance entry, the rare entries BOOTSEL and Factory reset): an
/// open jaw on a handle that goes down to the left.
pub const WRENCH: Icon =
    icon(["....#.#.", "....#.#.", "....###.", "...###..", "..###...", ".###....", ".##.....", "........"]);
/// The Maintenance page's bar: [`WRENCH`]'s 6 × 7, and a 5 × 5 redraw.
pub const WRENCH_BAR: BarIcon = BarIcon {
    marks: &[
        mark(6, &["...#.#", "...#.#", "...###", "..###.", ".###..", "###...", "##...."]),
        mark(5, &["..#.#", "..###", ".###.", "###..", "##..."]),
    ],
};

/// A gamepad with a link, 8 × 7, drawn by hand (owner, 2026-11-08: the
/// added controller on the host port): a plug's loop and stem over the
/// pad's body, two holes, the grips. Symmetric left to right. The sidebar
/// mark of the host port and the menu's Controller entry.
pub const PAD_LINK: Icon =
    icon(["..####..", "..#..#..", "...##...", ".######.", "##.##.##", "########", "##....##", "........"]);
/// The Controller pages' bar: [`PAD_LINK`]'s 8 × 7, and 8 × 5 (the loop
/// left out).
pub const PAD_LINK_BAR: BarIcon = BarIcon {
    marks: &[
        mark(8, &["..####..", "..#..#..", "...##...", ".######.", "##.##.##", "########", "##....##"]),
        mark(8, &["...##...", ".######.", "##.##.##", "########", "##....##"]),
    ],
};

/// The battery's width (owner, 2026-11-08: the added controller's level,
/// 0 to 4 cells): the case 10 columns, the cap 1.
pub const BATTERY_W: i32 = 11;
/// The battery's height.
pub const BATTERY_H: i32 = 5;

/// Draws the battery with `cells` of 4 lit, its bottom left at `at` (it
/// sits on a baseline, as [`draw_mark`]): the case, a fill of two columns
/// for each cell from the left, the cap at the right on the middle rows.
pub fn draw_battery<D: Canvas>(target: &mut D, cells: u8, at: Point, color: BinaryColor) -> Result<(), D::Error> {
    let mut fill = 0u16;
    for i in 0..cells.min(4) {
        fill |= 0x6000 >> (2 * i);
    }
    let side = 0x8040 | 0x0020 | fill;
    let rows = [0xFFC0, side, side, side, 0xFFC0];
    target.blit(at.x, at.y - BATTERY_H + 1, &rows, color)
}

/// Every bar icon, for the tests and the previews.
pub const BAR_ICONS: [BarIcon; 18] = [
    MENU_BAR,
    QUICK_BAR,
    USER_BAR,
    PROFILES_BAR,
    UNSAVED_BAR,
    DISPLAY_BAR,
    SUN_BAR,
    PAD_BAR,
    SOCD_BAR,
    DPAD_BAR,
    CHIP_BAR,
    BOLT_BAR,
    MOON_BAR,
    RUMBLE_BAR,
    WARN_BAR,
    INFO_BAR,
    WRENCH_BAR,
    PAD_LINK_BAR,
];

/// Draws `m` with its bottom left at `at` (it sits on a baseline).
pub fn draw_mark<D: Canvas>(target: &mut D, m: &Mark, at: Point, color: BinaryColor) -> Result<(), D::Error> {
    let h = m.h.clamp(0, m.rows.len() as i32);
    // The columns of the width only: the top `w` bits.
    let keep = (0xFFFF_0000_u32 >> m.w.clamp(0, 16)) as u16;
    let mut rows = m.rows;
    rows.iter_mut().for_each(|r| *r &= keep);
    target.blit(at.x, at.y - m.h + 1, &rows[..h as usize], color)
}

/// Draws `icon` with its top left at `at`.
pub fn draw_icon<D: Canvas>(target: &mut D, icon: &Icon, at: Point) -> Result<(), D::Error> {
    let rows = icon.map(|r| u16::from(r) << 8);
    target.blit(at.x, at.y, &rows, BinaryColor::On)
}
/// How many of the five bars a brightness lights: 0 when off, at least
/// one when on.
pub fn lit_bars(percent: Option<u8>) -> i32 {
    match percent {
        None | Some(0) => 0,
        Some(p) => ((p.min(100) as i32 * 5 + 50) / 100).max(1),
    }
}

/// Five bars rising to the right, `lit` of them full, the others a dot
/// on the bottom row; the bottom row is `at.y + 6`.
pub fn draw_bars<D: Canvas>(target: &mut D, lit: i32, at: Point) -> Result<(), D::Error> {
    let mut rows = [0u16; 7];
    for i in 0..5 {
        let h = if i < lit { i + 2 } else { 1 };
        for row in &mut rows[(7 - h) as usize..] {
            *row |= 0x8000 >> (i * 2);
        }
    }
    target.blit(at.x, at.y, &rows, BinaryColor::On)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Factory reset entry's icon is the 7 × 7 mark of its page's bar.
    #[test]
    fn the_warning_icon_is_the_bar_mark() {
        let m = &WARN_BAR.marks[0];
        for (y, row) in WARN.iter().enumerate().take(7) {
            assert_eq!(u16::from(*row) << 8, m.rows[y], "row {y}");
        }
        assert_eq!(WARN[7], 0);
    }

    /// The Maintenance entry's icon is the 6 × 7 mark of its page's bar,
    /// one column to the right.
    #[test]
    fn the_wrench_icon_is_the_bar_mark() {
        let m = &WRENCH_BAR.marks[0];
        for (y, row) in WRENCH.iter().enumerate().take(7) {
            assert_eq!(u16::from(*row) << 9, m.rows[y], "row {y}");
        }
        assert_eq!(WRENCH[7], 0);
    }

    #[test]
    fn icons_fit_their_column() {
        for icon in
            [PAD, SOCD, DPAD, SUN, QUICK, USER, PROFILES, SAVE, BOLT, DISPLAY, CHIP, RUMBLE, WARN, WRENCH, PAD_LINK]
        {
            assert!(icon.iter().all(|r| r.count_ones() <= ICON_W as u32));
        }
        // The 7×7 icons are symmetric left to right.
        for icon in [SOCD, DPAD, SUN, WARN] {
            for row in icon {
                assert_eq!(row >> 1, (row >> 1).reverse_bits() >> 1, "{row:08b}");
            }
        }
    }

    #[test]
    fn marks() {
        for m in [UNSAVED, PENDING, MENU, MENU_SMALL]
            .into_iter()
            .chain(BAR_ICONS.iter().flat_map(|b| b.marks.iter().copied()))
        {
            for (y, r) in m.rows.iter().enumerate() {
                assert_eq!(r & !(u16::MAX << (16 - m.w)), 0, "row {y} wider than {}", m.w);
                if y as i32 >= m.h {
                    assert_eq!(*r, 0, "row {y}");
                }
            }
            assert!(m.rows[0] != 0 && m.rows[m.h as usize - 1] != 0, "the first and last rows have ink");
        }
        // Bar icons: the tallest first, the last at most 5 rows (the
        // shortest capitals of a bar font), at most 8 rows and wide.
        for b in BAR_ICONS {
            assert!(b.marks.windows(2).all(|w| w[0].h > w[1].h), "{b:?}");
            assert!(b.marks[b.marks.len() - 1].h <= 5 && b.marks[0].h <= 8 && b.max_w() <= 8, "{b:?}");
        }
        assert_eq!(UNSAVED_BAR.for_cap(9).h, 8);
        assert_eq!(UNSAVED_BAR.for_cap(7).h, 7);
        assert_eq!(UNSAVED_BAR.for_cap(6).h, 5);
        assert_eq!(UNSAVED_BAR.for_cap(3).h, 5);
        // The rumble icon (8 wide) and the warning are symmetric left to
        // right.
        for row in RUMBLE {
            assert_eq!(row, row.reverse_bits(), "{row:08b}");
        }
        for m in WARN_BAR.marks {
            for r in &m.rows[..m.h as usize] {
                let bits = r >> (16 - m.w);
                assert_eq!(bits, bits.reverse_bits() >> (16 - m.w), "{r:016b}");
            }
        }
        // The gamepad with a link (8 wide) is symmetric left to right, as
        // an icon and in each bar size.
        for row in PAD_LINK {
            assert_eq!(row, row.reverse_bits(), "{row:08b}");
        }
        for m in PAD_LINK_BAR.marks {
            for r in &m.rows[..m.h as usize] {
                assert_eq!(r >> 8, (r >> 8).reverse_bits() >> 8, "{r:016b}");
            }
        }
        // The hourglass is symmetric both ways.
        for y in 0..5 {
            assert_eq!(PENDING.rows[y], PENDING.rows[4 - y]);
            assert_eq!(PENDING.rows[y] >> 11, (PENDING.rows[y] >> 11).reverse_bits() >> 11);
        }
    }

    /// The battery: 11 × 5, two columns of fill for each cell, the case
    /// and the cap always.
    #[test]
    fn battery() {
        use crate::buffer::FrameBuffer;
        for cells in 0..=5u8 {
            let mut fb = FrameBuffer::new();
            draw_battery(&mut fb, cells, Point::new(0, BATTERY_H - 1), BinaryColor::On).unwrap();
            let lit = (0..BATTERY_W).flat_map(|x| (0..BATTERY_H).map(move |y| (x, y))).filter(|&(x, y)| fb.get(x, y));
            // The case 10 + 10 + 2 × 3, the cap 3; a cell 2 × 3.
            assert_eq!(lit.count(), 10 + 10 + 6 + 3 + 6 * usize::from(cells.min(4)), "{cells}");
            assert!((0..64).all(|y| !fb.get(BATTERY_W, y)) && (0..128).all(|x| !fb.get(x, BATTERY_H)));
        }
    }

    #[test]
    fn bars() {
        assert_eq!([None, Some(0), Some(1), Some(60), Some(100), Some(255)].map(lit_bars), [0, 0, 1, 3, 5, 5]);
    }
}
