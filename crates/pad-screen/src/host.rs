//! The added controller on the host port (owner, 2026-11-08; design
//! §6.8.9): the sidebar mark, the live view of its input, and the relay
//! screen.
//!
//! - **The mark** ([`HostMark`]): one row of the sidebar while a device is
//!   on the port. A word ([`HostKind::text`]: `USB`, `Pad`, `Pad+`, `RLY`,
//!   `Pad!`) and the battery (0 to 4 cells) of a controller that streams.
//!   The caller blinks it while the controller links ([`HostMark::lit`]).
//!   In the icon sidebar the row has the gamepad with a link
//!   ([`crate::icons::PAD_LINK`]) before the word.
//! - **The live view** ([`draw_live`]): two circles with a dot for the
//!   sticks, a mark for each button (filled while pressed), one bar for
//!   the gyro's size. The relay screen and the menu's Test page draw it.
//! - **The relay screen** ([`MainScreen::draw_relay`], owner 2026-11-09):
//!   the bar `RELAY`; the relayed controller's live view, large, in the
//!   main part, with the product under it; a narrow status column on the
//!   right with the link, the battery and the report rate. No key map:
//!   the pad's keys are not in the report.
//!
//! The caller gives plain values: no controller type is known here.

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, PrimitiveStyle, Rectangle};

use crate::buffer::Canvas;
use crate::font::Font;
use crate::icons::{self, BATTERY_H, BATTERY_W, PAD_LINK_BAR};
use crate::screen::{MainScreen, Title, draw_bar_lead};
use crate::system::font_for;
use crate::{HEIGHT, WIDTH};

/// What the host port's mark says (owner, 2026-11-08).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostKind {
    /// A device that is not a controller (a keyboard): `USB`.
    Usb,
    /// A controller, with the added controller off: `Pad`.
    Ready,
    /// A controller, merged with the pad's keys: `Pad+`.
    Merge,
    /// A controller, relayed alone to the host: `RLY`.
    Relay,
    /// The handshake stopped (no reply, a gate): `Pad!`.
    Stopped,
}

impl HostKind {
    pub const ALL: [HostKind; 5] =
        [HostKind::Usb, HostKind::Ready, HostKind::Merge, HostKind::Relay, HostKind::Stopped];

    /// The mark's word.
    pub const fn text(self) -> &'static str {
        match self {
            HostKind::Usb => "USB",
            HostKind::Ready => "Pad",
            HostKind::Merge => "Pad+",
            HostKind::Relay => "RLY",
            HostKind::Stopped => "Pad!",
        }
    }
}

/// The host port's row of the sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostMark {
    pub kind: HostKind,
    /// The controller's battery, 0 to 4 cells; `None`: not shown.
    pub battery: Option<u8>,
    /// `false`: the blink's dark half (the controller links): the row is
    /// blank.
    pub lit: bool,
}

/// The gap between the mark's word and the battery.
pub const MARK_GAP: i32 = 2;

/// The width of `m` in `font`: the word, and the battery if it has one.
pub fn mark_width(font: &Font, m: &HostMark) -> i32 {
    font.width(m.kind.text()) + m.battery.map_or(0, |_| MARK_GAP + BATTERY_W)
}

/// Draws the mark's word from `x` on `baseline`, then the battery when it
/// fits before `right` (exclusive), centred on the capitals. Nothing in
/// the blink's dark half.
pub(crate) fn draw_mark_text<D: Canvas>(
    target: &mut D,
    font: &Font,
    m: &HostMark,
    x: i32,
    baseline: i32,
    right: i32,
) -> Result<(), D::Error> {
    if !m.lit {
        return Ok(());
    }
    let end = font.draw(target, m.kind.text(), Point::new(x, baseline), BinaryColor::On)?;
    if let Some(cells) = m.battery {
        let at = end + MARK_GAP;
        if at + BATTERY_W <= right {
            draw_battery_on_caps(target, font, cells, at, baseline, BinaryColor::On)?;
        }
    }
    Ok(())
}

/// The battery at `x`, centred on the capitals of `font` on `baseline`.
fn draw_battery_on_caps<D: Canvas>(
    target: &mut D,
    font: &Font,
    cells: u8,
    x: i32,
    baseline: i32,
    color: BinaryColor,
) -> Result<(), D::Error> {
    let bottom = baseline - 1 - (font.cap_height() - BATTERY_H).max(0) / 2;
    icons::draw_battery(target, cells, Point::new(x, bottom), color)
}

