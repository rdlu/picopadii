//! The Variant page and the variant layer's labels (configuration
//! §7.1.2, 2026-11-11): a profile's variants are its characters; the
//! player picks one from a list that can hold a full cast.
//!
//! - **The page** ([`draw_variant_page`]): the variants by name, five
//!   lines from the window's first one, the cursor framed, the active
//!   one checked, a favourite starred at the right. The caller gives
//!   only the lines that show and the list's length, so a list of 128
//!   names needs no more memory than five. The font comes from the
//!   theme and a fixed probe ([`PROBE`]), never from the names: it does
//!   not change while the list scrolls. A name that is too long is cut
//!   on a character's boundary.
//! - **The layer's labels** ([`variant_layer`]): the which-key layout
//!   with every variant key holding a probe of the short name's size, so
//!   the boxes and the font do not change with the names.

use super::{
    CHECK, ICON_X, Part, ROW_TEXT_X, Row, VALUE_GAP, draw_footer, draw_frame, draw_on_caps, draw_scroll, right_edge,
    rows_layout, window,
};
use crate::buffer::Canvas;
use crate::host::cut_to;
use crate::icons::{BarIcon, Mark, mark};
use crate::screen::{MAX_KEYS, Title, draw_title_bar};
use crate::system::{LABEL_INK, WhichKey};
use crate::themes::Theme;
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use padii_boards::Model;

/// A star, 5 × 5: a favourite on the Variant page.
pub const STAR: Mark = mark(5, &["..#..", "#####", ".###.", ".#.#.", "#...#"]);

/// The text the page's font must fit: ten wide letters. A longer name is
/// cut.
pub const PROBE: &str = "MMMMMMMMMM";

/// One line of the Variant page.
#[derive(Clone, Copy, Debug)]
pub struct VariantRow<'a> {
    pub name: &'a str,
    pub favourite: bool,
    /// The active variant: checked.
    pub active: bool,
}

