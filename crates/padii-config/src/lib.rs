//! The config schema (design §7.1): the model ID, the global settings and
//! the profiles, and their CBOR encoding (§7.2, §8.4).
//!
//! Two kinds of type:
//!
//! - **Records** ([`record`]): what goes to flash and over the channel.
//!   Every setting is an `Option`, so "not sent" is never "zero" (§8.4).
//!   Each field has a fixed index; an index is never reused. A record
//!   decodes with unknown fields skipped and missing fields as `None`.
//! - **Resolved types** ([`Global`], [`ProfileMeta`], [`Profile`]): what
//!   the firmware runs, with every default filled in from the model
//!   ([`factory`]). `resolve` validates a record against the model and
//!   fills the gaps; `to_record` gives the full record back.
//!
//! One record per section ([`SectionId`]): the model ID, the global
//! settings, and for each of the 16 slots a profile's metadata (name and
//! cycle flag) and its content. The RAM-only game slot has a content
//! section that is never stored. Up to 16 custom LED presets are
//! sections of their own ([`leds`]). [`section`] encodes and decodes one
//! section into a caller's buffer; the storage layer sees only "section
//! key + bytes". The game screen's sections of a slot (the labels, the
//! icons and the splash) are not in the settings map: [`images`].
//! The macros of a slot ([`macros`], decision 2026-11-10) are a section
//! of their own in the settings map; the game slot's stay in RAM.
//! A variant ([`variant`], 2026-11-11) is a named list of macros with its
//! own ID, in a flash area of its own: not a section of the settings map.
//!
//! No hardware, no flash, no allocator.

#![no_std]
#![warn(clippy::unwrap_used)]
#![cfg_attr(not(test), warn(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap))]

#[cfg(test)]
extern crate std;

pub mod added;
pub mod codes;
pub mod crc;
pub mod error;
pub mod factory;
pub mod images;
pub mod keyed;
pub mod keymap;
pub mod leds;
pub mod macros;
pub mod pad_name;
pub mod record;
pub mod resolve;
pub mod section;
pub mod step;
pub mod text;
pub mod variant;

pub use added::{AddedSettings, DEFAULT_ADDED_DEAD_ZONE, MAX_ADDED_DEAD_ZONE};
pub use codes::{
    Added, AddedSticks, Button, Direction, DpadModeCode, Host, InputMode, KeyAction, QuickFn, Sidebar, SocdCode,
};
pub use error::{ConfigError, ErrorKind};
pub use factory::{factory_default, factory_global, factory_meta};
pub use images::{ImagePart, LabelsRecord, ScreenRecord};
pub use keyed::Keyed;
pub use keymap::{KeyBits, KeyMap, KeySet};
pub use leds::{
    BlinkBy, ColourSet, DEFAULT_LED_SPEED, DEFAULT_RUMBLE_COLOUR, DEFAULT_RUMBLE_SPEED, EffectChoice, EffectSpeed,
    KeyColours, KeyLed, LedChoice, LedColours, LedEffect, LedPreset, MAX_LED_PRESETS, MAX_LED_SPEED, MAX_RUMBLE_SPEED,
    OldLedCode, OldLedRef, OldLedSetting, Rgb, Rumble, RumbleColour, RumbleEffect, RumbleLeds, RumbleRecord,
    SolidColour, key_colours, resolve_leds,
};
pub use macros::{Again, Macro, MacroError, MacroErrorKind, MacrosRecord, decode_macros_into, encode_macros};
pub use pad_name::{EFFECTIVE_NAME_LEN, effective_name};
pub use record::{GlobalRecord, LedPresetRecord, ModelRecord, ProfileMetaRecord, ProfileRecord};
pub use resolve::{Global, Profile, ProfileMeta, SPECIAL_KEYS, resolve_model, turbo_able};
pub use section::{CodecError, Record, Section, SectionId, Slot, decode_section, encode_section};
pub use step::{Step, StepError};
pub use text::{WireText, char_count};
pub use variant::{
    IdList, OverlayError, OverlayErrorKind, OverlayField, VariantError, VariantRecord, decode_variant_into,
    encode_variant,
};

/// The schema version that this build writes into every record. Fields
/// are added without a new version (§8.4); the version changes only if
/// a field's meaning ever changes.
pub const SCHEMA_VERSION: u16 = 1;

/// Profile slots in storage (decided 2026-10-25). The game slot is extra.
pub const MAX_PROFILES: usize = 16;

/// A short name: an LED preset's, a choice's (§8.10). At most 16 bytes
/// of UTF-8. A longer name is refused by validation, never truncated.
/// A profile name was this short until 2026-11-11.
pub const NAME_LEN: usize = 16;

/// A profile name (owner, 2026-11-11; configuration §7.1.2): at most
/// [`PROFILE_NAME_CHARS`] Unicode characters and this many bytes of
/// UTF-8. A name of 16 bytes or fewer (the limit before) stays valid.
pub const PROFILE_NAME_LEN: usize = 96;
/// A profile name's limit in characters.
pub const PROFILE_NAME_CHARS: usize = 24;

