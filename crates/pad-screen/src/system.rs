//! The system layer's screens (configuration §7.4, design §6.8.3): the
//! which-key view, the message banner and the text pages.
//!
//! **The which-key view.** The whole screen is the pad: each key that
//! does something in the layer shows its label (at most a few letters)
//! where the key is, scaled from the model's positions to 128 × 64. The
//! main screen's key circles are too small for text, and the keys are too
//! close for labels at their exact places (the S16's small keys are 21 mm
//! apart: 12 px), so the labels move apart where they would touch:
//!
//! 1. Each label's box (the text, 1 px around it, and a row for the
//!    mark's underline) is centred on its key.
//! 2. Boxes whose rows overlap form a band; in each band the boxes keep
//!    their left-to-right order and are pushed apart (1 px gap), first
//!    to the right from the left edge, then back from the right edge.
//! 3. If a band is wider than the screen, the layout does not fit.
//!
//! Boxes in different bands never share a row, and boxes in one band
//! never share a column: nothing overlaps. The theme's small font is
//! tried first, then the narrow Tiny8 font (3 × 5); the tests check that
//! every page fits on the S16 and the S13 in every shipping theme. A
//! marked key (the active profile's favourite, the running mode) is
//! underlined (inverted or framed labels did not read well, or did not
//! fit, in the 3 × 5 font).

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Line, PrimitiveStyle, Rectangle};
use pad_boards::{Face, Model};

use crate::font::Font;
use crate::screen::MAX_KEYS;
use crate::themes::Theme;
use crate::{HEIGHT, WIDTH};

/// The gap between two label boxes.
const GAP: i32 = 1;
/// The ink every label may have (capitals, digits, signs, descenders).
pub(crate) const LABEL_INK: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+-";

/// The narrow font of the fallback: Tiny8's 3 × 5 (the PICO-8 font).
pub fn narrow_font() -> Option<&'static Font> {
    #[cfg(feature = "tiny8")]
    return Some(&crate::fonts::tiny8::FONT);
    #[cfg(not(feature = "tiny8"))]
    None
}

/// The fonts to try, in order: the theme's small font, then the narrow
/// one.
pub(crate) fn fonts(theme: &Theme) -> impl Iterator<Item = &'static Font> {
    core::iter::once(theme.small).chain(narrow_font())
}

/// One label of the which-key view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    /// The box: the text, 1 px around it, and the underline row.
    pub rect: Rectangle,
    /// The pen of the text (x, baseline).
    pub pen: Point,
}

/// Where the labels go.
#[derive(Clone, Copy, Debug)]
pub struct WhichKey {
    pub font: &'static Font,
    /// By model key index; `None`: no label (or not on the top face).
    pub placed: [Option<Placed>; MAX_KEYS],
}

impl WhichKey {
    /// The layout of `labels` (by model key index; "" for none) on
    /// `model` in `theme`, with the first font that fits; `None` if none
    /// does.
    pub fn new(model: &Model, theme: &Theme, labels: &[&str; MAX_KEYS]) -> Option<Self> {
        fonts(theme).find_map(|font| place(model, font, labels).map(|placed| Self { font, placed }))
    }

    /// Clears the screen and draws the labels; the `marked` keys (a mask
    /// by model key index) underlined.
    pub fn draw<D: DrawTarget<Color = BinaryColor>>(
        &self,
        target: &mut D,
        labels: &[&str; MAX_KEYS],
        marked: u32,
    ) -> Result<(), D::Error> {
        target.clear(BinaryColor::Off)?;
        for (i, p) in self.placed.iter().enumerate() {
            let Some(p) = p else { continue };
            if marked >> i & 1 == 1 {
                let r = p.rect;
                let y = r.top_left.y + r.size.height as i32 - 1;
                let (l, rt) = (r.top_left.x + 1, r.top_left.x + r.size.width as i32 - 2);
                Line::new(Point::new(l, y), Point::new(rt, y))
                    .into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1))
                    .draw(target)?;
            }
            self.font.draw(target, labels[i], p.pen, BinaryColor::On)?;
        }
        Ok(())
    }
}

