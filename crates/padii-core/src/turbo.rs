//! Turbo (configuration §7.4, round 12): while a key with turbo on is
//! held, its output goes on and off at the rate, pressed first.
//!
//! [`Turbo`] keeps one phase per pin: a press starts pressed at once (no
//! wait for a shared clock, so turbo adds no latency to the first
//! press), then toggles each half period, from the pass timestamps (no
//! timer). The next toggle is the last one plus the half period, not the
//! pass time plus it, so the rate stays exact over time whatever the
//! pass jitter; a pass that comes late (a flash step stops the core for
//! about 45 ms) catches up, and one more than a period late starts the
//! phase again from that pass.
//!
//! [`Turbo::update`] gives the pins in their **off** half. The pipeline
//! drops them from the output after the map: a button that only those
//! pins give is released, and a direction that only those pins give is
//! taken away *after* SOCD (so SOCD always sees the held keys, and a
//! turbo Left held with Right under last wins goes Left, nothing, Left,
//! never Right). A key released ends its output at once (its pin is not
//! in the game sample any more), and a press again starts pressed.
//!
//! A latched key (design §6.4) keeps the turbo it went down with until
//! it is released: [`Turbo::latch`] holds its pin out of [`Turbo::set`],
//! and [`Turbo::unlatch`] gives it the set's turbo again.
//!
//! Cost: with no turbo key held, two compares; with some held, a step
//! per held turbo pin.

use crate::PinSample;

/// The fork's default rate, presses per second (GP2040-CE's turbo shot
/// count default).
pub const DEFAULT_RATE: u8 = 10;
/// The rate's limits.
pub const MIN_RATE: u8 = 2;
pub const MAX_RATE: u8 = 30;

const PINS: usize = 48;

/// The turbo state of the pad: which pins have it, the rate, and each
/// held pin's phase. One per pad, in the pipeline.
#[derive(Clone, Debug)]
pub struct Turbo {
    /// The pins with turbo on now: the set's pins, but a latched pin
    /// keeps its own.
    pins: u64,
    /// The pins of the last [`Turbo::set`].
    wanted: u64,
    /// The latched pins: [`Turbo::set`] does not change their turbo.
    latched: u64,
    /// The on half and the off half of a period, in µs.
    on_us: u32,
    off_us: u32,
    /// The turbo pins held at the last pass.
    held: u64,
    /// The held turbo pins in their off half.
    off: u64,
    /// Each held pin's next toggle: the low 32 bits of the µs time (a
    /// held pin is looked at every pass, far less than 35 minutes apart).
    next: [u32; PINS],
}

impl Default for Turbo {
    fn default() -> Self {
        Self::new()
    }
}

impl Turbo {
    /// No turbo pins, the default rate.
    pub const fn new() -> Self {
        let (on_us, off_us) = halves(DEFAULT_RATE);
        Self { pins: 0, wanted: 0, latched: 0, on_us, off_us, held: 0, off: 0, next: [0; PINS] }
    }

    /// The pins with turbo on now (a latched pin keeps its own).
    pub const fn pins(&self) -> u64 {
        self.pins
    }

    /// Sets the turbo pins and the rate (presses per second, clamped to
    /// [`MIN_RATE`]–[`MAX_RATE`]). A pin that keeps turbo keeps its
    /// phase; a pin that loses it is plain from this pass on; a pin that
    /// gains it while held starts pressed. A latched pin keeps its turbo
    /// until [`Turbo::unlatch`].
    pub fn set(&mut self, pins: u64, rate: u8) {
        (self.on_us, self.off_us) = halves(rate);
        self.wanted = pins;
        self.apply();
    }

    /// The held keys of a map change: `pins` keep the turbo they have
    /// until [`Turbo::unlatch`] (design §6.4).
    pub fn latch(&mut self, pins: u64) {
        self.latched |= pins;
    }