/// A variant's name (owner, 2026-11-11): at most
/// [`VARIANT_NAME_CHARS`] Unicode characters and this many bytes.
pub const VARIANT_NAME_LEN: usize = 80;
/// A variant name's limit in characters.
pub const VARIANT_NAME_CHARS: usize = 20;
/// A variant's short name, for the variant layer's labels: bytes.
pub const VARIANT_SHORT_LEN: usize = 6;
/// A macro's name (`?3`, 2026-11-11): bytes.
pub const MACRO_NAME_LEN: usize = 12;
/// The variant IDs: 0 to 255 (owner, 2026-11-11).
pub const MAX_VARIANTS: usize = 256;
/// The variant IDs in a profile's `variants` list.
pub const MAX_PROFILE_VARIANTS: usize = 128;
/// The variant IDs in a profile's `favourites` list: the variant
/// layer's six keys.
pub const MAX_FAVOURITES: usize = 6;

/// The pad's name (global field 19, owner 2026-11-02): at most 24 bytes
/// of UTF-8. A longer name is refused by validation, never truncated.
pub const PAD_NAME_LEN: usize = 24;

/// A theme ID (`modern-b`) or a model ID (`haute42-s16`): at most 24
/// bytes (`haute42-emotion-17` is 18).
pub const ID_LEN: usize = 24;

/// Keys in a profile's pin map, in the quick-function map. More than any
/// Haute42 model has (the S16 has 21).
pub const MAX_MAP_KEYS: usize = 32;

/// Keys with an entry of their own in a profile's key colours (field
/// 17). The S16 has 21 keys; a model with more lights the others with
/// the default entry. 24, not [`MAX_MAP_KEYS`]: the longest profile must
/// fit [`MAX_PROFILE_LEN`] (decision 2026-10-29).
pub const MAX_KEY_COLOURS: usize = 24;

/// Keys in a profile's shift layer.
pub const MAX_SHIFT_KEYS: usize = 16;

/// Boot keys.
pub const MAX_BOOT_KEYS: usize = 8;

/// Macros in a profile: the indexes 0–15 of the key action `[11, i]`
/// (decision 2026-11-10). The player's limit too.
pub const MAX_MACROS: usize = padii_core::macros::MAX_MACROS;

/// Steps in one macros section, all its macros together. The bytes
/// ([`MAX_MACROS_LEN`]) stop a section first: 128 of the shortest steps
/// take 521 bytes. The player's limit too.
pub const MAX_MACRO_STEPS: usize = padii_core::macros::MAX_MACRO_STEPS;

/// The largest encoded section of each kind, with every field set and
/// every list full (the `sizes` tests check them).
/// A profile is 1024 bytes since field 17 (2026-10-29; 600 before): the
/// largest value of the settings storage.
pub const MAX_PROFILE_LEN: usize = 1024;
pub const MAX_GLOBAL_LEN: usize = 512;
/// 112 since the profile name of 96 bytes (2026-11-11; 32 before).
pub const MAX_META_LEN: usize = 112;
pub const MAX_MODEL_LEN: usize = 40;
pub const MAX_LED_PRESET_LEN: usize = 320;
/// The macros of one slot (decision 2026-11-10, configuration §7.2):
/// the limit that counts. 16 slots of 512 bytes keep the worst case of
/// the settings storage under the map's room (padii-store's `budget`
/// test).
pub const MAX_MACROS_LEN: usize = 512;
/// A variant (2026-11-11, configuration §7.1.2): its name and its
/// macros, twice a profile's macros. The limit that counts, as for the
/// macros. Not a section of the settings map: the variants area.
pub const MAX_VARIANT_LEN: usize = 1024;
/// The largest section of any kind: a buffer this long holds any one.
pub const MAX_SECTION_LEN: usize = MAX_PROFILE_LEN;
const _: () = assert!(MAX_VARIANT_LEN <= MAX_SECTION_LEN);

/// The default theme (owner, 2026-10-25).
pub const DEFAULT_THEME: &str = "modern-b";

/// The Fn key's long-hold time, in ms: default and limits (§7.4). The
/// hold opens the menu; 3 s since 2026-10-26 (owner; 5 s before, so a
/// record saved then keeps 5000: it is a setting).
pub const DEFAULT_FN_HOLD_MS: u16 = 3000;
pub const MIN_FN_HOLD_MS: u16 = 500;
pub const MAX_FN_HOLD_MS: u16 = 10_000;

/// The turbo rate, presses per second: the default (the GP2040-CE
/// fork's) and the limits (round 12).
pub const DEFAULT_TURBO_RATE: u8 = padii_core::turbo::DEFAULT_RATE;
/// A Fn tap cycles the zen mode unless the global setting says not
/// (round 15).
pub const DEFAULT_ZEN_TAP: bool = true;
pub const MIN_TURBO_RATE: u8 = padii_core::turbo::MIN_RATE;
pub const MAX_TURBO_RATE: u8 = padii_core::turbo::MAX_RATE;

/// The LED brightness, in percent of the perceived brightness (CIE L*:
/// 10 looks like a tenth of full). The default gives the light of the
/// M1 build: L* 67 is 37 % of the light (the pressed white, 93 of 255).
pub const DEFAULT_LED_BRIGHTNESS: u8 = 67;
pub const MAX_LED_BRIGHTNESS: u8 = 100;
