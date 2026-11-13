//! Latency statistics for the self-timing test builds (design §9.6), and
//! their bytes on the wire: the "measure stats" vendor request of
//! `docs/spike-m0.md`. Times are in µs.
//!
//! The firmware fills a [`Stats`] and answers the request with
//! [`Stats::page`]. A change to the layout bumps [`VERSION`].

/// The layout version, the first byte of page 0. 2: the skipped edges.
/// 3: the pass mean with a scale (byte 3), so a long mean does not
/// saturate at 65.535 µs (2026-11-12).
pub const VERSION: u8 = 3;

/// An edge whose report waited longer than this to be armed, or to be
/// taken once armed, is skipped: the host was not polling (no program had
/// the pad open), and the wait would swamp the mean and the max.
pub const STALE_US: u64 = 20_000;

/// Each page is one 64-byte control transfer.
pub const PAGE_LEN: usize = 64;

/// The pages: 0 the summary, then two per histogram.
pub const PAGES: u16 = 5;

/// The histogram bucket width.
pub const BUCKET_US: u32 = 64;

/// Bucket `i` counts `[64 i, 64 (i + 1))` µs; the last one also counts
/// everything above, up to 4.096 ms.
pub const BUCKETS: usize = 64;

/// Count, mean, min and max of a series.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Summary {
    pub count: u32,
    sum: u64,
    pub min: u32,
    pub max: u32,
}

impl Default for Summary {
    fn default() -> Self {
        Self::new()
    }
}

impl Summary {
    pub const fn new() -> Self {
        Self { count: 0, sum: 0, min: u32::MAX, max: 0 }
    }

    pub fn record(&mut self, us: u32) {
        self.count = self.count.saturating_add(1);
        self.sum += us as u64;
        self.min = self.min.min(us);
        self.max = self.max.max(us);
    }

    /// The mean, in `1 / scale` µs. 0 with no samples.
    pub fn mean(&self, scale: u64) -> u64 {
        (self.sum * scale).checked_div(self.count as u64).unwrap_or(0)
    }

    /// The min, or 0 with no samples.
    fn min_or_zero(&self) -> u32 {
        if self.count == 0 { 0 } else { self.min }
    }
}

/// A [`Summary`] with a histogram.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Histogram {
    pub summary: Summary,
    pub buckets: [u32; BUCKETS],
}

impl Default for Histogram {
    fn default() -> Self {
        Self::new()
    }
}

impl Histogram {
    pub const fn new() -> Self {
        Self { summary: Summary::new(), buckets: [0; BUCKETS] }
    }

    pub fn record(&mut self, us: u32) {
        self.summary.record(us);
        let i = ((us / BUCKET_US) as usize).min(BUCKETS - 1);
        self.buckets[i] = self.buckets[i].saturating_add(1);
    }

    /// The upper edge of the bucket that holds the `per_mille` quantile,
    /// capped at the max: an upper bound of that quantile. 0 with no
    /// samples.
    pub fn quantile(&self, per_mille: u32) -> u32 {
        let n = self.summary.count as u64;
        if n == 0 {
            return 0;
        }
        // The rank of the quantile, 1-based, rounded up.
        let rank = (n * per_mille as u64).div_ceil(1000).max(1);
        let mut seen = 0u64;
        for (upper, &c) in (1u32..).zip(self.buckets.iter()) {
            seen += c as u64;
            if seen >= rank {
                return (upper * BUCKET_US).min(self.summary.max);
            }
        }
        self.summary.max
    }
}

/// The times of one kind of edge: from the edge to the report that holds
/// it being armed (written to the endpoint buffer), and being taken (the
/// host read it).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct EdgeTimes {
    pub to_taken: Histogram,
    pub to_armed: Summary,
    /// The edges not timed: armed → taken or edge → armed over
    /// [`STALE_US`].
    pub skipped: u32,
}

impl EdgeTimes {
    pub const fn new() -> Self {
        Self { to_taken: Histogram::new(), to_armed: Summary::new(), skipped: 0 }
    }

