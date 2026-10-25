//! The snapshot that core 0 publishes and core 1 reads (design §6.5).
//!
//! M0 uses a critical-section mutex around a `Copy` value; the RP2040
//! implementation takes a hardware spinlock, so it is safe across cores.

use core::cell::Cell;
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use pad_core::PinSample;

#[derive(Clone, Copy, Default)]
pub struct Snapshot {
    pub pins: PinSample,
    /// Rumble from the host, left and right (XInput).
    pub rumble: (u8, u8),
    /// The keyboard LEDs from the host (keyboard mode): bit 0 Num Lock,
    /// 1 Caps Lock, 2 Scroll Lock.
    pub host_leds: u8,
}

static SNAPSHOT: Mutex<CriticalSectionRawMutex, Cell<Snapshot>> =
    Mutex::new(Cell::new(Snapshot { pins: PinSample(0), rumble: (0, 0), host_leds: 0 }));

pub fn publish(f: impl FnOnce(&mut Snapshot)) {
    SNAPSHOT.lock(|s| {
        let mut v = s.get();
        f(&mut v);
        s.set(v);
    });
}

pub fn read() -> Snapshot {
    SNAPSHOT.lock(|s| s.get())
}
