//! Frame buffers and PNG output.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use embedded_graphics::pixelcolor::{BinaryColor, Rgb888};
use embedded_graphics::prelude::*;

/// A monochrome frame, like the OLED's.
pub struct Mono {
    pub width: u32,
    pub height: u32,
    pub px: Vec<bool>,
}

impl Mono {
    pub fn new(width: u32, height: u32) -> Self {
        Mono { width, height, px: vec![false; (width * height) as usize] }
    }

    pub fn get(&self, x: u32, y: u32) -> bool {
        self.px[(y * self.width + x) as usize]
    }
}

impl OriginDimensions for Mono {
    fn size(&self) -> Size {
        Size::new(self.width, self.height)
    }
}

impl DrawTarget for Mono {
    type Color = BinaryColor;
    type Error = core::convert::Infallible;

    fn draw_iter<I: IntoIterator<Item = Pixel<BinaryColor>>>(&mut self, pixels: I) -> Result<(), Self::Error> {
        for Pixel(p, c) in pixels {
            if p.x >= 0 && p.y >= 0 && (p.x as u32) < self.width && (p.y as u32) < self.height {
                self.px[(p.y as u32 * self.width + p.x as u32) as usize] = c.is_on();
            }
        }
        Ok(())
    }
}

/// The per-pixel drawing of [`padii_screen::Canvas`]: the preview draws
/// the reference path, the pad its frame buffer's page bytes.
impl padii_screen::Canvas for Mono {}

/// An RGB canvas, for the scaled images and the overview.
pub struct Rgb {
    pub width: u32,
    pub height: u32,
    pub px: Vec<Rgb888>,
}

/// A lit OLED pixel: light blue-white.
pub const LIT: Rgb888 = Rgb888::new(0xCF, 0xE8, 0xFF);
/// An unlit OLED pixel: near black.
pub const DARK: Rgb888 = Rgb888::new(0x12, 0x15, 0x1A);
/// The gap between pixels at ×4.
pub const GRID: Rgb888 = Rgb888::new(0x05, 0x06, 0x08);
pub const PAGE: Rgb888 = Rgb888::new(0x26, 0x29, 0x2F);
pub const LABEL: Rgb888 = Rgb888::new(0xE6, 0xE6, 0xE6);

impl Rgb {
    pub fn new(width: u32, height: u32, fill: Rgb888) -> Self {
        Rgb { width, height, px: vec![fill; (width * height) as usize] }
    }

    /// The frame at 1:1, in OLED colours.
    pub fn from_mono(m: &Mono) -> Self {
        let mut r = Rgb::new(m.width, m.height, DARK);
        for (o, &i) in r.px.iter_mut().zip(&m.px) {
            *o = if i { LIT } else { DARK };
        }
        r
    }

    /// The frame at ×`k`: each pixel a (k−1)² dot with a one pixel grid.
    pub fn scaled(m: &Mono, k: u32) -> Self {
        let mut r = Rgb::new(m.width * k, m.height * k, GRID);
        for y in 0..m.height {
            for x in 0..m.width {
                let c = if m.get(x, y) { LIT } else { DARK };
                for dy in 0..k - 1 {
                    for dx in 0..k - 1 {
                        r.px[((y * k + dy) * r.width + x * k + dx) as usize] = c;
                    }
                }
            }
        }
        r
    }

    pub fn blit(&mut self, src: &Rgb, at: Point) {
        for y in 0..src.height {
            for x in 0..src.width {
                let (tx, ty) = (at.x + x as i32, at.y + y as i32);
                if tx >= 0 && ty >= 0 && (tx as u32) < self.width && (ty as u32) < self.height {
                    self.px[(ty as u32 * self.width + tx as u32) as usize] = src.px[(y * src.width + x) as usize];
                }
            }
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let file = File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut enc = png::Encoder::new(BufWriter::new(file), self.width, self.height);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().map_err(|e| e.to_string())?;
        let data: Vec<u8> = self.px.iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect();
        w.write_image_data(&data).map_err(|e| e.to_string())
    }
}

impl OriginDimensions for Rgb {
    fn size(&self) -> Size {
        Size::new(self.width, self.height)
    }
}

impl DrawTarget for Rgb {
    type Color = Rgb888;
    type Error = core::convert::Infallible;

    fn draw_iter<I: IntoIterator<Item = Pixel<Rgb888>>>(&mut self, pixels: I) -> Result<(), Self::Error> {
        for Pixel(p, c) in pixels {
            if p.x >= 0 && p.y >= 0 && (p.x as u32) < self.width && (p.y as u32) < self.height {
                self.px[(p.y as u32 * self.width + p.x as u32) as usize] = c;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaled_keeps_a_grid() {
        let mut m = Mono::new(2, 1);
        m.px[0] = true;
        let r = Rgb::scaled(&m, 4);
        assert_eq!((r.width, r.height), (8, 4));
        assert_eq!(r.px[0], LIT);
        assert_eq!(r.px[3], GRID);
        assert_eq!(r.px[4], DARK);
        assert_eq!(r.px[3 * 8], GRID);
    }
}
