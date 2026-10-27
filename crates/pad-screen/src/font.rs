//! Packed 1-bpp bitmap fonts and the text drawing.
//!
//! A font holds the printable ASCII glyphs (`' '` to `'~'`, 95), and
//! optionally the eight history arrows after them. A font without its
//! own arrows draws them from the built-in 5×5 bitmaps here, so one
//! history line never mixes two arrow styles. Any other character draws
//! as `'?'`.
//!
//! The tables in `fonts/` are made by `tools/screen-fonts` from BDF
//! files; nothing in them is written by hand.

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;

/// The first and last character of the ASCII range every font has.
pub const FIRST: char = ' ';
pub const LAST: char = '~';
/// The number of ASCII glyphs in a font.
pub const ASCII: usize = LAST as usize - FIRST as usize + 1;

/// The eight arrows the history line uses, in table order.
pub const ARROWS: [char; 8] = ['←', '↑', '→', '↓', '↖', '↗', '↘', '↙'];

/// One glyph: its metrics and where its bits start in the font's bitmap.
///
/// The bitmap box is trimmed to the ink. Its bits are row by row, the
/// most significant bit of a byte first, with no padding between rows
/// or glyphs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyph {
    /// Pen advance in pixels.
    pub advance: u8,
    /// Width in the high nibble, height in the low one (each at most 15).
    pub size: u8,
    /// The box's left edge from the pen position.
    pub x_off: i8,
    /// The box's bottom edge above the baseline (BDF style, y up).
    pub y_off: i8,
    /// Bit offset of the first row in the font's bitmap.
    pub bits: u16,
}

/// A short constructor for the generated tables.
pub const fn g(advance: u8, width: u8, height: u8, x_off: i8, y_off: i8, bits: u16) -> Glyph {
    assert!(width < 16 && height < 16, "glyph box over 15 pixels");
    Glyph { advance, size: width << 4 | height, x_off, y_off, bits }
}

impl Glyph {
    pub const fn width(&self) -> u8 {
        self.size >> 4
    }

    pub const fn height(&self) -> u8 {
        self.size & 0x0F
    }
}

/// A bitmap font.
#[derive(Debug)]
pub struct Font {
    pub name: &'static str,
    /// The font's line metrics (its `FONT_ASCENT` and `FONT_DESCENT`).
    pub ascent: i8,
    pub descent: i8,
    /// [`ASCII`] glyphs, then the eight [`ARROWS`] if the font has its own.
    pub glyphs: &'static [Glyph],
    pub bitmap: &'static [u8],
}

/// A glyph ready to draw: its metrics and the bitmap it points into.
#[derive(Clone, Copy, Debug)]
pub struct GlyphRef {
    pub glyph: Glyph,
    pub bitmap: &'static [u8],
}

impl GlyphRef {
    /// Whether the pixel at (x, y) of the box is lit; (0, 0) is top left.
    pub fn pixel(&self, x: u32, y: u32) -> bool {
        let i = self.glyph.bits as u32 + y * self.glyph.width() as u32 + x;
        self.bitmap[(i / 8) as usize] >> (7 - i % 8) & 1 == 1
    }
}

impl Font {
    /// Whether the font draws its own arrows (else the built-in ones).
    pub fn has_arrows(&self) -> bool {
        self.glyphs.len() >= ASCII + ARROWS.len()
    }

    fn ascii(&self, c: char) -> GlyphRef {
        let i = c as usize - FIRST as usize;
        GlyphRef { glyph: self.glyphs[i], bitmap: self.bitmap }
    }

    /// The glyph for `c`: an ASCII glyph, an arrow (the font's or the
    /// built-in one), or `'?'`.
    pub fn glyph(&self, c: char) -> GlyphRef {
        if (FIRST..=LAST).contains(&c) {
            return self.ascii(c);
        }
        match ARROWS.iter().position(|&a| a == c) {
            Some(i) if self.has_arrows() => GlyphRef { glyph: self.glyphs[ASCII + i], bitmap: self.bitmap },
            Some(i) => self.builtin_arrow(i),
            None => self.ascii('?'),
        }
    }

    /// Built-in arrow `i`, centred in a cell as wide as `A` (at least 6),
    /// halfway up the capitals.
    fn builtin_arrow(&self, i: usize) -> GlyphRef {
        let a = self.ascii('A').glyph;
        let cap = a.y_off as i32 + a.height() as i32;
        let advance = a.advance.max(6);
        let glyph = g(advance, 5, 5, ((advance - 6) / 2) as i8, ((cap - 5) / 2).max(0) as i8, (i * 25) as u16);
        GlyphRef { glyph, bitmap: &BUILTIN_ARROWS }
    }

    /// The pen advance of `text`.
    pub fn width(&self, text: &str) -> i32 {
        text.chars().map(|c| self.glyph(c).glyph.advance as i32).sum()
    }

    /// The ink extent of `text`: (pixels above the baseline, pixels below).
    pub fn ink(&self, text: &str) -> (i32, i32) {
        let (mut up, mut down) = (0, 0);
        for c in text.chars() {
            let g = self.glyph(c).glyph;
            if g.height() > 0 {
                up = up.max(g.y_off as i32 + g.height() as i32);
                down = down.max(-(g.y_off as i32));
            }
        }
        (up, down)
    }

    /// The capitals' height: the rows of `H` above the baseline (a flat
    /// capital: no overshoot, no descender).
    pub fn cap_height(&self) -> i32 {
        self.ink("H").0
    }

