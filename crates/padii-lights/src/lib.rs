//! The LED composer (design §6.5, M3 parts A and B): one RGB value per
//! LED from the model, the pressed keys, the time and the LED choice
//! (an effect and colours, two choices since round 18).
//!
//! Three parts, each made at a different time, and a small state:
//!
//! - [`Layout`]: once per model. The keys, their LEDs, the rainbow
//!   place of each key, the chase order, the key-to-key distances and
//!   each key's reach.
//! - [`Theme`]: once per [`Look`] (a profile switch, an `Apply`, a
//!   preset write). The effect and its speed; from the [`Colours`] (the
//!   default ones, a colour set or a preset) each key's colour, pressed
//!   colour and brightest colour; what rumble does.
//! - [`Motion`]: updated once per frame. The ripple rings (the newest
//!   [`MAX_RINGS`]) and the rumble blink's phase.
//! - [`compose`]: each frame. A pure function of the layout, the theme,
//!   the motion and the [`Input`] (the time, the pressed keys, the
//!   marks, the brightness, the rumble level).
//!
//! The order in a frame: the animation (a fast one while rumble asks
//! for it), then the pressed colour, then the Caps Lock mark, then
//! rumble (the profile's rumble effect: dim, a colour, a blink, or a look
//! of its own: [`rumble`]), then
//! the keys forced off (turbo blink, part D), then the brightness (a
//! perceived level, moved by the key's brightness step from a profile's
//! key colours: a CIE L* curve gives the LED output; a lit key stays
//! lit).
//!
//! `no_std`, no allocation, integer math only (the RP2040 has no FPU),
//! no hardware types. Keys are model key indexes (the model file's
//! order), at most [`MAX_KEYS`].
//!
//! ```ignore
//! let layout = Layout::new(&S16);
//! let effect = EffectSpeed::new(LedEffect::Ripple);
//! let colours = Colours::Set(ColourSet::Lavender);
//! let look = Look { effect, colours, rumble: Rumble::DEFAULT, rumble_speed: DEFAULT_RUMBLE_SPEED };
//! let theme = Theme::new(&layout, look, &pins);
//! let mut motion = Motion::new();
//! // Each frame:
//! let pressed = layout.keys_from_pins(sample.0);
//! let mut input = Input::new(now_ms, pressed, brightness);
//! input.caps = caps_keys;
//! input.rumble = rumble_level;
//! motion.update(&layout, &theme, &input);
//! let leds: [Rgb8; 16] = compose(&layout, &theme, &motion, &input);
//! ```

#![no_std]
#![warn(clippy::unwrap_used)]
#![cfg_attr(not(test), warn(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap))]

mod brightness;
mod colour;
mod compose;
mod layout;
mod motion;
pub mod rumble;
pub mod sets;
mod theme;

pub use brightness::{LADDER, stepped};
pub use colour::Rgb8;
pub use compose::{CAPS_MARK, Input, SIGN_MARK, compose};
pub use layout::{KeySet, Layout, MAX_KEYS};
pub use motion::{MAX_RINGS, Motion, RING_MAX_MS, RUMBLE_RING_MS, rumble_ring_ms};
pub use theme::{Colours, Look, Theme, builtin};
