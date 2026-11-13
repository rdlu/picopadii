//! The Switch Pro host (M6 part 3, 2026-11-07): the pad as a Switch
//! toward a real controller on its USB host port. This module is the
//! handshake and the stream as a pure state machine, as [`super::SwitchPro`]
//! is for the device side. It has no USB calls and no clock: the caller
//! gives the time (ms) to each call, does what [`Host::next`] asks (a
//! string read on EP0, or an OUT report), and gives each input report to
//! [`Host::input`].
//!
//! # The handshake ([`STEPS`])
//!
//! The order and the times of a Switch 1 (2026-11-11, the capture round,
//! stage 1: the log of a Switch 1 that connects to a Switch Pro device
//! side). Before 2026-11-11 the order was the one of the Linux driver
//! `hid-nintendo`: the 8BitDo Ultimate answered it and never streamed,
//! and the USB Adapter 2 left at the enumeration or did not answer
//! `80 02`.
//!
//! 1. Read strings 1, 2 and 3 (`wLength` 0x40). The Switch reads them
//!    right after the configuration; the 8BitDo receivers hold their
//!    replies until the host reads string 3 (the serial number).
//! 2. A pause of about 1.5 s. Then `00 00` twice, `80 05`, `00 00`,
//!    `80 01` (the status reply `81 01` gives the MAC), `80 02` (needed).
//!    No `80 03` and no second `80 02`.
//! 3. The subcommands, about 16 ms apart: `03 30` (needed), the USB
//!    command `80 04`, `48 00`, `02` (needed), `08 00`, the SPI reads
//!    `0x6000` and `0x6050`, `01 04` (the console's pairing data), `03 30`
//!    again, `04`, the SPI reads `0x6080`, `0x6098`, `0x8010`, `0x603D`
//!    and `0x6020`, then `40 01`.
//! 4. A pause of about 0.6 s, then `48 01`, `21 21`, one rumble report
//!    `0x10`, and `30 01` (player light 1).
//! 5. The controller is ready at the end of the handshake, when a full
//!    report `0x30` came in the last [`STREAM_MS`]; else the host waits
//!    for one ([`Phase::WaitStream`]).
//!
//! Each step has the bytes of the capture: the length of the report
//! (2, 49 or 10 bytes), the rumble bytes 2 to 9 of a subcommand, the
//! 4-bit counter (it jumps from 0 to 6 after the first `03 30`; the
//! capture does not show why) and the time from the step before
//! ([`Step::gap_ms`]). In the stage 1 capture the Switch kept sending
//! `21 21`, because the S16's device side answered it with zeros (since
//! 2026-11-11 a provisional reply, `MCU_CONFIG_REPLY`); the host sends
//! it once and needs no reply.
//!
//! Each step waits for its reply with a timeout. A step with no reply is
//! sent again ([`Step::tries`] at most); then an optional step is skipped
//! and a needed step stops the handshake. A reply that no step waits for
//! (an unprompted `81 01` at the attach of a genuine Pro Controller, an
//! `81 02` after `80 04`) changes nothing; a status reply gives the MAC
//! at any time.
//!
//! A stopped handshake starts again after [`BACK_OFF_MS`], at most
//! [`MAX_ATTEMPTS`] times for one attach. A new attach makes a new
//! [`Host`].
//!
//! # A device that does not answer yet ([`Phase::Waiting`], 2026-11-12)
//!
//! The 8BitDo USB Adapter 2 with no linked controller answers the
//! enumeration and sends `81 01`, but takes no OUT report (each try gets
//! a NAK) until a controller links; then it detaches and attaches again.
//! A Switch 1 does not reset it: it sends each first command once and
//! waits (the stage 2 capture, T8: 19 s with no new report from the
//! Switch). So in the first commands (up to `80 02`, [`FIRST_COMMANDS`])
//! the host does not stop:
//!
//! - an OUT report that the device did not take ([`Host::sent`] with
//!   `false`), or a needed step with no reply after its tries, puts the
//!   host in [`Phase::Waiting`] at that step;
//! - each [`WAIT_RETRY_MS`] the step goes again, one try; any report of
//!   the device makes the next try go at once, and the step's reply ends
//!   the wait;
//! - there is no attempt limit: the wait ends with the device's answer or
//!   with its detach (a new attach makes a new [`Host`]).
//!
//! # The stream
//!
//! Each full report is decoded ([`super::decode::full`]); the sticks get
//! the controller's SPI stick calibration when it is valid, else
//! [`DEFAULT_STICK_CAL`]. While streaming, the host sends report `0x10`
//! with the rumble each [`RUMBLE_PERIOD_MS`] (the Switch sends one each
//! 64 ms), and at once when the rumble changes.

use super::decode::{self, DEFAULT_STICK_CAL, Full, StickCal};
use super::{NEUTRAL_RUMBLE, REPORT_LEN, input, output, subcmd, usb_cmd};

