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
//! - **The relay screen** ([`MainScreen::draw_relay`]): the main screen's
//!   key map dim (dotted outlines: the pad's keys are not in the report),
//!   the bar `RELAY` with the battery at its right end, the live view in
//!   the sidebar's place, and the product and the report rate on the
//!   bottom line.
//!
//! The caller gives plain values: no controller type is known here.

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, PrimitiveStyle, Rectangle};

use crate::buffer::{Canvas, hline};
use crate::font::Font;
use crate::icons::{self, BATTERY_H, BATTERY_W, PAD_LINK_BAR};
use crate::keys::KeyState;
use crate::screen::{KeyLook, MainScreen, Title, draw_bar_lead};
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
    let (w, h) = (area.size.width as i32, area.size.height as i32);
    let n = i32::from(count.clamp(1, MAX_BUTTONS));
    let per_row = ((w + 1) / CELL).clamp(1, n);
    let rows = (n + per_row - 1) / per_row;
    let buttons_h = rows * CELL - 1;
    let mut d = ((w - PAIR_GAP) / 2).min(h - buttons_h - GYRO_H - 2 * PART_GAP).min(MAX_D);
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
    let l = live_layout(area, count);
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
/// The bottom line's text with no product string.
pub const NO_PRODUCT: &str = "Controller";

impl MainScreen {
    /// The live view's area on the relay screen: the sidebar's place,
    /// between the bar and the bottom line.
    pub fn relay_area(&self) -> Rectangle {
        let l = &self.layout;
        Rectangle::new(
            Point::new(l.sidebar_x, l.bar_h + 1),
            Size::new((WIDTH - l.sidebar_x).max(0) as u32, (l.hist_top - l.bar_h - 1).max(0) as u32),
        )
    }

    /// The relay screen (owner, 2026-11-08): the bar `RELAY` and the
    /// battery, the key map dim (the pad's keys are not in the report),
    /// the live view where the sidebar was, the product and the rate on
    /// the bottom line. Returns false if a part does not fit.
    pub fn draw_relay<D: Canvas>(&self, target: &mut D, view: &RelayView) -> Result<bool, D::Error> {
        let l = &self.layout;
        target.clear(BinaryColor::Off)?;
        let title = Title::new(Some(&PAD_LINK_BAR), RELAY, view.unsaved);
        draw_bar_lead(target, &self.theme, (l.bar_h, l.bar_baseline), title)?;
        if let Some(cells) = view.battery {
            let color = if self.theme.inverted_bar { BinaryColor::Off } else { BinaryColor::On };
            draw_battery_on_caps(target, self.theme.bar, cells, WIDTH - 2 - BATTERY_W, l.bar_baseline, color)?;
        }
        // The keys, released, then every other pixel cleared: a dotted
        // outline. The keys keep a gap, so a key's box holds only it.
        let set = l.shapes.set();
        for (i, k) in self.model.keys.iter().enumerate().take(crate::MAX_KEYS).filter(|&(i, _)| l.drawn >> i & 1 == 1) {
            let look = KeyLook::of(set, &l.pills, i, k);
            let c = l.centres[i];
            look.draw(target, c, KeyState { pressed: false, turbo: false })?;
            let (rx, ry) = look.reach();
            let dots = (-ry..=ry)
                .flat_map(|y| (-rx..=rx).map(move |x| (x, y)))
                .filter(|&(x, y)| (c.x + x + c.y + y) % 2 == 0)
                .map(|(x, y)| Pixel(c + Point::new(x, y), BinaryColor::Off));
            target.draw_iter(dots)?;
        }
        let live_fits = draw_live(target, self.relay_area(), view.count, view.live.as_ref())?;
        // The bottom line: the rule, the product left, the rate right.
        hline(target, 0, WIDTH - 1, l.hist_top, BinaryColor::On)?;
        let small = self.theme.small;
        let rate_w = small.width(view.rate);
        let product = if view.product.is_empty() { NO_PRODUCT } else { view.product };
        let room = WIDTH - 2 - rate_w - 4;
        let shown = cut_to(small, product, room);
        small.draw(target, shown, Point::new(1, l.hist_baseline), BinaryColor::On)?;
        small.draw(target, view.rate, Point::new(WIDTH - 1 - rate_w, l.hist_baseline), BinaryColor::On)?;
        let bar_fits = self.theme.bar.width(RELAY) + 2 * PAD_LINK_BAR.max_w() + BATTERY_W + 12 <= WIDTH;
        Ok(live_fits && bar_fits && l.hist_baseline < HEIGHT)
    }
}

#[cfg(test)]
mod tests;
