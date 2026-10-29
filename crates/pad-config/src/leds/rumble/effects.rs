//! The rumble effects, the solid colours and field 16 (owner,
//! 2026-10-29): see the notes of [`super`].

use super::{BlinkBy, DEFAULT_RUMBLE_COLOUR};
use crate::error::{ConfigError, ErrorKind};
use crate::leds::{Rgb, check_rgb};
use crate::section::SectionId;
use minicbor::{Decode, Encode};

/// The parameters that a rumble effect uses ([`RumbleEffect::params`]):
/// bit flags, so a host shows only the rows that matter. The rumble
/// strength (the host's rumble level) drives every effect but Off.
pub mod params {
    /// The effect uses the colour (part 1 or 2). With no own colour
    /// ([`super::RumbleEffect::own_colour`]), "no colour" is a choice too.
    pub const COLOUR: u8 = 1 << 0;
    /// The effect uses the blink's `BlinkBy` (part 3).
    pub const BLINK_BY: u8 = 1 << 1;
    /// The effect uses the profile's `rumble_speed` (field 15).
    pub const SPEED: u8 = 1 << 2;
}

/// A rumble effect: what the lights do under rumble. An open code
/// (field 16, part 0): the record keeps a code that this firmware does
/// not know, and the lights play [`RumbleEffect::Blink`] for it. A code
/// is never used again or renumbered.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum RumbleEffect {
    /// The lights ignore rumble.
    #[n(0)]
    Off,
    /// The lights go darker as the rumble gets stronger, to off at full
    /// rumble.
    #[n(1)]
    Dim,
    /// The lights go toward the colour as the rumble gets stronger.
    #[n(2)]
    Colour,
    /// The lights blink: the other half is dark, or the colour when the
    /// profile names one. The strength changes the rate and the depth
    /// (`BlinkBy`).
    #[n(3)]
    Blink,
    /// The lights blink between full and dim, in their own colours.
    #[n(4)]
    BlinkDim,
    /// The rainbow, fast, in the lights' colours.
    #[n(5)]
    FastRainbow,
    /// The chase, fast, in the lights' colours.
    #[n(6)]
    FastChase,
    /// The fast ripple (rings from the keys in turn) and a shake across
    /// the rows. The strength makes the shake deeper.
    #[n(7)]
    Earthquake,
    /// Dark keys with short random flashes of the colour (white when the
    /// profile names none). The strength gives more flashes.
    #[n(8)]
    Lightning,
    /// A flicker from the bottom row up, in reds and oranges. The
    /// strength makes it hotter and taller. Its own palette.
    #[n(9)]
    Fire,
    /// Pale blue and white, with drips down the keys. The strength makes
    /// it melt faster. Its own palette.
    #[n(10)]
    GlacierMelt,
}

impl RumbleEffect {
    pub const ALL: [RumbleEffect; 11] = [
        Self::Off,
        Self::Dim,
        Self::Colour,
        Self::Blink,
        Self::BlinkDim,
        Self::FastRainbow,
        Self::FastChase,
        Self::Earthquake,
        Self::Lightning,
        Self::Fire,
        Self::GlacierMelt,
    ];

    /// What an unknown code plays, and what "not set" is.
    pub const DEFAULT: Self = Self::Blink;

    /// The wire code.
    pub const fn code(self) -> u8 {
        match self {
            Self::Off => 0,
            Self::Dim => 1,
            Self::Colour => 2,
            Self::Blink => 3,
            Self::BlinkDim => 4,
            Self::FastRainbow => 5,
            Self::FastChase => 6,
            Self::Earthquake => 7,
            Self::Lightning => 8,
            Self::Fire => 9,
            Self::GlacierMelt => 10,
        }
    }

    /// The effect of a code; `None` for a code this firmware does not
    /// know.
    pub const fn from_code(code: u8) -> Option<Self> {
        let mut i = 0;
        while i < Self::ALL.len() {
            if Self::ALL[i].code() == code {
                return Some(Self::ALL[i]);
            }
            i += 1;
        }
        None
    }

