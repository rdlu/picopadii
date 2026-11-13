//! The Switch Pro identity on core 0 (M4 part A): one
//! [`padii_identity::switch_pro::SwitchPro`] that the OUT endpoint's task
//! feeds and the input loop reads.
//!
//! - **OUT** (`main.rs`'s feedback task, and a HID SET_REPORT on EP0):
//!   [`output`] gives the report to the identity. The rumble goes into
//!   the snapshot for the rumble as light (M3 part E), as XInput's does;
//!   the player lights go into the snapshot for the OLED (later).
//! - **IN** (the input loop): [`wants_report`] says when to arm the next
//!   report, and [`next_report`] writes it. A waiting reply goes first:
//!   the host waits for it before its next request.
//!
//! **The relay** (2026-11-08, M6 part 3 step 2a; `relay.rs`). In the
//! host-port build with the global `added` at relay, the reports carry a
//! controller on the host port, not the pad's keys: each new full report
//! of the controller goes once, as it came, with the identity's timer;
//! with no fresh report a neutral one at the refresh time. An SPI read
//! of the calibration waits for the controller's calibration (at most
//! [`relay::CAL_WAIT_MS`]). The host's rumble goes to core 1
//! ([`relay::RUMBLE`]), which sends it to the controller. While a layer
//! is open on the pad (the Fn menu), the relay pauses: neutral reports
//! (owner, 2026-11-08: "Fn opens the menu, which stops the relay").
//!
//! **The merge** (2026-11-13, `merge.rs`): the reports carry the pad's
//! frame with the added controller in it, and the controller's IMU
//! samples as they came ([`Source::Merge`]). The host's rumble goes to
//! core 1 as in the relay.
//!
//! **The relay's delays** (2026-11-12, `relay_delay.rs`): each copy is
//! timed from its arrival on the host port to the IN endpoint, and to the
//! host's read ([`taken`]).
//!
//! **Latest wins** (2026-11-12, design §10.3.3): while a full report waits
//! on the IN endpoint, a newer copy of the controller's report takes its
//! place ([`replacement`], `usb::revoke_in`). A reply never gives its
//! place (`relay::replaces`).
//!
//! **The capture proxy** (stage 2, 2026-11-11; `proxy/`). In a proxy
//! boot the identity does not answer: each OUT report goes to the device
//! on the host port as it came, and each report of that device goes to
//! the host. The relay's path does not run.
//!
//! Each call takes the lock for one step of the state machine: a copy of
//! at most 64 bytes, no wait. Nothing here blocks the 1 ms input path.

use crate::relay_delay::{self, DelayClock};
use crate::{merge, proxy, relay, snapshot, zen};
use core::cell::RefCell;
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use padii_config::Added;
use padii_core::Frame;
use padii_identity::switch_pro::{
    self, Calibration, DESCRIPTORS, IMU_LEN, REPORT_LEN, Source, SwitchPro, output as out_id,
};

/// The identity and the relay's state on core 0.
struct State {
    pro: SwitchPro,
    picker: relay::Picker,
    /// What [`wants_report`] picked for [`next_report`].
    pick: relay::Pick,
    /// The arrival (µs) of the report in `pick`, if it is a copy.
    pick_arrived_us: Option<u32>,
    /// The relay's delays.
    delays: DelayClock,
    /// When the SPI reply that waits was asked for (ms), for the hold.
    spi_since: Option<u32>,
    /// The report that waits on the IN endpoint in the relay: its ID and
    /// its timer byte. `None`: none, or the host took it.
    waiting: Option<(u8, u8)>,
}

static STATE: Mutex<CriticalSectionRawMutex, RefCell<State>> = Mutex::new(RefCell::new(State {
    pro: SwitchPro::new([0x02, 0, 0, 0, 0, 0]),
    picker: relay::Picker::new(),
    pick: relay::Pick::Nothing,
    pick_arrived_us: None,
    delays: DelayClock::new(),
    spi_since: None,
    waiting: None,
}));

/// The poll interval of the report IN endpoint, in ms: the descriptor's
/// `bInterval` (the capture's 8 ms; 1 ms is the alternative, owner
/// decision 4 of `docs/m4-plan.md`).
const POLL_MS: u64 = DESCRIPTORS.interfaces[0].endpoints[0].interval as u64;

/// While the host streams, the input loop arms a report this long after
/// the host took the last one, if no change armed one before: the
/// console gets a report at each poll, and that report is at most about
/// 2 ms old (the loop sees a taken report up to 1 ms late). With a 1 ms
/// or 2 ms poll it is 0: a report is armed at once.
pub const REFRESH_US: u64 = POLL_MS.saturating_sub(2) * 1000;

/// Sets the pad's Bluetooth address from the board's unique ID
/// (`storage::unique_id`; zeros on the RP2350). Before the USB device
/// starts.
pub fn init(uid: [u8; 8]) {
    STATE.lock(|s| s.borrow_mut().pro = SwitchPro::new(switch_pro::address_from_uid(uid)));
}

