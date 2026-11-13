//! A variant (configuration §7.1.2, owner 2026-11-11): a named list of up
//! to 16 macros, for example the moves of one character. A profile with a
//! `variants` list takes `macro-n` from its active variant, not from its
//! own macros section. A variant has an ID from 0 to 255 and lives in a
//! flash area of its own, not in the settings map: it is saved at once
//! and `Save` and `Revert` do not touch it.
//!
//! **CBOR**: `{0: schema, 1: name, ? 2: short, 3: [* macro / null]}`. The
//! macro list has the format of the macros section's field 1
//! ([`crate::macros`]), with no change. The name is at most
//! [`VARIANT_NAME_CHARS`] characters and [`VARIANT_NAME_LEN`] bytes; the
//! short name, for the variant layer's labels, at most
//! [`VARIANT_SHORT_LEN`] bytes. Keys 4 and 5 stay free for a key map
//! overlay later. A reader skips an unknown field.
//!
//! **The limits**: 16 macros, 128 steps, [`MAX_VARIANT_LEN`] bytes. As
//! for the macros, the pad keeps the canonical encoding of the decoded
//! record, and the CRC-32 of those bytes is the variant's hash.
//!
//! The record is about 1.8 KB: decode it in place
//! ([`decode_variant_into`]) into a record that lives in a static.

use crate::macros::{MacroError, MacrosRecord, decode_list, definite};
use crate::section::{CodecError, Record};
use crate::text::{WireText, char_count};
use crate::{MAX_VARIANT_LEN, SCHEMA_VERSION, VARIANT_NAME_CHARS, VARIANT_NAME_LEN, VARIANT_SHORT_LEN};
use core::fmt;
use heapless::Vec;
use minicbor::decode::{self, Decoder};
use minicbor::encode::{self, Encoder, Write};
use minicbor::{Decode, Encode};

/// A variant: its name, its short name and its macros.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct VariantRecord {
    pub schema: Option<u16>,
    /// The name as it came; empty when the record has none (the check
    /// refuses that).
    pub name: WireText<VARIANT_NAME_LEN>,
    /// The short name for the variant layer's labels. `None`: the start
    /// of the name.
    pub short: Option<WireText<VARIANT_SHORT_LEN>>,
    /// The macros, by index. Their own `schema` is not used.
    pub macros: MacrosRecord,
}

impl Default for VariantRecord {
    fn default() -> Self {
        Self::new()
    }
}

/// Why a variant does not pass the check of a write.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VariantError {
    /// No name, or an empty one.
    NoName,
    /// A name over [`VARIANT_NAME_CHARS`] characters or
    /// [`VARIANT_NAME_LEN`] bytes.
    NameTooLong,
    /// A short name over [`VARIANT_SHORT_LEN`] bytes.
    ShortTooLong,
    /// A macro that does not pass its check.
    Macro(MacroError),
}

impl fmt::Display for VariantError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoName => f.write_str("a variant with no name"),
            Self::NameTooLong => write!(f, "longer than {VARIANT_NAME_CHARS} characters or {VARIANT_NAME_LEN} bytes"),
            Self::ShortTooLong => write!(f, "longer than {VARIANT_SHORT_LEN} bytes"),
            Self::Macro(e) => e.fmt(f),
        }
    }
}

impl VariantRecord {
    /// No name and no macro, with this build's schema version.
    pub const fn new() -> Self {
        let mut macros = MacrosRecord::new();
        macros.schema = None;
        Self { schema: Some(SCHEMA_VERSION), name: WireText::Ok(heapless::String::new()), short: None, macros }
    }

    /// The name; empty when it came in too long.
    pub fn name(&self) -> &str {
        self.name.as_str().unwrap_or("")
    }

    /// The label of the variant layer's key: the short name, else the
    /// start of the name (at most [`VARIANT_SHORT_LEN`] bytes, cut at a
    /// character's boundary).
    pub fn label(&self) -> &str {
        if let Some(s) = self.short.as_ref().and_then(WireText::as_str).filter(|s| !s.is_empty()) {
            return s;
        }
        let name = self.name();
        let mut end = name.len().min(VARIANT_SHORT_LEN);
        while !name.is_char_boundary(end) {
            end -= 1;
        }
        &name[..end]
    }

