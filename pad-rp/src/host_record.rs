//! The host port's pure part (M6, 2026-11-06; hard parts §9.1): the
//! record of what the pad saw on its USB host port since the boot, as the
//! channel's `HostPortReply` (`padctl host`); the retry policy of an
//! enumeration ([`Tries`]); the input endpoint of a configuration
//! descriptor ([`input_endpoint`]); the send's OUT endpoint
//! ([`output_endpoint`]), its tries ([`send_tries`]) and its hand-off
//! between the config service and the host task ([`SendBox`]); the same
//! hand-off for a control transfer ([`ControlBox`]).
//!
//! Pure: no hardware types, so the host tests check the descriptor walks,
//! the retries and the counts. The host task (`host_port.rs`, core 1)
//! calls [`Record::attach`]; then [`Record::enumerated`], or
//! [`Record::failed`] and [`Record::retry`] for each try; then
//! [`Record::polling`] and [`Record::report`] for each input report, and
//! [`Record::sent`] for each send and [`Record::controlled`] for each
//! control transfer; then [`Record::detach`]. The frame
//! clock's numbers come with [`Record::tick`] and [`Record::late`]. The
//! times are in ms since the boot: the log of the last events has them.

use padii_proto::host::{
    HostControl, HostControlReply, HostControlResult, HostEvent, HostEventKind, HostFailure, HostInterface,
    HostPortReply, HostReport, HostSendReply, HostSendResult, HostSpeed, MAX_HOST_CONTROL_IN, MAX_HOST_CONTROL_OUT,
    MAX_HOST_INTERFACES, MAX_HOST_REPORT, MAX_LATE_PLACES,
};
use padii_proto::list::List;

/// `bDescriptorType` of a configuration descriptor (USB 2.0 §9.4, table
/// 9-5).
pub const CONFIGURATION: u8 = 2;
/// `bDescriptorType` of an interface descriptor.
pub const INTERFACE: u8 = 4;
/// `bDescriptorType` of an endpoint descriptor.
pub const ENDPOINT: u8 = 5;
/// The length of an endpoint descriptor (USB 2.0 §9.6.6).
const ENDPOINT_LEN: usize = 7;
/// The length of a configuration and of an interface descriptor
/// (USB 2.0 §9.6.3, §9.6.5).
const DESCRIPTOR_LEN: usize = 9;

/// The fields of a device descriptor that the record keeps (USB 2.0
/// §9.6.1), from its 18 bytes ([`Device::parse`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Device {
    pub bcd_usb: u16,
    pub class: u8,
    pub subclass: u8,
    pub protocol: u8,
    pub max_packet0: u8,
    pub vid: u16,
    pub pid: u16,
}

impl Device {
    /// The fields of a device descriptor's 18 bytes; `None` when the
    /// bytes are not one (a short length or another type).
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let d: &[u8; 18] = bytes.get(..18)?.try_into().ok()?;
        if usize::from(d[0]) < 18 || d[1] != 1 {
            return None;
        }
        Some(Self {
            bcd_usb: u16::from_le_bytes([d[2], d[3]]),
            class: d[4],
            subclass: d[5],
            protocol: d[6],
            max_packet0: d[7],
            vid: u16::from_le_bytes([d[8], d[9]]),
            pid: u16::from_le_bytes([d[10], d[11]]),
        })
    }
}

/// `bMaxPacketSize0` of the first read's reply (USB 2.0 §9.6.1: byte 7 of
/// the device descriptor; 8, 16, 32 or 64), or `None` when the reply is
/// not the start of a device descriptor: less than 8 bytes, or another
/// type.
pub fn first_descriptor(bytes: &[u8]) -> Option<u8> {
    let d = bytes.get(..8)?;
    if d[1] != 1 || usize::from(d[0]) < 18 {
        return None;
    }
    matches!(d[7], 8 | 16 | 32 | 64).then_some(d[7])
}

/// What a configuration descriptor says: `wTotalLength` and the
/// interfaces of alternate setting 0, the first [`MAX_HOST_INTERFACES`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Config {
    pub total_len: u16,
    pub interfaces: List<HostInterface, MAX_HOST_INTERFACES>,
}

