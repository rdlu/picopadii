//! The records: one per section, as they go to flash and over the
//! channel (§8.4).
//!
//! - CBOR maps keyed by the field index (`#[n(k)]`). An index is never
//!   reused; a removed field leaves its index unused.
//! - Every field is an `Option`: `None` is "not set" and is not encoded.
//!   An unknown field is skipped; a missing one decodes as `None`; an
//!   unknown code in an enum field decodes as `None`.
//! - An enum field decodes with [`lenient`](crate::codes::lenient).
//! - Field 0 of each record is the schema version that wrote it.
//!
//! Records are not validated by decoding: [`crate::resolve`] checks them
//! against the model.

use crate::codes::{Added, AddedSticks, DpadModeCode, InputMode, KeyAction, QuickFn, Sidebar, SocdCode};
use crate::keymap::{KeyMap, KeySet};
use crate::leds::{
    EffectSpeed, KeyColours, LedColours, LedEffect, OldLedRef, OldLedSetting, Rgb, RumbleLeds, RumbleRecord,
};
use crate::text::WireText;
use crate::variant::IdList;
use crate::{
    ID_LEN, MAX_BOOT_KEYS, MAX_FAVOURITES, MAX_MAP_KEYS, MAX_PROFILE_VARIANTS, MAX_SHIFT_KEYS, NAME_LEN, PAD_NAME_LEN,
    PROFILE_NAME_LEN,
};
use minicbor::{Decode, Encode};

/// Sets each field of `$to` that is set in `$from`.
macro_rules! merge {
    ($to:ident, $from:ident; $($f:ident),*) => {
        $(if $from.$f.is_some() { $to.$f = $from.$f.clone(); })*
    };
}

/// The model of this pad (§6.7, §7.1). Unset: the board's default model.
#[derive(Clone, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct ModelRecord {
    #[n(0)]
    pub schema: Option<u16>,
    /// The model's ID in the board data (`haute42-s16`).
    #[n(1)]
    pub model_id: Option<WireText<ID_LEN>>,
}

/// The global settings: never in a profile (§7.4).
#[derive(Clone, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct GlobalRecord {
    #[n(0)]
    pub schema: Option<u16>,
    /// The profile slot at boot (0-based).
    #[n(1)]
    pub default_profile: Option<u8>,
    /// The screen theme by its settings ID (`modern-b`).
    #[n(2)]
    pub theme: Option<WireText<ID_LEN>>,
    /// The profile bar inverted. Not set: the theme's own choice.
    #[n(3)]
    pub inverted_bar: Option<bool>,
    /// Not set: the theme's own choice.
    #[n(4)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub sidebar: Option<Sidebar>,
    /// In percent, 0–100.
    #[n(5)]
    pub led_brightness: Option<u8>,
    /// The Fn key's long-hold time, in ms.
    #[n(6)]
    pub fn_hold_ms: Option<u16>,
    /// A layer of the Fn key stays open after a go key too (a profile, a
    /// mode in the picker, save); the adjust keys never close it.
    #[n(7)]
    pub keep_layer_open: Option<bool>,
    /// The quick functions: over the model's defaults, key by key. A
    /// `Favorite` entry is valid but ignored by the firmware since round
    /// 9 (the profiles layer has a key per slot).
    #[n(8)]
    pub quick: Option<KeyMap<QuickFn, MAX_MAP_KEYS>>,
    /// The input mode when no boot key is held.
    #[n(9)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub default_mode: Option<InputMode>,
    /// The boot keys: over the defaults, key by key; `null` removes one.
    #[n(10)]
    pub boot_keys: Option<KeyMap<Option<InputMode>, MAX_BOOT_KEYS>>,
    /// Old (before the split of the effect and the colours, M3): the LED
    /// setting. Read only: it maps to fields 15 and 16 where they are not
    /// set (`leds::old`); a write leaves it out (but `[2, slot]` while
    /// the effect is still the preset's old one).
    #[n(11)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub leds: Option<OldLedSetting>,
    /// Old: the fallback. Read only, as field 11; maps to 17 and 18.
    #[n(12)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub led_fallback: Option<OldLedRef>,
    /// The turbo rate, presses per second (2–30). Not set: 10, the
    /// GP2040-CE fork's default (round 12).
    #[n(13)]
    pub turbo_rate: Option<u8>,
    /// A Fn tap alone cycles the zen mode (when the profile's tap is
    /// `turbo`, the factory one). Not set: on, the behaviour before the
    /// field (round 15).
    #[n(14)]
    pub zen_tap: Option<bool>,
    /// The effect and its speed for every profile. Not set: each
    /// profile's own ("From profile").
    #[n(15)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub led_effect: Option<EffectSpeed>,
    /// The colours for every profile. Not set: each profile's own.
    #[n(16)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub led_colours: Option<LedColours>,
    /// The effect of a profile that names none. Not set: `Pressed` at 50.
    #[n(17)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub effect_fallback: Option<EffectSpeed>,
    /// The colours of a profile that names none (and of a custom preset
    /// that is gone). Not set: the default colours.
    #[n(18)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub colours_fallback: Option<LedColours>,
    /// The pad's name (owner, 2026-11-02): at most 24 bytes of UTF-8.
    /// Not set (or empty): the default name, the model's name and a short
    /// serial ([`crate::pad_name::effective_name`]).
    #[n(19)]
    pub name: Option<WireText<PAD_NAME_LEN>>,
    /// A controller on the host port (M6 part 3, 2026-11-08): off, merge
    /// or relay. Not set: off.
    #[n(20)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub added: Option<Added>,
}

