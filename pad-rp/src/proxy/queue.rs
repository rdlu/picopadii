//! The capture proxy's pure part (stage 2, 2026-11-11; `docs/m6-plan.md`,
//! "Stage 2"): the queue of reports between the two cores, and the rule
//! that arms the proxy. No hardware types: the host tests include this
//! file.

use crate::mode::Mode;
use padii_config::Added;

/// The longest report: a full-speed interrupt packet.
pub const PACKET_LEN: usize = 64;

/// The reports that wait in each direction. The Switch sends at most one
/// report each 8 ms, and the host port polls a Pro Controller each 8 ms:
/// 8 reports are 64 ms of a stall on the other core.
pub const QUEUE_LEN: usize = 8;

/// The device side waits this long after the boot for a device on the
/// host port; then it starts with none (the log shows that).
pub const READY_WAIT_MS: u64 = 10_000;

/// After a detach on the host port, the device side stays off the bus at
/// least this long (2026-11-12): a host sees a detach only after its own
/// debounce (USB 2.0 §7.1.7.3: 100 ms for an attach), so a short time
/// off could pass with no new enumeration.
pub const OFF_MIN_MS: u64 = 500;

/// The device side comes back on the bus after a detach on the host port
/// (2026-11-12): the host port has a configured device again (`ready`),
/// and the side was off for [`OFF_MIN_MS`] or more. No time limit: with
/// no device, the Switch sees none, as with a real device that went.
pub const fn may_return(ready: bool, off_ms: u64) -> bool {
    ready && off_ms >= OFF_MIN_MS
}

/// One report with its length.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Packet {
    len: u8,
    bytes: [u8; PACKET_LEN],
}

impl Packet {
    pub const EMPTY: Self = Self { len: 0, bytes: [0; PACKET_LEN] };

    /// The first [`PACKET_LEN`] bytes of `data`.
    pub fn new(data: &[u8]) -> Self {
        let n = data.len().min(PACKET_LEN);
        let mut bytes = [0; PACKET_LEN];
        bytes[..n].copy_from_slice(&data[..n]);
        // At most PACKET_LEN (64): it fits.
        Self { len: n as u8, bytes }
    }

    #[cfg_attr(not(feature = "host-port"), allow(dead_code, reason = "the host task sends it"))]
    pub fn as_slice(&self) -> &[u8] {
        &self.bytes[..usize::from(self.len)]
    }

    /// The bytes padded with zeros to [`PACKET_LEN`]: an input report of
    /// the pad's Switch Pro identity (64 bytes).
    pub const fn padded(&self) -> &[u8; PACKET_LEN] {
        &self.bytes
    }
}

/// A ring of [`QUEUE_LEN`] reports. One core puts, the other takes; the
/// caller holds a lock for each call (a copy of at most 64 bytes). A put
/// to a full queue drops the oldest report and counts it: the newest
/// state wins, as on a real link that the host polls late.
#[derive(Clone, Debug)]
pub struct Queue {
    slots: [Packet; QUEUE_LEN],
    /// The index of the oldest report.
    head: usize,
    len: usize,
    /// The reports dropped since the boot.
    dropped: u32,
    /// The reports put since the boot.
    put: u32,
}

impl Default for Queue {
    fn default() -> Self {
        Self::new()
    }
}

impl Queue {
    pub const fn new() -> Self {
        Self { slots: [Packet::EMPTY; QUEUE_LEN], head: 0, len: 0, dropped: 0, put: 0 }
    }

    pub fn put(&mut self, data: &[u8]) {
        if self.len == QUEUE_LEN {
            self.head = (self.head + 1) % QUEUE_LEN;
            self.len -= 1;
            self.dropped = self.dropped.saturating_add(1);
        }
        let at = (self.head + self.len) % QUEUE_LEN;
        self.slots[at] = Packet::new(data);
        self.len += 1;
        self.put = self.put.saturating_add(1);
    }

    /// The oldest report.
    pub fn take(&mut self) -> Option<Packet> {
        if self.len == 0 {
            return None;
        }
        let p = self.slots[self.head];
        self.head = (self.head + 1) % QUEUE_LEN;
        self.len -= 1;
        Some(p)
    }

    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The reports put and dropped since the boot.
    pub const fn counts(&self) -> (u32, u32) {
        (self.put, self.dropped)
    }

    /// Drops every report that waits (a detach on the host port: no
    /// report of the old device goes to the next session). The counts
    /// stay.
    pub fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
    }
}

/// The proxy runs in this boot: a capture is armed, the build has the
/// host port, the pad is a Switch Pro, and the global `added` is relay
/// (the plug-in with relay saved makes the Switch Pro). A boot key that
/// gives the Switch Pro (B1) with relay saved runs it too. No new setting
/// (2026-11-11).
pub fn runs(capturing: bool, host_port: bool, mode: Mode, added: Added) -> bool {
    let relay = match added {
        Added::Relay => true,
        Added::Off | Added::Merge => false,
    };
    capturing && host_port && mode == Mode::SwitchPro && relay
}