    /// Records one edge from its three timestamps, or counts it as
    /// skipped. Both waits are checked: with no polls, the report before
    /// stays in the buffer, so an edge is armed late and then taken at
    /// once.
    pub fn record(&mut self, edge: u64, armed: u64, taken: u64) {
        let to_armed = armed.saturating_sub(edge);
        if taken.saturating_sub(armed) > STALE_US || to_armed > STALE_US {
            self.skipped = self.skipped.saturating_add(1);
            return;
        }
        self.to_armed.record(us32(to_armed));
        self.to_taken.record(us32(taken.saturating_sub(edge)));
    }
}

fn us32(us: u64) -> u32 {
    u32::try_from(us).unwrap_or(u32::MAX)
}

/// Everything the measure request reports.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Stats {
    /// Bit 0: an `inject` build.
    pub flags: u8,
    /// `bNumInterfaces` of the identity, to tell the descriptor builds
    /// apart.
    pub interfaces: u8,
    pub debounce_us: u16,
    /// The reports the host took.
    pub reports: u32,
    /// One input pass: read, debounce, map, encode.
    pub pass: Summary,
    /// The edges of the debounced pins.
    pub keys: EdgeTimes,
    /// The injected presses.
    pub injected: EdgeTimes,
}

pub const FLAG_INJECT: u8 = 1 << 0;

impl Stats {
    pub const fn new(flags: u8, interfaces: u8, debounce_us: u16) -> Self {
        Self {
            flags,
            interfaces,
            debounce_us,
            reports: 0,
            pass: Summary::new(),
            keys: EdgeTimes::new(),
            injected: EdgeTimes::new(),
        }
    }

    /// Zeroes the stats; the build fields stay.
    pub fn reset(&mut self) {
        *self = Self::new(self.flags, self.interfaces, self.debounce_us);
    }

    /// One page of the request, or `None` past the last page. `uptime_ms`
    /// goes in the summary as it is.
    pub fn page(&self, index: u16, uptime_ms: u32) -> Option<[u8; PAGE_LEN]> {
        let mut out = [0u8; PAGE_LEN];
        match index {
            0 => {
                let sat16 = |v: u64| u16::try_from(v).unwrap_or(u16::MAX);
                let (pass_mean, pass_shift) = scaled16(self.pass.mean(1000));
                let mut w = Le { out: &mut out, at: 0 };
                w.u8(VERSION);
                w.u8(self.flags);
                w.u8(self.interfaces);
                w.u8(pass_shift);
                w.u16(self.debounce_us);
                #[allow(clippy::cast_possible_truncation, reason = "BUCKET_US is 64")]
                let bucket_us = BUCKET_US as u16;
                w.u16(bucket_us);
                w.u32(uptime_ms);
                w.u32(self.reports);
                w.u32(self.pass.count);
                w.u16(pass_mean);
                w.u16(sat16(self.pass.max as u64));
                for e in [&self.keys, &self.injected] {
                    let t = &e.to_taken;
                    w.u32(t.summary.count);
                    w.u16(sat16(e.skipped as u64));
                    w.u16(sat16(t.summary.mean(1)));
                    w.u16(sat16(t.summary.min_or_zero() as u64));
                    w.u16(sat16(t.summary.max as u64));
                    w.u16(sat16(t.quantile(500) as u64));
                    w.u16(sat16(t.quantile(990) as u64));
                    w.u16(sat16(e.to_armed.mean(1)));
                    w.u16(sat16(e.to_armed.max as u64));
                }
                debug_assert_eq!(w.at, PAGE_LEN);
            }
            1..PAGES => {
                let h = if index < 3 { &self.keys.to_taken } else { &self.injected.to_taken };
                let half = BUCKETS / 2;
                let first = if index % 2 == 1 { 0 } else { half };
                let mut w = Le { out: &mut out, at: 0 };
                for &c in &h.buckets[first..first + half] {
                    w.u16(u16::try_from(c).unwrap_or(u16::MAX));
                }
            }
            _ => return None,
        }
        Some(out)
    }
}