    /// `pins` are released: from their next press they take the turbo of
    /// the last [`Turbo::set`].
    pub fn unlatch(&mut self, pins: u64) {
        self.latched &= !pins;
        self.apply();
    }

    fn apply(&mut self) {
        self.pins = (self.wanted & !self.latched) | (self.pins & self.latched);
        self.held &= self.pins;
        self.off &= self.pins;
    }

    /// One pass: `held` is the game pins held now (others are ignored),
    /// read at `now_us`. Returns the turbo pins in their off half: the
    /// pipeline drops their output this pass.
    pub fn update(&mut self, held: PinSample, now_us: u64) -> u64 {
        let held = held.0 & self.pins;
        if held == 0 && self.held == 0 {
            return 0;
        }
        let pressed = held & !self.held;
        self.held = held;
        // Released: off at once (and nothing to drop: not held).
        self.off &= held;
        #[allow(
            clippy::cast_possible_truncation,
            reason = "a 32-bit µs clock: it wraps after 71 minutes, and wrapping_sub keeps the differences right"
        )]
        let now = now_us as u32;
        let mut bits = pressed;
        while bits != 0 {
            let pin = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            self.next[pin] = now.wrapping_add(self.on_us);
        }
        let mut bits = held & !pressed;
        while bits != 0 {
            let pin = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            let bit = 1u64 << pin;
            let next = &mut self.next[pin];
            let late = now.wrapping_sub(*next).cast_signed();
            if late < 0 {
                continue;
            }
            if late.cast_unsigned() >= self.on_us + self.off_us {
                // More than a period late: start again from this pass.
                self.off &= !bit;
                *next = now.wrapping_add(self.on_us);
                continue;
            }
            // One or two toggles are due.
            while now.wrapping_sub(*next).cast_signed() >= 0 {
                let was_off = self.off & bit != 0;
                self.off ^= bit;
                *next = next.wrapping_add(if was_off { self.on_us } else { self.off_us });
            }
        }
        self.off
    }
}

