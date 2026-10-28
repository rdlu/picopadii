//! The LED theme in the schema (M2 part H): which effect the lights run,
//! and the custom presets. Data only: the light engine is a separate
//! crate (M3), and runs what [`resolve_leds`] gives.
//!
//! - A profile may name its lights ([`LedRef`]): a built-in effect or a
//!   custom preset slot. Not set: the global fallback.
//! - The global LED setting ([`LedSetting`]): "From profile" (the
//!   default), or one built-in or custom choice for every profile.
//! - A custom preset is a section of its own ([`LedPresetRecord`], up to
//!   [`MAX_LED_PRESETS`]): a name, a colour per key, an effect and its
//!   speed.
//! - [`resolve_leds`] gives the choice that the lights run.
//!
//! The brightness stays a global setting (`led_brightness`).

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
use pad_boards::Model;

/// Custom preset slots.
pub const MAX_LED_PRESETS: usize = 16;

/// The effect speed, in percent: default and maximum.
pub const DEFAULT_LED_SPEED: u8 = 50;
pub const MAX_LED_SPEED: u8 = 100;

/// The highest code of an animation ([`LedEffect::is_animation`]); the
/// colour sets start at 16.
pub const MAX_ANIMATION_CODE: u8 = 15;

/// A built-in effect. The codes are stable and never reused (§8.4);
/// an unknown code reads as "not set".
///
/// Two ranges: 0–15 are animations, which a custom preset can run with
/// its own colours; 16 and up are built-in colour sets. A colour set
/// colours a key by the logical button it gives in the active profile.
/// It is a shell (one colour on every key) or a full set (a body colour
/// and colours for some buttons). The light engine has the colours.
///
/// The names are neutral: no console or brand names. The colour sets'
/// inspiration is in the comments only.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum LedEffect {
    /// The M1 behaviour: an idle colour, white under a pressed key.
    #[n(0)]
    Pressed,
    /// Each key in its colour, still.
    #[n(1)]
    Static,
    /// A rainbow that moves across the keys, from left to right.
    #[n(2)]
    Rainbow,
    /// A light that runs from key to key, in the order of the keys'
    /// positions.
    #[n(3)]
    Chase,
    /// A press starts a ring that spreads to the keys around it, by
    /// distance from the model's key positions.
    #[n(4)]
    Ripple,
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
}

impl LedEffect {
    pub const ALL: [LedEffect; 18] = [
        Self::Pressed,
        Self::Static,
        Self::Rainbow,
        Self::Chase,
        Self::Ripple,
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
    ];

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
        }
    }

    /// An animation (codes 0–15): a custom preset may run it.
    pub const fn is_animation(self) -> bool {
        self.code() <= MAX_ANIMATION_CODE
    }

    /// The light engine has it (M3: every effect). A new code is `false`
    /// here until its engine is built: the lights run `Pressed` for it,
    /// and the menu leaves it out.
    pub const fn implemented(self) -> bool {
        match self {
            Self::Pressed
            | Self::Static
            | Self::Rainbow
            | Self::Chase
            | Self::Ripple
            | Self::FourColours
            | Self::Symbols
            | Self::Lavender
            | Self::Grape
            | Self::ClearPurple
            | Self::Glacier
            | Self::ClearPink
            | Self::DotMatrix
            | Self::Brick
            | Self::Primary
            | Self::BigGreen
            | Self::Indigo
            | Self::Jewels => true,
        }
    }

    /// The name in a menu and in gamepadii.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pressed => "Pressed",
            Self::Static => "Static",
            Self::Rainbow => "Rainbow",
            Self::Chase => "Chase",
            Self::Ripple => "Ripple",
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
        }
    }
}