/// Reads a whole configuration descriptor and the descriptors after it
/// (USB 2.0 §9.4.3): `bytes` is what the device sent, `wTotalLength`
/// bytes. Each descriptor's `bLength` must be 2 or more and end inside
/// `wTotalLength`; the first must be a configuration descriptor.
pub fn parse_config(bytes: &[u8]) -> Result<Config, HostFailure> {
    let head = bytes.get(..DESCRIPTOR_LEN).ok_or(HostFailure::BadDescriptor)?;
    if usize::from(head[0]) < DESCRIPTOR_LEN || head[1] != CONFIGURATION {
        return Err(HostFailure::BadDescriptor);
    }
    let total_len = u16::from_le_bytes([head[2], head[3]]);
    let all = bytes.get(..usize::from(total_len)).ok_or(HostFailure::BadDescriptor)?;
    let mut interfaces = List::new();
    let mut at = 0;
    while at < all.len() {
        let rest = &all[at..];
        let len = usize::from(rest[0]);
        if len < 2 || len > rest.len() {
            return Err(HostFailure::BadDescriptor);
        }
        let d = &rest[..len];
        if d[1] == INTERFACE {
            if len < DESCRIPTOR_LEN {
                return Err(HostFailure::BadDescriptor);
            }
            // Alternate setting 0 only: the others repeat the number.
            if d[3] == 0 && !interfaces.is_full() {
                let i = HostInterface { number: d[2], class: d[5], subclass: d[6], protocol: d[7] };
                // Not full: checked above.
                let _ = interfaces.push(i);
            }
        }
        at += len;
    }
    Ok(Config { total_len, interfaces })
}

/// An interrupt endpoint (USB 2.0 §9.6.6) of an interface at alternate
/// setting 0: the IN endpoint whose input reports the pad reads, or the
/// OUT endpoint where a send goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Endpoint {
    /// `bInterfaceNumber` of its interface.
    pub interface: u8,
    /// `bEndpointAddress`: bit 7 set for IN, clear for OUT.
    pub address: u8,
    /// `wMaxPacketSize`, bits 10..0.
    pub max_packet: u16,
    /// `bInterval`: the polling interval in frames (1 ms at low and full
    /// speed).
    pub interval: u8,
}

/// Whether the pad reads an interface's input reports: HID (class 3, any
/// subclass) or the Xbox 360 controller's input interface (vendor class,
/// subclass 0x5D, protocol 0x01).
pub const fn reads_reports(class: u8, subclass: u8, protocol: u8) -> bool {
    class == 3 || (class == 0xFF && subclass == 0x5D && protocol == 0x01)
}

/// The first interrupt IN endpoint of the first interface that
/// [`reads_reports`] says yes to, in the descriptor's order. `bytes` as
/// [`parse_config`] takes them; `None` for a descriptor that does not
/// parse, or no such endpoint.
pub fn input_endpoint(bytes: &[u8]) -> Option<Endpoint> {
    first_interrupt(bytes, true, |d| reads_reports(d[5], d[6], d[7]))
}

/// The first interrupt OUT endpoint (USB 2.0 §9.6.6: bit 7 of
/// `bEndpointAddress` clear) of interface `interface` at alternate setting
/// 0: where a send goes (2026-11-07). `bytes` as [`parse_config`] takes
/// them; `None` for a descriptor that does not parse, or no such endpoint.
pub fn output_endpoint(bytes: &[u8], interface: u8) -> Option<Endpoint> {
    first_interrupt(bytes, false, |d| d[2] == interface)
}

/// The first interrupt endpoint in the direction `input` of the first
/// interface at alternate setting 0 that `take` says yes to (it gets the
/// interface descriptor, 9 bytes or more).
fn first_interrupt(bytes: &[u8], input: bool, take: impl Fn(&[u8]) -> bool) -> Option<Endpoint> {
    let total = usize::from(parse_config(bytes).ok()?.total_len);
    let all = bytes.get(..total)?;
    // The interface that the endpoints after it belong to, if `take` says
    // yes to it and it is at alternate setting 0.
    let mut current: Option<u8> = None;
    let mut at = 0;
    while let Some(d) = all.get(at..).and_then(|rest| rest.get(..usize::from(*rest.first()?))) {
        // `parse_config` checked each length: 2 or more, inside the total;
        // 9 or more for an interface descriptor.
        at += d.len();
        match d[1] {
            INTERFACE => {
                current = (d[3] == 0 && take(d)).then_some(d[2]);
            }
            ENDPOINT if d.len() >= ENDPOINT_LEN => {
                let Some(interface) = current else { continue };
                // bit 7: IN; bits 1..0 of bmAttributes: 3 is interrupt.
                if (d[2] & 0x80 != 0) == input && d[3] & 0x03 == 3 {
                    let max_packet = u16::from_le_bytes([d[4], d[5]]) & 0x07FF;
                    return Some(Endpoint { interface, address: d[2], max_packet, interval: d[6] });
                }
            }
            _ => {}
        }
    }
    None
}

