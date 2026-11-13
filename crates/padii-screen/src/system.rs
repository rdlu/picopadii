//! The Fn key layers' screens (configuration §7.4, design §6.8.3): the
//! which-key view, the message banner and the text pages.
//!
//! **The which-key view.** Under a bar with the layer's name (`Pad
//! layer`) the screen is the pad: each key that does something in the
//! layer shows its label (at most a few letters) where the key is, scaled
//! from the model's positions to the area under the bar. The bar is in
//! the title font of every layer and menu page (round 14: the theme's
//! small font, else the narrow one; the main screen's profile bar alone
//! has the bar font). The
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
//! marked key (the active profile, the running mode) is underlined
//! (inverted or framed labels did not read well, or did not fit, in the
//! 3 × 5 font); a dim key (an empty profile slot) is a short dash.
//!
//! The bar has the layer's icon left of the title (owner, 2026-10-26: as
//! the menu's ≡ before "Menu"), the tall one where the bar's letters are
//! tall enough ([`BarIcon`]). The bar is in the title font of every layer
//! and menu page ([`title_font`], round 14: the theme's small font, else
//! Tiny8), never the theme's bar font.

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use padii_boards::{Face, Model};

use crate::buffer::{Canvas, hline};
use crate::font::Font;
use crate::icons::BarIcon;
use crate::screen::{MAX_KEYS, Title, bar_metrics, bar_width, draw_bar_lead, title_font};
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

/// Where the bar and the labels go.
#[derive(Clone, Copy, Debug)]
pub struct WhichKey {
    /// The labels' font.
    pub font: &'static Font,
    /// The bar's font, and the first row under the bar.
    pub bar: &'static Font,
    pub top: i32,
    /// By model key index; `None`: no label (or not on the top face).
    pub placed: [Option<Placed>; MAX_KEYS],
}

impl WhichKey {
    /// The layout of `labels` (by model key index; "" for none) on
    /// `model` in `theme`, under a bar with `lead` and `title` in the
    /// title font of every layer and menu page ([`title_font`], round
    /// 14), and the first label font that fits; `None` if the title or
    /// the labels do not fit.
    pub fn new(
        model: &Model,
        theme: &Theme,
        labels: &[&str; MAX_KEYS],
        lead: Option<&BarIcon>,
        title: &str,
    ) -> Option<Self> {
        let bar = title_font(theme);
        if bar_width(bar, lead.map(BarIcon::max_w), title) > WIDTH {
            return None;
        }
        let top = bar_metrics(bar).0;
        fonts(theme).find_map(|font| place(model, font, labels, top).map(|placed| Self { font, bar, top, placed }))
    }

    /// Clears the screen and draws the bar with `lead`, `title` (and the
    /// unsaved icon) and the labels; the `marked` keys (a mask by model
    /// key index) underlined, the `dim` ones a short dash.
    #[allow(clippy::too_many_arguments, reason = "each argument is one part of the page")]
    pub fn draw<D: Canvas>(
        &self,
        target: &mut D,
        theme: &Theme,
        lead: Option<&BarIcon>,
        title: &str,
        unsaved: bool,
        labels: &[&str; MAX_KEYS],
        marked: u32,
        dim: u32,
    ) -> Result<(), D::Error> {
        target.clear(BinaryColor::Off)?;
        let bar = Theme { bar: self.bar, ..*theme };
        draw_bar_lead(target, &bar, bar_metrics(self.bar), Title::new(lead, title, unsaved))?;
        for (i, p) in self.placed.iter().enumerate() {
            let Some(p) = p else { continue };
            if marked >> i & 1 == 1 {
                let r = p.rect;
                let y = r.top_left.y + r.size.height as i32 - 1;
                let (l, rt) = (r.top_left.x + 1, r.top_left.x + r.size.width as i32 - 2);
                hline(target, l, rt, y, BinaryColor::On)?;
            }
            if dim >> i & 1 == 1 {
                // A short dash in the label's box: the slot is there, empty.
                let r = p.rect;
                let (cx, cy) = (r.top_left.x + r.size.width as i32 / 2, r.top_left.y + r.size.height as i32 / 2);
                hline(target, cx - 1, cx + 1, cy, BinaryColor::On)?;
            } else {
                // Cut to the box and centred in it: a label drawn in a box
                // placed for another text (the variant layer's probe,
                // 2026-11-11). A label placed for itself fills its box.
                let w = p.rect.size.width as i32;
                let text = crate::host::cut_to(self.font, labels[i], w - 2);
                let x = p.rect.top_left.x + (w - self.font.width(text)) / 2;
                self.font.draw(target, text, Point::new(x, p.pen.y), BinaryColor::On)?;
            }
        }
        Ok(())
    }

