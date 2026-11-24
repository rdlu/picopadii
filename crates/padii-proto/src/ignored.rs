//! The `ignored` list (design §8.7, guardrail 4): what a staged section
//! holds that this firmware does not know. A record decodes with it
//! skipped; this finds it, so `Done` can name it and the host can warn
//! instead of losing it silently. Three kinds:
//!
//! - a field index the record does not have: `profile[3].#9`;
//! - a key in a key map whose value is an unknown code (an action from a
//!   newer firmware): padii-config's `KeyMap` drops that key, listed as
//!   `profile[3].map[18]` (the key ID, as in a validation error);
//! - a field whose enum code is unknown, which decodes as "not set":
//!   `profile[3].socd`.

use crate::error::FieldPath;
use crate::list::List;
use crate::msg::{MAX_IGNORED, SectionRef};
use core::fmt::Write as _;
use minicbor::Decode;
use minicbor::decode::{Decoder, Error};
use padii_config::{
    Added, AddedSticks, DpadModeCode, EffectSpeed, InputMode, KeyAction, LedColours, LedEffect, OldLedRef,
    OldLedSetting, QuickFn, RumbleLeds, Sidebar, SocdCode,
};

/// The field indexes that this build's records have (padii-config's
/// `record` module; a test checks them against full records).
pub const fn known_fields(section: SectionRef) -> &'static [u64] {
    match section {
        SectionRef::Global => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20],
        SectionRef::ProfileMeta(_) => &[0, 1, 2],
        SectionRef::Profile(_) | SectionRef::GameSlot => {
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24]
        }
        SectionRef::LedPreset(_) => &[0, 1, 2, 3, 4, 5],
        SectionRef::ModelId => &[0, 1],
        SectionRef::Model => &[0, 1, 2, 3, 4, 5, 6, 7, 8],
        // padii-config's `images`. An action is an array: a later item in it
        // is skipped and not listed. The splash is raw bytes.
        SectionRef::Labels(_) | SectionRef::GameLabels => &[0, 1, 2],
        SectionRef::Screen(_) | SectionRef::GameScreen => &[0, 1, 2, 3],
        SectionRef::Splash(_) | SectionRef::GameSplash => &[],
        // padii-config's `macros` (2026-11-10). A macro's map and a step's
        // array are inside field 1: a later field there is skipped and not
        // listed.
        SectionRef::Macros(_) | SectionRef::GameMacros => &[0, 1],
        // padii-config's `variant` (2026-11-11); keys 4 and 5, the key map
        // overlay, since 2026-11-24.
        SectionRef::Variant(_) => &[0, 1, 2, 3, 4, 5],
    }
}

/// Reads one value; `Ok(true)` when it is an enum code this build does
/// not know (the decoder is then after the value).
type Check = fn(&mut Decoder<'_>) -> Result<bool, Error>;

fn unknown<T: for<'b> Decode<'b, ()>>(d: &mut Decoder<'_>) -> Result<bool, Error> {
    let at = d.position();
    match Option::<T>::decode(d, &mut ()) {
        Ok(_) => Ok(false),
        Err(e) if e.is_unknown_variant() => {
            d.set_position(at);
            d.skip()?;
            Ok(true)
        }
        Err(e) => Err(e),
    }
}

#[derive(Clone, Copy)]
enum Kind {
    /// One coded value.
    Code(Check),
    /// A key map `{ key ID: coded value }`.
    Map(Check),
}

/// The fields of a section whose values hold enum codes: index, name (as
/// in a validation error's path), kind.
fn coded_fields(section: SectionRef) -> &'static [(u64, &'static str, Kind)] {
    match section {
        SectionRef::Global => &[
            (4, "sidebar", Kind::Code(unknown::<Sidebar>)),
            (8, "quick", Kind::Map(unknown::<QuickFn>)),
            (9, "default_mode", Kind::Code(unknown::<InputMode>)),
            (10, "boot_keys", Kind::Map(unknown::<InputMode>)),
            (11, "leds", Kind::Code(unknown::<OldLedSetting>)),
            (12, "led_fallback", Kind::Code(unknown::<OldLedRef>)),
            (15, "led_effect", Kind::Code(unknown::<EffectSpeed>)),
            (16, "led_colours", Kind::Code(unknown::<LedColours>)),
            (17, "effect_fallback", Kind::Code(unknown::<EffectSpeed>)),
            (18, "colours_fallback", Kind::Code(unknown::<LedColours>)),
            (20, "added", Kind::Code(unknown::<Added>)),
        ],
        SectionRef::Profile(_) | SectionRef::GameSlot => &[
            (1, "map", Kind::Map(unknown::<KeyAction>)),
            (2, "socd", Kind::Code(unknown::<SocdCode>)),
            (3, "dpad_mode", Kind::Code(unknown::<DpadModeCode>)),
            (7, "fn_tap", Kind::Code(unknown::<KeyAction>)),
            (8, "shift", Kind::Map(unknown::<KeyAction>)),
            (10, "leds", Kind::Code(unknown::<OldLedRef>)),
            (12, "rumble_leds", Kind::Code(unknown::<RumbleLeds>)),
            (13, "led_effect", Kind::Code(unknown::<EffectSpeed>)),
            (14, "led_colours", Kind::Code(unknown::<LedColours>)),
            (21, "added_sticks", Kind::Code(unknown::<AddedSticks>)),
        ],
        SectionRef::LedPreset(_) => &[(3, "effect", Kind::Code(unknown::<LedEffect>))],
        SectionRef::ProfileMeta(_)
        | SectionRef::ModelId
        | SectionRef::Model
        | SectionRef::Labels(_)
        | SectionRef::GameLabels
        | SectionRef::Screen(_)
        | SectionRef::GameScreen
        | SectionRef::Splash(_)
        | SectionRef::GameSplash
        | SectionRef::Macros(_)
        | SectionRef::GameMacros
        | SectionRef::Variant(_) => &[],
    }
}