type Box4 = (usize, i32, i32, i32);

/// An insertion sort by `key`: at most [`MAX_KEYS`] boxes, and one
/// instance in the firmware (the slice sorts cost about 1.4 KB each).
fn sort_by(boxes: &mut [Box4], key: fn(&Box4) -> (i32, i32)) {
    for i in 1..boxes.len() {
        let mut j = i;
        while j > 0 && key(&boxes[j - 1]) > key(&boxes[j]) {
            boxes.swap(j - 1, j);
            j -= 1;
        }
    }
}

/// Places the labels with `font`; `None` if a band does not fit.
pub fn place(model: &Model, font: &Font, labels: &[&str; MAX_KEYS]) -> Option<[Option<Placed>; MAX_KEYS]> {
    let (up, down) = font.ink(LABEL_INK);
    let h = up + down + 3;
    let keys =
        || model.keys.iter().enumerate().take(MAX_KEYS).filter(|(i, k)| k.face == Face::Top && !labels[*i].is_empty());
    let mut placed = [None; MAX_KEYS];
    if keys().next().is_none() {
        return Some(placed);
    }
    let width = |i: usize| font.width(labels[i]) + 2;
    let max_w = keys().map(|(i, _)| width(i)).max().unwrap_or(0);
    let (min_x, max_x) = (keys().map(|(_, k)| k.x as i32).min()?, keys().map(|(_, k)| k.x as i32).max()?);
    let (min_y, max_y) = (keys().map(|(_, k)| k.y as i32).min()?, keys().map(|(_, k)| k.y as i32).max()?);
    let (span_x, span_y) = ((max_x - min_x).max(1), (max_y - min_y).max(1));
    // Centres: x over [max_w / 2, WIDTH - max_w / 2], y over [h / 2, HEIGHT - h / 2].
    let cx = |x: i32| max_w / 2 + (x - min_x) * (WIDTH - max_w) / span_x;
    let cy = |y: i32| h / 2 + (y - min_y) * (HEIGHT - h) / span_y;

    // (index, left, top, width), sorted by top.
    let mut boxes = [(0usize, 0i32, 0i32, 0i32); MAX_KEYS];
    let mut n = 0;
    for (i, k) in keys() {
        let w = width(i);
        boxes[n] = (i, cx(k.x as i32) - w / 2, cy(k.y as i32) - h / 2, w);
        n += 1;
    }
    let boxes = &mut boxes[..n];
    sort_by(boxes, |b| (b.2, b.1));
    // Bands: runs of boxes whose rows overlap.
    let mut start = 0;
    while start < boxes.len() {
        let mut end = start + 1;
        let mut bottom = boxes[start].2 + h;
        while end < boxes.len() && boxes[end].2 < bottom {
            bottom = bottom.max(boxes[end].2 + h);
            end += 1;
        }
        let band = &mut boxes[start..end];
        sort_by(band, |b| (b.1, b.0 as i32));
        // Left to right: clear of the edge and of the box before.
        let mut edge = 0;
        for b in band.iter_mut() {
            b.1 = b.1.max(edge);
            edge = b.1 + b.3 + GAP;
        }
        // Right to left: clear of the right edge and of the box after.
        let mut edge = WIDTH;
        for b in band.iter_mut().rev() {
            b.1 = b.1.min(edge - b.3);
            edge = b.1 - GAP;
        }
        if band[0].1 < 0 {
            return None;
        }
        start = end;
    }
    for &(i, left, top, w) in boxes.iter() {
        let rect = Rectangle::new(Point::new(left, top), Size::new(w as u32, h as u32));
        placed[i] = Some(Placed { rect, pen: Point::new(left + 1, top + 1 + up) });
    }
    Some(placed)
}

/// The first font of the theme in which every line is at most `width`
/// wide; the last one tried if none is.
pub(crate) fn font_for(theme: &Theme, lines: &[&str], width: i32) -> &'static Font {
    let mut last = theme.small;
    for f in fonts(theme) {
        last = f;
        if lines.iter().all(|l| f.width(l) <= width) {
            return f;
        }
    }
    last
}