    /// The check of a write over the channel: a name of 1 to 20
    /// characters, a short name that fits, and macros that pass
    /// [`MacrosRecord::check`].
    pub fn check(&self) -> Result<(), VariantError> {
        match &self.name {
            WireText::TooLong(_) => return Err(VariantError::NameTooLong),
            WireText::Ok(s) if s.is_empty() => return Err(VariantError::NoName),
            WireText::Ok(s) if char_count(s) > VARIANT_NAME_CHARS => return Err(VariantError::NameTooLong),
            WireText::Ok(_) => {}
        }
        if let Some(WireText::TooLong(_)) = self.short {
            return Err(VariantError::ShortTooLong);
        }
        self.macros.check().map_err(VariantError::Macro)
    }
}

impl<C> Encode<C> for VariantRecord {
    fn encode<W: Write>(&self, e: &mut Encoder<W>, ctx: &mut C) -> Result<(), encode::Error<W::Error>> {
        e.map(u64::from(self.schema.is_some()) + 2 + u64::from(self.short.is_some()))?;
        if let Some(s) = self.schema {
            e.u8(0)?.u16(s)?;
        }
        e.u8(1)?;
        self.name.encode(e, ctx)?;
        if let Some(s) = &self.short {
            e.u8(2)?;
            s.encode(e, ctx)?;
        }
        e.u8(3)?;
        self.macros.encode_list(e)
    }
}

/// Reads one record into `rec`; it clears `rec` first.
fn decode_into(d: &mut Decoder<'_>, rec: &mut VariantRecord) -> Result<(), decode::Error> {
    rec.schema = None;
    rec.name = WireText::Ok(heapless::String::new());
    rec.short = None;
    rec.macros.clear();
    let mut seen_list = false;
    for _ in 0..definite(d.map()?)? {
        match d.u64()? {
            0 => rec.schema = Some(d.u16()?),
            1 => rec.name = WireText::decode(d, &mut ())?,
            2 => rec.short = Some(WireText::decode(d, &mut ())?),
            3 if !seen_list => {
                seen_list = true;
                decode_list(d, &mut rec.macros)?;
            }
            3 => return Err(decode::Error::message("two macro lists")),
            _ => d.skip()?,
        }
    }
    Ok(())
}

impl<'b, C> Decode<'b, C> for VariantRecord {
    fn decode(d: &mut Decoder<'b>, _: &mut C) -> Result<Self, decode::Error> {
        let mut rec = Self::new();
        decode_into(d, &mut rec)?;
        Ok(rec)
    }
}

impl Record for VariantRecord {
    const MAX_LEN: usize = MAX_VARIANT_LEN;
}

/// Decodes all of `bytes` into `rec`, in place (the record is about
/// 1.8 KB: keep it in a static on a small stack). After an error, `rec`
/// holds a part of the bytes.
pub fn decode_variant_into(bytes: &[u8], rec: &mut VariantRecord) -> Result<(), CodecError> {
    if bytes.len() > MAX_VARIANT_LEN {
        return Err(CodecError::TooLarge);
    }
    let mut d = Decoder::new(bytes);
    decode_into(&mut d, rec).map_err(CodecError::Decode)?;
    if d.position() != bytes.len() {
        return Err(CodecError::TrailingBytes);
    }
    Ok(())
}

/// The bytes of `rec` as the pad keeps them: the canonical encoding, at
/// most [`MAX_VARIANT_LEN`] bytes.
pub fn encode_variant(rec: &VariantRecord, buf: &mut [u8]) -> Result<usize, CodecError> {
    let n = crate::section::encode_section(rec, buf)?;
    if n > MAX_VARIANT_LEN {
        return Err(CodecError::TooLarge);
    }
    Ok(n)
}

/// A list of variant IDs (a profile's `variants` and `favourites`): a CBOR
/// byte string, one byte for each ID, at most `N` bytes. A longer one
/// does not decode. Bytes, not an array: 128 IDs take 130 bytes, where
/// an array takes up to 259 (an ID of 24 or more is two bytes in CBOR),
/// so the largest profile stays in its 1024 bytes.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct IdList<const N: usize>(pub Vec<u8, N>);

