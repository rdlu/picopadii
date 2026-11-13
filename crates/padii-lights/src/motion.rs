//! What moves from frame to frame and needs the frames before: the
//! ripple rings and the rumble blink. [`Motion::update`] runs once per
//! frame, before [`crate::compose`]; the composer only reads it, so a
//! frame stays a pure function of its inputs.
//!
//! **The rings** (M3 proposal 4; the frame time, round 18 T1): at most
//! [`MAX_RINGS`], the newest. A new press takes the place of the oldest
//! ring. A ring is dropped once it is past the farthest key from its
//! start ([`Layout`]'s reach and the ring width), so the pad at rest has
//! no ring and the composer does no ring work. Before, each key kept
//! its ring for a minute, and each frame computed every ring for every
//! key, with a division each time.
//!
//! **The blink** (round 18, owner): while the host asks for rumble and
//! the profile's rumble effect is a blink, the lights alternate between
//! their own look and the blink's other state. The rumble strength sets
//! the rate and the depth (96 to 255 of 255), as `BlinkBy` asks. The
//! profile's rumble speed sets the rate band (round 20): 4 to 12 blinks a
//! second at speed 0, 7 to 21 at the default 50, 10 to 30 at 100
//! (`padii_config::leds::rumble::blink_rates`). The phase is kept from
//! frame to frame, so a change of the rate does not jump. A new rumble
//! starts in the other state: a short rumble shows.

use crate::compose::{Input, ring_radius};
use crate::layout::{KeySet, Layout, MAX_KEYS};
use crate::rumble::quake_speed;
use crate::theme::{Animation, Theme};
use padii_config::leds::rumble::{MIN_BLINK_DEPTH, blink_rates, fast_effect_speed};
use padii_config::{BlinkBy, RumbleEffect};

/// The most rings at once: the newest (round 18 T1).
pub const MAX_RINGS: usize = 8;
/// A ring older than this is dropped, whatever its speed (a minute). It
/// also keeps the time difference far from the `u32` wrap.
pub const RING_MAX_MS: u32 = 60_000;
/// A fast `Ripple` under rumble starts a ring this often at effect speed
/// 100 (rumble speed 0), from the keys in the chase order in turn. A
/// faster effect starts rings more often ([`rumble_ring_ms`]).
pub const RUMBLE_RING_MS: u32 = 250;

/// The time between two rings of a fast `Ripple` at effect speed
/// `speed`: [`RUMBLE_RING_MS`] × 100 / speed (round 20 R3: the owner
/// asked for faster fast effects). 250 ms at 100, 142 at 175 (the
/// default rumble speed), 100 at 250 (rumble speed 100).
pub const fn rumble_ring_ms(speed: u8) -> u32 {
    let s = if speed == 0 { 1 } else { speed as u32 };
    RUMBLE_RING_MS * 100 / s
}

/// One blink cycle, in millionths: the phase goes up by the rate in
/// thousandths of a blink a second, each ms.
const CYCLE: u32 = 1_000_000;
const HALF: u32 = CYCLE / 2;
/// A gap between two frames longer than this counts as this much.
const MAX_STEP_MS: u32 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ring {
    key: u8,
    start: u32,
}

/// The rings and the blink. About 100 bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Motion {
    rings: [Ring; MAX_RINGS],
    len: usize,
    /// The slot of the next new ring when all are taken: the oldest.
    oldest: usize,
    held: KeySet,
    /// The blink's phase, 0 to [`CYCLE`]; the other state in its second
    /// half.
    phase: u32,
    last_ms: Option<u32>,
    /// The blink's other state this frame, 0 (none) to 255 (full depth).
    pub(crate) blink: u8,
    /// The rumble's ring steps: the next time and key (fast `Ripple`).
    auto_at: Option<u32>,
    auto_step: usize,
}

impl Default for Motion {
    fn default() -> Self {
        Self::new()
    }
}

impl Motion {
    pub const fn new() -> Self {
        Self {
            rings: [Ring { key: 0, start: 0 }; MAX_RINGS],
            len: 0,
            oldest: 0,
            held: KeySet::EMPTY,
            phase: 0,
            last_ms: None,
            blink: 0,
            auto_at: None,
            auto_step: 0,
        }
    }

    /// The number of rings now: the ring work of a frame is this times
    /// the keys.
    pub fn rings(&self) -> usize {
        self.len
    }

    /// Each frame, before [`crate::compose`]: a key pressed now and not
    /// in the last update starts a ring; a fast `Ripple` under rumble
    /// starts its own; old rings go; the blink moves on.
    pub fn update(&mut self, layout: &Layout, theme: &Theme, input: &Input) {
        let now = input.now_ms;
        let (animation, speed) = active(theme, input.rumble);
        for k in 0..layout.count.min(MAX_KEYS) {
            if input.pressed.contains(k) && !self.held.contains(k) {
                self.start(k, now);
            }
        }
        self.held = input.pressed;
        if animation == Animation::Ripple && theme.rumble == RumbleEffect::Earthquake && input.rumble > 0 {
            self.rumble_rings(layout, rumble_ring_ms(speed), now);
        } else {
            self.auto_at = None;
        }
        self.drop_rings(layout, speed, now);
        let blink = match theme.rumble {
            RumbleEffect::Blink | RumbleEffect::BlinkDim => Some(theme.blink_by),
            RumbleEffect::Off
            | RumbleEffect::Dim
            | RumbleEffect::Colour
            | RumbleEffect::FastRainbow
            | RumbleEffect::FastChase
            | RumbleEffect::Earthquake
            | RumbleEffect::Lightning
            | RumbleEffect::Fire
            | RumbleEffect::GlacierMelt => None,
        };
        self.blink(blink, theme.rumble_speed, input.rumble, now);
    }

