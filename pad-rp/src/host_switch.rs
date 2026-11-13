//! The Switch host's pure part (M6 part 3, 2026-11-07; design §10.3.2):
//! which devices get the Switch handshake, the automatic handshake and the
//! rumble that the channel sets, and the record as the channel's
//! `HostSwitchReply`. The handshake itself is `padii_identity::switch_pro::
//! host::Host`. The host task (`host_port.rs`, core 1) owns one
//! [`SwitchHost`] in a static; the config service reads it on the same
//! core.
//!
//! **The relay** (2026-11-08, M6 part 3 step 2a; `relay.rs`): [`SwitchHost::
//! input`] says which reports go to core 0 (the full reports of a
//! streaming controller), [`SwitchHost::take_cal`] gives the controller's
//! calibration once for each attach, and the host's rumble from core 0
//! goes to the controller ([`SwitchHost::relay_rumble`]). The channel's
//! rumble wins while it is not neutral (for the rounds).

use crate::carry::SwitchCarry;
use crate::host_view::{GyroBar, gyro_rate};
pub use crate::relay::HostState;
use padii_config::Added;
use padii_identity::switch_pro::Calibration;
use padii_identity::switch_pro::host::{Host, Out, Phase, Stop};
use padii_proto::host_switch::NEUTRAL_RUMBLE;
use padii_proto::{HostReport, HostSwitch, HostSwitchReply, List, SwitchState, SwitchStop};

/// The devices that get the Switch handshake: the Pro Controller's ID
/// (the 8BitDo receivers in Switch mode use it too).
pub const SWITCH_PRO_IDS: [(u16, u16); 1] = [(0x057E, 0x2009)];

/// A device with this ID gets the Switch handshake.
pub fn is_switch_pro(vid: u16, pid: u16) -> bool {
    SWITCH_PRO_IDS.contains(&(vid, pid))
}

/// The Switch host across the attaches.
#[derive(Clone, Debug)]
pub struct SwitchHost {
    /// The handshake and the stream of the last Switch Pro device. `None`:
    /// no Switch Pro device since the attach, or the handshake is off.
    host: Option<Host>,
    /// The last enumerated device is a Switch Pro device.
    switch_device: bool,
    /// That device is still attached.
    attached: bool,
    /// The automatic handshake (on at the boot).
    auto: bool,
    /// The rumble that the channel set last.
    rumble: [u8; 8],
    /// The host's rumble through the relay (2026-11-08), and the changes
    /// that went to the controller.
    relay_rumble: [u8; 8],
    relay_rumbles: u32,
    /// The calibration of this attach went to core 0.
    cal_given: bool,
    /// The menu's Test page buzzes the controller until this time
    /// (2026-11-08, step 2b); `None`: no buzz.
    buzz_until: Option<u32>,
    /// The largest gyro rate (LSB) of the full reports since the last
    /// view, and the screen's bar (2026-11-09).
    gyro_peak: u32,
    gyro_bar: GyroBar,
    /// A device is on the port, but its enumeration timed out
    /// (2026-11-12, a sleeping Pro Controller): until it enumerates or
    /// goes.
    asleep: bool,
}

/// The menu's Test page: a short buzz on A (owner, 2026-11-08), at 60 of
/// 100 on both actuators.
pub const BUZZ: [u8; 8] = padii_identity::switch_pro::rumble_bytes(60, 60);
pub const BUZZ_MS: u32 = 300;

/// The host port as the screen shows it at one time ([`SwitchHost::view`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ScreenRead<'a> {
    pub state: HostState,
    /// The product string (ASCII, as read).
    pub product: &'a [u8],
    /// The battery: the high nibble of byte 2, 0 to 8.
    pub battery: Option<u8>,
    /// The full reports a second.
    pub rate: u16,
    /// The controller's firmware, major then minor.
    pub firmware: Option<[u8; 2]>,
    /// The last full report of a streaming controller: the buttons and
    /// the calibrated sticks (-32767 to 32767).
    pub input: Option<(u32, [i16; 4])>,
}

impl ScreenRead<'_> {
    pub const NONE: ScreenRead<'static> =
        ScreenRead { state: HostState::None, product: &[], battery: None, rate: 0, firmware: None, input: None };
}

impl Default for SwitchHost {
    fn default() -> Self {
        Self::new()
    }
}

impl SwitchHost {
    pub const fn new() -> Self {
        Self {
            host: None,
            switch_device: false,
            attached: false,
            auto: true,
            rumble: NEUTRAL_RUMBLE,
            relay_rumble: NEUTRAL_RUMBLE,
            relay_rumbles: 0,
            cal_given: false,
            buzz_until: None,
            gyro_peak: 0,
            gyro_bar: GyroBar::new(),
            asleep: false,
        }
    }

