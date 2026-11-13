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
//!
//! The send (2026-11-07): [`HostSend`] sends a host's bytes to the device
//! as one interrupt OUT transaction, and the record has a short log of
//! what happened when ([`HostEvent`]). A build with the host port lists
//! the capability `HostSend`.

use crate::list::List;
use minicbor::decode::{self, Decoder};
use minicbor::encode::{self, Encoder, Write};
use minicbor::{Decode, Encode};
use padii_config::codes::lenient;

/// The most interfaces in a [`HostPortReply`]. A device with more has
/// its first [`MAX_HOST_INTERFACES`] (alternate setting 0 only).
pub const MAX_HOST_INTERFACES: usize = 8;

/// The longest input report in a [`HostPortReply`]: the largest packet of
/// a full-speed interrupt endpoint (USB 2.0 §5.7.3).
pub const MAX_HOST_REPORT: usize = 64;

/// The most place markers in [`HostPortReply::late_places`]: one for each
/// task with a marker on the host port's core.
pub const MAX_LATE_PLACES: usize = 4;

/// The most events in [`HostPortReply::log`]: the last ones since the
/// boot.
pub const MAX_HOST_EVENTS: usize = 8;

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
    /// The first interrupt OUT endpoint of the interface whose reports the
    /// pad reads (`bEndpointAddress`, bit 7 clear): where [`HostSend`]
    /// sends. Not set: no such endpoint, or no enumeration yet.
    #[n(24)]
    pub out_endpoint: Option<u8>,
    /// When the last input report came, in ms since the boot. Not set: no
    /// report since the attach.
    #[n(25)]
    pub last_report_ms: Option<u32>,
    /// The sends that went on the bus since the boot.
    #[n(26)]
    #[cbor(default)]
    pub sends: u32,
    /// The events since the boot: the number of the last one in `log`.
    #[n(27)]
    #[cbor(default)]
    pub events: u32,
    /// The last [`MAX_HOST_EVENTS`] events, the oldest first.
    #[n(28)]
    #[cbor(default)]
    pub log: List<HostEvent, MAX_HOST_EVENTS>,
    /// The IN DATA packets with a bad CRC16 since the boot: not ACKed, so
    /// the device sends them again (2026-11-07, the long-packet fix).
    #[n(29)]
    #[cbor(default)]
    pub in_bad_crc: u32,
    /// The IN DATA packets of the wrong data toggle since the boot: ACKed and
    /// dropped as a repeat (USB 2.0 §8.6.4; 2026-11-07).
    #[n(30)]
    #[cbor(default)]
    pub in_toggle_drops: u32,
    /// The replies to an IN poll that were bad packets since the boot:
    /// longer than a DATA packet of 64 bytes, or a PID that does not
    /// belong there. Not ACKed, so the device sends its data again; the
    /// polls go on (2026-11-09).
    #[n(31)]
    #[cbor(default)]
    pub in_bad_packets: u32,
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
            out_endpoint: None,
            last_report_ms: None,
            sends: 0,
            events: 0,
            log: List::new(),
            in_bad_crc: 0,
            in_toggle_drops: 0,
            in_bad_packets: 0,
        }
    }
}

/// Sends `bytes` to the device on the host port as one interrupt OUT
/// transaction, on the first interrupt OUT endpoint of the interface whose
/// reports the pad reads ([`HostPortReply::out_endpoint`]). The reply comes
/// when the device took the bytes or the pad stopped the tries.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(map)]
pub struct HostSend<'a> {
    /// At most [`MAX_HOST_REPORT`] bytes, and at most the endpoint's
    /// `wMaxPacketSize`. A longer request fails the decode on the pad.
    #[b(0)]
    #[cbor(with = "minicbor::bytes")]
    pub bytes: &'a [u8],
}

/// The result of a [`HostSend`]: an open code. A code is never used again.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum HostSendResult {
    /// The device took the bytes (an ACK).
    #[n(0)]
    Sent,
    /// No device that the pad reads reports from: none attached, not
    /// enumerated yet, or its polls stopped.
    #[n(1)]
    NoDevice,
    /// The interface has no interrupt OUT endpoint.
    #[n(2)]
    NoOutEndpoint,
    /// Another send is not done yet.
    #[n(3)]
    Busy,
    /// The device did not take the bytes in time; the last try got a NAK
    /// (the device was busy). Since 2026-11-07 (the long-packet fix) a try
    /// with no answer or a bad handshake has its own result.
    #[n(4)]
    NakTimeout,
    /// The device stalled the endpoint.
    #[n(5)]
    Stall,
    /// More bytes than the endpoint's `wMaxPacketSize`.
    #[n(6)]
    TooLarge,
    /// Any other failure: a bad packet, a detach during the send, or an
    /// error of the USB host stack.
    #[n(7)]
    Failed,
    /// The device did not take the bytes in time; the last try got no
    /// answer: no handshake came back (2026-11-07). A device that receives
    /// a bad DATA packet does not answer (USB 2.0 §8.5.2).
    #[n(8)]
    NoAnswer,
    /// The device did not take the bytes in time; the last try got a
    /// packet that is not an ACK, a NAK or a STALL (2026-11-07).
    #[n(9)]
    BadHandshake,
}

