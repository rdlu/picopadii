//! USB remote wakeup (design §5, "Remote wakeup"; decision 2026-11-03):
//! a press of Home (the Switch Pro) or Guide (XInput, XInput++) wakes a
//! host that suspended the bus, as a real Pro Controller wakes the
//! Switch with Home. Only the identities whose device descriptor
//! declares remote wakeup do it, and only when the host enabled it
//! (SET_FEATURE DEVICE_REMOTE_WAKEUP). No other key wakes the host: a
//! bumped pad must not wake a PC.
//!
//! The bus state comes from embassy-usb's handler calls (`usb.rs`,
//! [`set_suspended`], [`set_enabled`], [`bus_reset`]); the USB task is
//! the only writer, and the input task reads it, both on core 0. The
//! input task decides with [`Wake::pass`] and signals the USB task,
//! which sends the resume signal (`main.rs`, `usb_task`). The input
//! loop never waits for it.
//!
//! The press itself goes in the reports with [`StickyHome`]: Home stays
//! in them until the host has taken one report with it (after the
//! owner's round of 2026-11-04: before, the old report from before the
//! sleep went first, and a short tap was lost).
//!
//! The wake counters ([`counts`]) count the suspends, the resumes, the
//! enables, the resume signals, the bus resets, the SET_CONFIGURATION
//! requests and the Switch 2 Pro's init starts since power-on, for the
//! About page: they show what a console does at a sleep and a wake. Each
//! counter has one writer on core 0 (the USB task, the input task or the
//! Switch 2 Pro's command task); core 1 reads them.
//!
//! The rules are pure ([`Wake`], [`StickyHome`]); the host tests include
//! this file.

use core::sync::atomic::{AtomicU8, AtomicU32, Ordering};

/// The USB task waits this long after the suspend before it sends the
/// resume signal. USB 2.0 §7.1.7.7: a device starts a resume only after
/// 5 ms of an idle bus (the controller reports a suspend after 3 ms).
pub const IDLE_MS: u64 = 5;

const SUSPENDED: u8 = 1 << 0;
const ENABLED: u8 = 1 << 1;

/// The bus state bits. One writer (the USB task's handler calls), so a
/// load and a store do.
static BUS: AtomicU8 = AtomicU8::new(0);

/// The bus as the host left it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Bus {
    /// The host suspended the bus.
    pub suspended: bool,
    /// The host enabled remote wakeup (SET_FEATURE
    /// DEVICE_REMOTE_WAKEUP).
    pub enabled: bool,
}

fn set_bit(bit: u8, on: bool) {
    let bits = BUS.load(Ordering::Relaxed);
    BUS.store(if on { bits | bit } else { bits & !bit }, Ordering::Relaxed);
}

/// embassy-usb's `Handler::suspended`. A suspend counts.
pub fn set_suspended(suspended: bool) {
    set_bit(SUSPENDED, suspended);
    if suspended {
        bump(&SUSPENDS);
    }
}

/// embassy-usb's `Handler::remote_wakeup_enabled`. An enable counts:
/// embassy-usb calls this for each SET_FEATURE DEVICE_REMOTE_WAKEUP.
pub fn set_enabled(enabled: bool) {
    set_bit(ENABLED, enabled);
    if enabled {
        bump(&ENABLES);
    }
}

/// A bus reset: embassy-usb clears both without a handler call. A reset
/// counts.
pub fn bus_reset() {
    BUS.store(0, Ordering::Relaxed);
    bump(&RESETS);
}

/// embassy-usb's `Handler::configured`: the host set a configuration
/// (`true`), or it set configuration 0 (`false`). Each counts.
pub fn count_configured(configured: bool) {
    bump(if configured { &CONFIGS } else { &DECONFIGS });
}

/// The Switch 2 Pro's command task: the console started its init
/// (`03 0D`, `padii_identity::switch2_pro::is_init_start`).
pub fn count_init() {
    bump(&INITS);
}

/// The bus state now.
pub fn bus() -> Bus {
    let bits = BUS.load(Ordering::Relaxed);
    Bus { suspended: bits & SUSPENDED != 0, enabled: bits & ENABLED != 0 }
}

