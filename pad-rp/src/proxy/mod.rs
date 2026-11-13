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
//! - **A detach on the host port** (2026-11-12, finding T8 of the stage 2
//!   round): the device side leaves the bus too ([`host_detached`],
//!   [`wait_gone`], [`leave_bus`]): the USB pull-up goes off, so the
//!   Switch sees a detach, as with a real device. It comes back when the
//!   host port has a configured device again, after at least
//!   [`queue::OFF_MIN_MS`]: the Switch then enumerates the pad again and
//!   sends a new handshake. The 8BitDo USB Adapter 2 detaches and
//!   attaches again at each link of its controller; before this, the
//!   Switch kept the old session and got no new handshake (steady player
//!   lights, no input). The queues are cleared at the detach.
//!
//! Each call takes a lock for one copy of at most 64 bytes: nothing here
//! blocks the 1 ms input path. The queues drop the oldest report when
//! full, and count it.

pub mod queue;

pub use queue::READY_WAIT_MS;
use queue::{PACKET_LEN, Packet, Queue};

use core::cell::RefCell;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use embassy_sync::signal::Signal;

/// The proxy runs in this boot (`main`, before core 1 and the USB start).
static ON: AtomicBool = AtomicBool::new(false);
/// The host port has a configured device: the device side may start.
static READY: AtomicBool = AtomicBool::new(false);
/// The detaches on the host port since the boot (core 1 counts them).
static DETACHES: AtomicU32 = AtomicU32::new(0);
/// Wakes core 0's USB task: a detach on the host port.
static GONE: Signal<CriticalSectionRawMutex, ()> = Signal::new();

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

/// Core 1: the device on the host port went away. The device side leaves
/// the bus ([`wait_gone`]); the reports that wait go nowhere.
#[cfg_attr(not(feature = "host-port"), allow(dead_code, reason = "the host task calls it"))]
pub fn host_detached() {
    if !on() {
        return;
    }
    READY.store(false, Ordering::Relaxed);
    TO_DEVICE.lock(|q| q.borrow_mut().clear());
    TO_CONSOLE.lock(|q| q.borrow_mut().clear());
    // One writer (core 1's host task): a load and a store (the RP2040
    // has no atomic add).
    DETACHES.store(DETACHES.load(Ordering::Relaxed).wrapping_add(1), Ordering::Relaxed);
    GONE.signal(());
}

/// The detaches on the host port so far: core 0's USB task notes the
/// count when the device side comes on the bus.
pub fn detaches() -> u32 {
    DETACHES.load(Ordering::Relaxed)
}

/// Core 0's USB task: returns when the host port had a detach since the
/// count `since` ([`detaches`]). Never when the proxy does not run.
pub async fn wait_gone(since: u32) {
    if !on() {
        core::future::pending::<()>().await;
    }
    while detaches() == since {
        GONE.wait().await;
    }
}

/// Core 0's USB task, after [`wait_gone`]: the device side leaves the bus
/// (the pull-up off), and comes back when the host port has a configured
/// device again ([`queue::may_return`]). The caller called
/// `UsbDevice::disable` first: embassy-usb's state starts again, and the
/// Switch resets the bus after the attach. The capture logs `detach` and
/// `attach` (the driver wrapper logs the `disable`). Returns the count of
/// detaches ([`detaches`]) that the side came back with: a detach after
/// it makes [`wait_gone`] return at once.
pub async fn leave_bus() -> u32 {
    pull_up(false);
    let off = embassy_time::Instant::now();
    defmt::info!("proxy: the device side leaves the bus");
    let seen = loop {
        // The count first: `host_detached` clears READY before it counts.
        let seen = detaches();
        if queue::may_return(READY.load(Ordering::Relaxed), off.elapsed().as_millis()) {
            break seen;
        }
        embassy_time::Timer::after_millis(5).await;
    };
    pull_up(true);
    crate::capture::event(padii_proto::capture::Event::Attach);
    defmt::info!("proxy: the device side is on the bus again after {} ms", off.elapsed().as_millis());
    seen
}

/// The device side's pull-up on D+ (SIE_CTRL.PULLUP_EN, RP2040 and RP2350
/// datasheets, the USB registers): off, the host sees a detach. A
/// read-modify-write with the interrupts off: the USB driver's interrupt
/// (core 0) does not write the register between the read and the write.
fn pull_up(on: bool) {
    cortex_m::interrupt::free(|_| embassy_rp::pac::USB.sie_ctrl().modify(|w| w.set_pullup_en(on)));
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
