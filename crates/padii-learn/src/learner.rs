//! From pin masks to key presses: which GPIO each press was on.
//!
//! The learn identity sends the debounced pins on each change. The
//! learner turns that stream into one [`Outcome`] per press of a key:
//!
//! - a press starts when a pin goes down from nothing held, and gathers
//!   every pin seen down until all are up again;
//! - it ends [`Timing::settle_ms`] after the release. A new press of the
//!   same pin before [`Timing::bounce_ms`] is a bounce (the firmware's
//!   debounce already hides contact bounce of a few ms, so a re-press
//!   that comes later than the debounce but faster than a finger is a
//!   switch that chatters), and the press goes on;
//! - two or more pins in one press are [`Outcome::TwoAtOnce`]: two keys
//!   at once, or one switch that shorts two pins;
//! - a pin that was already learned is [`Outcome::Again`].
//!
//! Pins held when the learner starts (in the first report) or resumes
//! ([`Learner::resume`]) are not a press: they are ignored until they go
//! up, and reported once as [`Outcome::HeldAtStart`].
//!
//! Time is in ms, from any origin, never going back. No clock here: the
//! caller passes the time, so the tests run a scripted stream.

/// How long the learner waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    /// After the release, a press of the same pin within this is a bounce.
    pub bounce_ms: u64,
    /// After the release, the press is over when nothing is pressed for
    /// this long. At least `bounce_ms`.
    pub settle_ms: u64,
}

impl Default for Timing {
    fn default() -> Self {
        Self { bounce_ms: 60, settle_ms: 150 }
    }
}

/// What a press gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// One new pin. `bounces`: how many times it came back within
    /// [`Timing::bounce_ms`] of a release.
    Found { gpio: u8, bounces: u32 },
    /// A pin that is already learned (its index in the learned list).
    Again { gpio: u8, index: usize },
    /// Several pins in one press, in GPIO order.
    TwoAtOnce { gpios: Vec<u8> },
    /// Pins that were down when learning started or resumed, in GPIO
    /// order: a key held, or a pin stuck low (a short, a switch stuck).
    HeldAtStart { gpios: Vec<u8> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Nothing pressed (apart from the ignored pins).
    Idle,
    /// Pins down: every pin seen down since the press started.
    Down { seen: u64, bounces: u32 },
    /// All up since `at`.
    Up { seen: u64, bounces: u32, at: u64 },
}

/// The pins as a list of GPIO numbers.
pub fn gpios(mask: u64) -> Vec<u8> {
    (0..64).filter(|&g| mask & (1 << g) != 0).collect()
}

#[derive(Clone, Debug)]
pub struct Learner {
    pub timing: Timing,
    state: State,
    /// Held at start or resume: ignored until they go up.
    ignored: u64,
    /// Whether the next report is the first one.
    first: bool,
    /// The learned pins, in order.
    learned: Vec<u8>,
    /// Every pin seen down at any time (the held-at-start ones too).
    seen_ever: u64,
    /// The last mask, as the pad sent it.
    last: u64,
}

impl Default for Learner {
    fn default() -> Self {
        Self::new(Timing::default())
    }
}

impl Learner {
    pub fn new(timing: Timing) -> Self {
        Self { timing, state: State::Idle, ignored: 0, first: true, learned: Vec::new(), seen_ever: 0, last: 0 }
    }

    /// The learned pins, in the order they were found.
    pub fn learned(&self) -> &[u8] {
        &self.learned
    }

    /// The pins down in the last report.
    pub fn held(&self) -> u64 {
        self.last
    }

    /// Every pin seen down since the start.
    pub fn seen_ever(&self) -> u64 {
        self.seen_ever
    }

    /// Whether a press is under way (the caller should not prompt for
    /// the next key yet).
    pub fn busy(&self) -> bool {
        self.state != State::Idle
    }

    /// Forgets the last learned pin (an undo in the wizard).
    pub fn forget_last(&mut self) -> Option<u8> {
        self.learned.pop()
    }

