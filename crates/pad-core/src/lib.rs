//! The input pipeline: from a pin sample to a logical frame.
//!
//! M0 has only the `map` stage. The other stages of design §6.4 (SOCD,
//! D-pad modes, modifiers, hotkeys) come in M1.

#![no_std]

pub mod buttons;
pub mod frame;
pub mod map;

pub use buttons::{Buttons, Dpad};
pub use frame::Frame;
pub use map::{Action, PinMap, PinSample, map};
