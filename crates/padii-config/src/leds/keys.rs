//! A profile's own key colours (field 17, owner 2026-10-29): a colour
//! and a brightness step for each key, at rest and pressed. A game
//! profile (the RAM-only game slot) carries its colours in it, so it does
//! not need a stored preset.
//!
//! **On the wire** ([`KeyColours`]): a map with part 0, the default entry
//! (every key that is not listed), and part 1, a map from key ID to an
//! entry. An entry ([`KeyLed`]) is a map with four parts, each optional:
//! 0 the rest colour, 1 the rest brightness step, 2 the pressed colour, 3
//! the pressed brightness step. A colour is `0xRRGGBB`; `0x000000` is
//! "off" (the key is dark). A step is -3 to 3 ([`MAX_STEP`]).
//!
//! **Resolution**, for each key and each part: the key's entry, else the
//! default entry, else the profile's colours (field 14, or the global
//! fallback when field 14 is not set) with no step. So field 17 paints
//! over field 14; both can be set. The pressed colour falls back the
//! same way: the key's pressed part, the default entry's pressed part,
//! then the pressed look of the profile's colours (white for the default
//! colours, a preset's pressed colour, a clear shell's glow, or a tint of
//! the key's colour).
//!
//! **A brightness step** moves along the brightness ladder (padii-lights)
//! from the global brightness: +1 is the next step up. It stops at the
//! ladder's ends (the lowest step above 0, and 100), and a global
//! brightness of 0 stays off. The zen mode ignores the steps.
//!
//! The global "colours for every profile" (global field 16) hides field
//! 17 as it hides field 14 ([`key_colours`]).

use crate::MAX_KEY_COLOURS;
use crate::error::{ConfigError, ErrorKind};
use crate::keymap::KeyMap;
use crate::leds::{Rgb, check_rgb};
use crate::resolve::{Global, Profile, check_keys};
use crate::section::SectionId;
use core::fmt;
use minicbor::decode::{self, Decoder};
use minicbor::encode::{self, Encoder, Write};
use minicbor::{Decode, Encode};
use padii_boards::{KeyId, Model};

/// The largest brightness step, up or down.
pub const MAX_STEP: i8 = 3;

/// The colour "off": a dark key.
pub const OFF: Rgb = Rgb(0);

/// One key's colours and steps, or the default entry. Each part is
/// optional; a part that is not set falls back (see the module notes).
///
/// CBOR: a map, `{0: rest, 1: rest brightness, 2: pressed, 3: pressed
/// brightness}`, each part optional; a reader skips a part it does not
/// know. In RAM 9 bytes (a colour in 3 bytes, a bit for each part that
/// is set): the record, the resolved profile and the hand-off hold up to
/// 25 entries, and core 1 has several of them on its stack.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyLed {
    rest: [u8; 3],
    pressed: [u8; 3],
    rest_brightness: i8,
    pressed_brightness: i8,
    /// Which parts are set ([`bits`]), and a colour over 24 bits that
    /// came in a record (validation refuses it with its path).
    set: u8,
}

mod bits {
    pub const REST: u8 = 1 << 0;
    pub const REST_BRIGHTNESS: u8 = 1 << 1;
    pub const PRESSED: u8 = 1 << 2;
    pub const PRESSED_BRIGHTNESS: u8 = 1 << 3;
    pub const PARTS: u8 = REST | REST_BRIGHTNESS | PRESSED | PRESSED_BRIGHTNESS;
    pub const REST_TOO_LARGE: u8 = 1 << 4;
    pub const PRESSED_TOO_LARGE: u8 = 1 << 5;
}

/// What a colour over 24 bits reads as: a value that validation
/// refuses.
const TOO_LARGE: Rgb = Rgb(Rgb::MAX + 1);

/// A colour in 3 bytes, and the "too large" bit when it does not fit.
const fn pack(c: Rgb, too_large: u8) -> ([u8; 3], u8) {
    if c.is_valid() { ([c.r(), c.g(), c.b()], 0) } else { ([0; 3], too_large) }
}

const fn unpack(c: [u8; 3], set: u8, bit: u8, too_large: u8) -> Option<Rgb> {
    if set & too_large != 0 {
        Some(TOO_LARGE)
    } else if set & bit != 0 {
        Some(Rgb::new(c[0], c[1], c[2]))
    } else {
        None
    }
}

impl KeyLed {
    /// No part set.
    pub const NONE: Self = Self { rest: [0; 3], pressed: [0; 3], rest_brightness: 0, pressed_brightness: 0, set: 0 };

    /// An entry with these parts. A colour over 24 bits is kept as "too
    /// large": validation refuses it.
    pub const fn new(
        rest: Option<Rgb>,
        rest_brightness: Option<i8>,
        pressed: Option<Rgb>,
        pressed_brightness: Option<i8>,
    ) -> Self {
        Self::NONE
            .with_rest(rest)
            .with_rest_brightness(rest_brightness)
            .with_pressed(pressed)
            .with_pressed_brightness(pressed_brightness)
    }