    /// Takes the pins of a report at time `now`. Returns what a press
    /// that ended gave, if one did.
    pub fn feed(&mut self, now: u64, mask: u64) -> Option<Outcome> {
        self.last = mask;
        self.seen_ever |= mask;
        let mut out = None;
        if self.first {
            self.first = false;
            self.ignored = mask;
            if mask != 0 {
                out = Some(Outcome::HeldAtStart { gpios: gpios(mask) });
            }
        }
        // An ignored pin counts again once it is up.
        self.ignored &= mask;
        let down = mask & !self.ignored;
        self.state = match self.state {
            State::Idle if down != 0 => State::Down { seen: down, bounces: 0 },
            State::Idle => State::Idle,
            State::Down { seen, bounces } if down != 0 => State::Down { seen: seen | down, bounces },
            State::Down { seen, bounces } => State::Up { seen, bounces, at: now },
            State::Up { seen, bounces, at } if down != 0 => {
                if now.saturating_sub(at) < self.timing.bounce_ms && down & !seen == 0 {
                    State::Down { seen, bounces: bounces + 1 }
                } else {
                    // A new press: the one before is over.
                    let done = self.finish(seen, bounces);
                    out = out.or(Some(done));
                    State::Down { seen: down, bounces: 0 }
                }
            }
            s @ State::Up { .. } => s,
        };
        out.or_else(|| self.tick(now))
    }

    /// Ends a released press once [`Timing::settle_ms`] has passed. Call
    /// it between reports: the pad sends only on change.
    pub fn tick(&mut self, now: u64) -> Option<Outcome> {
        let State::Up { seen, bounces, at } = self.state else { return None };
        if now.saturating_sub(at) < self.timing.settle_ms.max(self.timing.bounce_ms) {
            return None;
        }
        self.state = State::Idle;
        Some(self.finish(seen, bounces))
    }

    /// Starts again after a pause (the wizard asks for a name, the
    /// learner does not see the pad): a press under way is dropped, and
    /// the pins `held` now are ignored until they go up.
    pub fn resume(&mut self, held: u64) -> Option<Outcome> {
        self.state = State::Idle;
        self.first = false;
        self.last = held;
        self.ignored = held;
        (held != 0).then(|| Outcome::HeldAtStart { gpios: gpios(held) })
    }