    /// The name in the menu and in the pad's choice list (16 bytes or
    /// fewer).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Dim => "Dim",
            Self::Colour => "Colour",
            Self::Blink => "Blink",
            Self::BlinkDim => "Blink dim",
            Self::FastRainbow => "Fast rainbow",
            Self::FastChase => "Fast chase",
            Self::Earthquake => "Earthquake",
            Self::Lightning => "Lightning",
            Self::Fire => "Fire",
            Self::GlacierMelt => "Glacier melt",
        }
    }

    /// The stable key (kebab-case): the string of a host's profile file
    /// and of padctl. A key never changes once it is out; the name can.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Dim => "dim",
            Self::Colour => "colour",
            Self::Blink => "blink",
            Self::BlinkDim => "blink-dim",
            Self::FastRainbow => "fast-rainbow",
            Self::FastChase => "fast-chase",
            Self::Earthquake => "earthquake",
            Self::Lightning => "lightning",
            Self::Fire => "fire",
            Self::GlacierMelt => "glacier-melt",
        }
    }

    /// The effect of a [`RumbleEffect::key`].
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|e| e.key() == key)
    }

    /// The parameters it uses ([`params`]).
    pub const fn params(self) -> u8 {
        use params::{BLINK_BY, COLOUR, SPEED};
        match self {
            Self::Off | Self::Dim => 0,
            Self::Colour => COLOUR,
            Self::Blink => COLOUR | BLINK_BY | SPEED,
            Self::BlinkDim => BLINK_BY | SPEED,
            Self::FastRainbow | Self::FastChase | Self::Earthquake | Self::Fire | Self::GlacierMelt => SPEED,
            Self::Lightning => COLOUR | SPEED,
        }
    }

    /// It uses the colour.
    pub const fn uses_colour(self) -> bool {
        self.params() & params::COLOUR != 0
    }

    /// It uses `BlinkBy`.
    pub const fn uses_blink_by(self) -> bool {
        self.params() & params::BLINK_BY != 0
    }

    /// The colour when the profile names none ([`RumbleColour::Own`]):
    /// teal for Colour, white for Lightning. `None`: no colour (Blink's
    /// other half is dark), or the effect has no colour.
    pub const fn own_colour(self) -> Option<SolidColour> {
        match self {
            Self::Colour => Some(SolidColour::Teal),
            Self::Lightning => Some(SolidColour::White),
            Self::Off
            | Self::Dim
            | Self::Blink
            | Self::BlinkDim
            | Self::FastRainbow
            | Self::FastChase
            | Self::Earthquake
            | Self::Fire
            | Self::GlacierMelt => None,
        }
    }

    /// It moves the lights by itself: the frames come fast (8 ms) while
    /// the rumble lasts.
    pub const fn moves(self) -> bool {
        match self {
            Self::Off | Self::Dim | Self::Colour => false,
            Self::Blink
            | Self::BlinkDim
            | Self::FastRainbow
            | Self::FastChase
            | Self::Earthquake
            | Self::Lightning
            | Self::Fire
            | Self::GlacierMelt => true,
        }
    }
}

/// A solid colour of the rumble (owner, 2026-10-29: solid colours, not
/// the console colour sets). An open code (field 16, part 1): an unknown
/// code is kept and shows [`DEFAULT_RUMBLE_COLOUR`]. A code is never
/// used again or renumbered.
///
/// The values are for WS2812 LEDs at about 15–67 % brightness: their
/// green and blue look stronger than their red, so the warm colours have
/// little green, and white is a little warm.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum SolidColour {
    #[n(0)]
    Teal,
    #[n(1)]
    White,
    #[n(2)]
    Red,
    #[n(3)]
    Orange,
    #[n(4)]
    Yellow,
    #[n(5)]
    Green,
    #[n(6)]
    Cyan,
    #[n(7)]
    Blue,
    #[n(8)]
    Indigo,
    #[n(9)]
    Purple,
    #[n(10)]
    Pink,
}

impl SolidColour {
    pub const ALL: [SolidColour; 11] = [
        Self::Teal,
        Self::White,
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Cyan,
        Self::Blue,
        Self::Indigo,
        Self::Purple,
        Self::Pink,
    ];