/// The string that the 8BitDo receivers wait for: the serial number.
pub const SERIAL_STRING: u8 = 3;
/// The `wLength` of the string reads (the capture).
pub const STRING_LEN: u16 = 0x40;
/// The wait for a reply to a USB command or a subcommand, for each try.
pub const REPLY_MS: u32 = 200;
/// The wait for the first full report after the last step.
pub const STREAM_MS: u32 = 1000;
/// The handshakes of one attach: the first and the restarts.
pub const MAX_ATTEMPTS: u8 = 3;
/// The wait before a stopped handshake starts again.
pub const BACK_OFF_MS: u32 = 1000;
/// In [`Phase::Waiting`]: the time from a try of the step to the next
/// (2026-11-12). A Switch 1 sends each first command once and waits; one
/// try a second keeps the cost on the bus low.
pub const WAIT_RETRY_MS: u32 = 1000;
/// While streaming, a rumble report goes after this many ms (the capture:
/// the Switch sends one each 64 ms).
pub const RUMBLE_PERIOD_MS: u32 = 64;
/// A time between two full reports above this counts as a gap. The Pro 3
/// receiver sends one each 12 ms (83 a second).
pub const GAP_MS: u32 = 50;
/// The length of a USB command report (`80 cc`), as the Switch sends it.
pub const USB_CMD_LEN: usize = 2;
/// The length of a subcommand report `0x01`, as the Switch sends it.
pub const SUBCMD_LEN: usize = 49;
/// The length of a rumble report `0x10`, as the Switch sends it.
pub const RUMBLE_LEN: usize = 10;

/// What a step does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    /// Read string descriptor `n` (GET_DESCRIPTOR `0x03nn`, language
    /// `0x0409`, `wLength` [`STRING_LEN`]).
    ReadString(u8),
    /// The two bytes `00 00` (the Switch sends them before its USB
    /// commands).
    Empty,
    /// The USB command `80 cmd`, two bytes.
    Usb(u8),
    /// A subcommand in report `0x01` of [`SUBCMD_LEN`] bytes.
    Subcommand(Subcommand),
    /// Report `0x10` of [`RUMBLE_LEN`] bytes with these rumble bytes.
    Rumble([u8; 8]),
    /// Wait for the first full report; send nothing.
    WaitStream,
}

/// A subcommand report as the capture has it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Subcommand {
    pub id: u8,
    pub args: &'static [u8],
    /// Bytes 2 to 9.
    pub rumble: [u8; 8],
    /// The counter values that the Switch skips before this report.
    pub skip: u8,
}

/// The reply that ends a step.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Expect {
    /// The string read ended ([`Host::string_read`]).
    String,
    /// `81 cmd`.
    Usb(u8),
    /// A `0x21` reply to this subcommand ID.
    Ack(u8),
    /// A `0x21` reply to an SPI read of this address.
    Spi(u32),
    /// None due: the step ends when it goes.
    Nothing,
    /// A full report.
    Full,
}

/// One step of the handshake.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Step {
    pub action: Action,
    pub expect: Expect,
    /// The sends of the step before it gives up.
    pub tries: u8,
    /// The wait for the reply, for each try.
    pub timeout_ms: u32,
    /// Without its reply the handshake stops; else it goes on.
    pub needed: bool,
    /// The least time from the first send of the step before (from the
    /// start of the handshake, for the first step) to the first send of
    /// this step: the Switch's time in the capture, to the ms.
    pub gap_ms: u32,
}

/// The SPI address of the IMU factory calibration (24 bytes).
pub const SPI_IMU_CAL: u32 = 0x6020;
/// The SPI address of the left stick's factory calibration; the right
/// stick's follows at `0x6046`.
pub const SPI_STICK_CAL: u32 = 0x603D;

/// The rumble bytes of the subcommands before `48 01`: zeros (the
/// capture).
const ZERO: [u8; 8] = [0; 8];
/// The rumble bytes of `30 01`: the left actuator neutral, the right
/// zeros (the capture).
const LEFT_NEUTRAL: [u8; 8] = [0x00, 0x01, 0x40, 0x40, 0x00, 0x00, 0x00, 0x00];
/// The rumble report after `21 21`: a short buzz of the left actuator
/// (the capture: the Switch's buzz at a connection). The next rumble
/// report, [`RUMBLE_PERIOD_MS`] after the stream starts, ends it.
pub const CONNECT_BUZZ: [u8; 8] = [0x00, 0x01, 0x40, 0x72, 0x00, 0x00, 0x00, 0x00];
/// The rumble report after `30 01`: a strong pulse of the right
/// actuator, 56 ms after `30 01` (the capture: this is the buzz that a
/// player feels when a Switch takes a controller; the owner, 2026-11-11).
/// The next periodic rumble report ends it, as the Switch's neutral
/// report did 55 ms later.
pub const CONNECT_BUZZ_RIGHT: [u8; 8] = [0x00, 0x00, 0x00, 0x00, 0x81, 0x00, 0x63, 0xAD];
/// The arguments of `01 04` (the form of the capture): a console's
/// Bluetooth address, its class `00 04 3C`, its name "Nintendo Switch",
/// then `00 00 00 00 00 68`. The address is made up: `60:6B:FF:00:00:01`
/// (Nintendo's prefix), low byte first. It is not a real console's
/// address (owner, 2026-11-11: no console's address in the repository).
const PAIRING_ARGS: [u8; 31] = [
    0x04, 0x01, 0x00, 0x00, 0xFF, 0x6B, 0x60, 0x00, 0x04, 0x3C, 0x4E, 0x69, 0x6E, 0x74, 0x65, 0x6E, 0x64, 0x6F, 0x20,
    0x53, 0x77, 0x69, 0x74, 0x63, 0x68, 0x00, 0x00, 0x00, 0x00, 0x00, 0x68,
];

