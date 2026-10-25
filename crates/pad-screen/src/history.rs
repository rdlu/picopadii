//! The input history of the bottom line (design §6.8.1).
//!
//! Fed with the state the host sees, once per pass or whenever it
//! changes: the D-pad after SOCD and the D-pad mode, and the other keys
//! as a mask over the model's keys. A new direction or a newly pressed
//! key starts an entry; inputs within [`Timing::combine_ms`] of the
//! entry's start join it (`↓+LB`). An entry stays *held* while one of
//! its inputs is still down; a released entry fades out after
//! [`Timing::fade_ms`]. An entry that comes after a pause gets a gap.
//! Fixed capacity: the oldest entry goes when a new one does not fit.

use pad_core::Dpad;

/// How many entries the history keeps (design: about 10 to 12).
pub const CAPACITY: usize = 12;

/// The time rules, in milliseconds. Proposals of §6.8.1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    /// Inputs within this time of an entry's start join it (three game
    /// frames: a 16 ms window, smaller than a screen frame, split real combos).
    pub combine_ms: u32,
    /// A released entry goes after this time.
    pub fade_ms: u32,
    /// An entry that starts after this long with nothing held gets a gap.
    pub pause_ms: u32,
}

impl Timing {
    pub const DEFAULT: Timing = Timing { combine_ms: 50, fade_ms: 2000, pause_ms: 500 };
}

impl Default for Timing {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// One history entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The direction, or [`Dpad::NONE`].
    pub dpad: Dpad,
    /// The other keys, as a mask over the model's keys (bit i: `keys[i]`).
    pub keys: u32,
    /// Whether one of its inputs is still down.
    pub held: bool,
    /// A pause came before it: drawn with a wider gap.
    pub after_pause: bool,
    /// When it started.
    pub start: u32,
    /// The last time it was held (its release, once released).
    pub last: u32,
    /// Its direction is still the current one.
    dpad_held: bool,
    /// Its keys that are still down.
    keys_held: u32,
}

impl Entry {
    const EMPTY: Entry = Entry {
        dpad: Dpad::NONE,
        keys: 0,
        held: false,
        after_pause: false,
        start: 0,
        last: 0,
        dpad_held: false,
        keys_held: 0,
    };
}

/// The history: at most [`CAPACITY`] entries, oldest first.
#[derive(Clone, Debug)]
pub struct History {
    timing: Timing,
    entries: [Entry; CAPACITY],
    len: usize,
    prev_dpad: Dpad,
    prev_keys: u32,
    /// Since when nothing is held; `None` while something is.
    idle_since: Option<u32>,
}

impl Default for History {
    fn default() -> Self {
        Self::new(Timing::DEFAULT)
    }
}

/// `a` is at least `ms` after `b`, on a wrapping millisecond clock.
fn elapsed(now: u32, since: u32) -> u32 {
    now.wrapping_sub(since)
}

impl History {
    pub const fn new(timing: Timing) -> Self {
        Self {
            timing,
            entries: [Entry::EMPTY; CAPACITY],
            len: 0,
            prev_dpad: Dpad::NONE,
            prev_keys: 0,
            idle_since: None,
        }
    }

