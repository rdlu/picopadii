//! The virtual pad (docs/process.md, tests layer 2).
//!
//! The Linux modules `dummy_hcd` and `raw_gadget` let this PC present a
//! USB device to itself. This crate serves a `padii-identity` identity
//! through `/dev/raw-gadget`, so the real host driver (xpad for XInput)
//! binds to it, and a test reads the result through evdev.
//!
//! The parts that need no kernel are plain functions and have unit
//! tests: the EP0 dispatcher ([`ep0`]), the endpoint plan
//! ([`endpoints`]) and the input script ([`script`]). [`raw`] is the thin
//! ioctl layer; [`gadget`] joins them. [`channel`] is the control
//! channel (EP0, and the vendor interface of HID and keyboard), the
//! firmware's own code; [`pad`] runs the firmware's input pass and config
//! service on the held keys (the Fn key's layers, the quick functions).

pub mod channel;
pub mod endpoints;
pub mod ep0;
pub mod gadget;
pub mod pad;
pub mod raw;
pub mod script;
