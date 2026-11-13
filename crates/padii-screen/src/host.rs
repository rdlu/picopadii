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
//! - **The live view** ([`draw_live`], owner 2026-11-09): the controller
//!   drawn in its real layout ([`PadShape`]): the shoulders at the top
//!   corners, the D-pad and the face buttons as diamonds, the sticks as
//!   circles with a dot, the small buttons and the gyro bar in the
//!   middle. A pressed button is filled. The relay screen and the menu's
//!   Test page draw it.
//! - **The relay screen** ([`MainScreen::draw_relay`], owner 2026-11-09):
//!   the bar `RELAY`; the relayed controller's live view, large, in the
//!   main part, with the product under it; a narrow status column on the
//!   right with the link, the battery and the report rate. No key map:
//!   the pad's keys are not in the report. A note ([`RelayView::note`],
//!   2026-11-12) goes in the product's place: the capture's mark
//!   (`REC 123`), or [`WAIT_FOR_LINK`] or [`PRESS_A_BUTTON`] for a device
//!   that does not answer yet.
//!
//! The caller gives plain values and the shape: no controller type is
//! known here.

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};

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

mod live;
pub use live::{Live, LiveLayout, MIN_D, PadButton, PadPart, PadShape};

/// The places of the live view are at most this wide: larger looks
/// empty.
const MAX_D: i32 = 25;

/// The live view's layout in `area` for a controller of `shape` (the
/// places do not depend on the shape).
pub fn live_layout(area: Rectangle, _shape: PadShape) -> LiveLayout {
    live::layout_with(area, MAX_D)
}

/// Draws the live view of `live` (`None`: no input yet, the dots left out
/// and the buttons released) for a controller of `shape` in `area`
/// (owner, 2026-11-09: the controller's real layout). Returns false if it
/// does not fit.
pub fn draw_live<D: Canvas>(
    target: &mut D,
    area: Rectangle,
    shape: PadShape,
    live: Option<&Live>,
) -> Result<bool, D::Error> {
    live::draw_on(target, &live_layout(area, shape), shape, live)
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
    /// Where the controller's parts are.
    pub shape: PadShape,
    /// The unsaved icon after the title, as on the main screen.
    pub unsaved: bool,
    /// A line in the product's place (2026-11-12): the capture's mark
    /// while a capture runs (`REC 123`, `REC saved 123`), else the state
    /// of a device that does not answer yet ([`WAIT_FOR_LINK`],
    /// [`PRESS_A_BUTTON`]). At most as wide as [`NOTE_SAMPLES`] in every
    /// font; a wider note is cut. `None`: the product.
    pub note: Option<&'a str>,
}

/// The note for a device that takes no command yet (2026-11-12): the
/// 8BitDo USB Adapter 2 waits for its controller's link (a sync). The
/// menu's Device page shows it too.
pub const WAIT_FOR_LINK: &str = "Wait for link";
/// The note for a device that does not answer its enumeration
/// (2026-11-12): a Pro Controller that sleeps until a button press. The
/// menu's Device page shows it too.
pub const PRESS_A_BUTTON: &str = "Press a button";
/// The widest notes that the note's font is picked for: the capture's
/// widest mark (its entry count has at most 5 digits) and the two states.
/// The font is the same for every note, so it never changes while the
/// count changes.
pub const NOTE_SAMPLES: [&str; 3] = ["REC saved 99999", WAIT_FOR_LINK, PRESS_A_BUTTON];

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

    /// The note's font (2026-11-12): the theme's small font if every
    /// sample of [`NOTE_SAMPLES`] fits the main part's width, else a
    /// narrower one (DOS, Commodore: Tiny8).
    pub fn relay_note_font(&self) -> &'static Font {
        font_for(&self.theme, &NOTE_SAMPLES, self.relay_rule_x() - 2)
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
    pub fn relay_live_layout(&self, shape: PadShape) -> LiveLayout {
        live_layout(self.relay_area(), shape)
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
        let live_fits = live::draw_on(target, &self.relay_live_layout(view.shape), view.shape, view.live.as_ref())?;
        // The product (or the note), under the live view, cut to the main
        // part.
        let (font, line) = match view.note {
            Some(note) => (self.relay_note_font(), note),
            None if view.product.is_empty() => (self.theme.small, NO_PRODUCT),
            None => (self.theme.small, view.product),
        };
        let shown = cut_to(font, line, self.relay_rule_x() - 2);
        font.draw(target, shown, Point::new(1, self.relay_product_baseline()), BinaryColor::On)?;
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
