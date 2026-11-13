//! The relay's added delay (2026-11-12): how long a report of the added
//! controller waits in the pad. A build with the host port times each
//! copy that the relay sends, from the time the report came in on the
//! host port:
//!
//! - **to the endpoint**: until the device side gives the copy to its IN
//!   endpoint (the report is armed);
//! - **to the host**: until the host took that IN packet (the pad sees it
//!   at its next input pass, at most one pass late).
//!
//! [`RelayDelay`] reads both; with `reset`, it starts both again first. A
//! build with the host port lists the capability `RelayDelay`.
//!
//! The counts are in a histogram with fixed edges ([`DELAY_EDGES_US`]):
//! a percentile is the upper edge of its bucket ([`Delays::percentile_us`]).

use minicbor::{Decode, Encode};

/// The histogram's buckets.
pub const DELAY_BUCKETS: usize = 8;

/// The upper edges of the first buckets, in µs. Bucket `i` counts the
/// delays below `DELAY_EDGES_US[i]` and at or over the edge before it;
/// the last bucket counts the delays at or over 16 ms. The edges never
/// change: a new edge set is a new field.
pub const DELAY_EDGES_US: [u32; DELAY_BUCKETS - 1] = [250, 500, 1000, 2000, 4000, 8000, 16000];

/// Reads the relay's delays. `reset`: start them again first (the reply
/// then has the counts of before the reset).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct RelayDelay {
    #[n(0)]
    #[cbor(default)]
    pub reset: bool,
}

/// The relay's delays since the boot or the last reset.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct RelayDelayReply {
    /// From the report's arrival on the host port to the copy on the IN
    /// endpoint.
    #[n(0)]
    #[cbor(default)]
    pub to_endpoint: Delays,
    /// From the report's arrival on the host port to the host's read of
    /// the copy.
    #[n(1)]
    #[cbor(default)]
    pub to_host: Delays,
    /// The time since the reset (or the boot), in ms.
    #[n(2)]
    #[cbor(default)]
    pub since_ms: u32,
    /// The copies that a newer copy replaced on the IN endpoint before the
    /// host read them (2026-11-12, latest wins). Each one is in
    /// `to_endpoint`, not in `to_host`. Not set: a pad that does not
    /// replace copies.
    #[n(3)]
    pub replaced: Option<u32>,
}

/// The delays of one interval.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct Delays {
    /// The copies timed.
    #[n(0)]
    #[cbor(default)]
    pub count: u32,
    /// The sum of the delays, in µs.
    #[n(1)]
    #[cbor(default)]
    pub sum_us: u64,
    /// The longest delay, in µs.
    #[n(2)]
    #[cbor(default)]
    pub max_us: u32,
    /// The copies in each bucket ([`DELAY_EDGES_US`]).
    #[n(3)]
    #[cbor(default)]
    pub buckets: [u32; DELAY_BUCKETS],
}

impl Delays {
    pub const fn new() -> Self {
        Self { count: 0, sum_us: 0, max_us: 0, buckets: [0; DELAY_BUCKETS] }
    }

    /// The bucket of a delay of `us`.
    pub fn bucket(us: u32) -> usize {
        DELAY_EDGES_US.iter().position(|&e| us < e).unwrap_or(DELAY_BUCKETS - 1)
    }

    /// Counts one delay of `us`. The counts stop at their maximum.
    pub fn record(&mut self, us: u32) {
        self.count = self.count.saturating_add(1);
        self.sum_us = self.sum_us.saturating_add(u64::from(us));
        self.max_us = self.max_us.max(us);
        let b = &mut self.buckets[Self::bucket(us)];
        *b = b.saturating_add(1);
    }

    /// The mean delay in µs; 0 with no count.
    pub fn mean_us(&self) -> u32 {
        match self.count {
            0 => 0,
            n => u32::try_from(self.sum_us / u64::from(n)).unwrap_or(u32::MAX),
        }
    }

    /// The `pct` percentile (1 to 100) as the upper edge of its bucket, in
    /// µs; the last bucket gives the longest delay. `None`: no count.
    pub fn percentile_us(&self, pct: u8) -> Option<u32> {
        if self.count == 0 {
            return None;
        }
        // The rank of the percentile: at least 1.
        let rank = (u64::from(self.count) * u64::from(pct.clamp(1, 100))).div_ceil(100).max(1);
        let mut seen = 0u64;
        for (i, n) in self.buckets.iter().enumerate() {
            seen += u64::from(*n);
            if seen >= rank {
                return Some(DELAY_EDGES_US.get(i).copied().unwrap_or(self.max_us).min(self.max_us));
            }
        }
        Some(self.max_us)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_buckets() {
        assert_eq!(Delays::bucket(0), 0);
        assert_eq!(Delays::bucket(249), 0);
        assert_eq!(Delays::bucket(250), 1);
        assert_eq!(Delays::bucket(7_999), 5);
        assert_eq!(Delays::bucket(15_999), 6);
        assert_eq!(Delays::bucket(16_000), 7);
        assert_eq!(Delays::bucket(u32::MAX), 7);
    }

    #[test]
    fn mean_max_and_percentiles() {
        let mut d = Delays::new();
        assert_eq!(d.percentile_us(50), None);
        assert_eq!(d.mean_us(), 0);
        // 98 copies at 300 µs, one at 3 ms, one at 20 ms.
        for _ in 0..98 {
            d.record(300);
        }
        d.record(3_000);
        d.record(20_000);
        assert_eq!(d.count, 100);
        assert_eq!(d.max_us, 20_000);
        assert_eq!(d.mean_us(), (98 * 300 + 3_000 + 20_000) / 100);
        assert_eq!(d.buckets, [0, 98, 0, 0, 1, 0, 0, 1]);
        assert_eq!(d.percentile_us(50), Some(500));
        assert_eq!(d.percentile_us(98), Some(500));
        assert_eq!(d.percentile_us(99), Some(4_000));
        assert_eq!(d.percentile_us(100), Some(20_000));
    }

    #[test]
    fn a_percentile_is_never_over_the_max() {
        let mut d = Delays::new();
        d.record(120);
        assert_eq!(d.percentile_us(50), Some(120));
    }
}