/// A slot's name and cycle flag: a section of its own, so a rename or
/// an enable is one small write, and the profile hash leaves them out
/// (§8.10).
#[derive(Clone, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct ProfileMetaRecord {
    #[n(0)]
    pub schema: Option<u16>,
    /// At most 24 characters and 96 bytes of UTF-8 (2026-11-11; 16 bytes
    /// before).
    #[n(1)]
    pub name: Option<WireText<PROFILE_NAME_LEN>>,
    /// In the profile cycle.
    #[n(2)]
    pub enabled: Option<bool>,
}

/// A profile's content: what the pad does with the keys.
#[derive(Clone, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct ProfileRecord {
    #[n(0)]
    pub schema: Option<u16>,
    /// Key → action, over the model's default map, key by key.
    #[n(1)]
    pub map: Option<KeyMap<KeyAction, MAX_MAP_KEYS>>,
    #[n(2)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub socd: Option<SocdCode>,
    #[n(3)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub dpad_mode: Option<DpadModeCode>,
    #[n(4)]
    pub four_way: Option<bool>,
    /// Swap left and right.
    #[n(5)]
    pub invert_x: Option<bool>,
    /// Swap up and down.
    #[n(6)]
    pub invert_y: Option<bool>,
    /// The Fn key's tap (§7.4): `turbo` (the factory one) is the zen
    /// cycle since round 12, a button or a direction a 50 ms press.
    #[n(7)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub fn_tap: Option<KeyAction>,
    /// The shift layer: Fn + key → action, key by key. A key with no
    /// entry (or `turbo`) toggles its turbo since round 12.
    #[n(8)]
    pub shift: Option<KeyMap<KeyAction, MAX_SHIFT_KEYS>>,
    /// The profile's input mode (§7.4), read only at plug-in. Not set:
    /// the global default mode.
    #[n(9)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub mode: Option<InputMode>,
    /// Old (before the split, M3): the profile's lights. Read only: it
    /// maps to fields 13 and 14 where they are not set (`leds::old`).
    #[n(10)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub leds: Option<OldLedRef>,
    /// The keys with turbo on (round 12), sorted. Not set: none. Start,
    /// Select, Home, Capture and the Fn key are never turbo: the firmware
    /// leaves them out.
    #[n(11)]
    pub turbo: Option<KeySet<MAX_MAP_KEYS>>,
    /// Old (before the split of the effect and the colour, 2026-10-29):
    /// the lights under rumble. Read only: it maps to field 16 where that
    /// is not set (`leds::rumble::old`); a write leaves it out.
    #[n(12)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub rumble_leds: Option<RumbleLeds>,
    /// The profile's effect and its speed. Not set: the global fallback.
    #[n(13)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub led_effect: Option<EffectSpeed>,
    /// The profile's colours. Not set: the global fallback.
    #[n(14)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub led_colours: Option<LedColours>,
    /// The rumble speed (round 20), percent, 0–100: the blink rate band
    /// and the fast effect's speed (`leds::rumble::blink_rates`). Not
    /// set: `DEFAULT_RUMBLE_SPEED` (50).
    #[n(15)]
    pub rumble_speed: Option<u8>,
    /// The lights under rumble (owner, 2026-10-29): the effect, the
    /// colour and the blink's `BlinkBy`, as numbered parts
    /// (`RumbleRecord`). Not set: Blink, no colour, Both.
    #[n(16)]
    pub rumble: Option<RumbleRecord>,
    /// The profile's own key colours (owner, 2026-10-29): a colour and a
    /// brightness step per key, at rest and pressed, over the colours of
    /// field 14 (`leds::keys`). Not set: field 14's colours only.
    #[n(17)]
    pub key_colours: Option<KeyColours>,
    /// The variants that the profile can use (2026-11-11, configuration
    /// §7.1.2): IDs, in the menu's order; the first is the default. Not
    /// set (or empty): the profile plays its own macros section.
    #[n(18)]
    pub variants: Option<IdList<MAX_PROFILE_VARIANTS>>,
    /// The variant layer's favourites (2026-11-11): up to 6 IDs of
    /// `variants`, on B1, B2, B3, B4, R1 and L1.
    #[n(19)]
    pub favourites: Option<IdList<MAX_FAVOURITES>>,
    /// The merge (owner, 2026-11-13): the added controller's buttons and
    /// D-pad join the keys. Not set: on.
    #[n(20)]
    pub added_buttons: Option<bool>,
    /// The merge: the added controller's sticks on, off or swapped. Not
    /// set: on.
    #[n(21)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub added_sticks: Option<AddedSticks>,
    /// The merge: the dead zone of the added controller's sticks, percent,
    /// 0–50. Not set: 10.
    #[n(22)]
    pub added_dead_zone: Option<u8>,
    /// The merge: the added controller's motion to the host. Not set: on.
    #[n(23)]
    pub added_gyro: Option<bool>,
    /// The merge: the host's rumble to the added controller. Not set: on.
    #[n(24)]
    pub added_rumble: Option<bool>,
}