/// The frame interrupt comes this many µs before the frame's time, and
/// waits for it in a busy loop: room for the interrupt's entry. 2026-11-12
/// (host-port gate 2): was 30 µs, for the XIP cache misses of an
/// interrupt in the flash. The interrupt and the frame start run from RAM
/// now (design §10.3.5): the entry takes some cycles, and the busy loop
/// took 30 µs of core 1 in each 1 ms (and of an LED frame that it
/// interrupts). A late entry (a critical section of core 1) only makes
/// that SOF a few µs late.
pub const LEAD_US: u32 = 10;
/// A transfer holds the bus at the frame's time: the interrupt looks again
/// after this many µs, at most [`MAX_RETRIES`] times for one frame …
///
/// The step 2 rule looked again after 5 µs. That is about the time of the
/// interrupt's own run, so the alarm was often in the past at once, and
/// the transfer that held the bus got almost no time to release it
/// (§10.3.1, "The core 1 stall"). 20 µs leaves the transfer about three
/// quarters of the core.
pub const RETRY_US: u32 = 20;
/// The most looks for one frame while a transfer holds the bus.
pub const MAX_RETRIES: u8 = 4;
/// … and only until this many µs after the frame's time. Then the
/// transfer starts the frame: before its next transaction, or when it
/// releases the bus (the patched driver).
pub const GIVE_UP_US: u32 = 50;
/// A frame: 1 ms at low and full speed (USB 2.0 §8.4.3.1).
pub const FRAME_US: u32 = 1000;

/// The frame interrupt's next alarm.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FrameAlarm {
    /// When, in µs of the timer's low word (wrapping). Always after the
    /// `now` of [`frame_alarm`].
    pub at: u32,
    /// The looks at this frame so far, for the next call.
    pub retries: u8,
}

/// When the frame interrupt comes next. `now`: the time now, in µs of the
/// timer's low word (wrapping); `next_frame`: the time of the next frame
/// start, after the interrupt's step; `held`: a transfer held the bus, so
/// the step did nothing; `retries`: [`FrameAlarm::retries`] of the last
/// call.
///
/// The alarm is always after `now`: a look again [`RETRY_US`] later, or
/// [`LEAD_US`] before the first frame start on the grid whose alarm time is
/// still ahead. The step 2 rule gave `next_frame` + 970 µs after a give-up. When
/// the interrupt itself came at that time and the bus was still held, the
/// same alarm was in the past again, for ever: the interrupt ran with no
/// end, and the transfer that held the bus never ran again.
pub const fn frame_alarm(now: u32, next_frame: u32, held: bool, retries: u8) -> FrameAlarm {
    // The wrapping difference as a signed number: the frames are 1 ms
    // apart, far from the 35 minutes where the sign would turn.
    let until = next_frame.wrapping_sub(now) as i32;
    if held && until <= LEAD_US as i32 && until > -(GIVE_UP_US as i32) && retries < MAX_RETRIES {
        return FrameAlarm { at: now.wrapping_add(RETRY_US), retries: retries + 1 };
    }
    let mut at = next_frame.wrapping_sub(LEAD_US);
    // How far the alarm time of `next_frame` is behind `now`. 0 or more: it
    // is not ahead, so take the first frame on the grid whose alarm time is.
    let behind = now.wrapping_sub(at) as i32;
    if behind >= 0 {
        // `behind` is not negative here.
        let frames = behind as u32 / FRAME_US + 1;
        at = at.wrapping_add(frames.wrapping_mul(FRAME_US));
    }
    FrameAlarm { at, retries: 0 }
}

/// The wait after a poll of the input endpoint, in µs: its `bInterval`
/// (USB 2.0 §9.6.6: in frames at low and full speed), and one frame for a
/// `bInterval` of 0. The same after a report, a NAK and no answer. So a
/// device that NAKs for ever costs one transaction each `bInterval`.
pub const fn poll_wait_us(interval: u8) -> u32 {
    let frames = if interval == 0 { 1 } else { interval as u32 };
    frames * FRAME_US
}

