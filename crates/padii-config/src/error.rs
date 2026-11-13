//! Validation errors, with the path of the field (§8.3):
//! `profile[3].map[l3b]: key not on this model`.

use crate::section::SectionId;
use core::fmt;
use padii_boards::{Board, KeyId};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ErrorKind {
    /// The key ID is not a key of the model.
    KeyNotOnModel,
    /// The same key is in one map twice.
    KeySetTwice,
    /// A number outside its range (inclusive).
    OutOfRange { min: u32, max: u32 },
    /// A signed number outside its range (inclusive): a key colour's
    /// brightness step. The same wire code as [`Self::OutOfRange`].
    OutOfRangeSigned { min: i32, max: i32 },
    /// A text longer than its limit, in bytes.
    TooLong { max: u16 },
    /// A name longer than its limit in characters (2026-11-11: a profile
    /// name of 24, a variant name of 20). The same wire code as
    /// [`Self::TooLong`].
    TooManyChars { max: u16 },
    /// A value twice in a list (a variant ID in a profile's `variants`
    /// or `favourites`, 2026-11-11). The same wire code as
    /// [`Self::KeySetTwice`].
    Twice,
    /// A favourite that is not in the profile's `variants` (2026-11-11).
    NotInList,
    /// A map with more keys than it can hold after the defaults.
    TooMany { max: u16 },
    /// The model ID is not a model of this board.
    UnknownModel,
    /// A code that this firmware does not know, in an open code field
    /// (a rumble effect or colour), on a write over the channel.
    UnknownCode,
    /// A custom LED preset slot that holds no preset (checked across
    /// sections, when a config is applied).
    NoPreset,
    /// Learn mode as a mode at plug-in (the global `default_mode`, a
    /// profile's `mode`): learn mode has no control channel and no Fn
    /// layer, so no host could set it back. Learn is for one boot only.
    LearnAtPlugIn,
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeyNotOnModel => f.write_str("key not on this model"),
            Self::KeySetTwice => f.write_str("key set twice"),
            Self::OutOfRange { min, max } => write!(f, "out of range ({min}–{max})"),
            Self::OutOfRangeSigned { min, max } => write!(f, "out of range ({min} to {max})"),
            Self::TooLong { max } => write!(f, "longer than {max} bytes"),
            Self::TooManyChars { max } => write!(f, "longer than {max} characters"),
            Self::Twice => f.write_str("in the list twice"),
            Self::NotInList => f.write_str("not in the profile's variants"),
            Self::TooMany { max } => write!(f, "more than {max} keys"),
            Self::UnknownModel => f.write_str("not a model of this board"),
            Self::UnknownCode => f.write_str("not a code this firmware knows"),
            Self::NoPreset => f.write_str("no LED preset in this slot"),
            Self::LearnAtPlugIn => f.write_str("learn mode is for one boot only"),
        }
    }
}

/// A field of a section that failed validation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ConfigError {
    pub section: SectionId,
    /// The field's name (`map`, `fn_hold_ms`).
    pub field: &'static str,
    /// The key, for an error in a key map.
    pub key: Option<KeyId>,
    pub kind: ErrorKind,
}

impl ConfigError {
    pub(crate) const fn new(section: SectionId, field: &'static str, kind: ErrorKind) -> Self {
        Self { section, field, key: None, kind }
    }

    pub(crate) const fn at_key(section: SectionId, field: &'static str, key: KeyId, kind: ErrorKind) -> Self {
        Self { section, field, key: Some(key), kind }
    }

    /// The path and message with the board's key names (`map[l3b]`); the
    /// plain `Display` has the key IDs (`map[18]`).
    pub fn named<'a>(&'a self, board: &'a Board) -> impl fmt::Display + 'a {
        Named(self, Some(board))
    }
}

struct Named<'a>(&'a ConfigError, Option<&'a Board>);

impl fmt::Display for Named<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let e = self.0;
        write!(f, "{}.{}", e.section.path(), e.field)?;
        if let Some(key) = e.key {
            match self.1.and_then(|b| b.input(key)) {
                Some(input) => write!(f, "[{}]", input.name)?,
                None => write!(f, "[{}]", key.0)?,
            }
        }
        write!(f, ": {}", e.kind)
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Named(self, None).fmt(f)
    }
}

impl core::error::Error for ConfigError {}