impl<const N: usize> IdList<N> {
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    /// The list of `ids`; `None` when they are more than `N`.
    pub fn of(ids: &[u8]) -> Option<Self> {
        Vec::from_slice(ids).ok().map(Self)
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }

    /// The first ID that is in the list twice.
    pub fn duplicate(&self) -> Option<u8> {
        let ids = &self.0;
        (0..ids.len()).find_map(|i| ids[..i].contains(&ids[i]).then_some(ids[i]))
    }
}

impl<C, const N: usize> Encode<C> for IdList<N> {
    fn encode<W: Write>(&self, e: &mut Encoder<W>, _: &mut C) -> Result<(), encode::Error<W::Error>> {
        e.bytes(&self.0)?.ok()
    }
}

impl<'b, C, const N: usize> Decode<'b, C> for IdList<N> {
    fn decode(d: &mut Decoder<'b>, _: &mut C) -> Result<Self, decode::Error> {
        let at = d.position();
        let ids = d.bytes()?;
        Vec::from_slice(ids).map(Self).map_err(|_| decode::Error::message("too many variant IDs").at(at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode_section;
    use crate::macros::Macro;
    use crate::step::Step;

    fn named(name: &str) -> VariantRecord {
        VariantRecord { name: WireText::new(name).unwrap(), ..VariantRecord::new() }
    }

    #[test]
    fn the_round_trip_and_the_fields() {
        let mut v = named("UMK3 Scorpion");
        v.short = WireText::new("Scorp");
        let steps = [Step::pause(5)];
        v.macros.push(None).unwrap();
        v.macros.push(Some(Macro { name: "Spear", ..Macro::once(&steps) })).unwrap();
        let mut buf = [0u8; MAX_VARIANT_LEN];
        let n = encode_variant(&v, &mut buf).unwrap();
        let back: VariantRecord = decode_section(&buf[..n]).unwrap();
        assert_eq!(back, v);
        assert_eq!(back.macros.get(1).unwrap().name, "Spear");
        assert_eq!(v.label(), "Scorp");
        assert_eq!(v.check(), Ok(()));
        // In place, over an older record.
        let mut r = named("old");
        r.macros.push(Some(Macro::once(&steps))).unwrap();
        decode_variant_into(&buf[..n], &mut r).unwrap();
        assert_eq!(r, v);
    }

    #[test]
    fn the_label_is_the_start_of_the_name() {
        assert_eq!(named("Sub-Zero").label(), "Sub-Ze");
        // "Kitana" is 6 bytes; "Ñandú" cuts at a character.
        assert_eq!(named("Kitana").label(), "Kitana");
        assert_eq!(named("ÑandúÑ").label(), "Ñand");
    }

    #[test]
    fn the_check() {
        assert_eq!(VariantRecord::new().check(), Err(VariantError::NoName));
        assert_eq!(named("12345678901234567890").check(), Ok(()));
        assert_eq!(named("123456789012345678901").check(), Err(VariantError::NameTooLong));
        // 20 characters of 4 bytes: 80 bytes, valid.
        assert_eq!(named(&"😀".repeat(20)).check(), Ok(()));
        let long = VariantRecord { name: WireText::TooLong(81), ..VariantRecord::new() };
        assert_eq!(long.check(), Err(VariantError::NameTooLong));
        let short = VariantRecord { short: Some(WireText::TooLong(7)), ..named("x") };
        assert_eq!(short.check(), Err(VariantError::ShortTooLong));
        let mut bad = named("x");
        bad.macros.push(Some(Macro::once(&[]))).unwrap();
        assert!(matches!(bad.check(), Err(VariantError::Macro(_))));
    }

    #[test]
    fn id_lists() {
        let l = IdList::<6>::of(&[3, 1, 3]).unwrap();
        assert_eq!(l.duplicate(), Some(3));
        assert!(IdList::<2>::of(&[1, 2, 3]).is_none());
        // h'010203' as an IdList<2>: too many.
        assert!(minicbor::decode::<IdList<2>>(&[0x43, 1, 2, 3]).is_err());
        assert_eq!(minicbor::decode::<IdList<6>>(&[0x42, 0xFF, 0]).unwrap().as_slice(), &[255, 0]);
        // An array is not a list of IDs.
        assert!(minicbor::decode::<IdList<6>>(&[0x81, 0]).is_err());
    }
}