    /// A line of text centred in the tallest run of rows under the bar
    /// that no label uses (the user layer: "to be defined"), in the
    /// labels' font. Returns false if it does not fit.
    pub fn draw_note<D: Canvas>(&self, target: &mut D, text: &str) -> Result<bool, D::Error> {
        let (up, down) = self.font.ink(LABEL_INK);
        let used = |y: i32| {
            self.placed
                .iter()
                .flatten()
                .any(|p| y >= p.rect.top_left.y && y < p.rect.top_left.y + p.rect.size.height as i32)
        };
        // The tallest free run of rows, after a row of gap under the bar.
        let (mut best, mut run) = ((0, 0), (self.top + 1, 0));
        for y in self.top + 1..HEIGHT {
            if used(y) {
                run = (y + 1, 0);
            } else {
                run.1 += 1;
                if run.1 > best.1 {
                    best = run;
                }
            }
        }
        let (start, len) = best;
        let w = self.font.width(text);
        let baseline = start + (len - up - down) / 2 + up;
        self.font.draw(target, text, Point::new((WIDTH - w) / 2, baseline), BinaryColor::On)?;
        Ok(len >= up + down + 2 && w <= WIDTH - 2)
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

/// Places the labels with `font` from row `top` down; `None` if a band
/// does not fit.
pub fn place(model: &Model, font: &Font, labels: &[&str; MAX_KEYS], top: i32) -> Option<[Option<Placed>; MAX_KEYS]> {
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
    // Centres: x over [max_w / 2, WIDTH - max_w / 2], y over
    // [top + h / 2, HEIGHT - h / 2].
    let cx = |x: i32| max_w / 2 + (x - min_x) * (WIDTH - max_w) / span_x;
    let cy = |y: i32| top + h / 2 + (y - min_y) * (HEIGHT - top - h) / span_y;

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

/// The start of `title` that a banner shows in `theme` (owner, 2026-11-08:
/// "<product> linked", a product string of up to 32 bytes): cut to fit
/// the banner in the theme's narrowest font.
pub fn banner_title<'a>(theme: &Theme, title: &'a str) -> &'a str {
    let narrowest = fonts(theme).min_by_key(|f| f.width(title)).unwrap_or(theme.small);
    crate::host::cut_to(narrowest, title, WIDTH - 6)
}

/// A message over what is on the screen: a framed box in the middle with
/// a title (small font) and a value (the bar font when it fits, else the
/// small font). Returns false if the text does not fit (cut).
pub fn draw_banner<D: Canvas>(target: &mut D, theme: &Theme, title: &str, value: &str) -> Result<bool, D::Error> {
    draw_banner_marked(target, theme, title, value, None)
}

/// [`draw_banner`] with `mark` before the value (owner, 2026-10-29: the
/// dim warning, [`crate::icons::WARN_BAR`], before a brightness below
/// 20 %): the tallest of its drawings that fits the value font's
/// capitals, 2 px before the text.
pub fn draw_banner_marked<D: Canvas>(
    target: &mut D,
    theme: &Theme,
    title: &str,
    value: &str,
    mark: Option<&BarIcon>,
) -> Result<bool, D::Error> {
    let max = WIDTH - 6;
    let mark_w = |f: &Font| mark.map_or(0, |m| m.for_cap(f.ink("A").0).w + 2);
    let small = font_for(theme, &[title, value], max - mark.map_or(0, |m| m.max_w() + 2));
    let big = if mark_w(theme.bar) + theme.bar.width(value) <= max { theme.bar } else { small };
    let (tu, td) = small.ink(LABEL_INK);
    let (vu, vd) = big.ink(LABEL_INK);
    let value_w = mark_w(big) + big.width(value);
    let w = small.width(title).max(value_w) + 6;
    let h = tu + td + vu + vd + 6;
    let r = Rectangle::new(Point::new((WIDTH - w) / 2, (HEIGHT - h) / 2), Size::new(w as u32, h as u32));
    r.into_styled(PrimitiveStyle::with_fill(BinaryColor::Off)).draw(target)?;
    r.into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1)).draw(target)?;
    let top = r.top_left.y;
    let x = |f: &Font, t: &str| (WIDTH - f.width(t)) / 2;
    small.draw(target, title, Point::new(x(small, title), top + 2 + tu), BinaryColor::On)?;
    let (vx, baseline) = ((WIDTH - value_w) / 2, top + 3 + tu + td + vu);
    if let Some(m) = mark {
        let cap = big.ink("A").0;
        let m = m.for_cap(cap);
        let bottom = baseline - 1 - (cap - m.h).max(0) / 2;
        crate::icons::draw_mark(target, m, Point::new(vx, bottom), BinaryColor::On)?;
    }
    big.draw(target, value, Point::new(vx + mark_w(big), baseline), BinaryColor::On)?;
    Ok(w <= WIDTH && h <= HEIGHT)
}

