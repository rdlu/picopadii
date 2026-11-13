//! The relay (M6 part 3 step 2a, owner 2026-11-07 and 2026-11-08; design
//! §10.3.3): the pad sends a copy of the full report of a Switch Pro
//! controller on its host port, as its own Switch Pro identity.
//!
//! **The handoffs between the cores** (design option A, a seqlock). One
//! writer each, and the reader never waits:
//!
//! - [`REPORT`] (core 1 → core 0): the latest full report `0x30` (64
//!   bytes), with its time. Core 1's host task writes it at each full
//!   report of a streaming controller, and clears it at a detach.
//! - [`CAL`] (core 1 → core 0): the controller's calibration (SPI
//!   `0x6020`, `0x603D`), for the identity's SPI replies.
//! - [`RUMBLE`] (core 0 → core 1): the host's last rumble bytes (report
//!   `0x10` or `0x01`), with a count. Core 1 sends them to the controller.
//! - [`ADDED`]: the global `added`; core 1's config service writes it.
//!
//! A [`SeqLock`] write makes the sequence number odd, writes the words,
//! then makes it even. A read that sees an odd number, or two numbers
//! that differ, is torn: the reader drops it and tries at its next pass.
//! At 83 reports a second, a pass of core 0 (50 µs) nearly never meets a
//! write (a few µs).
//!
//! **The mode.** Relay restarts the pad as a Switch Pro for that boot (a
//! one-boot mode); off goes back to the boot mode ([`restart_for`]). The
//! mode before the relay goes through the restart in the hand-off
//! (`handoff.rs`, `back`).
//!
//! Pure: no hardware types. The host tests include this file.

// The default build has no host task: core 1's writers and the screen's
// states are not used there (`added` is off).
#![cfg_attr(
    not(feature = "host-port"),
    allow(dead_code, reason = "the default build has no host port: only core 0's reads run")
)]

use crate::mode::Mode;
use core::sync::atomic::{AtomicU8, AtomicU32, Ordering, fence};
use padii_config::Added;
use padii_identity::switch_pro::{Calibration, REPORT_LEN};

/// A report this old or older is not fresh: the relay sends neutral
/// reports (the step 2 design, decision 6).
pub const FRESH_MS: u32 = 100;
/// The relay holds an SPI reply of the calibration until the controller's
/// calibration comes, at most this long after the request. hid-nintendo
/// waits 1 s for each reply (`joycon_send_subcmd`, `HZ`).
pub const CAL_WAIT_MS: u32 = 800;

/// The host port as the screen shows it (2026-11-08, for step 2b: the
/// sidebar mark, the banners and the relay screen).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HostState {
    /// No device.
    None,
    /// A device that is not a controller (a keyboard), or the automatic
    /// handshake is off.
    Device,
    /// The handshake runs (the mark blinks).
    Linking,
    /// A controller streams.
    Streaming,
    /// The handshake stopped (no reply, no stream).
    Stopped,
    /// The device enumerated, but it takes no first command or does not
    /// answer one (2026-11-12): the host waits for it (the 8BitDo USB
    /// Adapter 2 with no linked controller).
    Waiting,
    /// A device is on the port, but it does not answer its enumeration
    /// (2026-11-12): a genuine Pro Controller that sleeps until a button
    /// press. The host tries again at a slow pace.
    Asleep,
}

// --- the seqlock -------------------------------------------------------------

/// `N` words with one writer; a read never waits (module notes).
pub struct SeqLock<const N: usize> {
    seq: AtomicU32,
    words: [AtomicU32; N],
}

impl<const N: usize> Default for SeqLock<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> SeqLock<N> {
    pub const fn new() -> Self {
        Self { seq: AtomicU32::new(0), words: [const { AtomicU32::new(0) }; N] }
    }