    /// The rings now: (key index, the ms since its start).
    pub(crate) fn live(&self, now_ms: u32) -> impl Iterator<Item = (usize, u32)> + '_ {
        self.rings[..self.len].iter().map(move |r| (usize::from(r.key), now_ms.wrapping_sub(r.start)))
    }

    fn start(&mut self, k: usize, now: u32) {
        // `k` is below MAX_KEYS (32).
        let ring = Ring { key: u8::try_from(k).unwrap_or(0), start: now };
        if self.len < MAX_RINGS {
            self.rings[self.len] = ring;
            self.len += 1;
        } else {
            self.rings[self.oldest] = ring;
            self.oldest = (self.oldest + 1) % MAX_RINGS;
        }
    }

    fn rumble_rings(&mut self, layout: &Layout, every_ms: u32, now: u32) {
        if layout.chase_len == 0 {
            return;
        }
        // Due once `now` reached `auto_at` (the difference is then small;
        // before it, it wraps to a large number).
        let due = self.auto_at.is_none_or(|t| now.wrapping_sub(t) < RING_MAX_MS);
        if due {
            let k = usize::from(layout.chase[self.auto_step % layout.chase_len]);
            self.start(k, now);
            self.auto_step = (self.auto_step + 1) % layout.chase_len;
            self.auto_at = Some(now.wrapping_add(every_ms));
        }
    }

    /// Drops the rings that are too old or past the plate; keeps the
    /// rest in their order (the oldest first, once all were taken).
    fn drop_rings(&mut self, layout: &Layout, speed: u8, now: u32) {
        let mut kept = [Ring { key: 0, start: 0 }; MAX_RINGS];
        let mut n = 0;
        for i in 0..self.len {
            let r = self.rings[(self.oldest + i) % self.len];
            let age = now.wrapping_sub(r.start);
            let k = usize::from(r.key);
            let far = u32::from(layout.reach[k]) + u32::from(layout.ring);
            if age <= RING_MAX_MS && (speed == 0 || ring_radius(age, speed) <= far) {
                kept[n] = r;
                n += 1;
            }
        }
        self.rings = kept;
        self.len = n;
        self.oldest = 0;
    }

    fn blink(&mut self, blink: Option<BlinkBy>, speed: u8, rumble: u8, now: u32) {
        let Some(by) = blink.filter(|_| rumble > 0) else {
            self.blink = 0;
            self.last_ms = None;
            return;
        };
        let r = u32::from(rumble);
        let span = |lo: u32, hi: u32| lo + (hi - lo) * r / 255;
        let (slow, fast) = blink_rates(by, speed);
        let rate = span(slow, fast);
        let depth = match by {
            BlinkBy::Both | BlinkBy::Depth => span(MIN_DEPTH, 255),
            BlinkBy::Rate => 255,
        };
        self.phase = match self.last_ms {
            None => HALF,
            Some(t) => (self.phase + now.wrapping_sub(t).min(MAX_STEP_MS) * rate) % CYCLE,
        };
        self.last_ms = Some(now);
        self.blink = if self.phase >= HALF { u8::try_from(depth).unwrap_or(u8::MAX) } else { 0 };
    }
}

const MIN_DEPTH: u32 = MIN_BLINK_DEPTH as u32;

/// The animation and its speed this frame: a fast effect while the
/// rumble lasts (its speed from the rumble speed, 100 to 250), else the
/// theme's own. Earthquake's ripple also goes faster with the strength
/// ([`quake_speed`]).
pub(crate) fn active(theme: &Theme, rumble: u8) -> (Animation, u8) {
    let own = (theme.animation, theme.speed);
    if rumble == 0 {
        return own;
    }
    let fast = |a: Animation| (a, fast_effect_speed(theme.rumble_speed));
    match theme.rumble {
        RumbleEffect::FastRainbow => fast(Animation::Rainbow),
        RumbleEffect::FastChase => fast(Animation::Chase),
        // The fast ripple, with the shake in the composer.
        RumbleEffect::Earthquake => (Animation::Ripple, quake_speed(fast_effect_speed(theme.rumble_speed), rumble)),
        RumbleEffect::Off
        | RumbleEffect::Dim
        | RumbleEffect::Colour
        | RumbleEffect::Blink
        | RumbleEffect::BlinkDim
        | RumbleEffect::Lightning
        | RumbleEffect::Fire
        | RumbleEffect::GlacierMelt => own,
    }
}
