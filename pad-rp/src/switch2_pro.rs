//! The Switch 2 Pro identity on core 0 (M4 part B, unverified: design
//! §5.2): one [`padii_identity::switch2_pro::Switch2Pro`] that three
//! places feed and the input loop reads.
//!
//! - **The commands** ([`commands`], a task): a command from the bulk OUT
//!   endpoint goes into the identity, and its reply goes out on bulk IN.
//!   The player lights go into the snapshot.
//! - **EP0** (`usb.rs`): the console's vendor requests `C0 02`, `C0 03`
//!   and `40 04` ([`control_in`], [`control_out`]).
//! - **The rumble** (`main.rs`'s feedback task): [`output`] decodes the
//!   OUT endpoint's report `0x02` into the snapshot, as the Switch Pro's.
//! - **IN** (the input loop): [`wants_report`] and [`next_report`], as in
//!   `switch_pro.rs`.
//!
//! Each call takes the lock for one step of the state machine: a copy of
//! at most 80 bytes, no wait. Nothing here blocks the 1 ms input path:
//! the command task waits for the host in its own `await`s.

use crate::snapshot;
use crate::usb::{EpIn, EpOut};
use core::cell::RefCell;
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use embassy_usb::driver::{Endpoint as _, EndpointIn as _, EndpointOut as _};
use padii_core::Frame;
use padii_identity::switch2_pro::{self, COMMAND_MAX, DESCRIPTORS, REPLY_MAX, REPORT_LEN, Switch2Pro};

static STATE: Mutex<CriticalSectionRawMutex, RefCell<Switch2Pro>> =
    Mutex::new(RefCell::new(Switch2Pro::new([0x02, 0, 0, 0, 0, 0])));

/// The poll interval of the report IN endpoint, in ms: the descriptor's
/// `bInterval` (S2's 4 ms).
const POLL_MS: u64 = DESCRIPTORS.interfaces[0].endpoints[0].interval as u64;

/// A report goes at each poll while the pad streams, armed this long
/// after the host took the last one (`switch_pro::REFRESH_US` explains
/// it).
pub const REFRESH_US: u64 = POLL_MS.saturating_sub(2) * 1000;

/// Sets the pad's Bluetooth address from random bytes, before the USB
/// device starts. A new address at each boot: the console then pairs the
/// pad again (`15 04`), and the pad needs to keep no pairing key in the
/// flash. Provisional (design §5.2: whether the console does `15 04` for
/// an unknown address is to test).
pub fn init(random: [u8; 6]) {
    STATE.lock(|s| *s.borrow_mut() = Switch2Pro::new(switch2_pro::local_address(random)));
}

/// A rumble report from the OUT endpoint (the ID first).
pub fn output(report: &[u8]) {
    let fb = STATE.lock(|s| s.borrow_mut().output(report));
    if let Some(r) = fb.rumble {
        snapshot::publish(|s| s.rumble = r);
        // The merge: to the added controller (`merge.rs`).
        crate::merge::host_rumble(r);
    }
}

/// The reply to an EP0 vendor IN request to the device, in `buf`.
pub fn control_in(request: u8, buf: &mut [u8]) -> Option<usize> {
    STATE.lock(|s| s.borrow().control_in(request, buf))
}

/// An EP0 vendor OUT request to the device: `true` if the identity takes
/// it.
pub fn control_out(request: u8) -> bool {
    STATE.lock(|s| s.borrow().control_out(request))
}

/// The input loop should arm a report now: the pad streams, and the
/// state `changed` or the last report went [`REFRESH_US`] or more ago
/// (`stale`).
pub fn wants_report(changed: bool, stale: bool) -> bool {
    STATE.lock(|s| s.borrow().streaming() && (changed || stale))
}

/// The next report for `f` in `out`. `false`: nothing to send.
pub fn next_report(f: &Frame, out: &mut [u8; REPORT_LEN]) -> bool {
    STATE.lock(|s| s.borrow_mut().next_report(f, out))
}

/// The command interface: each command from bulk OUT 2 gets its reply on
/// bulk IN 2, in 64-byte packets (S2: a flash read's 80 bytes go as 64
/// and 16). The console waits for each reply before its next command.
#[embassy_executor::task]
pub async fn commands(mut ep_in: EpIn, mut ep_out: EpOut) {
    let mut req = [0u8; COMMAND_MAX];
    let mut reply = [0u8; REPLY_MAX];
    loop {
        ep_out.wait_enabled().await;
        // One packet for each read: the buffer is one packet long.
        let Ok(n) = ep_out.read_transfer(&mut req).await else { continue };
        if switch2_pro::is_init_start(&req[..n]) {
            crate::wake::count_init();
        }
        let (len, fb) = STATE.lock(|s| s.borrow_mut().command(&req[..n], &mut reply));
        if let Some(l) = fb.led {
            snapshot::publish(|s| s.player_lights = l);
        }
        // One packet for each write, as the console reads them (no
        // zero-length packet after a full one).
        for packet in reply[..len].chunks(COMMAND_MAX) {
            if ep_in.write_transfer(packet, false).await.is_err() {
                break;
            }
        }
    }
}
