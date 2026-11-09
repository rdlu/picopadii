//! The attach trace of the host port (2026-11-09): the first steps of the
//! attaches since the boot, with the cause of each failed try. It shows
//! what happens at a warm attach: a device that stayed on the port through
//! the pad's restart. [`crate::host_switch::HostSwitchReply::trace`]
//! carries it: [`crate::host::HostPortReply`] is near the frame's limit.
//!
//! The trace keeps the first [`MAX_TRACE_STEPS`] steps and then stops; the
//! log of `HostPortReply` keeps the last events.

use crate::host::HostFailure;
use crate::list::List;
use minicbor::{Decode, Encode};
use pad_config::codes::lenient;

/// The most steps in [`HostTrace::steps`].
pub const MAX_TRACE_STEPS: usize = 8;

/// The line at the first sample after the boot: an open code.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum HostLine {
    /// No device: SE0.
    #[n(0)]
    Empty,
    /// A full-speed device: D+ high.
    #[n(1)]
    Full,
    /// A low-speed device: D- high.
    #[n(2)]
    Low,
}

impl HostLine {
    pub const ALL: [HostLine; 3] = [Self::Empty, Self::Full, Self::Low];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::Full => "full",
            Self::Low => "low",
        }
    }
}

/// What a step of the trace is: an open code. A code is never used again.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum HostStepKind {
    /// A device came. `value` 1: it got a resume before its reset.
    #[n(0)]
    Attach,
    /// The first read of the device descriptor on address 0 failed.
    #[n(1)]
    FirstRead,
    /// The enumeration failed after the first read.
    #[n(2)]
    Enumeration,
    /// The enumeration worked: `value` is the `idProduct`.
    #[n(3)]
    Enumerated,
    /// The device went away.
    #[n(4)]
    Detach,
    /// A read of the device descriptor on the address of the last session
    /// (1), after a failed first read of a warm attach: a device that
    /// answers there did not take the reset.
    #[n(5)]
    OldAddress,
    /// The session end before a restart (2026-11-09), in the boot before
    /// the restart: the USB command that went on the OUT endpoint. `value`
    /// is its two bytes (`8005`). `failure` and `answer`: the device did
    /// not take it (none: it took it).
    #[n(6)]
    EndCommand,
    /// The session end: a reply to the command came. `value` is its first
    /// two bytes (`8105`).
    #[n(7)]
    EndReply,
    /// The session end: the port reset, then a read of the device
    /// descriptor on address 0. `value` is the `idProduct` when the device
    /// answered; else `failure` and the fields of a failed try.
    #[n(8)]
    EndReset,
}

impl HostStepKind {
    pub const ALL: [HostStepKind; 9] = [
        Self::Attach,
        Self::FirstRead,
        Self::Enumeration,
        Self::Enumerated,
        Self::Detach,
        Self::OldAddress,
        Self::EndCommand,
        Self::EndReply,
        Self::EndReset,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Attach => "attach",
            Self::FirstRead => "first-read",
            Self::Enumeration => "enumeration",
            Self::Enumerated => "enumerated",
            Self::Detach => "detach",
            Self::OldAddress => "old-address",
            Self::EndCommand => "end-command",
            Self::EndReply => "end-reply",
            Self::EndReset => "end-reset",
        }
    }
}

/// The stage of a control transfer that failed (USB 2.0 §8.5.3): an open
/// code.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum HostStage {
    /// The SETUP transaction (with a control write's OUT data).
    #[n(0)]
    Setup,
    /// The IN data stage.
    #[n(1)]
    Data,
    /// The status stage.
    #[n(2)]
    Status,
}

impl HostStage {
    pub const ALL: [HostStage; 3] = [Self::Setup, Self::Data, Self::Status];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Setup => "setup",
            Self::Data => "data",
            Self::Status => "status",
        }
    }
}

/// The device's last answer in the stage that failed: an open code.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum HostAnswer {
    /// No packet came back.
    #[n(0)]
    NoAnswer,
    /// A NAK, until the time limit: the device was busy.
    #[n(1)]
    Nak,
    /// A STALL.
    #[n(2)]
    Stall,
    /// A packet with a PID that does not fit (`bad_pid` has it).
    #[n(3)]
    BadPid,
    /// A DATA packet with a bad CRC16.
    #[n(4)]
    BadCrc,
    /// A DATA packet of the wrong data toggle.
    #[n(5)]
    Toggle,
    /// More data than the buffer.
    #[n(6)]
    Overflow,
}