    fn finish(&mut self, seen: u64, bounces: u32) -> Outcome {
        if seen.count_ones() > 1 {
            return Outcome::TwoAtOnce { gpios: gpios(seen) };
        }
        let gpio = seen.trailing_zeros() as u8;
        if let Some(index) = self.learned.iter().position(|&g| g == gpio) {
            return Outcome::Again { gpio, index };
        }
        self.learned.push(gpio);
        Outcome::Found { gpio, bounces }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feeds `(time, mask)` reports, then ticks far later; returns every
    /// outcome.
    fn run(l: &mut Learner, steps: &[(u64, u64)]) -> Vec<Outcome> {
        let mut out: Vec<Outcome> = steps.iter().filter_map(|&(t, m)| l.feed(t, m)).collect();
        let end = steps.last().map_or(0, |s| s.0) + 10_000;
        out.extend(l.tick(end));
        out
    }

    #[test]
    fn one_press_one_pin() {
        let mut l = Learner::default();
        assert_eq!(run(&mut l, &[(0, 0), (100, 1 << 5), (200, 0)]), [Outcome::Found { gpio: 5, bounces: 0 }]);
        assert_eq!(l.learned(), [5]);
    }

    #[test]
    fn the_press_ends_only_after_the_settle_time() {
        let mut l = Learner::default();
        assert_eq!(l.feed(0, 1 << 3), Some(Outcome::HeldAtStart { gpios: vec![3] }));
        assert_eq!(l.feed(10, 0), None);
        assert_eq!(l.feed(20, 1 << 4), None);
        assert!(l.busy());
        assert_eq!(l.feed(100, 0), None);
        assert_eq!(l.tick(100 + 149), None);
        assert_eq!(l.tick(100 + 150), Some(Outcome::Found { gpio: 4, bounces: 0 }));
        assert!(!l.busy());
    }

    #[test]
    fn two_pins_in_one_press() {
        let mut l = Learner::default();
        let out = run(&mut l, &[(0, 0), (100, 1 << 6), (120, 1 << 6 | 1 << 7), (130, 1 << 7), (200, 0)]);
        assert_eq!(out, [Outcome::TwoAtOnce { gpios: vec![6, 7] }]);
        assert!(l.learned().is_empty());
    }

    #[test]
    fn a_key_that_bounces() {
        let mut l = Learner::default();
        // Down, up, down again 20 ms later, up: one press, one bounce.
        let out = run(&mut l, &[(0, 0), (100, 1 << 9), (180, 0), (200, 1 << 9), (260, 0)]);
        assert_eq!(out, [Outcome::Found { gpio: 9, bounces: 1 }]);
    }

    #[test]
    fn a_fast_second_press_of_another_key_is_its_own_press() {
        let mut l = Learner::default();
        let out = run(&mut l, &[(0, 0), (100, 1 << 9), (180, 0), (190, 1 << 10), (260, 0)]);
        assert_eq!(out, [Outcome::Found { gpio: 9, bounces: 0 }, Outcome::Found { gpio: 10, bounces: 0 }]);
    }

    #[test]
    fn a_slow_second_press_of_the_same_key_is_again() {
        let mut l = Learner::default();
        let out = run(&mut l, &[(0, 0), (100, 1 << 9), (180, 0), (300, 1 << 9), (400, 0)]);
        assert_eq!(out, [Outcome::Found { gpio: 9, bounces: 0 }, Outcome::Again { gpio: 9, index: 0 }]);
    }

    #[test]
    fn held_at_start_is_ignored_until_released() {
        let mut l = Learner::default();
        let out = run(
            &mut l,
            &[
                (0, 1 << 20),
                // Still held while another key is pressed: not part of it.
                (100, 1 << 20 | 1 << 2),
                (150, 1 << 20),
                (400, 0),
                // Released, it counts again.
                (600, 1 << 20),
                (700, 0),
            ],
        );
        assert_eq!(
            out,
            [
                Outcome::HeldAtStart { gpios: vec![20] },
                Outcome::Found { gpio: 2, bounces: 0 },
                Outcome::Found { gpio: 20, bounces: 0 },
            ]
        );
    }

    #[test]
    fn resume_drops_a_press_and_ignores_what_is_held() {
        let mut l = Learner::default();
        l.feed(0, 0);
        l.feed(10, 1 << 1);
        // Still held after the pause: ignored, reported once.
        assert_eq!(l.resume(1 << 1), Some(Outcome::HeldAtStart { gpios: vec![1] }));
        assert!(!l.busy());
        assert_eq!(l.feed(510, 0), None);
        assert_eq!(l.tick(10_000), None);
        assert!(l.learned().is_empty());
        // Nothing held: a press right after counts.
        assert_eq!(l.resume(0), None);
        assert_eq!(l.feed(20_000, 1 << 4), None);
        assert_eq!(l.feed(20_100, 0), None);
        assert_eq!(l.tick(30_000), Some(Outcome::Found { gpio: 4, bounces: 0 }));
    }

    #[test]
    fn forget_last_allows_learning_again() {
        let mut l = Learner::default();
        run(&mut l, &[(0, 0), (100, 1 << 5), (200, 0)]);
        assert_eq!(l.forget_last(), Some(5));
        let out = run(&mut l, &[(1000, 1 << 5), (1100, 0)]);
        assert_eq!(out, [Outcome::Found { gpio: 5, bounces: 0 }]);
    }

    #[test]
    fn gpio_lists() {
        assert_eq!(gpios(0), Vec::<u8>::new());
        assert_eq!(gpios(1 | 1 << 47 | 1 << 63), [0, 47, 63]);
    }
}
