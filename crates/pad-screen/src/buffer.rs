//! A 1 KB frame buffer in the SSD1306 page layout, the [`Canvas`] that
//! pad-screen draws on, and a short string buffer for the text lines.
//!
//! The drawing goes by rows of bits ([`Canvas::blit`]) and by rectangles
//! (`fill_solid`). The frame buffer writes these into its page bytes;
//! any other target gets them pixel by pixel (design §6.8.6).

use core::convert::Infallible;
use core::fmt;

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use crate::{HEIGHT, WIDTH};

const W: usize = WIDTH as usize;
const PAGES: usize = HEIGHT as usize / 8;

/// A target for pad-screen's drawing. The text, the key shapes and the
/// icons come as rows of bits through [`Canvas::blit`]; the default
/// draws them pixel by pixel, [`FrameBuffer`] writes its page bytes.
pub trait Canvas: DrawTarget<Color = BinaryColor> {
    /// Draws a bitmap up to 16 columns wide: `rows[i]` on row `top + i`,
    /// bit 15 in the column `left`, bit 14 in the next one. Set bits get
    /// `color`; the others stay as they are. Pixels off the target are
    /// dropped.
    fn blit(&mut self, left: i32, top: i32, rows: &[u16], color: BinaryColor) -> Result<(), Self::Error> {
        let pixels = rows.iter().zip(top..).flat_map(move |(&row, y)| {
            (0..16).filter(move |x| row << x & 0x8000 != 0).map(move |x| Pixel(Point::new(left + x, y), color))
        });
        self.draw_iter(pixels)
    }

    /// Draws a bitmap `height` rows high (at most 16): `cols[i]` in
    /// column `left + i`, bit 0 on row `top`, bit 1 on the next one; no
    /// bit at `height` or above. Set bits get `color`; the others stay as
    /// they are. Pixels off the target are dropped.
    fn blit_columns(
        &mut self,
        left: i32,
        top: i32,
        height: i32,
        cols: &[u16],
        color: BinaryColor,
    ) -> Result<(), Self::Error> {
        let _ = height;
        let pixels = cols.iter().zip(left..).flat_map(move |(&col, x)| {
            (0..16).filter(move |y| col >> y & 1 != 0).map(move |y| Pixel(Point::new(x, top + y), color))
        });
        self.draw_iter(pixels)
    }
}

/// A one-pixel line on row `y` from `x0` to `x1` (both included, in any
/// order): the pixels of a 1 px `Line`, drawn as a rectangle, so that
/// [`FrameBuffer`] fills it a page byte at a time.
pub fn hline<D: Canvas>(target: &mut D, x0: i32, x1: i32, y: i32, color: BinaryColor) -> Result<(), D::Error> {
    target.fill_solid(&Rectangle::with_corners(Point::new(x0, y), Point::new(x1, y)), color)
}

/// The 128 × 64 screen, one bit per pixel: 8 pages of 128 columns, each
/// byte 8 rows with bit 0 on top, as the SSD1306 and the SH1106 take it.
/// Pixels off the screen are dropped.
#[derive(Clone, PartialEq, Eq)]
pub struct FrameBuffer(pub [[u8; W]; PAGES]);

impl Default for FrameBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameBuffer {
    pub const fn new() -> Self {
        Self([[0; W]; PAGES])
    }

    pub fn get(&self, x: i32, y: i32) -> bool {
        (0..WIDTH).contains(&x) && (0..HEIGHT).contains(&y) && self.0[y as usize / 8][x as usize] >> (y % 8) & 1 == 1
    }

    /// The pages, as they go to the panel.
    pub fn pages(&self) -> &[[u8; W]; PAGES] {
        &self.0
    }

    fn set(&mut self, x: i32, y: i32, on: bool) {
        if (0..WIDTH).contains(&x) && (0..HEIGHT).contains(&y) {
            let byte = &mut self.0[y as usize / 8][x as usize];
            let bit = 1 << (y % 8);
            if on {
                *byte |= bit;
            } else {
                *byte &= !bit;
            }
        }
    }
}

impl OriginDimensions for FrameBuffer {
    fn size(&self) -> Size {
        Size::new(WIDTH as u32, HEIGHT as u32)
    }
}

impl DrawTarget for FrameBuffer {
    type Color = BinaryColor;
    type Error = Infallible;

    fn draw_iter<I: IntoIterator<Item = Pixel<BinaryColor>>>(&mut self, pixels: I) -> Result<(), Infallible> {
        for Pixel(p, c) in pixels {
            self.set(p.x, p.y, c.is_on());
        }
        Ok(())
    }

