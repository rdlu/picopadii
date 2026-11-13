//! The LED theme in the schema (M2 part H; split in M3, 2026-10-28):
//! what the lights do. Data only: the light engine is a separate crate,
//! and runs what [`resolve_leds`] gives.
//!
//! **Two choices** (owner, 2026-10-28): the *effect* is how the lights
//! move ([`LedEffect`], with its speed: [`EffectSpeed`]); the *colours*
//! are which colours they use ([`LedColours`]: the default colours, a
//! built-in [`ColourSet`], or a custom preset). Any effect runs with any
//! colours.
//!
//! - A profile may name its effect and its colours, each on its own.
//!   Not set: the global fallback.
//! - The global setting names an effect and colours for every profile;
//!   not set: each profile's own ("From profile", the default).
//! - The global fallback: the effect and the colours of a profile that
//!   names none (`Pressed`, the default colours).
//! - A custom preset is a section of its own ([`LedPresetRecord`], up to
//!   [`MAX_LED_PRESETS`]): a name, a colour per key and a pressed colour.
//!   Its old effect and speed fields are no longer used ([`old`]).
//! - [`resolve_leds`] gives the effect and the colours that run.
//!
//! The values from before the split (a profile's field 10, the global
//! fields 11 and 12) still decode: [`old`] maps each to an effect and
//! colours with the same look. The brightness stays a global setting
//! (`led_brightness`); rumble is the profile's [`Rumble`].

pub mod keys;
pub mod old;
pub mod rumble;

use crate::error::{ConfigError, ErrorKind};
use crate::keymap::KeyMap;
use crate::record::LedPresetRecord;
use crate::resolve::{Global, Profile, check_keys, text};
use crate::section::SectionId;
use crate::{MAX_MAP_KEYS, NAME_LEN, SCHEMA_VERSION};
use heapless::String;
use minicbor::decode::{self, Decoder};
use minicbor::encode::{self, Encoder, Write};
use minicbor::{Decode, Encode};
use padii_boards::Model;

pub use keys::{KeyColours, KeyLed, key_colours};
pub use old::{OldLedCode, OldLedRef, OldLedSetting};
pub use rumble::old::RumbleLeds;
pub use rumble::{
    BlinkBy, DEFAULT_RUMBLE_COLOUR, DEFAULT_RUMBLE_SPEED, MAX_RUMBLE_SPEED, Rumble, RumbleColour, RumbleEffect,
    RumbleRecord, SolidColour,
};

/// Custom preset slots.
pub const MAX_LED_PRESETS: usize = 16;

/// The effect speed, in percent: default and maximum.
pub const DEFAULT_LED_SPEED: u8 = 50;
pub const MAX_LED_SPEED: u8 = 100;

/// An effect: how the lights move. The codes are stable and never
/// reused (§8.4); an unknown code reads as "not set". Codes 0–15 are for
/// effects; the colour sets have codes from 16 up ([`ColourSet`]), so the
/// two ranges never meet (the old values hold either, [`OldLedCode`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum LedEffect {
    /// Each key in its colour; a pressed key in its pressed colour (the
    /// M1 behaviour with the default colours).
    #[n(0)]
    Pressed,
    /// Each key in its colour, still.
    #[n(1)]
    Static,
    /// The colours move across the keys, from left to right.
    #[n(2)]
    Rainbow,
    /// A bright key runs from key to key, in the order of the keys'
    /// positions.
    #[n(3)]
    Chase,
    /// A press starts a ring that spreads to the keys around it, by
    /// distance from the model's key positions.
    #[n(4)]
    Ripple,
}

impl LedEffect {
    pub const ALL: [LedEffect; 5] = [Self::Pressed, Self::Static, Self::Rainbow, Self::Chase, Self::Ripple];

    /// Today's behaviour: the default fallback.
    pub const DEFAULT: LedEffect = Self::Pressed;