/// The longest start of `text` (on a character's boundary) that is at
/// most `width` wide in `font`: a product name cut to fit.
pub fn cut_to<'a>(font: &Font, text: &'a str, width: i32) -> &'a str {
    let mut w = 0;
    for (i, c) in text.char_indices() {
        w += font.glyph(c).glyph.advance as i32;
        if w > width {
            return &text[..i];
        }
    }
    text
}

// --- the live view -----------------------------------------------------------

/// The controller's input for the live view: plain values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Live {
    /// Left X, left Y, right X, right Y: -128 to 127, up and right
    /// positive.
    pub sticks: [i8; 4],
    /// Bit `i`: button `i` of the row is pressed (the caller's order).
    pub buttons: u32,
    /// The gyro's size: 0 (still) to 255 (a fast turn or more).
    pub gyro: u8,
}

/// The buttons of the row: at most 32 (the mask's bits).
pub const MAX_BUTTONS: u8 = 32;
/// A button's cell: a 2 × 2 mark and a gap.
const CELL: i32 = 3;
/// The gyro bar's height: the frame and two rows of fill.
const GYRO_H: i32 = 4;
/// The gap between the parts of the view.
const PART_GAP: i32 = 2;
/// The gap between the two circles.
const PAIR_GAP: i32 = 3;
/// The circles are at most this wide (they look best small), and at
/// least this wide to read.
const MAX_D: i32 = 25;
pub const MIN_D: i32 = 9;

/// Where the parts of the live view go in an area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveLayout {
    /// The circles' diameter (odd: a centre pixel) and the left circle's
    /// top left.
    pub d: i32,
    pub left: Point,
    /// The buttons: in rows of `per_row`, the first row's top left.
    pub per_row: i32,
    pub rows: i32,
    pub buttons: Point,
    /// The gyro bar.
    pub gyro: Rectangle,
    /// Every part is in the area, and the circles are at least [`MIN_D`].
    pub fits: bool,
}

/// The live view's layout in `area` for `count` buttons: the circles side
/// by side, the buttons under them, then the gyro bar, centred.
pub fn live_layout(area: Rectangle, count: u8) -> LiveLayout {
    layout_with(area, count, MAX_D)
}

/// [`live_layout`] with circles of at most `max_d`.
fn layout_with(area: Rectangle, count: u8, max_d: i32) -> LiveLayout {
    let (w, h) = (area.size.width as i32, area.size.height as i32);
    let n = i32::from(count.clamp(1, MAX_BUTTONS));
    let per_row = ((w + 1) / CELL).clamp(1, n);
    let rows = (n + per_row - 1) / per_row;
    let buttons_h = rows * CELL - 1;
    let mut d = ((w - PAIR_GAP) / 2).min(h - buttons_h - GYRO_H - 2 * PART_GAP).min(max_d);
    if d % 2 == 0 {
        d -= 1;
    }
    let pair_w = 2 * d + PAIR_GAP;
    let total = d + PART_GAP + buttons_h + PART_GAP + GYRO_H;
    let top = area.top_left.y + (h - total).max(0) / 2;
    let left = Point::new(area.top_left.x + (w - pair_w) / 2, top);
    let row_w = per_row * CELL - 1;
    let buttons = Point::new(area.top_left.x + (w - row_w) / 2, top + d + PART_GAP);
    let bar_w = pair_w.min(w);
    let gyro = Rectangle::new(
        Point::new(area.top_left.x + (w - bar_w) / 2, buttons.y + buttons_h + PART_GAP),
        Size::new(bar_w.max(0) as u32, GYRO_H as u32),
    );
    let fits = d >= MIN_D && total <= h && pair_w <= w && row_w <= w;
    LiveLayout { d, left, per_row, rows, buttons, gyro, fits }
}

/// `(dx, dy)` moved in to the circle of radius `reach` (a stick in a
/// corner of its square: the dot stays in its ring).
fn in_circle(dx: i32, dy: i32, reach: i32) -> (i32, i32) {
    let (dx, dy) = (dx.clamp(-reach, reach), dy.clamp(-reach, reach));
    let len2 = dx * dx + dy * dy;
    if len2 <= reach * reach {
        return (dx, dy);
    }
    // The integer square root, rounded up, so the result is inside.
    let mut len = 0;
    while len * len < len2 {
        len += 1;
    }
    (dx * reach / len, dy * reach / len)
}

