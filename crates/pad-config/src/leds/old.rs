//! The LED values from before the split of the effect and the colours
//! (M2 part H to round 18): a profile's field 10 and the global fields
//! 11 and 12. They still decode, and each maps to an effect and colours
//! with the same look:
//!
//! | Old value | Effect | Colours |
//! |---|---|---|
//! | `[0, 0–4]` an effect | that effect at 50 | `Default` |
//! | `[0, 16–28]` a colour set | `Pressed` at 50 (the old sets tinted a pressed key) | that set |
//! | `[1, slot]` a custom preset | the preset's old effect and speed (`Static` at 50 if not set) | the preset |
//!
//! The global `[0]` ("From profile") maps to neither: each profile's
//! own. A new field at the same level wins over the old one. Nothing
//! writes the old fields again, but for the one value that needs the
//! preset to resolve (`[1, slot]` as the effect,
//! [`EffectChoice::OfPreset`]).

use super::{ColourSet, EffectChoice, EffectSpeed, LedColours, LedEffect, check_slot};
use crate::error::ConfigError;
use crate::section::SectionId;
use minicbor::decode::{self, Decoder};
use minicbor::encode::{self, Encoder, Write};
use minicbor::{Decode, Encode};

/// An old built-in code: an effect (0–15) or a colour set (16 up). CBOR:
/// the code, as the two enums have it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OldLedCode {
    Effect(LedEffect),
    Set(ColourSet),
}

impl OldLedCode {
    pub const fn code(self) -> u8 {
        match self {
            Self::Effect(e) => e.code(),
            Self::Set(s) => s.code(),
        }
    }
}

impl<C> Encode<C> for OldLedCode {
    fn encode<W: Write>(&self, e: &mut Encoder<W>, _: &mut C) -> Result<(), encode::Error<W::Error>> {
        e.u8(self.code())?.ok()
    }
}

impl<'b, C> Decode<'b, C> for OldLedCode {
    /// An unknown code is an unknown variant: the record field reads as
    /// "not set" (`codes::lenient`).
    fn decode(d: &mut Decoder<'b>, _: &mut C) -> Result<Self, decode::Error> {
        let at = d.position();
        let n = d.u32()?;
        let found = LedEffect::ALL
            .into_iter()
            .find(|e| u32::from(e.code()) == n)
            .map(Self::Effect)
            .or_else(|| ColourSet::ALL.into_iter().find(|s| u32::from(s.code()) == n).map(Self::Set));
        found.ok_or_else(|| decode::Error::unknown_variant(i64::from(n)).at(at))
    }
}

/// The old profile `leds` and global `led_fallback`. CBOR: `[0, code]`
/// or `[1, slot]`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(flat)]
pub enum OldLedRef {
    #[n(0)]
    Builtin(#[n(0)] OldLedCode),
    /// A custom preset slot, 0-based.
    #[n(1)]
    Custom(#[n(0)] u8),
}

/// The old global `leds`. CBOR: `[0]`, `[1, code]` or `[2, slot]`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(flat)]
pub enum OldLedSetting {
    /// Each profile's own.
    #[n(0)]
    FromProfile,
    #[n(1)]
    Builtin(#[n(0)] OldLedCode),
    #[n(2)]
    Custom(#[n(0)] u8),
}

impl OldLedRef {
    /// The effect and the colours with the same look (the module's
    /// table). A slot out of range is refused at `field`.
    pub fn split(self, section: SectionId, field: &'static str) -> Result<(EffectChoice, LedColours), ConfigError> {
        Ok(match self {
            Self::Builtin(OldLedCode::Effect(e)) => (EffectChoice::Effect(EffectSpeed::new(e)), LedColours::Default),
            Self::Builtin(OldLedCode::Set(s)) => (EffectChoice::Effect(EffectSpeed::DEFAULT), LedColours::Set(s)),
            Self::Custom(n) => {
                check_slot(n, section, field)?;
                (EffectChoice::OfPreset(n), LedColours::Custom(n))
            }
        })
    }
}

impl OldLedSetting {
    /// As [`OldLedRef::split`]; `None` for "From profile".
    pub fn split(
        self,
        section: SectionId,
        field: &'static str,
    ) -> Result<Option<(EffectChoice, LedColours)>, ConfigError> {
        match self {
            Self::FromProfile => Ok(None),
            Self::Builtin(c) => OldLedRef::Builtin(c).split(section, field).map(Some),
            Self::Custom(n) => OldLedRef::Custom(n).split(section, field).map(Some),
        }
    }
}

/// The old value a write needs for `effect` at one level: `[1, slot]`
/// for an [`EffectChoice::OfPreset`], nothing else. With it, the new
/// colours field is left out when the old value gives the same colours.
pub(crate) fn old_ref_for(
    effect: Option<EffectChoice>,
    colours: Option<LedColours>,
) -> (Option<u8>, Option<LedColours>) {
    match effect {
        Some(EffectChoice::OfPreset(n)) => {
            let same = colours == Some(LedColours::Custom(n));
            (Some(n), if same { None } else { colours })
        }
        Some(EffectChoice::Effect(_)) | None => (None, colours),
    }
}
