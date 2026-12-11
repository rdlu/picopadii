//! A 1 KB frame buffer in the SSD1306 page layout, the [`Canvas`] that
//! padii-screen draws on, and a short string buffer for the text lines.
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
/// The bytes of a raw screen image ([`FrameBuffer::from_raw`]).
pub const SPLASH_BYTES: usize = W * PAGES;

/// A target for padii-screen's drawing. The text, the key shapes and the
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

/// A target clipped to a rectangle (`DrawTargetExt::clipped`): the
/// default methods, pixel by pixel.
impl<T: Canvas> Canvas for embedded_graphics::draw_target::Clipped<'_, T> {}

/// A [`Canvas`] cut to a rectangle that keeps the target's fast blits:
/// the columns of [`Canvas::blit_columns`] outside it are left out, and
/// the bits above or below it masked. The game screen cuts its name with
/// it (`Clipped` draws pixel by pixel: about 7 µs on the host, 4 times
/// the main screen's whole draw).
pub struct Clip<'a, T> {
    target: &'a mut T,
    area: Rectangle,
}

impl<'a, T: Canvas> Clip<'a, T> {
    pub fn new(target: &'a mut T, area: Rectangle) -> Self {
        Self { target, area }
    }
}

impl<T: Canvas> Dimensions for Clip<'_, T> {
    fn bounding_box(&self) -> Rectangle {
        self.area
    }
}

impl<T: Canvas> DrawTarget for Clip<'_, T> {
    type Color = BinaryColor;
    type Error = T::Error;

    fn draw_iter<I: IntoIterator<Item = Pixel<BinaryColor>>>(&mut self, pixels: I) -> Result<(), Self::Error> {
        let area = self.area;
        self.target.draw_iter(pixels.into_iter().filter(|p| area.contains(p.0)))
    }

    fn fill_solid(&mut self, area: &Rectangle, color: BinaryColor) -> Result<(), Self::Error> {
        self.target.fill_solid(&area.intersection(&self.area), color)
    }
}

impl<T: Canvas> Canvas for Clip<'_, T> {
    fn blit_columns(
        &mut self,
        left: i32,
        top: i32,
        height: i32,
        cols: &[u16],
        color: BinaryColor,
    ) -> Result<(), Self::Error> {
        let Some(bottom_right) = self.area.bottom_right() else { return Ok(()) };
        let (x0, y0) = (self.area.top_left.x, self.area.top_left.y);
        // The columns inside the area.
        let skip = (x0 - left).max(0);
        let end = (bottom_right.x + 1 - left).min(cols.len() as i32);
        if skip >= end {
            return Ok(());
        }
        // The rows inside it: bit `y - top` for row `y`.
        let first = (y0 - top).clamp(0, 16);
        let last = (bottom_right.y + 1 - top).clamp(0, 16);
        if first >= last {
            return Ok(());
        }
        let mask = ((1u32 << last) - (1u32 << first)) as u16;
        let mut cut = [0u16; 16];
        let mut x = left + skip;
        // At most 16 columns a call: a glyph is narrower.
        for chunk in cols[skip as usize..end as usize].chunks(16) {
            for (c, &col) in cut.iter_mut().zip(chunk) {
                *c = col & mask;
            }
            self.target.blit_columns(x, top, height, &cut[..chunk.len()], color)?;
            x += chunk.len() as i32;
        }
        Ok(())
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

    /// A raw screen image (a profile's splash, design §6.8.8): 1024
    /// bytes in the page layout, page 0 first, a byte for each column
    /// (bit 0 on top). The frame is a copy of it.
    pub fn from_raw(raw: &[u8; SPLASH_BYTES]) -> Self {
        let mut fb = Self::new();
        let (pages, _) = raw.as_chunks::<W>();
        fb.0.copy_from_slice(pages);
        fb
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
        for (page, row) in self.0.iter_mut().enumerate().take(y1 / 8 + 1).skip(y0 / 8) {
            let first = y0.max(page * 8) - page * 8;
            let last = y1.min(page * 8 + 7) - page * 8;
            let mask = (0xFFu8 << first) & (0xFFu8 >> (7 - last));
            let bytes = &mut row[x0..=x1];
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
    /// Row by row: the row's bit in its page, then the byte of each set
    /// bit's column.
    fn blit(&mut self, left: i32, top: i32, rows: &[u16], color: BinaryColor) -> Result<(), Infallible> {
        let on = color.is_on();
        for (&row, y) in rows.iter().zip(top..) {
            if row == 0 || !(0..HEIGHT).contains(&y) {
                continue;
            }
            // `y` is on the screen: not negative.
            let page = &mut self.0[y as usize / 8];
            let bit = 1u8 << (y & 7);
            let mut bits = row;
            let mut x = left;
            while bits != 0 {
                // A negative `x` turns into a large index: dropped too.
                if bits & 0x8000 != 0
                    && let Some(b) = page.get_mut(x as usize)
                {
                    if on {
                        *b |= bit;
                    } else {
                        *b &= !bit;
                    }
                }
                bits <<= 1;
                x += 1;
            }
        }
        Ok(())
    }

    /// A page at a time: each column's bits shifted to the row in the
    /// page, one byte per column. A bitmap in one page or two (all text
    /// and keys up to 9 rows high) is one pass over its columns.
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
        } else {
            // Three pages, or some off the screen: one page at a time.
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
