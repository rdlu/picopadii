//! The LED look, prepared once per choice: the effect, and from the
//! colours each key's colours for every effect (M3: the effect and the
//! colours are two choices, owner 2026-10-28).
//!
//! **How each effect uses a key's colour `c`** (decisions, 2026-10-28):
//!
//! - `Pressed`: `c`; a pressed key in its pressed colour.
//! - `Static`: `c`; a press changes nothing.
//! - `Rainbow`: the colours' palette moves across the plate by x (the
//!   full rainbow with the default colours).
//! - `Chase`: the head in `c` at its brightest ([`bright`]), every other
//!   key at a quarter of that.
//! - `Ripple`: `c`; a ring lights each key it passes in the key's
//!   pressed colour.
//!
//! **The pressed colour**: white with the default colours, the preset's
//! pressed colour, a clear shell's glow, else a lighter tint of `c`
//! ([`tint`]).
//!
//! With the default colours every effect looks as before the split:
//! `Pressed` idle blue and white, `Static` idle blue, `Rainbow` the
//! wheel, `Chase` a blue head over a quarter blue, `Ripple` a white ring
//! over idle blue.

use crate::colour::{bright, quarter, tint};
use crate::layout::{Layout, MAX_KEYS};
use crate::sets::colour_set;
use pad_config::{ColourSet, EffectSpeed, LedEffect, LedPreset, Rgb, RumbleLeds};
use pad_core::PinMap;

/// The default colours, at full scale (the brightness scales them). The
/// idle blue is the M1 colour: `(0, 0, 24)` at the default brightness
/// (67 % perceived, 37 % of the light). The M1 white `(96, 96, 96)`
/// shows as `(93, 93, 93)` at 67 %.
pub mod builtin {
    use pad_config::Rgb;

    /// The idle colour of every key.
    pub const IDLE: Rgb = Rgb(0x00_0041);
    /// The colour under a pressed key, and the ripple ring.
    pub const WHITE: Rgb = Rgb(0xFF_FFFF);
    /// The rainbow: red, yellow, green, cyan, blue, magenta, blended.
    pub const WHEEL: [Rgb; 6] =
        [Rgb(0xFF_0000), Rgb(0xFF_FF00), Rgb(0x00_FF00), Rgb(0x00_FFFF), Rgb(0x00_00FF), Rgb(0xFF_00FF)];
}

/// The colours: the default ones, a built-in set, or a custom preset.
#[derive(Clone, Copy, Debug)]
pub enum Colours<'a> {
    Default,
    Set(ColourSet),
    Custom(&'a LedPreset),
}

/// What the lights run: the effect, the colours and what rumble does.
#[derive(Clone, Copy, Debug)]
pub struct Look<'a> {
    pub effect: EffectSpeed,
    pub colours: Colours<'a>,
    pub rumble: RumbleLeds,
    /// The profile's `rumble_speed`, percent (round 20): the blink rates
    /// and the fast effect's speed.
    pub rumble_speed: u8,
}

/// How the colours move.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Animation {
    /// Each key in its colour.
    Still,
    /// The palette, blended, moves from left to right across the keys.
    Rainbow,
    /// One key at a time at its brightest, in the chase order; the
    /// others at a quarter.
    Chase,
    /// Each key in its colour; a press starts a ring in the pressed
    /// colours.
    Ripple,
}

impl Animation {
    pub(crate) const fn of(effect: LedEffect) -> Self {
        match effect {
            LedEffect::Pressed | LedEffect::Static => Self::Still,
            LedEffect::Rainbow => Self::Rainbow,
            LedEffect::Chase => Self::Chase,
            LedEffect::Ripple => Self::Ripple,
        }
    }
}

/// One look, prepared for a layout. About 0.9 KB: a static on the pad.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    pub(crate) animation: Animation,
    /// A pressed key shows its pressed colour (`Pressed` only).
    pub(crate) presses: bool,
    /// Percent; 0 is still.
    pub(crate) speed: u8,
    /// Each key's colour (by key index).
    pub(crate) colours: [Rgb; MAX_KEYS],
    /// Each key's pressed colour: `Pressed`'s press, the ripple ring.
    pub(crate) pressed: [Rgb; MAX_KEYS],
    /// Each key's colour at its brightest: the chase's head.
    pub(crate) heads: [Rgb; MAX_KEYS],
    /// The rainbow's colours, in order.
    pub(crate) palette: [Rgb; MAX_KEYS],
    pub(crate) palette_len: usize,
    /// What rumble does.
    pub(crate) rumble: RumbleLeds,
    /// The rumble speed, percent.
    pub(crate) rumble_speed: u8,
    /// Each key's colour in the rumble's colour set (`BlinkSet`).
    pub(crate) rumble_colours: [Rgb; MAX_KEYS],
}

