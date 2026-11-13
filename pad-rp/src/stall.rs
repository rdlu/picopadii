//! The core 1 stall watch's pure part (design §6.5.1): the place
//! markers, the stall decision and the crash message. The tasks are in
//! `watch.rs` (the `core1-watch` feature); the markers are in every
//! build.
//!
//! **A place marker** is one `AtomicU32` for each core 1 task: the part
//! of the task that runs now. Only its task writes it, with a load and a
//! store (the M0+ has no read-modify-write instruction; one writer needs
//! none). Core 0 reads it when the watch fires. The value:
//!
//! | Bits | Meaning |
//! |---|---|
//! | 31..24 | The part: a code of [`oled`], [`lights`], [`config`] or [`events`]. |
//! | 23..16 | The sub-part: the page of a flush, a draw step; else 0. |
//! | 15..0 | The task's pass count (a frame, a wake), wrapping. |
//!
//! 0 is "not started yet". A `WAIT` part means that the task waits in its
//! normal sleep. When core 1 stops, the task whose marker is not at a
//! `WAIT` part is the one that holds core 1.
//!
//! Pure: no hardware types. The host tests include this file.
#![cfg_attr(
    not(feature = "core1-watch"),
    allow(dead_code, reason = "without the watch, only the markers are written; nothing reads them")
)]

use core::fmt;
use core::sync::atomic::{AtomicU32, Ordering};

/// Where one core 1 task is.
pub struct Place(AtomicU32);

impl Place {
    pub const fn new() -> Self {
        Self(AtomicU32::new(0))
    }

    /// The task is now at `part`, `sub`. A load and a store: only the
    /// task writes its marker.
    #[inline(always)]
    pub fn at(&self, part: u8, sub: u8) {
        let pass = self.0.load(Ordering::Relaxed) & 0xFFFF;
        self.0.store(u32::from(part) << 24 | u32::from(sub) << 16 | pass, Ordering::Relaxed);
    }

    /// The task starts its next pass, at `part`.
    #[inline(always)]
    pub fn next(&self, part: u8) {
        let pass = self.0.load(Ordering::Relaxed).wrapping_add(1) & 0xFFFF;
        self.0.store(u32::from(part) << 24 | pass, Ordering::Relaxed);
    }

    pub fn get(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }
}

impl Default for Place {
    fn default() -> Self {
        Self::new()
    }
}

/// The OLED task (`screen.rs`). The pass count is the frame.
pub static OLED: Place = Place::new();
/// The lights task (`lights.rs`). The pass count is the frame.
pub static LIGHTS: Place = Place::new();
/// The config service (`config_service.rs`). The pass count is the wake.
pub static CONFIG: Place = Place::new();
/// The input events task (`link::events`). The pass count is the wake.
pub static EVENTS: Place = Place::new();
/// The host port task (`host_port.rs`, the `host-port` build; 0 in the
/// other builds). The pass count is the poll.
pub static HOST: Place = Place::new();

/// The parts of the OLED task.
pub mod oled {
    /// The frame's start: the panel's init commands, if due.
    pub const FRAME: u8 = 0x01;
    /// The boot splash.
    pub const SPLASH: u8 = 0x02;
    /// `Main::draw`: the snapshot, the layer view, the history update.
    pub const SNAPSHOT: u8 = 0x03;
    /// `Main::draw`, after the first yield: the view.
    pub const VIEW: u8 = 0x04;
    /// The main screen's bar, keys and sidebar (`draw_body`).
    pub const BODY: u8 = 0x05;
    /// The main screen's history line (`draw_history`).
    pub const HISTORY: u8 = 0x06;
    /// The `USB` text.
    pub const USB: u8 = 0x07;
    /// The zen screen, or the blank screen of zen off.
    pub const ZEN: u8 = 0x08;
    /// The menu's page.
    pub const MENU: u8 = 0x09;
    /// The profile prompt.
    pub const PROMPT: u8 = 0x0A;
    /// The which-key page or the picker.
    pub const KEYS: u8 = 0x0B;
    /// The banner over the page.
    pub const BANNER: u8 = 0x0C;
    /// The flush; the sub-part is the page (0 to 7).
    pub const FLUSH: u8 = 0x0D;
    /// The panel's on or off command.
    pub const PANEL: u8 = 0x0E;
    /// The wait for the next frame (normal).
    pub const WAIT: u8 = 0x0F;
    /// The task ended: no display, or too many failed frames.
    pub const STOPPED: u8 = 0x10;
    /// A draw step of the main screen; the sub-part is the step (the
    /// branch `draw-steps-hang`).
    #[allow(dead_code, reason = "for the draw steps of the branch draw-steps-hang")]
    pub const STEP: u8 = 0x11;
    /// The game screen (design §6.8.8); the sub-part: 0 the screen, 1 the
    /// splash, 2 the zen logo.
    pub const GAME: u8 = 0x12;
}

