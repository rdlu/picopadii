//! USB identities as bytes (design §6.6).
//!
//! An identity describes its device and its interfaces as plain data
//! ([`Descriptors`]), encodes a [`Frame`](padii_core::Frame) into a report,
//! and decodes the host's output reports into [`Feedback`]. It knows no
//! USB stack. The glue in `pad-rp` feeds the same data to embassy-usb, and
//! [`Descriptors::write_config`] serialises it here, so a host test can
//! compare it with a capture from a real pad.

#![no_std]
#![warn(clippy::unwrap_used)]

pub mod channel;
pub mod config;
pub mod descriptors;
pub mod hid;
pub mod hid_gamepad;
pub mod hori;
pub mod keyboard;
pub mod learn;
pub mod ps3;
pub mod switch2_pro;
pub mod switch_pro;
pub mod xinput;
pub mod xinput_plus;

pub use descriptors::{Descriptors, Device, Endpoint, EndpointKind, Interface};

/// What the host sent back to the pad.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Feedback {
    /// Rumble motors, left (low frequency) and right (high frequency).
    pub rumble: Option<(u8, u8)>,
    /// A player LED pattern, in the identity's own numbering.
    pub led: Option<u8>,
}