    /// The wire code.
    pub const fn code(self) -> u8 {
        match self {
            Self::Pressed => 0,
            Self::Static => 1,
            Self::Rainbow => 2,
            Self::Chase => 3,
            Self::Ripple => 4,
        }
    }

    /// The light engine has it (M3: every effect). A new code is `false`
    /// here until its engine is built: the lights run `Pressed` for it,
    /// and the menu leaves it out.
    pub const fn implemented(self) -> bool {
        match self {
            Self::Pressed | Self::Static | Self::Rainbow | Self::Chase | Self::Ripple => true,
        }
    }

    /// The effect's speed ([`EffectSpeed::speed`]) changes what the
    /// lights do. `Pressed` and `Static` are still: a menu or gamepadii
    /// can hide the speed for them. A test in the light engine checks
    /// each effect's frames against this.
    pub const fn uses_speed(self) -> bool {
        match self {
            Self::Rainbow | Self::Chase | Self::Ripple => true,
            Self::Pressed | Self::Static => false,
        }
    }

    /// The stable key ([`crate::keyed`]).
    pub const fn key(self) -> &'static str {
        match self {
            Self::Pressed => "pressed",
            Self::Static => "static",
            Self::Rainbow => "rainbow",
            Self::Chase => "chase",
            Self::Ripple => "ripple",
        }
    }

    /// The effect of a [`Self::key`].
    pub fn from_key(key: &str) -> Option<Self> {
        <Self as crate::Keyed>::from_key(key)
    }

    /// The name in a menu and in gamepadii.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pressed => "Pressed",
            Self::Static => "Static",
            Self::Rainbow => "Rainbow",
            Self::Chase => "Chase",
            Self::Ripple => "Ripple",
        }
    }
}

/// A built-in colour set (M3, inspired by classic consoles). The codes
/// 16–28 are the old `LedEffect` codes of the sets, unchanged; the sets
/// added later take the next codes (29 up). A code is never reused.
/// Retired codes: 31 (Black Six: on the LEDs its white, grey and body
/// looked the same). A retired code reads as "not set", as any unknown
/// code. A colour set colours a key by the logical button it gives in
/// the active profile. It is a shell (one colour on every key)
/// or a full set (a body colour and colours for some buttons). The light
/// engine has the colours.
///
/// The names are neutral: no console or brand names. The inspiration is
/// in the comments only.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum ColourSet {
    /// Full set: a light grey body; east red, south yellow, north blue,
    /// west green (inspired by the Super Famicom and the PAL SNES).
    #[n(16)]
    FourColours,
    /// Full set: a grey body; north green, east red, south blue, west
    /// pink (inspired by the PlayStation symbols).
    #[n(17)]
    Symbols,
    /// Full set: a light grey body; south and east dark purple, north
    /// and west lavender (inspired by the North American SNES).
    #[n(18)]
    Lavender,
    /// Shell: purple (inspired by the North American SNES).
    #[n(19)]
    Grape,
    /// Shell: translucent purple (inspired by the purple GBA).
    #[n(20)]
    ClearPurple,
    /// Shell: ice blue (inspired by the translucent light blue GBA).
    #[n(21)]
    Glacier,
    /// Shell: pink (inspired by the translucent pink GBA).
    #[n(22)]
    ClearPink,
    /// Full set: a darkest green body; the face buttons and Start light
    /// green (inspired by the first Game Boy's screen).
    #[n(23)]
    DotMatrix,
    /// Full set: a grey body; the face buttons red; Start and Select
    /// dark (inspired by the NES).
    #[n(24)]
    Brick,
    /// Full set: a grey body; south blue, west green, Start red
    /// (inspired by the N64).
    #[n(25)]
    Primary,
    /// Full set: an indigo body; south green, west red, north and east
    /// light grey (inspired by the GameCube).
    #[n(26)]
    BigGreen,
    /// Shell: indigo (inspired by the GameCube).
    #[n(27)]
    Indigo,
    /// Full set: a white body; south green, east red, west blue, north
    /// yellow (inspired by the Xbox 360).
    #[n(28)]
    Jewels,
    /// Full set: a black body; west red, south yellow, north green, east
    /// blue (inspired by the Neo Geo's A B C D).
    #[n(29)]
    ArcadeFour,
    /// Full set: a black body; south, east and R2 red, Start blue
    /// (inspired by the first Japanese Mega Drive pad's A B C).
    #[n(30)]
    RedTrio,
    // Code 31 is retired (Black Six). Do not use it again.
    /// Full set: a grey body; south, east, R2, west, north, R1 and Start
    /// violet (inspired by the first grey Japanese Saturn pad).
    #[n(32)]
    VioletSix,
    /// Full set: a white body; south green, east yellow, R2 blue; west,
    /// north and R1 light grey; L1, L2 and Start pink (inspired by the
    /// white Japanese Saturn pad).
    #[n(33)]
    Pastels,
}