/// The start of `value` that a banner has room for in `theme` (a
/// variant's name of 20 characters, 2026-11-11): cut on a character's
/// boundary to the banner's width in the theme's last font.
pub fn banner_cut<'a>(theme: &Theme, value: &'a str) -> &'a str {
    let font = fonts(theme).last().unwrap_or(theme.small);
    crate::host::cut_to(font, value, WIDTH - 6)
}

/// A page of text: the screen cleared, the lines centred. Returns false
/// if they do not fit.
pub fn draw_text_page<D: Canvas>(target: &mut D, theme: &Theme, lines: &[&str]) -> Result<bool, D::Error> {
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
    use crate::icons::{PROFILES_BAR, QUICK_BAR, USER_BAR};
    use crate::themes::THEMES;
    use padii_boards::haute42_cosmox::{S13, S16};

    /// Labels by key name, for a model.
    fn labels(model: &Model, named: &[(&str, &'static str)]) -> [&'static str; MAX_KEYS] {
        let mut l = [""; MAX_KEYS];
        for (name, text) in named {
            if let Some(i) = index(model, name) {
                l[i] = text;
            }
        }
        l
    }

    fn index(model: &Model, name: &str) -> Option<usize> {
        let input = padii_boards::haute42_cosmox::BOARD.input_by_name(name).unwrap();
        model.keys.iter().position(|k| k.id == input.id)
    }

    fn mask(model: &Model, names: &[&str]) -> u32 {
        names.iter().filter_map(|n| index(model, n)).fold(0, |m, i| m | 1 << i)
    }

    /// The pages of the layers (the firmware's `layer.rs` labels): the quick
    /// settings with the factory quick functions, the profiles layer
    /// (P1–P11 and P13–P16 on the 15 keys that are not the fixed four,
    /// Fn or Up, in the firmware's `PROFILE_KEYS` order; "List" on Up),
    /// the picker with "apply now".
    const QUICK: [(&str, &str); 13] = [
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
        ("a1", "Exit"),
        ("s1", "Back"),
        ("s2", "Menu"),
    ];
    const PICKER: [(&str, &str); 7] = [
        ("b1", "Switch"),
        ("b2", "XInput"),
        ("b3", "HID"),
        ("r2", "Kbd"),
        ("up2", "Now"),
        ("s1", "Back"),
        ("a1", "Exit"),
    ];
    const PROFILES: [(&str, &str); 20] = [
        ("b3", "P1"),
        ("b4", "P2"),
        ("r1", "P3"),
        ("l1", "P4"),
        ("b1", "P5"),
        ("b2", "P6"),
        ("r2", "P7"),
        ("l2", "P8"),
        ("left", "P9"),
        ("down", "P10"),
        ("right", "P11"),
        ("up", "List"),
        ("l3", "P13"),
        ("r3", "P14"),
        ("up2", "P15"),
        ("l3b", "P16"),
        ("a2", "Save"),
        ("a1", "Exit"),
        ("s1", "Back"),
        ("s2", "Menu"),
    ];
    /// The user layer: the fixed keys only, for now.
    const FIXED: [(&str, &str); 4] = [("a2", "Save"), ("a1", "Exit"), ("s1", "Back"), ("s2", "Menu")];

    type Page = (&'static [(&'static str, &'static str)], &'static BarIcon, &'static str, &'static [&'static str]);

    /// Every page with its bar icon and title, and the marked keys.
    fn pages() -> [Page; 4] {
        [
            (&QUICK, &QUICK_BAR, "Quick settings", &[]),
            (&PROFILES, &PROFILES_BAR, "Profiles", &["b3"]),
            (&PICKER, &QUICK_BAR, "Input mode", &["b2"]),
            (&FIXED, &USER_BAR, "User layer", &[]),
        ]
    }

    /// The empty slots of the tests: all but P1, P3 and P9.
    const EMPTY: [&str; 12] = ["b4", "l1", "b1", "b2", "r2", "l2", "down", "right", "l3", "r3", "up2", "l3b"];

    fn overlap(a: Rectangle, b: Rectangle) -> bool {
        let (ar, br) = (a.bottom_right().unwrap(), b.bottom_right().unwrap());
        a.top_left.x <= br.x && b.top_left.x <= ar.x && a.top_left.y <= br.y && b.top_left.y <= ar.y
    }

    #[test]
    fn every_page_fits_on_every_model_in_every_theme() {
        for t in THEMES {
            for model in [&S16, &S13] {
                for (page, lead, title, marked) in pages() {
                    let l = labels(model, page);
                    let wk = WhichKey::new(model, t, &l, Some(lead), title)
                        .unwrap_or_else(|| panic!("{} {} {title}", t.id, model.id));
                    let placed: std::vec::Vec<_> = wk.placed.iter().flatten().collect();
                    assert_eq!(placed.len(), l.iter().filter(|s| !s.is_empty()).count());
                    for (n, a) in placed.iter().enumerate() {
                        let r = a.rect;
                        assert!(r.top_left.x >= 0 && r.top_left.y >= wk.top, "{} {}: {r:?}", t.id, model.id);
                        let br = r.bottom_right().unwrap();
                        assert!(br.x < WIDTH && br.y < HEIGHT, "{} {}: {r:?}", t.id, model.id);
                        for b in &placed[n + 1..] {
                            assert!(!overlap(r, b.rect), "{} {}: {r:?} {:?}", t.id, model.id, b.rect);
                        }
                    }
                    assert!(bar_width(wk.bar, Some(lead.max_w()), title) <= WIDTH, "{} {title}", t.id);
                    // Round 14: every layer's bar in the one title font.
                    assert!(core::ptr::eq(wk.bar, title_font(t)), "{} {} {title}", t.id, model.id);
                    assert_eq!(wk.top, crate::screen::title_bar_h(t), "{} {title}", t.id);
                    let dim = if title == "Profiles" { mask(model, &EMPTY) } else { 0 };
                    // With either bar: every lit pixel under the bar is in
                    // a box; the icon starts the bar, a gap after it.
                    for inverted_bar in [false, true] {
                        let theme = Theme { inverted_bar, ..**t };
                        let mut fb = FrameBuffer::new();
                        wk.draw(&mut fb, &theme, Some(lead), title, true, &l, mask(model, marked), dim).unwrap();
                        let who = std::format!("{} {} {title} {inverted_bar}", t.id, model.id);
                        crate::menu::tests::assert_bar_ends_at(&fb, inverted_bar, wk.top, &who);
                        for y in wk.top..HEIGHT {
                            for x in (0..WIDTH).filter(|&x| fb.get(x, y)) {
                                assert!(placed.iter().any(|p| p.rect.contains(Point::new(x, y))), "{} {x},{y}", t.id);
                            }
                        }
                        let ink = |x: i32| (0..wk.top - 1).any(|y| fb.get(x, y) != inverted_bar);
                        let m = lead.for_cap(wk.bar.cap_height());
                        assert!(ink(2), "{} {title}: no icon at the left", t.id);
                        assert!((0..2).all(|x| !ink(x)), "{} {title}", t.id);
                        assert!((2 + m.w..2 + m.w + 3).all(|x| !ink(x)), "{} {title}: no gap after the icon", t.id);
                        assert!(!ink(WIDTH - 1), "{} {title}: the bar is cut", t.id);
                    }
                    // The user layer's note, clear of the labels.
                    if title == "User layer" {
                        let mut fb = FrameBuffer::new();
                        assert!(wk.draw_note(&mut fb, "to be defined").unwrap(), "{} {}", t.id, model.id);
                        for y in 0..HEIGHT {
                            for x in (0..WIDTH).filter(|&x| fb.get(x, y)) {
                                assert!(!placed.iter().any(|p| p.rect.contains(Point::new(x, y))), "{} {x},{y}", t.id);
                            }
                        }
                    }
                }
            }
        }
    }

    /// The S13 has 14 of the 15 profile keys (no second L3): no P16.
    #[test]
    fn the_s13_shows_no_p16() {
        let l = labels(&S13, &PROFILES);
        assert_eq!(l.iter().filter(|s| s.starts_with('P')).count(), 14);
        assert!(!l.contains(&"P16") && l.contains(&"List"));
        let l = labels(&S16, &PROFILES);
        assert_eq!(l.iter().filter(|s| s.starts_with('P')).count(), 15);
    }

    /// A dim label is a 3-pixel dash in its box; a normal one its text.
    #[test]
    fn a_dim_label_is_a_dash() {
        let t = THEMES[0];
        let l = labels(&S16, &PROFILES);
        let wk = WhichKey::new(&S16, t, &l, Some(&PROFILES_BAR), "Profiles").unwrap();
        let i = index(&S16, "b4").unwrap();
        let r = wk.placed[i].unwrap().rect;
        let count = |dim: u32| {
            let mut fb = FrameBuffer::new();
            wk.draw(&mut fb, t, Some(&PROFILES_BAR), "Profiles", false, &l, 0, dim).unwrap();
            r.points().filter(|p| fb.get(p.x, p.y)).count()
        };
        let (full, dash) = (count(0), count(1 << i));
        assert!(dash == 3 && full > 3, "{dash} of {full}");
    }

    /// The labels stay where their keys are: left of each other as the
    /// keys are, within a row of keys.
    #[test]
    fn labels_keep_the_order_of_the_keys() {
        for t in THEMES {
            let l = labels(&S16, &PROFILES);
            let wk = WhichKey::new(&S16, t, &l, Some(&PROFILES_BAR), "Profiles").unwrap();
            let at = |name: &str| wk.placed[index(&S16, name).unwrap()].unwrap().rect.top_left;
            for row in [["b3", "b4", "r1", "l1"], ["b1", "b2", "r2", "l2"], ["a2", "a1", "s1", "s2"]] {
                for w in row.windows(2) {
                    assert!(at(w[0]).x < at(w[1]).x, "{}: {w:?}", t.id);
                }
            }
            assert!(at("left").x < at("down").x && at("down").x < at("right").x, "{}", t.id);
            assert!(at("a2").y < at("b3").y && at("b3").y < at("b1").y && at("b1").y < at("up").y, "{}", t.id);
        }
    }

    #[test]
    fn no_labels_draw_nothing() {
        let l = [""; MAX_KEYS];
        let wk = WhichKey::new(&S16, THEMES[0], &l, None, "").unwrap();
        assert!(wk.placed.iter().all(Option::is_none));
    }

    #[test]
    fn too_many_wide_labels_do_not_fit() {
        let mut l = [""; MAX_KEYS];
        for s in l.iter_mut().take(S16.keys.len()) {
            *s = "Wide label";
        }
        let font = THEMES[0].small;
        assert!(place(&S16, font, &l, 0).is_none());
    }

    #[test]
    fn banners_and_text_pages_fit_in_every_theme() {
        for t in THEMES {
            for (title, value) in [
                ("LED brightness", "100%"),
                ("SOCD", "up priority"),
                ("LED effect", "Pressed only"),
                ("Profiles", "P16: empty"),
            ] {
                let mut fb = FrameBuffer::new();
                assert!(draw_banner(&mut fb, t, title, value).unwrap(), "{} {value}", t.id);
            }
            let mut fb = FrameBuffer::new();
            let lines = ["Unsaved changes", "A2: save", "P16 again: discard"];
            assert!(draw_text_page(&mut fb, t, &lines).unwrap(), "{}", t.id);
        }
    }
}
