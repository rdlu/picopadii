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
//! The set holds at most [`KNOWN_KEYS`] keys. When a key does not fit,
//! the set is no longer complete: every key that it does not hold is
//! loaded with a scan of the map (the behaviour without the set), until
//! the next format or open.

use crate::Key;

/// The most keys that the set holds. The config schema has 66 keys
/// (`pad-config`'s `SectionId::key`; 50 before the macros, 2026-11-10),
/// the storage test one more, and the firmware's secrets one for each
/// kind (one now).
pub const KNOWN_KEYS: usize = 80;

/// The set: the keys in ascending order.
pub(crate) struct KeySet {
    keys: [Key; KNOWN_KEYS],
    len: usize,
    /// Every key with a value is in `keys`.
    complete: bool,
}

impl KeySet {
    /// No key: a formatted map.
    pub(crate) const fn empty() -> Self {
        Self { keys: [0; KNOWN_KEYS], len: 0, complete: true }
    }

    /// Nothing known: every load scans.
    pub(crate) const fn unknown() -> Self {
        Self { keys: [0; KNOWN_KEYS], len: 0, complete: false }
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
        if self.len == KNOWN_KEYS {
            self.complete = false;
            return;
        }
        self.keys.copy_within(at..self.len, at + 1);
        self.keys[at] = key;
        self.len += 1;
    }

    /// `key` has no value now (the map said so).
    pub(crate) fn remove(&mut self, key: Key) {
        let Ok(at) = self.find(key) else { return };
        self.keys.copy_within(at + 1..self.len, at);
        self.len -= 1;
    }

    /// The keys, when the set is complete.
    pub(crate) fn keys(&self) -> Option<&[Key]> {
        self.complete.then_some(&self.keys[..self.len])
    }
}
