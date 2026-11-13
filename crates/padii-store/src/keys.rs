//! The stored keys: which keys have a value in the map (configuration
//! §7.2). A load of a key that is not in the set answers `None` with no
//! flash read.
//!
//! The set is built from the flash at each open and never kept across a
//! reset. It may hold a key that has no value (a save that failed), never
//! the reverse: a key that is not in the set has no value. So a key is
//! added before its save starts, and removed only after its removal or a
//! load that found nothing.
//!
//! The set holds at most `K` keys ([`KNOWN_KEYS`] in the settings
//! storage, 256 in the variants area). When a key does not fit,
//! the set is no longer complete: every key that it does not hold is
//! loaded with a scan of the map (the behaviour without the set), until
//! the next format or open.

use crate::Key;

/// The most keys that the set holds. The config schema has 66 keys
/// (`padii-config`'s `SectionId::key`; 50 before the macros, 2026-11-10),
/// the storage test one more, and the firmware's secrets one for each
/// kind (one now).
pub const KNOWN_KEYS: usize = 80;

/// The set: the keys in ascending order, with the length of each value
/// (the storage use, 2026-11-10).
pub(crate) struct KeySet<const K: usize = KNOWN_KEYS> {
    keys: [Key; K],
    /// The value's length of each key in `keys`: the last one that the
    /// store saved or loaded. After a failed save, the longer of the old
    /// and the new (either may be in the map).
    lens: [u16; K],
    len: usize,
    /// Every key with a value is in `keys`.
    complete: bool,
}

impl<const K: usize> KeySet<K> {
    /// No key: a formatted map.
    pub(crate) const fn empty() -> Self {
        Self { keys: [0; K], lens: [0; K], len: 0, complete: true }
    }

    /// Nothing known: every load scans.
    pub(crate) const fn unknown() -> Self {
        Self { keys: [0; K], lens: [0; K], len: 0, complete: false }
    }

    fn find(&self, key: Key) -> Result<usize, usize> {
        self.keys[..self.len].binary_search(&key)
    }

    /// `false`: `key` has no value, the map need not be read.
    pub(crate) fn may_have(&self, key: Key) -> bool {
        !self.complete || self.find(key).is_ok()
    }

    /// `key` may have a value now.
    pub(crate) fn insert(&mut self, key: Key) {
        let Err(at) = self.find(key) else { return };
        if self.len == K {
            self.complete = false;
            return;
        }
        self.keys.copy_within(at..self.len, at + 1);
        self.lens.copy_within(at..self.len, at + 1);
        self.keys[at] = key;
        self.lens[at] = 0;
        self.len += 1;
    }

    /// The value of `key` is `len` bytes long now (`at_least`: or the
    /// length before, when that is longer).
    pub(crate) fn set_len(&mut self, key: Key, len: usize, at_least: bool) {
        let Ok(at) = self.find(key) else { return };
        // A value is at most MAX_VALUE (1024) bytes.
        let len = u16::try_from(len).unwrap_or(u16::MAX);
        self.lens[at] = if at_least { self.lens[at].max(len) } else { len };
    }

    /// `key` has no value now (the map said so).
    pub(crate) fn remove(&mut self, key: Key) {
        let Ok(at) = self.find(key) else { return };
        self.keys.copy_within(at + 1..self.len, at);
        self.lens.copy_within(at + 1..self.len, at);
        self.len -= 1;
    }

    /// The keys, when the set is complete.
    pub(crate) fn keys(&self) -> Option<&[Key]> {
        self.complete.then_some(&self.keys[..self.len])
    }

    /// The values' lengths, in the order of [`Self::keys`], when the set
    /// is complete.
    pub(crate) fn lens(&self) -> Option<&[u16]> {
        self.complete.then_some(&self.lens[..self.len])
    }
}