    /// A page at a time: one mask for the area's rows in each page.
    fn fill_solid(&mut self, area: &Rectangle, color: BinaryColor) -> Result<(), Infallible> {
        let area = area.intersection(&self.bounding_box());
        let Some(bottom_right) = area.bottom_right() else { return Ok(()) };
        // On the screen after the intersection: not negative.
        let (x0, x1) = (area.top_left.x as usize, bottom_right.x as usize);
        let (y0, y1) = (area.top_left.y as usize, bottom_right.y as usize);
        for page in y0 / 8..=y1 / 8 {
            let first = y0.max(page * 8) - page * 8;
            let last = y1.min(page * 8 + 7) - page * 8;
            let mask = (0xFFu8 << first) & (0xFFu8 >> (7 - last));
            let bytes = &mut self.0[page][x0..=x1];
            if mask == 0xFF {
                bytes.fill(if color.is_on() { 0xFF } else { 0 });
            } else if color.is_on() {
                bytes.iter_mut().for_each(|b| *b |= mask);
            } else {
                bytes.iter_mut().for_each(|b| *b &= !mask);
            }
        }
        Ok(())
    }

    fn clear(&mut self, color: BinaryColor) -> Result<(), Infallible> {
        let b = if color.is_on() { 0xFF } else { 0 };
        self.0 = [[b; W]; PAGES];
        Ok(())
    }
}

impl Canvas for FrameBuffer {
    /// Turned into columns, 16 rows at a time ([`transpose8`] on each 8 × 8
    /// block), then drawn as [`blit_columns`](Canvas::blit_columns) does.
    /// A row's pixels one by one took about 10 instructions each on the
    /// Cortex-M0: an icon took about 700 (design §6.8.6).
    fn blit(&mut self, left: i32, top: i32, rows: &[u16], color: BinaryColor) -> Result<(), Infallible> {
        for (block, y) in rows.chunks(16).zip((top..).step_by(16)) {
            let all = block.iter().fold(0, |a, &r| a | r);
            // The right half only when a row has a bit in it.
            let halves = if all & 0x00FF == 0 { 1 } else { 2 };
            let mut cols = [0u16; 16];
            for (k, eight) in block.chunks(8).enumerate() {
                for half in 0..halves {
                    let mut bytes = [0u8; 8];
                    for (b, &r) in bytes.iter_mut().zip(eight) {
                        // The left half is the high byte.
                        *b = (r >> (8 - 8 * half)) as u8;
                    }
                    for (c, t) in cols[8 * half..8 * half + 8].iter_mut().zip(transpose8(bytes)) {
                        *c |= u16::from(t) << (8 * k);
                    }
                }
            }
            // A block is at most 16 rows: the cast keeps the value.
            self.blit_columns(left, y, block.len() as i32, &cols[..8 * halves], color)?;
        }
        Ok(())
    }