impl HostAnswer {
    pub const ALL: [HostAnswer; 7] =
        [Self::NoAnswer, Self::Nak, Self::Stall, Self::BadPid, Self::BadCrc, Self::Toggle, Self::Overflow];

    pub const fn name(self) -> &'static str {
        match self {
            Self::NoAnswer => "no-answer",
            Self::Nak => "nak",
            Self::Stall => "stall",
            Self::BadPid => "bad-pid",
            Self::BadCrc => "bad-crc",
            Self::Toggle => "toggle",
            Self::Overflow => "overflow",
        }
    }
}

/// One step of the trace. A CBOR array, not a map, so that eight steps fit
/// the reply: a field that does not apply is null.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(array)]
pub struct HostStep {
    /// Not set after decoding: a kind that this host does not know.
    #[n(0)]
    #[cbor(decode_with = "lenient")]
    pub kind: Option<HostStepKind>,
    /// When, in ms since the boot. A step of the session end: since the
    /// boot before the restart.
    #[n(1)]
    pub time_ms: u32,
    /// The step's number: an attach, 1 if it got a resume before its
    /// reset (a warm attach), else 0; a failed try, the time from the
    /// try's start (after its reset) to the failure, in ms; an
    /// enumeration, the `idProduct`; the session end, as its kind says.
    #[n(2)]
    pub value: Option<u16>,
    /// A failed try: its failure.
    #[n(3)]
    #[cbor(decode_with = "lenient")]
    pub failure: Option<HostFailure>,
    /// The failed control transfer: the device address.
    #[n(4)]
    pub addr: Option<u8>,
    /// Its `bRequest` (6: `GET_DESCRIPTOR`, 5: `SET_ADDRESS`, 9:
    /// `SET_CONFIGURATION`).
    #[n(5)]
    pub request: Option<u8>,
    /// The high byte of its `wValue`: for `GET_DESCRIPTOR`, the type (1
    /// device, 2 configuration).
    #[n(6)]
    pub value_hi: Option<u8>,
    /// The stage that failed.
    #[n(7)]
    #[cbor(decode_with = "lenient")]
    pub stage: Option<HostStage>,
    /// The device's last answer there.
    #[n(8)]
    #[cbor(decode_with = "lenient")]
    pub answer: Option<HostAnswer>,
    /// The PID byte of a bad packet.
    #[n(9)]
    pub bad_pid: Option<u8>,
    /// The SETUP packets of the transfer, at most 255 (a SETUP with no
    /// answer goes again until the time limit).
    #[n(10)]
    pub setups: Option<u8>,
}

/// The attach trace (2026-11-09).
#[derive(Clone, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct HostTrace {
    /// The line at the first sample after the boot. Not set: not sampled
    /// yet, or a line this host does not know.
    #[n(0)]
    #[cbor(decode_with = "lenient")]
    pub first_line: Option<HostLine>,
    /// The samples with no device before the first attach, at most 65535.
    /// One of them
    /// makes the first attach a plug-in: no resume.
    #[n(1)]
    #[cbor(default)]
    pub empty_samples: u16,
    /// The warm attaches that got a resume since the boot.
    #[n(2)]
    #[cbor(default)]
    pub resumes: u16,
    /// The first [`MAX_TRACE_STEPS`] steps since the boot.
    #[n(3)]
    #[cbor(default)]
    pub steps: List<HostStep, MAX_TRACE_STEPS>,
    /// The steps after the first [`MAX_TRACE_STEPS`]: not kept.
    #[n(4)]
    #[cbor(default)]
    pub dropped: u16,
}

impl HostTrace {
    pub const fn new() -> Self {
        Self { first_line: None, empty_samples: 0, resumes: 0, steps: List::new(), dropped: 0 }
    }

    /// Keeps `step` if the trace has room, else counts it.
    pub fn push(&mut self, step: HostStep) {
        if self.steps.push(step).is_err() {
            self.dropped = self.dropped.saturating_add(1);
        }
    }
}