    /// The enumeration of the device on the port timed out (`true`), or
    /// another try starts after a different failure (`false`). The screen
    /// shows [`HostState::Asleep`] until the device enumerates or goes.
    pub fn set_asleep(&mut self, asleep: bool) {
        self.asleep = asleep;
    }

    /// A device enumerated at `now`: a Switch Pro device starts the
    /// handshake, if it is on. Each enumeration starts it from the
    /// beginning (a re-enumeration in the middle of a handshake too).
    pub fn enumerated(&mut self, vid: u16, pid: u16, now: u32) {
        self.switch_device = is_switch_pro(vid, pid);
        self.attached = true;
        self.asleep = false;
        self.host = None;
        self.cal_given = false;
        if self.switch_device && self.auto {
            self.start(now);
        }
    }

    fn start(&mut self, now: u32) {
        let mut h = Host::new(now);
        h.set_rumble(self.wanted_rumble());
        self.host = Some(h);
    }

    /// The rumble for the controller: the Test page's buzz, else the
    /// channel's while it is not neutral, else the relay's.
    fn wanted_rumble(&self) -> [u8; 8] {
        if self.buzz_until.is_some() {
            BUZZ
        } else if self.rumble != NEUTRAL_RUMBLE {
            self.rumble
        } else {
            self.relay_rumble
        }
    }

    /// The menu's Test page (2026-11-08): the controller buzzes for
    /// [`BUZZ_MS`] from `now`, then the rumble goes back to what it was.
    pub fn buzz(&mut self, now: u32) {
        self.buzz_until = Some(now.wrapping_add(BUZZ_MS));
        self.apply_rumble();
    }

    /// The Test page's buzz runs.
    #[allow(dead_code, reason = "the host tests read it")]
    pub const fn buzzing(&self) -> bool {
        self.buzz_until.is_some()
    }

    fn apply_rumble(&mut self) {
        let r = self.wanted_rumble();
        if let Some(h) = self.host.as_mut() {
            h.set_rumble(r);
        }
    }

    /// The host's rumble through the relay (core 0's last bytes).
    /// A change goes to the controller; the same bytes again change
    /// nothing.
    pub fn relay_rumble(&mut self, bytes: [u8; 8]) {
        if bytes == self.relay_rumble {
            return;
        }
        self.relay_rumble = bytes;
        self.relay_rumbles = self.relay_rumbles.wrapping_add(1);
        let r = self.wanted_rumble();
        if let Some(h) = self.host.as_mut() {
            h.set_rumble(r);
        }
    }

    /// The host's last rumble through the relay, and the changes that went.
    pub const fn relay_rumbles(&self) -> ([u8; 8], u32) {
        (self.relay_rumble, self.relay_rumbles)
    }

    /// The controller's calibration for the relay, once for each attach:
    /// when the handshake is past its SPI reads (streaming, or stopped),
    /// or in the subcommands once both calibrations came (2026-11-11: the
    /// order of a Switch 1 reads them 0.65 s before its end). `None`:
    /// not yet, or already given.
    pub fn take_cal(&mut self) -> Option<Calibration> {
        let h = self.host.as_ref()?;
        let l = h.learned();
        let past = match h.phase() {
            Phase::Streaming | Phase::Stopped(Stop::NoReply | Stop::NoStream) | Phase::WaitStream => true,
            Phase::Subcommands => l.imu_cal.is_some() && l.stick_cal_raw.is_some(),
            Phase::Strings | Phase::Usb | Phase::Waiting | Phase::Stopped(Stop::Detached) => false,
        };
        if self.cal_given || !past {
            return None;
        }
        self.cal_given = true;
        Some(Calibration { imu: l.imu_cal, sticks: l.stick_cal_raw })
    }