impl ColourSet {
    pub const ALL: [ColourSet; 17] = [
        Self::FourColours,
        Self::Symbols,
        Self::Lavender,
        Self::Grape,
        Self::ClearPurple,
        Self::Glacier,
        Self::ClearPink,
        Self::DotMatrix,
        Self::Brick,
        Self::Primary,
        Self::BigGreen,
        Self::Indigo,
        Self::Jewels,
        Self::ArcadeFour,
        Self::RedTrio,
        Self::VioletSix,
        Self::Pastels,
    ];

    /// The wire code: for 16–28, the same number as before the split.
    pub const fn code(self) -> u8 {
        match self {
            Self::FourColours => 16,
            Self::Symbols => 17,
            Self::Lavender => 18,
            Self::Grape => 19,
            Self::ClearPurple => 20,
            Self::Glacier => 21,
            Self::ClearPink => 22,
            Self::DotMatrix => 23,
            Self::Brick => 24,
            Self::Primary => 25,
            Self::BigGreen => 26,
            Self::Indigo => 27,
            Self::Jewels => 28,
            Self::ArcadeFour => 29,
            Self::RedTrio => 30,
            // 31: retired (Black Six).
            Self::VioletSix => 32,
            Self::Pastels => 33,
        }
    }

    /// The stable key ([`crate::keyed`]). The retired code 31 has no
    /// key.
    pub const fn key(self) -> &'static str {
        match self {
            Self::FourColours => "four-colours",
            Self::Symbols => "symbols",
            Self::Lavender => "lavender",
            Self::Grape => "grape",
            Self::ClearPurple => "clear-purple",
            Self::Glacier => "glacier",
            Self::ClearPink => "clear-pink",
            Self::DotMatrix => "dot-matrix",
            Self::Brick => "brick",
            Self::Primary => "primary",
            Self::BigGreen => "big-green",
            Self::Indigo => "indigo",
            Self::Jewels => "jewels",
            Self::ArcadeFour => "arcade-four",
            Self::RedTrio => "red-trio",
            Self::VioletSix => "violet-six",
            Self::Pastels => "pastels",
        }
    }

    /// The set of a [`Self::key`].
    pub fn from_key(key: &str) -> Option<Self> {
        <Self as crate::Keyed>::from_key(key)
    }

    /// The name in a menu and in gamepadii.
    pub const fn name(self) -> &'static str {
        match self {
            Self::FourColours => "Four Colours",
            Self::Symbols => "Symbols",
            Self::Lavender => "Lavender",
            Self::Grape => "Grape",
            Self::ClearPurple => "Clear Purple",
            Self::Glacier => "Glacier",
            Self::ClearPink => "Clear Pink",
            Self::DotMatrix => "Dot Matrix",
            Self::Brick => "Brick",
            Self::Primary => "Primary",
            Self::BigGreen => "Big Green",
            Self::Indigo => "Indigo",
            Self::Jewels => "Jewels",
            Self::ArcadeFour => "Arcade Four",
            Self::RedTrio => "Red Trio",
            Self::VioletSix => "Violet Six",
            Self::Pastels => "Pastels",
        }
    }
}

