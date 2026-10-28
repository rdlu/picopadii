//! The LED choice, prepared once per choice: the colour of each key,
//! the colour under a pressed key, and the animation.

use crate::colour::tint;
use crate::layout::{Layout, MAX_KEYS};
use crate::sets::colour_set;
use pad_config::leds::DEFAULT_LED_SPEED;
use pad_config::{LedEffect, LedPreset, Rgb};
use pad_core::PinMap;

/// The colours of the built-in effects, at full scale (the brightness
/// scales them). The idle blue is the M1 colour: `(0, 0, 24)` at the
/// default brightness (67 % perceived, 37 % of the light). The M1 white
/// `(96, 96, 96)` shows as `(93, 93, 93)` at 67 %.
pub mod builtin {
    use pad_config::Rgb;

    /// The idle colour of `Pressed`.
    pub const IDLE: Rgb = Rgb(0x00_0041);
    /// The colour under a pressed key in `Pressed`, and the ripple ring.
    pub const WHITE: Rgb = Rgb(0xFF_FFFF);
    /// Every key in `Static` (M3 proposal 2, not yet decided: the idle
    /// blue of `Pressed`).
    pub const STATIC: Rgb = IDLE;
    /// The chase's head; the other keys show a quarter of it.
    pub const CHASE: Rgb = Rgb(0x00_00FF);
    /// The rainbow: red, yellow, green, cyan, blue, magenta, blended.
    pub const WHEEL: [Rgb; 6] =
        [Rgb(0xFF_0000), Rgb(0xFF_FF00), Rgb(0x00_FF00), Rgb(0x00_FFFF), Rgb(0x00_00FF), Rgb(0xFF_00FF)];
}

/// What the lights run: the result of `pad_config::resolve_leds`, with
/// the preset itself for a custom slot.
#[derive(Clone, Copy, Debug)]
pub enum Choice<'a> {
    Builtin(LedEffect),
    Custom(&'a LedPreset),
}

/// How the colours move.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Animation {
    /// Each key in its colour.
    Still,
    /// The palette, blended, moves from left to right across the keys.
    Rainbow,
    /// One key at a time in its colour, in the chase order; the others
    /// at a quarter.
    Chase,
    /// Each key in its colour; a press starts a ring in the ring colour.
    Ripple,
}

/// One LED choice, prepared for a layout. About 0.6 KB.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    pub(crate) animation: Animation,
    /// Percent; 0 is still.
    pub(crate) speed: u8,
    /// Each key's colour (by key index).
    pub(crate) colours: [Rgb; MAX_KEYS],
    /// The colour under a pressed key; `None`: no change.
    pub(crate) pressed: [Option<Rgb>; MAX_KEYS],
    /// The ripple ring's colour.
    pub(crate) ring: Rgb,
    /// The rainbow's colours, in order.
    pub(crate) palette: [Rgb; MAX_KEYS],
    pub(crate) palette_len: usize,
}

impl Theme {
    /// Prepares `choice` for `layout`. `pins` is the active profile's
    /// pin map: a colour set colours each key by the button it gives.
    ///
    /// - A built-in animation runs over the [`builtin`] colours at the
    ///   default speed. Only `Pressed` changes a pressed key (white).
    /// - A colour set is still; a pressed key shows a lighter tint.
    /// - A custom preset runs its animation over its own colours (a key
    ///   it does not name is dark), at its own speed. Its pressed colour
    ///   shows under a pressed key and is the ripple ring; not set, the
    ///   animation's own choice.
    pub fn new(layout: &Layout, choice: Choice<'_>, pins: &PinMap) -> Self {
        let mut t = Self {
            animation: Animation::Still,
            speed: DEFAULT_LED_SPEED,
            colours: [Rgb(0); MAX_KEYS],
            pressed: [None; MAX_KEYS],
            ring: builtin::WHITE,
            palette: [Rgb(0); MAX_KEYS],
            palette_len: 0,
        };
        match choice {
            Choice::Builtin(effect) => t.builtin(layout, effect, pins),
            Choice::Custom(preset) => t.custom(layout, preset),
        }
        t
    }

