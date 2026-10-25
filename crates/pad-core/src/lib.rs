//! The input pipeline: from a pin sample to a logical frame.
//!
//! M0 has the eager debounce and the `map` stage. The other stages of
//! design §6.4 (SOCD, D-pad modes, modifiers, hotkeys) come in M1.
//! [`latency`] holds the statistics of the self-timing test builds, and
//! [`crash`] the record a panic leaves for the next boot.

#![no_std]

#[cfg(test)]
extern crate std;

pub mod buttons;
pub mod crash;
pub mod debounce;
pub mod frame;
pub mod latency;
pub mod map;

pub use buttons::{Buttons, Dpad};
pub use debounce::Debouncer;
pub use frame::Frame;
pub use map::{Action, PinMap, PinSample, map};