/// `v` as a u16 and a shift: the smallest `shift` for which `v >> shift`
/// fits in 16 bits. The reader gets `value << shift`, at most `2^shift - 1`
/// below `v` (a relative error under 1/32768).
fn scaled16(v: u64) -> (u16, u8) {
    let shift = (u64::BITS - v.leading_zeros()).saturating_sub(16);
    // The shift leaves at most 16 significant bits; a u64 has at most 64
    // bits, so the shift is at most 48.
    #[allow(clippy::cast_possible_truncation, reason = "at most 16 bits after the shift; the shift is at most 48")]
    ((v >> shift) as u16, shift as u8)
}

/// A little-endian writer over a page.
struct Le<'a> {
    out: &'a mut [u8; PAGE_LEN],
    at: usize,
}

impl Le<'_> {
    fn put(&mut self, b: &[u8]) {
        self.out[self.at..self.at + b.len()].copy_from_slice(b);
        self.at += b.len();
    }
    fn u8(&mut self, v: u8) {
        self.put(&[v]);
    }
    fn u16(&mut self, v: u16) {
        self.put(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.put(&v.to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u16_at(p: &[u8], i: usize) -> u16 {
        u16::from_le_bytes([p[i], p[i + 1]])
    }

    fn u32_at(p: &[u8], i: usize) -> u32 {
        u32::from_le_bytes(p[i..i + 4].try_into().unwrap())
    }

    #[test]
    fn an_empty_summary_page() {
        let p = Stats::new(FLAG_INJECT, 4, 5000).page(0, 1234).unwrap();
        assert_eq!(p[..4], [3, FLAG_INJECT, 4, 0]);
        assert_eq!(u16_at(&p, 4), 5000);
        assert_eq!(u16_at(&p, 6), 64);
        assert_eq!(u32_at(&p, 8), 1234);
        assert!(p[12..].iter().all(|&b| b == 0), "{p:?}");
    }

    #[test]
    fn the_summary_page_layout() {
        let mut s = Stats::new(0, 1, 5000);
        s.reports = 7;
        for us in [3, 4, 4, 5] {
            s.pass.record(us);
        }
        s.keys.record(100, 1100, 2100);
        s.keys.record(0, 900, 1900);
        for t in 0..100 {
            s.injected.record(0, 500 + t, 1000 + t * 10);
        }
        let p = s.page(0, 0).unwrap();
        assert_eq!(u32_at(&p, 12), 7);
        // The pass: count, mean in ns, max.
        assert_eq!((u32_at(&p, 16), u16_at(&p, 20), u16_at(&p, 22)), (4, 4000, 5));
        // The keys at 24: count, skipped, taken mean, min, max, p50, p99,
        // armed mean, max.
        let k: [u16; 8] = core::array::from_fn(|i| u16_at(&p, 28 + 2 * i));
        assert_eq!(u32_at(&p, 24), 2);
        assert_eq!(k, [0, 1950, 1900, 2000, 1920, 2000, 950, 1000]);
        // The injected presses at 44.
        let j: [u16; 8] = core::array::from_fn(|i| u16_at(&p, 48 + 2 * i));
        assert_eq!(u32_at(&p, 44), 100);
        let j = &j[1..];
        assert_eq!(j[..3], [1495, 1000, 1990]);
        assert_eq!(j[3], 1536); // 1490 is the 50th sample, in [1472, 1536)
        assert_eq!(j[4], 1984); // 1980 is the 99th sample, in [1920, 1984)
        assert_eq!(j[5..], [549, 599]);
    }

    /// docs/spike-m0.md, "Measure stats request", version 3: byte 3 is the
    /// shift of the pass mean; the mean in ns is the u16 at 20 shifted
    /// left by it. The bytes are from the spec's own examples.
    #[test]
    fn a_long_pass_mean_takes_a_shift() {
        let mut s = Stats::new(0, 4, 5000);
        // The spec's example: a mean of 150 µs, 150 000 ns: shift 2,
        // 37 500 (37 500 << 2 = 150 000).
        s.pass.record(150);
        let p = s.page(0, 0).unwrap();
        assert_eq!(p[3], 2);
        assert_eq!(p[20..22], [0x7C, 0x92]); // 37 500, little-endian
        assert_eq!(p[22..24], [150, 0]); // pass_max_us
        // The v2 cap, 65 535 ns, fits with no shift; a mean of 65 500 ns
        // too. 66 000 ns takes shift 1: 33 000.
        let mut s = Stats::new(0, 4, 5000);
        for us in [65, 66, 66, 65] {
            s.pass.record(us);
        }
        let p = s.page(0, 0).unwrap();
        assert_eq!((p[3], &p[20..22]), (0, &[0xDC, 0xFF][..])); // 65 500
        let mut s = Stats::new(0, 4, 5000);
        for us in [65, 67] {
            s.pass.record(us);
        }
        let p = s.page(0, 0).unwrap();
        assert_eq!((p[3], &p[20..22]), (1, &[0xE8, 0x80][..])); // 33 000 << 1 = 66 000
    }

    #[test]
    fn edges_the_host_did_not_poll_for_are_skipped() {
        let mut e = EdgeTimes::new();
        e.record(0, 500, 1500);
        // Armed at once, taken 30 s later: no program had the pad open.
        e.record(0, 50, 30_000_050);
        // Armed late behind a report stuck in the buffer, then taken at once.
        e.record(0, 30_000_000, 30_000_900);
        // The limit itself still counts.
        e.record(0, 0, STALE_US);
        assert_eq!(e.skipped, 2);
        assert_eq!(e.to_taken.summary.count, 2);
        assert_eq!(e.to_taken.summary.max, 20_000);
        assert_eq!(e.to_armed.max, 500);

        let mut s = Stats::new(0, 4, 5000);
        s.keys = e;
        s.injected.record(0, 0, 100_000);
        let p = s.page(0, 0).unwrap();
        assert_eq!((u32_at(&p, 24), u16_at(&p, 28)), (2, 2));
        assert_eq!((u32_at(&p, 44), u16_at(&p, 48)), (0, 1));
        // With count 0, the times are 0.
        assert!(p[50..].iter().all(|&b| b == 0));
    }

    #[test]
    fn reset_zeroes_the_stats_and_keeps_the_build() {
        let mut s = Stats::new(FLAG_INJECT, 2, 5000);
        s.reports = 9;
        s.pass.record(4);
        s.keys.record(0, 100, 900);
        s.injected.record(0, 0, 50_000);
        s.reset();
        assert_eq!(s, Stats::new(FLAG_INJECT, 2, 5000));
        let p = s.page(0, 77).unwrap();
        assert_eq!(p[..4], [VERSION, FLAG_INJECT, 2, 0]);
        assert!(p[12..].iter().all(|&b| b == 0), "{p:?}");
        assert!((1..PAGES).all(|i| s.page(i, 0).unwrap() == [0; PAGE_LEN]));
    }

    #[test]
    fn histogram_pages_hold_32_buckets_each() {
        let mut s = Stats::default();
        s.keys.to_taken.record(0);
        s.keys.to_taken.record(63);
        s.keys.to_taken.record(64 * 32);
        s.injected.to_taken.record(64 * 31 + 1);
        s.injected.to_taken.record(1_000_000);
        let pages: [[u8; 64]; 4] = core::array::from_fn(|i| s.page(i as u16 + 1, 0).unwrap());
        assert_eq!(u16_at(&pages[0], 0), 2);
        assert_eq!(u16_at(&pages[1], 0), 1);
        assert_eq!(u16_at(&pages[2], 62), 1);
        assert_eq!(u16_at(&pages[3], 62), 1); // the overflow bucket
        let total: u32 = pages.iter().flat_map(|p| p.chunks(2)).map(|c| u16_at(c, 0) as u32).sum();
        assert_eq!(total, 5);
        assert_eq!(s.page(PAGES, 0), None);
    }

    #[test]
    fn quantiles_are_bucket_upper_edges() {
        let mut h = Histogram::new();
        assert_eq!(h.quantile(500), 0);
        for us in [10, 70, 130, 4000] {
            h.record(us);
        }
        assert_eq!(h.quantile(250), 64);
        assert_eq!(h.quantile(500), 128);
        assert_eq!(h.quantile(750), 192);
        assert_eq!(h.quantile(1000), 4000);
    }
}