/// The tries of one attach's enumeration (the first and the retries).
/// 2026-11-09: was 4. A genuine Pro Controller failed its plug-in for
/// seconds at times; the tries now cover about 6 s.
pub const MAX_TRIES: u8 = 6;
/// The wait before the first retry; it doubles for each next retry, up to
/// [`MAX_BACK_OFF_MS`].
pub const FIRST_BACK_OFF_MS: u64 = 250;
/// The longest wait before a retry (2026-11-09).
pub const MAX_BACK_OFF_MS: u64 = 2000;
/// The wait before each retry of a device that does not answer, after
/// [`MAX_TRIES`] (2026-11-12): a Pro Controller that sleeps on USB
/// answers only after a button press, so the tries go on at this pace
/// while it is attached.
pub const ASLEEP_RETRY_MS: u64 = 2000;

/// What the host task does after a failed enumeration try.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Next {
    /// Wait `after_ms`, reset the bus, then try again.
    Retry { after_ms: u64 },
    /// No more tries: wait for the detach.
    GiveUp,
}

/// The retry policy of one attach (finding 3 of the host port round,
/// 2026-11-07): at most [`MAX_TRIES`] tries, each retry after a back-off
/// that doubles from [`FIRST_BACK_OFF_MS`] up to [`MAX_BACK_OFF_MS`] (250,
/// 500, 1000, 2000, 2000 ms) and a bus reset. A failure that a retry cannot fix gives up at once.
/// A timeout does not give up (2026-11-12, the sleeping Pro Controller):
/// after [`MAX_TRIES`], a timeout gets a retry each [`ASLEEP_RETRY_MS`]
/// while the device stays attached.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Tries {
    failed: u8,
}

impl Tries {
    /// A new attach: no try failed yet.
    pub const fn new() -> Self {
        Self { failed: 0 }
    }

    /// A try failed with `failure`: what comes next.
    pub fn failed(&mut self, failure: HostFailure) -> Next {
        self.failed = self.failed.saturating_add(1);
        let retry = match failure {
            // A slow or busy device, a bad transfer, or a device that
            // changed its mode while it enumerated (the 8BitDo stalls).
            HostFailure::Timeout | HostFailure::Stall | HostFailure::BadPacket | HostFailure::BadDescriptor => true,
            HostFailure::Other => true,
            // Gone: its detach comes. Too large and no pipe are the
            // pad's limits: the same again.
            HostFailure::Disconnected | HostFailure::TooLarge | HostFailure::NoPipe => false,
        };
        if !retry {
            return Next::GiveUp;
        }
        if self.failed >= MAX_TRIES {
            return match failure {
                HostFailure::Timeout => Next::Retry { after_ms: ASLEEP_RETRY_MS },
                HostFailure::Stall
                | HostFailure::BadPacket
                | HostFailure::BadDescriptor
                | HostFailure::Other
                | HostFailure::Disconnected
                | HostFailure::TooLarge
                | HostFailure::NoPipe => Next::GiveUp,
            };
        }
        let after_ms = FIRST_BACK_OFF_MS.saturating_mul(1 << (self.failed - 1).min(8)).min(MAX_BACK_OFF_MS);
        Next::Retry { after_ms }
    }
}

/// The send's time window (2026-11-07): the tries after a NAK (or no
/// answer, or a bad handshake) end after about this many µs. Then the
/// result is `nak-timeout`, `no-answer` or `bad-handshake` ([`SendTally`]).
pub const SEND_WINDOW_US: u32 = 100_000;

/// The tries of one send on an OUT endpoint with this `bInterval`: one
/// each [`poll_wait_us`] (at most one transaction each `bInterval`, USB
/// 2.0 §5.7.4), for about [`SEND_WINDOW_US`]. At least one.
pub const fn send_tries(interval: u8) -> u32 {
    let n = SEND_WINDOW_US / poll_wait_us(interval);
    if n == 0 { 1 } else { n }
}

/// The answer of one send try that the device did not take (2026-11-07,
/// the long-packet fix). An ACK ends the send; a STALL fails it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TryAnswer {
    /// A NAK: the device is busy.
    Nak,
    /// No handshake came back.
    NoAnswer,
    /// A packet that is not a handshake: its PID byte (0: none).
    Bad(u8),
}

