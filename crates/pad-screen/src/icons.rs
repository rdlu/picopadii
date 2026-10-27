//! The icons of the icon sidebar (design §6.8.2): a gamepad for the
//! mode, arrows meeting for SOCD, a cross for the D-pad, a sun for the
//! LEDs, and five bars for the LED level; the status marks of M2 part E
//! (owner, 2026-10-26): the unsaved icon of the profile bar (a floppy
//! disk) and the pending-mode mark (an hourglass); and the menu icons of
//! part G (a display for the theme, a chip for BOOTSEL); the icon of
//! each layer of the Fn key (owner, 2026-10-26: a gauge for the quick
//! settings, a person for the user layer, a list for the profiles, ≡ in
//! the menu's bar): 8 × 8 in the menu of a model with no Fn key, and as
//! a [`BarIcon`] left of the title in the bar of its which-key page.
//!
//! Drawn by hand, MIT, except the Cozette glyphs: U+F254 (the
//! hourglass), U+F108 (the display), U+F2DB (the chip), U+F0E4 (the
//! gauge), U+F007 (the person), U+F03A (the list) and U+2630 (≡) of
//! Cozette 1.30.0 by Ines (Copyright (c) 2020, Ines <ines@moonwit.ch>),
//! copied by hand from tools/screen-preview/fonts/bdf/cozette.bdf (the
//! hourglass cut from 10 rows to 8, the pending mark redrawn at 5 × 5
//! from it, ≡ also at 5 × 5 for the short bars). Those are under
//! Cozette's MIT licence; its text is in
//! crates/pad-screen/fonts-licences/Cozette-LICENSE.txt.

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;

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

/// A mark before a title in a bar (owner, 2026-10-26: the menu's ≡, and
/// each layer's icon left of its title, as the menu does): the tall one
/// where the bar's letters are at least as tall, else the small one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarIcon {
    pub tall: Mark,
    pub small: Mark,
}

impl BarIcon {
    /// The mark for a bar whose letters rise `up` rows over the baseline.
    pub const fn for_height(&self, up: i32) -> &Mark {
        if up >= self.tall.h { &self.tall } else { &self.small }
    }

    /// The widest of the two: what a title must leave room for.
    pub const fn max_w(&self) -> i32 {
        if self.tall.w > self.small.w { self.tall.w } else { self.small.w }
    }
}

/// ≡ in the menu's bar.
pub const MENU_BAR: BarIcon = BarIcon { tall: MENU, small: MENU_SMALL };
/// The gauge in the quick settings' bar: Cozette's U+F0E4 rows 1–6
/// (7 × 6), and a 7 × 5 redraw (the dial, the needle up right, the hub).
pub const QUICK_BAR: BarIcon = BarIcon {
    tall: mark(7, &["..###..", ".#.#.#.", "#######", "#.###.#", "####.##", ".##.##."]),
    small: mark(7, &["..###..", ".#...#.", "#...#.#", "#..#..#", "#.###.#"]),
};
/// The person in the user layer's bar: 6 × 7 (Cozette U+F007 with a
/// three-row head) and 5 × 5.
pub const USER_BAR: BarIcon = BarIcon {
    tall: mark(6, &["..##..", ".####.", "..##..", "......", ".####.", "######", "######"]),
    small: mark(5, &[".###.", ".###.", ".....", ".###.", "#####"]),
};
/// The list in the profiles layer's bar: Cozette U+F03A, 7 × 7, and
/// three lines at 6 × 5.
pub const PROFILES_BAR: BarIcon = BarIcon {
    tall: mark(7, &["#.#####", ".......", "#.#####", ".......", "#.#####", ".......", "#.#####"]),
    small: mark(6, &["#.####", "......", "#.####", "......", "#.####"]),
};

/// Draws `m` with its bottom left at `at` (it sits on a baseline).
pub fn draw_mark<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    m: &Mark,
    at: Point,
    color: BinaryColor,
) -> Result<(), D::Error> {
    let top = at.y - m.h + 1;
    let pixels = (0..m.h).flat_map(move |y| {
        (0..m.w)
            .filter(move |x| m.rows[y as usize] >> (15 - x) & 1 == 1)
            .map(move |x| Pixel(Point::new(at.x + x, top + y), color))
    });
    target.draw_iter(pixels)
}

/// Draws `icon` with its top left at `at`.
pub fn draw_icon<D: DrawTarget<Color = BinaryColor>>(target: &mut D, icon: &Icon, at: Point) -> Result<(), D::Error> {
    let pixels = icon.iter().enumerate().flat_map(move |(y, row)| {
        (0..8)
            .filter(move |x| row >> (7 - x) & 1 == 1)
            .map(move |x| Pixel(at + Point::new(x, y as i32), BinaryColor::On))
    });
    target.draw_iter(pixels)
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
pub fn draw_bars<D: DrawTarget<Color = BinaryColor>>(target: &mut D, lit: i32, at: Point) -> Result<(), D::Error> {
    let pixels = (0..5).flat_map(move |i| {
        let h = if i < lit { i + 2 } else { 1 };
        (0..h).map(move |y| Pixel(at + Point::new(i * 2, 6 - y), BinaryColor::On))
    });
    target.draw_iter(pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_fit_their_column() {
        for icon in [PAD, SOCD, DPAD, SUN, QUICK, USER, PROFILES, SAVE] {
            assert!(icon.iter().all(|r| r.count_ones() <= ICON_W as u32));
        }
        // The 7×7 icons are symmetric left to right.
        for icon in [SOCD, DPAD, SUN] {
            for row in icon {
                assert_eq!(row >> 1, (row >> 1).reverse_bits() >> 1, "{row:08b}");
            }
        }
    }

    #[test]
    fn marks() {
        let bar = [MENU_BAR, QUICK_BAR, USER_BAR, PROFILES_BAR];
        for m in [UNSAVED, PENDING, MENU, MENU_SMALL].into_iter().chain(bar.iter().flat_map(|b| [b.tall, b.small])) {
            for (y, r) in m.rows.iter().enumerate() {
                assert_eq!(r & !(u16::MAX << (16 - m.w)), 0, "row {y} wider than {}", m.w);
                if y as i32 >= m.h {
                    assert_eq!(*r, 0, "row {y}");
                }
            }
            assert!(m.rows[0] != 0 && m.rows[m.h as usize - 1] != 0, "the first and last rows have ink");
        }
        // The hourglass is symmetric both ways.
        for y in 0..5 {
            assert_eq!(PENDING.rows[y], PENDING.rows[4 - y]);
            assert_eq!(PENDING.rows[y] >> 11, (PENDING.rows[y] >> 11).reverse_bits() >> 11);
        }
    }

    #[test]
    fn bars() {
        assert_eq!([None, Some(0), Some(1), Some(60), Some(100), Some(255)].map(lit_bars), [0, 0, 1, 3, 5, 5]);
    }
}
