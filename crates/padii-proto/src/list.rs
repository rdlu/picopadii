//! Bounded lists on the wire, and the capability set.

use heapless::Vec;
use minicbor::decode::{self, Decoder};
use minicbor::encode::{self, Encoder, Write};
use minicbor::{Decode, Encode};

/// A CBOR array of at most `N` items (`heapless`, no allocator).
///
/// An item with an unknown code (an enum value from a newer peer) is
/// skipped, as padii-config's key maps do. More than `N` items fail the
/// decode: each list's maximum is part of the spec (the CDDL says it).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct List<T, const N: usize>(pub Vec<T, N>);

impl<T, const N: usize> Default for List<T, N> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T, const N: usize> List<T, N> {
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    /// `Err` when full.
    pub fn push(&mut self, item: T) -> Result<(), T> {
        self.0.push(item)
    }

    pub fn iter(&self) -> core::slice::Iter<'_, T> {
        self.0.iter()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn is_full(&self) -> bool {
        self.0.is_full()
    }
}

impl<T: Clone, const N: usize> List<T, N> {
    /// The first `N` items of `items`.
    pub fn from_slice(items: &[T]) -> Self {
        Self(items.iter().take(N).cloned().collect())
    }
}

impl<C, T: Encode<C>, const N: usize> Encode<C> for List<T, N> {
    fn encode<W: Write>(&self, e: &mut Encoder<W>, ctx: &mut C) -> Result<(), encode::Error<W::Error>> {
        e.array(self.0.len() as u64)?;
        for x in &self.0 {
            x.encode(e, ctx)?;
        }
        Ok(())
    }
}

impl<'b, C, T: Decode<'b, C>, const N: usize> Decode<'b, C> for List<T, N> {
    fn decode(d: &mut Decoder<'b>, ctx: &mut C) -> Result<Self, decode::Error> {
        let len = d.array()?.ok_or_else(|| decode::Error::message("an array of indefinite length"))?;
        let mut out = Vec::new();
        for _ in 0..len {
            let at = d.position();
            match T::decode(d, ctx) {
                Ok(x) => out.push(x).map_err(|_| decode::Error::message("too many items").at(at))?,
                Err(e) if e.is_unknown_variant() => {
                    d.set_position(at);
                    d.skip()?;
                }
                Err(e) => return Err(e),
            }
        }
        Ok(Self(out))
    }
}

/// The highest capability number a [`CapSet`] holds, plus one.
pub const CAP_SET_BITS: usize = 256;

/// A set of small numbers: the capabilities in `Hello` (§8.4).
///
/// CBOR: an array of unsigned integers, sorted, no duplicates (a plain
/// array, not tag 258, so that every CBOR library reads it). Not a
/// bitmap on the wire, so it never runs out. In memory a 256-bit set; a
/// number of 256 or more (from a far newer pad) is skipped on decode: a
/// host built with this crate does not know it anyway.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct CapSet([u64; CAP_SET_BITS / 64]);

impl CapSet {
    pub const fn new() -> Self {
        Self([0; CAP_SET_BITS / 64])
    }

    pub const fn with(mut self, n: u16) -> Self {
        if (n as usize) < CAP_SET_BITS {
            self.0[n as usize / 64] |= 1 << (n % 64);
        }
        self
    }

    pub fn insert(&mut self, n: u16) {
        *self = self.with(n);
    }

    pub const fn contains(&self, n: u16) -> bool {
        (n as usize) < CAP_SET_BITS && self.0[n as usize / 64] & (1 << (n % 64)) != 0
    }

    #[allow(clippy::cast_possible_truncation, reason = "CAP_SET_BITS is 256")]
    pub fn iter(&self) -> impl Iterator<Item = u16> + '_ {
        (0..CAP_SET_BITS as u16).filter(|&n| self.contains(n))
    }

    pub fn len(&self) -> usize {
        self.0.iter().map(|w| w.count_ones() as usize).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl<C> Encode<C> for CapSet {
    fn encode<W: Write>(&self, e: &mut Encoder<W>, _: &mut C) -> Result<(), encode::Error<W::Error>> {
        e.array(self.len() as u64)?;
        for n in self.iter() {
            e.u16(n)?;
        }
        Ok(())
    }
}

impl<'b, C> Decode<'b, C> for CapSet {
    fn decode(d: &mut Decoder<'b>, _: &mut C) -> Result<Self, decode::Error> {
        let len = d.array()?.ok_or_else(|| decode::Error::message("an array of indefinite length"))?;
        let mut set = Self::new();
        for _ in 0..len {
            if let Ok(n) = u16::try_from(d.u64()?) {
                set.insert(n);
            }
        }
        Ok(set)
    }
}