/// The tries of one send that the device did not take, by their answer
/// (2026-11-07, the long-packet fix). The last answer picks the result
/// when the tries end: `nak-timeout`, `no-answer` or `bad-handshake`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SendTally {
    naks: u16,
    no_answers: u16,
    bad_handshakes: u16,
    bad_pid: Option<u8>,
    last: Option<TryAnswer>,
}

impl SendTally {
    pub const fn new() -> Self {
        Self { naks: 0, no_answers: 0, bad_handshakes: 0, bad_pid: None, last: None }
    }

    /// One more try that the device did not take.
    pub fn add(&mut self, a: TryAnswer) {
        match a {
            TryAnswer::Nak => self.naks = self.naks.saturating_add(1),
            TryAnswer::NoAnswer => self.no_answers = self.no_answers.saturating_add(1),
            TryAnswer::Bad(pid) => {
                self.bad_handshakes = self.bad_handshakes.saturating_add(1);
                self.bad_pid = Some(pid);
            }
        }
        self.last = Some(a);
    }

    /// The tries so far that the device did not take.
    pub fn tries(&self) -> u32 {
        u32::from(self.naks) + u32::from(self.no_answers) + u32::from(self.bad_handshakes)
    }

    /// The result when the tries end with no ACK: from the last answer.
    pub fn timeout(&self) -> HostSendResult {
        match self.last {
            Some(TryAnswer::Nak) | None => HostSendResult::NakTimeout,
            Some(TryAnswer::NoAnswer) => HostSendResult::NoAnswer,
            Some(TryAnswer::Bad(_)) => HostSendResult::BadHandshake,
        }
    }

    /// The reply with `result` at `time_ms`, with the counts.
    pub fn reply(&self, result: HostSendResult, time_ms: u32) -> HostSendReply {
        HostSendReply {
            result: Some(result),
            time_ms,
            naks: self.naks,
            no_answers: self.no_answers,
            bad_handshakes: self.bad_handshakes,
            bad_pid: self.bad_pid,
        }
    }
}

/// Where a send is between the config service and the host task.
#[derive(Clone, PartialEq, Eq, Debug)]
enum SendState {
    /// No send.
    Idle,
    /// The config service gave these bytes; the host task did not take
    /// them yet.
    Queued(HostReport),
    /// The host task sends them now.
    Sending,
    /// The send ended; the config service did not collect the reply yet.
    Done(HostSendReply),
}

/// The hand-off of one send (2026-11-07): the config service gives the
/// bytes ([`SendBox::submit`]) and waits for the reply
/// ([`SendBox::collect`]); the host task takes them ([`SendBox::take`])
/// between two polls and gives the reply ([`SendBox::finish`]). Both on
/// core 1. Each accepted send gets a reply: when the polls stop,
/// [`SendBox::close`] ends a send that is not done.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SendBox {
    state: SendState,
    /// `None`: no device that the host task polls. `Some(None)`: a device
    /// with no OUT endpoint. `Some(Some(n))`: the OUT endpoint's
    /// `wMaxPacketSize`.
    out: Option<Option<u16>>,
}

impl Default for SendBox {
    fn default() -> Self {
        Self::new()
    }
}

impl SendBox {
    pub const fn new() -> Self {
        Self { state: SendState::Idle, out: None }
    }

    /// The host task polls a device now; `out_max_packet` is its OUT
    /// endpoint's `wMaxPacketSize`, if it has one.
    pub fn open(&mut self, out_max_packet: Option<u16>) {
        self.out = Some(out_max_packet);
    }

    /// The polls stopped at `time_ms`: no more sends. A send that the host
    /// task did not take gets `no-device`; one that it was sending (a
    /// detach in the middle) gets `failed`.
    pub fn close(&mut self, time_ms: u32) {
        self.out = None;
        let result = match self.state {
            SendState::Queued(_) => HostSendResult::NoDevice,
            SendState::Sending => HostSendResult::Failed,
            SendState::Idle | SendState::Done(_) => return,
        };
        self.state = SendState::Done(SendTally::new().reply(result, time_ms));
    }