/// A bus reset or a lost configuration: only the reply that waits goes.
/// The handshake, the report mode and the player lights stay
/// ([`SwitchPro::bus_reset`]).
pub fn bus_reset() {
    STATE.lock(|s| {
        let mut s = s.borrow_mut();
        s.pro.bus_reset();
        s.waiting = None;
    });
}

/// The relay runs: the host-port build, and the setting is relay. This
/// identity is the boot's, so the pad is a Switch Pro.
fn relaying() -> bool {
    cfg!(feature = "host-port") && relay::added() == Added::Relay
}

/// The relay runs in a boot of `mode`: the reports carry the added
/// controller, not the pad's frame (the input loop turns the macros off
/// then).
pub fn relay_runs(mode: crate::mode::Mode) -> bool {
    mode == crate::mode::Mode::SwitchPro && relaying()
}

/// The time for the relay: ms since the boot (the same timer as core 1's
/// host task).
#[allow(clippy::cast_possible_truncation, reason = "wraps after 49 days; the relay compares ages of 100 ms")]
fn now_ms() -> u32 {
    embassy_time::Instant::now().as_millis() as u32
}

/// The time for the relay's delays: the timer's low word in µs (the same
/// timer as core 1's host task).
#[allow(clippy::cast_possible_truncation, reason = "the low word: the delays are differences that wrap")]
fn now_us() -> u32 {
    embassy_time::Instant::now().as_micros() as u32
}

/// The input loop saw the IN packet taken: the relay's copy in it reached
/// the host (`relay_delay.rs`). Nothing outside the relay.
pub fn taken() {
    if !relaying() {
        return;
    }
    let now = now_us();
    let asked = relay_delay::asked();
    STATE.lock(|s| {
        let mut s = s.borrow_mut();
        s.waiting = None;
        if s.delays.taken(now, asked) {
            relay_delay::DELAYS.put(&s.delays);
        }
    });
}

/// An output report from the host (the ID first). Its rumble and player
/// lights go into the snapshot; its reply waits for [`next_report`]. In
/// the relay and in the merge the rumble bytes also go to core 1 for the
/// controller.
pub fn output(report: &[u8]) {
    if proxy::on() {
        proxy::from_console(report);
        return;
    }
    let (fb, vibration) = STATE.lock(|s| {
        let mut s = s.borrow_mut();
        let fb = s.pro.output(report);
        if s.pro.pending_spi().is_some() {
            s.spi_since = Some(now_ms());
        }
        (fb, s.pro.vibration_enabled())
    });
    if (relaying() || merge::runs())
        && matches!(report.first(), Some(&(out_id::RUMBLE | out_id::RUMBLE_AND_SUBCMD)))
        && let Some(bytes) = report.get(2..10).and_then(|b| <[u8; 8]>::try_from(b).ok())
    {
        // The host turned the vibration off (`48 00`): neutral.
        relay::RUMBLE.put(if vibration { bytes } else { switch_pro::NEUTRAL_RUMBLE });
    }
    if fb.rumble.is_none() && fb.led.is_none() {
        return;
    }
    snapshot::publish(|s| {
        if let Some(r) = fb.rumble {
            s.rumble = r;
        }
        if let Some(l) = fb.led {
            s.player_lights = l;
        }
    });
}

/// The input loop should arm a report now: a reply waits, or the host
/// streams and the state `changed` or the last report went
/// [`REFRESH_US`] or more ago (`stale`). In the relay: a reply waits (an
/// SPI read of the calibration may wait for it), or a new report of the
/// controller came, or no fresh one and `stale`.
pub fn wants_report(changed: bool, stale: bool) -> bool {
    if proxy::on() {
        return proxy::has_report();
    }
    if !relaying() {
        return STATE.lock(|s| {
            let s = s.borrow();
            s.pro.has_reply() || (s.pro.streaming() && (changed || stale))
        });
    }
    // The relay reads its seqlocks only when a report can go: before the
    // host's handshake each pass stays short (2026-11-09, `pace.rs`).
    let (reply, streaming) = STATE.lock(|s| {
        let s = s.borrow();
        (s.pro.has_reply(), s.pro.streaming())
    });
    if !reply && !streaming {
        return false;
    }
    // The seqlocks, out of the lock: no wait on core 1.
    let handed = match (reply, zen::layer_open()) {
        (true, _) => None,
        (false, true) => Some(relay::Handed::NONE),
        (false, false) => relay::REPORT.get(),
    };
    let cal = if reply { relay::CAL.get() } else { None };
    let now = now_ms();
    STATE.lock(|s| {
        let mut s = s.borrow_mut();
        if s.pro.has_reply() {
            // An SPI read of the calibration waits for it, a little.
            if let (Some((addr, len)), Some(since)) = (s.pro.pending_spi(), s.spi_since) {
                let c = cal.unwrap_or_default();
                if relay::hold_spi(addr, len, &c, now.wrapping_sub(since)) {
                    return false;
                }
            }
            return true;
        }
        if !s.pro.streaming() {
            return false;
        }
        let pick = s.picker.pick(handed, now, stale);
        s.pick = pick;
        s.pick_arrived_us = match pick {
            relay::Pick::Copy(..) => handed.map(|h| h.time_us),
            relay::Pick::Neutral | relay::Pick::Nothing => None,
        };
        pick != relay::Pick::Nothing
    })
}

