//! The menu's Controller pages (owner, 2026-11-08; design §6.8.9): the
//! Device page ([`draw_info_page`]: read-only rows, `label  value`) and
//! the Test page ([`draw_test_page`]: the live view of the added
//! controller). The Controller submenu is a [`super::draw_titled_menu_list`]
//! and its Mode page a [`super::draw_list_page`]. The submenu also holds
//! the merge's five settings of the profile (2026-11-13), each one changed
//! in its line.

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use super::{ICON_X, Part, VALUE_GAP, draw_footer, footer_font, footer_height, rows};
use crate::buffer::Canvas;
use crate::font::Font;
use crate::host::{Live, PadShape, cut_to, draw_live};
use crate::screen::{Title, draw_title_bar, title_bar_h};
use crate::system::{LABEL_INK, fonts};
use crate::themes::Theme;
use crate::{HEIGHT, WIDTH};

/// The Controller submenu's lines and the titles of their pages.
pub const MODE: &str = "Mode";
pub const DEVICE: &str = "Device";
pub const TEST: &str = "Test";
/// The merge's lines (2026-11-13): the profile's settings.
pub const BUTTONS: &str = "Buttons";
pub const STICKS: &str = "Sticks";
pub const DEAD_ZONE: &str = "Dead zone";
pub const GYRO: &str = "Gyro";
pub const RUMBLE: &str = "Rumble";
/// The Sticks line's values, in the order of the profile's `added_sticks`.
pub const STICKS_VALUES: [&str; 3] = ["Off", "On", "Swap"];
/// The values of the On/Off lines.
pub const ON: &str = "On";
pub const OFF: &str = "Off";
/// The widest value of the Dead zone line.
pub const DEAD_ZONE_SAMPLE: &str = "50%";
/// The Mode page's values, in the order of the global `added`.
pub const MODE_VALUES: [&str; 3] = ["Off", "Merge", "Relay"];

/// The Device page's labels.
pub const PRODUCT: &str = "Product";
pub const STATE: &str = "State";
pub const BATTERY: &str = "Battery";
pub const FIRMWARE: &str = "Firmware";
pub const RATE_LABEL: &str = "Rate";
/// A value that the page's font must fit next to every label: a longer
/// one (a product string) is cut, so the font is the same for every
/// controller.
pub const INFO_SAMPLE: &str = "Pro Controller";

/// One row of an information page.
#[derive(Clone, Copy, Debug)]
pub struct InfoRow<'a> {
    pub label: &'a str,
    pub value: &'a str,
}

/// The font of an information page with `rows`: the first in which every
/// label fits with [`INFO_SAMPLE`] after it.
pub fn info_font(theme: &Theme, rows: &[InfoRow]) -> &'static Font {
    let fits = |f: &Font| rows.iter().all(|r| row_fits(f, r.label, INFO_SAMPLE));
    fonts(theme).find(|f| fits(f)).unwrap_or(theme.small)
}

fn row_fits(f: &Font, label: &str, value: &str) -> bool {
    ICON_X + f.width(label) + VALUE_GAP + f.width(value) <= WIDTH - ICON_X
}

/// An information page (the Device page): the bar with `title`, one row
/// for each of `rows` (the label at the left, the value at the right, cut
/// when it is too long), no frame (nothing to select), and `footer` at
/// the bottom. Returns false if it does not fit (a cut value fits).
pub fn draw_info_page<D: Canvas>(
    target: &mut D,
    theme: &Theme,
    title: Title,
    list: &[InfoRow],
    footer: &[Part],
) -> Result<bool, D::Error> {
    target.clear(BinaryColor::Off)?;
    let bar_h = title_bar_h(theme);
    draw_title_bar(target, theme, title)?;
    let font = info_font(theme, list);
    let (up, down) = font.ink(LABEL_INK);
    let bottom = HEIGHT - footer_height(theme, footer);
    let r = rows(bar_h, bottom, list.len(), up + down);
    let right = WIDTH - ICON_X;
    for (i, row) in list.iter().enumerate() {
        let baseline = r.first + i as i32 * r.pitch + up;
        let end = font.draw(target, row.label, Point::new(ICON_X, baseline), BinaryColor::On)?;
        let value = cut_to(font, row.value, right - end - VALUE_GAP);
        font.draw(target, value, Point::new(right - font.width(value), baseline), BinaryColor::On)?;
    }
    let wide = list.iter().all(|row| row_fits(font, row.label, INFO_SAMPLE));
    let footer_fits = draw_footer(target, footer_font(theme, footer), footer)?;
    Ok(wide && r.fits && footer_fits)
}

/// The area of the Test page's live view in `theme` with `footer`.
pub fn test_area(theme: &Theme, footer: &[Part]) -> Rectangle {
    let top = title_bar_h(theme) + 1;
    let bottom = HEIGHT - footer_height(theme, footer);
    Rectangle::new(Point::new(0, top), Size::new(WIDTH as u32, (bottom - top).max(0) as u32))
}

/// The Test page: the bar with `title`, the live view of `live` for a
/// controller of `shape` (`None`: no input), and `footer` at the bottom
/// (`A rumble · Back`). Returns false if it does not fit.
pub fn draw_test_page<D: Canvas>(
    target: &mut D,
    theme: &Theme,
    title: Title,
    shape: PadShape,
    live: Option<&Live>,
    footer: &[Part],
) -> Result<bool, D::Error> {
    target.clear(BinaryColor::Off)?;
    draw_title_bar(target, theme, title)?;
    let live_fits = draw_live(target, test_area(theme, footer), shape, live)?;
    let footer_fits = draw_footer(target, footer_font(theme, footer), footer)?;
    Ok(live_fits && footer_fits)
}