/// A custom LED preset: a section of its own per slot (M2 part H). Since
/// M3's split it is colours only: a colour per key and a pressed colour.
/// The effect and its speed are chosen next to it (a profile's or the
/// global `led_effect`).
#[derive(Clone, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct LedPresetRecord {
    #[n(0)]
    pub schema: Option<u16>,
    /// At most 16 bytes of UTF-8, as a profile name.
    #[n(1)]
    pub name: Option<WireText<NAME_LEN>>,
    /// Key → colour (`0xRRGGBB`). Not over defaults: a key that is not
    /// named is dark.
    #[n(2)]
    pub colours: Option<KeyMap<Rgb, MAX_MAP_KEYS>>,
    /// Unused since M3's split; old records only. The effect for an old
    /// `[1, slot]` value that names this preset. Not set: `Static`. A
    /// host does not write it.
    #[n(3)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub effect: Option<LedEffect>,
    /// Unused since M3's split; old records only: the old effect's speed,
    /// in percent, 0–100. Not set: 50. A host does not write it.
    #[n(4)]
    pub speed: Option<u8>,
    /// The colour under a pressed key. Not set: a lighter tint of the
    /// key's colour.
    #[n(5)]
    pub pressed: Option<Rgb>,
}

impl ModelRecord {
    /// Sets each field that `other` sets (a partial write).
    pub fn merge_from(&mut self, other: &Self) {
        merge!(self, other; schema, model_id);
    }
}

impl GlobalRecord {
    /// Sets each field that `other` sets (a partial write). A map field
    /// replaces the whole map.
    pub fn merge_from(&mut self, other: &Self) {
        merge!(self, other; schema, default_profile, theme, inverted_bar, sidebar, led_brightness,
            fn_hold_ms, keep_layer_open, quick, default_mode, boot_keys, leds, led_fallback, turbo_rate,
            zen_tap, led_effect, led_colours, effect_fallback, colours_fallback, name, added);
    }
}

impl ProfileMetaRecord {
    pub fn merge_from(&mut self, other: &Self) {
        merge!(self, other; schema, name, enabled);
    }
}

impl ProfileRecord {
    /// Sets each field that `other` sets (a partial write). A map field
    /// replaces the whole map.
    pub fn merge_from(&mut self, other: &Self) {
        merge!(self, other; schema, map, socd, dpad_mode, four_way, invert_x, invert_y, fn_tap, shift, mode, leds,
            turbo, rumble_leds, led_effect, led_colours, rumble_speed, rumble, key_colours, variants, favourites,
            added_buttons, added_sticks, added_dead_zone, added_gyro, added_rumble);
    }
}

impl LedPresetRecord {
    /// Sets each field that `other` sets (a partial write). The colour
    /// map is replaced whole.
    pub fn merge_from(&mut self, other: &Self) {
        merge!(self, other; schema, name, colours, effect, speed, pressed);
    }
}
