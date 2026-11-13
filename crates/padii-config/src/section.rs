//! Sections: one record each, encoded on its own. The storage layer
//! keeps one key per stored section (§7.2), and the channel reads and
//! writes them by [`SectionId`] (§8.10).

use crate::leds::MAX_LED_PRESETS;
use crate::macros::MacrosRecord;
use crate::record::{GlobalRecord, LedPresetRecord, ModelRecord, ProfileMetaRecord, ProfileRecord};
use crate::{
    MAX_GLOBAL_LEN, MAX_LED_PRESET_LEN, MAX_MACROS_LEN, MAX_META_LEN, MAX_MODEL_LEN, MAX_PROFILE_LEN, MAX_PROFILES,
};
use core::fmt;
use minicbor::decode::Decoder;
use minicbor::encode::write::{Cursor, EndOfSlice};
use minicbor::{Decode, Encode};

/// A profile slot: one of the 16 stored ones, or the RAM-only game slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    /// 0-based, below [`MAX_PROFILES`].
    Stored(u8),
    /// Written by gamepadii at play start; never stored.
    Game,
}

impl Slot {
    /// The section of the profile's content.
    pub const fn content(self) -> SectionId {
        match self {
            Self::Stored(n) => SectionId::Profile(n),
            Self::Game => SectionId::GameSlot,
        }
    }

    /// The section of the name and cycle flag; the game slot has none.
    pub const fn meta(self) -> Option<SectionId> {
        match self {
            Self::Stored(n) => Some(SectionId::ProfileMeta(n)),
            Self::Game => None,
        }
    }

    /// The section of the macros (decision 2026-11-10).
    pub const fn macros(self) -> SectionId {
        match self {
            Self::Stored(n) => SectionId::Macros(n),
            Self::Game => SectionId::GameMacros,
        }
    }
}

/// A section of the config.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SectionId {
    /// The model ID ([`ModelRecord`]).
    Model,
    /// The global settings ([`GlobalRecord`]).
    Global,
    /// A slot's name and cycle flag ([`ProfileMetaRecord`]).
    ProfileMeta(u8),
    /// A slot's profile content ([`ProfileRecord`]).
    Profile(u8),
    /// The game slot's content ([`ProfileRecord`]): RAM only.
    GameSlot,
    /// A custom LED preset ([`LedPresetRecord`]), 0-based.
    LedPreset(u8),
    /// A slot's macros ([`MacrosRecord`], 2026-11-10).
    Macros(u8),
    /// The game slot's macros ([`MacrosRecord`]): RAM only.
    GameMacros,
}

impl SectionId {
    /// The storage key: `0x01` model, `0x02` global, `0x10 + n` profile
    /// content, `0x20 + n` profile meta, `0x30 + n` LED preset, `0x40 +
    /// n` macros (2026-11-10). `None` for the game slot's sections (and a
    /// slot out of range), which are never stored. All keys are below
    /// `0x50`; `0xFFFE` is the storage test's.
    pub const fn key(self) -> Option<u8> {
        match self {
            Self::Model => Some(0x01),
            Self::Global => Some(0x02),
            Self::Profile(n) if (n as usize) < MAX_PROFILES => Some(0x10 + n),
            Self::ProfileMeta(n) if (n as usize) < MAX_PROFILES => Some(0x20 + n),
            Self::LedPreset(n) if (n as usize) < MAX_LED_PRESETS => Some(0x30 + n),
            Self::Macros(n) if (n as usize) < MAX_PROFILES => Some(0x40 + n),
            _ => None,
        }
    }

    /// The section of a storage key.
    pub const fn from_key(key: u8) -> Option<Self> {
        match key {
            0x01 => Some(Self::Model),
            0x02 => Some(Self::Global),
            0x10..0x20 if ((key - 0x10) as usize) < MAX_PROFILES => Some(Self::Profile(key - 0x10)),
            0x20..0x30 if ((key - 0x20) as usize) < MAX_PROFILES => Some(Self::ProfileMeta(key - 0x20)),
            0x30..0x40 if ((key - 0x30) as usize) < MAX_LED_PRESETS => Some(Self::LedPreset(key - 0x30)),
            0x40..0x50 if ((key - 0x40) as usize) < MAX_PROFILES => Some(Self::Macros(key - 0x40)),
            _ => None,
        }
    }

    /// The longest encoding of this section.
    pub const fn max_len(self) -> usize {
        match self {
            Self::Model => MAX_MODEL_LEN,
            Self::Global => MAX_GLOBAL_LEN,
            Self::ProfileMeta(_) => MAX_META_LEN,
            Self::Profile(_) | Self::GameSlot => MAX_PROFILE_LEN,
            Self::LedPreset(_) => MAX_LED_PRESET_LEN,
            Self::Macros(_) | Self::GameMacros => MAX_MACROS_LEN,
        }
    }

    /// The start of an error path: `model`, `global`, `profile[3]`, `game`,
    /// `led_preset[3]`, `macros[3]`, `game.macros`.
    pub fn path(self) -> impl fmt::Display {
        struct P(SectionId);
        impl fmt::Display for P {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                match self.0 {
                    SectionId::Model => f.write_str("model"),
                    SectionId::Global => f.write_str("global"),
                    SectionId::ProfileMeta(n) | SectionId::Profile(n) => write!(f, "profile[{n}]"),
                    SectionId::GameSlot => f.write_str("game"),
                    SectionId::LedPreset(n) => write!(f, "led_preset[{n}]"),
                    SectionId::Macros(n) => write!(f, "macros[{n}]"),
                    SectionId::GameMacros => f.write_str("game.macros"),
                }
            }
        }
        P(self)
    }
}