/// The Variant page's hint line.
pub const VARIANT_HINT: [Part<'static>; 3] = [Part::Text("Start pick "), Part::Dot, Part::Text(" Y fav")];

/// The text of a page with no variants.
pub const NO_VARIANTS: &str = "No variants";

/// The Variant page: `title` in the bar, `shown` the lines from `top`
/// (at most five), `total` the list's length, the line at `cursor`
/// framed. Returns false if a part does not fit.
pub fn draw_variant_page<D: Canvas>(
    target: &mut D,
    theme: &Theme,
    title: Title,
    shown: &[VariantRow],
    total: usize,
    cursor: usize,
    top: usize,
) -> Result<bool, D::Error> {
    target.clear(BinaryColor::Off)?;
    draw_title_bar(target, theme, title)?;
    let probe = [Row { text: PROBE, font: None, tag: "", checked: true }; super::VISIBLE + 1];
    let l = rows_layout(theme, &probe[..total.clamp(1, probe.len())], &VARIANT_HINT);
    if total == 0 {
        let y = l.first + l.content;
        l.font.draw(target, NO_VARIANTS, Point::new(ROW_TEXT_X, y), BinaryColor::On)?;
        return Ok(l.fits);
    }
    let (top, in_window) = window(total, l.visible, cursor, top);
    let right = right_edge(total, l.visible);
    let (up, down) = l.font.ink(LABEL_INK);
    for (k, r) in shown.iter().take(l.visible.min(total - top)).enumerate() {
        let y = l.first + k as i32 * l.pitch;
        let baseline = y + (l.content - up - down) / 2 + up;
        if r.active {
            draw_on_caps(target, &CHECK, l.font, ICON_X, baseline)?;
        }
        let star = if r.favourite { STAR.w + VALUE_GAP } else { 0 };
        let name = cut_to(l.font, r.name, right - ROW_TEXT_X - star);
        l.font.draw(target, name, Point::new(ROW_TEXT_X, baseline), BinaryColor::On)?;
        if r.favourite {
            draw_on_caps(target, &STAR, l.font, right - STAR.w, baseline)?;
        }
        if top + k == cursor {
            draw_frame(target, y, l.content, right + ICON_X)?;
        }
    }
    if total > l.visible {
        let rows = super::Rows { first: l.first, pitch: l.pitch, fits: l.fits };
        draw_scroll(target, &rows, l.content, (total, l.visible), top)?;
    }
    let footer = draw_footer(target, l.footer, &VARIANT_HINT)?;
    Ok(l.fits && in_window && footer)
}

/// The short names' probes, widest first: the variant layer takes the
/// first one whose layout fits the theme.
pub const LABEL_PROBES: [&str; 4] = ["MMMMMM", "MMMMM", "MMMM", "MMM"];

/// The variant layer's which-key layout: `labels` with every key of
/// `probe_keys` (bit *i*: the model's key *i*) holding a probe of
/// [`LABEL_PROBES`], so the font and the boxes are the same for every
/// name. The caller draws the short names in the boxes (`WhichKey::draw`
/// cuts and centres each one).
pub fn variant_layer(
    model: &Model,
    theme: &Theme,
    labels: &[&str; MAX_KEYS],
    probe_keys: u32,
    lead: Option<&BarIcon>,
    title: &str,
) -> Option<WhichKey> {
    LABEL_PROBES.iter().find_map(|probe| {
        let mut l = *labels;
        for (i, t) in l.iter_mut().enumerate() {
            if probe_keys >> i & 1 == 1 {
                *t = probe;
            }
        }
        WhichKey::new(model, theme, &l, lead, title)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FrameBuffer;
    use crate::icons::USER_BAR;
    use crate::themes::THEMES;
    use padii_boards::haute42_cosmox::S16;

    /// Twenty characters, the longest name.
    const LONG: &str = "Ultimate Scorpion 12";

    fn rows(names: &[&'static str]) -> std::vec::Vec<VariantRow<'static>> {
        names.iter().enumerate().map(|(i, n)| VariantRow { name: n, favourite: i % 2 == 0, active: i == 1 }).collect()
    }

    /// Every theme: the page fits with names of 20 characters, five lines
    /// of a long list and of a short one, and the empty page.
    #[test]
    fn the_page_fits_every_theme() {
        let shown = rows(&[LONG, "Sub-Zero", "Kitana", "Liu Kang", "Jax"]);
        for t in THEMES {
            let theme = **t;
            let mut fb = FrameBuffer::new();
            let title = Title::new(Some(&USER_BAR), "Variants", true);
            for (total, cursor, top) in [(128, 127, 123), (128, 0, 0), (5, 2, 0), (3, 2, 0)] {
                let n = shown.len().min(total - top);
                assert!(
                    draw_variant_page(&mut fb, &theme, title, &shown[..n], total, cursor, top).unwrap(),
                    "{}",
                    t.id
                );
            }
            assert!(draw_variant_page(&mut fb, &theme, title, &[], 0, 0, 0).unwrap(), "{} empty", t.id);
        }
    }

    /// The page's font comes from the probe: other names, the same font.
    #[test]
    fn the_font_does_not_follow_the_names() {
        for t in THEMES {
            let theme = **t;
            let mut x = FrameBuffer::new();
            let mut y = FrameBuffer::new();
            let title = Title::new(None, "Variants", false);
            draw_variant_page(&mut x, &theme, title, &rows(&["Jax"]), 1, 0, 0).unwrap();
            draw_variant_page(&mut y, &theme, title, &rows(&[LONG]), 1, 0, 0).unwrap();
            // The frame (the first line's box) is in the same rows.
            assert_eq!(frame_rows(&x), frame_rows(&y), "{}", t.id);
        }
    }

    fn frame_rows(fb: &FrameBuffer) -> std::vec::Vec<i32> {
        (0..crate::HEIGHT).filter(|&y| fb.get(0, y)).collect()
    }

    /// The variant layer's labels fit every theme on the S16: the six
    /// favourites, the two recent ones, Up, and the fixed keys.
    #[test]
    fn the_layer_fits_every_theme() {
        let index = |name: &str| {
            let input = padii_boards::haute42_cosmox::BOARD.input_by_name(name).unwrap();
            S16.keys.iter().position(|k| k.id == input.id).unwrap()
        };
        let mut labels = [""; MAX_KEYS];
        let mut probe_keys = 0u32;
        for name in ["b1", "b2", "b3", "b4", "r1", "l1", "r2", "l2"] {
            probe_keys |= 1 << index(name);
        }
        for (name, text) in [("up", "List"), ("s2", "Menu"), ("a1", "Exit"), ("s1", "Back"), ("a2", "Save")] {
            labels[index(name)] = text;
        }
        for t in THEMES {
            let theme = **t;
            let wk = variant_layer(&S16, &theme, &labels, probe_keys, Some(&USER_BAR), "Variants");
            assert!(wk.is_some(), "{}", t.id);
        }
    }

    /// The banner of a pick: "Variant" and a name of 20 characters, cut
    /// where a theme has no room for it.
    #[test]
    fn the_pick_banner_fits_every_theme() {
        for t in THEMES {
            let mut fb = FrameBuffer::new();
            let name = crate::banner_cut(t, LONG);
            assert!(crate::draw_banner(&mut fb, t, "Variant", name).unwrap(), "{}", t.id);
        }
    }
}
