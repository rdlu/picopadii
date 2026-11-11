//! Short strings on the wire: a name, a theme ID, a model ID.

use heapless::String;
use minicbor::decode::{self, Decoder};
use minicbor::encode::{self, Encoder, Write};
use minicbor::{Decode, Encode};

/// A CBOR text string of at most `N` bytes, as it came off the wire. A
/// longer one decodes as [`TooLong`](Self::TooLong) (with its length),
/// so validation refuses it with a field path instead of the decoder
/// failing the whole section (§8.10: never truncated).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum WireText<const N: usize> {
    Ok(String<N>),
    TooLong(usize),
}

impl<const N: usize> WireText<N> {
    /// `None` when `s` is longer than `N` bytes.
    pub fn new(s: &str) -> Option<Self> {
        String::try_from(s).ok().map(Self::Ok)
    }
}

impl<C, const N: usize> Encode<C> for WireText<N> {
    fn encode<W: Write>(&self, e: &mut Encoder<W>, _: &mut C) -> Result<(), encode::Error<W::Error>> {
        match self {
            Self::Ok(s) => e.str(s)?.ok(),
            Self::TooLong(_) => Err(encode::Error::message("text too long")),
        }
    }
}

impl<'b, C, const N: usize> Decode<'b, C> for WireText<N> {
    fn decode(d: &mut Decoder<'b>, _: &mut C) -> Result<Self, decode::Error> {
        let s = d.str()?;
        Ok(String::try_from(s).map(Self::Ok).unwrap_or(Self::TooLong(s.len())))
    }
}

/// The Unicode characters of `s` (a name's limit counts them, owner
/// 2026-11-11: a profile name of 24, a variant name of 20).
pub fn char_count(s: &str) -> usize {
    s.chars().count()
}

impl<const N: usize> WireText<N> {
    /// The text; `None` when it came in too long.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Ok(s) => Some(s.as_str()),
            Self::TooLong(_) => None,
        }
    }
}
