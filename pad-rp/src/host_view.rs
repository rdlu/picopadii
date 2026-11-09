//! The host port as the screen shows it (M6 part 3 step 2b, owner
//! 2026-11-08; design §6.8.9): the snapshot's [`HostView`], the sidebar
//! mark ([`mark`]), the banners ([`banner`]) and the texts of the menu's
//! Controller pages.
//!
//! Core 1's host task writes the view into the snapshot each 50 ms when
//! it changes (`host_port.rs`); the screen (core 1 too) reads it each
//! frame. The default build has no host port: the view stays
//! [`HostView::NONE`], so no mark and no banner show.
//!
//! **The mark** (owner, 2026-11-08): no device, none; a device that is not
//! a controller, `USB`; a controller that links, the word of the setting,
//! blinking ([`BLINK_MS`]); a controller that streams, the word and its
//! battery: `Pad` (`added` off: the controller is ready), `Pad+` (merge),
//! `RLY` (the relay runs); a handshake that stopped, `Pad!`.
//!
//! **The banners**: "<product> linked" when a controller starts to
//! stream, "Controller lost" when it stops, "Relay on" and "Relay off"
//! when the relay starts or stops in this boot. A relay that stops with a
//! restart shows no banner: the pad comes back in its own mode.
//!
//! Pure: no hardware types. The host tests include this file.

use crate::relay::HostState;
use core::fmt::Write as _;
use heapless::String;
use pad_config::Added;
use pad_identity::switch_pro::button;
use pad_screen::{HostKind, HostMark, Live};

/// The product string's bytes in the view (the Switch host reads at most
/// 32).
pub const PRODUCT_LEN: usize = 32;
/// The mark's blink while a controller links: lit, then dark, each this
/// long.
pub const BLINK_MS: u64 = 500;

/// The host port for the screen (the snapshot's `host`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HostView {
    pub state: HostState,
    product: [u8; PRODUCT_LEN],
    product_len: u8,
    /// The controller's battery: 0 (empty) to 8 (full); bit 0 charging.
    pub battery: Option<u8>,
    /// The controller's full reports a second.
    pub rate: u16,
    /// The controller's firmware, major then minor.
    pub firmware: Option<[u8; 2]>,
    /// The global `added`.
    pub added: Added,
    /// The relay runs: `added` is relay and the pad is a Switch Pro.
    pub relay: bool,
    /// The relay has a fresh report (else it sends neutral reports).
    pub fresh: bool,
    /// The last full report of a streaming controller, for the live view.
    pub live: Option<Live>,
}

impl HostView {
    pub const NONE: Self = Self {
        state: HostState::None,
        product: [0; PRODUCT_LEN],
        product_len: 0,
        battery: None,
        rate: 0,
        firmware: None,
        added: Added::Off,
        relay: false,
        fresh: false,
        live: None,
    };

    /// The view with the product string `p`: printable ASCII kept, any
    /// other byte as `?`, at most [`PRODUCT_LEN`] bytes.
    #[cfg_attr(not(feature = "host-port"), allow(dead_code, reason = "the host task writes the view"))]
    pub fn with_product(mut self, p: &[u8]) -> Self {
        let n = p.len().min(PRODUCT_LEN);
        for (o, b) in self.product.iter_mut().zip(&p[..n]) {
            *o = if b.is_ascii_graphic() || *b == b' ' { *b } else { b'?' };
        }
        // At most 32.
        self.product_len = n as u8;
        self
    }

    /// The product string ("" before it is read).
    pub fn product(&self) -> &str {
        core::str::from_utf8(&self.product[..usize::from(self.product_len)]).unwrap_or("").trim_end()
    }
}

/// The Switch Pro's buttons in the live view's row, left to right: the
/// left hand's (ZL, L, minus, the D-pad, the left stick's click, capture),
/// then the right hand's (home, the right stick's click, plus, Y, X, B, A,
/// R, ZR).
pub const ROW: [u32; 18] = [
    button::ZL,
    button::L,
    button::MINUS,
    button::UP,
    button::LEFT,
    button::DOWN,
    button::RIGHT,
    button::LSTICK,
    button::CAPTURE,
    button::HOME,
    button::RSTICK,
    button::PLUS,
    button::Y,
    button::X,
    button::B,
    button::A,
    button::R,
    button::ZR,
];
/// The row's length, for pad-screen.
pub const ROW_LEN: u8 = ROW.len() as u8;

/// The live view of a full report: the Switch buttons in [`ROW`]'s order,
/// the calibrated sticks (-32767 to 32767) as -128 to 127, the gyro's
/// size (the sum of the three axes' sizes, raw, / 128, at most 255).
#[cfg_attr(not(feature = "host-port"), allow(dead_code, reason = "the host task writes the view"))]
pub fn live_of(buttons: u32, sticks: [i16; 4], gyro: [i16; 3]) -> Live {
    let mut row = 0u32;
    for (i, b) in ROW.iter().enumerate() {
        if buttons & b != 0 {
            row |= 1 << i;
        }
    }
    // An i16 shifted by 8 fits an i8.
    let sticks = sticks.map(|s| (s >> 8) as i8);
    let size: u32 = gyro.iter().map(|g| g.unsigned_abs() as u32).sum();
    // At most 255 after the `min`.
    Live { sticks, buttons: row, gyro: (size >> 7).min(255) as u8 }
}