/// A message over what is on the screen: a framed box in the middle with
/// a title (small font) and a value (the bar font when it fits, else the
/// small font). Returns false if the text does not fit (cut).
pub fn draw_banner<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    theme: &Theme,
    title: &str,
    value: &str,
) -> Result<bool, D::Error> {
    let max = WIDTH - 6;
    let small = font_for(theme, &[title, value], max);
    let big = if theme.bar.width(value) <= max { theme.bar } else { small };
    let (tu, td) = small.ink(LABEL_INK);
    let (vu, vd) = big.ink(LABEL_INK);
    let w = small.width(title).max(big.width(value)) + 6;
    let h = tu + td + vu + vd + 6;
    let r = Rectangle::new(Point::new((WIDTH - w) / 2, (HEIGHT - h) / 2), Size::new(w as u32, h as u32));
    r.into_styled(PrimitiveStyle::with_fill(BinaryColor::Off)).draw(target)?;
    r.into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1)).draw(target)?;
    let top = r.top_left.y;
    let x = |f: &Font, t: &str| (WIDTH - f.width(t)) / 2;
    small.draw(target, title, Point::new(x(small, title), top + 2 + tu), BinaryColor::On)?;
    big.draw(target, value, Point::new(x(big, value), top + 3 + tu + td + vu), BinaryColor::On)?;
    Ok(w <= WIDTH && h <= HEIGHT)
}