    /// The host port as the screen shows it, at `now`: the state, the
    /// product, the battery (the high nibble of byte 2: 0 to 8), the rate,
    /// the firmware, and the last full report's input while it streams.
    pub fn view(&self, now: u32) -> ScreenRead<'_> {
        if self.asleep {
            return ScreenRead { state: HostState::Asleep, ..ScreenRead::NONE };
        }
        if !self.attached {
            return ScreenRead::NONE;
        }
        let Some(h) = self.host.as_ref() else { return ScreenRead { state: HostState::Device, ..ScreenRead::NONE } };
        let state = match h.phase() {
            Phase::Streaming => HostState::Streaming,
            Phase::Stopped(Stop::NoReply | Stop::NoStream) => HostState::Stopped,
            Phase::Stopped(Stop::Detached) => HostState::None,
            Phase::Waiting => HostState::Waiting,
            Phase::Strings | Phase::Usb | Phase::Subcommands | Phase::WaitStream => HostState::Linking,
        };
        let l = h.learned();
        let product = l.product.get(..usize::from(l.product_len)).unwrap_or(&[]);
        let battery = h.last().map(|(f, _)| f.battery >> 4);
        let input = match (state, h.last(), h.sticks()) {
            (HostState::Streaming, Some((f, _)), Some(sticks)) => Some((f.buttons, sticks)),
            _ => None,
        };
        let firmware = l.info.map(|i| i.firmware);
        ScreenRead { state, product, battery, rate: h.rate(now), firmware, input }
    }

    /// The device went away. Its record stays until the next enumeration.
    pub fn detach(&mut self) {
        self.attached = false;
        self.asleep = false;
        if let Some(h) = self.host.as_mut() {
            h.detach();
        }
    }

    /// What the relay's restart carries to the next boot (2026-11-09,
    /// `carry.rs`): a Switch Pro device that streams. `None`: no such
    /// device, or its handshake did not end (the next boot runs it again).
    pub fn carry(&self) -> Option<SwitchCarry> {
        let h = self.host.as_ref().filter(|_| self.switch_device && self.attached)?;
        match h.phase() {
            Phase::Streaming => Some(SwitchCarry { learned: *h.learned(), counter: h.counter() }),
            Phase::Strings
            | Phase::Usb
            | Phase::Subcommands
            | Phase::WaitStream
            | Phase::Waiting
            | Phase::Stopped(_) => None,
        }
    }

    /// The device `vid:pid` goes on in the session of the boot before, at
    /// `now` (2026-11-09, the carried session): no handshake. The host
    /// waits for the first full report (`Host::resume`). With the
    /// automatic handshake off, nothing runs, as after an enumeration.
    pub fn resumed(&mut self, vid: u16, pid: u16, carry: &SwitchCarry, now: u32) {
        self.switch_device = is_switch_pro(vid, pid);
        self.attached = true;
        self.host = None;
        self.cal_given = false;
        if self.switch_device && self.auto {
            let mut h = Host::resume(now, carry.learned, carry.counter);
            h.set_rumble(self.wanted_rumble());
            self.host = Some(h);
        }
    }

    /// What the host task does now (see `Host::next`).
    pub fn next(&mut self, now: u32) -> Option<Out> {
        // The Test page's buzz ends: the rumble from before goes back.
        if let Some(t) = self.buzz_until
            && now.wrapping_sub(t) < u32::MAX / 2
        {
            self.buzz_until = None;
            self.apply_rumble();
        }
        if !self.attached {
            return None;
        }
        self.host.as_mut()?.next(now)
    }

    /// An input report of the device. `true`: a full report of a
    /// streaming controller, for the relay.
    pub fn input(&mut self, report: &[u8], now: u32) -> bool {
        let Some(h) = self.host.as_mut().filter(|_| self.attached) else { return false };
        h.input(report, now);
        let full = report.first() == Some(&padii_identity::switch_pro::input::FULL) && h.phase() == Phase::Streaming;
        if full && let Some((f, _)) = h.last() {
            // The three IMU samples of the report (about 5 ms apart).
            let peak = f.imu.iter().map(|s| gyro_rate(s.gyro)).max().unwrap_or(0);
            self.gyro_peak = self.gyro_peak.max(peak);
        }
        full
    }

    /// The last full report's buttons (bytes 3 to 5) and calibrated sticks
    /// (left X, Y, right X, Y), for the merge (2026-11-13). `None`: no
    /// full report yet.
    pub fn input_now(&self) -> Option<(u32, [i16; 4])> {
        let h = self.host.as_ref()?;
        let (f, _) = h.last()?;
        Some((f.buttons, h.sticks()?))
    }

    /// The gyro bar's level for one view of the screen (each 50 ms): the
    /// peak rate since the last view, held and falling
    /// ([`GyroBar`]).
    pub fn gyro_view(&mut self) -> u8 {
        let peak = core::mem::take(&mut self.gyro_peak);
        self.gyro_bar.step(peak)
    }

    /// The string read of `Out::ReadString` ended.
    pub fn string_read(&mut self, n: u8, bytes: Option<&[u8]>, now: u32) {
        if let Some(h) = self.host.as_mut() {
            h.string_read(n, bytes, now);
        }
    }

    /// The OUT report of `Out::Report` went, or not, at `now`.
    pub fn sent(&mut self, ok: bool, now: u32) {
        if let Some(h) = self.host.as_mut() {
            h.sent(ok, now);
        }
    }

    /// The channel's `HostSwitch` at `now`: its changes, then the record.
    pub fn request(&mut self, req: &HostSwitch, now: u32) -> HostSwitchReply {
        if let Some(auto) = req.auto
            && auto != self.auto
        {
            self.auto = auto;
            if !auto {
                self.host = None;
            } else if self.switch_device && self.attached {
                self.start(now);
            }
        }
        if let Some(r) = req.rumble {
            self.rumble = r;
            let want = self.wanted_rumble();
            if let Some(h) = self.host.as_mut() {
                h.set_rumble(want);
            }
        }
        self.reply(now)
    }

    /// The record as the channel's reply at `now`.
    pub fn reply(&self, now: u32) -> HostSwitchReply {
        let rumble = (self.rumble != NEUTRAL_RUMBLE).then_some(self.rumble);
        let Some(h) = self.host.as_ref() else {
            let state = if self.switch_device && !self.auto { SwitchState::Off } else { SwitchState::Idle };
            return HostSwitchReply { state: Some(state), rumble, ..HostSwitchReply::new(self.auto) };
        };
        let (state, stop) = state_of(h.phase());
        let l = h.learned();
        let c = h.counts();
        let mut r = HostSwitchReply {
            state: Some(state),
            stop,
            step: h.step().map(padii_identity::switch_pro::host::Step::code),
            attempts: c.attempts,
            mac: l.mac,
            firmware: l.info.map(|i| i.firmware),
            kind: l.info.map(|i| i.kind),
            product: (l.product_len > 0).then(|| HostReport::from_slice(&l.product[..usize::from(l.product_len)])),
            reports: c.reports,
            rate: h.rate(now),
            gaps: c.gaps,
            bad: c.bad,
            stick_cal: l.stick_cal.is_some(),
            imu_cal: l.imu_cal,
            rumble,
            rumbles: c.rumbles,
            resends: c.resends,
            send_failures: c.send_failures,
            ..HostSwitchReply::new(self.auto)
        };
        if let Some((f, t)) = h.last() {
            let imu = f.latest();
            r.last_ms = Some(t);
            r.buttons = Some(f.buttons);
            r.sticks = List::from_slice(&h.sticks().unwrap_or_default());
            r.raw_sticks = List::from_slice(&[f.left[0], f.left[1], f.right[0], f.right[1]]);
            r.accel = List::from_slice(&imu.accel);
            r.gyro = List::from_slice(&imu.gyro);
            r.battery = Some(f.battery);
            r.timer = Some(f.timer);
        }
        r
    }
}

