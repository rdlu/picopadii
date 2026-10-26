//! The input pipeline: from a pin sample to a logical frame.
//!
//! [`Pipeline`] runs the stages of design §6.4 that exist so far: the
//! eager debounce, `map`, invert and 4-way, SOCD and the D-pad mode. The
//! analog inputs, the button modifiers and the hotkeys come later.
//! [`fnkey`] is the Fn key's tap-hold engine and the system layer's gate
//! (configuration §7.4), between the debounce and `map`.
//! [`latency`] holds the statistics of the self-timing test builds, and
//! [`crash`] the record a panic leaves for the next boot.

#![no_std]

#[cfg(test)]
extern crate std;

pub mod buttons;
pub mod crash;
pub mod debounce;
pub mod directions;
pub mod fnkey;
pub mod frame;
pub mod latency;
pub mod map;
pub mod pipeline;
pub mod socd;
#[cfg(test)]
mod test_util;

pub use buttons::{Buttons, Dpad};
pub use debounce::Debouncer;
pub use directions::{DpadMode, FourWay};
pub use fnkey::{FnSetup, KeyPass, Opened, SystemKeys};
pub use frame::Frame;
pub use map::{Action, PinMap, PinSample, map, map_layered};
pub use pipeline::{Pipeline, Settings};
pub use socd::{Socd, SocdMode};
