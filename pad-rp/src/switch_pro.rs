//! The Switch Pro identity on core 0 (M4 part A): one
//! [`pad_identity::switch_pro::SwitchPro`] that the OUT endpoint's task
//! feeds and the input loop reads.
//!
//! - **OUT** (`main.rs`'s feedback task, and a HID SET_REPORT on EP0):
//!   [`output`] gives the report to the identity. The rumble goes into
//!   the snapshot for the rumble as light (M3 part E), as XInput's does;
//!   the player lights go into the snapshot for the OLED (later).
//! - **IN** (the input loop): [`wants_report`] says when to arm the next
//!   report, and [`next_report`] writes it. A waiting reply goes first:
//!   the host waits for it before its next request.
//!
//! Each call takes the lock for one step of the state machine: a copy of
//! at most 64 bytes, no wait. Nothing here blocks the 1 ms input path.

use crate::snapshot;
use core::cell::RefCell;
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use pad_core::Frame;
use pad_identity::switch_pro::{self, DESCRIPTORS, REPORT_LEN, SwitchPro};

static STATE: Mutex<CriticalSectionRawMutex, RefCell<SwitchPro>> =
    Mutex::new(RefCell::new(SwitchPro::new([0x02, 0, 0, 0, 0, 0])));

/// The poll interval of the report IN endpoint, in ms: the descriptor's
/// `bInterval` (the capture's 8 ms; 1 ms is the alternative, owner
/// decision 4 of `docs/m4-plan.md`).
const POLL_MS: u64 = DESCRIPTORS.interfaces[0].endpoints[0].interval as u64;

/// While the host streams, the input loop arms a report this long after
/// the host took the last one, if no change armed one before: the
/// console gets a report at each poll, and that report is at most about
/// 2 ms old (the loop sees a taken report up to 1 ms late). With a 1 ms
/// or 2 ms poll it is 0: a report is armed at once.
pub const REFRESH_US: u64 = POLL_MS.saturating_sub(2) * 1000;

/// Sets the pad's Bluetooth address from the board's unique ID
/// (`storage::unique_id`; zeros on the RP2350). Before the USB device
/// starts.
pub fn init(uid: [u8; 8]) {
    STATE.lock(|s| *s.borrow_mut() = SwitchPro::new(switch_pro::address_from_uid(uid)));
}

/// A bus reset or a lost configuration: only the reply that waits goes.
/// The handshake, the report mode and the player lights stay
/// ([`SwitchPro::bus_reset`]).
pub fn bus_reset() {
    STATE.lock(|s| s.borrow_mut().bus_reset());
}

/// An output report from the host (the ID first). Its rumble and player
/// lights go into the snapshot; its reply waits for [`next_report`].
pub fn output(report: &[u8]) {
    let fb = STATE.lock(|s| s.borrow_mut().output(report));
    if fb.rumble.is_none() && fb.led.is_none() {
        return;
    }
    snapshot::publish(|s| {
        if let Some(r) = fb.rumble {
            s.rumble = r;
        }
        if let Some(l) = fb.led {
            s.player_lights = l;
        }
    });
}

/// The input loop should arm a report now: a reply waits, or the host
/// streams and the state `changed` or the last report went
/// [`REFRESH_US`] or more ago (`stale`).
pub fn wants_report(changed: bool, stale: bool) -> bool {
    STATE.lock(|s| {
        let s = s.borrow();
        s.has_reply() || (s.streaming() && (changed || stale))
    })
}

/// The next report for `f` in `out`: the waiting reply, else a full
/// report while the host streams. `false`: nothing to send.
pub fn next_report(f: &Frame, out: &mut [u8; REPORT_LEN]) -> bool {
    STATE.lock(|s| s.borrow_mut().next_report(f, out))
}

/// The report has the buttons in it (not the `81` reply).
pub fn has_state(report: &[u8]) -> bool {
    switch_pro::has_state(report)
}
