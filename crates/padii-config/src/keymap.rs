//! A small map from key ID to a value: the pin map, the shift layer, the
//! quick functions, the boot keys; and a set of keys ([`KeySet`]): the
//! turbo keys. Keys are named by [`KeyId`] (§6.7), never by GPIO.

use heapless::Vec;
use minicbor::decode::{self, Decoder};
use minicbor::encode::{self, Encoder, Write};
use minicbor::{Decode, Encode};
use padii_boards::KeyId;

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

/// At most `N` keys, sorted when built with [`insert`](Self::insert).
/// CBOR: an array of key IDs (`[3, 7]`).
///
/// Decoding keeps the keys as sent, duplicates included, so that
/// validation can name a key that is set twice. More than `N` keys fail
/// the decode.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KeySet<const N: usize>(pub Vec<KeyId, N>);

impl<const N: usize> Default for KeySet<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> KeySet<N> {
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    pub fn contains(&self, key: KeyId) -> bool {
        self.0.contains(&key)
    }

    /// Adds `key` in key order (nothing if it is there). `Err` when full.
    pub fn insert(&mut self, key: KeyId) -> Result<(), KeyId> {
        if self.contains(key) {
            return Ok(());
        }
        let at = self.0.iter().position(|k| *k > key).unwrap_or(self.0.len());
        self.0.insert(at, key)
    }

    /// Takes `key` out; false if it was not there.
    pub fn remove(&mut self, key: KeyId) -> bool {
        match self.0.iter().position(|k| *k == key) {
            Some(at) => {
                self.0.remove(at);
                true
            }
            None => false,
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = KeyId> + '_ {
        self.0.iter().copied()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The first key that is in the set twice.
    pub fn duplicate(&self) -> Option<KeyId> {
        let keys = &self.0;
        (0..keys.len()).find_map(|i| keys[..i].contains(&keys[i]).then_some(keys[i]))
    }

    /// The same keys, sorted and once each.
    pub fn sorted(&self) -> Self {
        let mut out = Self::new();
        for k in self.iter() {
            // At most as many keys as `self`.
            let _ = out.insert(k);
        }
        out
    }
}

impl<C, const N: usize> Encode<C> for KeySet<N> {
    fn encode<W: Write>(&self, e: &mut Encoder<W>, _: &mut C) -> Result<(), encode::Error<W::Error>> {
        e.array(self.0.len() as u64)?;
        for k in &self.0 {
            e.u8(k.0)?;
        }
        Ok(())
    }
}

impl<'b, C, const N: usize> Decode<'b, C> for KeySet<N> {
    fn decode(d: &mut Decoder<'b>, _: &mut C) -> Result<Self, decode::Error> {
        let len = d.array()?.ok_or_else(|| decode::Error::message("a key list of indefinite length"))?;
        let mut out = Vec::new();
        for _ in 0..len {
            let at = d.position();
            let key = KeyId(d.u8()?);
            out.push(key).map_err(|_| decode::Error::message("too many keys").at(at))?;
        }
        Ok(Self(out))
    }
}

/// A set of key IDs below 64, a bit each: the resolved turbo keys (8
/// bytes in RAM where a [`KeySet`] takes 36; core 1 keeps several
/// profiles: the active one, the channel's game slot and overlay). The
/// boards so far number their keys from 0 (the COSMOX: 0–20); `resolve`
/// refuses a key ID of 64 or more in a field kept as `KeyBits`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct KeyBits(pub u64);

impl KeyBits {
    /// The key IDs it can hold: 0 to 63.
    pub const LIMIT: u8 = 64;

    pub const fn new() -> Self {
        Self(0)
    }

    pub const fn contains(self, key: KeyId) -> bool {
        key.0 < Self::LIMIT && self.0 >> key.0 & 1 == 1
    }

    /// Adds `key`; `Err` for a key ID of 64 or more.
    pub fn insert(&mut self, key: KeyId) -> Result<(), KeyId> {
        if key.0 >= Self::LIMIT {
            return Err(key);
        }
        self.0 |= 1 << key.0;
        Ok(())
    }

    /// Takes `key` out; false if it was not there.
    pub fn remove(&mut self, key: KeyId) -> bool {
        let had = self.contains(key);
        if had {
            self.0 &= !(1 << key.0);
        }
        had
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The keys, in key order.
    pub fn iter(self) -> impl Iterator<Item = KeyId> {
        (0..Self::LIMIT).filter(move |k| self.0 >> k & 1 == 1).map(KeyId)
    }

    /// The keys as a sorted [`KeySet`] (a record's field).
    pub fn to_set<const N: usize>(self) -> KeySet<N> {
        let mut out = KeySet::new();
        for k in self.iter() {
            // At most 64 keys; a smaller set keeps the first ones.
            let _ = out.0.push(k);
        }
        out
    }
}