/// An effect and its speed: what moves, and how fast. CBOR:
/// `[effect, speed]`, the speed required (one encoding for each value).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(array)]
pub struct EffectSpeed {
    #[n(0)]
    pub effect: LedEffect,
    /// Percent, 0 (still) to [`MAX_LED_SPEED`].
    #[n(1)]
    pub speed: u8,
}

impl EffectSpeed {
    /// `Pressed` at the default speed: the factory fallback.
    pub const DEFAULT: Self = Self::new(LedEffect::DEFAULT);
    /// `Static` at the default speed: an old custom preset with no effect.
    pub const STATIC: Self = Self::new(LedEffect::Static);

    /// `effect` at the default speed.
    pub const fn new(effect: LedEffect) -> Self {
        Self { effect, speed: DEFAULT_LED_SPEED }
    }

    /// Refuses a speed over [`MAX_LED_SPEED`].
    pub(crate) fn check(self, section: SectionId, field: &'static str) -> Result<Self, ConfigError> {
        if self.speed > MAX_LED_SPEED {
            let max = u32::from(MAX_LED_SPEED);
            return Err(ConfigError::new(section, field, ErrorKind::OutOfRange { min: 0, max }));
        }
        Ok(self)
    }
}

impl Default for EffectSpeed {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The colours the lights use. CBOR: `[0]`, `[1, set]` or `[2, slot]`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(flat)]
pub enum LedColours {
    /// The colours from before the colour sets: every key the idle blue
    /// `0x000041`, white under a pressed key; with `Rainbow`, the full
    /// rainbow.
    #[default]
    #[n(0)]
    Default,
    /// A built-in colour set, by the logical button of each key.
    #[n(1)]
    Set(#[n(0)] ColourSet),
    /// A custom preset slot, 0-based, below [`MAX_LED_PRESETS`].
    #[n(2)]
    Custom(#[n(0)] u8),
}

impl LedColours {
    /// Refuses a slot out of range.
    pub(crate) fn check(self, section: SectionId, field: &'static str) -> Result<Self, ConfigError> {
        if let Self::Custom(n) = self {
            check_slot(n, section, field)?;
        }
        Ok(self)
    }

    /// The preset slot it names, if any.
    pub const fn preset(self) -> Option<u8> {
        match self {
            Self::Custom(n) => Some(n),
            Self::Default | Self::Set(_) => None,
        }
    }
}

/// A level's effect, resolved: an effect and its speed, or, from an old
/// `[1, slot]` value only, the old effect of a custom preset.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EffectChoice {
    Effect(EffectSpeed),
    /// An old value that named a custom preset (before the split): the
    /// preset's old effect and speed ([`LedPreset::old_effect`]), or
    /// `Static` at 50 when the preset has none. Never made by a new
    /// field; it goes back to the old field on a write.
    OfPreset(u8),
}

impl EffectChoice {
    /// The factory fallback: `Pressed` at 50.
    pub const DEFAULT: Self = Self::Effect(EffectSpeed::DEFAULT);

    /// The effect that runs, with the preset that an [`OfPreset`]
    /// names (its old effect; `None`: it has none, or it is gone).
    ///
    /// [`OfPreset`]: EffectChoice::OfPreset
    pub fn with_preset(self, old_effect: Option<EffectSpeed>) -> EffectSpeed {
        match self {
            Self::Effect(e) => e,
            Self::OfPreset(_) => old_effect.unwrap_or(EffectSpeed::STATIC),
        }
    }

    /// The preset slot it names, if any.
    pub const fn preset(self) -> Option<u8> {
        match self {
            Self::OfPreset(n) => Some(n),
            Self::Effect(_) => None,
        }
    }