/// The parts of the lights task.
pub mod lights {
    /// A new lights config: the theme is made again.
    pub const APPLY: u8 = 0x01;
    /// The input and `compose`.
    pub const COMPOSE: u8 = 0x02;
    /// The WS2812 write (PIO, DMA).
    pub const WRITE: u8 = 0x03;
    /// The wait for the next frame (normal).
    pub const WAIT: u8 = 0x04;
}

/// The parts of the config service.
pub mod config {
    /// The boot: the lights, the slot index, the first publish.
    pub const BOOT: u8 = 0x01;
    /// The wait for a wake (normal).
    pub const WAIT: u8 = 0x02;
    /// The layer's key presses.
    pub const LAYER: u8 = 0x03;
    /// A menu key's repeat.
    pub const REPEAT: u8 = 0x04;
    /// The BOOTSEL hold.
    pub const HOLD: u8 = 0x05;
    /// The layer's idle close.
    pub const IDLE: u8 = 0x06;
    /// The shift layer's system actions.
    pub const SHIFT: u8 = 0x07;
    /// A profile switch.
    pub const SWITCH: u8 = 0x08;
    /// A save.
    pub const SAVE: u8 = 0x09;
    /// The channel's requests.
    pub const SERVE: u8 = 0x0A;
    /// After a request: the wait for its delivery, then a restart.
    pub const AFTER: u8 = 0x0B;
    /// The lights config.
    pub const LIGHTS: u8 = 0x0C;
    /// The publish of the layer view, the snapshot config, `Hello` and
    /// the channel's data, and the config events.
    pub const PUBLISH: u8 = 0x0D;
}

/// The parts of the input events task.
pub mod events {
    /// The wait for an edge (normal).
    pub const WAIT: u8 = 0x01;
    /// The edges into events.
    pub const ENCODE: u8 = 0x02;
}

/// The parts of the host port task (2026-11-07, step 2b). The task
/// waits at three parts: [`host::WAIT`], [`host::POLL_WAIT`] and
/// [`host::DETACH`]. At the others it uses the bus.
#[cfg_attr(not(feature = "host-port"), allow(dead_code, reason = "only the host-port build has the task"))]
pub mod host {
    /// The wait for a device (normal, nothing on the port).
    pub const WAIT: u8 = 0x01;
    /// The enumeration of a device.
    pub const ENUM: u8 = 0x02;
    /// The back-off before a retry.
    pub const BACK_OFF: u8 = 0x03;
    /// The bus reset before a retry.
    pub const RESET: u8 = 0x04;
    /// One poll of the input endpoint (one IN transaction).
    pub const POLL: u8 = 0x05;
    /// The wait between two polls (normal, a device attached).
    pub const POLL_WAIT: u8 = 0x06;
    /// The wait for the detach, with no polls (normal).
    pub const DETACH: u8 = 0x07;
    /// One try of a send (one OUT transaction; 2026-11-07).
    pub const SEND: u8 = 0x08;
    /// The wait between two tries of a send, after a NAK.
    pub const SEND_WAIT: u8 = 0x09;
    /// A control transfer that the channel gave (2026-11-07).
    pub const CONTROL: u8 = 0x0A;
    /// A step of the Switch host (2026-11-07): a string read or an OUT
    /// report.
    pub const SWITCH: u8 = 0x0B;
    /// The carried session before the relay's restart (2026-11-09): the
    /// polls stop, the carry record goes, then the wait for the restart
    /// (normal there). The session end of the same day had this code.
    pub const CARRY: u8 = 0x0C;
    /// The carried session after the restart (2026-11-09): the check on
    /// the old address.
    pub const ADOPT: u8 = 0x0D;
}

/// Core 1's heartbeat: a task moves it each [`BEAT_MS`] (`watch.rs`).
pub static BEATS: AtomicU32 = AtomicU32::new(0);

/// The heartbeat's period.
pub const BEAT_MS: u64 = 100;
/// Core 0 checks this often (not on the input pass).
pub const CHECK_MS: u64 = 250;
/// No heartbeat for this long: core 1's executor is stuck.
pub const BEAT_LIMIT_MS: u64 = 2000;
/// A channel request waits this long with no step of core 1 on the
/// inboxes: core 1 runs, but does not serve the channel. Longer than
/// the heartbeat's limit: a request with flash work (a format: 16
/// erases, about 0.7 s) is slow but not stuck.
pub const CHANNEL_LIMIT_MS: u64 = 3000;
/// Two checks further apart than this: core 0 did not run (a flash step
/// stops both cores). The times start again.
pub const GAP_MS: u64 = 1000;