    fn builtin(&mut self, layout: &Layout, effect: LedEffect, pins: &PinMap) {
        let (animation, colour, pressed) = match effect {
            LedEffect::Pressed => (Animation::Still, builtin::IDLE, Some(builtin::WHITE)),
            LedEffect::Static => (Animation::Still, builtin::STATIC, None),
            LedEffect::Rainbow => (Animation::Rainbow, Rgb(0), None),
            LedEffect::Chase => (Animation::Chase, builtin::CHASE, None),
            LedEffect::Ripple => (Animation::Ripple, builtin::IDLE, None),
            LedEffect::FourColours
            | LedEffect::Symbols
            | LedEffect::Lavender
            | LedEffect::Grape
            | LedEffect::ClearPurple
            | LedEffect::Glacier
            | LedEffect::ClearPink
            | LedEffect::DotMatrix
            | LedEffect::Brick
            | LedEffect::Primary
            | LedEffect::BigGreen
            | LedEffect::Indigo
            | LedEffect::Jewels => return self.colour_set(layout, effect, pins),
        };
        self.animation = animation;
        self.colours = [colour; MAX_KEYS];
        self.pressed = [pressed; MAX_KEYS];
        self.palette[..builtin::WHEEL.len()].copy_from_slice(&builtin::WHEEL);
        self.palette_len = builtin::WHEEL.len();
    }

    /// A colour set: still; each key by the button it gives, a pressed
    /// key in a lighter tint of its colour.
    fn colour_set(&mut self, layout: &Layout, effect: LedEffect, pins: &PinMap) {
        let Some(set) = colour_set(effect) else { return };
        for i in 0..layout.count {
            let action = pins.0.get(usize::from(layout.gpio(i))).copied().unwrap_or_default();
            self.colours[i] = set.colour(action);
            self.pressed[i] = Some(tint(self.colours[i]));
        }
    }

    fn custom(&mut self, layout: &Layout, preset: &LedPreset) {
        self.speed = preset.speed;
        self.ring = preset.pressed.unwrap_or(builtin::WHITE);
        // The animation, and its own pressed colour.
        let (animation, own) = match preset.effect {
            LedEffect::Pressed => (Animation::Still, Some(builtin::WHITE)),
            LedEffect::Static => (Animation::Still, None),
            LedEffect::Rainbow => (Animation::Rainbow, None),
            LedEffect::Chase => (Animation::Chase, None),
            LedEffect::Ripple => (Animation::Ripple, None),
            // Not an animation (validation refuses it in a preset): the
            // preset's colours, still.
            LedEffect::FourColours
            | LedEffect::Symbols
            | LedEffect::Lavender
            | LedEffect::Grape
            | LedEffect::ClearPurple
            | LedEffect::Glacier
            | LedEffect::ClearPink
            | LedEffect::DotMatrix
            | LedEffect::Brick
            | LedEffect::Primary
            | LedEffect::BigGreen
            | LedEffect::Indigo
            | LedEffect::Jewels => (Animation::Still, None),
        };
        self.animation = animation;
        self.pressed = [preset.pressed.or(own); MAX_KEYS];
        for i in 0..layout.count {
            self.colours[i] = preset.colours.get(layout.ids[i]).copied().unwrap_or(Rgb(0));
        }
        // The rainbow's palette: the named keys' colours, left to right.
        let mut order = [0; MAX_KEYS];
        let named = |i: usize| preset.colours.get(layout.ids[i]).is_some();
        self.palette_len = layout.by_position(named, &mut order);
        for (slot, i) in self.palette.iter_mut().zip(&order[..self.palette_len]) {
            *slot = self.colours[usize::from(*i)];
        }
    }
}