    /// The writer: the start of a write (the number goes odd).
    pub fn begin(&self) {
        let s = self.seq.load(Ordering::Relaxed);
        self.seq.store(s.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
    }

    /// The writer, between [`Self::begin`] and [`Self::end`]: word `i`.
    pub fn put(&self, i: usize, v: u32) {
        if let Some(w) = self.words.get(i) {
            w.store(v, Ordering::Relaxed);
        }
    }

    /// The writer: the end of a write (the number goes even).
    pub fn end(&self) {
        let s = self.seq.load(Ordering::Relaxed);
        self.seq.store(s.wrapping_add(1), Ordering::Release);
    }

    /// The writer: all the words at once.
    pub fn write(&self, words: &[u32; N]) {
        self.begin();
        for (i, w) in words.iter().enumerate() {
            self.put(i, *w);
        }
        self.end();
    }

    /// The sequence number now: one load. A reader compares it with the
    /// number of its last copy and skips [`Self::read`] when they are the
    /// same (the merge, 2026-11-13: core 0 runs 1000 passes a second, the
    /// controller sends 60 to 250 reports).
    pub fn seq(&self) -> u32 {
        self.seq.load(Ordering::Acquire)
    }

    /// The words and their sequence number (even, +2 for each write), or
    /// `None` for a torn read.
    pub fn read(&self) -> Option<(u32, [u32; N])> {
        let s1 = self.seq.load(Ordering::Acquire);
        if s1 & 1 != 0 {
            return None;
        }
        let words = core::array::from_fn(|i| self.words[i].load(Ordering::Relaxed));
        fence(Ordering::Acquire);
        let s2 = self.seq.load(Ordering::Relaxed);
        (s1 == s2).then_some((s1, words))
    }
}

fn to_words<const W: usize>(bytes: &[u8]) -> [u32; W] {
    core::array::from_fn(|i| {
        let mut b = [0u8; 4];
        for (j, o) in b.iter_mut().enumerate() {
            *o = bytes.get(4 * i + j).copied().unwrap_or(0);
        }
        u32::from_le_bytes(b)
    })
}

/// Four bytes at a time: core 0 decodes a report at each pass of the
/// relay, which must stay short (2026-11-09, `pace.rs`).
fn to_bytes<const B: usize>(words: &[u32]) -> [u8; B] {
    let mut out = [0u8; B];
    for (o, w) in out.chunks_mut(4).zip(words) {
        let n = o.len();
        o.copy_from_slice(&w.to_le_bytes()[..n]);
    }
    out
}

// --- the report: core 1 → core 0 ---------------------------------------------

const REPORT_WORDS: usize = REPORT_LEN / 4;
/// The words after the report's: its time in ms, a flag word (1: a
/// report), its time in µs (the relay's delays, `relay_delay.rs`).
const REPORT_BOX_WORDS: usize = REPORT_WORDS + 3;
/// The report's words, its time, a flag word (1: a report), its time in µs.
pub struct ReportBox(SeqLock<REPORT_BOX_WORDS>);

/// A read of [`ReportBox`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Handed {
    /// Goes up with each write.
    pub seq: u32,
    /// The full report; `None`: none (no controller streams).
    pub report: Option<[u8; REPORT_LEN]>,
    /// When it came, in ms since the boot.
    pub time_ms: u32,
    /// When it came, in µs: the timer's low word (it wraps).
    pub time_us: u32,
}

impl Handed {
    /// No report: the relay pauses (a layer is open on the pad).
    pub const NONE: Self = Self { seq: 0, report: None, time_ms: 0, time_us: 0 };

    /// The report, if it came less than [`FRESH_MS`] before `now_ms`.
    pub fn fresh(&self, now_ms: u32) -> Option<&[u8; REPORT_LEN]> {
        self.report.as_ref().filter(|_| now_ms.wrapping_sub(self.time_ms) < FRESH_MS)
    }
}

impl Default for ReportBox {
    fn default() -> Self {
        Self::new()
    }
}

impl ReportBox {
    pub const fn new() -> Self {
        Self(SeqLock::new())
    }

    /// Core 1: a full report came at `now_ms`, or `now_us` in the timer's
    /// low word (at most 64 bytes; a shorter one is padded with zeros).
    pub fn put(&self, report: &[u8], now_ms: u32, now_us: u32) {
        let mut w = [0u32; REPORT_BOX_WORDS];
        w[..REPORT_WORDS].copy_from_slice(&to_words::<REPORT_WORDS>(report));
        w[REPORT_WORDS] = now_ms;
        w[REPORT_WORDS + 1] = 1;
        w[REPORT_WORDS + 2] = now_us;
        self.0.write(&w);
    }