impl HostSendResult {
    pub const ALL: [HostSendResult; 10] = [
        Self::Sent,
        Self::NoDevice,
        Self::NoOutEndpoint,
        Self::Busy,
        Self::NakTimeout,
        Self::Stall,
        Self::TooLarge,
        Self::Failed,
        Self::NoAnswer,
        Self::BadHandshake,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Sent => "sent",
            Self::NoDevice => "no-device",
            Self::NoOutEndpoint => "no-out-endpoint",
            Self::Busy => "busy",
            Self::NakTimeout => "nak-timeout",
            Self::Stall => "stall",
            Self::TooLarge => "too-large",
            Self::Failed => "failed",
            Self::NoAnswer => "no-answer",
            Self::BadHandshake => "bad-handshake",
        }
    }
}

/// The reply to [`HostSend`].
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct HostSendReply {
    /// Not set after decoding: a result that this host does not know.
    #[n(0)]
    #[cbor(decode_with = "lenient")]
    pub result: Option<HostSendResult>,
    /// When the send ended, in ms since the boot (the record's clock).
    #[n(1)]
    pub time_ms: u32,
    /// The tries that the device answered with a NAK. Before 2026-11-07
    /// (the long-packet fix) it also counted the tries with no answer.
    #[n(2)]
    #[cbor(default)]
    pub naks: u16,
    /// The tries with no answer: no handshake came back (2026-11-07).
    #[n(3)]
    #[cbor(default)]
    pub no_answers: u16,
    /// The tries whose answer was not an ACK, a NAK or a STALL (2026-11-07).
    #[n(4)]
    #[cbor(default)]
    pub bad_handshakes: u16,
    /// The PID byte of the last bad handshake (0: the packet had none).
    #[n(5)]
    pub bad_pid: Option<u8>,
}

/// What an event of the log is: an open code. A code is never used again.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum HostEventKind {
    /// A device came (before its enumeration: no ID yet).
    #[n(0)]
    Attach,
    /// The enumeration worked: the event has the device's ID.
    #[n(1)]
    Enumerated,
    /// The device went away: the event has its ID, if it had one.
    #[n(2)]
    Detach,
    /// The first input report after the attach.
    #[n(3)]
    FirstReport,
    /// A [`HostSend`] that went on the bus: the event has its result.
    #[n(4)]
    Send,
    /// A [`HostControl`] that went on the bus (2026-11-07): the event has
    /// its result and its `wValue`.
    #[n(5)]
    Control,
}

impl HostEventKind {
    pub const ALL: [HostEventKind; 6] =
        [Self::Attach, Self::Enumerated, Self::Detach, Self::FirstReport, Self::Send, Self::Control];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Attach => "attach",
            Self::Enumerated => "enumerated",
            Self::Detach => "detach",
            Self::FirstReport => "first-report",
            Self::Send => "send",
            Self::Control => "control",
        }
    }
}

/// One event of the log in [`HostPortReply::log`].
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct HostEvent {
    /// Not set after decoding: a kind that this host does not know.
    #[n(0)]
    #[cbor(decode_with = "lenient")]
    pub kind: Option<HostEventKind>,
    /// When, in ms since the boot.
    #[n(1)]
    pub time_ms: u32,
    /// The device's `idVendor` (enumerated, detach).
    #[n(2)]
    pub vid: Option<u16>,
    /// The device's `idProduct`.
    #[n(3)]
    pub pid: Option<u16>,
    /// The result of a send.
    #[n(4)]
    #[cbor(decode_with = "lenient")]
    pub result: Option<HostSendResult>,
    /// The result of a control transfer (2026-11-07).
    #[n(5)]
    #[cbor(decode_with = "lenient")]
    pub control: Option<HostControlResult>,
    /// The control transfer's `wValue` (2026-11-07): for `GET_DESCRIPTOR`,
    /// the type and the index.
    #[n(6)]
    pub value: Option<u16>,
}

/// The most IN bytes of a [`HostControl`]: a `wLength` of 255 reads any
/// string descriptor whole (USB 2.0 §9.6.7).
pub const MAX_HOST_CONTROL_IN: usize = 255;

/// The most OUT bytes of a [`HostControl`]: one packet of a full-speed
/// EP0.
pub const MAX_HOST_CONTROL_OUT: usize = 64;