    pub(crate) fn check(self, section: SectionId, field: &'static str) -> Result<Self, ConfigError> {
        match self {
            Self::Effect(e) => e.check(section, field).map(Self::Effect),
            Self::OfPreset(n) => check_slot(n, section, field).map(|()| self),
        }
    }
}

impl Default for EffectChoice {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// What the lights run: [`resolve_leds`]'s result.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct LedChoice {
    pub effect: EffectChoice,
    pub colours: LedColours,
}

/// A colour, `0xRRGGBB`. CBOR: an unsigned number. A value over 24 bits
/// decodes, and validation refuses it with its path.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Rgb(pub u32);

impl Rgb {
    pub const MAX: u32 = 0xFF_FFFF;

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self((r as u32) << 16 | (g as u32) << 8 | b as u32)
    }

    pub const fn r(self) -> u8 {
        self.0.to_be_bytes()[1]
    }

    pub const fn g(self) -> u8 {
        self.0.to_be_bytes()[2]
    }

    pub const fn b(self) -> u8 {
        self.0.to_be_bytes()[3]
    }

    pub const fn is_valid(self) -> bool {
        self.0 <= Self::MAX
    }
}

impl<C> Encode<C> for Rgb {
    fn encode<W: Write>(&self, e: &mut Encoder<W>, _: &mut C) -> Result<(), encode::Error<W::Error>> {
        e.u32(self.0)?.ok()
    }
}

impl<'b, C> Decode<'b, C> for Rgb {
    fn decode(d: &mut Decoder<'b>, _: &mut C) -> Result<Self, decode::Error> {
        d.u32().map(Self)
    }
}

/// A custom preset, resolved: colours only (owner, 2026-10-28).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct LedPreset {
    pub name: String<NAME_LEN>,
    /// Key → colour, sorted by key. A key that is not named is dark.
    pub colours: KeyMap<Rgb, MAX_MAP_KEYS>,
    /// The colour under a pressed key; `None`: a lighter tint of the
    /// key's colour.
    pub pressed: Option<Rgb>,
    /// The effect and speed of a record from before the split (fields 3
    /// and 4); `None` when it has neither. Only an old `[1, slot]` value
    /// uses it ([`EffectChoice::OfPreset`]). A host does not write them
    /// any more; the full record keeps them so an old preset's hash does
    /// not change.
    pub old_effect: Option<EffectSpeed>,
}

/// Checks a slot in a [`LedColours`] or an old value.
pub(crate) fn check_slot(slot: u8, section: SectionId, field: &'static str) -> Result<(), ConfigError> {
    if slot as usize >= MAX_LED_PRESETS {
        #[allow(clippy::cast_possible_truncation, reason = "MAX_LED_PRESETS is 16")]
        let max = MAX_LED_PRESETS as u32 - 1;
        return Err(ConfigError::new(section, field, ErrorKind::OutOfRange { min: 0, max }));
    }
    Ok(())
}

pub(crate) fn check_rgb(c: Rgb, section: SectionId, field: &'static str) -> Result<Rgb, ConfigError> {
    if !c.is_valid() {
        return Err(ConfigError::new(section, field, ErrorKind::OutOfRange { min: 0, max: Rgb::MAX }));
    }
    Ok(c)
}

/// `Err(NoPreset)` when `slot` holds no preset (the channel's `Apply`
/// checks the staged config with this).
fn check_preset(
    slot: Option<u8>,
    section: SectionId,
    field: &'static str,
    has_preset: impl Fn(u8) -> bool,
) -> Result<(), ConfigError> {
    match slot {
        Some(n) if !has_preset(n) => Err(ConfigError::new(section, field, ErrorKind::NoPreset)),
        _ => Ok(()),
    }
}