    /// Core 1: no report any more (a detach, a new device).
    pub fn clear(&self, now_ms: u32) {
        let mut w = [0u32; REPORT_BOX_WORDS];
        w[REPORT_WORDS] = now_ms;
        self.0.write(&w);
    }

    /// The last report; `None`: a torn read.
    pub fn get(&self) -> Option<Handed> {
        let (seq, w) = self.0.read()?;
        let report = (w[REPORT_WORDS + 1] & 1 != 0).then(|| to_bytes::<REPORT_LEN>(&w[..REPORT_WORDS]));
        Some(Handed { seq, report, time_ms: w[REPORT_WORDS], time_us: w[REPORT_WORDS + 2] })
    }

    /// The seqlock, for the tests of a torn read.
    #[allow(dead_code, reason = "the host tests of a torn read")]
    pub const fn lock(&self) -> &SeqLock<REPORT_BOX_WORDS> {
        &self.0
    }
}

// --- the calibration: core 1 → core 0 ----------------------------------------

/// The calibration's words: IMU 24 bytes (6), sticks 18 bytes (5), flags.
pub struct CalBox(SeqLock<12>);

const CAL_IMU: u32 = 1;
const CAL_STICKS: u32 = 2;
/// The handshake is past the SPI reads: what is not known now will not come.
const CAL_FINAL: u32 = 4;

/// A read of [`CalBox`].
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct CalRead {
    pub cal: Calibration,
    /// The handshake is past the SPI reads.
    pub done: bool,
}

impl Default for CalBox {
    fn default() -> Self {
        Self::new()
    }
}

impl CalBox {
    pub const fn new() -> Self {
        Self(SeqLock::new())
    }

    /// Core 1: the calibration of the controller; `done`: no more will
    /// come for this attach.
    pub fn put(&self, cal: &Calibration, done: bool) {
        let mut w = [0u32; 12];
        if let Some(imu) = &cal.imu {
            w[..6].copy_from_slice(&to_words::<6>(imu));
            w[11] |= CAL_IMU;
        }
        if let Some(s) = &cal.sticks {
            w[6..11].copy_from_slice(&to_words::<5>(s));
            w[11] |= CAL_STICKS;
        }
        if done {
            w[11] |= CAL_FINAL;
        }
        self.0.write(&w);
    }

    /// The last calibration; `None`: a torn read.
    pub fn get(&self) -> Option<CalRead> {
        let (_, w) = self.0.read()?;
        let f = w[11];
        let cal = Calibration {
            imu: (f & CAL_IMU != 0).then(|| to_bytes::<24>(&w[..6])),
            sticks: (f & CAL_STICKS != 0).then(|| to_bytes::<18>(&w[6..11])),
        };
        Some(CalRead { cal, done: f & CAL_FINAL != 0 })
    }
}

/// Whether the relay holds the SPI reply of a read of `len` bytes at
/// `addr` (2026-11-08): it covers the calibration, the calibration is
/// not complete and the handshake has not passed the SPI reads, and the
/// request waited less than [`CAL_WAIT_MS`]. The host then gets the
/// controller's calibration, not the pad's own, when the pad's relay boot
/// is faster than the controller's handshake.
pub fn hold_spi(addr: u32, len: u8, cal: &CalRead, waited_ms: u32) -> bool {
    Calibration::covers(addr, len) && !cal.cal.complete() && !cal.done && waited_ms < CAL_WAIT_MS
}

// --- the rumble: core 0 → core 1 ---------------------------------------------

/// The host's rumble: 8 bytes (2 words) and a count (1 word).
pub struct RumbleBox(SeqLock<3>);

impl Default for RumbleBox {
    fn default() -> Self {
        Self::new()
    }
}

impl RumbleBox {
    pub const fn new() -> Self {
        Self(SeqLock::new())
    }

