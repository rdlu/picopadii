//! The Switch Pro host (M6 part 3, 2026-11-07): the pad as a Switch
//! toward a real controller on its USB host port. This module is the
//! handshake and the stream as a pure state machine, as [`super::SwitchPro`]
//! is for the device side. It has no USB calls and no clock: the caller
//! gives the time (ms) to each call, does what [`Host::next`] asks (a
//! string read on EP0, or a 64-byte OUT report), and gives each input
//! report to [`Host::input`].
//!
//! # The handshake ([`STEPS`])
//!
//! First the host listens for [`LISTEN_MS`] after the enumeration and
//! sends nothing (2026-11-08, the USB Adapter 2's placeholder rule,
//! `docs/m6-plan.md`). An unprompted status reply `81 01` in that time
//! means a placeholder of the Adapter 2 (no controller linked): it drops
//! by itself about 0.63 s after the attach, and an `80 02` makes it drop
//! at once. The host then sends nothing until the detach
//! ([`Phase::Placeholder`]). The 8BitDo receivers send nothing before the
//! serial read, so they only wait the listen time.
//!
//! The order after it is the one that streams on the S16 with the 8BitDo
//! Pro 3 receiver (`docs/m6-rounds.md`, "The new 8BitDo dongles at the
//! desk"):
//!
//! 1. Read strings 1, 2 and 3. The 8BitDo receivers hold their replies
//!    until the host reads string 3 (the serial number).
//! 2. Wait for the status reply `81 01 00 03 <MAC>`.
//! 3. The USB commands `80 01`, `80 02`, `80 03`, `80 02`, `80 04`. With no
//!    status reply after the serial read (the Adapter 2 with a linked
//!    controller is silent), `80 01` is left out: the handshake goes on
//!    from `80 02`.
//! 4. The subcommands: the device info, the IMU and the stick calibration,
//!    the report mode `0x30`, the vibration, the IMU, the player light 1
//!    and the home light.
//! 5. Wait for the first full report `0x30`.
//!
//! Each step waits for its reply with a timeout. A step with no reply is
//! sent again ([`Step::tries`] at most); then an optional step is skipped
//! and a needed step stops the handshake. On Linux the Pro 3 receiver did
//! not answer `03 30` once just after the plug-in (the controller was
//! still linking), so the subcommands get 3 tries, 200 ms apart. A reply
//! that no step waits for (a repeated `81 02`) changes nothing: the
//! handshake never starts the burst again because of it.
//!
//! A stopped handshake starts again after [`BACK_OFF_MS`], at most
//! [`MAX_ATTEMPTS`] times for one attach. A new attach makes a new
//! [`Host`].
//!
//! # The stream
//!
//! Each full report is decoded ([`super::decode::full`]); the sticks get
//! the controller's SPI stick calibration when it is valid, else
//! [`DEFAULT_STICK_CAL`]. While streaming, a rumble that is not neutral
//! goes out as report `0x10` each [`RUMBLE_PERIOD_MS`]; a neutral rumble
//! goes once, then nothing.

use super::decode::{self, DEFAULT_STICK_CAL, Full, StickCal};
use super::{NEUTRAL_RUMBLE, REPORT_LEN, input, output, subcmd, usb_cmd};

/// The string that the 8BitDo receivers wait for: the serial number.
pub const SERIAL_STRING: u8 = 3;
/// The wait for a reply to a USB command or a subcommand, for each try.
pub const REPLY_MS: u32 = 200;
/// The wait for the unprompted status reply after the serial read (it
/// came 13 ms after the read on the S16).
pub const STATUS_MS: u32 = 200;
/// The wait for the first full report after the last subcommand.
pub const STREAM_MS: u32 = 1000;
/// The wait after `80 04`: no reply is due (the 8BitDo answers `81 02`).
pub const NO_TIMEOUT_MS: u32 = 50;
/// The handshakes of one attach: the first and the restarts.
pub const MAX_ATTEMPTS: u8 = 3;
/// The wait before a stopped handshake starts again.
pub const BACK_OFF_MS: u32 = 1000;
/// A rumble that is not neutral goes again after this many ms.
pub const RUMBLE_PERIOD_MS: u32 = 50;
/// A time between two full reports above this counts as a gap. The Pro 3
/// receiver sends one each 12 ms (83 a second).
pub const GAP_MS: u32 = 50;