/// The next report for `f` in `out`: the waiting reply, else a full
/// report while the host streams. `false`: nothing to send. In the relay
/// the reports carry the controller (see [`wants_report`]). `imu`: the
/// merge's IMU samples for a full report (`None`: zeros).
pub fn next_report(f: &Frame, imu: Option<&[u8; IMU_LEN]>, out: &mut [u8; REPORT_LEN]) -> bool {
    if proxy::on() {
        return proxy::take_report(out);
    }
    if !relaying() {
        // The default build has no merge: its pass stays as it was.
        if !cfg!(feature = "host-port") {
            return STATE.lock(|s| s.borrow_mut().pro.next_report(f, out));
        }
        return STATE.lock(|s| s.borrow_mut().pro.next_report_from(Source::Merge { frame: f, imu }, out));
    }
    let cal = relay::CAL.get().map_or(Calibration::default(), |c| c.cal);
    let latest = if zen::layer_open() { None } else { relay::REPORT.get() };
    let asked = relay_delay::asked();
    STATE.lock(|s| {
        let mut s = s.borrow_mut();
        let reply = s.pro.has_reply();
        let pick = core::mem::replace(&mut s.pick, relay::Pick::Nothing);
        let arrived = s.pick_arrived_us.take();
        // The replies carry the controller's state: the latest report.
        let state = latest.and_then(|h| h.fresh(now_ms()).copied());
        let report = match pick {
            relay::Pick::Copy(_, r) if !reply => Some(r),
            relay::Pick::Copy(..) | relay::Pick::Neutral | relay::Pick::Nothing => state,
        };
        let src = Source::Relay { report: report.as_ref(), cal: &cal };
        let sent = s.pro.next_report_from(src, out);
        if sent && !reply {
            s.picker.sent(pick);
            relay::count_sent(matches!(pick, relay::Pick::Copy(..)));
        }
        // The input loop arms the report at once: the copy's time to the
        // endpoint (a reply or a neutral report: no copy waits).
        if sent {
            let copy = match pick {
                relay::Pick::Copy(..) if !reply => arrived,
                relay::Pick::Copy(..) | relay::Pick::Neutral | relay::Pick::Nothing => None,
            };
            if s.delays.armed(copy, now_us(), asked) {
                relay_delay::DELAYS.put(&s.delays);
            }
            s.waiting = Some((out[0], out[1]));
        }
        if !s.pro.has_reply() {
            s.spi_since = None;
        }
        sent
    })
}

/// A copy that takes the place of the report that waits on the IN
/// endpoint ([`replacement`]), until it is armed ([`replaced`]).
pub struct Replacement {
    pick: relay::Pick,
    /// The arrival (µs) of the controller's report.
    arrived_us: u32,
}

/// Latest wins (2026-11-12): while a report waits on the IN endpoint in
/// the relay, a newer copy of the controller's report for its place, in
/// `out`, with the timer of the one that waits. `None`: the one that
/// waits stays (no newer report, a reply, the relay paused, not the relay;
/// `relay::replaces`). The input loop then revokes the one that waits and
/// arms `out` (`usb::revoke_in`), and calls [`replaced`].
pub fn replacement(out: &mut [u8; REPORT_LEN]) -> Option<Replacement> {
    if !relaying() || proxy::on() || zen::layer_open() {
        return None;
    }
    // The seqlock only when a full report waits: few loads in each pass.
    let full = STATE.lock(|s| s.borrow().waiting.is_some_and(|(id, _)| id == switch_pro::input::FULL));
    if !full {
        return None;
    }
    let handed = relay::REPORT.get();
    let now = now_ms();
    STATE.lock(|s| {
        let s = s.borrow();
        let (id, timer) = s.waiting?;
        let pick = s.picker.pick(handed, now, false);
        if !s.pro.streaming() || !relay::replaces(Some(id), s.pro.has_reply(), pick) {
            return None;
        }
        let relay::Pick::Copy(_, r) = pick else { return None };
        *out = switch_pro::relay_copy(&r, timer);
        Some(Replacement { pick, arrived_us: handed.map_or(0, |h| h.time_us) })
    })
}

/// The copy of `r` is on the IN endpoint in the place of the one that
/// waited: it counts as sent, with its delays (`relay_delay.rs`).
pub fn replaced(r: Replacement) {
    let asked = relay_delay::asked();
    let now = now_us();
    STATE.lock(|s| {
        let mut s = s.borrow_mut();
        s.picker.sent(r.pick);
        relay::count_sent(true);
        if s.delays.replaced(r.arrived_us, now, asked) {
            relay_delay::DELAYS.put(&s.delays);
        }
    });
}

/// The report has the buttons in it (not the `81` reply).
pub fn has_state(report: &[u8]) -> bool {
    switch_pro::has_state(report)
}