/// A string read, at once after the step before.
const fn string(n: u8, tries: u8) -> Step {
    Step {
        action: Action::ReadString(n),
        expect: Expect::String,
        tries,
        timeout_ms: REPLY_MS,
        needed: false,
        gap_ms: 0,
    }
}

/// A report with no reply due.
const fn no_reply(action: Action, gap_ms: u32) -> Step {
    Step { action, expect: Expect::Nothing, tries: 1, timeout_ms: 0, needed: false, gap_ms }
}

/// A USB command and its reply `81 cmd`.
const fn usb(cmd: u8, needed: bool, gap_ms: u32) -> Step {
    Step { action: Action::Usb(cmd), expect: Expect::Usb(cmd), tries: 3, timeout_ms: REPLY_MS, needed, gap_ms }
}

/// A subcommand and its ack, 3 tries.
const fn sub(id: u8, args: &'static [u8], rumble: [u8; 8], needed: bool, gap_ms: u32) -> Step {
    let action = Action::Subcommand(Subcommand { id, args, rumble, skip: 0 });
    Step { action, expect: Expect::Ack(id), tries: 3, timeout_ms: REPLY_MS, needed, gap_ms }
}

/// An SPI read (`args`: the address, little-endian, and the length) and
/// its reply, 3 tries.
const fn spi(args: &'static [u8; 5], gap_ms: u32) -> Step {
    let addr = u32::from_le_bytes([args[0], args[1], args[2], args[3]]);
    let action = Action::Subcommand(Subcommand { id: subcmd::SPI_READ, args, rumble: ZERO, skip: 0 });
    Step { action, expect: Expect::Spi(addr), tries: 3, timeout_ms: REPLY_MS, needed: false, gap_ms }
}

/// The handshake of a Switch 1, in order (module comment). The gaps are
/// the capture's times from one send to the next, to the ms.
pub const STEPS: [Step; 31] = [
    string(1, 1),
    string(2, 1),
    string(SERIAL_STRING, 2),
    // The pause after the string reads: 1524 ms in the capture.
    no_reply(Action::Empty, 1524),
    no_reply(Action::Empty, 8),
    no_reply(Action::Usb(usb_cmd::TIMEOUT), 9),
    no_reply(Action::Empty, 8),
    usb(usb_cmd::STATUS, false, 8),
    usb(usb_cmd::HANDSHAKE, true, 31),
    sub(subcmd::REPORT_MODE, &[input::FULL], ZERO, true, 16),
    no_reply(Action::Usb(usb_cmd::NO_TIMEOUT), 16),
    // The counter jumps here: `03 30` has 0, `48 00` has 6.
    Step {
        action: Action::Subcommand(Subcommand { id: subcmd::VIBRATION, args: &[0x00], rumble: ZERO, skip: 5 }),
        expect: Expect::Ack(subcmd::VIBRATION),
        tries: 3,
        timeout_ms: REPLY_MS,
        needed: false,
        gap_ms: 24,
    },
    sub(subcmd::DEVICE_INFO, &[], ZERO, true, 8),
    sub(subcmd::LOW_POWER, &[0x00], ZERO, false, 16),
    // The serial number (16 bytes), then the colours (13 bytes).
    spi(&[0x00, 0x60, 0x00, 0x00, 0x10], 16),
    spi(&[0x50, 0x60, 0x00, 0x00, 0x0D], 16),
    sub(subcmd::PAIRING, &PAIRING_ARGS, ZERO, false, 17),
    sub(subcmd::REPORT_MODE, &[input::FULL], ZERO, false, 15),
    sub(subcmd::TRIGGER_TIME, &[], ZERO, false, 16),
    // The stick parameters (both sticks), the user stick calibration, the
    // factory stick calibration (both sticks), the IMU factory
    // calibration.
    spi(&[0x80, 0x60, 0x00, 0x00, 0x18], 16),
    spi(&[0x98, 0x60, 0x00, 0x00, 0x12], 16),
    spi(&[0x10, 0x80, 0x00, 0x00, 0x18], 16),
    spi(&[0x3D, 0x60, 0x00, 0x00, 0x19], 15),
    spi(&[0x20, 0x60, 0x00, 0x00, 0x18], 16),
    sub(subcmd::IMU, &[0x01], ZERO, false, 24),
    // The pause, while the controller streams: 585 ms in the capture.
    sub(subcmd::VIBRATION, &[0x01], NEUTRAL_RUMBLE, false, 585),
    // One try, and its reply is not needed (module comment).
    Step {
        action: Action::Subcommand(Subcommand {
            id: subcmd::MCU_CONFIG,
            args: &[0x21],
            rumble: NEUTRAL_RUMBLE,
            skip: 0,
        }),
        expect: Expect::Ack(subcmd::MCU_CONFIG),
        tries: 1,
        timeout_ms: REPLY_MS,
        needed: false,
        gap_ms: 15,
    },
    no_reply(Action::Rumble(CONNECT_BUZZ), 8),
    sub(subcmd::PLAYER_LIGHTS, &[0x01], LEFT_NEUTRAL, false, 8),
    no_reply(Action::Rumble(CONNECT_BUZZ_RIGHT), 56),
    Step { action: Action::WaitStream, expect: Expect::Full, tries: 1, timeout_ms: STREAM_MS, needed: true, gap_ms: 0 },
];

