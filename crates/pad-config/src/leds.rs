//! The LED theme in the schema (M2 part H): which effect the lights run,
//! and the custom presets. Data only: the effect engine is M3
//! (`pad-lights`); M2 runs [`LedEffect::Pressed`] whatever is chosen.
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
/// its own colours; 16 and up are built-in colour sets. Only
/// [`Pressed`](Self::Pressed) is built in M2; the others are reserved
/// codes for M3 and the firmware runs `Pressed` for them until then
/// ([`implemented`](Self::implemented)).
///
/// The names are neutral: no console or brand names. The colour sets'
/// inspiration is in the comments only.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum LedEffect {
    /// The M1 behaviour: an idle colour, white under a pressed key (and
    /// the rumble and Caps Lock colours of the input modes).
    #[n(0)]
    Pressed,
    /// Each key in its colour, still.
    #[n(1)]
    Static,
    /// A rainbow that moves across the keys.
    #[n(2)]
    Rainbow,
    /// A light that runs from key to key.
    #[n(3)]
    Chase,
    /// A press spreads to the keys around it, by distance from the
    /// model's key positions (roadmap, M3).
    #[n(4)]
    Ripple,
    /// The four face buttons in red, yellow, green and blue (inspired by
    /// the Super Famicom / SNES face buttons).
    #[n(16)]
    FourColours,
    /// The four face buttons in green, red, blue and pink (inspired by
    /// the PlayStation symbols: triangle, circle, cross, square).
    #[n(17)]
    Symbols,
}

impl LedEffect {
    pub const ALL: [LedEffect; 7] =
        [Self::Pressed, Self::Static, Self::Rainbow, Self::Chase, Self::Ripple, Self::FourColours, Self::Symbols];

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
        }
    }

    /// An animation (codes 0–15): a custom preset may run it.
    pub const fn is_animation(self) -> bool {
        self.code() <= MAX_ANIMATION_CODE
    }

    /// This firmware runs it. M2: only `Pressed`.
    pub const fn implemented(self) -> bool {
        matches!(self, Self::Pressed)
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
/// The result may be an effect that this firmware does not run yet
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