    /// The entries, oldest first.
    pub fn entries(&self) -> &[Entry] {
        &self.entries[..self.len]
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    /// Takes the state at `now` (milliseconds, wrapping): the direction
    /// as the host sees it, and the other keys that are down.
    pub fn update(&mut self, now: u32, dpad: Dpad, keys: u32) {
        let dpad = dpad & Dpad::ALL;
        // 1. What is still held.
        for e in &mut self.entries[..self.len] {
            e.dpad_held &= e.dpad == dpad;
            e.keys_held &= keys;
            let held = e.dpad_held || e.keys_held != 0;
            if e.held {
                e.last = now;
            }
            e.held = held;
        }

        // 2. New inputs: a new direction, newly pressed keys.
        let new_dpad = dpad != self.prev_dpad && !dpad.is_empty();
        let new_keys = keys & !self.prev_keys;
        if new_dpad || new_keys != 0 {
            let combine = self.len > 0 && elapsed(now, self.entries[self.len - 1].start) < self.timing.combine_ms;
            if combine {
                let e = &mut self.entries[self.len - 1];
                if new_dpad {
                    e.dpad = dpad;
                    e.dpad_held = true;
                }
                e.keys |= new_keys;
                e.keys_held |= new_keys;
                e.held = true;
                e.last = now;
            } else {
                let after_pause = self.idle_since.is_some_and(|t| elapsed(now, t) >= self.timing.pause_ms);
                let e = Entry {
                    dpad: if new_dpad { dpad } else { Dpad::NONE },
                    keys: new_keys,
                    held: true,
                    after_pause,
                    start: now,
                    last: now,
                    dpad_held: new_dpad,
                    keys_held: new_keys,
                };
                self.push(e);
            }
        }

        // 3. Released entries fade out.
        let fade = self.timing.fade_ms;
        self.retain(|e| e.held || elapsed(now, e.last) < fade);

        let anything = !dpad.is_empty() || keys != 0;
        match (anything, self.idle_since) {
            (true, _) => self.idle_since = None,
            (false, None) => self.idle_since = Some(now),
            (false, Some(_)) => {}
        }
        self.prev_dpad = dpad;
        self.prev_keys = keys;
    }

    fn push(&mut self, e: Entry) {
        if self.len == CAPACITY {
            self.entries.copy_within(1.., 0);
            self.len -= 1;
        }
        self.entries[self.len] = e;
        self.len += 1;
    }

    fn retain(&mut self, keep: impl Fn(&Entry) -> bool) {
        let mut kept = 0;
        for i in 0..self.len {
            if keep(&self.entries[i]) {
                self.entries[kept] = self.entries[i];
                kept += 1;
            }
        }
        self.len = kept;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOWN: Dpad = Dpad::DOWN;
    const DOWN_RIGHT: Dpad = Dpad(Dpad::DOWN.0 | Dpad::RIGHT.0);
    const RIGHT: Dpad = Dpad::RIGHT;
    const A: u32 = 1 << 3;
    const LB: u32 = 1 << 5;

    fn summary(h: &History) -> std::vec::Vec<(u8, u32, bool, bool)> {
        h.entries().iter().map(|e| (e.dpad.0, e.keys, e.held, e.after_pause)).collect()
    }

    #[test]
    fn a_motion_then_a_button() {
        let mut h = History::default();
        h.update(0, DOWN, 0);
        h.update(100, DOWN_RIGHT, 0);
        h.update(200, RIGHT, 0);
        h.update(250, Dpad::NONE, 0);
        h.update(300, Dpad::NONE, A);
        h.update(350, Dpad::NONE, 0);
        assert_eq!(
            summary(&h),
            [
                (DOWN.0, 0, false, false),
                (DOWN_RIGHT.0, 0, false, false),
                (RIGHT.0, 0, false, false),
                (0, A, false, false)
            ]
        );
    }

    #[test]
    fn inputs_in_one_frame_join_and_stay_held() {
        let mut h = History::default();
        h.update(1000, DOWN, 0);
        h.update(1010, DOWN, LB);
        assert_eq!(summary(&h), [(DOWN.0, LB, true, false)]);
        // Still held while either is down.
        h.update(1500, Dpad::NONE, LB);
        assert_eq!(summary(&h), [(DOWN.0, LB, true, false)]);
        h.update(1600, Dpad::NONE, 0);
        assert_eq!(summary(&h), [(DOWN.0, LB, false, false)]);
        // Too late to join: a new entry.
        h.update(1620, DOWN, 0);
        h.update(1680, DOWN, A);
        assert_eq!(summary(&h)[1..], [(DOWN.0, 0, true, false), (0, A, true, false)]);
    }

    #[test]
    fn keys_pressed_up_to_50_ms_apart_join() {
        // The screen samples each 20 ms: keys pressed 30 ms apart land two
        // frames apart and still join.
        let mut h = History::default();
        h.update(1000, DOWN, 0);
        h.update(1020, DOWN, 0);
        h.update(1040, DOWN, LB);
        assert_eq!(summary(&h), [(DOWN.0, LB, true, false)]);
        h.update(1060, Dpad::NONE, 0);
        h.update(2000, Dpad::NONE, A);
        h.update(2060, Dpad::NONE, A | LB);
        assert_eq!(summary(&h)[1..], [(0, A, true, true), (0, LB, true, false)]);
    }

    #[test]
    fn a_direction_change_releases_the_old_direction() {
        let mut h = History::default();
        h.update(0, DOWN, 0);
        h.update(100, DOWN_RIGHT, 0);
        assert_eq!(summary(&h), [(DOWN.0, 0, false, false), (DOWN_RIGHT.0, 0, true, false)]);
        // Back to down: a new entry, not the old one held again.
        h.update(200, DOWN, 0);
        assert_eq!(summary(&h)[2], (DOWN.0, 0, true, false));
        assert!(!h.entries()[0].held);
    }

    #[test]
    fn a_pause_gives_a_gap() {
        let mut h = History::default();
        h.update(0, Dpad::NONE, A);
        h.update(50, Dpad::NONE, 0);
        h.update(400, Dpad::NONE, A);
        h.update(450, Dpad::NONE, 0);
        h.update(1500, DOWN, LB);
        assert_eq!(summary(&h), [(0, A, false, false), (0, A, false, false), (DOWN.0, LB, true, true)]);
    }

    #[test]
    fn released_entries_fade_held_ones_stay() {
        let mut h = History::default();
        h.update(0, Dpad::NONE, LB);
        h.update(10, Dpad::NONE, LB | A);
        h.update(30, Dpad::NONE, LB);
        h.update(60, DOWN, LB);
        h.update(70, Dpad::NONE, LB);
        // LB+A is held (LB down), the down entry was released at 70.
        h.update(2069, Dpad::NONE, LB);
        assert_eq!(h.entries().len(), 2);
        h.update(2070, Dpad::NONE, LB);
        assert_eq!(summary(&h), [(0, LB | A, true, false)]);
        h.update(3000, Dpad::NONE, 0);
        h.update(4999, Dpad::NONE, 0);
        assert_eq!(h.entries().len(), 1);
        h.update(5000, Dpad::NONE, 0);
        assert!(h.entries().is_empty());
    }

    #[test]
    fn keeps_the_newest_when_full() {
        let mut h = History::default();
        for i in 0..20u32 {
            h.update(i * 100, Dpad::NONE, 1 << (i % 8));
            h.update(i * 100 + 50, Dpad::NONE, 0);
        }
        assert_eq!(h.entries().len(), CAPACITY);
        assert_eq!(h.entries()[CAPACITY - 1].keys, 1 << (19 % 8));
        assert_eq!(h.entries()[0].start, (20 - CAPACITY as u32) * 100);
    }

    #[test]
    fn the_clock_may_wrap() {
        let mut h = History::default();
        let t = u32::MAX - 5;
        h.update(t, DOWN, 0);
        h.update(t.wrapping_add(10), DOWN, A);
        assert_eq!(summary(&h), [(DOWN.0, A, true, false)]);
        h.update(t.wrapping_add(20), Dpad::NONE, 0);
        h.update(t.wrapping_add(2019), Dpad::NONE, 0);
        assert_eq!(h.entries().len(), 1);
        h.update(t.wrapping_add(2020), Dpad::NONE, 0);
        assert!(h.entries().is_empty());
    }
}