/// When the input loop asks for a wake.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Wake {
    /// The identity's device descriptor declares remote wakeup.
    declared: bool,
    /// Home (Guide) was down at the last pass.
    home_before: bool,
    /// A wake was asked for in this suspend.
    asked: bool,
}

impl Wake {
    /// `declared`: the identity's device descriptor declares remote
    /// wakeup (`Device::remote_wakeup`).
    pub const fn new(declared: bool) -> Self {
        Self { declared, home_before: false, asked: false }
    }

    /// One pass of the input loop. `home`: the report has Home (Guide)
    /// down.
    ///
    /// [`Ask::Wake`] when this pass asks for a wake: the identity
    /// declares it, the host suspended the bus and enabled remote wakeup,
    /// and Home went down at this pass. One wake for each suspend: Home
    /// held, or pressed again before the bus resumes, asks for no second
    /// one. [`Ask::Off`] when Home went down in a suspend but no wake is
    /// possible: the identity does not declare it, or the host did not
    /// enable it (each press, for the "Wake off" sign).
    pub fn pass(&mut self, bus: Bus, home: bool) -> Ask {
        let edge = home && !self.home_before;
        self.home_before = home;
        if !bus.suspended {
            self.asked = false;
            return Ask::Nothing;
        }
        if !edge || self.asked {
            return Ask::Nothing;
        }
        if !(self.declared && bus.enabled) {
            return Ask::Off;
        }
        self.asked = true;
        Ask::Wake
    }
}

/// What a pass of [`Wake::pass`] asks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    Nothing,
    /// Send the resume signal.
    Wake,
    /// Home went down in a suspend, but the pad may not wake the host.
    Off,
}

/// Home (Guide) in the reports ("sticky Home"): a press stays until the
/// host has taken one report with it (manager, after the owner's round
/// of 2026-11-04; design §5).
///
/// The input loop arms one report at a time. In a sleep, the report from
/// before the sleep stays armed, and a press cannot replace it. At the
/// wake the host takes that old report first. Before this, a tap that
/// ended before the next read was lost, and the host slept again.
///
/// - A Home edge (up to down) sets it. Then the reports have Home, also
///   after the key is released.
/// - When the host takes a report with Home in it ([`armed`](Self::armed),
///   then [`taken`](Self::taken)), it clears. Then the real state applies
///   again: a held Home stays, a released one goes. A second tap while a
///   report with Home is in flight joins the first: the host sees Home
///   down, as without this.
/// - A report that a bus reset drops ([`dropped`](Self::dropped)) was not
///   taken: the press stays for the next report.
/// - A neutral pass (the system layer is open) clears it: the layer's
///   reports stay neutral.
/// - No timeout: while the host takes no report, the press waits. A
///   host that resumes late still gets the press: the wake was for it.
///
/// Only Home. The normal timing does not change: the press clears at the
/// pass that sees its report taken, which is the first pass that can arm
/// a new report. So a press longer than one read gives the same reports
/// as before.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct StickyHome {
    /// Home was down at the last pass.
    home_before: bool,
    /// A press waits for the host to take it.
    pending: bool,
    /// The report in flight has Home in it.
    carried: bool,
}

impl StickyHome {
    pub const fn new() -> Self {
        Self { home_before: false, pending: false, carried: false }
    }

    /// One pass of the input loop, before the report: `home` is Home in
    /// the frame (the real state), `neutral` the layer's neutral pass.
    pub fn pass(&mut self, home: bool, neutral: bool) {
        if neutral {
            *self = Self { home_before: home, ..Self::new() };
            return;
        }
        if home && !self.home_before {
            self.pending = true;
        }
        self.home_before = home;
    }

    /// The reports must have Home now, in addition to the real state.
    pub const fn holds(&self) -> bool {
        self.pending
    }

    /// The loop armed a report. `home`: the report has Home in it (a
    /// reply without the state does not).
    pub fn armed(&mut self, home: bool) {
        self.carried = home;
    }