/// The on and off halves of a period at `rate` presses per second.
const fn halves(rate: u8) -> (u32, u32) {
    let rate = if rate < MIN_RATE {
        MIN_RATE
    } else if rate > MAX_RATE {
        MAX_RATE
    } else {
        rate
    };
    let period = 1_000_000 / rate as u32;
    let on = period / 2;
    (on, period - on)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::Lcg;

    const A: u64 = 1 << 6;
    const B: u64 = 1 << 7;
    const MS: u64 = 1000;

    fn on(t: &mut Turbo, held: u64, now: u64) -> bool {
        t.update(PinSample(held), now) & A == 0
    }

    #[test]
    fn nothing_held_nothing_dropped() {
        let mut t = Turbo::new();
        t.set(A, 10);
        assert_eq!(t.update(PinSample(0), 0), 0);
        assert_eq!(t.update(PinSample(B), 5), 0);
    }

    #[test]
    fn starts_pressed_then_toggles_each_half() {
        let mut t = Turbo::new();
        t.set(A, 10);
        let start = 1_000_000;
        assert!(on(&mut t, A, start));
        assert!(on(&mut t, A, start + 49 * MS));
        assert!(!on(&mut t, A, start + 50 * MS));
        assert!(!on(&mut t, A, start + 99 * MS));
        assert!(on(&mut t, A, start + 100 * MS));
        assert!(!on(&mut t, A, start + 150 * MS));
    }

    #[test]
    fn a_release_ends_it_and_a_press_starts_pressed() {
        let mut t = Turbo::new();
        t.set(A, 10);
        on(&mut t, A, 0);
        assert!(!on(&mut t, A, 60 * MS));
        assert_eq!(t.update(PinSample(0), 61 * MS), 0);
        assert!(on(&mut t, A, 62 * MS));
    }

    #[test]
    fn keys_have_their_own_phase() {
        let mut t = Turbo::new();
        t.set(A | B, 10);
        t.update(PinSample(A), 0);
        assert_eq!(t.update(PinSample(A | B), 60 * MS), A);
        assert_eq!(t.update(PinSample(A | B), 110 * MS), B);
    }

    #[test]
    fn a_late_pass_restarts_the_phase() {
        let mut t = Turbo::new();
        t.set(A, 10);
        on(&mut t, A, 0);
        // 45 ms late (a flash erase): caught up, the phase kept.
        assert!(!on(&mut t, A, 95 * MS));
        assert!(on(&mut t, A, 100 * MS));
        // Seconds late: pressed again from this pass.
        assert!(on(&mut t, A, 5_000 * MS));
        assert!(!on(&mut t, A, 5_050 * MS));
    }

    #[test]
    fn the_rate_is_clamped() {
        assert_eq!(halves(0), halves(MIN_RATE));
        assert_eq!(halves(255), halves(MAX_RATE));
        assert_eq!(halves(10), (50_000, 50_000));
        let (a, b) = halves(30);
        assert_eq!(a + b, 33_333);
    }

    #[test]
    fn set_keeps_the_phase_of_kept_pins() {
        let mut t = Turbo::new();
        t.set(A | B, 10);
        t.update(PinSample(A | B), 0);
        assert_eq!(t.update(PinSample(A | B), 60 * MS), A | B);
        t.set(A, 10);
        assert_eq!(t.update(PinSample(A | B), 61 * MS), A);
        // B gains turbo again while held: pressed first.
        t.set(A | B, 10);
        assert_eq!(t.update(PinSample(A | B), 62 * MS), A);
    }

    #[test]
    fn a_latched_pin_keeps_its_turbo_until_unlatched() {
        let mut t = Turbo::new();
        t.set(A, 10);
        t.update(PinSample(A | B), 0);
        t.latch(A | B);
        // The set gives B turbo and takes A's: both stay as they were.
        t.set(B, 10);
        assert_eq!(t.pins(), A);
        assert_eq!(t.update(PinSample(A | B), 60 * MS), A);
        // A released: plain from its next press; B keeps no turbo until
        // it is released.
        t.unlatch(A);
        assert_eq!(t.pins(), 0);
        assert_eq!(t.update(PinSample(B), 61 * MS), 0);
        t.unlatch(B);
        assert_eq!(t.pins(), B);
        // B pressed again: turbo, pressed first.
        t.update(PinSample(0), 62 * MS);
        assert_eq!(t.update(PinSample(B), 63 * MS), 0);
        assert_eq!(t.update(PinSample(B), 120 * MS), B);
    }

    /// Random pass times for 10 s at every rate: the presses (off → on
    /// edges, the first press included) are the rate × 10, ±1, and the
    /// key is on about half the time.
    #[test]
    fn the_rate_holds_over_time() {
        let mut rng = Lcg(5);
        for rate in MIN_RATE..=MAX_RATE {
            let mut t = Turbo::new();
            t.set(A, rate);
            let start = u64::from(rng.next());
            let mut now = start;
            let (mut presses, mut was_on, mut on_us) = (0u32, false, 0u64);
            while now < start + 10_000_000 {
                let step = rng.range(50, 400);
                let is_on = on(&mut t, A, now);
                if is_on {
                    on_us += step;
                }
                presses += u32::from(is_on && !was_on);
                was_on = is_on;
                now += step;
            }
            let want = u32::from(rate) * 10;
            assert!(presses.abs_diff(want) <= 1, "rate {rate}: {presses} presses");
            let share = on_us as f64 / 10_000_000.0;
            assert!((share - 0.5).abs() < 0.01, "rate {rate}: on {share}");
        }
    }

    /// Across the 32-bit wrap of the µs time.
    #[test]
    fn the_wrap_of_the_low_bits() {
        let mut t = Turbo::new();
        t.set(A, 10);
        let start = u64::from(u32::MAX) - 20 * MS;
        assert!(on(&mut t, A, start));
        assert!(!on(&mut t, A, start + 50 * MS));
        assert!(on(&mut t, A, start + 100 * MS));
    }
}
