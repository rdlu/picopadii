//! Eager debounce: raw pin reads → debounced [`PinSample`] (design §9.5,
//! §9.6 rule 1).
//!
//! The rule, per pin:
//!
//! - **Press:** reported on the first read that shows the pin pressed. No
//!   delay.
//! - **Release:** reported once the pin has read released, with no
//!   pressed read in between, for the whole window. A bounce back to
//!   pressed restarts the wait.
//!
//! So a bounce can never end a press, and debounce delays only releases.
//! The cost: a glitch on a released pin is a press that lasts one window.
//!
//! The work is bit operations on the whole sample, plus one timestamp per
//! pin that is waiting to be released.

use crate::PinSample;

/// The default window: 5 ms.
pub const DEFAULT_WINDOW_US: u32 = 5_000;

/// The GPIOs that the debouncer tracks: the 48 of the RP2350B. Higher
/// bits are always released.
pub const PINS: usize = 48;
const PIN_MASK: u64 = (1 << PINS) - 1;

#[derive(Clone, Debug)]
pub struct Debouncer {
    window_us: u64,
    /// The debounced state.
    state: u64,
    /// Pressed pins that read released: their release is pending.
    pending: u64,
    /// For each pending pin, the time of the first released read.
    released_at: [u64; PINS],
}

impl Default for Debouncer {
    fn default() -> Self {
        Self::new(DEFAULT_WINDOW_US)
    }
}

impl Debouncer {
    /// A debouncer with all pins released. A window of 0 passes the raw
    /// reads through.
    pub const fn new(window_us: u32) -> Self {
        Self { window_us: window_us as u64, state: 0, pending: 0, released_at: [0; PINS] }
    }

    /// The debounced state after the last [`update`](Self::update).
    pub const fn state(&self) -> PinSample {
        PinSample(self.state)
    }