/// What a step does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    /// Read string descriptor `n` (GET_DESCRIPTOR `0x03nn`, language
    /// `0x0409`, `wLength` 255).
    ReadString(u8),
    /// Wait for the status reply `81 01`; send nothing.
    WaitStatus,
    /// The USB command `80 cmd`.
    Usb(u8),
    /// The subcommand `id` with its arguments, in report `0x01`.
    Subcommand(u8, &'static [u8]),
    /// Wait for the first full report; send nothing.
    WaitStream,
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
    /// None due: the step ends at its timeout. An `81 02` ends it early
    /// (the 8BitDo's reply to `80 04`).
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
}

const fn step(action: Action, expect: Expect, tries: u8, timeout_ms: u32, needed: bool) -> Step {
    Step { action, expect, tries, timeout_ms, needed }
}

/// The time after the enumeration in which the host only listens (the
/// Adapter 2's placeholder rule, 2026-11-08).
pub const LISTEN_MS: u32 = 1000;

/// The SPI address of the IMU factory calibration (24 bytes).
pub const SPI_IMU_CAL: u32 = 0x6020;
/// The SPI address of the left stick's factory calibration; the right
/// stick's follows at `0x6046`.
pub const SPI_STICK_CAL: u32 = 0x603D;
const IMU_CAL_LEN: u8 = 0x18;
const STICK_CAL_LEN: u8 = 0x19;

/// The handshake, in order (module comment).
pub const STEPS: [Step; 18] = [
    step(Action::ReadString(1), Expect::String, 1, REPLY_MS, false),
    step(Action::ReadString(2), Expect::String, 1, REPLY_MS, false),
    step(Action::ReadString(SERIAL_STRING), Expect::String, 2, REPLY_MS, false),
    step(Action::WaitStatus, Expect::Usb(usb_cmd::STATUS), 1, STATUS_MS, false),
    step(Action::Usb(usb_cmd::STATUS), Expect::Usb(usb_cmd::STATUS), 2, REPLY_MS, false),
    step(Action::Usb(usb_cmd::HANDSHAKE), Expect::Usb(usb_cmd::HANDSHAKE), 3, REPLY_MS, true),
    // The Adapter 2 is reported not to answer `80 03` on Linux.
    step(Action::Usb(usb_cmd::BAUD_3M), Expect::Usb(usb_cmd::BAUD_3M), 1, REPLY_MS, false),
    step(Action::Usb(usb_cmd::HANDSHAKE), Expect::Usb(usb_cmd::HANDSHAKE), 3, REPLY_MS, true),
    step(Action::Usb(usb_cmd::NO_TIMEOUT), Expect::Nothing, 1, NO_TIMEOUT_MS, false),
    step(Action::Subcommand(subcmd::DEVICE_INFO, &[]), Expect::Ack(subcmd::DEVICE_INFO), 3, REPLY_MS, true),
    step(
        Action::Subcommand(subcmd::SPI_READ, &[0x20, 0x60, 0x00, 0x00, IMU_CAL_LEN]),
        Expect::Spi(SPI_IMU_CAL),
        3,
        REPLY_MS,
        false,
    ),
    step(
        Action::Subcommand(subcmd::SPI_READ, &[0x3D, 0x60, 0x00, 0x00, STICK_CAL_LEN]),
        Expect::Spi(SPI_STICK_CAL),
        3,
        REPLY_MS,
        false,
    ),
    step(Action::Subcommand(subcmd::REPORT_MODE, &[input::FULL]), Expect::Ack(subcmd::REPORT_MODE), 3, REPLY_MS, true),
    step(Action::Subcommand(subcmd::VIBRATION, &[0x01]), Expect::Ack(subcmd::VIBRATION), 3, REPLY_MS, false),
    step(Action::Subcommand(subcmd::IMU, &[0x01]), Expect::Ack(subcmd::IMU), 3, REPLY_MS, false),
    step(Action::Subcommand(subcmd::PLAYER_LIGHTS, &[0x01]), Expect::Ack(subcmd::PLAYER_LIGHTS), 3, REPLY_MS, false),
    step(Action::Subcommand(subcmd::HOME_LIGHT, &[0x01]), Expect::Ack(subcmd::HOME_LIGHT), 1, REPLY_MS, false),
    step(Action::WaitStream, Expect::Full, 1, STREAM_MS, true),
];