    /// The colour at rest, `0xRRGGBB`; `0x000000` is off.
    pub const fn rest(self) -> Option<Rgb> {
        unpack(self.rest, self.set, bits::REST, bits::REST_TOO_LARGE)
    }

    /// The brightness at rest, in ladder steps from the global level.
    pub const fn rest_brightness(self) -> Option<i8> {
        if self.set & bits::REST_BRIGHTNESS != 0 { Some(self.rest_brightness) } else { None }
    }

    /// The colour while pressed; `0x000000` is off.
    pub const fn pressed(self) -> Option<Rgb> {
        unpack(self.pressed, self.set, bits::PRESSED, bits::PRESSED_TOO_LARGE)
    }

    /// The brightness while pressed, in ladder steps.
    pub const fn pressed_brightness(self) -> Option<i8> {
        if self.set & bits::PRESSED_BRIGHTNESS != 0 { Some(self.pressed_brightness) } else { None }
    }

    /// The entry with the rest colour `c` (`None`: not set).
    #[must_use]
    pub const fn with_rest(mut self, c: Option<Rgb>) -> Self {
        self.rest = [0; 3];
        self.set &= !(bits::REST | bits::REST_TOO_LARGE);
        if let Some(c) = c {
            let (b, bad) = pack(c, bits::REST_TOO_LARGE);
            self.rest = b;
            self.set |= bits::REST | bad;
        }
        self
    }

    /// The entry with the rest brightness step `step`.
    #[must_use]
    pub const fn with_rest_brightness(mut self, step: Option<i8>) -> Self {
        self.rest_brightness = 0;
        self.set &= !bits::REST_BRIGHTNESS;
        if let Some(s) = step {
            self.rest_brightness = s;
            self.set |= bits::REST_BRIGHTNESS;
        }
        self
    }

    /// The entry with the pressed colour `c`.
    #[must_use]
    pub const fn with_pressed(mut self, c: Option<Rgb>) -> Self {
        self.pressed = [0; 3];
        self.set &= !(bits::PRESSED | bits::PRESSED_TOO_LARGE);
        if let Some(c) = c {
            let (b, bad) = pack(c, bits::PRESSED_TOO_LARGE);
            self.pressed = b;
            self.set |= bits::PRESSED | bad;
        }
        self
    }

    /// The entry with the pressed brightness step `step`.
    #[must_use]
    pub const fn with_pressed_brightness(mut self, step: Option<i8>) -> Self {
        self.pressed_brightness = 0;
        self.set &= !bits::PRESSED_BRIGHTNESS;
        if let Some(s) = step {
            self.pressed_brightness = s;
            self.set |= bits::PRESSED_BRIGHTNESS;
        }
        self
    }

    pub const fn is_empty(&self) -> bool {
        self.set & bits::PARTS == 0
    }

    /// Each part of `self`, else the part of `under`.
    #[must_use]
    pub const fn or(self, under: Self) -> Self {
        Self::new(
            if self.rest().is_some() { self.rest() } else { under.rest() },
            if self.rest_brightness().is_some() { self.rest_brightness() } else { under.rest_brightness() },
            if self.pressed().is_some() { self.pressed() } else { under.pressed() },
            if self.pressed_brightness().is_some() { self.pressed_brightness() } else { under.pressed_brightness() },
        )
    }

    /// Checks each part; `parts` are the entry's paths, and `key` the key
    /// of a per-key entry.
    fn check(self, section: SectionId, parts: &Paths, key: Option<KeyId>) -> Result<Self, ConfigError> {
        let err = |field, kind| match key {
            Some(k) => ConfigError::at_key(section, field, k, kind),
            None => ConfigError::new(section, field, kind),
        };
        for (c, field) in [(self.rest(), parts.rest), (self.pressed(), parts.pressed)] {
            if let Some(c) = c {
                check_rgb(c, section, field).map_err(|e| err(field, e.kind))?;
            }
        }
        for (s, field) in
            [(self.rest_brightness(), parts.rest_brightness), (self.pressed_brightness(), parts.pressed_brightness)]
        {
            if let Some(s) = s
                && !(-MAX_STEP..=MAX_STEP).contains(&s)
            {
                let (min, max) = (-i32::from(MAX_STEP), i32::from(MAX_STEP));
                return Err(err(field, ErrorKind::OutOfRangeSigned { min, max }));
            }
        }
        Ok(self)
    }
}

impl fmt::Debug for KeyLed {
    /// The four parts by name, as the CBOR parts.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeyLed")
            .field("rest", &self.rest())
            .field("rest_brightness", &self.rest_brightness())
            .field("pressed", &self.pressed())
            .field("pressed_brightness", &self.pressed_brightness())
            .finish()
    }
}

