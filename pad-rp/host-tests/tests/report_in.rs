//! The report IN endpoint (`report_in.rs`, decision 2026-12-11): a halt
//! change or a new enable drops the armed report with no read, and the
//! input loop must not count it as taken.
//!
//! [`Endpoint`] acts as embassy-rp git main's buffer control of a
//! single-buffered IN endpoint (`embassy-rp/src/usb/device.rs`,
//! `set_endpoint_stalled` and `endpoint_set_enabled`): a halt, a clear
//! and an enable write the whole register, so `AVAILABLE` goes off. With
//! embassy-rp 0.10 and our patch, the clear kept the armed report.
//! [`Pad`] is the input loop's bookkeeping, as in `main.rs`.

use pad_rp_host_tests::mode::REPORT_EP;
use pad_rp_host_tests::report_in::{self, Seen, Verdict, judge};
use pad_rp_host_tests::wake::StickyHome;

/// The buffer control of the report endpoint, and the capture wrapper's
/// change mark.
struct Endpoint {
    enabled: bool,
    stall: bool,
    /// `AVAILABLE`: the armed report, if one is armed.
    armed: Option<u8>,
    /// What the host got.
    host: Vec<u8>,
    changed: bool,
}

impl Endpoint {
    fn configured() -> Self {
        Self { enabled: true, stall: false, armed: None, host: Vec::new(), changed: false }
    }

    /// The host polls the endpoint: it takes the armed report.
    fn poll(&mut self) {
        if self.stall {
            return;
        }
        if let Some(r) = self.armed.take() {
            self.host.push(r);
        }
    }

    /// SET_FEATURE(ENDPOINT_HALT): `ctrl.write(|w| w.set_stall(true))`.
    fn halt(&mut self) {
        self.stall = true;
        self.armed = None;
        self.changed = true;
    }

    /// CLEAR_FEATURE(ENDPOINT_HALT), also on an endpoint that is not
    /// halted: `ctrl.write(|w| w.set_pid(0, true))`.
    fn clear_halt(&mut self) {
        self.stall = false;
        self.armed = None;
        self.changed = true;
    }

    /// SET_CONFIGURATION or SET_INTERFACE: the driver enables the
    /// endpoint again and writes the buffer control.
    fn enable_again(&mut self) {
        self.enabled = true;
        self.armed = None;
        self.changed = true;
    }

    /// The input pass's read (`usb::report_in`).
    fn seen(&mut self) -> Seen {
        let changed = core::mem::take(&mut self.changed);
        Seen { enabled: self.enabled, halted: self.stall, free: self.armed.is_none(), changed }
    }
}

/// The input loop's state between passes (`main.rs`, `input_task`).
#[derive(Default)]
struct Pad {
    sent: Option<u8>,
    in_flight: bool,
    taken: u32,
    sticky_home: StickyHome,
}

/// Home in a report.
const HOME: u8 = 0x10;

impl Pad {
    /// One pass with the input `state`: the verdict, then a report when
    /// the state changed.
    fn pass(&mut self, ep: &mut Endpoint, state: u8) -> Verdict {
        self.sticky_home.pass(state & HOME != 0, false);
        let v = judge(self.in_flight, ep.seen());
        match v {
            Verdict::Closed => {
                self.sent = None;
                self.in_flight = false;
                self.sticky_home.dropped();
                return v;
            }
            Verdict::Dropped => {
                self.sent = None;
                self.in_flight = false;
                self.sticky_home.dropped();
            }
            Verdict::Taken => {
                self.in_flight = false;
                self.sticky_home.taken();
                self.taken += 1;
            }
            Verdict::Waiting | Verdict::Idle => {}
        }
        let state = if self.sticky_home.holds() { state | HOME } else { state };
        if !self.in_flight && self.sent != Some(state) {
            assert!(ep.armed.is_none(), "a write to an armed buffer waits");
            ep.armed = Some(state);
            self.sent = Some(state);
            self.in_flight = true;
            self.sticky_home.armed(state & HOME != 0);
        }
        v
    }
}

const A: u8 = 0x01;

/// The finding's scenario: the host resets the pipe (a CLEAR on an
/// endpoint that is not halted) while the release of A waits. The host
/// still gets the release.
#[test]
fn a_clear_on_an_endpoint_not_halted_sends_the_report_again() {
    let mut ep = Endpoint::configured();
    let mut pad = Pad::default();
    pad.pass(&mut ep, A);
    ep.poll();
    assert_eq!(pad.pass(&mut ep, 0), Verdict::Taken);
    // The release of A is armed; the host clears the halt first.
    ep.clear_halt();
    assert_eq!(pad.pass(&mut ep, 0), Verdict::Dropped);
    assert_eq!(pad.taken, 1, "the dropped report is not a take");
    ep.poll();
    assert_eq!(ep.host, [A, 0]);
}