/// A page of text: the screen cleared, the lines centred. Returns false
/// if they do not fit.
pub fn draw_text_page<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    theme: &Theme,
    lines: &[&str],
) -> Result<bool, D::Error> {
    target.clear(BinaryColor::Off)?;
    let font = font_for(theme, lines, WIDTH - 2);
    let (up, down) = font.ink(LABEL_INK);
    let pitch = up + down + 3;
    let total = pitch * lines.len() as i32 - 3;
    let mut y = (HEIGHT - total) / 2 + up;
    let mut fits = total <= HEIGHT;
    for l in lines {
        let w = font.width(l);
        fits &= w <= WIDTH - 2;
        font.draw(target, l, Point::new((WIDTH - w) / 2, y), BinaryColor::On)?;
        y += pitch;
    }
    Ok(fits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::FrameBuffer;
    use crate::themes::THEMES;
    use pad_boards::haute42_cosmox::{S13, S16};

    /// Labels by key name, for a model.
    fn labels(model: &Model, named: &[(&str, &'static str)]) -> [&'static str; MAX_KEYS] {
        let mut l = [""; MAX_KEYS];
        for (name, text) in named {
            let input = pad_boards::haute42_cosmox::BOARD.input_by_name(name).unwrap();
            if let Some(i) = model.keys.iter().position(|k| k.id == input.id) {
                l[i] = text;
            }
        }
        l
    }

    /// The pages of the layer (pad-rp's `layer.rs` labels): the keys page
    /// and the picker with "apply now".
    const KEYS: [(&str, &str); 17] = [
        ("b3", "P1"),
        ("b4", "P2"),
        ("r1", "P3"),
        ("l1", "P4"),
        ("b1", "Col-"),
        ("b2", "Col+"),
        ("r2", "Bri-"),
        ("l2", "Bri+"),
        ("up2", "Mode"),
        ("left", "SOCD"),
        ("down", "Dpad"),
        ("right", "LED"),
        ("up", "Efx"),
        ("a2", "Save"),
        ("a1", "Menu"),
        ("s1", "Back"),
        ("s2", "Exit"),
    ];
    const PICKER: [(&str, &str); 7] = [
        ("b1", "Switch"),
        ("b2", "XInput"),
        ("b3", "HID"),
        ("r2", "Kbd"),
        ("up2", "Now"),
        ("s1", "Back"),
        ("s2", "Exit"),
    ];

    fn overlap(a: Rectangle, b: Rectangle) -> bool {
        let (ar, br) = (a.bottom_right().unwrap(), b.bottom_right().unwrap());
        a.top_left.x <= br.x && b.top_left.x <= ar.x && a.top_left.y <= br.y && b.top_left.y <= ar.y
    }

    #[test]
    fn every_page_fits_on_every_model_in_every_theme() {
        for t in THEMES {
            for model in [&S16, &S13] {
                for page in [&KEYS[..], &PICKER[..]] {
                    let l = labels(model, page);
                    let wk = WhichKey::new(model, t, &l).unwrap_or_else(|| panic!("{} {}", t.id, model.id));
                    let placed: std::vec::Vec<_> = wk.placed.iter().flatten().collect();
                    assert_eq!(placed.len(), l.iter().filter(|s| !s.is_empty()).count());
                    for (n, a) in placed.iter().enumerate() {
                        let r = a.rect;
                        assert!(r.top_left.x >= 0 && r.top_left.y >= 0, "{} {}: {r:?}", t.id, model.id);
                        let br = r.bottom_right().unwrap();
                        assert!(br.x < WIDTH && br.y < HEIGHT, "{} {}: {r:?}", t.id, model.id);
                        for b in &placed[n + 1..] {
                            assert!(!overlap(r, b.rect), "{} {}: {r:?} {:?}", t.id, model.id, b.rect);
                        }
                    }
                    // Drawn, every lit pixel is inside a box.
                    let mut fb = FrameBuffer::new();
                    wk.draw(&mut fb, &l, 0b1).unwrap();
                    for y in 0..HEIGHT {
                        for x in (0..WIDTH).filter(|&x| fb.get(x, y)) {
                            assert!(placed.iter().any(|p| p.rect.contains(Point::new(x, y))), "{} {x},{y}", t.id);
                        }
                    }
                }
            }
        }
    }

    /// The labels stay where their keys are: left of each other as the
    /// keys are, within a row of keys.
    #[test]
    fn labels_keep_the_order_of_the_keys() {
        for t in THEMES {
            let l = labels(&S16, &KEYS);
            let wk = WhichKey::new(&S16, t, &l).unwrap();
            let at = |name: &str| {
                let id = pad_boards::haute42_cosmox::BOARD.input_by_name(name).unwrap().id;
                wk.placed[S16.keys.iter().position(|k| k.id == id).unwrap()].unwrap().rect.top_left
            };
            for row in [["b3", "b4", "r1", "l1"], ["b1", "b2", "r2", "l2"], ["a2", "a1", "s1", "s2"]] {
                for w in row.windows(2) {
                    assert!(at(w[0]).x < at(w[1]).x, "{}: {w:?}", t.id);
                }
            }
            assert!(at("a2").y < at("b3").y && at("b3").y < at("b1").y && at("b1").y < at("up").y, "{}", t.id);
        }
    }

    #[test]
    fn no_labels_draw_nothing() {
        let l = [""; MAX_KEYS];
        let wk = WhichKey::new(&S16, THEMES[0], &l).unwrap();
        assert!(wk.placed.iter().all(Option::is_none));
    }

    #[test]
    fn too_many_wide_labels_do_not_fit() {
        let mut l = [""; MAX_KEYS];
        for s in l.iter_mut().take(S16.keys.len()) {
            *s = "Wide label";
        }
        let font = THEMES[0].small;
        assert!(place(&S16, font, &l).is_none());
    }

    #[test]
    fn banners_and_text_pages_fit_in_every_theme() {
        for t in THEMES {
            for (title, value) in [("LED brightness", "100%"), ("SOCD", "up priority"), ("LED effect", "Pressed only")]
            {
                let mut fb = FrameBuffer::new();
                assert!(draw_banner(&mut fb, t, title, value).unwrap(), "{} {value}", t.id);
            }
            let mut fb = FrameBuffer::new();
            let lines = ["Unsaved changes", "A2: save", "P16 again: discard"];
            assert!(draw_text_page(&mut fb, t, &lines).unwrap(), "{}", t.id);
        }
    }
}
