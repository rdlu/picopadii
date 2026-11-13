//! One frame: the animation, the pressed colour, the marks, rumble, the
//! keys forced off, the brightness.

use crate::brightness::{scale, step_index, step_levels};
use crate::colour::{Rgb8, blend, fade, mix, quarter};
use crate::layout::{KeySet, Layout};
use crate::motion::{Motion, active};
use crate::rumble::{RumbleFrame, quake_ring_light};
use crate::theme::{Animation, Theme};
use padii_config::{DEFAULT_RUMBLE_COLOUR, Rgb, RumbleEffect, SolidColour};

/// The key that gives Caps Lock, while the host has Caps Lock on
/// (keyboard mode; M3 proposal 6, not yet decided). It shows over any
/// effect; rumble changes it as any other colour.
pub const CAPS_MARK: Rgb = Rgb(0x00_C000);

/// A key of [`Input::sign`]: white, over everything.
pub const SIGN_MARK: Rgb = Rgb(0xFF_FFFF);

/// The rainbow moves its whole palette across the plate in this time at
/// speed 1 %: 4 s at the default 50 %.
pub const RAINBOW_MS_AT_1: u32 = 200_000;
/// The chase moves one key in this time at speed 1 %: 200 ms at 50 %.
pub const CHASE_MS_AT_1: u32 = 10_000;
/// The ripple ring grows `speed * 2 / 25` tenths of a mm per ms: 4
/// (0.4 m/s) at 50 %.
const RING_PER_MS_NUM: u32 = 2;
const RING_PER_MS_DEN: u32 = 25;

/// What changes from frame to frame. Make it with [`Input::new`], then
/// set the other fields; a later part can add fields without a change
/// to the callers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct Input {
    /// The time, in ms, from any fixed start. The animations wrap after
    /// 49 days (`u32`).
    pub now_ms: u32,
    /// The pressed keys.
    pub pressed: KeySet,
    /// The keys that show [`CAPS_MARK`].
    pub caps: KeySet,
    /// The keys that are dark this frame, over everything (the turbo
    /// blink's off half, part D).
    pub off: KeySet,
    /// The keys that show [`SIGN_MARK`] this frame, over everything (also
    /// over `off` and rumble): a short sign that the user must see.
    pub sign: KeySet,
    /// The perceived brightness, percent, 0 (off) to 100; more counts
    /// as 100. A curve gives the LED output (CIE L*: 10 % looks like a
    /// tenth of full).
    pub brightness: u8,
    /// The rumble level from the host, 0 (none) to 255 (full): the
    /// stronger motor (part E). What it does is the theme's
    /// rumble effect ([`crate::Look::rumble`]).
    pub rumble: u8,
    /// The keys' brightness steps (a profile's key colours, field 17)
    /// apply. False in zen: every key at `brightness`.
    pub key_steps: bool,
    /// The seed of the random rumble effects (Lightning's strikes, Fire's
    /// flicker, Glacier melt's drips): the same seed and time give the
    /// same frame.
    pub seed: u32,
}

impl Input {
    /// No marks, no keys forced off, no rumble, the key steps on, seed 0.
    pub const fn new(now_ms: u32, pressed: KeySet, brightness: u8) -> Self {
        Self {
            now_ms,
            pressed,
            caps: KeySet::EMPTY,
            off: KeySet::EMPTY,
            sign: KeySet::EMPTY,
            brightness,
            rumble: 0,
            key_steps: true,
            seed: 0,
        }
    }
}

/// The work of this frame's rumble effect that does not depend on the
/// key; `None` for an effect with no look of its own.
fn rumble_frame(theme: &Theme, input: &Input) -> Option<RumbleFrame> {
    let (now, seed, r, speed) = (input.now_ms, input.seed, input.rumble, theme.rumble_speed);
    if r == 0 {
        return None;
    }
    match theme.rumble {
        RumbleEffect::Earthquake => Some(RumbleFrame::shake(now, r, speed)),
        RumbleEffect::Lightning => {
            let colour = theme.rumble_rgb.unwrap_or(SolidColour::White.rgb());
            Some(RumbleFrame::lightning(now, seed, r, speed, colour))
        }
        RumbleEffect::Fire => Some(RumbleFrame::fire(now, seed, r, speed)),
        RumbleEffect::GlacierMelt => Some(RumbleFrame::glacier(now, seed, r, speed)),
        RumbleEffect::Off
        | RumbleEffect::Dim
        | RumbleEffect::Colour
        | RumbleEffect::Blink
        | RumbleEffect::BlinkDim
        | RumbleEffect::FastRainbow
        | RumbleEffect::FastChase => None,
    }
}

