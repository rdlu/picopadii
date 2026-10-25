//! A small BDF reader and an embedded-graphics text renderer for it.
//!
//! The `eg-bdf` crate is not on crates.io, and its fonts are built in at
//! compile time; this preview loads the (gitignored) font files at run
//! time instead, so `cargo check` works without them. The renderer is a
//! plain [`TextRenderer`], so the drawing code that uses it is the same
//! as with any embedded-graphics font.

use std::collections::BTreeMap;

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;
use embedded_graphics::text::Baseline;
use embedded_graphics::text::renderer::{TextMetrics, TextRenderer};

/// One glyph: rows of bits, the most significant of `width` bits on the left.
#[derive(Clone, Debug)]
pub struct Glyph {
    pub advance: i32,
    pub width: u32,
    pub height: u32,
    /// Offset of the bitmap's left edge from the pen position.
    pub x_off: i32,
    /// Offset of the bitmap's bottom edge above the baseline (BDF style, y up).
    pub y_off: i32,
    pub rows: Vec<u32>,
}

impl Glyph {
    fn pixel(&self, x: u32, y: u32) -> bool {
        self.rows[y as usize] >> (self.width - 1 - x) & 1 == 1
    }

    /// Drop blank rows and columns, so the box is the ink (many BDF fonts
    /// give every glyph the full cell).
    fn trim(&mut self) {
        while self.rows.last() == Some(&0) {
            self.rows.pop();
            self.y_off += 1;
        }
        let top = self.rows.iter().take_while(|&&r| r == 0).count();
        self.rows.drain(..top);
        self.height = self.rows.len() as u32;
        let ink = self.rows.iter().fold(0, |a, &r| a | r);
        if ink == 0 {
            self.width = 0;
            self.height = 0;
            self.rows.clear();
            return;
        }
        let right = ink.trailing_zeros();
        let left = self.width - (32 - ink.leading_zeros());
        for r in &mut self.rows {
            *r >>= right;
        }
        self.x_off += left as i32;
        self.width -= left + right;
    }
}

#[derive(Clone, Debug)]
pub struct BdfFont {
    pub ascent: i32,
    pub descent: i32,
    pub glyphs: BTreeMap<char, Glyph>,
    /// True when the history arrows are drawn from the built-in 5×5
    /// bitmaps: the font lacks some, or the theme asks for them.
    pub fallback_arrows: bool,
}

/// The eight arrows the history line uses.
pub const ARROWS: [char; 8] = ['←', '↑', '→', '↓', '↖', '↗', '↘', '↙'];

impl BdfFont {
    pub fn parse(name: &str, text: &str) -> Result<Self, String> {
        let mut font = BdfFont { ascent: 0, descent: 0, glyphs: BTreeMap::new(), fallback_arrows: false };
        let mut bbox_h = None;
        let mut cur: Option<(Option<char>, Glyph)> = None;
        let mut in_bitmap = false;
        for (n, line) in text.lines().enumerate() {
            let err = |what: &str| format!("{name}: line {}: {what}", n + 1);
            let mut w = line.split_whitespace();
            let Some(key) = w.next() else { continue };
            let nums: Vec<i64> = w.filter_map(|s| s.parse().ok()).collect();
            let num = |i: usize| nums.get(i).copied().ok_or_else(|| err("missing number"));
            if in_bitmap {
                let (_, g) = cur.as_mut().ok_or_else(|| err("bitmap outside a glyph"))?;
                if key == "ENDCHAR" {
                    in_bitmap = false;
                } else {
                    let raw = u64::from_str_radix(key, 16).map_err(|_| err("bad bitmap row"))?;
                    let bits = (key.len() * 4) as u32;
                    if g.width > 32 || g.width > bits {
                        return Err(err("glyph too wide"));
                    }
                    g.rows.push((raw >> (bits - g.width)) as u32);
                    continue;
                }
            }
            match key {
                "FONT_ASCENT" => font.ascent = num(0)? as i32,
                "FONT_DESCENT" => font.descent = num(0)? as i32,
                "FONTBOUNDINGBOX" => bbox_h = Some((num(1)? as i32, num(3)? as i32)),
                "ENCODING" => {
                    let ch = u32::try_from(num(0)?).ok().and_then(char::from_u32);
                    let g = Glyph { advance: 0, width: 0, height: 0, x_off: 0, y_off: 0, rows: Vec::new() };
                    cur = Some((ch, g));
                }
                "DWIDTH" => cur.as_mut().ok_or_else(|| err("DWIDTH outside a glyph"))?.1.advance = num(0)? as i32,
                "BBX" => {
                    let g = &mut cur.as_mut().ok_or_else(|| err("BBX outside a glyph"))?.1;
                    g.width = num(0)? as u32;
                    g.height = num(1)? as u32;
                    g.x_off = num(2)? as i32;
                    g.y_off = num(3)? as i32;
                }
                "BITMAP" => in_bitmap = true,
                "ENDCHAR" => {}
                _ => {}
            }
            if key == "ENDCHAR"
                && let Some((ch, mut g)) = cur.take()
            {
                if g.width == 0 {
                    g.height = 0;
                    g.rows.clear();
                }
                if g.rows.len() != g.height as usize {
                    return Err(err("row count differs from BBX"));
                }
                g.trim();
                if let Some(ch) = ch {
                    font.glyphs.insert(ch, g);
                }
            }
        }
        if font.ascent == 0
            && let Some((h, yoff)) = bbox_h
        {
            font.ascent = h + yoff;
            font.descent = -yoff;
        }
        if font.glyphs.is_empty() {
            return Err(format!("{name}: no glyphs"));
        }
        font.add_fallback_arrows();
        Ok(font)
    }

