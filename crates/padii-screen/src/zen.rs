//! The zen screen (round 12, owner 2026-10-26): only the profile name and
//! the input mode, centred, in the theme's fonts; nothing else lit. A Fn
//! tap shows it (the firmware's zen state); no pixel shift (the owner sees
//! no burn-in risk on this panel).
//!
//! - The name in the bar font, or the small font where it is too wide
//!   (an empty name is the slot, `P3`).
//! - Under it the mode's icon (the gamepad, the hourglass while the mode
//!   is pending) and the mode's name in the small font.

use core::fmt::Write;

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;

use crate::buffer::{Canvas, StrBuf};
use crate::icons::{self, ICON_W};
use crate::screen::{BAR_INK, View};
use crate::system::font_for;
use crate::themes::Theme;
use crate::{HEIGHT, WIDTH};

/// The gap between the name and the mode line, and between the icon and
/// the mode's name.
const LINE_GAP: i32 = 5;
const ICON_GAP: i32 = 3;
/// The icon's rows.
const ICON_H: i32 = 8;

/// Draws the zen screen of `view` (its profile, name, mode and pending
/// flag; the rest is not shown). Returns false if something does not fit.
pub fn draw_zen<D: Canvas>(target: &mut D, theme: &Theme, view: &View) -> Result<bool, D::Error> {
    target.clear(BinaryColor::Off)?;
    draw_block(target, theme, view, 0, HEIGHT)
}

/// The bytes of a game profile's zen logo (design §6.8.8): 64 × 32 px
/// in the page layout, a byte for each column of a page (bit 0 on top),
/// page 0 first.
pub const LOGO_BYTES: usize = LOGO_W as usize * LOGO_H as usize / 8;
const LOGO_W: i32 = 64;
const LOGO_H: i32 = 32;

/// The zen screen of a game profile with a logo: the logo centred on
/// rows 0 to 31, the name and the mode under it, centred in rows 32 to
/// 63. Returns false if something does not fit.
pub fn draw_zen_logo<D: Canvas>(
    target: &mut D,
    theme: &Theme,
    view: &View,
    logo: &[u8; LOGO_BYTES],
) -> Result<bool, D::Error> {
    target.clear(BinaryColor::Off)?;
    let left = (WIDTH - LOGO_W) / 2;
    let w = LOGO_W as usize;
    // Two pages for each blit: 16 rows.
    for half in 0..2 {
        let mut cols = [0u16; LOGO_W as usize];
        for (x, c) in cols.iter_mut().enumerate() {
            let page = 2 * half;
            *c = u16::from(logo[page * w + x]) | u16::from(logo[(page + 1) * w + x]) << 8;
        }
        target.blit_columns(left, 16 * half as i32, 16, &cols, BinaryColor::On)?;
    }
    draw_block(target, theme, view, LOGO_H, HEIGHT - LOGO_H)
}