/// The index in [`STEPS`] of `80 02`, the last of the first commands:
/// up to it, a device that does not answer makes the host wait
/// ([`Phase::Waiting`]), not stop.
pub const FIRST_COMMANDS: usize = {
    let mut i = 0;
    while i < STEPS.len() {
        if let Action::Usb(usb_cmd::HANDSHAKE) = STEPS[i].action {
            break;
        }
        i += 1;
    }
    i
};

impl Step {
    /// The step as two bytes, for the record: `03 nn` the read of string
    /// `nn`, `00 00` the empty report, `80 cc` a USB command, `01 ii` a
    /// subcommand, `10 00` the rumble report, `30 00` the wait for the
    /// first full report.
    pub const fn code(&self) -> u16 {
        let (hi, lo) = match self.action {
            Action::ReadString(n) => (0x03, n),
            Action::Empty => (0x00, 0x00),
            Action::Usb(c) => (output::USB_CMD, c),
            Action::Subcommand(s) => (output::RUMBLE_AND_SUBCMD, s.id),
            Action::Rumble(_) => (output::RUMBLE, 0),
            Action::WaitStream => (input::FULL, 0),
        };
        u16::from_be_bytes([hi, lo])
    }
}

/// Where the host is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// The string reads.
    Strings,
    /// The pause and the USB commands.
    Usb,
    /// The subcommands and the rumble report.
    Subcommands,
    /// The wait for the first full report.
    WaitStream,
    /// Full reports come.
    Streaming,
    /// The handshake stopped; it may start again after the back-off.
    Stopped(Stop),
    /// A first command that the device did not take, or did not answer:
    /// the host waits for the device and sends the step again each
    /// [`WAIT_RETRY_MS`] (2026-11-12, module comment). [`Host::step`] has
    /// the step.
    Waiting,
}

/// Why a handshake stopped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stop {
    /// A needed step got no reply after its tries ([`Host::step`] has it).
    NoReply,
    /// The handshake ended, but no full report came in [`STREAM_MS`]
    /// (the 8BitDo Ultimate receiver with the order of `hid-nintendo`: its
    /// replies came, its stream never).
    NoStream,
    /// The device went away.
    Detached,
}

/// An OUT report: its bytes, as long as the Switch sends it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Report {
    bytes: [u8; REPORT_LEN],
    len: usize,
}

impl Report {
    const fn new(len: usize) -> Self {
        Self { bytes: [0; REPORT_LEN], len }
    }

    pub fn as_slice(&self) -> &[u8] {
        self.bytes.get(..self.len).unwrap_or(&self.bytes)
    }
}

impl core::ops::Deref for Report {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        self.as_slice()
    }
}

/// What the caller does now for the host.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Out {
    /// Read string descriptor `n` on EP0, then call
    /// [`Host::string_read`].
    ReadString(u8),
    /// Send this report on the interrupt OUT endpoint, then call
    /// [`Host::sent`].
    Report(Report),
}

/// The counts of the stream and the sends.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Counts {
    /// The handshakes started since [`Host::new`].
    pub attempts: u8,
    /// The full reports since [`Host::new`].
    pub reports: u32,
    /// The full reports in the last whole second.
    pub rate: u16,
    /// The times between two full reports above [`GAP_MS`].
    pub gaps: u32,
    /// The `0x30` reports too short to decode.
    pub bad: u32,
    /// The steps sent again after a timeout.
    pub resends: u32,
    /// The OUT reports that the device did not take.
    pub send_failures: u32,
    /// The rumble reports (`0x10`) sent.
    pub rumbles: u32,
}

