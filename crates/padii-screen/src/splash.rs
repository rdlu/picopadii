//! The boot splash (design §6.8.1): the pad's effective name, and a
//! line under it (the display found).
//!
//! **The name's font** comes from the longest name that the pad can
//! show (`longest`, in bytes), never from the name itself: the theme's
//! bar font, else its small font, else the narrow Tiny8 font, the first
//! in which half of `longest` characters of the font's widest glyph fit
//! the screen's width. So a rename never changes the font.
//!
//! **The lines.** A name that fits one line is one line. Else it breaks
//! in two: at the last space where both halves fit, else after the
//! longest start that fits. With the font chosen as above, both lines
//! always fit (each holds half of the longest name).

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;

use crate::WIDTH;
use crate::buffer::Canvas;
use crate::font::{FIRST, Font, LAST};
use crate::system::narrow_font;
use crate::themes::Theme;

/// The baseline of the name's last line.
const NAME_BASELINE: i32 = 26;
/// The baseline of the line under the name.
const DETAIL_BASELINE: i32 = 44;

/// The widest pen advance of the font's ASCII glyphs (any other
/// character draws as `?`).
fn widest(font: &Font) -> i32 {
    (FIRST..=LAST).map(|c| font.width(c.encode_utf8(&mut [0; 4]))).max().unwrap_or(0)
}

/// The font of the name, for names of at most `longest` bytes.
pub fn name_font(theme: &Theme, longest: usize) -> &'static Font {
    let half = i32::try_from(longest.div_ceil(2)).unwrap_or(i32::MAX);
    let mut last = theme.bar;
    for f in [theme.bar, theme.small].into_iter().chain(narrow_font()) {
        last = f;
        if widest(f).saturating_mul(half) <= WIDTH {
            return f;
        }
    }
    last
}

/// The name in one line, or in two.
pub fn name_lines<'a>(font: &Font, name: &'a str) -> (&'a str, Option<&'a str>) {
    let fits = |s: &str| font.width(s) <= WIDTH;
    if fits(name) {
        return (name, None);
    }
    let at_space = name.char_indices().rev().filter(|&(_, c)| c == ' ').find_map(|(i, _)| {
        let (a, b) = (&name[..i], &name[i + 1..]);
        (fits(a) && fits(b)).then_some((a, b))
    });
    if let Some((a, b)) = at_space {
        return (a, Some(b));
    }
    let mut end = 0;
    for (i, c) in name.char_indices() {
        if !fits(&name[..i + c.len_utf8()]) {
            break;
        }
        end = i + c.len_utf8();
    }
    (&name[..end], Some(&name[end..]))
}

/// Draws the splash: `name` (at most `longest` bytes) centred, `detail`
/// under it in the theme's small font.
pub fn draw_splash<D: Canvas>(
    target: &mut D,
    theme: &Theme,
    name: &str,
    longest: usize,
    detail: &str,
) -> Result<(), D::Error> {
    target.clear(BinaryColor::Off)?;
    let centred = |font: &Font, text: &str| Point::new((WIDTH - font.width(text)) / 2, 0);
    let font = name_font(theme, longest);
    let line_height = i32::from(font.ascent) + i32::from(font.descent);
    match name_lines(font, name) {
        (one, None) => {
            font.draw(target, one, centred(font, one) + Point::new(0, NAME_BASELINE), BinaryColor::On)?;
        }
        (first, Some(second)) => {
            let top = NAME_BASELINE - line_height;
            font.draw(target, first, centred(font, first) + Point::new(0, top), BinaryColor::On)?;
            font.draw(target, second, centred(font, second) + Point::new(0, NAME_BASELINE), BinaryColor::On)?;
        }
    }
    let small = theme.small;
    small.draw(target, detail, centred(small, detail) + Point::new(0, DETAIL_BASELINE), BinaryColor::On)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::FrameBuffer;
    use crate::themes::THEMES;
    use std::string::String;

    /// Names that are hard to break: the widest glyph only, a space
    /// near the start or the end, no space at all.
    fn hard_names(font: &Font, n: usize) -> std::vec::Vec<String> {
        let w = (FIRST..=LAST).max_by_key(|c| font.width(c.encode_utf8(&mut [0; 4]))).unwrap_or('W');
        let full: String = core::iter::repeat_n(w, n).collect();
        let mut space_early = full.clone();
        space_early.replace_range(1..2, " ");
        let mut space_late = full.clone();
        space_late.replace_range(n - 2..n - 1, " ");
        std::vec![full, space_early, space_late]
    }

    /// The OLED rule (CLAUDE.md): every name that a model can show fits
    /// in every theme, in one font per theme and longest name.
    #[test]
    fn every_name_fits_in_every_theme() {
        for theme in THEMES {
            // 24: the S16's longest (a set name); 35: the longest default
            // name (`Haute42 COSMOX X Series Analog 9AB9`); 40: the limit.
            for longest in [24, 35, 40] {
                let font = name_font(theme, longest);
                for name in hard_names(font, longest) {
                    let (a, b) = name_lines(font, &name);
                    let joined = match b {
                        Some(b) if name.as_bytes()[a.len()] == b' ' => std::format!("{a} {b}"),
                        Some(b) => std::format!("{a}{b}"),
                        None => a.into(),
                    };
                    assert_eq!(joined, name);
                    for line in [Some(a), b].into_iter().flatten() {
                        assert!(font.width(line) <= WIDTH, "{} {longest}: {line:?}", theme.id);
                    }
                }
            }
            // The S16's own names: its default and a set one.
            for name in ["Haute42 S16 9AB9", "Pad do Rodrigo", "Ação no S16 do Rodrigo"] {
                let mut fb = FrameBuffer::new();
                draw_splash(&mut fb, theme, name, 24, "SSD1306 0x3C").unwrap();
            }
        }
    }

    #[test]
    fn breaks_at_a_space() {
        let font = narrow_font().unwrap_or(THEMES[0].small);
        let name = "Haute42 COSMOX X Series Analog 9AB9";
        let (a, b) = name_lines(font, name);
        if let Some(b) = b {
            assert_eq!(std::format!("{a} {b}"), name);
        }
        assert_eq!(name_lines(font, "Short"), ("Short", None));
    }
}
