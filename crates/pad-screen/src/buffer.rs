//! A 1 KB frame buffer in the SSD1306 page layout, and a short string
//! buffer for the text lines.

use core::convert::Infallible;
use core::fmt;

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use crate::{HEIGHT, WIDTH};

const W: usize = WIDTH as usize;
const PAGES: usize = HEIGHT as usize / 8;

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

    fn fill_solid(&mut self, area: &Rectangle, color: BinaryColor) -> Result<(), Infallible> {
        let area = area.intersection(&self.bounding_box());
        if let Some(bottom_right) = area.bottom_right() {
            for y in area.top_left.y..=bottom_right.y {
                for x in area.top_left.x..=bottom_right.x {
                    self.set(x, y, color.is_on());
                }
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
        let mut tmp = [0u8; 4];
        let s = c.encode_utf8(&mut tmp);
        if self.len + s.len() <= N {
            self.buf[self.len..self.len + s.len()].copy_from_slice(s.as_bytes());
            self.len += s.len();
        }
    }

    pub fn push_str(&mut self, s: &str) {
        s.chars().for_each(|c| self.push(c));
    }
}

impl<const N: usize> fmt::Write for StrBuf<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.push_str(s);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::fmt::Write;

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