    /// The horizontal ink extent of `text` from the pen start: the first
    /// lit column and one past the last. `None` for blank text.
    pub fn ink_x(&self, text: &str) -> Option<(i32, i32)> {
        let mut x = 0;
        let mut span: Option<(i32, i32)> = None;
        for c in text.chars() {
            let g = self.glyph(c).glyph;
            if g.width() > 0 {
                let (a, b) = (x + g.x_off as i32, x + g.x_off as i32 + g.width() as i32);
                span = Some(span.map_or((a, b), |(l, r)| (l.min(a), r.max(b))));
            }
            x += g.advance as i32;
        }
        span
    }

    /// Draws `text` with the pen starting at `pen` (x, baseline y).
    /// Returns the pen x after the text.
    pub fn draw<D: DrawTarget<Color = BinaryColor>>(
        &self,
        target: &mut D,
        text: &str,
        pen: Point,
        color: BinaryColor,
    ) -> Result<i32, D::Error> {
        let mut x = pen.x;
        for c in text.chars() {
            let r = self.glyph(c);
            let g = r.glyph;
            let top = pen.y - g.y_off as i32 - g.height() as i32;
            let left = x + g.x_off as i32;
            let pixels = (0..g.height() as u32).flat_map(move |gy| {
                (0..g.width() as u32)
                    .filter(move |&gx| r.pixel(gx, gy))
                    .map(move |gx| Pixel(Point::new(left + gx as i32, top + gy as i32), color))
            });
            target.draw_iter(pixels)?;
            x += g.advance as i32;
        }
        Ok(x)
    }
}

/// The two drawings the eight built-in arrows are turned from, so the
/// eight match.
const DOWN: [&str; 5] = ["..#..", "..#..", "#.#.#", ".###.", "..#.."];
const DOWN_RIGHT: [&str; 5] = ["#....", ".#...", "..#.#", "...##", "..###"];

type Grid = [[bool; 5]; 5];

const fn parse(d: [&str; 5]) -> Grid {
    let mut m = [[false; 5]; 5];
    let mut y = 0;
    while y < 5 {
        let row = d[y].as_bytes();
        let mut x = 0;
        while x < 5 {
            m[y][x] = row[x] == b'#';
            x += 1;
        }
        y += 1;
    }
    m
}

/// A clockwise quarter turn: new[y][x] = old[4 - x][y].
const fn rot(m: Grid) -> Grid {
    let mut r = [[false; 5]; 5];
    let mut y = 0;
    while y < 5 {
        let mut x = 0;
        while x < 5 {
            r[y][x] = m[4 - x][y];
            x += 1;
        }
        y += 1;
    }
    r
}

/// The eight built-in arrows in [`ARROWS`] order, 25 bits each.
const BUILTIN_ARROWS: [u8; 25] = {
    let down = parse(DOWN);
    let left = rot(down);
    let up = rot(left);
    let right = rot(up);
    let dr = parse(DOWN_RIGHT);
    let dl = rot(dr);
    let ul = rot(dl);
    let ur = rot(ul);
    let all = [left, up, right, down, ul, ur, dr, dl];
    let mut out = [0u8; 25];
    let mut i = 0;
    let mut a = 0;
    while a < 8 {
        let mut y = 0;
        while y < 5 {
            let mut x = 0;
            while x < 5 {
                if all[a][y][x] {
                    out[i / 8] |= 0x80 >> (i % 8);
                }
                i += 1;
                x += 1;
            }
            y += 1;
        }
        a += 1;
    }
    out
};

#[cfg(test)]
mod tests {
    use super::*;

    /// A font with only blank ASCII glyphs except `A` (3×3, cap 3).
    fn tiny() -> Font {
        static BITMAP: [u8; 2] = [0b0101_0111, 0b1000_0000];
        static GLYPHS: [Glyph; ASCII] = {
            let mut t = [g(4, 0, 0, 0, 0, 0); ASCII];
            t['A' as usize - 32] = g(4, 3, 3, 0, 0, 0);
            t
        };
        Font { name: "tiny", ascent: 3, descent: 1, glyphs: &GLYPHS, bitmap: &BITMAP }
    }

    fn rows(r: GlyphRef) -> [u8; 5] {
        let mut out = [0u8; 5];
        for (y, row) in out.iter_mut().enumerate().take(r.glyph.height() as usize) {
            for x in 0..r.glyph.width() as u32 {
                *row = *row << 1 | r.pixel(x, y as u32) as u8;
            }
        }
        out
    }

    #[test]
    fn reads_a_glyph() {
        let f = tiny();
        let a = f.glyph('A');
        assert_eq!(rows(a)[..3], [0b010, 0b101, 0b111]);
        assert_eq!(f.ink("A"), (3, 0));
        assert_eq!(f.ink_x("AA"), Some((0, 7)));
        assert_eq!(f.ink_x(" "), None);
        assert_eq!(f.width("A A"), 12);
        // Unknown characters are '?' (blank here).
        assert_eq!(f.glyph('é').glyph, f.glyph('?').glyph);
    }

    #[test]
    fn builtin_arrows_are_turned_from_two_drawings() {
        let f = tiny();
        assert!(!f.has_arrows());
        assert_eq!(rows(f.glyph('↓')), [0b00100, 0b00100, 0b10101, 0b01110, 0b00100]);
        assert_eq!(rows(f.glyph('→')), [0b00100, 0b00010, 0b11111, 0b00010, 0b00100]);
        assert_eq!(rows(f.glyph('↘')), [0b10000, 0b01000, 0b00101, 0b00011, 0b00111]);
        assert_eq!(rows(f.glyph('↖')), [0b11100, 0b11000, 0b10100, 0b00010, 0b00001]);
        let g = f.glyph('↑').glyph;
        assert_eq!((g.advance, g.x_off, g.y_off), (6, 0, 0));
    }
}