/// The path of a section in an `ignored` entry: `global`, `profile[3]`,
/// `profile[3].meta`, `game`, `model`, `led_preset[3]`.
fn prefix(section: SectionRef, s: &mut heapless::String<{ crate::error::PATH_LEN }>) {
    let _ = match section {
        SectionRef::Global => s.write_str("global"),
        SectionRef::ProfileMeta(n) => write!(s, "profile[{n}].meta"),
        SectionRef::Profile(n) => write!(s, "profile[{n}]"),
        SectionRef::GameSlot => s.write_str("game"),
        SectionRef::ModelId => s.write_str("model"),
        SectionRef::Model => s.write_str("model_data"),
        SectionRef::LedPreset(n) => write!(s, "led_preset[{n}]"),
        SectionRef::Labels(n) => write!(s, "labels[{n}]"),
        SectionRef::Screen(n) => write!(s, "screen[{n}]"),
        SectionRef::Splash(n) => write!(s, "splash[{n}]"),
        SectionRef::GameLabels => s.write_str("game.labels"),
        SectionRef::GameScreen => s.write_str("game.screen"),
        SectionRef::GameSplash => s.write_str("game.splash"),
        SectionRef::Macros(n) => write!(s, "macros[{n}]"),
        SectionRef::GameMacros => s.write_str("game.macros"),
        SectionRef::Variant(n) => write!(s, "variant[{n}]"),
    };
}

/// What a write holds that this firmware does not know: `Done`'s
/// `ignored` and `ignored_more`.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Ignored {
    /// The first [`MAX_IGNORED`] paths.
    pub paths: List<FieldPath, MAX_IGNORED>,
    /// More were found than `paths` holds; the rest are not listed.
    pub more: bool,
}

impl Ignored {
    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }
}

fn push(out: &mut Ignored, section: SectionRef, rest: core::fmt::Arguments<'_>) {
    let mut s = heapless::String::new();
    prefix(section, &mut s);
    let _ = s.write_fmt(rest);
    if out.paths.push(padii_config::WireText::Ok(s)).is_err() {
        out.more = true;
    }
}

/// What a section's bytes (a CBOR map) hold that this firmware does not
/// know, in the order of the bytes; at most [`MAX_IGNORED`] (the first
/// ones), and `more` when there were more:
///
/// - an unknown field index as `<section>.#<index>` (`<section>.#?` for a
///   key that is not a small number);
/// - a key-map entry with an unknown code as `<section>.<field>[<key ID>]`;
/// - a field with an unknown code as `<section>.<field>`.
pub fn ignored_fields(section: SectionRef, bytes: &[u8]) -> Result<Ignored, Error> {
    if matches!(section, SectionRef::Splash(_) | SectionRef::GameSplash) {
        // Raw bytes, no fields.
        return Ok(Ignored::default());
    }
    let known = known_fields(section);
    let coded = coded_fields(section);
    let mut out = Ignored::default();
    let mut d = Decoder::new(bytes);
    let len = d.map()?.ok_or_else(|| Error::message("a map of indefinite length"))?;
    for _ in 0..len {
        let at = d.position();
        let key = d.u64().ok();
        let Some(k) = key else {
            d.set_position(at);
            d.skip()?;
            d.skip()?;
            push(&mut out, section, format_args!(".#?"));
            continue;
        };
        if !known.contains(&k) {
            d.skip()?;
            push(&mut out, section, format_args!(".#{k}"));
            continue;
        }
        match coded.iter().find(|(i, _, _)| *i == k) {
            None => d.skip()?,
            Some((_, name, Kind::Code(check))) => {
                if check(&mut d)? {
                    push(&mut out, section, format_args!(".{name}"));
                }
            }
            Some((_, name, Kind::Map(check))) => {
                if d.datatype()? == minicbor::data::Type::Null {
                    d.skip()?;
                    continue;
                }
                let n = d.map()?.ok_or_else(|| Error::message("a key map of indefinite length"))?;
                for _ in 0..n {
                    let key_id = d.u8()?;
                    if check(&mut d)? {
                        push(&mut out, section, format_args!(".{name}[{key_id}]"));
                    }
                }
            }
        }
    }
    Ok(out)
}
