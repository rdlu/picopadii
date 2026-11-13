//! The client's errors. Each failure has a stable kind (an enum variant,
//! and [`ClientError::kind`] as a name), so a host can report it as data.
//! The `Display` text is for a person and can change.

use crate::transport::TransportError;
use padii_proto::Code;
use padii_proto::ReadError;
use padii_proto::msg::{Cap, SectionRef};
use std::error::Error;
use std::fmt;

/// Why a device is not this firmware. The client sent nothing after
/// the `Hello` that showed it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotOurs {
    /// The device stalls the channel's `Hello` (`bRequest 0x70`).
    Stall,
    /// The reply to `Hello` is shorter than a frame header: its length.
    Short(usize),
    /// The reply has this framing, but it is not a `Hello`.
    NotHello,
    /// The reply does not decode.
    NoDecode,
    /// The reply has another magic: the magic.
    Magic(u32),
}

impl NotOurs {
    /// A stable name for each kind.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Stall => "stall",
            Self::Short(_) => "short",
            Self::NotHello => "not_hello",
            Self::NoDecode => "no_decode",
            Self::Magic(_) => "magic",
        }
    }
}

impl fmt::Display for NotOurs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stall => f.write_str("the device stalls the channel's Hello (bRequest 0x70)"),
            Self::Short(n) => write!(f, "a {n}-byte reply to Hello"),
            Self::NotHello => f.write_str("the reply to Hello is not a Hello"),
            Self::NoDecode => f.write_str("the reply to Hello does not decode"),
            Self::Magic(m) => write!(f, "magic {m:#010x}, not PADP"),
        }
    }
}

/// A frame that breaks the protocol, or a pad that does not finish.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ProtocolError {
    /// `Hello` echoed another nonce.
    Nonce { sent: u16, echoed: u16 },
    /// A frame that does not decode, with padii-proto's code.
    Decode(Code),
    /// A reply that is not the one the request expects. `to` names the
    /// request; `got` shows the reply (debug text, not stable).
    Unexpected { to: String, got: String },
    /// The request does not encode (message ID `id`).
    Encode { id: u8 },
    /// The pad stayed `300 Busy` for [`TRIES`](crate::TRIES) tries.
    StayedBusy,
    /// No reply to message `id` (seq `seq`) after
    /// [`COLLECT_TRIES`](crate::COLLECT_TRIES) Pending frames: the result
    /// is unknown.
    NoReply { id: u8, seq: u16 },
    /// A `Put` reply staged another length than the bytes sent.
    Staged { staged: Option<u16>, sent: usize },
    /// A section read that failed (padii-proto's `SectionReader`).
    Section { section: SectionRef, error: ReadError },
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Nonce { sent, echoed } => write!(f, "Hello echoed nonce {echoed:#06x}, sent {sent:#06x}"),
            Self::Decode(c) => write!(f, "a frame that does not decode: {c:?}"),
            Self::Unexpected { to, got } => write!(f, "reply {got} to {to}"),
            Self::Encode { id } => write!(f, "message {id} does not encode"),
            Self::StayedBusy => f.write_str("the pad stayed busy"),
            Self::NoReply { id, seq } => write!(f, "no reply to message {id} (seq {seq}): the result is unknown"),
            Self::Staged { staged, sent } => write!(f, "Put: the pad staged {staged:?}, sent {sent}"),
            Self::Section { section, error } => write!(f, "GetSection({section:?}): {error}"),
        }
    }
}

/// What can go wrong in a [`Client`](crate::Client) call.
#[derive(Debug)]
pub enum ClientError {
    /// The device is not this firmware. Nothing else was sent.
    NotOurs(NotOurs),
    /// This firmware's magic, another major: only the head was read.
    OtherMajor { major: u16, minor: u16 },
    /// The pad refused the request.
    Refused(Box<padii_proto::Error>),
    /// The pad does not list the capability. Nothing was sent.
    NoCap(Cap),
    /// A frame that does not decode, or does not answer the request.
    Protocol(ProtocolError),
    /// The transport failed.
    Transport(TransportError),
}

impl ClientError {
    /// A stable name for each kind, for a host that reports errors as
    /// data (JSON). The variant's data gives the detail.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::NotOurs(_) => "not_ours",
            Self::OtherMajor { .. } => "other_major",
            Self::Refused(_) => "refused",
            Self::NoCap(_) => "no_cap",
            Self::Protocol(_) => "protocol",
            Self::Transport(_) => "transport",
        }
    }
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOurs(why) => write!(f, "not this firmware: {why}"),
            Self::OtherMajor { major, minor } => {
                write!(
                    f,
                    "this firmware, but channel version {major}.{minor}; this tool speaks {}.x",
                    padii_proto::MAJOR
                )
            }
            Self::Refused(e) => write!(f, "the pad refused: {e}"),
            Self::NoCap(c) => write!(f, "the pad does not list the capability {c:?}"),
            Self::Protocol(e) => write!(f, "protocol: {e}"),
            Self::Transport(e) => write!(f, "USB: {e}"),
        }
    }
}

impl Error for ClientError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Transport(e) => Some(e),
            Self::NotOurs(_) | Self::OtherMajor { .. } | Self::Refused(_) | Self::NoCap(_) | Self::Protocol(_) => None,
        }
    }
}

impl From<TransportError> for ClientError {
    fn from(e: TransportError) -> Self {
        Self::Transport(e)
    }
}

impl From<ProtocolError> for ClientError {
    fn from(e: ProtocolError) -> Self {
        Self::Protocol(e)
    }
}
