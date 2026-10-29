//! The rumble value from before the split of the effect and the colour
//! (profile field 12 `rumble_leds`, M3 part E to 2026-10-29). Read only:
//! it still decodes, and [`RumbleLeds::to_rumble`] maps it to the new
//! field 16 ([`Rumble`]) with the nearest look:
//!
//! | Old value | Effect | Colour | Blink by |
//! |---|---|---|---|
//! | `[0]` off | Off | own | Both |
//! | `[1]` dim | Dim | own | Both |
//! | `[2, rgb]` colour | Colour | that RGB (a solid colour when it is one exactly) | Both |
//! | `[3, by]` blink off | Blink | own (the off half is dark) | `by` |
//! | `[4, by]` blink dim | Blink dim | own | `by` |
//! | `[5, by, rgb]` blink colour | Blink | that RGB (as for colour) | `by` |
//! | `[6, by, set]` blink set | Blink | the set's solid colour ([`set_colour`]) | `by` |
//! | `[7, 2]` fast Rainbow | Fast rainbow | own | Both |
//! | `[7, 3]` fast Chase | Fast chase | own | Both |
//! | `[7, 4]` fast Ripple | Earthquake | own | Both |
//!
//! Field 16 wins over field 12. A write leaves field 12 out.

use super::{BlinkBy, Rumble, RumbleColour, RumbleEffect, SolidColour};
use crate::error::{ConfigError, ErrorKind};
use crate::leds::{ColourSet, LedEffect, Rgb, check_rgb};
use crate::section::SectionId;
use minicbor::{Decode, Encode};

/// The old rumble value. CBOR: `[0]` off, `[1]` dim, `[2, rgb]` colour,
/// `[3, by]` blink off, `[4, by]` blink dim, `[5, by, rgb]` blink to a
/// colour, `[6, by, set]` blink to a colour set, `[7, effect]` a fast
/// effect. Every part is required. An unknown code reads as "not set".
/// Read only since 2026-10-29: field 16 ([`Rumble`]) replaces it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(flat)]
pub enum RumbleLeds {
    /// The lights ignore rumble.
    #[n(0)]
    Off,
    /// The LEDs go darker as the rumble gets stronger.
    #[n(1)]
    Dim,
    /// The LEDs go to this colour.
    #[n(2)]
    Colour(#[n(0)] Rgb),
    /// The LEDs blink on and off.
    #[n(3)]
    BlinkOff(#[n(0)] BlinkBy),
    /// The LEDs blink between full and dim.
    #[n(4)]
    BlinkDim(#[n(0)] BlinkBy),
    /// The LEDs blink between their colours and this colour.
    #[n(5)]
    BlinkColour(#[n(0)] BlinkBy, #[n(1)] Rgb),
    /// The LEDs blink between their colours and a colour set's.
    #[n(6)]
    BlinkSet(#[n(0)] BlinkBy, #[n(1)] ColourSet),
    /// Another effect, fast: `Rainbow`, `Chase` or `Ripple`.
    #[n(7)]
    Fast(#[n(0)] LedEffect),
}

impl RumbleLeds {
    /// Not set before 2026-10-29: blink off, the strength changing the
    /// rate and the depth. It maps to [`Rumble::DEFAULT`].
    pub const DEFAULT: Self = Self::BlinkOff(BlinkBy::Both);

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

    /// The new field's value with the nearest look (the table above).
    pub const fn to_rumble(self) -> Rumble {
        let (effect, colour, blink_by) = match self {
            Self::Off => (RumbleEffect::Off, RumbleColour::Own, BlinkBy::Both),
            Self::Dim => (RumbleEffect::Dim, RumbleColour::Own, BlinkBy::Both),
            Self::Colour(c) => (RumbleEffect::Colour, RumbleColour::of_rgb(c), BlinkBy::Both),
            Self::BlinkOff(b) => (RumbleEffect::Blink, RumbleColour::Own, b),
            Self::BlinkDim(b) => (RumbleEffect::BlinkDim, RumbleColour::Own, b),
            Self::BlinkColour(b, c) => (RumbleEffect::Blink, RumbleColour::of_rgb(c), b),
            Self::BlinkSet(b, s) => (RumbleEffect::Blink, RumbleColour::Solid(set_colour(s).code()), b),
            Self::Fast(LedEffect::Rainbow) => (RumbleEffect::FastRainbow, RumbleColour::Own, BlinkBy::Both),
            Self::Fast(LedEffect::Chase) => (RumbleEffect::FastChase, RumbleColour::Own, BlinkBy::Both),
            // The fast ripple: the owner's "earthquake effect" (round 20).
            Self::Fast(LedEffect::Ripple) => (RumbleEffect::Earthquake, RumbleColour::Own, BlinkBy::Both),
            // `check` refuses these; the default look if one comes.
            Self::Fast(LedEffect::Pressed | LedEffect::Static) => {
                (RumbleEffect::Blink, RumbleColour::Own, BlinkBy::Both)
            }
        };
        Rumble { effect: effect.code(), colour, blink_by }
    }
}

/// The solid colour nearest to a colour set's main colour: an old
/// `[6, by, set]` value blinks to it. A full set gives its first face
/// colour or its body colour; a shell gives its colour.
pub const fn set_colour(set: ColourSet) -> SolidColour {
    match set {
        ColourSet::FourColours | ColourSet::Brick | ColourSet::ArcadeFour | ColourSet::RedTrio => SolidColour::Red,
        ColourSet::Symbols | ColourSet::DotMatrix | ColourSet::Jewels => SolidColour::Green,
        ColourSet::Lavender | ColourSet::Grape | ColourSet::ClearPurple | ColourSet::VioletSix => SolidColour::Purple,
        ColourSet::Glacier => SolidColour::Cyan,
        ColourSet::ClearPink | ColourSet::Pastels => SolidColour::Pink,
        ColourSet::Primary => SolidColour::Blue,
        ColourSet::BigGreen | ColourSet::Indigo => SolidColour::Indigo,
    }
}
