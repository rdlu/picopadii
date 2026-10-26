//! A small map from key ID to a value: the pin map, the shift layer, the
//! quick functions, the boot keys. Keys are named by [`KeyId`] (§6.7),
//! never by GPIO.

use heapless::Vec;
use minicbor::decode::{self, Decoder};
use minicbor::encode::{self, Encoder, Write};
use minicbor::{Decode, Encode};
use pad_boards::KeyId;

/// At most `N` entries, in insertion order. CBOR: a map `{ key ID: value }`.
///
/// Decoding keeps the entries as sent, duplicates included, so that
/// validation can name a key that is set twice. An entry whose value has
/// an unknown code (a newer firmware's action) is skipped: the key reads
/// as "not set". More than `N` entries fail the decode.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KeyMap<V, const N: usize>(pub Vec<(KeyId, V), N>);

impl<V, const N: usize> Default for KeyMap<V, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V, const N: usize> KeyMap<V, N> {
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    pub fn get(&self, key: KeyId) -> Option<&V> {
        self.0.iter().find(|(k, _)| *k == key).map(|(_, v)| v)
    }

    /// Sets the value of `key`, in place if it is there; a new key goes in
    /// key order, so a map built with `set` alone is sorted (and encodes
    /// the same however it was built). `Err` when full.
    pub fn set(&mut self, key: KeyId, value: V) -> Result<(), V> {
        if let Some(entry) = self.0.iter_mut().find(|(k, _)| *k == key) {
            entry.1 = value;
            return Ok(());
        }
        let at = self.0.iter().position(|(k, _)| *k > key).unwrap_or(self.0.len());
        self.0.insert(at, (key, value)).map_err(|(_, v)| v)
    }

    pub fn iter(&self) -> impl Iterator<Item = (KeyId, &V)> {
        self.0.iter().map(|(k, v)| (*k, v))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The first key that is in the map twice.
    pub fn duplicate(&self) -> Option<KeyId> {
        let keys = &self.0;
        (0..keys.len()).find_map(|i| keys[..i].iter().any(|(k, _)| *k == keys[i].0).then_some(keys[i].0))
    }
}

impl<C, V: Encode<C>, const N: usize> Encode<C> for KeyMap<V, N> {
    fn encode<W: Write>(&self, e: &mut Encoder<W>, ctx: &mut C) -> Result<(), encode::Error<W::Error>> {
        e.map(self.0.len() as u64)?;
        for (k, v) in &self.0 {
            e.u8(k.0)?;
            v.encode(e, ctx)?;
        }
        Ok(())
    }
}

impl<'b, C, V: Decode<'b, C>, const N: usize> Decode<'b, C> for KeyMap<V, N> {
    fn decode(d: &mut Decoder<'b>, ctx: &mut C) -> Result<Self, decode::Error> {
        let len = d.map()?.ok_or_else(|| decode::Error::message("a key map of indefinite length"))?;
        let mut out = Vec::new();
        for _ in 0..len {
            let key = KeyId(d.u8()?);
            let at = d.position();
            match V::decode(d, ctx) {
                Ok(v) => out.push((key, v)).map_err(|_| decode::Error::message("too many keys").at(at))?,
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