    /// If any of the eight arrows is missing, use the built-in bitmaps for
    /// all eight, so the history line does not mix two arrow styles.
    fn add_fallback_arrows(&mut self) {
        if !ARROWS.iter().all(|c| self.glyphs.contains_key(c)) {
            self.use_builtin_arrows();
        }
    }

    /// Replaces the font's eight arrows with the built-in bitmaps.
    pub fn use_builtin_arrows(&mut self) {
        self.fallback_arrows = true;
        let cap = self.glyphs.get(&'A').map_or(self.ascent, |g| g.y_off + g.height as i32);
        let adv = self.glyphs.get(&'A').map_or(6, |g| g.advance).max(6);
        for (ch, rows) in ARROWS.iter().zip(arrow_bitmaps()) {
            let g = Glyph {
                advance: adv,
                width: 5,
                height: 5,
                x_off: (adv - 6) / 2,
                y_off: ((cap - 5) / 2).max(0),
                rows: rows.to_vec(),
            };
            self.glyphs.insert(*ch, g);
        }
    }

    pub fn glyph(&self, c: char) -> Option<&Glyph> {
        self.glyphs.get(&c).or_else(|| self.glyphs.get(&'?'))
    }

    /// The ink extent of `text`: (pixels above the baseline, pixels below).
    pub fn ink(&self, text: &str) -> (i32, i32) {
        let mut up = 0;
        let mut down = 0;
        for g in text.chars().filter_map(|c| self.glyph(c)).filter(|g| g.height > 0) {
            up = up.max(g.y_off + g.height as i32);
            down = down.max(-g.y_off);
        }
        (up, down)
    }

    /// The horizontal ink extent of `text` from the pen start: the first
    /// lit column and one past the last. `None` for blank text.
    pub fn ink_x(&self, text: &str) -> Option<(i32, i32)> {
        let mut x = 0;
        let mut span: Option<(i32, i32)> = None;
        for g in text.chars().filter_map(|c| self.glyph(c)) {
            if g.width > 0 {
                let (a, b) = (x + g.x_off, x + g.x_off + g.width as i32);
                span = Some(span.map_or((a, b), |(l, r)| (l.min(a), r.max(b))));
            }
            x += g.advance;
        }
        span
    }

    pub fn width(&self, text: &str) -> i32 {
        text.chars().filter_map(|c| self.glyph(c)).map(|g| g.advance).sum()
    }

    pub fn style(&self, color: BinaryColor) -> BdfStyle<'_> {
        BdfStyle { font: self, color }
    }
}

/// The 5×5 arrows, in the order of [`ARROWS`]. Made from two drawings
/// (down and down-right) by rotation, so the eight match.
fn arrow_bitmaps() -> [[u32; 5]; 8] {
    const DOWN: [&str; 5] = ["..#..", "..#..", "#.#.#", ".###.", "..#.."];
    const DOWN_RIGHT: [&str; 5] = ["#....", ".#...", "..#.#", "...##", "..###"];
    let parse = |d: [&str; 5]| {
        let mut m = [[false; 5]; 5];
        for (y, row) in d.iter().enumerate() {
            for (x, c) in row.chars().enumerate() {
                m[y][x] = c == '#';
            }
        }
        m
    };
    // Clockwise quarter turn: new[y][x] = old[4 - x][y].
    let rot = |m: [[bool; 5]; 5]| {
        let mut r = [[false; 5]; 5];
        for (y, row) in r.iter_mut().enumerate() {
            for (x, px) in row.iter_mut().enumerate() {
                *px = m[4 - x][y];
            }
        }
        r
    };
    let pack = |m: [[bool; 5]; 5]| m.map(|row| row.iter().fold(0u32, |acc, &b| acc << 1 | b as u32));
    let down = parse(DOWN);
    let left = rot(down);
    let up = rot(left);
    let right = rot(up);
    let dr = parse(DOWN_RIGHT);
    let dl = rot(dr);
    let ul = rot(dl);
    let ur = rot(ul);
    // ARROWS: ← ↑ → ↓ ↖ ↗ ↘ ↙
    [left, up, right, down, ul, ur, dr, dl].map(pack)
}