/// Sends one control transfer to the device on the host port, on its EP0
/// (2026-11-07): the SETUP fields (USB 2.0 §9.3) and, for an OUT data
/// stage, its bytes. The direction is bit 7 of `request_type`. The reply
/// comes when the transfer ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(map)]
pub struct HostControl<'a> {
    /// `bmRequestType`.
    #[n(0)]
    pub request_type: u8,
    /// `bRequest`.
    #[n(1)]
    pub request: u8,
    /// `wValue`.
    #[n(2)]
    pub value: u16,
    /// `wIndex`.
    #[n(3)]
    pub index: u16,
    /// `wLength`: at most [`MAX_HOST_CONTROL_IN`] for IN; the length of
    /// `data` for OUT.
    #[n(4)]
    pub length: u16,
    /// The OUT data stage, at most [`MAX_HOST_CONTROL_OUT`] bytes. Empty
    /// for IN and for no data stage.
    #[b(5)]
    #[cbor(with = "minicbor::bytes")]
    pub data: &'a [u8],
}

impl HostControl<'_> {
    /// The 8 bytes of the SETUP packet (USB 2.0 §9.3), little-endian.
    pub fn setup(&self) -> [u8; 8] {
        let [v0, v1] = self.value.to_le_bytes();
        let [i0, i1] = self.index.to_le_bytes();
        let [l0, l1] = self.length.to_le_bytes();
        [self.request_type, self.request, v0, v1, i0, i1, l0, l1]
    }

    /// An IN transfer: bit 7 of `bmRequestType`.
    pub const fn is_in(&self) -> bool {
        self.request_type & 0x80 != 0
    }
}

/// The result of a [`HostControl`]: an open code. A code is never used
/// again.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum HostControlResult {
    /// The transfer ended with its status stage.
    #[n(0)]
    Done,
    /// No device that the pad reads reports from: none attached, not
    /// enumerated yet, or its polls stopped.
    #[n(1)]
    NoDevice,
    /// Another control transfer is not done yet.
    #[n(2)]
    Busy,
    /// The device stalled the request.
    #[n(3)]
    Stall,
    /// The device did not complete a stage in time (500 ms with a data
    /// stage, 50 ms without).
    #[n(4)]
    Timeout,
    /// The request does not fit: an IN `wLength` over 255, OUT data over 64
    /// bytes, OUT data that is not `wLength` long, or data with an IN.
    #[n(5)]
    BadRequest,
    /// Any other failure: a bad packet, a detach during the transfer, or an
    /// error of the USB host stack.
    #[n(6)]
    Failed,
}

impl HostControlResult {
    pub const ALL: [HostControlResult; 7] =
        [Self::Done, Self::NoDevice, Self::Busy, Self::Stall, Self::Timeout, Self::BadRequest, Self::Failed];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::NoDevice => "no-device",
            Self::Busy => "busy",
            Self::Stall => "stall",
            Self::Timeout => "timeout",
            Self::BadRequest => "bad-request",
            Self::Failed => "failed",
        }
    }
}

/// The IN data of a [`HostControlReply`]: a CBOR byte string of at most
/// [`MAX_HOST_CONTROL_IN`] bytes. A longer one fails the decode.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct HostControlData(pub heapless::Vec<u8, MAX_HOST_CONTROL_IN>);

impl HostControlData {
    /// The first [`MAX_HOST_CONTROL_IN`] bytes of `bytes`.
    pub fn from_slice(bytes: &[u8]) -> Self {
        let n = bytes.len().min(MAX_HOST_CONTROL_IN);
        let mut v = heapless::Vec::new();
        // Fits: `n` is at most the capacity.
        let _ = v.extend_from_slice(&bytes[..n]);
        Self(v)
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }
}

impl<C> Encode<C> for HostControlData {
    fn encode<W: Write>(&self, e: &mut Encoder<W>, _: &mut C) -> Result<(), encode::Error<W::Error>> {
        e.bytes(&self.0)?;
        Ok(())
    }
}

impl<'b, C> Decode<'b, C> for HostControlData {
    fn decode(d: &mut Decoder<'b>, _: &mut C) -> Result<Self, decode::Error> {
        let at = d.position();
        let b = d.bytes()?;
        let v = heapless::Vec::from_slice(b).map_err(|_| decode::Error::message("data over 255 bytes").at(at))?;
        Ok(Self(v))
    }
}

/// The reply to [`HostControl`].
#[derive(Clone, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct HostControlReply {
    /// Not set after decoding: a result that this host does not know.
    #[n(0)]
    #[cbor(decode_with = "lenient")]
    pub result: Option<HostControlResult>,
    /// When the transfer ended, in ms since the boot (the record's clock).
    #[n(1)]
    pub time_ms: u32,
    /// The IN data stage's bytes. Not set: an OUT transfer, or no data.
    #[n(2)]
    pub data: Option<HostControlData>,
}