impl Step {
    /// The step as two bytes, for the record: `80 cc` a USB command,
    /// `01 ii` a subcommand, `03 nn` the read of string `nn`, `81 01` the
    /// wait for the status reply, `30 00` the wait for the first full
    /// report.
    pub const fn code(&self) -> u16 {
        let (hi, lo) = match self.action {
            Action::ReadString(n) => (0x03, n),
            Action::WaitStatus => (input::USB_REPLY, usb_cmd::STATUS),
            Action::Usb(c) => (output::USB_CMD, c),
            Action::Subcommand(id, _) => (output::RUMBLE_AND_SUBCMD, id),
            Action::WaitStream => (input::FULL, 0),
        };
        u16::from_be_bytes([hi, lo])
    }
}

/// Where the host is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// The first [`LISTEN_MS`] after the enumeration: nothing is sent.
    Listen,
    /// An unprompted status reply came in the listen time: a placeholder
    /// of the USB Adapter 2. Nothing is sent until the detach.
    Placeholder,
    /// The string reads.
    Strings,
    /// The wait for the status reply.
    Status,
    /// The USB commands.
    Usb,
    /// The subcommands.
    Subcommands,
    /// The wait for the first full report.
    WaitStream,
    /// Full reports come.
    Streaming,
    /// The handshake stopped; it may start again after the back-off.
    Stopped(Stop),
}

/// Why a handshake stopped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stop {
    /// A needed step got no reply after its tries ([`Host::step`] has it).
    NoReply,
    /// The handshake ended, but no full report came in [`STREAM_MS`]
    /// (the 8BitDo Ultimate receiver: its replies come, its stream never).
    NoStream,
    /// The device went away.
    Detached,
}