    /// The config service gives `bytes` at `time_ms`. `Err`: the reply at
    /// once, with nothing sent.
    pub fn submit(&mut self, bytes: &[u8], time_ms: u32) -> Result<(), HostSendReply> {
        let refuse = |r| Err(SendTally::new().reply(r, time_ms));
        let max = match self.out {
            None => return refuse(HostSendResult::NoDevice),
            Some(None) => return refuse(HostSendResult::NoOutEndpoint),
            Some(Some(n)) => usize::from(n).min(MAX_HOST_REPORT),
        };
        if bytes.len() > max {
            return refuse(HostSendResult::TooLarge);
        }
        match self.state {
            SendState::Queued(_) | SendState::Sending => return refuse(HostSendResult::Busy),
            // A reply that no one collected: the new send replaces it.
            SendState::Idle | SendState::Done(_) => {}
        }
        self.state = SendState::Queued(HostReport::from_slice(bytes));
        Ok(())
    }

    /// The host task takes the queued bytes, if any.
    pub fn take(&mut self) -> Option<HostReport> {
        if !matches!(self.state, SendState::Queued(_)) {
            return None;
        }
        match core::mem::replace(&mut self.state, SendState::Sending) {
            SendState::Queued(bytes) => Some(bytes),
            // Not reached: the state was `Queued` above.
            SendState::Idle | SendState::Sending | SendState::Done(_) => None,
        }
    }

    /// The host task ends the send that it took.
    pub fn finish(&mut self, reply: HostSendReply) {
        if self.state == SendState::Sending {
            self.state = SendState::Done(reply);
        }
    }

    /// The config service collects the reply, if the send ended.
    pub fn collect(&mut self) -> Option<HostSendReply> {
        let SendState::Done(r) = self.state else { return None };
        self.state = SendState::Idle;
        Some(r)
    }
}

/// A control transfer that the config service gave (2026-11-07): the
/// SETUP packet and the OUT data stage.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ControlRequest {
    /// The 8 bytes of the SETUP packet (USB 2.0 §9.3).
    pub setup: [u8; 8],
    /// The OUT data stage; empty for an IN.
    pub data: HostReport,
}

impl ControlRequest {
    /// An IN transfer: bit 7 of `bmRequestType`.
    pub const fn is_in(&self) -> bool {
        self.setup[0] & 0x80 != 0
    }

    /// `wValue`, for the record's log.
    pub const fn value(&self) -> u16 {
        u16::from_le_bytes([self.setup[2], self.setup[3]])
    }

    /// `wLength`.
    pub const fn length(&self) -> u16 {
        u16::from_le_bytes([self.setup[6], self.setup[7]])
    }
}

/// Where a control transfer is between the config service and the host
/// task.
#[derive(Clone, PartialEq, Eq, Debug)]
enum ControlState {
    Idle,
    Queued(ControlRequest),
    Running,
    Done(HostControlReply),
}

/// The hand-off of one control transfer (2026-11-07), as [`SendBox`]:
/// the config service gives it ([`ControlBox::submit`]) and collects the
/// reply ([`ControlBox::collect`]); the host task takes it between two
/// polls ([`ControlBox::take`]) and ends it ([`ControlBox::finish`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ControlBox {
    state: ControlState,
    /// The host task polls a device now.
    open: bool,
}

impl Default for ControlBox {
    fn default() -> Self {
        Self::new()
    }
}

/// The reply with `result` at `time_ms`, with no data.
pub const fn control_reply(result: HostControlResult, time_ms: u32) -> HostControlReply {
    HostControlReply { result: Some(result), time_ms, data: None }
}

impl ControlBox {
    pub const fn new() -> Self {
        Self { state: ControlState::Idle, open: false }
    }

    /// The host task polls a device now: control transfers go to it.
    pub fn open(&mut self) {
        self.open = true;
    }

    /// The polls stopped at `time_ms`. A transfer that the host task did
    /// not take gets `no-device`; one that it was running gets `failed`.
    pub fn close(&mut self, time_ms: u32) {
        self.open = false;
        let result = match self.state {
            ControlState::Queued(_) => HostControlResult::NoDevice,
            ControlState::Running => HostControlResult::Failed,
            ControlState::Idle | ControlState::Done(_) => return,
        };
        self.state = ControlState::Done(control_reply(result, time_ms));
    }

