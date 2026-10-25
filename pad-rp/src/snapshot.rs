//! The snapshot that core 0 publishes and core 1 reads (design §6.5).
//!
//! M0 uses a critical-section mutex around a `Copy` value; the RP2040
//! implementation takes a hardware spinlock, so it is safe across cores.
//! The writers change the fields in place, so a pass of the input loop
//! costs the lock and a few word writes.

use core::cell::RefCell;
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use pad_core::{Buttons, Dpad, PinSample};

#[derive(Clone, Copy)]
pub struct Snapshot {
    /// The debounced pins of the last pass (the screen's key map).
    pub pins: PinSample,
    /// The buttons of the last pass, after the map: what the identity
    /// encodes (the screen's history). Empty in learn mode (no map).
    pub buttons: Buttons,
    /// The D-pad of the last pass, after SOCD and the D-pad mode, as the
    /// host sees it (empty when the D-pad mode sends a stick).
    pub dpad: Dpad,
    /// Sticky: every pin pressed at some pass since the screen last
    /// [`take`]s the snapshot, so a press shorter than a screen frame
    /// still shows. The inputs are below GPIO 32 (`board` checks).
    pub pins_seen: u32,
    /// Sticky, the same way: every button of [`Snapshot::buttons`].
    pub buttons_seen: Buttons,
    /// Sticky, the same way: every direction of [`Snapshot::dpad`].
    pub dpad_seen: Dpad,
    /// Rumble from the host, left and right (XInput).
    pub rumble: (u8, u8),
    /// The keyboard LEDs from the host (keyboard mode): bit 0 Num Lock,
    /// 1 Caps Lock, 2 Scroll Lock.
    pub host_leds: u8,
}

impl Snapshot {
    /// The input loop's part, each pass.
    #[inline(always)]
    pub fn input(&mut self, pins: PinSample, buttons: Buttons, dpad: Dpad) {
        self.pins = pins;
        self.buttons = buttons;
        self.dpad = dpad;
        self.pins_seen |= pins.0 as u32;
        self.buttons_seen |= buttons;
        self.dpad_seen |= dpad;
    }
}

static SNAPSHOT: Mutex<CriticalSectionRawMutex, RefCell<Snapshot>> = Mutex::new(RefCell::new(Snapshot {
    pins: PinSample(0),
    buttons: Buttons::NONE,
    dpad: Dpad::NONE,
    pins_seen: 0,
    buttons_seen: Buttons::NONE,
    dpad_seen: Dpad::NONE,
    rumble: (0, 0),
    host_leds: 0,
}));

pub fn publish(f: impl FnOnce(&mut Snapshot)) {
    SNAPSHOT.lock(|s| f(&mut s.borrow_mut()));
}

pub fn read() -> Snapshot {
    SNAPSHOT.lock(|s| *s.borrow())
}

/// Reads the snapshot and restarts the sticky fields: the screen's read.
/// One reader only (the screen).
pub fn take() -> Snapshot {
    SNAPSHOT.lock(|s| {
        let mut s = s.borrow_mut();
        let v = *s;
        s.pins_seen = 0;
        s.buttons_seen = Buttons::NONE;
        s.dpad_seen = Dpad::NONE;
        v
    })
}
