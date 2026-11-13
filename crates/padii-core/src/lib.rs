//! The input pipeline: from a pin sample to a logical frame.
//!
//! [`Pipeline`] runs the stages of design §6.4 that exist so far: the
//! eager debounce, `map`, invert and 4-way, SOCD and the D-pad mode. The
//! button modifiers and the hotkeys come later. [`analog`] turns the ADC
//! values of an analog stick into a stick of the frame, and puts it next
//! to the D-pad mode's stick.
//! [`fnkey`] is the Fn key's tap-hold engine and the gate of its layers
//! (configuration §7.4), between the debounce and `map`; [`turbo`] the
//! turbo keys' phases, after SOCD; [`macros`] the macro player, after
//! the map; [`merge`] adds the input of an added controller (its keys
//! after the map, its sticks after the analog sticks).
//! [`latency`] holds the statistics of the self-timing test builds, and
//! [`crash`] the record a panic leaves for the next boot.

#![no_std]
#![warn(clippy::unwrap_used)]
#![cfg_attr(not(test), warn(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap))]

#[cfg(test)]
extern crate std;

pub mod analog;
pub mod buttons;
pub mod crash;
pub mod debounce;
pub mod directions;
pub mod fnkey;
pub mod frame;
pub mod latency;
pub mod macros;
pub mod map;
pub mod merge;
pub mod pipeline;
pub mod socd;
#[cfg(test)]
mod test_util;
pub mod turbo;

pub use analog::AnalogStick;
pub use buttons::{Buttons, Dpad};
pub use debounce::Debouncer;
pub use directions::{DpadMode, FourWay};
pub use fnkey::{FnSetup, KeyPass, Opened, SystemKeys};
pub use frame::Frame;
pub use macros::{MacroKeys, MacroPlayer, MacroSet, MacroStep};
pub use map::{Action, PinMap, PinSample, map, map_layered};
pub use pipeline::{Pipeline, Settings};
pub use socd::{Socd, SocdMode};
pub use turbo::Turbo;