/// The name and the mode line, centred in the `height` rows from `top`.
fn draw_block<D: Canvas>(target: &mut D, theme: &Theme, view: &View, top: i32, height: i32) -> Result<bool, D::Error> {
    let mut slot = StrBuf::<8>::new();
    let _ = write!(slot, "P{}", view.profile);
    let name = if view.profile_name.trim().is_empty() { slot.as_str() } else { view.profile_name };
    let max = WIDTH - 2;
    let big = if theme.bar.width(name) <= max { theme.bar } else { font_for(theme, &[name], max) };
    let small = theme.small;
    let (nu, nd) = big.ink(BAR_INK);
    let (mu, md) = small.ink(BAR_INK);
    let line_h = ICON_H.max(mu + md);
    let total = nu + nd + LINE_GAP + line_h;
    let room = height;
    let top = top + (height - total) / 2;
    let name_w = big.width(name);
    big.draw(target, name, Point::new((WIDTH - name_w) / 2, top + nu), BinaryColor::On)?;

    let icon = if view.pending { &icons::HOURGLASS } else { &icons::PAD };
    let mode_w = small.width(view.mode);
    let w = ICON_W + ICON_GAP + mode_w;
    let x = (WIDTH - w) / 2;
    let line_top = top + nu + nd + LINE_GAP;
    icons::draw_icon(target, icon, Point::new(x, line_top + (line_h - ICON_H) / 2))?;
    let baseline = line_top + (line_h - (mu + md)) / 2 + mu;
    small.draw(target, view.mode, Point::new(x + ICON_W + ICON_GAP, baseline), BinaryColor::On)?;
    Ok(name_w <= max && w <= max && total <= room)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::FrameBuffer;
    use crate::history::History;
    use crate::screen::Led;
    use crate::themes::THEMES;
    use padii_core::{DpadMode, SocdMode};
    use std::vec::Vec;

    fn view<'a>(name: &'a str, mode: &'a str, pending: bool, h: &'a History) -> View<'a> {
        View {
            profile: 3,
            profile_name: name,
            unsaved: true,
            mode,
            pending,
            socd: SocdMode::LastWins,
            dpad_mode: DpadMode::Digital,
            led: Led::Level(60),
            pressed: u32::MAX,
            turbo: u32::MAX,
            history: h,
            host: None,
            name_ms: 0,
            bar_right: "",
        }
    }

    fn lit(fb: &FrameBuffer) -> Vec<(i32, i32)> {
        let mut out = Vec::new();
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                if fb.get(x, y) {
                    out.push((x, y));
                }
            }
        }
        out
    }

    /// Every theme: the longest names and modes fit, the drawing stays
    /// in the middle (nothing at the edges), and it is roughly centred.
    #[test]
    fn the_zen_screen_fits_in_every_theme() {
        let h = History::default();
        for theme in THEMES {
            for name in ["Default", "Street Fighter 6", "WWWWWWWWWWWWWWWW", ""] {
                for (mode, pending) in [("XInput", false), ("Switch", true), ("Kbd", false), ("HID", false)] {
                    let mut fb = FrameBuffer::new();
                    let ok = draw_zen(&mut fb, theme, &view(name, mode, pending, &h)).unwrap();
                    assert!(ok, "{}: {name:?} {mode}", theme.id);
                    let px = lit(&fb);
                    assert!(!px.is_empty());
                    let (x0, x1) = (px.iter().map(|p| p.0).min().unwrap(), px.iter().map(|p| p.0).max().unwrap());
                    let (y0, y1) = (px.iter().map(|p| p.1).min().unwrap(), px.iter().map(|p| p.1).max().unwrap());
                    assert!(x0 >= 0 && x1 < WIDTH && y0 > 0 && y1 < HEIGHT - 1, "{}: {name:?}", theme.id);
                    // Centred within a few pixels each way.
                    assert!(((x0 + x1) - (WIDTH - 1)).abs() <= 4, "{}: {name:?} x {x0}..{x1}", theme.id);
                    assert!(((y0 + y1) - (HEIGHT - 1)).abs() <= 8, "{}: {name:?} y {y0}..{y1}", theme.id);
                }
            }
        }
    }

    /// Every theme with a logo: the logo's pixels on rows 0 to 31 (and
    /// nothing else there), the name and the mode fit under it.
    #[test]
    fn the_zen_logo_fits_in_every_theme() {
        let h = History::default();
        // A frame and a diagonal: bit 0 of a byte is the page's top row.
        let mut logo = [0u8; LOGO_BYTES];
        let mut want = std::collections::BTreeSet::new();
        for y in 0..LOGO_H {
            for x in 0..LOGO_W {
                if x == 0 || y == 0 || x == LOGO_W - 1 || y == LOGO_H - 1 || x == 2 * y {
                    logo[(y / 8 * LOGO_W + x) as usize] |= 1 << (y % 8);
                    want.insert((x + (WIDTH - LOGO_W) / 2, y));
                }
            }
        }
        for theme in THEMES {
            for name in ["Silksong", "Street Fighter 6", "WWWWWWWWWWWWWWWW", ""] {
                for (mode, pending) in [("XInput", false), ("Switch", true), ("Kbd", false)] {
                    let mut fb = FrameBuffer::new();
                    let ok = draw_zen_logo(&mut fb, theme, &view(name, mode, pending, &h), &logo).unwrap();
                    assert!(ok, "{}: {name:?} {mode}", theme.id);
                    let px = lit(&fb);
                    let top: std::collections::BTreeSet<_> = px.iter().copied().filter(|p| p.1 < LOGO_H).collect();
                    assert_eq!(top, want, "{}: the logo rows", theme.id);
                    let below: Vec<_> = px.iter().filter(|p| p.1 >= LOGO_H).collect();
                    assert!(!below.is_empty(), "{}: no name", theme.id);
                    // A dark row under the logo, and none at the bottom edge.
                    assert!(below.iter().all(|p| p.1 > LOGO_H && p.1 < HEIGHT), "{}: {name:?}", theme.id);
                }
            }
        }
    }

    /// Only the name and the mode: the key map, the sidebar and the
    /// history are not drawn (the same pixels whatever they hold).
    #[test]
    fn nothing_else_shows() {
        let h = History::default();
        let theme = THEMES[0];
        let mut a = FrameBuffer::new();
        draw_zen(&mut a, theme, &view("Tekken", "XInput", false, &h)).unwrap();
        let mut b = FrameBuffer::new();
        let v = View { pressed: 0, turbo: 0, unsaved: false, led: Led::Off, ..view("Tekken", "XInput", false, &h) };
        draw_zen(&mut b, theme, &v).unwrap();
        assert_eq!(lit(&a), lit(&b));
        // The pending mode changes the icon.
        let mut c = FrameBuffer::new();
        draw_zen(&mut c, theme, &view("Tekken", "XInput", true, &h)).unwrap();
        assert_ne!(lit(&a), lit(&c));
    }
}