/// What the caller does now for the host.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Out {
    /// Read string descriptor `n` on EP0, then call
    /// [`Host::string_read`].
    ReadString(u8),
    /// Send these 64 bytes on the interrupt OUT endpoint, then call
    /// [`Host::sent`].
    Report([u8; REPORT_LEN]),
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
    /// A rumble report is due at this time; `None`: none due.
    rumble_due: Option<u32>,
    /// The end of the listen time.
    listen_until: u32,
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
            counter: 0,
            stopped_at: now,
            learned: Learned::default(),
            last: None,
            last_ms: None,
            counts: Counts::default(),
            window_start: now,
            window_count: 0,
            rumble: NEUTRAL_RUMBLE,
            rumble_due: None,
            listen_until: now.wrapping_add(LISTEN_MS),
        };
        h.restart();
        h.phase = Phase::Listen;
        h
    }

    /// A session that a host before a restart left in [`Phase::Streaming`]
    /// and that goes on with no new handshake (2026-11-09, the carried
    /// session): the device kept its state through a USB suspend. The
    /// host knows what the earlier host `learned`, and the report counter
    /// goes on from `counter`. It waits for the first full report as the
    /// last step of a handshake ([`Phase::WaitStream`]): with none in
    /// [`STREAM_MS`] it stops, and the handshake starts again after
    /// [`BACK_OFF_MS`], on the same USB session. A neutral rumble goes
    /// once when the stream comes: it stops a rumble that ran at the
    /// restart.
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
        h.rumble_due = Some(now);
        h
    }

    /// The 4-bit counter of the next report `0x01` or `0x10`.
    pub const fn counter(&self) -> u8 {
        self.counter
    }

    fn restart(&mut self) {
        self.counts.attempts = self.counts.attempts.saturating_add(1);
        self.at = 0;
        self.waiting = false;
        self.sent = 0;
        self.phase = phase_of(&STEPS[0]);
    }

    pub const fn phase(&self) -> Phase {
        self.phase
    }

    /// The current step, or the one where the handshake stopped. `None`
    /// while streaming, listening, or for a placeholder.
    pub fn step(&self) -> Option<&'static Step> {
        match self.phase {
            Phase::Streaming | Phase::Listen | Phase::Placeholder => None,
            Phase::Strings
            | Phase::Status
            | Phase::Usb
            | Phase::Subcommands
            | Phase::WaitStream
            | Phase::Stopped(_) => STEPS.get(self.at),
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

    /// Sets the rumble (8 bytes, as in report `0x10`). While streaming, it
    /// goes at once and then each [`RUMBLE_PERIOD_MS`] while it is not
    /// neutral; a neutral one goes once.
    pub fn set_rumble(&mut self, bytes: [u8; 8], now: u32) {
        if bytes == self.rumble && bytes == NEUTRAL_RUMBLE {
            return;
        }
        self.rumble = bytes;
        self.rumble_due = Some(now);
    }

    /// The device went away: a handshake that runs stops, and the stream
    /// ends. A placeholder too.
    pub fn detach(&mut self) {
        self.phase = Phase::Stopped(Stop::Detached);
        self.waiting = false;
        self.rumble_due = None;
    }

    fn stop(&mut self, why: Stop, now: u32) {
        self.phase = Phase::Stopped(why);
        self.waiting = false;
        self.stopped_at = now;
    }

    /// Goes to the next step, or to the stream after the last.
    fn advance(&mut self, now: u32) {
        self.at += 1;
        self.waiting = false;
        self.sent = 0;
        match STEPS.get(self.at) {
            Some(s) => {
                self.phase = phase_of(s);
                // A full report before the wait for it: streaming already.
                if s.expect == Expect::Full && self.last_ms.is_some() {
                    self.stream(now);
                }
            }
            None => self.stream(now),
        }
    }

    fn stream(&mut self, now: u32) {
        self.phase = Phase::Streaming;
        self.waiting = false;
        if self.rumble != NEUTRAL_RUMBLE {
            self.rumble_due = Some(now);
        }
    }

    /// What the caller does now; `None`: nothing (a reply is due, or the
    /// back-off runs). The caller calls it after each poll of the input
    /// endpoint, and again after each [`Out`] it did.
    pub fn next(&mut self, now: u32) -> Option<Out> {
        match self.phase {
            Phase::Stopped(Stop::Detached) | Phase::Placeholder => return None,
            Phase::Listen => {
                if !reached(now, self.listen_until) {
                    return None;
                }
                self.phase = phase_of(&STEPS[0]);
            }
            Phase::Stopped(_) => {
                if self.counts.attempts >= MAX_ATTEMPTS || !reached(now, self.stopped_at.wrapping_add(BACK_OFF_MS)) {
                    return None;
                }
                self.restart();
            }
            Phase::Streaming => return self.next_rumble(now),
            Phase::Strings | Phase::Status | Phase::Usb | Phase::Subcommands | Phase::WaitStream => {}
        }
        // The handshake: the steps that end without a reply go at once.
        for _ in 0..=STEPS.len() {
            match self.phase {
                Phase::Streaming => return self.next_rumble(now),
                Phase::Stopped(_) | Phase::Listen | Phase::Placeholder => return None,
                Phase::Strings | Phase::Status | Phase::Usb | Phase::Subcommands | Phase::WaitStream => {}
            }
            let s = STEPS.get(self.at)?;
            if self.waiting {
                if !reached(now, self.deadline) {
                    return None;
                }
                self.waiting = false;
                if s.expect == Expect::Nothing {
                    self.advance(now);
                    continue;
                }
                if self.sent >= s.tries {
                    if s.needed {
                        let why = if s.expect == Expect::Full { Stop::NoStream } else { Stop::NoReply };
                        self.stop(why, now);
                        return None;
                    }
                    self.advance(now);
                    // No status reply after the serial read (the Adapter 2
                    // with a linked controller): on from `80 02`, without
                    // `80 01` (2026-11-08).
                    if s.action == Action::WaitStatus
                        && STEPS.get(self.at).is_some_and(|n| n.action == Action::Usb(usb_cmd::STATUS))
                    {
                        self.advance(now);
                    }
                    continue;
                }
                self.counts.resends = self.counts.resends.saturating_add(1);
            }
            self.sent = self.sent.saturating_add(1);
            self.waiting = true;
            self.deadline = now.wrapping_add(s.timeout_ms);
            return match s.action {
                Action::ReadString(n) => Some(Out::ReadString(n)),
                Action::WaitStatus | Action::WaitStream => None,
                Action::Usb(cmd) => {
                    let mut r = [0u8; REPORT_LEN];
                    r[0] = output::USB_CMD;
                    r[1] = cmd;
                    Some(Out::Report(r))
                }
                Action::Subcommand(id, args) => {
                    let mut r = self.numbered(output::RUMBLE_AND_SUBCMD, NEUTRAL_RUMBLE);
                    r[10] = id;
                    for (o, a) in r[11..].iter_mut().zip(args) {
                        *o = *a;
                    }
                    Some(Out::Report(r))
                }
            };
        }
        None
    }

    /// A report with `id`, the next counter value and the rumble bytes.
    fn numbered(&mut self, id: u8, rumble: [u8; 8]) -> [u8; REPORT_LEN] {
        let mut r = [0u8; REPORT_LEN];
        r[0] = id;
        r[1] = self.counter;
        self.counter = (self.counter + 1) & 0x0F;
        r[2..10].copy_from_slice(&rumble);
        r
    }

    fn next_rumble(&mut self, now: u32) -> Option<Out> {
        let due = self.rumble_due?;
        if !reached(now, due) {
            return None;
        }
        self.rumble_due = (self.rumble != NEUTRAL_RUMBLE).then(|| now.wrapping_add(RUMBLE_PERIOD_MS));
        self.counts.rumbles = self.counts.rumbles.saturating_add(1);
        Some(Out::Report(self.numbered(output::RUMBLE, self.rumble)))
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
    /// not take it. A report that did not go waits for its timeout, then
    /// goes again as any try.
    pub fn sent(&mut self, ok: bool) {
        if !ok {
            self.counts.send_failures = self.counts.send_failures.saturating_add(1);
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
        if self.phase == Phase::Listen {
            // An unprompted status reply in the listen time: the Adapter
            // 2's placeholder (2026-11-08).
            if let Some(mac) = decode::status_mac(report) {
                self.learned.mac = Some(mac);
                self.phase = Phase::Placeholder;
            }
            return;
        }
        if matches!(self.phase, Phase::Stopped(_) | Phase::Streaming | Phase::Placeholder) {
            return;
        }
        let Some(s) = STEPS.get(self.at) else { return };
        // A status reply at any time gives the MAC.
        if let Some(mac) = decode::status_mac(report) {
            self.learned.mac = Some(mac);
        }
        let done = match s.expect {
            Expect::Usb(cmd) => decode::usb_reply(report) == Some(cmd),
            Expect::Nothing => decode::usb_reply(report) == Some(usb_cmd::HANDSHAKE),
            Expect::Ack(id) => decode::subcmd_reply(report).is_some_and(|r| r.id == id && r.ack & 0x80 != 0),
            Expect::Spi(addr) => decode::subcmd_reply(report)
                .filter(|r| r.id == subcmd::SPI_READ)
                .and_then(|r| decode::spi_data(r.data))
                .is_some_and(|d| d.addr == addr),
            Expect::String | Expect::Full => false,
        };
        // A reply that came before its request went does not count: only
        // a step that waits ends.
        if !done || (!self.waiting && s.action != Action::WaitStatus) {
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
            // A stopped handshake whose device streams after all (the
            // `03 30` reply lost): it streams.
            Phase::Stopped(Stop::NoReply | Stop::NoStream) => self.stream(now),
            Phase::Stopped(Stop::Detached)
            | Phase::Streaming
            | Phase::Listen
            | Phase::Placeholder
            | Phase::Strings
            | Phase::Status
            | Phase::Usb
            | Phase::Subcommands => {}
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
        Action::WaitStatus => Phase::Status,
        Action::Usb(_) => Phase::Usb,
        Action::Subcommand(..) => Phase::Subcommands,
        Action::WaitStream => Phase::WaitStream,
    }
}