/// The LED frame: one value per LED of the chain (`N` LEDs). An LED
/// with no key, or past the layout, is dark. `motion` is updated for
/// this frame ([`Motion::update`]).
///
/// The work per frame (round 18 T1: Ripple took 2 ms on the RP2040): a
/// division or two for the chase and the rainbow, one per live ring (at
/// most [`crate::MAX_RINGS`]), then per key a few table reads and
/// compares. The brightness stage comes last: one table read for the
/// key's brightness step, then the curve.
pub fn compose<const N: usize>(layout: &Layout, theme: &Theme, motion: &Motion, input: &Input) -> [Rgb8; N] {
    let mut out = [Rgb8::OFF; N];
    // The level of each brightness step (field 17), once per frame.
    let levels = step_levels(input.brightness, input.key_steps);
    let (animation, speed) = active(theme, input.rumble);
    // A fast effect under rumble shows no press.
    let presses = theme.presses && animation == theme.animation;
    let head = match animation {
        Animation::Chase => chase_head(layout, speed, input.now_ms),
        Animation::Still | Animation::Rainbow | Animation::Ripple => None,
    };
    let shift = match animation {
        Animation::Rainbow => rainbow_shift(theme, speed, input.now_ms),
        Animation::Still | Animation::Chase | Animation::Ripple => 0,
    };
    let lit = match animation {
        Animation::Ripple => ring_keys(layout, motion, speed, input.now_ms),
        Animation::Still | Animation::Rainbow | Animation::Chase => KeySet::EMPTY,
    };
    let rumble = rumble_frame(theme, input);
    // Earthquake's rings: dimmer for a weaker rumble (255: the ring's
    // own colour).
    let ring_light = match theme.rumble {
        RumbleEffect::Earthquake if input.rumble > 0 => quake_ring_light(input.rumble),
        RumbleEffect::Earthquake
        | RumbleEffect::Off
        | RumbleEffect::Dim
        | RumbleEffect::Colour
        | RumbleEffect::Blink
        | RumbleEffect::BlinkDim
        | RumbleEffect::FastRainbow
        | RumbleEffect::FastChase
        | RumbleEffect::Lightning
        | RumbleEffect::Fire
        | RumbleEffect::GlacierMelt => u8::MAX,
    };
    for k in 0..layout.count {
        if layout.leds[k].is_empty() {
            continue;
        }
        let mut c = match animation {
            Animation::Still => theme.colours[k],
            Animation::Rainbow => rainbow(theme, layout.across[k], shift),
            Animation::Chase if head == Some(k) => theme.heads[k],
            Animation::Chase => quarter(theme.heads[k]),
            Animation::Ripple if lit.contains(k) && ring_light == u8::MAX => theme.pressed[k],
            Animation::Ripple if lit.contains(k) => mix(theme.colours[k], theme.pressed[k], ring_light),
            Animation::Ripple => theme.colours[k],
        };
        // A key off at rest (field 17) stays dark in every animation.
        if theme.dark.contains(k) {
            c = Rgb(0);
        }
        let mut step = theme.rest_steps[k];
        if presses && input.pressed.contains(k) {
            c = theme.pressed[k];
            step = theme.pressed_steps[k];
        }
        if input.caps.contains(k) {
            c = CAPS_MARK;
        }
        c = with_rumble(c, theme, motion, input.rumble);
        if let Some(f) = &rumble {
            c = f.key(layout, k, c);
        }
        if input.off.contains(k) {
            c = Rgb(0);
        }
        if input.sign.contains(k) {
            c = SIGN_MARK;
        }
        let v = scale(c, levels[step_index(step)]);
        for led in layout.leds[k] {
            if let Some(o) = out.get_mut(usize::from(*led)) {
                *o = v;
            }
        }
    }
    out
}

