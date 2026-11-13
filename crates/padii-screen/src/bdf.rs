//! A small BDF reader (host only: the `bdf` feature, and the tests).
//!
//! It turns a BDF file into the packed [`Font`] form: for the font
//! generator (`tools/screen-fonts`), for the preview's preview-only
//! themes, and for the tests that check the generated tables against
//! their BDF.

use std::collections::BTreeMap;
use std::format;
use std::string::{String, ToString};
use std::vec::Vec;

use crate::font::{ARROWS, ASCII, FIRST, Font, Glyph, g as glyph};

/// One glyph as read: rows of bits, the most significant of `width` bits
/// on the left, the box trimmed to the ink.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BdfGlyph {
    pub advance: i32,
    pub width: u32,
    pub height: u32,
    pub x_off: i32,
    pub y_off: i32,
    pub rows: Vec<u32>,
}

impl BdfGlyph {
    pub fn pixel(&self, x: u32, y: u32) -> bool {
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
            *self = BdfGlyph { advance: self.advance, width: 0, height: 0, x_off: 0, y_off: 0, rows: Vec::new() };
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
    pub glyphs: BTreeMap<char, BdfGlyph>,
}

/// The packed form of a font: what the generator writes and [`BdfFont::leak`] keeps.
#[derive(Clone, Debug)]
pub struct Packed {
    pub ascent: i8,
    pub descent: i8,
    pub glyphs: Vec<Glyph>,
    pub bitmap: Vec<u8>,
    /// Printable ASCII characters the BDF lacks; they are stored as `?`.
    pub missing: Vec<char>,
}

impl BdfFont {
    pub fn parse(name: &str, text: &str) -> Result<Self, String> {
        let mut font = BdfFont { ascent: 0, descent: 0, glyphs: BTreeMap::new() };
        let mut bbox = None;
        let mut cur: Option<(Option<char>, BdfGlyph)> = None;
        let mut in_bitmap = false;
        for (n, line) in text.lines().enumerate() {
            let err = |what: &str| format!("{name}: line {}: {what}", n + 1);
            let mut w = line.split_whitespace();
            let Some(key) = w.next() else { continue };
            let nums: Vec<i64> = w.filter_map(|s| s.parse().ok()).collect();
            let num = |i: usize| nums.get(i).copied().ok_or_else(|| err("missing number"));
            if in_bitmap && key != "ENDCHAR" {
                let (_, g) = cur.as_mut().ok_or_else(|| err("bitmap outside a glyph"))?;
                let raw = u64::from_str_radix(key, 16).map_err(|_| err("bad bitmap row"))?;
                let bits = (key.len() * 4) as u32;
                if g.width > 32 || g.width > bits {
                    return Err(err("glyph too wide"));
                }
                g.rows.push((raw >> (bits - g.width)) as u32);
                continue;
            }
            match key {
                "FONT_ASCENT" => font.ascent = num(0)? as i32,
                "FONT_DESCENT" => font.descent = num(0)? as i32,
                "FONTBOUNDINGBOX" => bbox = Some((num(1)? as i32, num(3)? as i32)),
                "ENCODING" => {
                    let ch = u32::try_from(num(0)?).ok().and_then(char::from_u32);
                    let g = BdfGlyph { advance: 0, width: 0, height: 0, x_off: 0, y_off: 0, rows: Vec::new() };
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
                "ENDCHAR" => {
                    in_bitmap = false;
                    if let Some((ch, mut g)) = cur.take() {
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
                _ => {}
            }
        }
        if font.ascent == 0
            && let Some((h, yoff)) = bbox
        {
            font.ascent = h + yoff;
            font.descent = -yoff;
        }
        if font.glyphs.is_empty() {
            return Err(format!("{name}: no glyphs"));
        }
        Ok(font)
    }

    /// Whether the font has all eight history arrows.
    pub fn has_arrows(&self) -> bool {
        ARROWS.iter().all(|c| self.glyphs.contains_key(c))
    }

    /// The characters of the packed form, in table order: printable
    /// ASCII, then the arrows if `arrows`.
    pub fn table_chars(arrows: bool) -> Vec<char> {
        let mut chars: Vec<char> =
            (0..ASCII as u32).map(|i| char::from_u32(FIRST as u32 + i).expect("printable ASCII is a char")).collect();
        if arrows {
            chars.extend(ARROWS);
        }
        chars
    }

    /// The packed form. With `arrows`, the font's own arrows are kept
    /// when it has all eight; otherwise the built-in ones are drawn.
    pub fn pack(&self) -> Result<Packed, String> {
        self.pack_with(true)
    }

    pub fn pack_with(&self, arrows: bool) -> Result<Packed, String> {
        self.pack_sharing(arrows, false)
    }

    /// As [`BdfFont::pack_with`]; with `share`, a glyph drawn exactly like
    /// an earlier one shares its bits (the PICO-8 fonts draw both cases
    /// with the same capitals).
    pub fn pack_sharing(&self, arrows: bool, share: bool) -> Result<Packed, String> {
        let arrows = arrows && self.has_arrows();
        if !self.glyphs.contains_key(&'?') {
            return Err("the font has no '?'".into());
        }
        let mut p = Packed {
            ascent: i8::try_from(self.ascent).map_err(|e| e.to_string())?,
            descent: i8::try_from(self.descent).map_err(|e| e.to_string())?,
            glyphs: Vec::new(),
            bitmap: Vec::new(),
            missing: Vec::new(),
        };
        let mut bit = 0usize;
        let mut question_at = None;
        // The glyphs already in the bitmap: width, height, rows, first bit.
        let mut drawn: Vec<(u32, u32, &[u32], usize)> = Vec::new();
        for c in Self::table_chars(arrows) {
            let Some(g) = self.glyphs.get(&c) else {
                // Filled in below: the '?' glyph, sharing its bits.
                p.missing.push(c);
                p.glyphs.push(glyph(0, 0, 0, 0, 0, 0));
                continue;
            };
            if c == '?' {
                question_at = Some(p.glyphs.len());
            }
            let small = |v: i32, what: &str| i8::try_from(v).map_err(|_| format!("{c:?}: {what} {v} out of range"));
            let byte = |v: u32, what: &str| u8::try_from(v).map_err(|_| format!("{c:?}: {what} {v} out of range"));
            if g.width > 15 || g.height > 15 {
                return Err(format!("{c:?}: glyph box {}x{} over 15 pixels", g.width, g.height));
            }
            let shared = drawn
                .iter()
                .find(|&&(w, h, rows, _)| share && g.height > 0 && (w, h, rows) == (g.width, g.height, &g.rows[..]))
                .map(|&(.., at)| at);
            let start = shared.unwrap_or(bit);
            p.glyphs.push(glyph(
                byte(g.advance as u32, "advance")?,
                g.width as u8,
                g.height as u8,
                small(g.x_off, "x offset")?,
                small(g.y_off, "y offset")?,
                u16::try_from(start).map_err(|_| "bitmap over 64 Kbit".to_string())?,
            ));
            if shared.is_some() {
                continue;
            }
            drawn.push((g.width, g.height, &g.rows, start));
            for y in 0..g.height {
                for x in 0..g.width {
                    if bit / 8 == p.bitmap.len() {
                        p.bitmap.push(0);
                    }
                    if g.pixel(x, y) {
                        p.bitmap[bit / 8] |= 0x80 >> (bit % 8);
                    }
                    bit += 1;
                }
            }
        }
        let question = p.glyphs[question_at.expect("checked above")];
        let table = Self::table_chars(arrows);
        for (g, c) in p.glyphs.iter_mut().zip(table) {
            if p.missing.contains(&c) {
                *g = question;
            }
        }
        Ok(p)
    }

    /// The packed font, leaked: for host tools that load fonts at run time.
    pub fn leak(&self, name: &str, arrows: bool) -> Result<&'static Font, String> {
        let p = self.pack_with(arrows)?;
        Ok(std::boxed::Box::leak(std::boxed::Box::new(Font {
            name: std::boxed::Box::leak(name.to_string().into_boxed_str()),
            ascent: p.ascent,
            descent: p.descent,
            glyphs: p.glyphs.leak(),
            bitmap: p.bitmap.leak(),
            licence: "",
            credit: "",
            source: "",
            licence_file: "",
        })))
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
CHARS 2
STARTCHAR A
ENCODING 65
DWIDTH 4 0
BBX 3 4 0 -1
BITMAP
40
A0
E0
00
ENDCHAR
STARTCHAR question
ENCODING 63
DWIDTH 4 0
BBX 3 1 0 0
BITMAP
E0
ENDCHAR
ENDFONT
";

    #[test]
    fn parses_trims_and_packs() {
        let f = BdfFont::parse("tiny", TINY).unwrap();
        let a = &f.glyphs[&'A'];
        assert_eq!((a.advance, a.width, a.height, a.y_off), (4, 3, 3, 0));
        assert_eq!(a.rows, [0b010, 0b101, 0b111]);
        let p = f.pack().unwrap();
        assert_eq!(p.glyphs.len(), ASCII);
        assert_eq!(p.missing.len(), ASCII - 2);
        let font = f.leak("tiny", true).unwrap();
        let g = font.glyph('A');
        assert!(g.pixel(1, 0) && !g.pixel(0, 0) && g.pixel(0, 2));
        // A missing glyph is the '?'.
        assert_eq!(font.glyph('B').glyph.width(), 3);
        assert_eq!(font.glyph('B').glyph.height(), 1);
    }

    #[test]
    fn shares_the_bits_of_equal_glyphs() {
        // 'a' drawn as 'A', as in the PICO-8 fonts.
        let text = TINY.replace("CHARS 2", "CHARS 3").replace(
            "STARTCHAR question",
            "STARTCHAR a\nENCODING 97\nDWIDTH 4 0\nBBX 3 3 0 0\nBITMAP\n40\nA0\nE0\nENDCHAR\nSTARTCHAR question",
        );
        let f = BdfFont::parse("tiny", &text).unwrap();
        let (plain, shared) = (f.pack_with(false).unwrap(), f.pack_sharing(false, true).unwrap());
        let at = |p: &Packed, c: char| p.glyphs[c as usize - FIRST as usize];
        assert_ne!(at(&plain, 'a').bits, at(&plain, 'A').bits);
        assert_eq!(at(&shared, 'a'), at(&shared, 'A'));
        assert_eq!((plain.bitmap.len(), shared.bitmap.len()), (3, 2));
    }
}