    /// The host took the report in flight. A report with Home in it ends
    /// the wait. (Any report with Home: so the wait cannot outlive a
    /// report that the loop does not arm again, as the same state.)
    pub fn taken(&mut self) {
        if self.carried {
            self.pending = false;
        }
        self.carried = false;
    }

    /// The report in flight is gone with no read (a bus reset).
    pub fn dropped(&mut self) {
        self.carried = false;
    }
}

/// The wake counters since power-on (RAM only).
static SUSPENDS: AtomicU32 = AtomicU32::new(0);
static RESUMES: AtomicU32 = AtomicU32::new(0);
static ENABLES: AtomicU32 = AtomicU32::new(0);
static ASKED: AtomicU32 = AtomicU32::new(0);
static OFF: AtomicU32 = AtomicU32::new(0);
static SENT: AtomicU32 = AtomicU32::new(0);
static REFUSED: AtomicU32 = AtomicU32::new(0);
static RESETS: AtomicU32 = AtomicU32::new(0);
static CONFIGS: AtomicU32 = AtomicU32::new(0);
static DECONFIGS: AtomicU32 = AtomicU32::new(0);
static INITS: AtomicU32 = AtomicU32::new(0);

/// One more. Each counter has one writer, so a load and a store do (the
/// RP2040 has no atomic add).
fn bump(c: &AtomicU32) {
    c.store(c.load(Ordering::Relaxed).saturating_add(1), Ordering::Relaxed);
}

/// The USB task: the host ended a suspend itself (a resume or a bus
/// reset), not the pad's resume signal.
pub fn count_resume() {
    bump(&RESUMES);
}

/// The input task: Home asked for a wake ([`Ask::Wake`]), or Home went
/// down in a suspend with no wake possible ([`Ask::Off`]).
pub fn count_ask(ask: Ask) {
    match ask {
        Ask::Nothing => {}
        Ask::Wake => bump(&ASKED),
        Ask::Off => bump(&OFF),
    }
}

/// The USB task: embassy-usb sent the resume signal (`true`), or it
/// refused it (`false`: the bus was not suspended, or the host had not
/// enabled remote wakeup).
pub fn count_signal(sent: bool) {
    bump(if sent { &SENT } else { &REFUSED });
}

/// The wake counters, for the About page.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Counts {
    /// The host suspended the bus.
    pub suspends: u32,
    /// The host ended a suspend itself (a resume or a bus reset).
    pub resumes: u32,
    /// The host's remote wakeup enable now.
    pub enabled: bool,
    /// The SET_FEATURE DEVICE_REMOTE_WAKEUP requests.
    pub enables: u32,
    /// Home asked for a wake; Home went down in a suspend with no wake
    /// possible.
    pub asked: u32,
    pub off: u32,
    /// The resume signals sent, and the ones refused.
    pub sent: u32,
    pub refused: u32,
    /// The bus resets.
    pub resets: u32,
    /// The SET_CONFIGURATION requests: a configuration, and
    /// configuration 0.
    pub configs: u32,
    pub deconfigs: u32,
    /// The Switch 2 Pro's init starts (`03 0D`); 0 in the other modes.
    pub inits: u32,
}

/// The counts that start the wake sign (`suspend.rs`).
pub fn marks() -> crate::suspend::Marks {
    let get = |c: &AtomicU32| c.load(Ordering::Relaxed);
    crate::suspend::Marks { sent: get(&SENT), refused: get(&REFUSED), off: get(&OFF) }
}

/// The wake counters now.
pub fn counts() -> Counts {
    let get = |c: &AtomicU32| c.load(Ordering::Relaxed);
    Counts {
        suspends: get(&SUSPENDS),
        resumes: get(&RESUMES),
        enabled: bus().enabled,
        enables: get(&ENABLES),
        asked: get(&ASKED),
        off: get(&OFF),
        sent: get(&SENT),
        refused: get(&REFUSED),
        resets: get(&RESETS),
        configs: get(&CONFIGS),
        deconfigs: get(&DECONFIGS),
        inits: get(&INITS),
    }
}
