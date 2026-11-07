//! The host port (2026-11-06): what the pad saw on its USB host port
//! since the boot (hard parts §9.1). A build with the host port answers
//! [`HostPort`] with a [`HostPortReply`]; a build without it does not
//! list the capability and answers `500`.
//!
//! The reply describes the last device that was attached: it stays after
//! a detach, until the next attach. `attached` tells whether the device
//! is still there. Read only: no request changes the host port.
//!
//! Step 2 (2026-11-07): the retries of an enumeration, the input reports
//! that the pad reads from the device, and the delays of the tasks on the
//! host port's core.

use crate::list::List;
use minicbor::decode::{self, Decoder};
use minicbor::encode::{self, Encoder, Write};
use minicbor::{Decode, Encode};
use pad_config::codes::lenient;

/// The most interfaces in a [`HostPortReply`]. A device with more has
/// its first [`MAX_HOST_INTERFACES`] (alternate setting 0 only).
pub const MAX_HOST_INTERFACES: usize = 8;

/// The longest input report in a [`HostPortReply`]: the largest packet of
/// a full-speed interrupt endpoint (USB 2.0 §5.7.3).
pub const MAX_HOST_REPORT: usize = 64;

/// The most place markers in [`HostPortReply::late_places`]: one for each
/// task with a marker on the host port's core.
pub const MAX_LATE_PLACES: usize = 4;

/// The bytes of an input report: a CBOR byte string of at most
/// [`MAX_HOST_REPORT`] bytes. A longer one fails the decode.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct HostReport(pub heapless::Vec<u8, MAX_HOST_REPORT>);

impl HostReport {
    pub const fn new() -> Self {
        Self(heapless::Vec::new())
    }

    /// The first [`MAX_HOST_REPORT`] bytes of `bytes`.
    pub fn from_slice(bytes: &[u8]) -> Self {
        let n = bytes.len().min(MAX_HOST_REPORT);
        let mut v = heapless::Vec::new();
        // Fits: `n` is at most the capacity.
        let _ = v.extend_from_slice(&bytes[..n]);
        Self(v)
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }
}

impl<C> Encode<C> for HostReport {
    fn encode<W: Write>(&self, e: &mut Encoder<W>, _: &mut C) -> Result<(), encode::Error<W::Error>> {
        e.bytes(&self.0)?;
        Ok(())
    }
}

impl<'b, C> Decode<'b, C> for HostReport {
    fn decode(d: &mut Decoder<'b>, _: &mut C) -> Result<Self, decode::Error> {
        let at = d.position();
        let b = d.bytes()?;
        let v = heapless::Vec::from_slice(b).map_err(|_| decode::Error::message("a report over 64 bytes").at(at))?;
        Ok(Self(v))
    }
}

/// Asks for the host port's record. No fields.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct HostPort {}

/// The speed of a device on the host port: an open code. The host port
/// has no high speed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum HostSpeed {
    /// 1.5 Mbit/s (USB 2.0 §7.1.11).
    #[n(0)]
    Low,
    /// 12 Mbit/s.
    #[n(1)]
    Full,
}

impl HostSpeed {
    pub const ALL: [HostSpeed; 2] = [Self::Low, Self::Full];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Full => "full",
        }
    }
}

/// Why an enumeration failed: an open code. A code is never used again.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum HostFailure {
    /// The device did not answer in time, or not after the retries.
    #[n(0)]
    Timeout,
    /// The device stalled a request.
    #[n(1)]
    Stall,
    /// A packet with a bad CRC, a wrong data toggle or too much data.
    #[n(2)]
    BadPacket,
    /// The device went away during the enumeration.
    #[n(3)]
    Disconnected,
    /// A descriptor that does not parse (USB 2.0 §9.6).
    #[n(4)]
    BadDescriptor,
    /// The configuration descriptor is longer than the pad's buffer.
    #[n(5)]
    TooLarge,
    /// No free address or pipe on the pad's side.
    #[n(6)]
    NoPipe,
    /// Any other error of the USB host stack.
    #[n(7)]
    Other,
}

impl HostFailure {
    pub const ALL: [HostFailure; 8] = [
        Self::Timeout,
        Self::Stall,
        Self::BadPacket,
        Self::Disconnected,
        Self::BadDescriptor,
        Self::TooLarge,
        Self::NoPipe,
        Self::Other,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Timeout => "timeout",
            Self::Stall => "stall",
            Self::BadPacket => "bad-packet",
            Self::Disconnected => "disconnected",
            Self::BadDescriptor => "bad-descriptor",
            Self::TooLarge => "too-large",
            Self::NoPipe => "no-pipe",
            Self::Other => "other",
        }
    }
}

