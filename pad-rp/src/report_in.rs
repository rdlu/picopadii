//! The report IN endpoint (0x81) as the input loop sees it (design §10.2,
//! decision 2026-12-11).
//!
//! The input loop arms one report at a time. It finds the host's read in
//! the buffer control: `AVAILABLE` goes off. Other events also turn
//! `AVAILABLE` off, and they drop the armed report with no read:
//!
//! - `SET_FEATURE` and `CLEAR_FEATURE(ENDPOINT_HALT)` on the endpoint.
//!   embassy-rp git main writes the whole buffer control there. A host
//!   sends a `CLEAR_FEATURE` also to an endpoint that is not halted, to
//!   reset its pipe (`WinUsb_ResetPipe`, `libusb_clear_halt`).
//! - `SET_CONFIGURATION` and `SET_INTERFACE`: the driver enables the
//!   endpoint again, and that also writes the buffer control.
//!
//! So `AVAILABLE` off alone does not tell a read from a drop. The capture
//! wrapper (`capture/driver.rs`) sees each halt change and each enable
//! change of the driver, and calls [`changed`]. The input loop reads the
//! mark at its next pass ([`take_changed`]), and [`judge`] tells it what
//! became of the report in flight. A dropped report does not count as
//! taken, and the loop sends its state again.
//!
//! The USB task and the input task run on core 0's executor, so neither
//! runs inside the other's pass: a load and a store do. The rules are
//! pure; the host tests include this file.

use core::sync::atomic::{AtomicBool, Ordering};

use crate::mode::REPORT_EP;

/// The driver changed the halt or the enable of the report endpoint
/// since the input loop's last [`take_changed`].
static CHANGED: AtomicBool = AtomicBool::new(false);

/// The USB task (the capture wrapper): the driver changed the halt or the
/// enable of the endpoint at `address`. On the report endpoint, the
/// change dropped the armed report, if one was armed.
pub fn changed(address: u8) {
    if address == REPORT_EP {
        CHANGED.store(true, Ordering::Relaxed);
    }
}

/// The input loop, once in each pass: a [`changed`] came since the last
/// call.
pub fn take_changed() -> bool {
    let changed = CHANGED.load(Ordering::Relaxed);
    if changed {
        CHANGED.store(false, Ordering::Relaxed);
    }
    changed
}

/// The endpoint at the start of a pass.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Seen {
    /// The endpoint is enabled: the host configured the pad.
    pub enabled: bool,
    /// The host halted the endpoint: `STALL` is set.
    pub halted: bool,
    /// No report is armed: `AVAILABLE` is off.
    pub free: bool,
    /// The driver changed the halt or the enable ([`take_changed`]).
    pub changed: bool,
}

/// What became of the report in flight.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// The endpoint is off or halted: the loop does not arm a report now.
    /// A report in flight is gone. Send the state again later.
    Closed,
    /// The report in flight is gone with no read, or the host cleared the
    /// endpoint. Send the state again; the loop can arm a report now.
    Dropped,
    /// The host took the report in flight.
    Taken,
    /// The armed report waits for the host.
    Waiting,
    /// No report is in flight: the loop can arm one.
    Idle,
}

/// What became of the report in flight (`in_flight`: the loop armed one
/// and saw no end for it yet), from what the pass sees.
///
/// A change with a free buffer is [`Verdict::Dropped`], also when the
/// host took the report before the change. Then the host gets the same
/// state twice, which is harmless. A lost report is not.
#[inline]
pub const fn judge(in_flight: bool, seen: Seen) -> Verdict {
    if !seen.enabled || seen.halted {
        return Verdict::Closed;
    }
    if !seen.free {
        // Armed after the change, if one came: a live report.
        return Verdict::Waiting;
    }
    if seen.changed {
        return Verdict::Dropped;
    }
    if in_flight { Verdict::Taken } else { Verdict::Idle }
}