/// The relay's part of the record (`HostSwitchReply.relay`): the setting
/// `added`, whether the pad `runs` as a Switch Pro in this boot, the last
/// handed report, the counts of core 0, and the host's rumble.
pub struct RelayFacts {
    pub added: Added,
    pub switch_pro: bool,
    pub handed: Option<crate::relay::Handed>,
    pub sent: (u32, u32),
}

impl SwitchHost {
    /// The relay's part of the record at `now` (ms).
    pub fn relay_record(&self, f: &RelayFacts, now: u32) -> padii_proto::HostRelay {
        let (relayed, neutral) = f.sent;
        let (rumble, rumbles) = self.relay_rumbles();
        let report = f.handed.filter(|h| h.report.is_some());
        padii_proto::HostRelay {
            added: Some(f.added),
            active: f.added == Added::Relay && f.switch_pro,
            fresh: report.is_some_and(|h| h.fresh(now).is_some()),
            age_ms: report.map(|h| now.wrapping_sub(h.time_ms)),
            relayed,
            neutral,
            rumbles,
            rumble: (rumble != NEUTRAL_RUMBLE).then_some(rumble),
        }
    }
}

/// The wire's state and stop of a phase.
fn state_of(p: Phase) -> (SwitchState, Option<SwitchStop>) {
    match p {
        Phase::Strings => (SwitchState::Strings, None),
        Phase::Usb => (SwitchState::Usb, None),
        Phase::Subcommands => (SwitchState::Subcommands, None),
        Phase::WaitStream => (SwitchState::WaitStream, None),
        Phase::Streaming => (SwitchState::Streaming, None),
        Phase::Waiting => (SwitchState::Waiting, None),
        Phase::Stopped(s) => (
            SwitchState::Stopped,
            Some(match s {
                Stop::NoReply => SwitchStop::NoReply,
                Stop::NoStream => SwitchStop::NoStream,
                Stop::Detached => SwitchStop::Detached,
            }),
        ),
    }
}
