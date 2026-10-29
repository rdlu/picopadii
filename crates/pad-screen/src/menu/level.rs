//! The level pages of the menu (design §6.8.3): the LEDs page (round
//! 18) and the Rumble page (owner, 2026-10-29), value rows over a
//! [`Level`] row of ten cells; and the dim warning before a brightness
//! below 20 % (owner, 2026-10-29).

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};

use super::{
    BRIGHTNESS, CELL_H, CELL_W, CELLS, ICON_X, Part, VALUE_GAP, ValueRow, cap, draw_footer, draw_frame, draw_on_caps,
    draw_value, footer_font, footer_height, value_row_fits,
};
use crate::font::Font;
use crate::icons;
use crate::screen::{Title, draw_title_bar, title_bar_h};
use crate::system::{LABEL_INK, fonts};
use crate::themes::Theme;
use crate::{HEIGHT, WIDTH};

/// Every brightness text that has the dim warning before it (pad-rp's
/// `layer::dim_warning`: 1 % to 19 %; a level from the PC can be any of
/// them): the LEDs page's font fits each one with the mark.
pub const DIM_TEXTS: [&str; 19] = [
    "1%", "2%", "3%", "4%", "5%", "6%", "7%", "8%", "9%", "10%", "11%", "12%", "13%", "14%", "15%", "16%", "17%",
    "18%", "19%",
];

/// The Rumble page's labels (owner, 2026-10-29).
pub const STYLE: &str = "Style";
pub const BLINK_BY: &str = "Blink by";
pub const SPEED: &str = "Speed";

/// The last row of a level page: `label` and `text` over ten cells,
/// `cells` of them lit; the dim warning ([`icons::WARN_BAR`]) before the
/// text when `warn`. The page's font fits `label` with each of `widest`
/// and with the mark and each of `warned`, so it does not change with
/// Left/Right (N15).
#[derive(Clone, Copy, Debug)]
pub struct Level<'a> {
    pub label: &'a str,
    pub text: &'a str,
    pub cells: u8,
    pub warn: bool,
    pub widest: &'a [&'a str],
    pub warned: &'a [&'a str],
}

impl<'a> Level<'a> {
    /// The LEDs page's brightness row: `60%`, `off`; the warning at 1 %
    /// to 19 % ([`DIM_TEXTS`]).
    pub fn brightness(text: &'a str, cells: u8, warn: bool) -> Self {
        Self { label: BRIGHTNESS, text, cells, warn, widest: &["100%", "off"], warned: &DIM_TEXTS }
    }

    /// The Rumble page's speed row: `50`.
    pub fn speed(text: &'a str, cells: u8) -> Self {
        Self { label: SPEED, text, cells, warn: false, widest: &["100"], warned: &[] }
    }
}

/// The width of a level text with the warning mark (in `font`'s size)
/// before it, or without.
fn level_width(font: &Font, text: &str, warn: bool) -> i32 {
    let mark = if warn { icons::WARN_BAR.for_cap(cap(font)).w + 2 } else { 0 };
    mark + font.width(text)
}

/// The LEDs page (round 18: the effect and the colours are two rows) and
/// the Rumble page (owner, 2026-10-29: the style and the blink): the
/// bar, then `values` as `label ◀ value ▶` rows (`Effect ◀ Pressed ▶`,
/// `Colours ◀ Lavender ▶`), then the [`Level`] row (`Brightness 60%`
/// over ten cells; `Speed 50`); the row at `selected` (the level is
/// `values.len()`) framed; `footer` at the bottom. The font is the first
/// in which every row fits with every one of its choices, and all the
/// rows fit under the bar, so it stays the same while Left/Right change
/// a value (round 9, N15). Returns false if it does not fit.
pub fn draw_level_page<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    theme: &Theme,
    title: Title,
    selected: usize,
    values: &[ValueRow],
    level: &Level,
    footer: &[Part],
) -> Result<bool, D::Error> {
    target.clear(BinaryColor::Off)?;
    let bar_h = title_bar_h(theme);
    draw_title_bar(target, theme, title)?;
    let right = WIDTH - ICON_X;
    let bottom = HEIGHT - footer_height(theme, footer);
    // The value rows' frames (content + 4 each) 1 px apart, then the
    // level row's: its line, a gap and the cells.
    let total = |c: i32| values.len() as i32 * (c + 5) + c + 2 + CELL_H + 4;
    let level_fits = |f: &Font, text: &str, warn: bool| {
        ICON_X + f.width(level.label) + VALUE_GAP + level_width(f, text, warn) <= right
    };
    let wide = |f: &Font| {
        values
            .iter()
            .all(|r| value_row_fits(f, r.label, r.value) && r.choices.iter().all(|v| value_row_fits(f, r.label, v)))
            && level.widest.iter().all(|t| level_fits(f, t, false))
            && level.warned.iter().all(|t| level_fits(f, t, true))
            && level_fits(f, level.text, level.warn)
    };
    let tall = |f: &Font| {
        let (up, down) = f.ink(LABEL_INK);
        bar_h + total(up + down) <= bottom
    };
    let font = fonts(theme).find(|f| wide(f) && tall(f)).unwrap_or(theme.small);
    let (up, down) = font.ink(LABEL_INK);
    let c = up + down;
    let first = bar_h + (bottom - bar_h - total(c)).max(0) / 2 + 2;
    let pitch = c + 5;
    for (i, row) in values.iter().enumerate() {
        let y = first + i as i32 * pitch;
        font.draw(target, row.label, Point::new(ICON_X, y + up), BinaryColor::On)?;
        draw_value(target, font, font, None, row.value, right, y + up)?;
        if i == selected {
            draw_frame(target, y, c, WIDTH)?;
        }
    }
    let last = first + values.len() as i32 * pitch;
    font.draw(target, level.label, Point::new(ICON_X, last + up), BinaryColor::On)?;
    let x = right - font.width(level.text);
    font.draw(target, level.text, Point::new(x, last + up), BinaryColor::On)?;
    if level.warn {
        let m = icons::WARN_BAR.for_cap(cap(font));
        draw_on_caps(target, m, font, x - 2 - m.w, last + up)?;
    }
    let cells_x = (WIDTH - (CELLS * (CELL_W + 1) - 1)) / 2;
    let cells_y = last + c + 2;
    for i in 0..CELLS {
        let r =
            Rectangle::new(Point::new(cells_x + i * (CELL_W + 1), cells_y), Size::new(CELL_W as u32, CELL_H as u32));
        let style = if i < i32::from(level.cells) {
            PrimitiveStyle::with_fill(BinaryColor::On)
        } else {
            PrimitiveStyle::with_stroke(BinaryColor::On, 1)
        };
        r.into_styled(style).draw(target)?;
    }
    if selected == values.len() {
        draw_frame(target, last, c + 2 + CELL_H, WIDTH)?;
    }
    let footer_fits = draw_footer(target, footer_font(theme, footer), footer)?;
    Ok(wide(font) && tall(font) && footer_fits && selected <= values.len())
}
