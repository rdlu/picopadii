//! The capture proxy, stage 2 (2026-11-11; `docs/m6-plan.md`, "Stage 2";
//! configuration §7.2.3). The pad sits between a Switch (its device side)
//! and a Switch Pro device on its host port (a genuine Pro Controller, an
//! 8BitDo receiver). It passes each report as it came, in both
//! directions, and the capture log keeps both sides on one clock.
//!
//! - **The Switch to the device** (core 0 → core 1): each OUT report of
//!   the device side ([`from_console`]) goes into [`TO_DEVICE`]. Core 1's
//!   host task sends it on the device's OUT endpoint, with the Switch's
//!   length ([`take_for_device`]).
//! - **The device to the Switch** (core 1 → core 0): each IN report of
//!   the device ([`to_console`]) goes into [`TO_CONSOLE`]. Core 0's input
//!   loop sends it at the next free IN packet ([`has_report`],
//!   [`take_report`]), padded to 64 bytes.
//! - **What the pad does itself:** the enumeration on both sides (the
//!   Switch reads the pad's own Switch Pro descriptors and strings, which
//!   are a genuine Pro Controller's); the string reads 1 to 3 on the host
//!   port, as a Switch does after its enumeration. Its own handshake on
//!   the host port and its own replies on the device side do not run.
//! - **The start** ([`wait_ready`]): the device side comes on the bus when
//!   the host port has a configured device ([`set_ready`]), at most
//!   [`READY_WAIT_MS`] after the boot. So the device on the host port is
//!   there before the Switch's first request.
//!
//! Each call takes a lock for one copy of at most 64 bytes: nothing here
//! blocks the 1 ms input path. The queues drop the oldest report when
//! full, and count it.

pub mod queue;

pub use queue::READY_WAIT_MS;
use queue::{PACKET_LEN, Packet, Queue};

use core::cell::RefCell;
use core::sync::atomic::{AtomicBool, Ordering};
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};

/// The proxy runs in this boot (`main`, before core 1 and the USB start).
static ON: AtomicBool = AtomicBool::new(false);
/// The host port has a configured device: the device side may start.
static READY: AtomicBool = AtomicBool::new(false);

/// The Switch's OUT reports for the device (core 0 puts, core 1 takes).
static TO_DEVICE: Mutex<CriticalSectionRawMutex, RefCell<Queue>> = Mutex::new(RefCell::new(Queue::new()));
/// The device's IN reports for the Switch (core 1 puts, core 0 takes).
static TO_CONSOLE: Mutex<CriticalSectionRawMutex, RefCell<Queue>> = Mutex::new(RefCell::new(Queue::new()));

/// `main`: the proxy runs in this boot ([`queue::runs`]).
pub fn start() {
    ON.store(true, Ordering::Relaxed);
}

/// The proxy runs in this boot. Always false in a build with no host
/// port.
#[inline(always)]
pub fn on() -> bool {
    cfg!(feature = "host-port") && ON.load(Ordering::Relaxed)
}

/// Core 1: the host port has a configured device.
#[cfg_attr(not(feature = "host-port"), allow(dead_code, reason = "the host task calls it"))]
pub fn set_ready() {
    READY.store(true, Ordering::Relaxed);
}

/// Core 0's USB task, before the device side comes on the bus: waits for
/// [`set_ready`], at most until [`READY_WAIT_MS`] after the boot. At once
/// when the proxy does not run.
pub async fn wait_ready() {
    if !on() {
        return;
    }
    while !READY.load(Ordering::Relaxed) && embassy_time::Instant::now().as_millis() < READY_WAIT_MS {
        embassy_time::Timer::after_millis(5).await;
    }
    defmt::info!("proxy: the device side starts, host port ready {}", READY.load(Ordering::Relaxed));
}

// --- core 0 ---------------------------------------------------------------------

/// Core 0: an OUT report of the Switch, for the device.
pub fn from_console(report: &[u8]) {
    TO_DEVICE.lock(|q| q.borrow_mut().put(report));
    #[cfg(feature = "host-port")]
    crate::host_port::wake();
}

/// Core 0: a report of the device waits for the Switch.
pub fn has_report() -> bool {
    TO_CONSOLE.lock(|q| !q.borrow().is_empty())
}

/// Core 0: the oldest report of the device in `out`, padded to 64 bytes.
/// `false`: none.
pub fn take_report(out: &mut [u8; PACKET_LEN]) -> bool {
    let Some(p) = TO_CONSOLE.lock(|q| q.borrow_mut().take()) else { return false };
    *out = *p.padded();
    true
}

// --- core 1 ---------------------------------------------------------------------

/// Core 1: an IN report of the device, for the Switch.
#[cfg_attr(not(feature = "host-port"), allow(dead_code, reason = "the host task calls it"))]
pub fn to_console(report: &[u8]) {
    TO_CONSOLE.lock(|q| q.borrow_mut().put(report));
}

/// Core 1: the oldest OUT report of the Switch.
#[cfg_attr(not(feature = "host-port"), allow(dead_code, reason = "the host task calls it"))]
pub fn take_for_device() -> Option<Packet> {
    TO_DEVICE.lock(|q| q.borrow_mut().take())
}

/// The reports put and dropped in each direction since the boot: to the
/// device, to the Switch (the defmt log).
#[cfg_attr(not(feature = "host-port"), allow(dead_code, reason = "the host task logs them"))]
pub fn counts() -> ((u32, u32), (u32, u32)) {
    (TO_DEVICE.lock(|q| q.borrow().counts()), TO_CONSOLE.lock(|q| q.borrow().counts()))
}
