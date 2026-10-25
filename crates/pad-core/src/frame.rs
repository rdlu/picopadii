//! The logical state of the pad after one pass of the pipeline.

use crate::{Buttons, Dpad};

/// Stick centre on the `u16` scale.
pub const STICK_CENTER: u16 = 0x8000;
/// Stick full left or full up.
pub const STICK_MIN: u16 = 0;
/// Stick full right or full down.
pub const STICK_MAX: u16 = 0xFFFF;

/// The logical state for one pass (design §6.3). Plain old data.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Frame {
    pub buttons: Buttons,
    /// The D-pad after the direction stages: what the identity sends.
    /// Empty when the D-pad mode sends the directions as a stick.
    pub dpad: Dpad,
    /// The directions as pressed, before invert, 4-way, SOCD and the
    /// D-pad mode (set by `map`). For the screen and the hotkeys.
    pub raw_dpad: Dpad,
    /// Left stick X and Y, `0` is left or up, [`STICK_CENTER`] is neutral.
    pub left: (u16, u16),
    pub right: (u16, u16),
    /// Analog triggers, `0` is released.
    pub left_trigger: u8,
    pub right_trigger: u8,
    /// Counts the passes; wraps.
    pub counter: u32,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            buttons: Buttons::NONE,
            dpad: Dpad::NONE,
            raw_dpad: Dpad::NONE,
            left: (STICK_CENTER, STICK_CENTER),
            right: (STICK_CENTER, STICK_CENTER),
            left_trigger: 0,
            right_trigger: 0,
            counter: 0,
        }
    }
}