/// A profile's lights, or the fallback: a built-in effect or a custom
/// preset slot. CBOR: `[0, effect]` or `[1, slot]`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(flat)]
pub enum LedRef {
    #[n(0)]
    Builtin(#[n(0)] LedEffect),
    /// A custom preset slot, 0-based, below [`MAX_LED_PRESETS`].
    #[n(1)]
    Custom(#[n(0)] u8),
}

impl Default for LedRef {
    fn default() -> Self {
        Self::Builtin(LedEffect::DEFAULT)
    }
}

/// The global LED setting (the LED entry of the OLED menu). CBOR: `[0]`,
/// `[1, effect]` or `[2, slot]`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(flat)]
pub enum LedSetting {
    /// Each profile's own choice; a profile with none gets the fallback.
    #[default]
    #[n(0)]
    FromProfile,
    /// One built-in effect for every profile.
    #[n(1)]
    Builtin(#[n(0)] LedEffect),
    /// One custom preset for every profile.
    #[n(2)]
    Custom(#[n(0)] u8),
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

/// The colour of [`RumbleLeds::Colour`] that a host offers first: a
/// soft teal (owner, 2026-10-28). Not red: saturated red hurts the eyes.
/// Not indigo: it is near the idle blue of [`LedEffect::Pressed`].
pub const DEFAULT_RUMBLE_COLOUR: Rgb = Rgb(0x40_C0B0);

/// What a profile's lights do while the host asks for rumble (M3 part
/// E). The rumble level comes from the input mode; the modes with no
/// rumble (HID, keyboard) never set it. CBOR: `[0]`, `[1]` or
/// `[2, rgb]`; the colour is required (one encoding for each value, so
/// the profile hash is stable). An unknown code reads as "not set".
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(flat)]
pub enum RumbleLeds {
    /// The lights ignore rumble.
    #[n(0)]
    Off,
    /// The LEDs go darker as the rumble gets stronger, to off at full
    /// rumble.
    #[default]
    #[n(1)]
    Dim,
    /// The LEDs go to this colour, its strength from the rumble level.
    #[n(2)]
    Colour(#[n(0)] Rgb),
}

impl RumbleLeds {
    /// The name in a menu and in gamepadii.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Dim => "Dim",
            Self::Colour(_) => "Colour",
        }
    }

    /// Refuses a colour over 24 bits.
    pub(crate) fn check(self, section: SectionId, field: &'static str) -> Result<Self, ConfigError> {
        match self {
            Self::Off | Self::Dim => Ok(self),
            Self::Colour(c) => check_rgb(c, section, field).map(Self::Colour),
        }
    }
}

/// A custom preset, resolved.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LedPreset {
    pub name: String<NAME_LEN>,
    /// Key → colour, sorted by key. A key that is not named is dark.
    pub colours: KeyMap<Rgb, MAX_MAP_KEYS>,
    /// An animation ([`LedEffect::is_animation`]).
    pub effect: LedEffect,
    /// Percent.
    pub speed: u8,
    /// The colour under a pressed key; `None`: the effect's own choice.
    pub pressed: Option<Rgb>,
}

impl Default for LedPreset {
    /// A record with no fields: no name, every key dark, still.
    fn default() -> Self {
        Self {
            name: String::new(),
            colours: KeyMap::new(),
            effect: LedEffect::Static,
            speed: DEFAULT_LED_SPEED,
            pressed: None,
        }
    }
}

/// Checks a slot in a [`LedRef`] or a [`LedSetting`].
pub(crate) fn check_slot(slot: u8, section: SectionId, field: &'static str) -> Result<(), ConfigError> {
    if slot as usize >= MAX_LED_PRESETS {
        #[allow(clippy::cast_possible_truncation, reason = "MAX_LED_PRESETS is 16")]
        let max = MAX_LED_PRESETS as u32 - 1;
        return Err(ConfigError::new(section, field, ErrorKind::OutOfRange { min: 0, max }));
    }
    Ok(())
}

fn check_rgb(c: Rgb, section: SectionId, field: &'static str) -> Result<Rgb, ConfigError> {
    if !c.is_valid() {
        return Err(ConfigError::new(section, field, ErrorKind::OutOfRange { min: 0, max: Rgb::MAX }));
    }
    Ok(c)
}

impl LedRef {
    pub(crate) fn check(self, section: SectionId, field: &'static str) -> Result<Self, ConfigError> {
        if let Self::Custom(n) = self {
            check_slot(n, section, field)?;
        }
        Ok(self)
    }

    /// `Err(NoPreset)` when it names a custom slot that holds no preset
    /// (the channel's `Apply` checks the staged config with this).
    pub fn check_preset(
        self,
        section: SectionId,
        field: &'static str,
        has_preset: impl Fn(u8) -> bool,
    ) -> Result<(), ConfigError> {
        match self {
            Self::Custom(n) if !has_preset(n) => Err(ConfigError::new(section, field, ErrorKind::NoPreset)),
            _ => Ok(()),
        }
    }
}

impl LedSetting {
    pub(crate) fn check(self, section: SectionId, field: &'static str) -> Result<Self, ConfigError> {
        if let Self::Custom(n) = self {
            check_slot(n, section, field)?;
        }
        Ok(self)
    }
}

impl LedPresetRecord {
    /// Checks the record against the model (each key on the model, once;
    /// colours of 24 bits; an animation; the speed in range) and fills
    /// in the defaults ([`LedPreset::default`]).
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
        if let Some(e) = self.effect {
            if !e.is_animation() {
                let max = MAX_ANIMATION_CODE as u32;
                return Err(ConfigError::new(s, "effect", ErrorKind::OutOfRange { min: 0, max }));
            }
            p.effect = e;
        }
        if let Some(v) = self.speed {
            if v > MAX_LED_SPEED {
                let max = MAX_LED_SPEED as u32;
                return Err(ConfigError::new(s, "speed", ErrorKind::OutOfRange { min: 0, max }));
            }
            p.speed = v;
        }
        if let Some(c) = self.pressed {
            p.pressed = Some(check_rgb(c, s, "pressed")?);
        }
        Ok(p)
    }
}

impl LedPreset {
    /// The full record.
    pub fn to_record(&self) -> LedPresetRecord {
        LedPresetRecord {
            schema: Some(SCHEMA_VERSION),
            name: Some(crate::WireText::Ok(self.name.clone())),
            colours: Some(self.colours.clone()),
            effect: Some(self.effect),
            speed: Some(self.speed),
            pressed: self.pressed,
        }
    }
}

/// The lights that run for `profile` under `global`:
///
/// 1. The global setting, when it is a built-in or a custom choice.
/// 2. "From profile": the profile's own choice, if it has one.
/// 3. Else the global fallback.
///
/// A custom slot with no preset (`has_preset` false) is skipped: the
/// next step decides, and in the end the default ([`LedEffect::Pressed`]).
/// The result may be an effect that a firmware does not run
/// ([`LedEffect::implemented`]); the lights run `Pressed` for it.
pub fn resolve_leds(global: &Global, profile: &Profile, has_preset: impl Fn(u8) -> bool) -> LedRef {
    let usable = |r: LedRef| match r {
        LedRef::Custom(n) => has_preset(n),
        LedRef::Builtin(_) => true,
    };
    let forced = match global.leds {
        LedSetting::FromProfile => None,
        LedSetting::Builtin(e) => Some(LedRef::Builtin(e)),
        LedSetting::Custom(n) => Some(LedRef::Custom(n)),
    };
    let profile_own = match global.leds {
        LedSetting::FromProfile => profile.leds,
        _ => None,
    };
    [forced, profile_own, Some(global.led_fallback)].into_iter().flatten().find(|r| usable(*r)).unwrap_or_default()
}

impl Global {
    /// `Err(NoPreset)` when the LED setting or the fallback names an
    /// empty preset slot.
    pub fn check_presets(&self, has_preset: impl Fn(u8) -> bool) -> Result<(), ConfigError> {
        let s = SectionId::Global;
        if let LedSetting::Custom(n) = self.leds {
            LedRef::Custom(n).check_preset(s, "leds", &has_preset)?;
        }
        self.led_fallback.check_preset(s, "led_fallback", &has_preset)
    }
}

impl Profile {
    /// `Err(NoPreset)` when the profile's lights name an empty preset
    /// slot.
    pub fn check_presets(&self, section: SectionId, has_preset: impl Fn(u8) -> bool) -> Result<(), ConfigError> {
        match self.leds {
            Some(r) => r.check_preset(section, "leds", has_preset),
            None => Ok(()),
        }
    }
}