/// What the host learned of the controller.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Learned {
    /// The MAC of the status reply, in the order of the bytes.
    pub mac: Option<[u8; 6]>,
    pub info: Option<decode::DeviceInfo>,
    pub imu_cal: Option<[u8; 24]>,
    /// The SPI stick calibration, left and right, if it is valid.
    pub stick_cal: Option<[StickCal; 2]>,
    /// The SPI stick calibration as read: 9 bytes for the left stick
    /// (`0x603D`), 9 for the right (`0x6046`). Valid or not: the relay
    /// gives the host these bytes (2026-11-08).
    pub stick_cal_raw: Option<[u8; 18]>,
    /// String 2 (the product), first 32 bytes, as UTF-16 code units cut
    /// to one byte (ASCII). Its length in `product_len`.
    pub product: [u8; 32],
    pub product_len: u8,
}

/// The Switch Pro host's state for one attach.
#[derive(Clone, Debug)]
pub struct Host {
    phase: Phase,
    /// The index in [`STEPS`] of the current step.
    at: usize,
    /// The current step was sent (or asked for) and waits for its reply
    /// until `deadline`.
    waiting: bool,
    deadline: u32,
    /// The sends of the current step so far.
    sent: u8,
    /// The first send of the last step that went (the start of the
    /// handshake before the first): the gaps count from it.
    last_send: u32,
    /// The index in [`STEPS`] of the last report that went (for
    /// [`Host::sent`]).
    last_out: usize,
    /// The 4-bit counter of reports `0x01` and `0x10`.
    counter: u8,
    /// When the handshake stopped (for the back-off).
    stopped_at: u32,
    learned: Learned,
    last: Option<Full>,
    last_ms: Option<u32>,
    counts: Counts,
    window_start: u32,
    window_count: u16,
    rumble: [u8; 8],
    /// The rumble changed (or a carried session starts): a rumble report
    /// goes at once while streaming.
    rumble_now: bool,
    /// The next periodic rumble report while streaming.
    rumble_next: u32,
}

/// Wrapping "`a` is at or after `b`" on a ms clock.
const fn reached(now: u32, at: u32) -> bool {
    (now.wrapping_sub(at) as i32) >= 0
}

impl Host {
    /// A new attach of a Switch Pro device at `now`: the handshake starts.
    pub fn new(now: u32) -> Self {
        let mut h = Self {
            phase: Phase::Strings,
            at: 0,
            waiting: false,
            deadline: now,
            sent: 0,
            last_send: now,
            last_out: 0,
            counter: 0,
            stopped_at: now,
            learned: Learned::default(),
            last: None,
            last_ms: None,
            counts: Counts::default(),
            window_start: now,
            window_count: 0,
            rumble: NEUTRAL_RUMBLE,
            rumble_now: false,
            rumble_next: now,
        };
        h.restart(now);
        h
    }

    /// A session that a host before a restart left in [`Phase::Streaming`]
    /// and that goes on with no new handshake (2026-11-09, the carried
    /// session): the device kept its state through a USB suspend. The
    /// host knows what the earlier host `learned`, and the report counter
    /// goes on from `counter`. It waits for the first full report as the
    /// last step of a handshake ([`Phase::WaitStream`]): with none in
    /// [`STREAM_MS`] it stops, and the handshake starts again after
    /// [`BACK_OFF_MS`], on the same USB session. A rumble report goes
    /// when the stream comes: it stops a rumble that ran at the restart.
    pub fn resume(now: u32, learned: Learned, counter: u8) -> Self {
        let mut h = Self::new(now);
        h.learned = learned;
        h.learned.stick_cal = learned.stick_cal_raw.as_ref().and_then(stick_cal_of);
        h.counter = counter & 0x0F;
        h.at = STEPS.len() - 1;
        h.phase = phase_of(&STEPS[h.at]);
        h.sent = 1;
        h.waiting = true;
        h.deadline = now.wrapping_add(STREAM_MS);
        h.rumble_now = true;
        h
    }

    /// The 4-bit counter of the next report `0x01` or `0x10`.
    pub const fn counter(&self) -> u8 {
        self.counter
    }

    fn restart(&mut self, now: u32) {
        self.counts.attempts = self.counts.attempts.saturating_add(1);
        self.at = 0;
        self.waiting = false;
        self.sent = 0;
        self.last_send = now;
        self.phase = phase_of(&STEPS[0]);
    }

    pub const fn phase(&self) -> Phase {
        self.phase
    }

