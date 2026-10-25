//! The icons of the icon sidebar (design §6.8.2): a gamepad for the
//! mode, arrows meeting for SOCD, a cross for the D-pad, a sun for the
//! LEDs, and five bars for the LED level. Drawn by hand, MIT.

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
        for icon in [PAD, SOCD, DPAD, SUN] {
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
    fn bars() {
        assert_eq!([None, Some(0), Some(1), Some(60), Some(100), Some(255)].map(lit_bars), [0, 0, 1, 3, 5, 5]);
    }
}
