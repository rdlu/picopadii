//! Errors on the wire (design §8.10): a stable `code: u16`, an optional
//! short text, an optional field path, and for a refusal that the host
//! may confirm, the token to confirm it with (§8.7, guardrail 6).
//!
//! The hundreds are the group: 1xx transport and framing, 2xx
//! validation, 3xx state, 4xx storage, 5xx capability (what this build,
//! identity or transport cannot do). A code is never reused (104 and 108
//! moved to 5xx before the first release and stay unused). A host that
//! meets a code it does not know uses its group.

use core::fmt::{self, Write as _};
use minicbor::{Decode, Encode};
use padii_config::{CodecError, ConfigError, ErrorKind, WireText};

/// The longest error text, in bytes.
pub const TEXT_LEN: usize = 48;

/// The longest field path, in bytes (`profile[15].shift[255]` is 22).
pub const PATH_LEN: usize = 32;

/// A field path: `profile[3].map[18]`, `global.fn_hold_ms`, or for a field
/// that this firmware does not know, its index: `profile[3].#9`.
pub type FieldPath = WireText<PATH_LEN>;

/// The codes this version knows. On the wire, a plain number.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u16)]
pub enum Code {
    // 1xx transport and framing
    /// Shorter than the header, or not `[id, body]`.
    BadFrame = 100,
    /// A request before a valid Hello.
    NoSession = 101,
    /// The token is not the session's.
    BadToken = 102,
    /// A Collect for a seq the pad has no reply for.
    UnknownSeq = 103,
    // 104: not used (was `TooLarge`, now 501).
    /// A message ID this firmware does not know.
    UnknownMessage = 105,
    /// A header flag this firmware does not know.
    UnknownFlags = 106,
    /// The body does not decode as the message.
    BadMessage = 107,
    // 108: not used (was `NotSupported`, now 500).
    /// Seq 0 in a submitted request (0 is for direct reads and pushes).
    BadSeq = 109,

    // 2xx validation (padii-config's `ErrorKind`, then the channel's own)
    /// Not valid; the text says why.
    Invalid = 200,
    /// `ErrorKind::KeyNotOnModel`.
    KeyNotOnModel = 201,
    /// `ErrorKind::KeySetTwice`.
    KeySetTwice = 202,
    /// `ErrorKind::OutOfRange`; the text has the range.
    OutOfRange = 203,
    /// `ErrorKind::TooLong`: a name over 16 bytes is refused, never cut.
    TooLong = 204,
    /// `ErrorKind::TooMany`.
    TooMany = 205,
    /// `ErrorKind::UnknownModel`.
    UnknownModel = 206,
    /// An enum code this firmware does not know in a field it needs (a
    /// mode in `SetMode`, a rumble effect or colour in a written profile:
    /// `ErrorKind::UnknownCode`).
    UnknownCode = 207,
    /// `Apply`: the CRC-32 of the staged bytes is not the host's.
    BadCrc = 208,
    /// `Apply`: the staged length is not the host's, or a section is
    /// longer than its maximum.
    BadLength = 209,
    /// `Put` not at the end of the section's staged bytes, or
    /// `GetSection` past the end.
    BadOffset = 210,
    /// A section that this request cannot read or write (the model data
    /// in a `Put`).
    BadSection = 211,
    /// A slot out of range.
    BadSlot = 212,
    /// The staged bytes do not decode as the section's record.
    BadRecord = 213,
    /// The staged bytes do not fit the pad's staging buffer (Hello's
    /// `staging_len`).
    StagingFull = 214,
    /// Kept: a write that would lock the user out of BOOTSEL (§6.7).
    BootselLockout = 215,
    /// `ErrorKind::NoPreset`: an LED setting names a custom preset slot
    /// that holds no preset (`Apply` checks the staged config).
    NoPreset = 216,