    /// A page at a time: each column's bits shifted to the row in the
    /// page, one byte per column. A bitmap in one page or two (all text
    /// and keys up to 9 rows high) is one pass over its columns.
    ///
    /// On the pad it runs from RAM (as embassy-rp's `ram_func`): it is
    /// the hottest code of the draw, and the flash's cache is small and
    /// shared with core 0 (design §6.8.6).
    #[cfg_attr(all(target_arch = "arm", target_os = "none"), inline(never))]
    #[cfg_attr(all(target_arch = "arm", target_os = "none"), unsafe(link_section = ".data.ram_func"))]
    fn blit_columns(
        &mut self,
        left: i32,
        top: i32,
        height: i32,
        cols: &[u16],
        color: BinaryColor,
    ) -> Result<(), Infallible> {
        // The columns on the screen.
        let mut cols = cols;
        let mut x = left;
        if x < 0 {
            cols = cols.get((-x) as usize..).unwrap_or(&[]);
            x = 0;
        }
        if x >= WIDTH || cols.is_empty() {
            return Ok(());
        }
        // On the screen: from 0 to 127.
        let x = x as usize;
        let cols = &cols[..cols.len().min(W - x)];
        let n = cols.len();
        // Floor division: a negative `top` starts in page -1.
        let (page, shift) = (top >> 3, (top & 7) as u32);
        // The rows from the top of `page`: 8 per page.
        let span = shift as i32 + height;
        let on_screen = |p: i32| (0..PAGES as i32).contains(&p);
        let on = color.is_on();
        if span <= 8 && on_screen(page) {
            let bytes = &mut self.0[page as usize][x..x + n];
            if on {
                bytes.iter_mut().zip(cols).for_each(|(b, &c)| *b |= (c << shift) as u8);
            } else {
                bytes.iter_mut().zip(cols).for_each(|(b, &c)| *b &= !((c << shift) as u8));
            }
        } else if span <= 16 && on_screen(page) && on_screen(page + 1) {
            let (upper, lower) = self.0.split_at_mut(page as usize + 1);
            let pairs = upper[page as usize][x..x + n].iter_mut().zip(&mut lower[0][x..x + n]).zip(cols);
            if on {
                for ((a, b), &c) in pairs {
                    let w = u32::from(c) << shift;
                    *a |= w as u8;
                    *b |= (w >> 8) as u8;
                }
            } else {
                for ((a, b), &c) in pairs {
                    let w = u32::from(c) << shift;
                    *a &= !(w as u8);
                    *b &= !((w >> 8) as u8);
                }
            }
        } else if on_screen(page) && on_screen(page + 2) {
            // Three pages (the tall bar fonts): one pass, as for two.
            let (upper, rest) = self.0.split_at_mut(page as usize + 1);
            let (middle, lower) = rest.split_at_mut(1);
            let a = upper[page as usize][x..x + n].iter_mut();
            let triples = a.zip(&mut middle[0][x..x + n]).zip(&mut lower[0][x..x + n]).zip(cols);
            if on {
                for (((a, b), d), &c) in triples {
                    let w = u32::from(c) << shift;
                    *a |= w as u8;
                    *b |= (w >> 8) as u8;
                    *d |= (w >> 16) as u8;
                }
            } else {
                for (((a, b), d), &c) in triples {
                    let w = u32::from(c) << shift;
                    *a &= !(w as u8);
                    *b &= !((w >> 8) as u8);
                    *d &= !((w >> 16) as u8);
                }
            }
        } else {
            // Some pages off the screen: one page at a time.
            for k in 0..3 {
                let down = 8 * k as u32;
                if !on_screen(page + k) || span <= 8 * k {
                    continue;
                }
                let bytes = &mut self.0[(page + k) as usize][x..x + n];
                for (b, &c) in bytes.iter_mut().zip(cols) {
                    let w = (u32::from(c) << shift >> down) as u8;
                    if on {
                        *b |= w;
                    } else {
                        *b &= !w;
                    }
                }
            }
        }
        Ok(())
    }
}

/// Turns an 8 × 8 bitmap from rows to columns: `rows[y]` has column 0
/// in bit 7; the result's byte `x` is column `x`, with row 0 in bit 0.
/// The 32-bit transpose of Hacker's Delight (7-3), in about 40
/// instructions on the Cortex-M0.
fn transpose8(rows: [u8; 8]) -> [u8; 8] {
    // The rows bottom up, so that row 0 ends in bit 0 of each column.
    let word = |a: usize| u32::from_be_bytes([rows[7 - a], rows[6 - a], rows[5 - a], rows[4 - a]]);
    let (mut x, mut y) = (word(0), word(4));
    let mut t = (x ^ (x >> 7)) & 0x00AA_00AA;
    x ^= t ^ (t << 7);
    t = (y ^ (y >> 7)) & 0x00AA_00AA;
    y ^= t ^ (t << 7);
    t = (x ^ (x >> 14)) & 0x0000_CCCC;
    x ^= t ^ (t << 14);
    t = (y ^ (y >> 14)) & 0x0000_CCCC;
    y ^= t ^ (t << 14);
    let hi = (x & 0xF0F0_F0F0) | ((y >> 4) & 0x0F0F_0F0F);
    let lo = ((x << 4) & 0xF0F0_F0F0) | (y & 0x0F0F_0F0F);
    let [a, b, c, d] = hi.to_be_bytes();
    let [e, f, g, h] = lo.to_be_bytes();
    [a, b, c, d, e, f, g, h]
}

/// A short UTF-8 string on the stack. Writes past the end are cut at a
/// character boundary.
#[derive(Clone, Copy)]
pub struct StrBuf<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> Default for StrBuf<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> StrBuf<N> {
    pub const fn new() -> Self {
        Self { buf: [0; N], len: 0 }
    }

    pub fn as_str(&self) -> &str {
        // Only whole characters are ever written.
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }

    pub fn push(&mut self, c: char) {
        // ASCII: one byte, no copy.
        if c.is_ascii() {
            if let Some(b) = self.buf.get_mut(self.len) {
                *b = c as u8;
                self.len += 1;
            }
            return;
        }
        let mut tmp = [0u8; 4];
        let s = c.encode_utf8(&mut tmp);
        if self.len + s.len() <= N {
            self.buf[self.len..self.len + s.len()].copy_from_slice(s.as_bytes());
            self.len += s.len();
        }
    }

