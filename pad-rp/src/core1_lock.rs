//! The lock of the state that only core 1's thread mode uses (2026-12-11;
//! design §10.1): the host port's record, Switch host, trace, send and
//! control transfer (`host_port`), and the screen's copy of the game slot
//! (`screen::game`). Until 2026-12-11 it was embassy-sync's
//! `ThreadModeRawMutex`, which embassy-sync 0.9 does not have.
//!
//! A lock takes no spinlock and turns no interrupt off. A critical section
//! there held up core 0's pass (decision of 2026-11-12, "The host port's
//! core 1 state takes no critical section"). Each lock checks that the
//! caller is core 1 in thread mode, and it refuses a second lock of the
//! same mutex inside the first: embassy-sync 0.9 gives the closure a
//! `&mut` to the data. A failed check panics (the crash record, then a
//! reset), as the old lock did in an interrupt.

use core::cell::Cell;
use cortex_m::peripheral::{SCB, scb::VectActive};
use embassy_sync::blocking_mutex::raw::{ConstInit, ScopedRawMutex};

/// The raw mutex of `embassy_sync::blocking_mutex::Mutex<Core1RawMutex, T>`.
pub struct Core1RawMutex {
    /// Core 1's thread mode holds the lock. Only it reads or writes this.
    locked: Cell<bool>,
}

// SAFETY: only core 1's thread mode reaches `locked` (`check` panics on
// another core and in an interrupt), so no two contexts use it at once.
unsafe impl Sync for Core1RawMutex {}

impl ConstInit for Core1RawMutex {
    const INIT: Self = Self { locked: Cell::new(false) };
}

/// Panics unless the caller is core 1 in thread mode.
fn check() {
    assert!(embassy_rp::pac::SIO.cpuid().read() == 1, "a core 1 lock on core 0");
    assert!(SCB::vect_active() == VectActive::ThreadMode, "a core 1 lock in an interrupt");
}

/// Clears the lock flag at the end of the closure.
struct Unlock<'a>(&'a Cell<bool>);

impl Drop for Unlock<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

// SAFETY: `check` keeps every lock on one context (core 1's thread mode),
// and the flag refuses a lock inside a lock: one closure at a time holds it.
unsafe impl ScopedRawMutex for Core1RawMutex {
    fn try_with_lock<R>(&self, f: impl FnOnce() -> R) -> Option<R> {
        check();
        if self.locked.replace(true) {
            return None;
        }
        let _unlock = Unlock(&self.locked);
        Some(f())
    }

    fn with_lock<R>(&self, f: impl FnOnce() -> R) -> R {
        let Some(r) = self.try_with_lock(f) else {
            panic!("a core 1 lock inside the same lock");
        };
        r
    }

    fn is_locked(&self) -> bool {
        check();
        self.locked.get()
    }
}
