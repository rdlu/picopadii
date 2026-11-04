//! The pad in a bus suspend, as core 1 shows it (design §5, "Remote
//! wakeup"; owner 2026-11-04: "the gamepad should minimize the energy
//! consumption on console sleep", and "the 8bitdo blinks the home
//! button").
//!
//! - **Dark.** [`GRACE_MS`] after the host suspends the bus, the LEDs go
//!   off and the OLED panel gets its display-off command. A short
//!   suspend does not flicker. At the resume (the host's, the pad's own
//!   signal, or a bus reset) both come back as they were.
//! - **The wake sign.** When the pad sends the resume signal, when
//!   embassy-usb refuses it, or when Home goes down in a suspend with no
//!   wake possible, a sign shows for [`SIGN_MS`]: a banner on the OLED
//!   ("Wake / sent", "Wake / refused", "Wake / off") and
//!   [`BLINKS`] white blinks of the keys that send Home. It shows over
//!   the dark state, then the pad is dark again if the host still
//!   sleeps.
//!
//! Core 0 writes the bus state and the counters (`wake.rs`, one writer
//! each); each core 1 task (the screen, the lights) keeps its own
//! [`SuspendView`] and reads them each frame. A change of a count
//! starts the sign. No other path between the cores.
//!
//! The rules are pure; the host tests include this file.

/// The time from the suspend to the dark state, in ms.
pub const GRACE_MS: u64 = 1500;
/// How long the sign shows, in ms (the banner's time,
/// `layer::MESSAGE_MS`).
pub const SIGN_MS: u64 = 1500;
/// The blinks: [`BLINKS`] times on for [`BLINK_HALF_MS`], then off for
/// as long (600 ms in all).
pub const BLINKS: u64 = 3;
pub const BLINK_HALF_MS: u64 = 100;

/// What the sign says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sign {
    /// The pad sent the resume signal.
    Sent,
    /// embassy-usb refused it (the bus was not suspended, or the host had
    /// not enabled remote wakeup).
    Refused,
    /// Home went down in a suspend, but the host did not enable remote
    /// wakeup (or the identity does not declare it).
    Off,
}

/// The counts that start a sign (`wake::Counts`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Marks {
    pub sent: u32,
    pub refused: u32,
    pub off: u32,
}

/// What a frame shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Shown {
    /// Dark: the LEDs off, the panel off. Never while a sign shows.
    pub dark: bool,
    /// The sign that shows.
    pub sign: Option<Sign>,
    /// The Home keys are white in this frame (a blink's on half).
    pub blink: bool,
    /// The first blink: with no key that sends Home, every key blinks
    /// once.
    pub first_blink: bool,
}

/// One core 1 task's view of the suspend.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SuspendView {
    /// The counts at the last frame; `None` before the first one (the
    /// counts of before are no new event).
    seen: Option<Marks>,
    /// Since when the bus is suspended, in ms.
    suspended_at: Option<u64>,
    /// The sign and its start, in ms.
    sign: Option<(Sign, u64)>,
}

impl SuspendView {
    pub const fn new() -> Self {
        Self { seen: None, suspended_at: None, sign: None }
    }

    /// One frame at `now_ms`, with the bus state and the counts now.
    pub fn update(&mut self, now_ms: u64, suspended: bool, marks: Marks) -> Shown {
        let seen = *self.seen.get_or_insert(marks);
        self.seen = Some(marks);
        let new = if marks.sent != seen.sent {
            Some(Sign::Sent)
        } else if marks.refused != seen.refused {
            Some(Sign::Refused)
        } else if marks.off != seen.off {
            Some(Sign::Off)
        } else {
            None
        };
        if let Some(s) = new {
            self.sign = Some((s, now_ms));
        }
        let sign = self.sign.filter(|(_, at)| now_ms.saturating_sub(*at) < SIGN_MS);
        self.sign = sign;
        self.suspended_at = if suspended { Some(self.suspended_at.unwrap_or(now_ms)) } else { None };
        let asleep = self.suspended_at.is_some_and(|at| now_ms.saturating_sub(at) >= GRACE_MS);
        let t = sign.map(|(_, at)| now_ms.saturating_sub(at));
        let blink = t.is_some_and(|t| t < BLINKS * 2 * BLINK_HALF_MS && (t / BLINK_HALF_MS).is_multiple_of(2));
        let first_blink = t.is_some_and(|t| t < BLINK_HALF_MS);
        Shown { dark: asleep && sign.is_none(), sign: sign.map(|(s, _)| s), blink, first_blink }
    }
}