/// Draws the live view of `live` (`None`: no input yet, the dots and the
/// bar left out) with `count` buttons in `area`. Returns false if it does
/// not fit.
pub fn draw_live<D: Canvas>(target: &mut D, area: Rectangle, count: u8, live: Option<&Live>) -> Result<bool, D::Error> {
    draw_live_in(target, &live_layout(area, count), count, live)
}

/// Draws the live view on the layout `l`. Returns `l.fits`.
fn draw_live_in<D: Canvas>(target: &mut D, l: &LiveLayout, count: u8, live: Option<&Live>) -> Result<bool, D::Error> {
    let r = l.d / 2;
    for (i, x) in [l.left.x, l.left.x + l.d + PAIR_GAP].into_iter().enumerate() {
        Circle::new(Point::new(x, l.left.y), l.d as u32)
            .into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1))
            .draw(target)?;
        let Some(v) = live else { continue };
        // The dot stays inside the ring: its centre at most r - 2 out.
        let reach = (r - 2).max(0);
        let (dx, dy) =
            in_circle(i32::from(v.sticks[2 * i]) * reach / 127, -i32::from(v.sticks[2 * i + 1]) * reach / 127, reach);
        let c = Point::new(x + r + dx, l.left.y + r + dy);
        // A plus of five pixels.
        let dot = [c, c + Point::new(1, 0), c - Point::new(1, 0), c + Point::new(0, 1), c - Point::new(0, 1)];
        target.draw_iter(dot.into_iter().map(|p| Pixel(p, BinaryColor::On)))?;
    }
    let pressed = live.map_or(0, |v| v.buttons);
    for b in 0..i32::from(count.min(MAX_BUTTONS)) {
        let (row, col) = (b / l.per_row, b % l.per_row);
        let at = l.buttons + Point::new(col * CELL, row * CELL);
        if pressed >> b & 1 == 1 {
            Rectangle::new(at, Size::new(2, 2)).into_styled(PrimitiveStyle::with_fill(BinaryColor::On)).draw(target)?;
        } else {
            // A released button: one pixel, so the row's places show.
            Pixel(at + Point::new(0, 1), BinaryColor::On).draw(target)?;
        }
    }
    l.gyro.into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1)).draw(target)?;
    let inner = l.gyro.size.width as i32 - 2;
    let fill = live.map_or(0, |v| i32::from(v.gyro) * inner / 255);
    if fill > 0 {
        Rectangle::new(l.gyro.top_left + Point::new(1, 1), Size::new(fill as u32, (GYRO_H - 2) as u32))
            .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
            .draw(target)?;
    }
    Ok(l.fits)
}

// --- the relay screen --------------------------------------------------------

/// What the relay screen shows.
#[derive(Clone, Copy, Debug)]
pub struct RelayView<'a> {
    /// The controller's product string ("" before it is read).
    pub product: &'a str,
    /// The battery, 0 to 4 cells; `None`: not known.
    pub battery: Option<u8>,
    /// The report rate, as the caller writes it (`83/s`).
    pub rate: &'a str,
    /// The input; `None`: no fresh report.
    pub live: Option<Live>,
    /// The buttons of the live view's row.
    pub count: u8,
    /// The unsaved icon after the title, as on the main screen.
    pub unsaved: bool,
}

/// The relay screen's bar title.
pub const RELAY: &str = "RELAY";
/// The product line's text with no product string.
pub const NO_PRODUCT: &str = "Controller";
/// The status column's link word: a fresh report comes.
pub const LINK_LIVE: &str = "Live";
/// The status column's link word: no fresh report.
pub const LINK_WAIT: &str = "Wait";
/// The status column's width, right of its rule (owner, 2026-11-09: a
/// narrow column).
pub const STATUS_W: i32 = 27;
/// The status column's text with no battery level.
const NO_BATTERY: &str = "-";
/// The widest report rate that the column's font is picked for. The
/// font is the same for every value, so it never changes while the rate
/// changes. A wider rate is cut.
const RATE_SAMPLE: &str = "999/s";
/// The relay's circles are at most this wide: larger than the Test
/// page's, as the view has the main part.
const RELAY_MAX_D: i32 = 31;

impl MainScreen {
    /// The x of the status column's rule; the column is right of it.
    pub fn relay_rule_x(&self) -> i32 {
        WIDTH - STATUS_W - 1
    }