impl<C> Encode<C> for KeyLed {
    fn encode<W: Write>(&self, e: &mut Encoder<W>, ctx: &mut C) -> Result<(), encode::Error<W::Error>> {
        e.map(u64::from((self.set & bits::PARTS).count_ones()))?;
        if let Some(c) = self.rest() {
            e.u8(0)?;
            c.encode(e, ctx)?;
        }
        if let Some(s) = self.rest_brightness() {
            e.u8(1)?.i8(s)?;
        }
        if let Some(c) = self.pressed() {
            e.u8(2)?;
            c.encode(e, ctx)?;
        }
        if let Some(s) = self.pressed_brightness() {
            e.u8(3)?.i8(s)?;
        }
        Ok(())
    }
}

impl<'b, C> Decode<'b, C> for KeyLed {
    fn decode(d: &mut Decoder<'b>, _: &mut C) -> Result<Self, decode::Error> {
        let len = d.map()?.ok_or_else(|| decode::Error::message("a key colour entry of indefinite length"))?;
        let mut out = Self::NONE;
        for _ in 0..len {
            match d.u64()? {
                0 => out = out.with_rest(Some(Rgb(d.u32()?))),
                1 => out = out.with_rest_brightness(Some(d.i8()?)),
                2 => out = out.with_pressed(Some(Rgb(d.u32()?))),
                3 => out = out.with_pressed_brightness(Some(d.i8()?)),
                // A part of a later firmware.
                _ => d.skip()?,
            }
        }
        Ok(out)
    }
}

/// The error paths of an entry's parts.
struct Paths {
    rest: &'static str,
    rest_brightness: &'static str,
    pressed: &'static str,
    pressed_brightness: &'static str,
}

/// The paths name the parts by their numbers, as on the wire: a path
/// on the wire has at most 32 bytes (padii-proto's `PATH_LEN`), and
/// `profile[15].key_colours.1.3[20]` is 31. Part 0 is the default entry,
/// part 1 the keys; then the entry's part (0 rest, 1 rest brightness, 2
/// pressed, 3 pressed brightness); then the key ID.
const DEFAULT_PATHS: Paths = Paths {
    rest: "key_colours.0.0",
    rest_brightness: "key_colours.0.1",
    pressed: "key_colours.0.2",
    pressed_brightness: "key_colours.0.3",
};

/// A key's entry: the key comes last (`profile[0].key_colours.1.3[4]`:
/// key 4's pressed brightness).
const KEY_PATHS: Paths = Paths {
    rest: "key_colours.1.0",
    rest_brightness: "key_colours.1.1",
    pressed: "key_colours.1.2",
    pressed_brightness: "key_colours.1.3",
};

/// The path of the keys' map (a key not on the model, a key twice).
const KEYS_PATH: &str = "key_colours.1";

/// The profile's field 17. Resolved, the same type: the keys sorted, no
/// empty entry, and `None` for a part with nothing in it (one encoding
/// for each value, so the profile hash is stable).
#[derive(Clone, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct KeyColours {
    /// Every key that is not listed.
    #[n(0)]
    pub default: Option<KeyLed>,
    /// Key → entry; at most [`MAX_KEY_COLOURS`] keys.
    #[n(1)]
    pub keys: Option<KeyMap<KeyLed, MAX_KEY_COLOURS>>,
}

impl KeyColours {
    /// `key`'s parts: its own entry over the default entry. A part that
    /// is still `None` comes from the profile's colours, with no step.
    pub fn of(&self, key: KeyId) -> KeyLed {
        let own = self.keys.as_ref().and_then(|m| m.get(key)).copied().unwrap_or(KeyLed::NONE);
        own.or(self.default.unwrap_or(KeyLed::NONE))
    }

    /// Checks the field against the model (each key on the model, once;
    /// colours of 24 bits; steps in -3..3) and gives it sorted, without
    /// empty entries; `None` when nothing is left.
    pub fn resolve(&self, section: SectionId, model: &Model) -> Result<Option<Self>, ConfigError> {
        let mut out = Self::default();
        if let Some(d) = self.default {
            let d = d.check(section, &DEFAULT_PATHS, None)?;
            out.default = (!d.is_empty()).then_some(d);
        }
        if let Some(m) = &self.keys {
            check_keys(m, section, KEYS_PATH, model)?;
            let mut keys = KeyMap::new();
            for (k, e) in m.iter() {
                let e = e.check(section, &KEY_PATHS, Some(k))?;
                if !e.is_empty() {
                    // Cannot fail: no more keys than the record's map.
                    let _ = keys.set(k, e);
                }
            }
            out.keys = (!keys.is_empty()).then_some(keys);
        }
        Ok((out.default.is_some() || out.keys.is_some()).then_some(out))
    }
}

/// The key colours that show for `profile` under `global`: the profile's
/// field 17, unless the global setting names colours for every profile
/// (global field 16), which hides the profile's colours, field 17 too.
pub fn key_colours<'a>(global: &Global, profile: &'a Profile) -> Option<&'a KeyColours> {
    if global.led_colours.is_some() {
        return None;
    }
    profile.key_colours.as_ref()
}
