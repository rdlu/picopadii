//! The pace of core 0's input loop (2026-11-09, the relay boot's EP0
//! hang; design §10.3.3).
//!
//! The loop starts a pass each [`crate::profile::SCAN_US`]. It waits for
//! the start with a new `embassy_time::Timer::at` at each pass, not with
//! a `Ticker`:
//!
//! - A `Ticker` that is late returns at once from `next()`, with no
//!   wait (embassy-time 0.5, `Ticker::next`). When a pass takes longer
//!   than the period, the ticker never catches up, and the input task
//!   never gives the executor back. The other core 0 tasks stop: the USB
//!   task (EP0), the OUT endpoint's task, the storage task. The keys
//!   still work. The relay boot did this on the S16.
//! - A new `Timer` always waits once, also for a time in the past
//!   (embassy-time 0.5, `Timer::poll`, `yielded_once`). So the other
//!   tasks run between two passes, however long a pass is.
//!
//! [`Pace`] gives the start of the next pass: one period after the start
//! of the last one, or now if that time has gone. A late loop drops the
//! ticks that it missed: it does not run them back to back.
//!
//! Pure: no hardware types. The host tests include this file.

/// The start times of the input loop's passes, in µs since the boot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pace {
    period_us: u64,
    /// The start of the last pass that [`Self::next`] gave.
    last_us: u64,
}

impl Pace {
    /// A pace of one pass each `period_us`, from `now_us`.
    pub const fn new(now_us: u64, period_us: u64) -> Self {
        Self { period_us, last_us: now_us }
    }

    /// The start of the next pass, at `now_us` (the end of a pass): one
    /// period after the last start, or `now_us` if that is in the past.
    /// The caller waits for it with a new `Timer::at`, which waits once
    /// also when the time is now.
    pub fn next(&mut self, now_us: u64) -> u64 {
        self.last_us = self.last_us.saturating_add(self.period_us).max(now_us);
        self.last_us
    }

    /// Starts the pace again from `now_us`: the next pass starts one
    /// period after it (after a flash step that stopped both cores).
    pub fn restart(&mut self, now_us: u64) {
        self.last_us = now_us;
    }
}