    /// Core 0: the host sent `bytes`. The count goes up by one.
    pub fn put(&self, bytes: [u8; 8]) {
        let count = self.0.read().map_or(0, |(_, w)| w[2]);
        let w = to_words::<2>(&bytes);
        self.0.write(&[w[0], w[1], count.wrapping_add(1)]);
    }

    /// The last rumble and its count; `None`: a torn read.
    pub fn get(&self) -> Option<([u8; 8], u32)> {
        let (_, w) = self.0.read()?;
        Some((to_bytes::<8>(&w[..2]), w[2]))
    }
}

// --- the statics ---------------------------------------------------------------

/// The controller's last full report (core 1 writes).
pub static REPORT: ReportBox = ReportBox::new();
/// The controller's calibration (core 1 writes).
pub static CAL: CalBox = CalBox::new();
/// The host's rumble (core 0 writes).
pub static RUMBLE: RumbleBox = RumbleBox::new();
/// The global `added` (core 1's config service writes; `main` once before
/// core 1 starts).
static ADDED: AtomicU8 = AtomicU8::new(0);
/// The copies and the neutral reports that core 0 sent (core 0 writes).
static RELAYED: AtomicU32 = AtomicU32::new(0);
static NEUTRAL: AtomicU32 = AtomicU32::new(0);

const fn added_code(a: Added) -> u8 {
    match a {
        Added::Off => 0,
        Added::Merge => 1,
        Added::Relay => 2,
    }
}

const fn added_of(c: u8) -> Added {
    match c {
        1 => Added::Merge,
        2 => Added::Relay,
        _ => Added::Off,
    }
}

/// The setting that runs: a build with no host port ignores it (off).
pub const fn effective(a: Added) -> Added {
    if cfg!(feature = "host-port") { a } else { Added::Off }
}

/// Core 1 (and `main` before core 1 starts): the setting.
pub fn set_added(a: Added) {
    ADDED.store(added_code(effective(a)), Ordering::Relaxed);
}

/// The setting, on any core.
pub fn added() -> Added {
    added_of(ADDED.load(Ordering::Relaxed))
}

/// Core 0: one report went: a copy or a neutral one.
pub fn count_sent(copy: bool) {
    let c = if copy { &RELAYED } else { &NEUTRAL };
    c.store(c.load(Ordering::Relaxed).wrapping_add(1), Ordering::Relaxed);
}

/// The copies and the neutral reports sent since the boot.
pub fn sent_counts() -> (u32, u32) {
    (RELAYED.load(Ordering::Relaxed), NEUTRAL.load(Ordering::Relaxed))
}

// --- core 0: what goes next ------------------------------------------------------

/// What the relay sends at a poll.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick {
    /// A copy of this report (one not sent yet).
    Copy(u32, [u8; REPORT_LEN]),
    /// A neutral report: no fresh report.
    Neutral,
    /// Nothing new.
    Nothing,
}

/// Core 0's view of the relay: which report went last.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Picker {
    sent: Option<u32>,
}

impl Picker {
    pub const fn new() -> Self {
        Self { sent: None }
    }

    /// What to send now, from the read `h` (`None`: torn, so nothing new
    /// this pass). A fresh report not sent yet goes once: each report of
    /// the controller once, so no IMU sample goes twice. With no fresh
    /// report, a neutral report when `stale` (the identity's refresh time
    /// since the last report went).
    pub fn pick(&self, h: Option<Handed>, now_ms: u32, stale: bool) -> Pick {
        let Some(h) = h else { return Pick::Nothing };
        match h.fresh(now_ms) {
            Some(r) if self.sent != Some(h.seq) => Pick::Copy(h.seq, *r),
            Some(_) => Pick::Nothing,
            None if stale => Pick::Neutral,
            None => Pick::Nothing,
        }
    }

    /// The report of `p` went.
    pub fn sent(&mut self, p: Pick) {
        if let Pick::Copy(seq, _) = p {
            self.sent = Some(seq);
        }
    }
}

// --- core 0: latest wins on the IN endpoint ------------------------------------------

