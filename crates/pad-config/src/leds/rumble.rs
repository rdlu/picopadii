//! Rumble as light (M3 part E; the blinks from round 18, owner
//! 2026-10-28): what a profile's lights do while the host asks for
//! rumble. The rumble level comes from the input mode; the modes with no
//! rumble (HID, keyboard) never set it.

use super::{ColourSet, LedEffect, Rgb, check_rgb};
use crate::error::{ConfigError, ErrorKind};
use crate::section::SectionId;
use minicbor::{Decode, Encode};

/// The colour of [`RumbleLeds::Colour`] and [`RumbleLeds::BlinkColour`]
/// that a host offers first: a soft teal (owner, 2026-10-28). Not red:
/// saturated red hurts the eyes. Not indigo: it is near the idle blue of
/// the default colours.
pub const DEFAULT_RUMBLE_COLOUR: Rgb = Rgb(0x40_C0B0);

/// The blink rate, in blinks per second (one blink: one on half and one
/// off half): the rumble strength moves it from the lowest (a weak
/// rumble) to the highest (full rumble). Twelve, not more: a faster
/// flash is near the rates that can trouble the eyes.
pub const MIN_BLINK_RATE: u8 = 4;
pub const MAX_BLINK_RATE: u8 = 12;
/// The rate when the strength changes the depth only.
pub const FIXED_BLINK_RATE: u8 = 8;
/// The blink depth (how far the off half goes, of 255): the rumble
/// strength moves it from the lowest to 255. The rate-only blink always
/// goes the full depth.
pub const MIN_BLINK_DEPTH: u8 = 96;
/// The speed of a [`RumbleLeds::Fast`] effect, in percent.
pub const FAST_EFFECT_SPEED: u8 = 100;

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
    /// The depth; the rate is [`FIXED_BLINK_RATE`].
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
}

/// What a profile's lights do under rumble. CBOR: `[0]` off, `[1]` dim,
/// `[2, rgb]` colour, `[3, by]` blink off, `[4, by]` blink dim,
/// `[5, by, rgb]` blink to a colour, `[6, by, set]` blink to a colour
/// set, `[7, effect]` a fast effect. Every part is required (one
/// encoding for each value, so the profile hash is stable). An unknown
/// code reads as "not set". Not set: [`RumbleLeds::DEFAULT`], blink off
/// (owner, 2026-10-28; `Dim` before, which is now written as `[1]`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(flat)]
pub enum RumbleLeds {
    /// The lights ignore rumble.
    #[n(0)]
    Off,
    /// The LEDs go darker as the rumble gets stronger, to off at full
    /// rumble.
    #[n(1)]
    Dim,
    /// The LEDs go to this colour, its strength from the rumble level.
    #[n(2)]
    Colour(#[n(0)] Rgb),
    /// The LEDs blink on and off.
    #[n(3)]
    BlinkOff(#[n(0)] BlinkBy),
    /// The LEDs blink between full and dim, in the same colours.
    #[n(4)]
    BlinkDim(#[n(0)] BlinkBy),
    /// The LEDs blink between their colours and this colour.
    #[n(5)]
    BlinkColour(#[n(0)] BlinkBy, #[n(1)] Rgb),
    /// The LEDs blink between their colours and a colour set's (by the
    /// logical button of each key).
    #[n(6)]
    BlinkSet(#[n(0)] BlinkBy, #[n(1)] ColourSet),
    /// Another effect, fast ([`FAST_EFFECT_SPEED`]), while the rumble
    /// lasts: `Rainbow`, `Chase` or `Ripple`, in the lights' colours.
    /// Then the normal lights come back.
    #[n(7)]
    Fast(#[n(0)] LedEffect),
}

impl RumbleLeds {
    /// Not set: blink off, the strength changing the rate and the depth.
    pub const DEFAULT: Self = Self::BlinkOff(BlinkBy::Both);

    /// The name in a menu and in gamepadii.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Dim => "Dim",
            Self::Colour(_) => "Colour",
            Self::BlinkOff(_) => "Blink off",
            Self::BlinkDim(_) => "Blink dim",
            Self::BlinkColour(..) => "Blink colour",
            Self::BlinkSet(..) => "Blink set",
            Self::Fast(_) => "Fast effect",
        }
    }

    /// The blink's [`BlinkBy`], for the blinks.
    pub const fn blink(self) -> Option<BlinkBy> {
        match self {
            Self::BlinkOff(b) | Self::BlinkDim(b) | Self::BlinkColour(b, _) | Self::BlinkSet(b, _) => Some(b),
            Self::Off | Self::Dim | Self::Colour(_) | Self::Fast(_) => None,
        }
    }

    /// Refuses a colour over 24 bits and a fast effect that does not
    /// move by itself (`Pressed`, `Static`).
    pub(crate) fn check(self, section: SectionId, field: &'static str) -> Result<Self, ConfigError> {
        match self {
            Self::Off | Self::Dim | Self::BlinkOff(_) | Self::BlinkDim(_) | Self::BlinkSet(..) => Ok(self),
            Self::Colour(c) => check_rgb(c, section, field).map(Self::Colour),
            Self::BlinkColour(b, c) => check_rgb(c, section, field).map(|c| Self::BlinkColour(b, c)),
            Self::Fast(LedEffect::Rainbow | LedEffect::Chase | LedEffect::Ripple) => Ok(self),
            Self::Fast(LedEffect::Pressed | LedEffect::Static) => {
                let (min, max) = (u32::from(LedEffect::Rainbow.code()), u32::from(LedEffect::Ripple.code()));
                Err(ConfigError::new(section, field, ErrorKind::OutOfRange { min, max }))
            }
        }
    }
}

impl Default for RumbleLeds {
    fn default() -> Self {
        Self::DEFAULT
    }
}
