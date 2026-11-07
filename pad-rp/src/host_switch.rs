//! The Switch host's pure part (M6 part 3, 2026-11-07; design §10.3.2):
//! which devices get the Switch handshake, the automatic handshake and the
//! rumble that the channel sets, and the record as the channel's
//! `HostSwitchReply`. The handshake itself is `pad_identity::switch_pro::
//! host::Host`. The host task (`host_port.rs`, core 1) owns one
//! [`SwitchHost`] in a static; the config service reads it on the same
//! core. Nothing here goes to core 0.

use pad_identity::switch_pro::host::{Host, Out, Phase, Stop};
use pad_proto::host_switch::NEUTRAL_RUMBLE;
use pad_proto::{HostReport, HostSwitch, HostSwitchReply, List, SwitchState, SwitchStop};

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
}

impl Default for SwitchHost {
    fn default() -> Self {
        Self::new()
    }
}

impl SwitchHost {
    pub const fn new() -> Self {
        Self { host: None, switch_device: false, attached: false, auto: true, rumble: NEUTRAL_RUMBLE }
    }

    /// A device enumerated at `now`: a Switch Pro device starts the
    /// handshake, if it is on. Each enumeration starts it from the
    /// beginning (a re-enumeration in the middle of a handshake too).
    pub fn enumerated(&mut self, vid: u16, pid: u16, now: u32) {
        self.switch_device = is_switch_pro(vid, pid);
        self.attached = true;
        self.host = None;
        if self.switch_device && self.auto {
            self.start(now);
        }
    }

    fn start(&mut self, now: u32) {
        let mut h = Host::new(now);
        h.set_rumble(self.rumble, now);
        self.host = Some(h);
    }

    /// The device went away. Its record stays until the next enumeration.
    pub fn detach(&mut self) {
        self.attached = false;
        if let Some(h) = self.host.as_mut() {
            h.detach();
        }
    }

    /// What the host task does now (see `Host::next`).
    pub fn next(&mut self, now: u32) -> Option<Out> {
        if !self.attached {
            return None;
        }
        self.host.as_mut()?.next(now)
    }

    /// An input report of the device.
    pub fn input(&mut self, report: &[u8], now: u32) {
        if let Some(h) = self.host.as_mut().filter(|_| self.attached) {
            h.input(report, now);
        }
    }

    /// The string read of `Out::ReadString` ended.
    pub fn string_read(&mut self, n: u8, bytes: Option<&[u8]>, now: u32) {
        if let Some(h) = self.host.as_mut() {
            h.string_read(n, bytes, now);
        }
    }

    /// The OUT report of `Out::Report` went, or not.
    pub fn sent(&mut self, ok: bool) {
        if let Some(h) = self.host.as_mut() {
            h.sent(ok);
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
            if let Some(h) = self.host.as_mut() {
                h.set_rumble(r, now);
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
            step: h.step().map(pad_identity::switch_pro::host::Step::code),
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

/// The wire's state and stop of a phase.
fn state_of(p: Phase) -> (SwitchState, Option<SwitchStop>) {
    match p {
        Phase::Strings => (SwitchState::Strings, None),
        Phase::Status => (SwitchState::Status, None),
        Phase::Usb => (SwitchState::Usb, None),
        Phase::Subcommands => (SwitchState::Subcommands, None),
        Phase::WaitStream => (SwitchState::WaitStream, None),
        Phase::Streaming => (SwitchState::Streaming, None),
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
