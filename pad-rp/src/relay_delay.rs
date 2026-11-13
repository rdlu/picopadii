//! The relay's added delay (2026-11-12; design §10.3.3, "Latency"): how
//! long a report of the controller on the host port waits in the pad
//! before the host has its copy. The channel's `RelayDelay` reads it
//! (`padctl host`).
//!
//! - **The arrival.** Core 1's host task notes the timer's low word (µs)
//!   when a full report comes in, in the report box (`relay::REPORT`).
//! - **To the endpoint.** Core 0 gives a copy to its IN endpoint: the time
//!   from the arrival ([`DelayClock::armed`]).
//! - **To the host.** The input loop sees the IN packet taken: the time
//!   from the arrival of that copy ([`DelayClock::taken`]). The loop sees
//!   it at its next pass, at most one pass (`profile::SCAN_US`) late.
//! - **Replaced** (2026-11-12, latest wins): a newer copy took the place
//!   of the copy that waited on the IN endpoint ([`DelayClock::replaced`]).
//!   The replaced copy counts in `to_endpoint` only.
//!
//! Core 0 keeps the counts and writes them to [`DELAYS`] (a seqlock, one
//! writer) after each change: one timer read and about 25 word stores for
//! each copy, at most one each 1 ms pass. Core 1 reads it for the reply.
//! A reset is a request number ([`ask_reset`], core 1): core 0 starts
//! again at its next copy, and the reply shows zeros until then.
//!
//! Pure: no hardware types. The host tests include this file.

// The default build has no host task: no relay runs, and no reply reads
// the counts.
#![cfg_attr(
    not(feature = "host-port"),
    allow(dead_code, reason = "the default build has no relay: only core 0's calls run, and they record nothing")
)]

use crate::relay::SeqLock;
use core::sync::atomic::{AtomicU32, Ordering};
use padii_proto::relay_delay::{DELAY_BUCKETS, Delays, RelayDelayReply};

/// The words of one [`Delays`]: the count, the sum (two words), the
/// longest delay, the buckets.
const DELAY_WORDS: usize = 4 + DELAY_BUCKETS;
/// The words of [`DelayBox`]: the reset number, both intervals, the
/// replaced copies.
const BOX_WORDS: usize = 1 + 2 * DELAY_WORDS + 1;
/// The word of the replaced copies in [`DelayBox`].
const REPLACED_WORD: usize = 1 + 2 * DELAY_WORDS;

fn put_words(d: &Delays, out: &mut [u32]) {
    let words = [d.count, d.sum_us as u32, (d.sum_us >> 32) as u32, d.max_us];
    for (o, w) in out.iter_mut().zip(words.iter().chain(d.buckets.iter())) {
        *o = *w;
    }
}

fn of_words(w: &[u32]) -> Delays {
    let at = |i: usize| w.get(i).copied().unwrap_or(0);
    Delays {
        count: at(0),
        sum_us: u64::from(at(1)) | (u64::from(at(2)) << 32),
        max_us: at(3),
        buckets: core::array::from_fn(|i| at(4 + i)),
    }
}

/// Core 0's counts for core 1: one writer, a read never waits.
pub struct DelayBox(SeqLock<BOX_WORDS>);

impl Default for DelayBox {
    fn default() -> Self {
        Self::new()
    }
}

impl DelayBox {
    pub const fn new() -> Self {
        Self(SeqLock::new())
    }

    /// Core 0: the counts of `clock`.
    pub fn put(&self, clock: &DelayClock) {
        let mut w = [0u32; BOX_WORDS];
        w[0] = clock.reset;
        put_words(&clock.to_endpoint, &mut w[1..=DELAY_WORDS]);
        put_words(&clock.to_host, &mut w[1 + DELAY_WORDS..REPLACED_WORD]);
        w[REPLACED_WORD] = clock.replaced;
        self.0.write(&w);
    }

    /// The reset number, both intervals and the replaced copies; `None`: a
    /// torn read.
    pub fn get(&self) -> Option<(u32, Delays, Delays, u32)> {
        let (_, w) = self.0.read()?;
        let to_host = of_words(&w[1 + DELAY_WORDS..REPLACED_WORD]);
        Some((w[0], of_words(&w[1..=DELAY_WORDS]), to_host, w[REPLACED_WORD]))
    }