    pub const fn code(self) -> u8 {
        match self {
            Self::Teal => 0,
            Self::White => 1,
            Self::Red => 2,
            Self::Orange => 3,
            Self::Yellow => 4,
            Self::Green => 5,
            Self::Cyan => 6,
            Self::Blue => 7,
            Self::Indigo => 8,
            Self::Purple => 9,
            Self::Pink => 10,
        }
    }

    /// The colour of a code; `None` for a code this firmware does not
    /// know.
    pub const fn from_code(code: u8) -> Option<Self> {
        let mut i = 0;
        while i < Self::ALL.len() {
            if Self::ALL[i].code() == code {
                return Some(Self::ALL[i]);
            }
            i += 1;
        }
        None
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Teal => "Teal",
            Self::White => "White",
            Self::Red => "Red",
            Self::Orange => "Orange",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Cyan => "Cyan",
            Self::Blue => "Blue",
            Self::Indigo => "Indigo",
            Self::Purple => "Purple",
            Self::Pink => "Pink",
        }
    }

    /// The stable key (kebab-case), as [`RumbleEffect::key`].
    pub const fn key(self) -> &'static str {
        match self {
            Self::Teal => "teal",
            Self::White => "white",
            Self::Red => "red",
            Self::Orange => "orange",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Cyan => "cyan",
            Self::Blue => "blue",
            Self::Indigo => "indigo",
            Self::Purple => "purple",
            Self::Pink => "pink",
        }
    }

    /// The colour of a [`SolidColour::key`].
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.key() == key)
    }

    /// The colour at full scale (the brightness scales it).
    pub const fn rgb(self) -> Rgb {
        match self {
            Self::Teal => DEFAULT_RUMBLE_COLOUR,
            Self::White => Rgb(0xFF_F0E0),
            Self::Red => Rgb(0xFF_0000),
            Self::Orange => Rgb(0xFF_3800),
            Self::Yellow => Rgb(0xFF_9800),
            Self::Green => Rgb(0x10_FF20),
            Self::Cyan => Rgb(0x00_D0FF),
            Self::Blue => Rgb(0x00_20FF),
            Self::Indigo => Rgb(0x38_00FF),
            Self::Purple => Rgb(0x90_00FF),
            Self::Pink => Rgb(0xFF_1870),
        }
    }
}

/// The colour of a rumble effect, resolved.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RumbleColour {
    /// Not set: the effect's own ([`RumbleEffect::own_colour`]): teal
    /// for Colour, white for Lightning, none for Blink.
    Own,
    /// A solid colour by its code ([`SolidColour`]); an unknown code is
    /// kept.
    Solid(u8),
    /// An exact colour, `0xRRGGBB` (a host's colour picker).
    Exact(Rgb),
}

impl RumbleColour {
    /// `rgb` as a solid colour when it is one exactly, else exact.
    pub const fn of_rgb(rgb: Rgb) -> Self {
        let mut i = 0;
        while i < SolidColour::ALL.len() {
            if SolidColour::ALL[i].rgb().0 == rgb.0 {
                return Self::Solid(SolidColour::ALL[i].code());
            }
            i += 1;
        }
        Self::Exact(rgb)
    }
}

/// The profile's field 16 `rumble` on the wire: a map with numbered
/// parts, each optional. A reader skips a part it does not know.
///
/// - 0 `effect`: a [`RumbleEffect`] code. Not set: Blink.
/// - 1 `colour`: a [`SolidColour`] code.
/// - 2 `rgb`: an exact colour, `0xRRGGBB`. It wins over part 1. Neither
///   set: the effect's own colour.
/// - 3 `blink_by`: a [`BlinkBy`] code, for the blinks. Not set (or an
///   unknown code): Both.
///
/// A write sets only the parts that differ from "not set", and never
/// both 1 and 2: one encoding for each value, so the profile hash is
/// stable.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct RumbleRecord {
    #[n(0)]
    pub effect: Option<u8>,
    #[n(1)]
    pub colour: Option<u8>,
    #[n(2)]
    pub rgb: Option<Rgb>,
    #[n(3)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub blink_by: Option<BlinkBy>,
}

