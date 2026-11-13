//! Rumble as light (M3 part E; the blinks from round 18; the effect and
//! the colour as two choices, owner 2026-10-29): what a profile's lights
//! do while the host asks for rumble. The rumble level comes from the
//! input mode; the modes with no rumble (HID, keyboard) never set it.
//!
//! **The profile's field 16 `rumble`** ([`RumbleRecord`]) is a small map
//! with numbered parts: the effect, the colour (a solid colour or an
//! exact RGB) and the blink's [`BlinkBy`]. A reader skips a part that it
//! does not know, so later parameters fit in.
//!
//! **Open codes.** The effect ([`RumbleEffect`]) and the solid colour
//! ([`SolidColour`]) are open `u8` codes: a later firmware adds codes, and
//! a code is never used again or given a new number. The pad lists the
//! codes it knows (padii-proto's `ListChoices`), so a host builds its menus
//! from the pad.
//!
//! **An unknown code.** [`ProfileRecord::resolve`](crate::ProfileRecord)
//! keeps it (a record saved by a newer firmware still loads after a
//! downgrade): the lights play Blink for an unknown effect and the
//! default teal for an unknown colour, and the code comes back after an
//! upgrade. A write over the channel with an unknown code is refused
//! ([`crate::Profile::check_codes`]).
//!
//! The old field 12 (`rumble_leds`, [`old`]) is read only.

mod effects;
pub mod old;

pub use effects::{Rumble, RumbleColour, RumbleEffect, RumbleRecord, SolidColour, params};

use crate::leds::Rgb;
use minicbor::{Decode, Encode};

/// The colour of the Colour effect when the profile names none, and the
/// first solid colour: a soft teal (owner, 2026-10-28). Not red:
/// saturated red hurts the eyes. Not indigo: it is near the idle blue of
/// the default colours.
pub const DEFAULT_RUMBLE_COLOUR: Rgb = Rgb(0x40_C0B0);

/// The rumble speed (a profile's `rumble_speed`, round 20, owner
/// 2026-10-28), in percent: the default and the maximum. It sets the
/// blink rate band ([`blink_rates`]) and the fast effect's speed
/// ([`fast_effect_speed`]).
pub const DEFAULT_RUMBLE_SPEED: u8 = 50;
pub const MAX_RUMBLE_SPEED: u8 = 100;

/// The blink rate band, in blinks per second (one blink: one on half and
/// one off half), at rumble speed 0 and at 100: (a weak rumble, full
/// rumble). The speed moves each end in a straight line between the
/// two. Speed 0 is the band before the speed setting (4 to 12).
///
/// Flashes of about 3 to 30 a second can trouble photosensitive eyes.
/// The owner chose faster blinks (round 20); a host shows this note next
/// to the setting.
pub const BLINK_RATES_AT_0: (u8, u8) = (4, 12);
pub const BLINK_RATES_AT_100: (u8, u8) = (10, 30);
/// The blink depth (how far the off half goes, of 255): the rumble
/// strength moves it from the lowest to 255. The rate-only blink always
/// goes the full depth.
pub const MIN_BLINK_DEPTH: u8 = 96;

/// `at0` to `at100` blinks a second at `speed` (0–100), in thousandths.
const fn rate_at(at0: u8, at100: u8, speed: u32) -> u32 {
    let (lo, hi) = (at0 as u32, at100 as u32);
    // 1000 × (hi − lo) × speed / 100: exact, no division.
    lo * 1000 + (hi - lo) * 10 * speed
}

/// The blink rates at rumble speed `speed`, in thousandths of a blink a
/// second: (at the weakest rumble, at full rumble). The strength moves
/// the rate between the two for [`BlinkBy::Both`] and [`BlinkBy::Rate`].
/// [`BlinkBy::Depth`] blinks at the middle of the band at every
/// strength. A speed over [`MAX_RUMBLE_SPEED`] counts as the maximum.
///
/// Speed 0: 4 to 12 (depth only 8). Speed 50, the default: 7 to 21
/// (depth only 14). Speed 100: 10 to 30 (depth only 20).
pub const fn blink_rates(by: BlinkBy, speed: u8) -> (u32, u32) {
    let s = if speed > MAX_RUMBLE_SPEED { MAX_RUMBLE_SPEED } else { speed } as u32;
    let lo = rate_at(BLINK_RATES_AT_0.0, BLINK_RATES_AT_100.0, s);
    let hi = rate_at(BLINK_RATES_AT_0.1, BLINK_RATES_AT_100.1, s);
    match by {
        BlinkBy::Both | BlinkBy::Rate => (lo, hi),
        BlinkBy::Depth => {
            let mid = (lo + hi) / 2;
            (mid, mid)
        }
    }
}

/// The effect speed of a fast effect (Fast rainbow, Fast chase, Earthquake) at rumble speed 0
/// and at 100, in percent of the normal effect speed scale. Over 100: a
/// fast effect can go faster than any normal effect (owner, round 20
/// R3). Speed 0 is the fixed speed before the setting.
pub const FAST_SPEED_AT_0: u8 = 100;
pub const FAST_SPEED_AT_100: u8 = 250;

/// The effect speed of a fast effect (Fast rainbow, Fast chase, Earthquake) at rumble speed
/// `speed`: 100 + 1.5 × the speed, so 100 (speed 0, as before the
/// setting) to 250 (speed 100, 2.5 times). The default (50) gives 175.
/// A speed over [`MAX_RUMBLE_SPEED`] counts as the maximum.
pub const fn fast_effect_speed(speed: u8) -> u8 {
    let s = if speed > MAX_RUMBLE_SPEED { MAX_RUMBLE_SPEED } else { speed };
    // 1.5 × s, rounded down: at most 100 + 100 + 50 = 250, so no
    // overflow. The span (FAST_SPEED_AT_100 − FAST_SPEED_AT_0) is 150.
    FAST_SPEED_AT_0 + s + s / 2
}

/// What the rumble strength changes in a blink. CBOR: the code.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum BlinkBy {
    /// The rate and the depth (owner, 2026-10-28: the default).
    #[default]
    #[n(0)]
    Both,
    /// The rate; the depth is full.
    #[n(1)]
    Rate,
    /// The depth; the rate is fixed, the middle of the speed's band
    /// ([`blink_rates`]).
    #[n(2)]
    Depth,
}

impl BlinkBy {
    pub const ALL: [BlinkBy; 3] = [Self::Both, Self::Rate, Self::Depth];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Both => "Both",
            Self::Rate => "Rate",
            Self::Depth => "Depth",
        }
    }

    /// The stable key ([`crate::keyed`]).
    pub const fn key(self) -> &'static str {
        match self {
            Self::Both => "both",
            Self::Rate => "rate",
            Self::Depth => "depth",
        }
    }

    /// The value of a [`Self::key`].
    pub fn from_key(key: &str) -> Option<Self> {
        <Self as crate::Keyed>::from_key(key)
    }
}