impl Theme {
    /// Prepares `look` for `layout`. `pins` is the active profile's pin
    /// map: a colour set colours each key by the button it gives.
    pub fn new(layout: &Layout, look: Look<'_>, pins: &PinMap) -> Self {
        let effect = look.effect.effect;
        let mut t = Self {
            animation: Animation::of(effect),
            presses: effect == LedEffect::Pressed,
            speed: look.effect.speed,
            colours: [Rgb(0); MAX_KEYS],
            pressed: [Rgb(0); MAX_KEYS],
            heads: [Rgb(0); MAX_KEYS],
            palette: [Rgb(0); MAX_KEYS],
            palette_len: 0,
            rumble: look.rumble,
            rumble_speed: look.rumble_speed,
            rumble_colours: [Rgb(0); MAX_KEYS],
        };
        match look.colours {
            Colours::Default => {
                t.colours = [builtin::IDLE; MAX_KEYS];
                t.pressed = [builtin::WHITE; MAX_KEYS];
                t.set_palette(&builtin::WHEEL);
            }
            Colours::Set(set) => {
                let s = colour_set(set);
                t.colours = set_colours(layout, set, pins);
                for i in 0..layout.count {
                    t.pressed[i] = s.glow.unwrap_or_else(|| tint(t.colours[i]));
                }
                let mut palette = [s.body; 8];
                let mut n = 1;
                for (_, c) in s.buttons {
                    if !palette[..n].contains(c) && n < palette.len() {
                        palette[n] = *c;
                        n += 1;
                    }
                }
                t.set_palette(&palette[..n]);
            }
            Colours::Custom(preset) => t.custom(layout, preset),
        }
        for i in 0..layout.count {
            t.heads[i] = bright(t.colours[i]);
        }
        if let RumbleLeds::BlinkSet(_, set) = look.rumble {
            t.rumble_colours = set_colours(layout, set, pins);
        }
        t
    }

    /// The rainbow's palette from `colours`, without black (a dark band
    /// is no colour). One colour alone runs between it and a quarter of
    /// it, so a shell's rainbow still moves.
    fn set_palette(&mut self, colours: &[Rgb]) {
        let mut n = 0;
        for c in colours.iter().filter(|c| c.0 != 0) {
            if n < MAX_KEYS {
                self.palette[n] = *c;
                n += 1;
            }
        }
        if n == 1 {
            self.palette[1] = quarter(self.palette[0]);
            n = 2;
        }
        self.palette_len = n;
    }

    /// A custom preset: its colours (a key it does not name is dark),
    /// its pressed colour or a tint, and the named keys' colours left to
    /// right as the rainbow's palette.
    fn custom(&mut self, layout: &Layout, preset: &LedPreset) {
        for i in 0..layout.count {
            self.colours[i] = preset.colours.get(layout.ids[i]).copied().unwrap_or(Rgb(0));
            self.pressed[i] = preset.pressed.unwrap_or_else(|| tint(self.colours[i]));
        }
        let mut order = [0; MAX_KEYS];
        let named = |i: usize| preset.colours.get(layout.ids[i]).is_some();
        let n = layout.by_position(named, &mut order);
        let mut palette = [Rgb(0); MAX_KEYS];
        for (slot, i) in palette.iter_mut().zip(&order[..n]) {
            *slot = self.colours[usize::from(*i)];
        }
        self.set_palette(&palette[..n]);
    }

    /// The frames come fast (each 8 ms, as for a turbo key) while
    /// `rumble` (0–255) moves the lights: a blink or a fast effect.
    pub fn fast_frames(&self, rumble: u8) -> bool {
        rumble > 0
            && match self.rumble {
                RumbleLeds::Off | RumbleLeds::Dim | RumbleLeds::Colour(_) => false,
                RumbleLeds::BlinkOff(_)
                | RumbleLeds::BlinkDim(_)
                | RumbleLeds::BlinkColour(..)
                | RumbleLeds::BlinkSet(..)
                | RumbleLeds::Fast(_) => true,
            }
    }
}

/// Each key's colour in `set`, by the button it gives in `pins`.
fn set_colours(layout: &Layout, set: ColourSet, pins: &PinMap) -> [Rgb; MAX_KEYS] {
    let s = colour_set(set);
    let mut out = [Rgb(0); MAX_KEYS];
    for (i, o) in out.iter_mut().enumerate().take(layout.count) {
        let action = pins.0.get(usize::from(layout.gpio(i))).copied().unwrap_or_default();
        *o = s.colour(action);
    }
    out
}
