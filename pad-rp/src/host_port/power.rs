//! The way off (gate 4 of the host port's default build, decisions
//! 2026-11-07 and 2026-11-12): with the global `added` at off, the host
//! port costs nothing on core 1.
//!
//! The host task waits here before it takes PIO0 and the pins
//! ([`wait`]). While it waits, no PIO program runs, the driver samples no
//! line and the frame clock does not start: the task is one future that
//! the executor does not poll.
//!
//! - **At the boot** `main` says if the port runs ([`boot`],
//!   `relay::port_runs`): merge and relay start it, off does not.
//! - **Off to merge or relay** starts it with no restart ([`start`], from
//!   core 1's config service).
//! - **Merge or relay to off** restarts the pad (`relay::restart_for`):
//!   the driver's bus lives in a static and its task never ends, so only a
//!   reset stops the PIO programs.
//!
//! A carried session (`carry.rs`) counts only for a port that runs at the
//! boot; a port that starts later drops it.

use core::sync::atomic::{AtomicBool, Ordering};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;
use padii_config::Added;

/// The port runs in this boot: it started, or it starts now.
static ON: AtomicBool = AtomicBool::new(false);
/// The port runs from the boot (`main` writes it once).
static AT_BOOT: AtomicBool = AtomicBool::new(false);
/// Wakes the host task's [`wait`].
static START: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// `main`, before core 1 starts: the port runs from the boot when `added`
/// is not off.
pub fn boot(added: Added) {
    let runs = crate::relay::port_runs(added);
    AT_BOOT.store(runs, Ordering::Relaxed);
    ON.store(runs, Ordering::Relaxed);
}

/// The port runs in this boot.
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Core 1's config service: `added` is now merge or relay. A port that
/// does not run starts now.
pub fn start() {
    // One writer after the boot (core 1's config service): a load and a
    // store (the M0+ has no atomic swap).
    if !on() {
        ON.store(true, Ordering::Relaxed);
        START.signal(());
    }
}

/// When the port starts.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// At the boot: a carried session can go on.
    Boot,
    /// Later, after a change of `added`.
    Later,
}

/// The host task, before it takes the PIO: returns when the port runs.
pub async fn wait() -> Start {
    if AT_BOOT.load(Ordering::Relaxed) {
        return Start::Boot;
    }
    while !on() {
        START.wait().await;
    }
    Start::Later
}