/// One interface of the device: its number and its class triple, from
/// the interface descriptor (USB 2.0 §9.6.5).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct HostInterface {
    /// `bInterfaceNumber`.
    #[n(0)]
    pub number: u8,
    /// `bInterfaceClass`.
    #[n(1)]
    pub class: u8,
    /// `bInterfaceSubClass`.
    #[n(2)]
    pub subclass: u8,
    /// `bInterfaceProtocol`.
    #[n(3)]
    pub protocol: u8,
}

/// The reply to [`HostPort`]. The counts are since the boot. The device
/// fields are of the last device that was attached; not set: no device
/// since the boot, or the enumeration did not get to that field.
#[derive(Clone, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct HostPortReply {
    /// A device is on the port now.
    #[n(0)]
    pub attached: bool,
    /// The attaches since the boot.
    #[n(1)]
    pub attaches: u32,
    /// The detaches since the boot.
    #[n(2)]
    pub detaches: u32,
    /// The attaches that enumerated.
    #[n(3)]
    pub enumerated: u32,
    /// The enumeration tries that failed: each retry counts (step 2).
    #[n(4)]
    pub failures: u32,
    /// The reason of the last failure of an enumeration try or of a poll.
    /// Not set: no failure.
    #[n(5)]
    #[cbor(decode_with = "lenient")]
    pub last_failure: Option<HostFailure>,
    /// The device's speed.
    #[n(6)]
    #[cbor(decode_with = "lenient")]
    pub speed: Option<HostSpeed>,
    /// `idVendor`.
    #[n(7)]
    pub vid: Option<u16>,
    /// `idProduct`.
    #[n(8)]
    pub pid: Option<u16>,
    /// `bDeviceClass`.
    #[n(9)]
    pub class: Option<u8>,
    /// `bDeviceSubClass`.
    #[n(10)]
    pub subclass: Option<u8>,
    /// `bDeviceProtocol`.
    #[n(11)]
    pub protocol: Option<u8>,
    /// `bcdUSB`.
    #[n(12)]
    pub bcd_usb: Option<u16>,
    /// `bMaxPacketSize0`.
    #[n(13)]
    pub max_packet0: Option<u8>,
    /// `wTotalLength` of the configuration descriptor.
    #[n(14)]
    pub config_len: Option<u16>,
    /// The interfaces (alternate setting 0), in the descriptor's order.
    /// Empty: no configuration descriptor yet.
    #[n(15)]
    pub interfaces: List<HostInterface, MAX_HOST_INTERFACES>,
    /// The longest time in µs between two frame starts of the host port
    /// since the boot: the keep-alive frames when a device is attached (a
    /// full-speed device wants one each 1 ms). Not set: no frame yet.
    #[n(16)]
    pub longest_gap_us: Option<u32>,
    /// The enumeration tries after the first of an attach, each after a bus
    /// reset, since the boot.
    #[n(17)]
    #[cbor(default)]
    pub retries: u32,
    /// The interface whose input reports the pad reads (`bInterfaceNumber`).
    /// Not set: no such interface, or no enumeration yet.
    #[n(18)]
    pub report_interface: Option<u8>,
    /// That interface's IN endpoint (`bEndpointAddress`, bit 7 set).
    #[n(19)]
    pub report_endpoint: Option<u8>,
    /// The input reports read from the device since its attach.
    #[n(20)]
    #[cbor(default)]
    pub reports: u32,
    /// The last input report. Not set: none since the attach.
    #[n(21)]
    pub last_report: Option<HostReport>,
    /// The longest delay in µs of the tasks on the host port's core since
    /// the boot: the time between two runs of a 1 ms task. Not set: not
    /// measured yet.
    #[n(22)]
    pub longest_wait_us: Option<u32>,
    /// The place markers of that core's tasks at the longest delay, in the
    /// firmware's order. Empty: no delay measured.
    #[n(23)]
    #[cbor(default)]
    pub late_places: List<u32, MAX_LATE_PLACES>,
}

impl HostPortReply {
    /// No device since the boot: [`Default`], as a `const`.
    pub const fn new() -> Self {
        Self {
            attached: false,
            attaches: 0,
            detaches: 0,
            enumerated: 0,
            failures: 0,
            last_failure: None,
            speed: None,
            vid: None,
            pid: None,
            class: None,
            subclass: None,
            protocol: None,
            bcd_usb: None,
            max_packet0: None,
            config_len: None,
            interfaces: List::new(),
            longest_gap_us: None,
            retries: 0,
            report_interface: None,
            report_endpoint: None,
            reports: 0,
            last_report: None,
            longest_wait_us: None,
            late_places: List::new(),
        }
    }
}