    /// The config service gives `c` at `time_ms`. `Some`: the reply at
    /// once, with nothing on the bus. (Not a `Result`: the reply is large.)
    pub fn submit(&mut self, c: &HostControl<'_>, time_ms: u32) -> Option<HostControlReply> {
        let refuse = |r| Some(control_reply(r, time_ms));
        let fits = if c.is_in() {
            c.data.is_empty() && usize::from(c.length) <= MAX_HOST_CONTROL_IN
        } else {
            c.data.len() <= MAX_HOST_CONTROL_OUT && c.data.len() == usize::from(c.length)
        };
        if !fits {
            return refuse(HostControlResult::BadRequest);
        }
        if !self.open {
            return refuse(HostControlResult::NoDevice);
        }
        match self.state {
            ControlState::Queued(_) | ControlState::Running => return refuse(HostControlResult::Busy),
            // A reply that no one collected: the new transfer replaces it.
            ControlState::Idle | ControlState::Done(_) => {}
        }
        self.state = ControlState::Queued(ControlRequest { setup: c.setup(), data: HostReport::from_slice(c.data) });
        None
    }

    /// The host task takes the queued transfer, if any.
    pub fn take(&mut self) -> Option<ControlRequest> {
        if !matches!(self.state, ControlState::Queued(_)) {
            return None;
        }
        match core::mem::replace(&mut self.state, ControlState::Running) {
            ControlState::Queued(c) => Some(c),
            // Not reached: the state was `Queued` above.
            ControlState::Idle | ControlState::Running | ControlState::Done(_) => None,
        }
    }

    /// The host task ends the transfer that it took.
    pub fn finish(&mut self, reply: HostControlReply) {
        if self.state == ControlState::Running {
            self.state = ControlState::Done(reply);
        }
    }

    /// The config service collects the reply, if the transfer ended.
    pub fn collect(&mut self) -> Option<HostControlReply> {
        if !matches!(self.state, ControlState::Done(_)) {
            return None;
        }
        match core::mem::replace(&mut self.state, ControlState::Idle) {
            ControlState::Done(r) => Some(r),
            // Not reached: the state was `Done` above.
            ControlState::Idle | ControlState::Queued(_) | ControlState::Running => None,
        }
    }
}

/// The record: the reply, kept up to date.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Record {
    reply: HostPortReply,
}

impl Default for Record {
    fn default() -> Self {
        Self::new()
    }
}

impl Record {
    /// No device since the boot.
    pub const fn new() -> Self {
        Self { reply: HostPortReply::new() }
    }

    /// A new event: it goes last into the log, and the oldest goes when
    /// the log is full.
    fn log(&mut self, event: HostEvent) {
        let r = &mut self.reply;
        r.events = r.events.wrapping_add(1);
        if r.log.0.is_full() {
            r.log.0.remove(0);
        }
        // Not full: the oldest went above.
        let _ = r.log.0.push(event);
    }

    /// A device came at `time_ms`: a new last device, with its speed only
    /// so far.
    pub fn attach(&mut self, speed: HostSpeed, time_ms: u32) {
        let r = &mut self.reply;
        r.attaches = r.attaches.saturating_add(1);
        *r = HostPortReply {
            attached: true,
            speed: Some(speed),
            interfaces: List::new(),
            vid: None,
            pid: None,
            class: None,
            subclass: None,
            protocol: None,
            bcd_usb: None,
            max_packet0: None,
            config_len: None,
            report_interface: None,
            report_endpoint: None,
            reports: 0,
            last_report: None,
            out_endpoint: None,
            last_report_ms: None,
            ..r.clone()
        };
        self.log(HostEvent { kind: Some(HostEventKind::Attach), time_ms, ..HostEvent::default() });
    }

    /// A retry of the attached device's enumeration: after a bus reset.
    pub fn retry(&mut self) {
        let r = &mut self.reply;
        r.retries = r.retries.saturating_add(1);
    }

    /// The pad reads the input reports of `endpoint` now; a send goes to
    /// `out`, the same interface's OUT endpoint, if it has one.
    pub fn polling(&mut self, endpoint: &Endpoint, out: Option<&Endpoint>) {
        self.reply.report_interface = Some(endpoint.interface);
        self.reply.report_endpoint = Some(endpoint.address);
        self.reply.out_endpoint = out.map(|o| o.address);
    }