/// What stopped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stall {
    /// No heartbeat for [`BEAT_LIMIT_MS`].
    Beat,
    /// A channel request waits for [`CHANNEL_LIMIT_MS`].
    Channel,
}

/// What one check sees.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Seen {
    /// [`BEATS`].
    pub beats: u32,
    /// A request waits for core 1 (`Front::progress`).
    pub waiting: bool,
    /// Core 1's steps on the inboxes (`Front::progress`).
    pub moves: u32,
    /// Flash steps so far (`storage::steps`). A request in work that
    /// saves or formats makes no step on the inboxes until its reply, but
    /// each flash step shows that it moves: a Save of many sections, or a
    /// format (16 erases, up to 400 ms each), can take more than
    /// [`CHANNEL_LIMIT_MS`].
    pub flash_steps: u32,
}

/// The stall decision, from the checks' counters and times.
#[derive(Clone, Copy, Debug)]
pub struct Judge {
    last_ms: u64,
    beats: u32,
    beat_ms: u64,
    moves: u32,
    flash_steps: u32,
    waiting_since: Option<u64>,
}

impl Judge {
    /// Starts at `now_ms`, before core 1's first heartbeat: a core 1 that
    /// never starts is a stall too.
    pub const fn new(now_ms: u64) -> Self {
        Self { last_ms: now_ms, beats: 0, beat_ms: now_ms, moves: 0, flash_steps: 0, waiting_since: None }
    }

    /// One check at `now_ms`: a stall, or `None`.
    pub fn check(&mut self, now_ms: u64, seen: Seen) -> Option<Stall> {
        let gap = now_ms.saturating_sub(self.last_ms) > GAP_MS;
        self.last_ms = now_ms;
        if gap || seen.beats != self.beats {
            self.beats = seen.beats;
            self.beat_ms = now_ms;
        }
        if gap || seen.moves != self.moves || seen.flash_steps != self.flash_steps {
            self.moves = seen.moves;
            self.flash_steps = seen.flash_steps;
            self.waiting_since = None;
        }
        if !seen.waiting {
            self.waiting_since = None;
        } else if self.waiting_since.is_none() {
            self.waiting_since = Some(now_ms);
        }
        if now_ms.saturating_sub(self.beat_ms) >= BEAT_LIMIT_MS {
            return Some(Stall::Beat);
        }
        let since = self.waiting_since?;
        (now_ms.saturating_sub(since) >= CHANNEL_LIMIT_MS).then_some(Stall::Channel)
    }
}

/// The crash message of a stall: what stopped, the heartbeat, the place
/// markers, and the bytes of core 1's stack never used. It fits the
/// crash record with the panic's `src/watch.rs:NNN: ` before it (a host
/// test checks the longest).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Report {
    pub stall: Stall,
    pub beats: u32,
    pub oled: u32,
    pub lights: u32,
    pub config: u32,
    pub events: u32,
    /// [`HOST`]: 0 (not shown) in a build with no host port.
    pub host: u32,
    /// Core 1's stack bytes never used; 0: it overflowed (or reached the
    /// guard).
    pub stack_free: u32,
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.stall {
            Stall::Beat => "beat",
            Stall::Channel => "chan",
        };
        write!(
            f,
            "c1 stall {} b={} o={:08x} l={:08x} c={:08x} e={:08x} ",
            what, self.beats, self.oled, self.lights, self.config, self.events
        )?;
        if self.host != 0 {
            // Six digits, so that the longest message fits: the part and
            // the pass count. The host task has no sub-part.
            write!(f, "h={:02x}{:04x} ", self.host >> 24, self.host & 0xFFFF)?;
        }
        write!(f, "s={}", self.stack_free)
    }
}

/// The word that fills the free part of each core's stack at the boot
/// (`memory.rs`): the watch counts the words at core 1's stack bottom
/// that still hold it, and the Stats page finds each stack's high-water
/// mark (`stack_mark.rs`).
pub const STACK_PAINT: u32 = 0xC1C1_C1C1;

/// The bytes at the start of `words` (the stack's lowest addresses)
/// that still hold [`STACK_PAINT`].
pub fn unused(words: impl Iterator<Item = u32>) -> u32 {
    let mut n = 0u32;
    for w in words {
        if w != STACK_PAINT {
            break;
        }
        n = n.saturating_add(4);
    }
    n
}
