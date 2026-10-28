//! The ripple rings (M3 proposal 4): when each key was last pressed.
//! The composer reads them; it never changes them, so a frame stays a
//! pure function of its inputs.

use crate::layout::{KeySet, MAX_KEYS};

/// A ring older than this is dropped (a minute: the ring is far past
/// any plate at any speed but the lowest). It also keeps the time
/// difference far from the `u32` wrap.
pub const RING_MAX_MS: u32 = 60_000;

/// The start time of each key's ring. A new press of a key starts its
/// ring again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ripples {
    start: [Option<u32>; MAX_KEYS],
    held: KeySet,
}

impl Default for Ripples {
    fn default() -> Self {
        Self::new()
    }
}

impl Ripples {
    pub const fn new() -> Self {
        Self { start: [None; MAX_KEYS], held: KeySet::EMPTY }
    }

    /// Each frame, before [`crate::compose`]: a key pressed now and not
    /// in the last update starts a ring at `now_ms`.
    pub fn update(&mut self, pressed: KeySet, now_ms: u32) {
        for (i, start) in self.start.iter_mut().enumerate() {
            if pressed.contains(i) && !self.held.contains(i) {
                *start = Some(now_ms);
            } else if start.is_some_and(|t| now_ms.wrapping_sub(t) > RING_MAX_MS) {
                *start = None;
            }
        }
        self.held = pressed;
    }

    /// The rings: (key index, the ms since the press).
    pub(crate) fn rings(&self, now_ms: u32) -> impl Iterator<Item = (usize, u32)> + '_ {
        self.start.iter().enumerate().filter_map(move |(i, s)| s.map(|t| (i, now_ms.wrapping_sub(t))))
    }
}
