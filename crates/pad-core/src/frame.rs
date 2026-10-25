//! The logical state of the pad after one pass of the pipeline.

use crate::{Buttons, Dpad};

/// Stick centre on the `u16` scale.
pub const STICK_CENTER: u16 = 0x8000;

/// The logical state for one pass (design §6.3). Plain old data.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Frame {
    pub buttons: Buttons,
    pub dpad: Dpad,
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
            left: (STICK_CENTER, STICK_CENTER),
            right: (STICK_CENTER, STICK_CENTER),
            left_trigger: 0,
            right_trigger: 0,
            counter: 0,
        }
    }
}