/// What a profile's lights do under rumble, resolved (field 16). The
/// codes are kept as they came, known or not.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rumble {
    /// A [`RumbleEffect`] code.
    pub effect: u8,
    pub colour: RumbleColour,
    /// For the blinks only.
    pub blink_by: BlinkBy,
}

impl Rumble {
    /// Not set: Blink with no colour (the other half dark), the strength
    /// changing the rate and the depth (owner, round 18: "blink off").
    pub const DEFAULT: Self = Self::of(RumbleEffect::DEFAULT);

    /// `effect` with its own colour and `Both`.
    pub const fn of(effect: RumbleEffect) -> Self {
        Self { effect: effect.code(), colour: RumbleColour::Own, blink_by: BlinkBy::Both }
    }

    /// The effect, if this firmware knows its code.
    pub const fn known(self) -> Option<RumbleEffect> {
        RumbleEffect::from_code(self.effect)
    }

    /// The effect that plays: Blink for an unknown code.
    pub const fn plays(self) -> RumbleEffect {
        match self.known() {
            Some(e) => e,
            None => RumbleEffect::DEFAULT,
        }
    }

    /// The colour that the playing effect shows: the profile's, else the
    /// effect's own; `None` for no colour (Blink's dark half). An
    /// unknown solid code shows the default teal.
    pub const fn rgb(self) -> Option<Rgb> {
        match self.colour {
            RumbleColour::Own => match self.plays().own_colour() {
                Some(c) => Some(c.rgb()),
                None => None,
            },
            RumbleColour::Solid(code) => match SolidColour::from_code(code) {
                Some(c) => Some(c.rgb()),
                None => Some(DEFAULT_RUMBLE_COLOUR),
            },
            RumbleColour::Exact(c) => Some(c),
        }
    }

    /// The part-by-part record: only what differs from "not set".
    pub const fn to_record(self) -> RumbleRecord {
        let (colour, rgb) = match self.colour {
            RumbleColour::Own => (None, None),
            RumbleColour::Solid(c) => (Some(c), None),
            RumbleColour::Exact(c) => (None, Some(c)),
        };
        RumbleRecord {
            effect: if self.effect == Self::DEFAULT.effect { None } else { Some(self.effect) },
            colour,
            rgb,
            blink_by: match self.blink_by {
                BlinkBy::Both => None,
                BlinkBy::Rate | BlinkBy::Depth => Some(self.blink_by),
            },
        }
    }

    /// The codes are known to this firmware: a write over the channel
    /// with an unknown effect or colour code is refused, with the part's
    /// path (`rumble.effect`, `rumble.colour`).
    pub fn check_codes(self, section: SectionId) -> Result<(), ConfigError> {
        if self.known().is_none() {
            return Err(ConfigError::new(section, "rumble.effect", ErrorKind::UnknownCode));
        }
        if let RumbleColour::Solid(c) = self.colour
            && SolidColour::from_code(c).is_none()
        {
            return Err(ConfigError::new(section, "rumble.colour", ErrorKind::UnknownCode));
        }
        Ok(())
    }
}

impl Default for Rumble {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl RumbleRecord {
    /// The value: each part not set takes its default. Refuses an RGB
    /// over 24 bits. Unknown codes are kept ([`Rumble::check_codes`]
    /// refuses them on a write).
    pub fn resolve(&self, section: SectionId, field: &'static str) -> Result<Rumble, ConfigError> {
        let colour = match (self.rgb, self.colour) {
            (Some(c), _) => RumbleColour::Exact(check_rgb(c, section, field)?),
            (None, Some(code)) => RumbleColour::Solid(code),
            (None, None) => RumbleColour::Own,
        };
        Ok(Rumble {
            effect: self.effect.unwrap_or(Rumble::DEFAULT.effect),
            colour,
            blink_by: self.blink_by.unwrap_or_default(),
        })
    }
}