    /// Takes one raw read at `now_us` (a monotonic clock, µs) and returns
    /// the debounced state.
    pub fn update(&mut self, raw: PinSample, now_us: u64) -> PinSample {
        let raw = raw.0 & PIN_MASK;
        // Presses: at once. A pressed read also cancels a pending release.
        self.state |= raw;
        self.pending &= !raw;

        // Pressed pins that read released for the first time: start the wait.
        let mut new = self.state & !raw & !self.pending;
        self.pending |= new;
        while new != 0 {
            self.released_at[new.trailing_zeros() as usize] = now_us;
            new &= new - 1;
        }

        // Pending pins whose wait is over: release them.
        let mut waiting = self.pending;
        while waiting != 0 {
            let pin = waiting.trailing_zeros() as usize;
            let bit = 1 << pin;
            waiting &= !bit;
            if now_us.saturating_sub(self.released_at[pin]) >= self.window_us {
                self.state &= !bit;
                self.pending &= !bit;
            }
        }
        PinSample(self.state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{vec, vec::Vec};

    const W: u64 = DEFAULT_WINDOW_US as u64;

    fn at(d: &mut Debouncer, raw: u64, t: u64) -> u64 {
        d.update(PinSample(raw), t).0
    }

    #[test]
    fn a_press_shows_on_the_first_read() {
        let mut d = Debouncer::default();
        assert_eq!(at(&mut d, 0, 0), 0);
        assert_eq!(at(&mut d, 1 << 6, 1000), 1 << 6);
    }

    #[test]
    fn bounces_after_a_press_are_ignored() {
        let mut d = Debouncer::default();
        at(&mut d, 1, 0);
        for (i, raw) in [0, 1, 0, 0, 1, 0, 1].into_iter().enumerate() {
            assert_eq!(at(&mut d, raw, 100 + i as u64 * 500), 1, "read {i}");
        }
    }

    #[test]
    fn a_release_shows_after_the_window() {
        let mut d = Debouncer::default();
        at(&mut d, 1, 0);
        assert_eq!(at(&mut d, 0, 10_000), 1);
        assert_eq!(at(&mut d, 0, 10_000 + W - 1), 1);
        assert_eq!(at(&mut d, 0, 10_000 + W), 0);
    }

    #[test]
    fn a_bounce_during_the_release_restarts_the_wait() {
        let mut d = Debouncer::default();
        at(&mut d, 1, 0);
        at(&mut d, 0, 10_000);
        at(&mut d, 1, 13_000);
        assert_eq!(at(&mut d, 0, 14_000), 1);
        assert_eq!(at(&mut d, 0, 10_000 + W), 1);
        assert_eq!(at(&mut d, 0, 14_000 + W - 1), 1);
        assert_eq!(at(&mut d, 0, 14_000 + W), 0);
    }

    #[test]
    fn a_new_press_after_a_release_is_immediate() {
        let mut d = Debouncer::default();
        at(&mut d, 1, 0);
        at(&mut d, 0, 1000);
        assert_eq!(at(&mut d, 0, 1000 + W), 0);
        assert_eq!(at(&mut d, 1, 1001 + W), 1);
    }

    #[test]
    fn pins_are_independent() {
        let mut d = Debouncer::default();
        let (a, b) = (1 << 2, 1 << 47);
        at(&mut d, a | b, 0);
        at(&mut d, b, 1000); // a starts its release
        assert_eq!(at(&mut d, 0, 3000), a | b); // b starts its release
        assert_eq!(at(&mut d, 0, 1000 + W), b);
        assert_eq!(at(&mut d, 0, 3000 + W), 0);
    }

    #[test]
    fn the_window_is_configurable_and_zero_passes_through() {
        let mut d = Debouncer::new(1000);
        at(&mut d, 1, 0);
        at(&mut d, 0, 500);
        assert_eq!(at(&mut d, 0, 1499), 1);
        assert_eq!(at(&mut d, 0, 1500), 0);

        let mut d = Debouncer::new(0);
        for (t, raw) in [1, 0, 1, 1, 0].into_iter().enumerate() {
            assert_eq!(at(&mut d, raw, t as u64), raw);
        }
    }

    #[test]
    fn bits_above_the_bank_are_dropped() {
        let mut d = Debouncer::default();
        assert_eq!(at(&mut d, 1 << 48 | 1 << 63 | 1, 0), 1);
    }

    #[test]
    fn a_clock_that_does_not_move_does_not_release() {
        let mut d = Debouncer::default();
        at(&mut d, 1, 7);
        assert_eq!(at(&mut d, 0, 7), 1);
        assert_eq!(at(&mut d, 0, 0), 1); // a clock going back is no time
    }

    /// A small LCG (Knuth's MMIX constants), so the test needs no crate.
    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> u32 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (self.0 >> 33) as u32
        }

        /// Uniform in `lo..=hi`.
        fn range(&mut self, lo: u64, hi: u64) -> u64 {
            lo + self.next() as u64 % (hi - lo + 1)
        }
    }

    /// One pin's true key presses and its raw level over time.
    struct Key {
        bit: u64,
        /// Raw level changes, `(time, pressed)`, in time order.
        edges: Vec<(u64, bool)>,
        /// The true presses: `(press, release, release bounce end)`.
        presses: Vec<(u64, u64, u64)>,
    }

    impl Key {
        fn level(&self, t: u64) -> bool {
            let n = self.edges.partition_point(|(at, _)| *at <= t);
            n > 0 && self.edges[n - 1].1
        }

        /// Is the key truly held at `t` (from the press to the release)?
        fn held(&self, t: u64) -> bool {
            self.presses.iter().any(|(p, r, _)| (*p..*r).contains(&t))
        }
    }

    /// A bounce burst from `t`: toggles a few µs to 1 ms apart, ending on
    /// `end_level`, all within `max_us`. Returns the end of the burst.
    fn burst(rng: &mut Lcg, edges: &mut Vec<(u64, bool)>, t: u64, end_level: bool, max_us: u64) -> u64 {
        let mut now = t;
        let mut level = end_level;
        edges.push((now, level));
        for _ in 0..rng.range(0, 8) {
            let step = rng.range(5, 1000);
            if now + step - t >= max_us {
                break;
            }
            now += step;
            level = !level;
            edges.push((now, level));
        }
        if level != end_level {
            now += 5;
            edges.push((now, end_level));
        }
        now
    }

