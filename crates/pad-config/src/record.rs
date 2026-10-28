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

use crate::codes::{DpadModeCode, InputMode, KeyAction, QuickFn, Sidebar, SocdCode};
use crate::keymap::{KeyMap, KeySet};
use crate::leds::{LedEffect, LedRef, LedSetting, Rgb, RumbleLeds};
use crate::text::WireText;
use crate::{ID_LEN, MAX_BOOT_KEYS, MAX_MAP_KEYS, MAX_SHIFT_KEYS, NAME_LEN};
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
    /// The LED setting: from the profile (the default), or one built-in
    /// effect or custom preset for every profile.
    #[n(11)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub leds: Option<LedSetting>,
    /// The lights of a profile that names none (and of a custom preset
    /// that is gone). Not set: `Pressed`, the M1 behaviour.
    #[n(12)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub led_fallback: Option<LedRef>,
    /// The turbo rate, presses per second (2–30). Not set: 10, the
    /// GP2040-CE fork's default (round 12).
    #[n(13)]
    pub turbo_rate: Option<u8>,
    /// A Fn tap alone cycles the zen mode (when the profile's tap is
    /// `turbo`, the factory one). Not set: on, the behaviour before the
    /// field (round 15).
    #[n(14)]
    pub zen_tap: Option<bool>,
}

/// A slot's name and cycle flag: a section of its own, so a rename or
/// an enable is one small write, and the profile hash leaves them out
/// (§8.10).
#[derive(Clone, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct ProfileMetaRecord {
    #[n(0)]
    pub schema: Option<u16>,
    /// At most 16 bytes of UTF-8.
    #[n(1)]
    pub name: Option<WireText<NAME_LEN>>,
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
    /// The profile's lights. Not set: the global fallback.
    #[n(10)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub leds: Option<LedRef>,
    /// The keys with turbo on (round 12), sorted. Not set: none. Start,
    /// Select, Home, Capture and the Fn key are never turbo: the firmware
    /// leaves them out.
    #[n(11)]
    pub turbo: Option<KeySet<MAX_MAP_KEYS>>,
    /// The lights under rumble (M3 part E). Not set: `Dim`.
    #[n(12)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub rumble_leds: Option<RumbleLeds>,
}

/// A custom LED preset: a section of its own per slot (M2 part H). The
/// light engine (M3) runs its effect over its colours.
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
    /// An animation (codes 0–15). Not set: `Static`.
    #[n(3)]
    #[cbor(decode_with = "crate::codes::lenient")]
    pub effect: Option<LedEffect>,
    /// In percent, 0–100. Not set: 50.
    #[n(4)]
    pub speed: Option<u8>,
    /// The colour under a pressed key. Not set: the effect's own.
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
            zen_tap);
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
            turbo, rumble_leds);
    }
}

impl LedPresetRecord {
    /// Sets each field that `other` sets (a partial write). The colour
    /// map is replaced whole.
    pub fn merge_from(&mut self, other: &Self) {
        merge!(self, other; schema, name, colours, effect, speed, pressed);
    }
}