/// Whether a newer copy takes the place of the report that waits on the IN
/// endpoint (latest wins, 2026-11-12; design §10.3.3, "Latest wins").
///
/// The S16's IN endpoint holds one report, and the host reads it each
/// `bInterval` (8 ms). A controller that sends faster (the 8BitDo USB
/// Adapter 2: about 135 reports a second) had each copy wait behind the
/// one in the buffer: a full read added. Now the newest copy goes:
///
/// - `waiting`: the ID of the report that waits (`None`: none waits). Only
///   a full report (`0x30`, a copy or a neutral report) gives its place.
///   A subcommand reply (`0x21`) or a USB reply (`0x81`) never does: the
///   host waits for it.
/// - `reply`: the identity has a reply that waits to go next. It goes
///   after the one in the buffer; no copy goes in its place.
/// - `pick`: [`Picker::pick`] with no refresh (`stale` false): a fresh
///   report not sent yet.
pub fn replaces(waiting: Option<u8>, reply: bool, pick: Pick) -> bool {
    let full = waiting == Some(padii_identity::switch_pro::input::FULL);
    match pick {
        Pick::Copy(..) => full && !reply,
        Pick::Neutral | Pick::Nothing => false,
    }
}

// --- the mode ----------------------------------------------------------------------

/// The mode at a plug-in, and the mode to go back to when the relay goes
/// off. A boot key wins (the relay then waits: the pad is not a Switch Pro).
/// Else with `added` relay the pad is a Switch Pro, and goes back to the
/// plug-in mode without the relay.
pub fn plug_in(added: Added, boot_key: Option<Mode>, profile: Option<Mode>, default: Mode) -> (Mode, Option<Mode>) {
    if let Some(m) = boot_key {
        return (m, None);
    }
    let normal = crate::config::plug_in_mode(None, profile, default);
    match effective(added) {
        Added::Relay if normal != Mode::SwitchPro => (Mode::SwitchPro, Some(normal)),
        Added::Relay | Added::Off | Added::Merge => (normal, None),
    }
}

/// The host port runs with this setting (gate 4 of the host port's
/// default build, 2026-11-12): off stops it. With off, the host task
/// does not take its PIO, and core 1 samples no line and runs no frame
/// clock. A build with no host port: never.
pub const fn port_runs(added: Added) -> bool {
    match effective(added) {
        Added::Off => false,
        Added::Merge | Added::Relay => true,
    }
}

/// After `added` changed: the restart that the change needs, with the
/// mode to go back to later. `running`: this boot's mode; `back`: the mode
/// before the relay, if this boot is a relay boot; `port_on`: the host
/// port runs in this boot.
///
/// - Relay on, not a Switch Pro: restart as a Switch Pro, back to `running`.
/// - Relay on, a Switch Pro already: no restart (the relay starts now).
/// - Relay off (off or merge) in a relay boot: restart in `back`.
/// - Off while the port runs (2026-11-12): restart in `running`. The
///   restart stops the port: its task and PIO cannot stop otherwise.
/// - Else: no restart. A port that does not run starts with no restart.
pub fn restart_for(added: Added, running: Mode, back: Option<Mode>, port_on: bool) -> Option<(Mode, Option<Mode>)> {
    match effective(added) {
        Added::Relay if running != Mode::SwitchPro => Some((Mode::SwitchPro, Some(running))),
        Added::Relay => None,
        Added::Merge => back.map(|m| (m, None)),
        Added::Off => back.or(port_on.then_some(running)).map(|m| (m, None)),
    }
}

/// A restart carries the host port's session (2026-11-09; every restart
/// into the firmware since 2026-11-13) only when the port runs after the
/// restart: not to off (2026-11-12). `session`: the port has a session to
/// carry now.
pub const fn carries(added: Added, session: bool) -> bool {
    session && port_runs(added)
}

/// The relay's restart waits until the channel had no request for this
/// long (2026-11-09): a client's write goes on after its `Apply` (a
/// `Save`, a read back), and the restart cuts it otherwise. padii-client
/// collects each reply within 5 ms.
pub const RESTART_QUIET_MS: u64 = 300;
/// The relay's restart comes at most this long after the change, also
/// when requests keep coming.
pub const RESTART_MAX_MS: u64 = 2000;