    fn random_key(rng: &mut Lcg, pin: usize, until: u64, window: u64, max_read_gap: u64) -> Key {
        let bounce_max = window * 4 / 5;
        let mut key = Key { bit: 1 << pin, edges: vec![], presses: vec![] };
        let mut t = rng.range(0, 20_000);
        while t < until {
            let press = t;
            let settled = burst(rng, &mut key.edges, press, true, bounce_max);
            // Held long enough to be read at least once after the bounce.
            let release = settled + rng.range(max_read_gap + 1, 60_000);
            let end = burst(rng, &mut key.edges, release, false, bounce_max);
            key.presses.push((press, release, end));
            // Released long enough for the debouncer to see the release.
            t = end + window + 2 * max_read_gap + rng.range(1, 40_000);
        }
        key
    }

    /// Random keys with random bounce, read at random intervals. Checks
    /// that each press shows on the first pressed read; that no release
    /// shows while a key is held or still bouncing, nor less than a window
    /// after a pressed read; that each release shows within the window
    /// plus two reads of the bounce end; and that no key stays pressed.
    #[test]
    fn random_bounce_never_delays_a_press_nor_ends_one_early() {
        for seed in 0..40u64 {
            let mut rng = Lcg(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            let window = [DEFAULT_WINDOW_US as u64, 1000, 10_000][seed as usize % 3];
            let max_read_gap = 1500;
            let until = 1_000_000;
            let pins = [0, 2, 9, 16, 21, 27, 31, 32, 40, 47];
            let keys: Vec<Key> = pins.iter().map(|&p| random_key(&mut rng, p, until, window, max_read_gap)).collect();

            let mut d = Debouncer::new(window as u32);
            let mut prev = 0u64;
            let mut press_reads: Vec<Vec<u64>> = vec![vec![]; keys.len()];
            let mut release_reads: Vec<Vec<u64>> = vec![vec![]; keys.len()];
            let mut last_pressed_read = vec![0u64; keys.len()];
            let mut t = 0;
            let end = until + 200_000;
            while t < end {
                let raw = keys.iter().filter(|k| k.level(t)).fold(0, |m, k| m | k.bit);
                let out = d.update(PinSample(raw), t).0;
                for (n, k) in keys.iter().enumerate() {
                    let (was, is, raw_on) = (prev & k.bit != 0, out & k.bit != 0, raw & k.bit != 0);
                    // A press is never delayed.
                    if !was && raw_on {
                        assert!(is, "seed {seed} pin {} t {t}: press delayed", k.bit.trailing_zeros());
                    }
                    if raw_on {
                        last_pressed_read[n] = t;
                    }
                    if !was && is {
                        press_reads[n].push(t);
                    }
                    if was && !is {
                        // Never while held, never during the release bounce.
                        assert!(!k.held(t), "seed {seed} pin {}: release at {t} while held", k.bit.trailing_zeros());
                        let (_, _, bounce_end) = *k.presses.iter().rev().find(|(p, _, _)| *p <= t).unwrap();
                        assert!(t >= bounce_end, "seed {seed}: release at {t} while bouncing");
                        assert!(t - last_pressed_read[n] > window, "seed {seed}: release at {t} too soon");
                        release_reads[n].push(t);
                    }
                }
                prev = out;
                t += rng.range(100, max_read_gap);
            }

            // No stuck keys and no extra presses: one reported press and one
            // reported release for each true press, the release in time.
            assert_eq!(prev, 0, "seed {seed}: stuck {prev:#x}");
            for (n, k) in keys.iter().enumerate() {
                assert_eq!(press_reads[n].len(), k.presses.len(), "seed {seed}: presses");
                assert_eq!(release_reads[n].len(), k.presses.len(), "seed {seed}: releases");
                for (&(_, _, bounce_end), &r) in k.presses.iter().zip(&release_reads[n]) {
                    assert!(r <= bounce_end + window + 2 * max_read_gap, "seed {seed}: release late at {r}");
                }
            }
        }
    }
}