    /// The reply, `since_ms` after the reset: zeros while core 0 has not
    /// taken the reset `asked` yet. Tries a torn read a few times.
    pub fn reply(&self, asked: u32, since_ms: u32) -> RelayDelayReply {
        let read = (0..4).find_map(|_| self.get());
        match read {
            Some((reset, to_endpoint, to_host, replaced)) if reset == asked => {
                RelayDelayReply { to_endpoint, to_host, since_ms, replaced: Some(replaced) }
            }
            Some(_) | None => RelayDelayReply { since_ms, replaced: Some(0), ..RelayDelayReply::default() },
        }
    }

    /// The seqlock, for the tests of a torn read.
    #[allow(dead_code, reason = "the host tests of a torn read")]
    pub const fn lock(&self) -> &SeqLock<BOX_WORDS> {
        &self.0
    }
}

/// Core 0's clock of the relay's copies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DelayClock {
    pub to_endpoint: Delays,
    pub to_host: Delays,
    /// The copies that a newer copy replaced on the IN endpoint.
    pub replaced: u32,
    /// The arrival (µs) of the copy that waits on the IN endpoint; `None`:
    /// no copy waits (nothing, a reply or a neutral report).
    in_flight: Option<u32>,
    /// The reset number that the counts start from.
    reset: u32,
}

impl Default for DelayClock {
    fn default() -> Self {
        Self::new()
    }
}

impl DelayClock {
    pub const fn new() -> Self {
        Self { to_endpoint: Delays::new(), to_host: Delays::new(), replaced: 0, in_flight: None, reset: 0 }
    }

    /// The reset number that the counts start from.
    #[allow(dead_code, reason = "the host tests read it; the box takes the clock")]
    pub const fn reset(&self) -> u32 {
        self.reset
    }

    /// A new reset number `asked` starts the counts again.
    fn take_reset(&mut self, asked: u32) {
        if asked != self.reset {
            *self = Self { reset: asked, ..Self::new() };
        }
    }

    /// A report went to the IN endpoint at `now_us`: a copy of the report
    /// that came at `arrived_us`, or no copy (`None`). True: the counts
    /// changed.
    pub fn armed(&mut self, arrived_us: Option<u32>, now_us: u32, asked: u32) -> bool {
        self.take_reset(asked);
        self.in_flight = arrived_us;
        let Some(at) = arrived_us else { return false };
        self.to_endpoint.record(now_us.wrapping_sub(at));
        true
    }

    /// A newer copy, of the report that came at `arrived_us`, took the
    /// place of the report that waited on the IN endpoint at `now_us`
    /// (latest wins). The one that waited never reaches the host: no
    /// `to_host` for it. A neutral report that waited is no replaced copy.
    /// True: the counts changed.
    pub fn replaced(&mut self, arrived_us: u32, now_us: u32, asked: u32) -> bool {
        self.take_reset(asked);
        if self.in_flight.is_some() {
            self.replaced = self.replaced.saturating_add(1);
        }
        self.in_flight = Some(arrived_us);
        self.to_endpoint.record(now_us.wrapping_sub(arrived_us));
        true
    }

    /// The host took the IN packet; the input loop saw it at `now_us`.
    /// True: the counts changed.
    pub fn taken(&mut self, now_us: u32, asked: u32) -> bool {
        self.take_reset(asked);
        let Some(at) = self.in_flight.take() else { return false };
        self.to_host.record(now_us.wrapping_sub(at));
        true
    }
}

/// The counts (core 0 writes, core 1 reads).
pub static DELAYS: DelayBox = DelayBox::new();
/// The reset number that core 1 asked for last.
static RESET: AtomicU32 = AtomicU32::new(0);
/// When core 1 asked for it, in ms since the boot.
static RESET_AT_MS: AtomicU32 = AtomicU32::new(0);

/// The reset number that core 1 asked for last.
pub fn asked() -> u32 {
    RESET.load(Ordering::Relaxed)
}

/// Core 1 (one writer): start the counts again, at `now_ms`.
pub fn ask_reset(now_ms: u32) {
    RESET_AT_MS.store(now_ms, Ordering::Relaxed);
    RESET.store(asked().wrapping_add(1), Ordering::Relaxed);
}

/// Core 1: the reply at `now_ms`; with `reset`, the counts start again
/// after it.
pub fn reply(reset: bool, now_ms: u32) -> RelayDelayReply {
    let since = now_ms.wrapping_sub(RESET_AT_MS.load(Ordering::Relaxed));
    let r = DELAYS.reply(asked(), since);
    if reset {
        ask_reset(now_ms);
    }
    r
}