    // 3xx state
    /// The pad is still working on another request.
    Busy = 300,
    /// `Begin`: `config_gen` is not the expected one; read again.
    ConfigChanged = 301,
    /// `Save` over a record from a newer firmware; the error has a
    /// confirm token for `Save { force }`.
    NewerConfig = 302,
    /// Not possible until a restart (a restart is pending).
    NeedsRestart = 303,
    /// `Put` or `Apply` with no `Begin`.
    NoTransaction = 304,
    /// A destructive command needs a confirmation; the error has the
    /// token.
    ConfirmNeeded = 305,
    /// The reply to this request was evicted from the reply cache (more
    /// clients than it holds): the result is unknown. Read `Status`
    /// (`config_gen`) and the section; do not resend blindly. A submit of
    /// the same token and seq gets it too, and is not done again.
    ReplyEvicted = 306,
    /// `SetProfile`: the switch would drop unsaved changes of the active
    /// profile (made on the pad or by a host). The error has a confirm
    /// token; `SetProfile { confirm }` with it switches and drops them.
    /// The pad never asks on its OLED for a host's switch.
    UnsavedChanges = 307,

    // 4xx storage
    /// No room in the config storage.
    StorageFull = 400,
    /// A flash write or erase failed.
    WriteFailed = 401,
    /// A stored record could not be read.
    ReadFailed = 402,

    // 5xx capability
    /// A known message that this build, identity or transport does not do
    /// (its capability is not in Hello).
    NotSupported = 500,
    /// A frame or a field longer than this pad takes (a frame over 512
    /// bytes, a reply over the reply cache).
    TooLarge = 501,
}

impl Code {
    pub const ALL: [Code; 38] = [
        Self::BadFrame,
        Self::NoSession,
        Self::BadToken,
        Self::UnknownSeq,
        Self::UnknownMessage,
        Self::UnknownFlags,
        Self::BadMessage,
        Self::BadSeq,
        Self::Invalid,
        Self::KeyNotOnModel,
        Self::KeySetTwice,
        Self::OutOfRange,
        Self::TooLong,
        Self::TooMany,
        Self::UnknownModel,
        Self::UnknownCode,
        Self::BadCrc,
        Self::BadLength,
        Self::BadOffset,
        Self::BadSection,
        Self::BadSlot,
        Self::BadRecord,
        Self::StagingFull,
        Self::BootselLockout,
        Self::NoPreset,
        Self::Busy,
        Self::ConfigChanged,
        Self::NewerConfig,
        Self::NeedsRestart,
        Self::NoTransaction,
        Self::ConfirmNeeded,
        Self::ReplyEvicted,
        Self::UnsavedChanges,
        Self::StorageFull,
        Self::WriteFailed,
        Self::ReadFailed,
        Self::NotSupported,
        Self::TooLarge,
    ];

    pub fn from_u16(n: u16) -> Option<Self> {
        Self::ALL.into_iter().find(|c| *c as u16 == n)
    }

    /// A short English text, for a log or a host with no text of its own.
    pub const fn text(self) -> &'static str {
        match self {
            Self::BadFrame => "bad frame",
            Self::NoSession => "no session: send Hello first",
            Self::BadToken => "bad token",
            Self::UnknownSeq => "no reply for this seq",
            Self::TooLarge => "too large",
            Self::UnknownMessage => "unknown message",
            Self::UnknownFlags => "unknown header flags",
            Self::BadMessage => "message does not decode",
            Self::NotSupported => "not supported by this build or mode",
            Self::BadSeq => "seq 0 in a request",
            Self::Invalid => "invalid",
            Self::KeyNotOnModel => "key not on this model",
            Self::KeySetTwice => "key set twice",
            Self::OutOfRange => "out of range",
            Self::TooLong => "too long",
            Self::TooMany => "too many keys",
            Self::UnknownModel => "not a model of this board",
            Self::UnknownCode => "unknown code",
            Self::BadCrc => "CRC mismatch",
            Self::BadLength => "length mismatch",
            Self::BadOffset => "bad offset",
            Self::BadSection => "section not allowed here",
            Self::BadSlot => "slot out of range",
            Self::BadRecord => "section does not decode",
            Self::StagingFull => "staging buffer full",
            Self::BootselLockout => "would lock out BOOTSEL",
            Self::NoPreset => "no LED preset in this slot",
            Self::Busy => "busy",
            Self::ConfigChanged => "config changed",
            Self::NewerConfig => "config from a newer firmware",
            Self::NeedsRestart => "needs a restart",
            Self::NoTransaction => "no transaction",
            Self::ConfirmNeeded => "needs confirmation",
            Self::ReplyEvicted => "reply evicted, result unknown: read Status",
            Self::UnsavedChanges => "unsaved changes: confirm to drop them",
            Self::StorageFull => "storage full",
            Self::WriteFailed => "flash write failed",
            Self::ReadFailed => "flash read failed",
        }
    }
}

