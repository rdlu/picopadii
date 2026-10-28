//! One frame: the animation, the pressed colour, the marks, rumble, the
//! keys forced off, the brightness.

use crate::brightness::scale;
use crate::colour::{Rgb8, blend, fade, mix, quarter};
use crate::layout::{KeySet, Layout};
use crate::ripple::{RING_MAX_MS, Ripples};
use crate::theme::{Animation, Theme};
use pad_config::{Rgb, RumbleLeds};

/// The key that gives Caps Lock, while the host has Caps Lock on
/// (keyboard mode; M3 proposal 6, not yet decided). It shows over any
/// effect; rumble changes it as any other colour.
pub const CAPS_MARK: Rgb = Rgb(0x00_C000);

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
    /// The perceived brightness, percent, 0 (off) to 100; more counts
    /// as 100. A curve gives the LED output (CIE L*: 10 % looks like a
    /// tenth of full).
    pub brightness: u8,
    /// The rumble level from the host, 0 (none) to 255 (full): the
    /// stronger motor (part E).
    pub rumble: u8,
    /// What rumble does to the frame: the active profile's
    /// `rumble_leds`. `Off`: nothing; `Dim`: the frame goes darker by
    /// `rumble / 255`, off at full; `Colour(c)`: each key goes toward
    /// `c` by `rumble / 255`, all `c` at full.
    pub rumble_leds: RumbleLeds,
}

impl Input {
    /// No marks, no keys forced off, no rumble (`rumble_leds` the
    /// default, `Dim`).
    pub const fn new(now_ms: u32, pressed: KeySet, brightness: u8) -> Self {
        Self {
            now_ms,
            pressed,
            caps: KeySet::EMPTY,
            off: KeySet::EMPTY,
            brightness,
            rumble: 0,
            rumble_leds: RumbleLeds::Dim,
        }
    }
}

/// The LED frame: one value per LED of the chain (`N` LEDs). An LED
/// with no key, or past the layout, is dark.
pub fn compose<const N: usize>(layout: &Layout, theme: &Theme, ripples: &Ripples, input: &Input) -> [Rgb8; N] {
    let mut out = [Rgb8::OFF; N];
    let level = input.brightness;
    let head = chase_head(layout, theme, input.now_ms);
    let shift = rainbow_shift(theme, input.now_ms);
    for k in 0..layout.count {
        if layout.leds[k].is_empty() {
            continue;
        }
        let mut c = match theme.animation {
            Animation::Still => theme.colours[k],
            Animation::Rainbow => rainbow(theme, layout.across[k], shift),
            Animation::Chase if head == Some(k) => theme.colours[k],
            Animation::Chase => quarter(theme.colours[k]),
            Animation::Ripple if in_ring(layout, theme, ripples, k, input.now_ms) => theme.ring,
            Animation::Ripple => theme.colours[k],
        };
        if let Some(p) = theme.pressed[k].filter(|_| input.pressed.contains(k)) {
            c = p;
        }
        if input.caps.contains(k) {
            c = CAPS_MARK;
        }
        c = with_rumble(c, input);
        if input.off.contains(k) {
            c = Rgb(0);
        }
        let v = scale(c, level);
        for led in layout.leds[k] {
            if let Some(o) = out.get_mut(usize::from(*led)) {
                *o = v;
            }
        }
    }
    out
}

/// Rumble on one key's colour (part E): see [`Input::rumble_leds`].
fn with_rumble(c: Rgb, input: &Input) -> Rgb {
    if input.rumble == 0 {
        return c;
    }
    match input.rumble_leds {
        RumbleLeds::Off => c,
        RumbleLeds::Dim => fade(c, input.rumble),
        RumbleLeds::Colour(to) => mix(c, to, input.rumble),
    }
}

/// The key at the chase's head: one step each `CHASE_MS_AT_1 / speed`
/// ms through the chase order; at speed 0, the first key.
fn chase_head(layout: &Layout, theme: &Theme, now_ms: u32) -> Option<usize> {
    if layout.chase_len == 0 {
        return None;
    }
    let step = match theme.speed {
        0 => 0,
        s => now_ms / (CHASE_MS_AT_1 / u32::from(s)),
    };
    // `chase_len` is MAX_KEYS (32) or less.
    let rank = step % u32::try_from(layout.chase_len).unwrap_or(1);
    layout.chase.get(usize::try_from(rank).unwrap_or(0)).map(|k| usize::from(*k))
}

/// How far the rainbow has moved: 0 to `palette_len * 256`, one whole
/// palette each `RAINBOW_MS_AT_1 / speed` ms.
fn rainbow_shift(theme: &Theme, now_ms: u32) -> u32 {
    let total = palette_span(theme);
    match theme.speed {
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
/// right by `shift`. Between two palette colours, a blend.
fn rainbow(theme: &Theme, across: u8, shift: u32) -> Rgb {
    let total = palette_span(theme);
    if total == 0 {
        return Rgb(0);
    }
    let n = total / 256;
    let u = (u32::from(across) * n + total - shift % total) % total;
    let i = usize::try_from(u / 256).unwrap_or(0);
    let next = (i + 1) % theme.palette_len;
    blend(theme.palette[i], theme.palette[next], u % 256)
}

/// A ring passes key `k`: some press's ring (radius `elapsed × speed ×
/// 2 / 25`) is within the layout's ring width of the key's centre.
fn in_ring(layout: &Layout, theme: &Theme, ripples: &Ripples, k: usize, now_ms: u32) -> bool {
    if theme.speed == 0 {
        return false;
    }
    let speed = u32::from(theme.speed);
    ripples.rings(now_ms).filter(|(_, t)| *t <= RING_MAX_MS).any(|(from, t)| {
        let radius = t * speed * RING_PER_MS_NUM / RING_PER_MS_DEN;
        u32::from(layout.distance(from, k)).abs_diff(radius) <= u32::from(layout.ring)
    })
}
