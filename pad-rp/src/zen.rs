//! The zen mode (round 12, owner 2026-10-26): a Fn tap alone (down and
//! up within about 300 ms, no other key) cycles
//!
//! | State | OLED | LEDs |
//! |---|---|---|
//! | normal | the main screen | the brightness setting |
//! | zen | the profile name and the mode icon only, centred | 10 % of the setting |
//! | off | blank | off |
//!
//! then normal again. The state is not saved: a plug-in starts normal.
//! The Fn key's layers and the menu still open from zen and off (Fn +
//! a special key, Fn held), and while one is open the OLED and the LEDs
//! are as in normal (the menu's LED preview shows); when it closes, the
//! zen state is back.
//!
//! Core 0 owns the state (the input loop sees the tap and the layer
//! open); core 1's screen and lights read it each frame. One byte: the
//! state in bits 0–1, a layer open in bit 2; core 0 is the only writer,
//! so a load and a store do (no read-modify-write across cores).
//!
//! The rules are pure ([`Calm`]); the host tests include this file.

use core::sync::atomic::{AtomicU8, Ordering};

/// The zen state (`Calm::Zen` is the zen mode itself).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Calm {
    Normal,
    Zen,
    Off,
}

impl Calm {
    /// The state after a Fn tap: zen, off, normal, around.
    pub const fn next(self) -> Self {
        match self {
            Self::Normal => Self::Zen,
            Self::Zen => Self::Off,
            Self::Off => Self::Normal,
        }
    }

    /// The LED brightness (percent) that the lights show for the
    /// setting `level`: all of it, a tenth (at least 1 % when the
    /// setting is not off), or none.
    pub const fn led_level(self, level: u8) -> u8 {
        match self {
            Self::Normal => level,
            Self::Zen if level == 0 => 0,
            Self::Zen => {
                let l = (level as u16 + 5) / 10;
                if l == 0 { 1 } else { l as u8 }
            }
            Self::Off => 0,
        }
    }

    /// What shows: normal while a layer is open.
    pub const fn shown(self, layer_open: bool) -> Self {
        if layer_open { Self::Normal } else { self }
    }

    const fn code(self) -> u8 {
        match self {
            Self::Normal => 0,
            Self::Zen => 1,
            Self::Off => 2,
        }
    }

    const fn from_code(c: u8) -> Self {
        match c & 3 {
            1 => Self::Zen,
            2 => Self::Off,
            _ => Self::Normal,
        }
    }
}

const LAYER_OPEN: u8 = 1 << 2;

static STATE: AtomicU8 = AtomicU8::new(0);

/// Core 0: a Fn tap alone (with the profile's tap the zen cycle).
pub fn tap() {
    let s = STATE.load(Ordering::Relaxed);
    let next = Calm::from_code(s).next().code() | (s & LAYER_OPEN);
    STATE.store(next, Ordering::Relaxed);
}

/// Core 0: a layer opened or closed (only on a change).
pub fn set_layer_open(open: bool) {
    let s = STATE.load(Ordering::Relaxed) & !LAYER_OPEN;
    STATE.store(if open { s | LAYER_OPEN } else { s }, Ordering::Relaxed);
}

/// The state as the screen and the lights show it now.
pub fn shown() -> Calm {
    let s = STATE.load(Ordering::Relaxed);
    Calm::from_code(s).shown(s & LAYER_OPEN != 0)
}

/// The state set by the taps, a layer open or not.
#[allow(dead_code)] // The host tests.
pub fn state() -> Calm {
    Calm::from_code(STATE.load(Ordering::Relaxed))
}