/// Rumble on a key's colour (part E; the blinks since round 18; the
/// effects since 2026-10-29): `Dim` darker by the level, `Colour`
/// toward the colour by the level; a blink in its other state
/// (`motion.blink`, the depth) goes off (no colour), toward the colour,
/// or dim (three quarters of the depth). A fast effect changes the
/// animation; the effects with a look of their own are in
/// [`crate::rumble`].
fn with_rumble(c: Rgb, theme: &Theme, motion: &Motion, rumble: u8) -> Rgb {
    if rumble == 0 {
        return c;
    }
    let blink = motion.blink;
    match theme.rumble {
        RumbleEffect::Dim => fade(c, rumble),
        RumbleEffect::Colour => mix(c, theme.rumble_rgb.unwrap_or(DEFAULT_RUMBLE_COLOUR), rumble),
        RumbleEffect::Blink => match theme.rumble_rgb {
            Some(to) => mix(c, to, blink),
            None => fade(c, blink),
        },
        // 191 at most: a quarter of the light stays.
        RumbleEffect::BlinkDim => fade(c, u8::try_from(u32::from(blink) * 3 / 4).unwrap_or(u8::MAX)),
        RumbleEffect::Off
        | RumbleEffect::FastRainbow
        | RumbleEffect::FastChase
        | RumbleEffect::Earthquake
        | RumbleEffect::Lightning
        | RumbleEffect::Fire
        | RumbleEffect::GlacierMelt => c,
    }
}

/// The key at the chase's head: one step each `CHASE_MS_AT_1 / speed`
/// ms through the chase order; at speed 0, the first key.
fn chase_head(layout: &Layout, speed: u8, now_ms: u32) -> Option<usize> {
    if layout.chase_len == 0 {
        return None;
    }
    let step = match speed {
        0 => 0,
        s => now_ms / (CHASE_MS_AT_1 / u32::from(s)),
    };
    // `chase_len` is MAX_KEYS (32) or less.
    let rank = step % u32::try_from(layout.chase_len).unwrap_or(1);
    layout.chase.get(usize::try_from(rank).unwrap_or(0)).map(|k| usize::from(*k))
}

/// How far the rainbow has moved: 0 to below `palette_len * 256`, one
/// whole palette each `RAINBOW_MS_AT_1 / speed` ms.
fn rainbow_shift(theme: &Theme, speed: u8, now_ms: u32) -> u32 {
    let total = palette_span(theme);
    match speed {
        0 => 0,
        s => {
            let cycle = RAINBOW_MS_AT_1 / u32::from(s);
            // Below 200 000 × 8192: no overflow.
            now_ms % cycle * total / cycle
        }
    }
}

/// The rainbow's length: 256 steps from one palette colour to the next.
fn palette_span(theme: &Theme) -> u32 {
    // `palette_len` is MAX_KEYS (32) or less.
    u32::try_from(theme.palette_len).unwrap_or(0) * 256
}

/// The rainbow at a key: the palette spans the plate once, left to
/// right (`across` 0 to 255 is 0 to `palette_len * 255`), and moves
/// right by `shift` (below the span). Between two palette colours, a
/// blend. No division per key: a key's place is below twice the span.
fn rainbow(theme: &Theme, across: u8, shift: u32) -> Rgb {
    let total = palette_span(theme);
    if total == 0 {
        return Rgb(0);
    }
    let n = total >> 8;
    let mut u = u32::from(across) * n + total - shift;
    if u >= total {
        u -= total;
    }
    let i = usize::try_from(u >> 8).unwrap_or(0);
    let next = if i + 1 == theme.palette_len { 0 } else { i + 1 };
    blend(theme.palette[i], theme.palette[next], u & 0xFF)
}

/// The ripple ring's radius after `ms`, in tenths of a mm: it grows
/// `speed × 2 / 25` tenths of a mm per ms.
pub(crate) fn ring_radius(ms: u32, speed: u8) -> u32 {
    ms * u32::from(speed) * RING_PER_MS_NUM / RING_PER_MS_DEN
}

/// The keys a ring passes now: within the layout's ring width of some
/// ring. One radius per ring, then one compare per ring and key.
fn ring_keys(layout: &Layout, motion: &Motion, speed: u8, now_ms: u32) -> KeySet {
    let mut lit = KeySet::EMPTY;
    if speed == 0 {
        return lit;
    }
    let width = u32::from(layout.ring);
    for (from, t) in motion.live(now_ms) {
        let radius = ring_radius(t, speed);
        for k in 0..layout.count {
            if u32::from(layout.distance(from, k)).abs_diff(radius) <= width {
                lit = lit.with(k);
            }
        }
    }
    lit
}