    /// An input report from the device (its first 64 bytes) at `time_ms`.
    /// The first after the attach goes into the log.
    pub fn report(&mut self, bytes: &[u8], time_ms: u32) {
        let r = &mut self.reply;
        let first = r.reports == 0;
        r.reports = r.reports.saturating_add(1);
        r.last_report = Some(HostReport::from_slice(bytes));
        r.last_report_ms = Some(time_ms);
        if first {
            self.log(HostEvent { kind: Some(HostEventKind::FirstReport), time_ms, ..HostEvent::default() });
        }
    }

    /// A send went on the bus: its result and time go into the log. A
    /// refused send (no device, busy, too large) does not come here.
    pub fn sent(&mut self, reply: &HostSendReply) {
        let r = &mut self.reply;
        r.sends = r.sends.saturating_add(1);
        let kind = Some(HostEventKind::Send);
        self.log(HostEvent { kind, time_ms: reply.time_ms, result: reply.result, ..HostEvent::default() });
    }

    /// A control transfer with `wValue` `value` went on the bus: its
    /// result and time go into the log (2026-11-07). A refused one does
    /// not come here.
    pub fn controlled(&mut self, reply: &HostControlReply, value: u16) {
        let kind = Some(HostEventKind::Control);
        let (time_ms, control) = (reply.time_ms, reply.result);
        self.log(HostEvent { kind, time_ms, control, value: Some(value), ..HostEvent::default() });
    }

    /// The polls of the input endpoint stopped with `failure`. Not an
    /// enumeration failure: the counts stay.
    pub fn poll_failed(&mut self, failure: HostFailure) {
        self.reply.last_failure = Some(failure);
    }

    /// The enumeration of the attached device worked: its device
    /// descriptor's fields and its configuration descriptor (all
    /// `wTotalLength` bytes). A configuration descriptor that does not
    /// parse counts as a failure, with the device's fields kept.
    pub fn enumerated(&mut self, device: &Device, config: &[u8], time_ms: u32) -> Result<(), HostFailure> {
        let r = &mut self.reply;
        r.vid = Some(device.vid);
        r.pid = Some(device.pid);
        r.class = Some(device.class);
        r.subclass = Some(device.subclass);
        r.protocol = Some(device.protocol);
        r.bcd_usb = Some(device.bcd_usb);
        r.max_packet0 = Some(device.max_packet0);
        match parse_config(config) {
            Ok(c) => {
                r.config_len = Some(c.total_len);
                r.interfaces = c.interfaces;
                r.enumerated = r.enumerated.saturating_add(1);
                self.log(HostEvent {
                    kind: Some(HostEventKind::Enumerated),
                    time_ms,
                    vid: Some(device.vid),
                    pid: Some(device.pid),
                    ..HostEvent::default()
                });
                Ok(())
            }
            Err(f) => {
                self.failed(f);
                Err(f)
            }
        }
    }

    /// The enumeration of the attached device failed.
    pub fn failed(&mut self, failure: HostFailure) {
        let r = &mut self.reply;
        r.failures = r.failures.saturating_add(1);
        r.last_failure = Some(failure);
    }

    /// The device went away at `time_ms`. Its fields stay until the next
    /// attach.
    pub fn detach(&mut self, time_ms: u32) {
        let r = &mut self.reply;
        if r.attached {
            r.attached = false;
            r.detaches = r.detaches.saturating_add(1);
            let (vid, pid) = (r.vid, r.pid);
            self.log(HostEvent { kind: Some(HostEventKind::Detach), time_ms, vid, pid, ..HostEvent::default() });
        }
    }

    /// The longest time in µs between two frame starts in a span of the
    /// frame clock.
    pub fn tick(&mut self, gap_us: u32) {
        let r = &mut self.reply;
        r.longest_gap_us = Some(r.longest_gap_us.map_or(gap_us, |m| m.max(gap_us)));
    }

    /// A delay of the tasks on the host port's core: `wait_us` between two
    /// runs of the 1 ms task, and the tasks' place markers then. Kept if it
    /// is the longest since the boot.
    pub fn late(&mut self, wait_us: u32, places: &[u32; MAX_LATE_PLACES]) {
        let r = &mut self.reply;
        if r.longest_wait_us.is_some_and(|m| m >= wait_us) {
            return;
        }
        r.longest_wait_us = Some(wait_us);
        r.late_places = List::from_slice(places);
    }

    pub fn reply(&self) -> &HostPortReply {
        &self.reply
    }
}
