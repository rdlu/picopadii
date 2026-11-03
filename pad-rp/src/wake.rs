//! USB remote wakeup (design §5, "Remote wakeup"; decision 2026-11-03):
//! a press of Home (the Switch Pro) or Guide (XInput, XInput++) wakes a
//! host that suspended the bus, as a real Pro Controller wakes the
//! Switch with Home. Only the identities whose device descriptor
//! declares remote wakeup do it, and only when the host enabled it
//! (SET_FEATURE DEVICE_REMOTE_WAKEUP). No other key wakes the host: a
//! bumped pad must not wake a PC.
//!
//! The bus state comes from embassy-usb's handler calls (`usb.rs`,
//! [`set_suspended`], [`set_enabled`], [`bus_reset`]); the USB task is
//! the only writer, and the input task reads it, both on core 0. The
//! input task decides with [`Wake::pass`] and signals the USB task,
//! which sends the resume signal (`main.rs`, `usb_task`). The input
//! loop never waits for it.
//!
//! The press itself goes the usual way: the input loop arms its report
//! as for any change, and the host takes it when it polls after the
//! wake. The pad does not hold or replay it.
//!
//! The rules are pure ([`Wake`]); the host tests include this file.

use core::sync::atomic::{AtomicU8, Ordering};

/// The USB task waits this long after the suspend before it sends the
/// resume signal. USB 2.0 §7.1.7.7: a device starts a resume only after
/// 5 ms of an idle bus (the controller reports a suspend after 3 ms).
pub const IDLE_MS: u64 = 5;

const SUSPENDED: u8 = 1 << 0;
const ENABLED: u8 = 1 << 1;

/// The bus state bits. One writer (the USB task's handler calls), so a
/// load and a store do.
static BUS: AtomicU8 = AtomicU8::new(0);

/// The bus as the host left it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Bus {
    /// The host suspended the bus.
    pub suspended: bool,
    /// The host enabled remote wakeup (SET_FEATURE
    /// DEVICE_REMOTE_WAKEUP).
    pub enabled: bool,
}

fn set_bit(bit: u8, on: bool) {
    let bits = BUS.load(Ordering::Relaxed);
    BUS.store(if on { bits | bit } else { bits & !bit }, Ordering::Relaxed);
}

/// embassy-usb's `Handler::suspended`.
pub fn set_suspended(suspended: bool) {
    set_bit(SUSPENDED, suspended);
}

/// embassy-usb's `Handler::remote_wakeup_enabled`.
pub fn set_enabled(enabled: bool) {
    set_bit(ENABLED, enabled);
}

/// A bus reset: embassy-usb clears both without a handler call.
pub fn bus_reset() {
    BUS.store(0, Ordering::Relaxed);
}

/// The bus state now.
pub fn bus() -> Bus {
    let bits = BUS.load(Ordering::Relaxed);
    Bus { suspended: bits & SUSPENDED != 0, enabled: bits & ENABLED != 0 }
}

/// When the input loop asks for a wake.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Wake {
    /// The identity's device descriptor declares remote wakeup.
    declared: bool,
    /// Home (Guide) was down at the last pass.
    home_before: bool,
    /// A wake was asked for in this suspend.
    asked: bool,
}

impl Wake {
    /// `declared`: the identity's device descriptor declares remote
    /// wakeup (`Device::remote_wakeup`).
    pub const fn new(declared: bool) -> Self {
        Self { declared, home_before: false, asked: false }
    }

    /// One pass of the input loop. `home`: the report has Home (Guide)
    /// down. True when this pass asks for a wake: the identity declares
    /// it, the host suspended the bus and enabled remote wakeup, and Home
    /// went down at this pass. One wake for each suspend: Home held, or
    /// pressed again before the bus resumes, asks for no second one.
    pub fn pass(&mut self, bus: Bus, home: bool) -> bool {
        let edge = home && !self.home_before;
        self.home_before = home;
        if !bus.suspended {
            self.asked = false;
            return false;
        }
        if !(self.declared && bus.enabled && edge) || self.asked {
            return false;
        }
        self.asked = true;
        true
    }
}