    /// The status column's font: the theme's small font if every value
    /// fits the column, else a narrower one (DOS, Commodore: Tiny8).
    pub fn relay_status_font(&self) -> &'static Font {
        font_for(&self.theme, &[LINK_LIVE, LINK_WAIT, RATE_SAMPLE, NO_BATTERY], STATUS_W - 2)
    }

    /// The product line's baseline: the screen's last text row.
    pub fn relay_product_baseline(&self) -> i32 {
        HEIGHT - 1 - i32::from(self.theme.small.descent)
    }

    /// The live view's area on the relay screen: the main part, left of
    /// the status column, between the bar and the product line.
    pub fn relay_area(&self) -> Rectangle {
        let small = self.theme.small;
        let top = self.layout.bar_h + 1;
        let product_top = self.relay_product_baseline() - i32::from(small.ascent) - 1;
        Rectangle::new(
            Point::new(1, top),
            Size::new((self.relay_rule_x() - 2).max(0) as u32, (product_top - top).max(0) as u32),
        )
    }

    /// The live view's layout on the relay screen.
    pub fn relay_live_layout(&self, count: u8) -> LiveLayout {
        layout_with(self.relay_area(), count, RELAY_MAX_D)
    }

    /// The relay screen (owner, 2026-11-09): the bar `RELAY`; the live
    /// view in the main part and the product under it; the status column
    /// on the right with the link (`Live` or `Wait`), the battery and the
    /// report rate. No key map. Returns false if a part does not fit.
    pub fn draw_relay<D: Canvas>(&self, target: &mut D, view: &RelayView) -> Result<bool, D::Error> {
        let l = &self.layout;
        target.clear(BinaryColor::Off)?;
        let title = Title::new(Some(&PAD_LINK_BAR), RELAY, view.unsaved);
        draw_bar_lead(target, &self.theme, (l.bar_h, l.bar_baseline), title)?;
        let live_fits = draw_live_in(target, &self.relay_live_layout(view.count), view.count, view.live.as_ref())?;
        // The product, under the live view, cut to the main part.
        let small = self.theme.small;
        let product = if view.product.is_empty() { NO_PRODUCT } else { view.product };
        let shown = cut_to(small, product, self.relay_rule_x() - 2);
        small.draw(target, shown, Point::new(1, self.relay_product_baseline()), BinaryColor::On)?;
        let status_fits = self.draw_relay_status(target, view)?;
        let bar_fits = self.theme.bar.width(RELAY) + 2 * PAD_LINK_BAR.max_w() + 8 <= WIDTH;
        Ok(live_fits && status_fits && bar_fits)
    }

    /// The status column: its rule, then three rows spread over its
    /// height: the link, the battery, the rate. Returns false if a row
    /// does not fit.
    fn draw_relay_status<D: Canvas>(&self, target: &mut D, view: &RelayView) -> Result<bool, D::Error> {
        let rule = self.relay_rule_x();
        let top = self.layout.bar_h + 1;
        let h = HEIGHT - top;
        Rectangle::new(Point::new(rule, top), Size::new(1, h.max(0) as u32))
            .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
            .draw(target)?;
        let font = self.relay_status_font();
        let cap = font.cap_height();
        let pitch = h / 3;
        let left = rule + 1;
        // Row `i`'s baseline: the capitals centred in the row.
        let baseline = |i: i32| top + i * pitch + (pitch + cap) / 2;
        let centred = |text: &str| left + (STATUS_W - font.width(text)).max(0) / 2;
        let link = if view.live.is_some() { LINK_LIVE } else { LINK_WAIT };
        font.draw(target, link, Point::new(centred(link), baseline(0)), BinaryColor::On)?;
        match view.battery {
            Some(cells) => {
                let x = left + (STATUS_W - BATTERY_W) / 2;
                draw_battery_on_caps(target, font, cells, x, baseline(1), BinaryColor::On)?;
            }
            None => {
                font.draw(target, NO_BATTERY, Point::new(centred(NO_BATTERY), baseline(1)), BinaryColor::On)?;
            }
        }
        let rate = cut_to(font, view.rate, STATUS_W - 2);
        font.draw(target, rate, Point::new(centred(rate), baseline(2)), BinaryColor::On)?;
        let line = i32::from(font.ascent) + i32::from(font.descent);
        Ok(pitch >= line && baseline(2) + i32::from(font.descent) < HEIGHT)
    }
}

#[cfg(test)]
mod tests;
