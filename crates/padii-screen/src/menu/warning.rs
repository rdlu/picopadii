//! The warning hold page of the menu (design §6.8.3): the factory reset's
//! confirmation (owner, 2026-11-05: "Yes, with a hold to confirm"). The
//! lines say what the hold erases, then the hold bar fills while Start is
//! held, as on the BOOTSEL page ([`super::draw_hold_page`]).

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;

use super::{MARGIN, PROGRESS_H, Part, draw_footer, draw_progress, footer_font, footer_height};
use crate::buffer::Canvas;
use crate::font::Font;
use crate::screen::{Title, draw_title_bar, title_bar_h};
use crate::system::{LABEL_INK, fonts};
use crate::themes::Theme;
use crate::{HEIGHT, WIDTH};

/// The factory reset page's lines: what the reset erases (owner,
/// 2026-11-05: say it plainly before the hold). The reset formats the
/// whole storage: the profiles and their names, the game screen's
/// images (2026-11-06), the global settings, the LED presets, the game
/// slot (a reset with no hand-off) and the secrets (the XSM3 keys).
pub const RESET_LINES: [&str; 3] = ["Erases profiles, images,", "the settings, presets,", "game slot, XSM3 keys"];

/// The gap between the lines and the hold bar.
const BAR_GAP: i32 = 3;

/// The height of `n` lines in `font`: each line its capitals and
/// descenders, 1 px apart.
fn lines_height(font: &Font, n: usize) -> i32 {
    let (up, down) = font.ink(LABEL_INK);
    let n = i32::try_from(n).unwrap_or(i32::MAX);
    n.saturating_mul(up + down + 1).saturating_sub(1)
}

/// The first font of the theme in which every line fits across and all
/// of them fit above the bar; the last one tried if none does.
fn lines_font(theme: &Theme, lines: &[&str], room: i32) -> &'static Font {
    let max = WIDTH - 2 * MARGIN;
    let mut last = theme.small;
    for f in fonts(theme) {
        last = f;
        if lines.iter().all(|l| f.width(l) <= max) && lines_height(f, lines.len()) <= room {
            return f;
        }
    }
    last
}

/// A hold page with a warning: the bar with `title`, `lines` centred in
/// one font (the theme's small font when they fit, else the narrow one),
/// a bar under them, filled to `progress` percent (`None`: empty), and
/// `footer` at the bottom. Returns false if it does not fit.
pub fn draw_warning_hold_page<D: Canvas>(
    target: &mut D,
    theme: &Theme,
    title: Title,
    lines: &[&str],
    progress: Option<u8>,
    footer: &[Part],
) -> Result<bool, D::Error> {
    target.clear(BinaryColor::Off)?;
    let bar_h = title_bar_h(theme);
    draw_title_bar(target, theme, title)?;
    let bottom = HEIGHT - footer_height(theme, footer);
    // The room between the title bar (and 1 px under it) and the bottom
    // line, less the hold bar and its gap.
    let room = bottom - bar_h - 1 - BAR_GAP - PROGRESS_H;
    let font = lines_font(theme, lines, room);
    let (up, down) = font.ink(LABEL_INK);
    let height = lines_height(font, lines.len());
    let y = bar_h + 1 + (room - height).max(0) / 2;
    let mut wide = true;
    let mut top = y;
    for line in lines {
        let w = font.width(line);
        wide &= MARGIN + w <= WIDTH - MARGIN;
        font.draw(target, line, Point::new((WIDTH - w) / 2, top + up), BinaryColor::On)?;
        top += up + down + 1;
    }
    draw_progress(target, y + height + BAR_GAP, progress)?;
    let footer_fits = draw_footer(target, footer_font(theme, footer), footer)?;
    Ok(wide && height <= room && footer_fits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::FrameBuffer;
    use crate::icons::WARN_BAR;
    use crate::menu::tests::{assert_bar_ends_at, assert_footer, each_theme};

    /// The footer of the factory reset page, as the pad draws it.
    const FOOTER: [Part; 3] = [Part::Text("Hold Start 5 s "), Part::Dot, Part::Text(" Back")];

    /// The factory reset page fits in every theme, both bars, at each
    /// step of the hold: every line across, all lines and the hold bar
    /// between the title bar and the bottom line.
    #[test]
    fn the_reset_page_fits_in_every_theme() {
        for theme in each_theme() {
            for progress in [None, Some(0), Some(50), Some(100)] {
                let mut fb = FrameBuffer::new();
                let who = std::format!("{} {} {progress:?}", theme.id, theme.inverted_bar);
                let t = Title::new(Some(&WARN_BAR), "Factory reset", false);
                let ok = draw_warning_hold_page(&mut fb, &theme, t, &RESET_LINES, progress, &FOOTER);
                assert!(ok.unwrap(), "{who}");
                assert_footer(&fb, footer_height(&theme, &FOOTER), &who);
                assert_bar_ends_at(&fb, theme.inverted_bar, title_bar_h(&theme), &who);
            }
        }
    }

    /// The bar fills with the hold: more lit pixels at 100 % than at 0 %.
    #[test]
    fn the_hold_bar_fills() {
        let theme = each_theme().next().unwrap();
        let lit = |p| {
            let mut fb = FrameBuffer::new();
            let t = Title::new(None, "Factory reset", false);
            draw_warning_hold_page(&mut fb, &theme, t, &RESET_LINES, p, &FOOTER).unwrap();
            (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y))).filter(|&(x, y)| fb.get(x, y)).count()
        };
        assert_eq!(lit(None), lit(Some(0)));
        assert!(lit(Some(100)) > lit(Some(50)) && lit(Some(50)) > lit(Some(0)));
    }
}
