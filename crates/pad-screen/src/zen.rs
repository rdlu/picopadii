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

use crate::buffer::StrBuf;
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
pub fn draw_zen<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    theme: &Theme,
    view: &View,
) -> Result<bool, D::Error> {
    target.clear(BinaryColor::Off)?;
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
    let top = (HEIGHT - total) / 2;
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
    Ok(name_w <= max && w <= max && total <= HEIGHT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::FrameBuffer;
    use crate::history::History;
    use crate::screen::Led;
    use crate::themes::THEMES;
    use pad_core::{DpadMode, SocdMode};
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