    /// The current step, or the one where the handshake stopped. `None`
    /// while streaming.
    pub fn step(&self) -> Option<&'static Step> {
        match self.phase {
            Phase::Streaming => None,
            Phase::Strings
            | Phase::Usb
            | Phase::Subcommands
            | Phase::WaitStream
            | Phase::Stopped(_)
            | Phase::Waiting => STEPS.get(self.at),
        }
    }

    pub const fn learned(&self) -> &Learned {
        &self.learned
    }

    pub const fn counts(&self) -> &Counts {
        &self.counts
    }

    /// The last full report and its time.
    pub const fn last(&self) -> Option<(&Full, u32)> {
        match (&self.last, self.last_ms) {
            (Some(f), Some(t)) => Some((f, t)),
            _ => None,
        }
    }

    /// The full reports a second at `now`: 0 when none came for a second.
    pub fn rate(&self, now: u32) -> u16 {
        match self.last_ms {
            Some(t) if now.wrapping_sub(t) <= 1000 => self.counts.rate,
            _ => 0,
        }
    }

    /// The stick calibration in use: the controller's, or the default.
    pub fn stick_cal(&self) -> [StickCal; 2] {
        self.learned.stick_cal.unwrap_or([DEFAULT_STICK_CAL; 2])
    }

    /// The sticks of the last full report as -32767 to 32767: left X, Y,
    /// right X, Y.
    pub fn sticks(&self) -> Option<[i16; 4]> {
        let f = self.last.as_ref()?;
        let [l, r] = self.stick_cal();
        let [lx, ly] = l.apply(f.left);
        let [rx, ry] = r.apply(f.right);
        Some([lx, ly, rx, ry])
    }

    /// The rumble that the caller set last.
    pub const fn rumble(&self) -> [u8; 8] {
        self.rumble
    }

    /// Sets the rumble (8 bytes, as in report `0x10`). While streaming, a
    /// change goes at once; each [`RUMBLE_PERIOD_MS`] the rumble goes
    /// again.
    pub fn set_rumble(&mut self, bytes: [u8; 8]) {
        if bytes == self.rumble {
            return;
        }
        self.rumble = bytes;
        self.rumble_now = true;
    }

    /// The device went away: a handshake that runs stops, and the stream
    /// ends.
    pub fn detach(&mut self) {
        self.phase = Phase::Stopped(Stop::Detached);
        self.waiting = false;
        self.rumble_now = false;
    }

    /// The device did not take or did not answer the step at `at`: the
    /// host waits ([`Phase::Waiting`]); the next try goes after
    /// [`WAIT_RETRY_MS`].
    fn wait_at(&mut self, at: usize, now: u32) {
        self.at = at;
        self.phase = Phase::Waiting;
        self.waiting = false;
        self.sent = 0;
        self.deadline = now.wrapping_add(WAIT_RETRY_MS);
    }

    fn stop(&mut self, why: Stop, now: u32) {
        self.phase = Phase::Stopped(why);
        self.waiting = false;
        self.stopped_at = now;
    }

    /// A full report came in the last [`STREAM_MS`].
    fn fresh(&self, now: u32) -> bool {
        self.last_ms.is_some_and(|t| now.wrapping_sub(t) <= STREAM_MS)
    }

    /// Goes to the next step, or to the stream after the last.
    fn advance(&mut self, now: u32) {
        self.at += 1;
        self.waiting = false;
        self.sent = 0;
        match STEPS.get(self.at) {
            Some(s) => {
                self.phase = phase_of(s);
                // The controller streams already (since `03 30`).
                if s.expect == Expect::Full && self.fresh(now) {
                    self.stream(now);
                }
            }
            None => self.stream(now),
        }
    }

    fn stream(&mut self, now: u32) {
        self.phase = Phase::Streaming;
        self.waiting = false;
        self.rumble_next = now.wrapping_add(RUMBLE_PERIOD_MS);
        if self.rumble != NEUTRAL_RUMBLE {
            self.rumble_now = true;
        }
    }

    /// What the caller does now; `None`: nothing (a reply or a gap is
    /// due, or the back-off runs). The caller calls it after each poll of
    /// the input endpoint, and again after each [`Out`] it did.
    pub fn next(&mut self, now: u32) -> Option<Out> {
        match self.phase {
            Phase::Stopped(Stop::Detached) => return None,
            Phase::Stopped(_) => {
                if self.counts.attempts >= MAX_ATTEMPTS || !reached(now, self.stopped_at.wrapping_add(BACK_OFF_MS)) {
                    return None;
                }
                self.restart(now);
            }
            Phase::Streaming => return self.next_rumble(now),
            Phase::Waiting => {
                if !reached(now, self.deadline) {
                    return None;
                }
                // One try of the step, with no gap.
                let s = STEPS.get(self.at)?;
                self.phase = phase_of(s);
                self.sent = s.tries.saturating_sub(1);
                self.last_send = now.wrapping_sub(s.gap_ms);
                self.counts.resends = self.counts.resends.saturating_add(1);
            }
            Phase::Strings | Phase::Usb | Phase::Subcommands | Phase::WaitStream => {}
        }
        // The steps whose try ended with no reply go on at once.
        for _ in 0..=STEPS.len() {
            match self.phase {
                Phase::Streaming => return self.next_rumble(now),
                Phase::Stopped(_) | Phase::Waiting => return None,
                Phase::Strings | Phase::Usb | Phase::Subcommands | Phase::WaitStream => {}
            }
            let s = *STEPS.get(self.at)?;
            if self.waiting {
                if !reached(now, self.deadline) {
                    return None;
                }
                self.waiting = false;
                if self.sent >= s.tries {
                    // A first command with no reply: wait for the device.
                    if s.needed && self.at <= FIRST_COMMANDS {
                        self.wait_at(self.at, now);
                        return None;
                    }
                    if s.needed {
                        let why = if s.expect == Expect::Full { Stop::NoStream } else { Stop::NoReply };
                        self.stop(why, now);
                        return None;
                    }
                    self.advance(now);
                    continue;
                }
                self.counts.resends = self.counts.resends.saturating_add(1);
            } else if self.sent == 0 {
                // The first send waits for the step's gap.
                if !reached(now, self.last_send.wrapping_add(s.gap_ms)) {
                    return None;
                }
                self.last_send = now;
            }
            self.sent = self.sent.saturating_add(1);
            self.waiting = true;
            self.deadline = now.wrapping_add(s.timeout_ms);
            self.last_out = self.at;
            let out = self.out(&s);
            if s.expect == Expect::Nothing {
                self.advance(now);
            }
            return out;
        }
        None
    }

    /// What step `s` sends now.
    fn out(&mut self, s: &Step) -> Option<Out> {
        let report = match s.action {
            Action::ReadString(n) => return Some(Out::ReadString(n)),
            Action::WaitStream => return None,
            Action::Empty => Report::new(USB_CMD_LEN),
            Action::Usb(cmd) => {
                let mut r = Report::new(USB_CMD_LEN);
                r.bytes[0] = output::USB_CMD;
                r.bytes[1] = cmd;
                r
            }
            Action::Subcommand(c) => {
                if self.sent == 1 {
                    self.counter = (self.counter + c.skip) & 0x0F;
                }
                let mut r = self.numbered(output::RUMBLE_AND_SUBCMD, c.rumble, SUBCMD_LEN);
                r.bytes[10] = c.id;
                for (o, a) in r.bytes[11..].iter_mut().zip(c.args) {
                    *o = *a;
                }
                r
            }
            Action::Rumble(bytes) => self.numbered(output::RUMBLE, bytes, RUMBLE_LEN),
        };
        Some(Out::Report(report))
    }

    /// A report of `len` bytes with `id`, the next counter value and the
    /// rumble bytes.
    fn numbered(&mut self, id: u8, rumble: [u8; 8], len: usize) -> Report {
        let mut r = Report::new(len);
        r.bytes[0] = id;
        r.bytes[1] = self.counter;
        self.counter = (self.counter + 1) & 0x0F;
        r.bytes[2..10].copy_from_slice(&rumble);
        r
    }

    fn next_rumble(&mut self, now: u32) -> Option<Out> {
        if !self.rumble_now && !reached(now, self.rumble_next) {
            return None;
        }
        self.rumble_now = false;
        self.rumble_next = now.wrapping_add(RUMBLE_PERIOD_MS);
        self.counts.rumbles = self.counts.rumbles.saturating_add(1);
        Some(Out::Report(self.numbered(output::RUMBLE, self.rumble, RUMBLE_LEN)))
    }

    /// The string read of [`Out::ReadString`] ended: its descriptor's
    /// bytes, or `None` when it failed. A failed read is tried again
    /// (string 3: twice); then the handshake goes on.
    pub fn string_read(&mut self, n: u8, bytes: Option<&[u8]>, now: u32) {
        let Some(s) = STEPS.get(self.at) else { return };
        if !self.waiting || s.action != Action::ReadString(n) {
            return;
        }
        let Some(b) = bytes else {
            // The timeout path tries again or goes on.
            self.deadline = now;
            return;
        };
        if n == 2 {
            // A string descriptor: bLength, the type, then UTF-16LE.
            let units = b.get(2..).unwrap_or(&[]).as_chunks::<2>().0.iter().map(|c| c[0]);
            let mut len = 0;
            for (o, u) in self.learned.product.iter_mut().zip(units) {
                *o = u;
                len += 1;
            }
            self.learned.product_len = u8::try_from(len).unwrap_or(u8::MAX);
        }
        self.advance(now);
    }

    /// The OUT report of [`Out::Report`] went (`true`) or the device did
    /// not take it, at `now`. A first command that did not go makes the
    /// host wait for the device ([`Phase::Waiting`]). A later report that
    /// did not go waits for its timeout, then goes again as any try (a
    /// report with no reply due does not go again).
    pub fn sent(&mut self, ok: bool, now: u32) {
        if ok {
            return;
        }
        self.counts.send_failures = self.counts.send_failures.saturating_add(1);
        let handshake = match self.phase {
            Phase::Strings | Phase::Usb | Phase::Subcommands | Phase::WaitStream => true,
            Phase::Streaming | Phase::Stopped(_) | Phase::Waiting => false,
        };
        if handshake && self.last_out <= FIRST_COMMANDS {
            self.wait_at(self.last_out, now);
        }
    }

    /// An input report from the controller at `now` (the ID first). A
    /// full report is decoded and kept; a reply ends the step that waits
    /// for it.
    pub fn input(&mut self, report: &[u8], now: u32) {
        if report.first() == Some(&input::FULL) {
            self.full(report, now);
            return;
        }
        if matches!(self.phase, Phase::Stopped(_) | Phase::Streaming) {
            return;
        }
        let Some(s) = STEPS.get(self.at) else { return };
        let waits = self.phase == Phase::Waiting;
        // A status reply at any time in the handshake gives the MAC (a
        // genuine Pro Controller sends one at the attach).
        if let Some(mac) = decode::status_mac(report) {
            self.learned.mac = Some(mac);
        }
        let done = match s.expect {
            Expect::Usb(cmd) => decode::usb_reply(report) == Some(cmd),
            Expect::Ack(id) => decode::subcmd_reply(report).is_some_and(|r| r.id == id && r.ack & 0x80 != 0),
            Expect::Spi(addr) => decode::subcmd_reply(report)
                .filter(|r| r.id == subcmd::SPI_READ)
                .and_then(|r| decode::spi_data(r.data))
                .is_some_and(|d| d.addr == addr),
            Expect::String | Expect::Nothing | Expect::Full => false,
        };
        // The device that the host waits for sends a report: its step's
        // reply ends the wait, any other report makes the next try go now.
        if waits && !done {
            self.deadline = now;
            return;
        }
        // A reply that came before its request went does not count: only
        // a step that waits ends.
        if !done || !(self.waiting || waits) {
            return;
        }
        if let Some(r) = decode::subcmd_reply(report) {
            self.learn(s, r.data);
        }
        self.advance(now);
    }

    fn learn(&mut self, s: &Step, data: &[u8]) {
        match s.expect {
            Expect::Ack(subcmd::DEVICE_INFO) => self.learned.info = decode::device_info(data),
            Expect::Spi(SPI_IMU_CAL) => {
                let cal = decode::spi_data(data).and_then(|d| d.bytes.get(..24)).and_then(|b| b.try_into().ok());
                self.learned.imu_cal = cal;
            }
            Expect::Spi(SPI_STICK_CAL) => {
                let b = decode::spi_data(data).map_or(&[][..], |d| d.bytes);
                self.learned.stick_cal_raw = b.get(..18).and_then(|r| r.try_into().ok());
                if let Some(raw) = self.learned.stick_cal_raw.as_ref() {
                    self.learned.stick_cal = stick_cal_of(raw);
                }
            }
            Expect::Ack(_) | Expect::Spi(_) | Expect::String | Expect::Usb(_) | Expect::Nothing | Expect::Full => {}
        }
    }

    fn full(&mut self, report: &[u8], now: u32) {
        let Some(f) = decode::full(report) else {
            self.counts.bad = self.counts.bad.saturating_add(1);
            return;
        };
        if let Some(t) = self.last_ms
            && now.wrapping_sub(t) > GAP_MS
            && self.phase == Phase::Streaming
        {
            self.counts.gaps = self.counts.gaps.saturating_add(1);
        }
        self.counts.reports = self.counts.reports.saturating_add(1);
        if self.last_ms.is_none() {
            // The first second starts with the first report.
            self.window_start = now;
        } else if now.wrapping_sub(self.window_start) >= 1000 {
            self.counts.rate = self.window_count;
            self.window_start = now;
            self.window_count = 0;
        }
        self.window_count = self.window_count.saturating_add(1);
        self.last = Some(f);
        self.last_ms = Some(now);
        match self.phase {
            Phase::WaitStream => self.stream(now),
            // A stopped handshake whose device streams after all (a lost
            // reply): it streams.
            Phase::Stopped(Stop::NoReply | Stop::NoStream) => self.stream(now),
            // The host waits in the first commands: the stream needs the
            // rest of the handshake (`03 30` and later).
            Phase::Stopped(Stop::Detached)
            | Phase::Streaming
            | Phase::Strings
            | Phase::Usb
            | Phase::Subcommands
            | Phase::Waiting => {}
        }
    }
}

/// The SPI stick calibration of 18 bytes (left, then right), if both
/// halves are valid.
fn stick_cal_of(raw: &[u8; 18]) -> Option<[StickCal; 2]> {
    let (l, r) = raw.split_at(9);
    let (Ok(l), Ok(r)) = (<&[u8; 9]>::try_from(l), <&[u8; 9]>::try_from(r)) else { return None };
    let cal = [StickCal::left(l), StickCal::right(r)];
    cal.iter().all(StickCal::valid).then_some(cal)
}

const fn phase_of(s: &Step) -> Phase {
    match s.action {
        Action::ReadString(_) => Phase::Strings,
        Action::Empty | Action::Usb(_) => Phase::Usb,
        Action::Subcommand(_) | Action::Rumble(_) => Phase::Subcommands,
        Action::WaitStream => Phase::WaitStream,
    }
}