/// The battery's cells, 0 to 4, from the level 0 to 8 (bit 0, charging,
/// does not count): full 4, medium 3, low 2, critical 1, empty 0.
pub const fn battery_cells(level: u8) -> u8 {
    let l = if level > 8 { 8 } else { level };
    (l & !1) / 2
}

/// The mark's word for a controller: the relay, the merge, or ready.
const fn kind_of(v: &HostView) -> HostKind {
    if v.relay {
        return HostKind::Relay;
    }
    match v.added {
        Added::Merge => HostKind::Merge,
        Added::Off | Added::Relay => HostKind::Ready,
    }
}

/// The sidebar mark of `v` at `now_ms` (the blink's time).
pub fn mark(v: &HostView, now_ms: u64) -> Option<HostMark> {
    let lit = true;
    match v.state {
        HostState::None => None,
        HostState::Device => Some(HostMark { kind: HostKind::Usb, battery: None, lit }),
        HostState::Linking => {
            Some(HostMark { kind: kind_of(v), battery: None, lit: (now_ms / BLINK_MS).is_multiple_of(2) })
        }
        HostState::Streaming => Some(HostMark { kind: kind_of(v), battery: v.battery.map(battery_cells), lit }),
        HostState::Stopped => Some(HostMark { kind: HostKind::Stopped, battery: None, lit }),
    }
}

/// A banner of the host port (the screen shows it as a layer's message,
/// [`crate::layer::MESSAGE_MS`] long).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HostBanner {
    /// A controller streams: "<product> linked".
    Linked,
    /// It stopped streaming: "Controller lost".
    Lost,
    RelayOn,
    RelayOff,
}

impl HostBanner {
    /// The title and the value; `product` for [`HostBanner::Linked`]
    /// ("Controller" when it is empty). The screen cuts a long title to
    /// fit (`pad_screen::banner_title`).
    pub fn text(self, product: &str) -> (&str, &'static str) {
        match self {
            HostBanner::Linked if product.is_empty() => (CONTROLLER, "linked"),
            HostBanner::Linked => (product, "linked"),
            HostBanner::Lost => (CONTROLLER, "lost"),
            HostBanner::RelayOn => ("Relay", "on"),
            HostBanner::RelayOff => ("Relay", "off"),
        }
    }
}

/// The word for a controller with no product string.
pub const CONTROLLER: &str = "Controller";

/// The banner that the change from `before` to `now` shows, if any: the
/// relay first (both can change in one step; the link shows its own
/// banner a moment later).
pub fn banner(before: &HostView, now: &HostView) -> Option<HostBanner> {
    let streams = |v: &HostView| v.state == HostState::Streaming;
    if before.relay != now.relay {
        Some(if now.relay { HostBanner::RelayOn } else { HostBanner::RelayOff })
    } else if streams(now) && !streams(before) {
        Some(HostBanner::Linked)
    } else if streams(before) && !streams(now) {
        Some(HostBanner::Lost)
    } else {
        None
    }
}

/// The screen's banners of the host port: the view of the last frame and
/// the banner that shows, for `show_ms` from its change.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Banners {
    show_ms: u64,
    before: HostView,
    shown: Option<(HostBanner, u64)>,
}

impl Banners {
    pub const fn new(show_ms: u64) -> Self {
        Self { show_ms, before: HostView::NONE, shown: None }
    }

    /// One frame at `now_ms` with the view `now`: the banner to draw (a
    /// new change shows over the one before).
    pub fn frame(&mut self, now: &HostView, now_ms: u64) -> Option<HostBanner> {
        if let Some(b) = banner(&self.before, now) {
            self.shown = Some((b, now_ms.saturating_add(self.show_ms)));
        }
        self.before = *now;
        match self.shown {
            Some((b, until)) if now_ms < until => Some(b),
            Some(_) | None => {
                self.shown = None;
                None
            }
        }
    }
}

/// The values of the global `added` in the Mode page's order (pad-screen's
/// `menu::controller::MODE_VALUES`).
pub const MODES: [Added; 3] = [Added::Off, Added::Merge, Added::Relay];

/// The Mode page's word for a setting.
pub const fn mode_label(a: Added) -> &'static str {
    match a {
        Added::Off => "Off",
        Added::Merge => "Merge",
        Added::Relay => "Relay",
    }
}

/// The Device page's state.
pub const fn state_text(s: HostState) -> &'static str {
    match s {
        HostState::None => "None",
        HostState::Device => "Not a controller",
        HostState::Linking => "Linking",
        HostState::Streaming => "Linked",
        HostState::Stopped => "Stopped",
    }
}

/// The Device page's battery: `Charging`, else the level's word.
pub const fn battery_text(level: Option<u8>) -> &'static str {
    match level {
        None => "-",
        Some(l) if l & 1 == 1 => "Charging",
        Some(l) => match battery_cells(l) {
            4 => "Full",
            3 => "Medium",
            2 => "Low",
            1 => "Critical",
            _ => "Empty",
        },
    }
}

/// The Device page's firmware: `3.72`, `-`.
pub fn firmware_text(f: Option<[u8; 2]>) -> String<8> {
    let mut t = String::new();
    match f {
        Some([major, minor]) => {
            let _ = write!(t, "{major}.{minor:02}");
        }
        None => {
            let _ = t.push('-');
        }
    }
    t
}

/// A report rate: `83/s`.
pub fn report_rate_text(rate: u16) -> String<8> {
    let mut t = String::new();
    let _ = write!(t, "{rate}/s");
    t
}