#[derive(Clone, Copy, Debug)]
pub struct BdfStyle<'a> {
    pub font: &'a BdfFont,
    pub color: BinaryColor,
}

impl BdfStyle<'_> {
    fn baseline_y(&self, position: Point, baseline: Baseline) -> i32 {
        let f = self.font;
        match baseline {
            Baseline::Top => position.y + f.ascent,
            Baseline::Bottom => position.y - f.descent,
            Baseline::Middle => position.y + f.ascent - (f.ascent + f.descent) / 2,
            Baseline::Alphabetic => position.y,
        }
    }
}

impl TextRenderer for BdfStyle<'_> {
    type Color = BinaryColor;

    fn draw_string<D>(&self, text: &str, position: Point, baseline: Baseline, target: &mut D) -> Result<Point, D::Error>
    where
        D: DrawTarget<Color = Self::Color>,
    {
        let by = self.baseline_y(position, baseline);
        let mut x = position.x;
        for g in text.chars().filter_map(|c| self.font.glyph(c)) {
            let top = by - g.y_off - g.height as i32;
            let left = x + g.x_off;
            let pixels = (0..g.height).flat_map(move |gy| {
                (0..g.width)
                    .filter(move |&gx| g.pixel(gx, gy))
                    .map(move |gx| Pixel(Point::new(left + gx as i32, top + gy as i32), self.color))
            });
            target.draw_iter(pixels)?;
            x += g.advance;
        }
        Ok(Point::new(x, position.y))
    }

    fn draw_whitespace<D>(&self, width: u32, position: Point, _: Baseline, _: &mut D) -> Result<Point, D::Error>
    where
        D: DrawTarget<Color = Self::Color>,
    {
        Ok(position + Point::new(width as i32, 0))
    }

    fn measure_string(&self, text: &str, position: Point, baseline: Baseline) -> TextMetrics {
        let w = self.font.width(text);
        let top = self.baseline_y(position, baseline) - self.font.ascent;
        let bounding_box = Rectangle::new(Point::new(position.x, top), Size::new(w as u32, self.line_height()));
        TextMetrics { bounding_box, next_position: position + Point::new(w, 0) }
    }

    fn line_height(&self) -> u32 {
        (self.font.ascent + self.font.descent) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TINY: &str = "STARTFONT 2.1
FONT tiny
FONTBOUNDINGBOX 3 4 0 -1
STARTPROPERTIES 2
FONT_ASCENT 3
FONT_DESCENT 1
ENDPROPERTIES
CHARS 1
STARTCHAR A
ENCODING 65
DWIDTH 4 0
BBX 3 3 0 0
BITMAP
40
A0
E0
ENDCHAR
ENDFONT
";

    #[test]
    fn parses_a_glyph() {
        let f = BdfFont::parse("tiny", TINY).unwrap();
        let g = &f.glyphs[&'A'];
        assert_eq!((g.advance, g.width, g.height), (4, 3, 3));
        assert_eq!(g.rows, vec![0b010, 0b101, 0b111]);
        assert_eq!((f.ascent, f.descent), (3, 1));
        assert_eq!(f.ink("A"), (3, 0));
        assert_eq!(f.ink_x("AA"), Some((0, 7)));
        assert_eq!(f.ink_x(""), None);
    }

    #[test]
    fn missing_arrows_fall_back_to_all_eight() {
        let f = BdfFont::parse("tiny", TINY).unwrap();
        assert!(f.fallback_arrows);
        for c in ARROWS {
            assert_eq!(f.glyphs[&c].width, 5);
        }
        // The down arrow is the right arrow turned.
        assert_eq!(f.glyphs[&'↓'].rows, vec![0b00100, 0b00100, 0b10101, 0b01110, 0b00100]);
        assert_eq!(f.glyphs[&'→'].rows, vec![0b00100, 0b00010, 0b11111, 0b00010, 0b00100]);
        assert_eq!(f.glyphs[&'↘'].rows, vec![0b10000, 0b01000, 0b00101, 0b00011, 0b00111]);
    }
}