    pub fn push_str(&mut self, s: &str) {
        // All of it in one copy when it fits; else a character at a time.
        if self.len + s.len() <= N {
            self.buf[self.len..self.len + s.len()].copy_from_slice(s.as_bytes());
            self.len += s.len();
        } else {
            s.chars().for_each(|c| self.push(c));
        }
    }
}

impl<const N: usize> fmt::Write for StrBuf<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.push_str(s);
        Ok(())
    }
}

/// A frame buffer drawn pixel by pixel: the default [`Canvas`] methods,
/// the reference for the page-byte ones of [`FrameBuffer`].
#[cfg(test)]
#[derive(Default)]
pub(crate) struct PerPixel(pub FrameBuffer);

#[cfg(test)]
impl OriginDimensions for PerPixel {
    fn size(&self) -> Size {
        self.0.size()
    }
}

#[cfg(test)]
impl DrawTarget for PerPixel {
    type Color = BinaryColor;
    type Error = Infallible;

    fn draw_iter<I: IntoIterator<Item = Pixel<BinaryColor>>>(&mut self, pixels: I) -> Result<(), Infallible> {
        self.0.draw_iter(pixels)
    }
}

#[cfg(test)]
impl Canvas for PerPixel {}

#[cfg(test)]
mod tests {
    use super::*;
    use core::fmt::Write;

    /// Every bitmap shape at every shift of a page and over each edge.
    #[test]
    fn blits_equal_the_per_pixel_drawing() {
        let rows: [u16; 16] = core::array::from_fn(|i| 0xA5C3_u16.rotate_left(i as u32 * 3) | 0x8001);
        let cols: [u16; 16] = core::array::from_fn(|i| 0x3C5A_u16.rotate_left(i as u32 * 5) | 0x0101);
        for color in [BinaryColor::On, BinaryColor::Off] {
            for (left, top) in (-17..=130).step_by(7).flat_map(|x| (-17..=66).map(move |y| (x, y))) {
                for n in [1, 5, 8, 9, 16] {
                    let start = if color.is_on() { 0 } else { 0xFF };
                    let (mut fast, mut slow) =
                        (FrameBuffer([[start; W]; PAGES]), PerPixel(FrameBuffer([[start; W]; PAGES])));
                    fast.blit(left, top, &rows[..n], color).unwrap();
                    slow.blit(left, top, &rows[..n], color).unwrap();
                    assert!(fast == slow.0, "rows {n} at ({left}, {top}) {color:?}");
                    let height = n as i32;
                    let c: [u16; 16] = core::array::from_fn(|i| cols[i] & (0xFFFF >> (16 - n)));
                    fast.blit_columns(left, top, height, &c[..n], color).unwrap();
                    slow.blit_columns(left, top, height, &c[..n], color).unwrap();
                    assert!(fast == slow.0, "columns {n} at ({left}, {top}) {color:?}");
                }
            }
        }
    }

    /// The transpose puts row `y`, column `x` in bit `y` of byte `x`.
    #[test]
    fn transpose8_turns_rows_into_columns() {
        for seed in 0u32..200 {
            let rows: [u8; 8] = core::array::from_fn(|i| (seed.wrapping_mul(2_654_435_761) >> (i * 3)) as u8);
            let cols = transpose8(rows);
            for (y, row) in rows.iter().enumerate() {
                for (x, col) in cols.iter().enumerate() {
                    assert_eq!(row >> (7 - x) & 1, col >> y & 1, "{rows:?} ({x}, {y})");
                }
            }
        }
    }

    #[test]
    fn page_layout() {
        let mut fb = FrameBuffer::new();
        Pixel(Point::new(3, 9), BinaryColor::On).draw(&mut fb).unwrap();
        Pixel(Point::new(-1, 9), BinaryColor::On).draw(&mut fb).unwrap();
        Pixel(Point::new(3, 64), BinaryColor::On).draw(&mut fb).unwrap();
        assert_eq!(fb.0[1][3], 0b10);
        assert!(fb.get(3, 9));
        assert_eq!(fb.0.iter().flatten().filter(|&&b| b != 0).count(), 1);
        fb.fill_solid(&Rectangle::new(Point::new(126, 62), Size::new(5, 5)), BinaryColor::On).unwrap();
        assert!(fb.get(127, 63) && fb.get(126, 62) && !fb.get(125, 63));
    }

    #[test]
    fn strbuf_cuts_whole_characters() {
        let mut s = StrBuf::<5>::new();
        write!(s, "a↓b").unwrap();
        assert_eq!(s.as_str(), "a↓b");
        s.push('↘');
        assert_eq!(s.as_str(), "a↓b");
    }
}