/// The group of a code: its hundreds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Transport,
    Validation,
    State,
    Storage,
    Capability,
    Unknown,
}

impl Group {
    pub const fn of(code: u16) -> Self {
        match code / 100 {
            1 => Self::Transport,
            2 => Self::Validation,
            3 => Self::State,
            4 => Self::Storage,
            5 => Self::Capability,
            _ => Self::Unknown,
        }
    }
}

/// The code of a padii-config validation error.
pub const fn config_code(kind: ErrorKind) -> Code {
    match kind {
        ErrorKind::KeyNotOnModel => Code::KeyNotOnModel,
        ErrorKind::KeySetTwice | ErrorKind::Twice => Code::KeySetTwice,
        ErrorKind::OutOfRange { .. } | ErrorKind::OutOfRangeSigned { .. } => Code::OutOfRange,
        ErrorKind::TooLong { .. } | ErrorKind::TooManyChars { .. } => Code::TooLong,
        ErrorKind::TooMany { .. } => Code::TooMany,
        ErrorKind::UnknownModel => Code::UnknownModel,
        ErrorKind::UnknownCode => Code::UnknownCode,
        ErrorKind::NoPreset => Code::NoPreset,
        ErrorKind::LearnAtPlugIn | ErrorKind::NotInList => Code::Invalid,
    }
}

/// The reply that says a request failed (reply ID 0).
#[derive(Clone, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(map)]
pub struct Error {
    /// A [`Code`], or a code from a newer pad.
    #[n(0)]
    pub code: u16,
    #[n(1)]
    pub text: Option<WireText<TEXT_LEN>>,
    #[n(2)]
    pub path: Option<FieldPath>,
    /// For [`Code::NewerConfig`], [`Code::ConfirmNeeded`] and
    /// [`Code::UnsavedChanges`]: send the request again with this token to
    /// confirm.
    #[n(3)]
    pub confirm_token: Option<u32>,
}

/// A `heapless::String` that drops what does not fit.
struct Cut<const N: usize>(heapless::String<N>);

impl<const N: usize> fmt::Write for Cut<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for c in s.chars() {
            if self.0.push(c).is_err() {
                break;
            }
        }
        Ok(())
    }
}

fn cut<const N: usize>(args: fmt::Arguments<'_>) -> WireText<N> {
    let mut s = Cut(heapless::String::new());
    let _ = s.write_fmt(args);
    WireText::Ok(s.0)
}

impl Error {
    pub const fn new(code: Code) -> Self {
        Self { code: code as u16, text: None, path: None, confirm_token: None }
    }

    /// The error with its code's text.
    pub fn with_text(code: Code) -> Self {
        Self { text: WireText::new(code.text()), ..Self::new(code) }
    }

    pub fn code(&self) -> Option<Code> {
        Code::from_u16(self.code)
    }

    pub const fn group(&self) -> Group {
        Group::of(self.code)
    }

    /// A padii-config validation error: its code, its message as the text
    /// and its field path (with key IDs: the host has the names).
    pub fn from_config(e: &ConfigError) -> Self {
        let path = match e.key {
            Some(k) => cut(format_args!("{}.{}[{}]", e.section.path(), e.field, k.0)),
            None => cut(format_args!("{}.{}", e.section.path(), e.field)),
        };
        Self {
            code: config_code(e.kind) as u16,
            text: Some(cut(format_args!("{}", e.kind))),
            path: Some(path),
            confirm_token: None,
        }
    }

    /// A staged section that padii-config could not decode.
    pub fn from_codec(e: &CodecError) -> Self {
        let code = match e {
            CodecError::TooLarge => Code::BadLength,
            CodecError::TrailingBytes | CodecError::Decode(_) => Code::BadRecord,
            CodecError::Unencodable => Code::TooLong,
            CodecError::BufferTooSmall => Code::Invalid,
        };
        Self { text: Some(cut(format_args!("{e}"))), ..Self::new(code) }
    }
}

impl core::error::Error for Error {}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "error {}", self.code)?;
        if let Some(WireText::Ok(p)) = &self.path {
            write!(f, " at {p}")?;
        }
        match (&self.text, self.code()) {
            (Some(WireText::Ok(t)), _) => write!(f, ": {t}"),
            (_, Some(c)) => write!(f, ": {}", c.text()),
            _ => Ok(()),
        }
    }
}