/// A halt and its clear both between two passes: the pass sees no halt,
/// but the report is gone.
#[test]
fn a_halt_and_a_clear_between_two_passes_send_the_report_again() {
    let mut ep = Endpoint::configured();
    let mut pad = Pad::default();
    pad.pass(&mut ep, A);
    ep.halt();
    ep.clear_halt();
    assert_eq!(pad.pass(&mut ep, A), Verdict::Dropped);
    ep.poll();
    assert_eq!(ep.host, [A]);
    assert_eq!(pad.pass(&mut ep, A), Verdict::Taken);
}

/// A halt that a pass sees: nothing is armed while it lasts (the write
/// would wait), and the state goes out after the clear.
#[test]
fn a_halt_closes_the_endpoint_until_the_clear() {
    let mut ep = Endpoint::configured();
    let mut pad = Pad::default();
    pad.pass(&mut ep, A);
    ep.halt();
    assert_eq!(pad.pass(&mut ep, A), Verdict::Closed);
    assert_eq!(pad.pass(&mut ep, 0), Verdict::Closed);
    assert_eq!(ep.armed, None);
    ep.clear_halt();
    assert_eq!(pad.pass(&mut ep, 0), Verdict::Dropped);
    ep.poll();
    assert_eq!(ep.host, [0]);
}

/// SET_CONFIGURATION or SET_INTERFACE on a configured pad: the endpoint
/// stays enabled, but the armed report is gone.
#[test]
fn an_enable_again_sends_the_report_again() {
    let mut ep = Endpoint::configured();
    let mut pad = Pad::default();
    pad.pass(&mut ep, A);
    ep.enable_again();
    assert_eq!(pad.pass(&mut ep, A), Verdict::Dropped);
    ep.poll();
    assert_eq!(ep.host, [A]);
}

/// The Home of a wake stays until the host takes a report with it: a
/// CLEAR that drops the report does not end the wait.
#[test]
fn a_dropped_home_report_keeps_home_for_the_next() {
    let mut ep = Endpoint::configured();
    let mut pad = Pad::default();
    // A short tap of Home: down, armed, then up before the host polls.
    pad.pass(&mut ep, HOME);
    ep.clear_halt();
    pad.pass(&mut ep, 0);
    assert!(pad.sticky_home.holds());
    ep.poll();
    assert_eq!(ep.host, [HOME]);
    assert_eq!(pad.pass(&mut ep, 0), Verdict::Taken);
    assert!(!pad.sticky_home.holds());
    ep.poll();
    assert_eq!(ep.host, [HOME, 0]);
}

/// A CLEAR after the host took the report, before the pass saw it: the
/// host gets the same state twice, which is harmless.
#[test]
fn a_clear_after_a_take_sends_the_state_twice() {
    let mut ep = Endpoint::configured();
    let mut pad = Pad::default();
    pad.pass(&mut ep, A);
    ep.poll();
    ep.clear_halt();
    assert_eq!(pad.pass(&mut ep, A), Verdict::Dropped);
    ep.poll();
    assert_eq!(ep.host, [A, A]);
}

/// The plain cases, as before: a take, a wait, and no report.
#[test]
fn a_free_buffer_with_no_change_is_a_take() {
    let open = Seen { enabled: true, halted: false, free: true, changed: false };
    assert_eq!(judge(true, open), Verdict::Taken);
    assert_eq!(judge(false, open), Verdict::Idle);
    assert_eq!(judge(true, Seen { free: false, ..open }), Verdict::Waiting);
    // A report armed after the change is live.
    assert_eq!(judge(true, Seen { free: false, changed: true, ..open }), Verdict::Waiting);
    assert_eq!(judge(true, Seen { enabled: false, ..open }), Verdict::Closed);
    assert_eq!(judge(true, Seen { halted: true, changed: true, ..open }), Verdict::Closed);
}

/// The capture wrapper's change mark: only the report endpoint counts, and the
/// input loop reads it once.
#[test]
fn the_change_mark_is_for_the_report_endpoint_only() {
    assert!(!report_in::take_changed());
    report_in::changed(0x01);
    report_in::changed(0x82);
    report_in::changed(0x80);
    assert!(!report_in::take_changed());
    report_in::changed(REPORT_EP);
    assert!(report_in::take_changed());
    assert!(!report_in::take_changed());
}