impl LedPresetRecord {
    /// Checks the record against the model (each key on the model, once;
    /// colours of 24 bits; the old speed in range) and fills in the
    /// defaults ([`LedPreset::default`]).
    pub fn resolve(&self, slot: u8, model: &Model) -> Result<LedPreset, ConfigError> {
        let s = SectionId::LedPreset(slot);
        let mut p = LedPreset::default();
        if let Some(t) = &self.name {
            p.name = text(t, s, "name")?;
        }
        if let Some(m) = &self.colours {
            check_keys(m, s, "colours", model)?;
            for (k, c) in m.iter() {
                if !c.is_valid() {
                    return Err(ConfigError::at_key(s, "colours", k, ErrorKind::OutOfRange { min: 0, max: Rgb::MAX }));
                }
                // Sorted, so the same preset always encodes the same.
                // Cannot fail: the map has no more keys than the record.
                let _ = p.colours.set(k, *c);
            }
        }
        if self.effect.is_some() || self.speed.is_some() {
            let old = EffectSpeed {
                effect: self.effect.unwrap_or(LedEffect::Static),
                speed: self.speed.unwrap_or(DEFAULT_LED_SPEED),
            };
            p.old_effect = Some(old.check(s, "speed")?);
        }
        if let Some(c) = self.pressed {
            p.pressed = Some(check_rgb(c, s, "pressed")?);
        }
        Ok(p)
    }
}

impl LedPreset {
    /// The full record. The old effect and speed only when the record
    /// had them.
    pub fn to_record(&self) -> LedPresetRecord {
        LedPresetRecord {
            schema: Some(SCHEMA_VERSION),
            name: Some(crate::WireText::Ok(self.name.clone())),
            colours: Some(self.colours.clone()),
            effect: self.old_effect.map(|e| e.effect),
            speed: self.old_effect.map(|e| e.speed),
            pressed: self.pressed,
        }
    }
}

/// The first of `levels` that `usable` takes; else `default`.
fn first<T: Copy>(levels: [Option<T>; 3], usable: impl Fn(T) -> bool, default: T) -> T {
    levels.into_iter().flatten().find(|v| usable(*v)).unwrap_or(default)
}

/// The effect and the colours that run for `profile` under `global`,
/// each on its own:
///
/// 1. The global setting, when it names one for every profile.
/// 2. Else the profile's own, if it has one.
/// 3. Else the global fallback.
///
/// A custom slot with no preset (`has_preset` false) is skipped: the
/// next step decides, and in the end the default (`Pressed`, the default
/// colours). When the global setting names a gone preset, the fallback
/// decides, not the profile (the user chose one for all).
pub fn resolve_leds(global: &Global, profile: &Profile, has_preset: impl Fn(u8) -> bool) -> LedChoice {
    let own_effect = if global.led_effect.is_none() { profile.led_effect } else { None };
    let own_colours = if global.led_colours.is_none() { profile.led_colours } else { None };
    let effect = first(
        [global.led_effect, own_effect, Some(global.effect_fallback)],
        |e: EffectChoice| e.preset().is_none_or(&has_preset),
        EffectChoice::DEFAULT,
    );
    let colours = first(
        [global.led_colours, own_colours, Some(global.colours_fallback)],
        |c: LedColours| c.preset().is_none_or(&has_preset),
        LedColours::Default,
    );
    LedChoice { effect, colours }
}

impl Global {
    /// `Err(NoPreset)` when the LED setting or the fallback names an
    /// empty preset slot.
    pub fn check_presets(&self, has_preset: impl Fn(u8) -> bool) -> Result<(), ConfigError> {
        let s = SectionId::Global;
        let effect = self.led_effect.and_then(EffectChoice::preset);
        check_preset(effect, s, "led_effect", &has_preset)?;
        check_preset(self.led_colours.and_then(LedColours::preset), s, "led_colours", &has_preset)?;
        check_preset(self.effect_fallback.preset(), s, "effect_fallback", &has_preset)?;
        check_preset(self.colours_fallback.preset(), s, "colours_fallback", &has_preset)
    }
}

impl Profile {
    /// `Err(NoPreset)` when the profile's lights name an empty preset
    /// slot.
    pub fn check_presets(&self, section: SectionId, has_preset: impl Fn(u8) -> bool) -> Result<(), ConfigError> {
        check_preset(self.led_effect.and_then(EffectChoice::preset), section, "led_effect", &has_preset)?;
        check_preset(self.led_colours.and_then(LedColours::preset), section, "led_colours", &has_preset)
    }
}