/// A record that is a section on its own.
pub trait Record: Encode<()> + for<'b> Decode<'b, ()> {
    /// The longest encoding, with every field set and every list full.
    const MAX_LEN: usize;
}

impl Record for ModelRecord {
    const MAX_LEN: usize = MAX_MODEL_LEN;
}
impl Record for GlobalRecord {
    const MAX_LEN: usize = MAX_GLOBAL_LEN;
}
impl Record for ProfileMetaRecord {
    const MAX_LEN: usize = MAX_META_LEN;
}
impl Record for ProfileRecord {
    const MAX_LEN: usize = MAX_PROFILE_LEN;
}
impl Record for LedPresetRecord {
    const MAX_LEN: usize = MAX_LED_PRESET_LEN;
}
impl Record for MacrosRecord {
    const MAX_LEN: usize = MAX_MACROS_LEN;
}

#[derive(Debug)]
pub enum CodecError {
    /// The caller's buffer is too short.
    BufferTooSmall,
    /// The record has a value that cannot be encoded (a [`WireText`]
    /// that came in too long).
    ///
    /// [`WireText`]: crate::WireText
    Unencodable,
    /// The bytes are longer than the section's maximum.
    TooLarge,
    /// Bytes after the record.
    TrailingBytes,
    /// Not a record of this section.
    Decode(minicbor::decode::Error),
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BufferTooSmall => f.write_str("buffer too small"),
            Self::Unencodable => f.write_str("a value that cannot be encoded"),
            Self::TooLarge => f.write_str("section too large"),
            Self::TrailingBytes => f.write_str("bytes after the record"),
            Self::Decode(e) => write!(f, "{e}"),
        }
    }
}

impl core::error::Error for CodecError {}

/// Encodes `rec` into `buf`; returns the length. The record is written
/// as it is: the `to_record` methods set its schema version.
pub fn encode_section<R: Record>(rec: &R, buf: &mut [u8]) -> Result<usize, CodecError> {
    let mut cursor = Cursor::new(buf);
    minicbor::encode(rec, &mut cursor).map_err(|e| match e.as_write() {
        Some(EndOfSlice { .. }) => CodecError::BufferTooSmall,
        None => CodecError::Unencodable,
    })?;
    Ok(cursor.position())
}

/// Decodes one record from all of `bytes`.
pub fn decode_section<R: Record>(bytes: &[u8]) -> Result<R, CodecError> {
    if bytes.len() > R::MAX_LEN {
        return Err(CodecError::TooLarge);
    }
    let mut d = Decoder::new(bytes);
    let rec = R::decode(&mut d, &mut ()).map_err(CodecError::Decode)?;
    if d.position() != bytes.len() {
        return Err(CodecError::TrailingBytes);
    }
    Ok(rec)
}

/// Any section, for code that handles them by ID (the storage layer at
/// boot, the channel's `Put`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Section {
    Model(ModelRecord),
    Global(GlobalRecord),
    ProfileMeta(u8, ProfileMetaRecord),
    Profile(u8, ProfileRecord),
    GameSlot(ProfileRecord),
    LedPreset(u8, LedPresetRecord),
    Macros(u8, MacrosRecord),
    GameMacros(MacrosRecord),
}

impl Section {
    pub const fn id(&self) -> SectionId {
        match self {
            Self::Model(_) => SectionId::Model,
            Self::Global(_) => SectionId::Global,
            Self::ProfileMeta(n, _) => SectionId::ProfileMeta(*n),
            Self::Profile(n, _) => SectionId::Profile(*n),
            Self::GameSlot(_) => SectionId::GameSlot,
            Self::LedPreset(n, _) => SectionId::LedPreset(*n),
            Self::Macros(n, _) => SectionId::Macros(*n),
            Self::GameMacros(_) => SectionId::GameMacros,
        }
    }

    pub fn decode(id: SectionId, bytes: &[u8]) -> Result<Self, CodecError> {
        Ok(match id {
            SectionId::Model => Self::Model(decode_section(bytes)?),
            SectionId::Global => Self::Global(decode_section(bytes)?),
            SectionId::ProfileMeta(n) => Self::ProfileMeta(n, decode_section(bytes)?),
            SectionId::Profile(n) => Self::Profile(n, decode_section(bytes)?),
            SectionId::GameSlot => Self::GameSlot(decode_section(bytes)?),
            SectionId::LedPreset(n) => Self::LedPreset(n, decode_section(bytes)?),
            SectionId::Macros(n) => Self::Macros(n, decode_section(bytes)?),
            SectionId::GameMacros => Self::GameMacros(decode_section(bytes)?),
        })
    }

    pub fn encode(&self, buf: &mut [u8]) -> Result<usize, CodecError> {
        match self {
            Self::Model(r) => encode_section(r, buf),
            Self::Global(r) => encode_section(r, buf),
            Self::ProfileMeta(_, r) => encode_section(r, buf),
            Self::Profile(_, r) | Self::GameSlot(r) => encode_section(r, buf),
            Self::LedPreset(_, r) => encode_section(r, buf),
            Self::Macros(_, r) | Self::GameMacros(r) => encode_section(r, buf),
        }
    }
}
