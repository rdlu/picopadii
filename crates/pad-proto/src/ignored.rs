//! The `ignored` list (design §8.7, guardrail 4): the fields of a staged
//! section that this firmware does not know. A record decodes with them
//! skipped; this finds them, so `Done` can name them and the host can
//! warn instead of losing them silently.
//!
//! Only a section's own fields: an unknown action code inside a key map
//! drops that key (pad-config's `KeyMap`) and is not listed yet.

use crate::error::FieldPath;
use crate::list::List;
use crate::msg::{MAX_IGNORED, SectionRef};
use core::fmt::Write as _;
use minicbor::decode::{Decoder, Error};

/// The field indexes that this build's records have (pad-config's
/// `record` module; a test checks them against full records).
pub const fn known_fields(section: SectionRef) -> &'static [u64] {
    match section {
        SectionRef::Global => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
        SectionRef::ProfileMeta(_) => &[0, 1, 2],
        // 9 is kept for the profile's input mode (M2 part D).
        SectionRef::Profile(_) | SectionRef::GameSlot => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 10],
        SectionRef::LedPreset(_) => &[0, 1, 2, 3, 4, 5],
        SectionRef::ModelId => &[0, 1],
        SectionRef::Model => &[0, 1, 2, 3, 4, 5, 6, 7, 8],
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
    };
}

/// The fields in a section's bytes (a CBOR map) that this firmware does
/// not know, as `<section>.#<index>`; at most [`MAX_IGNORED`] (the first
/// ones). A key that is not a small number is listed as `<section>.#?`.
pub fn ignored_fields(section: SectionRef, bytes: &[u8]) -> Result<List<FieldPath, MAX_IGNORED>, Error> {
    let known = known_fields(section);
    let mut out = List::new();
    let mut d = Decoder::new(bytes);
    let len = d.map()?.ok_or_else(|| Error::message("a map of indefinite length"))?;
    for _ in 0..len {
        let at = d.position();
        let key = d.u64().ok();
        if key.is_none() {
            d.set_position(at);
            d.skip()?;
        }
        d.skip()?;
        if key.is_some_and(|k| known.contains(&k)) || out.is_full() {
            continue;
        }
        let mut s = heapless::String::new();
        prefix(section, &mut s);
        let _ = match key {
            Some(k) => write!(s, ".#{k}"),
            None => s.write_str(".#?"),
        };
        let _ = out.push(pad_config::WireText::Ok(s));
    }
    Ok(out)
}