/// The wait, in ms, before the restart of a relay change made at
/// `changed_ms`; 0: restart now. `last_request_ms`: the time of the
/// channel's last served request. Quiet means [`RESTART_QUIET_MS`] with no
/// request after the change, and the wait is at most [`RESTART_MAX_MS`].
pub fn restart_wait(changed_ms: u64, last_request_ms: u64, now_ms: u64) -> u64 {
    let quiet = last_request_ms.max(changed_ms).saturating_add(RESTART_QUIET_MS);
    let latest = changed_ms.saturating_add(RESTART_MAX_MS);
    quiet.min(latest).saturating_sub(now_ms)
}

/// The carried session before the relay's restart (2026-11-09, design
/// §10.3.4): the restart waits at most this long for the host task's
/// carry record, after the quiet channel. The carry takes one poll
/// interval; the limit is for a host task that hangs.
pub const CARRY_MAX_MS: u64 = 1000;

/// The carry, as the config service sees it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CarryState {
    /// Not asked yet.
    NotAsked,
    /// Asked at this time (ms); the host task did not stop yet.
    Asked(u64),
    /// The host task stopped its polls (with the record written, or not).
    Done,
}

/// What the relay's restart does now ([`restart_step`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RestartStep {
    /// Wait this long (ms), then look again.
    Wait(u64),
    /// Ask the host task to stop its polls and write the carry record,
    /// then wait.
    Carry,
    /// Restart now.
    Restart,
}

/// The order of the relay's restart (2026-11-09): first the quiet channel
/// ([`restart_wait`]), then the carry when the host port has a session to
/// carry (`session`), then the restart. The restart waits at most
/// [`CARRY_MAX_MS`] for the carry. With no session, no carry.
pub fn restart_step(
    changed_ms: u64,
    last_request_ms: u64,
    session: bool,
    carry: CarryState,
    now_ms: u64,
) -> RestartStep {
    match carry {
        CarryState::NotAsked => match restart_wait(changed_ms, last_request_ms, now_ms) {
            0 => carry_step(session, carry, now_ms),
            ms => RestartStep::Wait(ms),
        },
        CarryState::Asked(_) | CarryState::Done => carry_step(session, carry, now_ms),
    }
}

/// The carry before any restart into the firmware (2026-11-13, finding
/// M10a of the merge round; design §10.3.4): the carry when the host port
/// has a session to carry (`session`), then the restart. The restart
/// waits at most [`CARRY_MAX_MS`] for the carry. The relay's restart
/// comes here after its quiet channel ([`restart_step`]); the menu's and
/// the channel's restarts come here at once.
pub fn carry_step(session: bool, carry: CarryState, now_ms: u64) -> RestartStep {
    match carry {
        CarryState::Done => RestartStep::Restart,
        CarryState::Asked(at) => match at.saturating_add(CARRY_MAX_MS).saturating_sub(now_ms) {
            0 => RestartStep::Restart,
            ms => RestartStep::Wait(ms),
        },
        CarryState::NotAsked if session => RestartStep::Carry,
        CarryState::NotAsked => RestartStep::Restart,
    }
}

/// The relay's restart after a change of `added` ([`restart_for`]'s
/// `next`), when the carry may have run: once the carry is asked, the host
/// task has stopped, so a change back still restarts, in this boot's mode
/// (`running`, with its `back`).
pub fn restart_after_change(
    next: Option<(Mode, Option<Mode>)>,
    carry: CarryState,
    running: Mode,
    back: Option<Mode>,
) -> Option<(Mode, Option<Mode>)> {
    match (next, carry) {
        (Some(r), _) => Some(r),
        (None, CarryState::NotAsked) => None,
        (None, CarryState::Asked(_) | CarryState::Done) => Some((running, back)),
    }
}

/// The `back` of a restart into `next` for another reason (the menu, the
/// channel): kept while the relay goes on as a Switch Pro.
pub fn carry_back(added: Added, running: Mode, back: Option<Mode>, next: Mode) -> Option<Mode> {
    match effective(added) {
        Added::Relay if next == Mode::SwitchPro => back.or((running != Mode::SwitchPro).then_some(running)),
        Added::Relay | Added::Off | Added::Merge => None,
    }
}
