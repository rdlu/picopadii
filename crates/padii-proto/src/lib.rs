//! The control channel, version 2 (design §8.10, §8.11): the shared spec
//! of the firmware and gamepadii.
//!
//! - [`usb`]: the setup packet's codes, the vendor interface's class
//!   codes and its string (the passive signature).
//! - [`frame`]: the 8-byte header, the 512-byte frame, and its 64-byte
//!   packets on the interrupt endpoints.
//! - [`ep0`]: the requests on EP0: direct reads, submit and collect.
//! - [`session`]: the clients' tokens and the safe retries, as state
//!   machines; [`Seq`](session::Seq), a host's request numbers.
//! - [`msg`] and [`envelope`]: the messages, as CBOR (`[id, {index:
//!   value}]`), with fixed field indexes (§8.4).
//! - [`model`]: the model data, for a host to draw the pad.
//! - [`error`]: the error codes.
//! - [`ignored`]: the fields of a write that this firmware does not know.
//! - [`choices`]: the choice lists that `ListChoices` answers.
//! - [`reader`]: a host joins the parts of a section.
//! - [`secret`]: the secrets that a local signer needs (write only).
//! - [`host`]: the host port's record (read only).
//! - [`capture`]: the capture log of the device side (read only).
//! - [`relay_delay`]: the relay's added delay (read only).
//!
//! padii-config is re-exported ([`padii_config`]), with its CRC-32 and the
//! code enums that messages carry, so a host needs one dependency.
//!
//! `padii-proto.cddl` (next to this crate's `Cargo.toml`) is the spec for a
//! client in another language; the tests check every golden fixture
//! against it (`tests/fixtures/`).
//!
//! No hardware, no USB stack, no allocator.

#![no_std]
#![warn(clippy::unwrap_used)]
#![cfg_attr(not(test), warn(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap))]

#[cfg(test)]
extern crate std;

pub mod capture;
pub mod choices;
pub mod envelope;
pub mod ep0;
pub mod error;
pub mod frame;
pub mod host;
pub mod host_switch;
pub mod host_trace;
pub mod ignored;
pub mod list;
pub mod model;
pub mod msg;
pub mod reader;
pub mod relay_delay;
pub mod secret;
pub mod session;
pub mod usb;
pub mod variant;

pub use capture::{ArmCapture, CaptureData, ClearCapture, GetCapture};
pub use envelope::{EncodeError, Incoming, Reply, Request, decode_reply_frame, decode_request_frame};
pub use error::{Code, Error, FieldPath, Group};
pub use frame::{FrameError, HOST_READ_LEN, Header, MAX_FRAME_LEN};
pub use host::{
    HostControl, HostControlData, HostControlReply, HostControlResult, HostEvent, HostEventKind, HostFailure,
    HostInterface, HostPort, HostPortReply, HostReport, HostSend, HostSendReply, HostSendResult, HostSpeed,
};
pub use host_switch::{HostRelay, HostSwitch, HostSwitchReply, SwitchState, SwitchStop};
pub use host_trace::{HostAdoptFailure, HostAnswer, HostLine, HostStage, HostStep, HostStepKind, HostTrace};
pub use list::{CapSet, List};
pub use model::{ModelData, ModelView, ShapeCode, ShapeData, model_hash};
pub use msg::*;
pub use reader::{ReadError, SectionReader};
pub use relay_delay::{DELAY_BUCKETS, DELAY_EDGES_US, Delays, RelayDelay, RelayDelayReply};
pub use secret::{EraseSecret, PutSecret, SecretKind, SecretStatus, SecretStatusReply};
pub use session::Seq;
pub use variant::{ListVariants, SelectVariant, VariantEntry, VariantList, VariantUse};

pub use padii_config;
pub use padii_config::crc::crc32;
pub use padii_config::{
    Button, ColourSet, Direction, EffectSpeed, ImagePart, InputMode, KeyAction, LedColours, LedEffect, MAX_LED_PRESETS,
    Rgb,
};

/// The first field of `HelloReply`: `PADP` in ASCII. Not the fork's.
pub const HELLO_MAGIC: u32 = 0x5041_4450;

/// The protocol's major version: the fork's channel is 1. A host that
/// does not know the major reads `Hello` at most.
pub const MAJOR: u16 = 2;

/// The minor version: goes up by one at a release with wire changes
/// (2026-11-13: minor 1 is release 2026.46; minor 2 is release 2026.48).
/// A host uses a feature by its capability, not by the minor (§8.7).
pub const MINOR: u16 = 2;

/// The CDDL spec of every message.
pub const CDDL: &str = include_str!("../padii-proto.cddl");
