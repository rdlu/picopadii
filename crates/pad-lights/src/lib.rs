//! The LED composer (design §6.5, M3 parts A and B): one RGB value per
//! LED from the model, the pressed keys, the time and the LED choice.
//!
//! Three parts, each made at a different time:
//!
//! - [`Layout`]: once per model. The keys, their LEDs, the rainbow
//!   place of each key, the chase order and the key-to-key distances.
//! - [`Theme`]: once per LED choice (a profile switch, an `Apply`, a
//!   preset write). The colour of each key, the colour under a pressed
//!   key, and the animation.
//! - [`compose`]: each frame. A pure function of the layout, the theme,
//!   the ripple rings ([`Ripples`]) and the [`Input`] (the time, the
//!   pressed keys, the marks, the brightness).
//!
//! The order in a frame: the animation, then the pressed colour, then
//! the Caps Lock mark, then rumble (part E: the profile's `rumble_leds`
//! dims the key or blends it toward a colour), then the keys forced off
//! (turbo blink, part D), then the brightness (a perceived level: a
//! CIE L* curve gives the LED output; a lit key stays lit).
//!
//! `no_std`, no allocation, integer math only (the RP2040 has no FPU),
//! no hardware types. Keys are model key indexes (the model file's
//! order), at most [`MAX_KEYS`].
//!
//! ```ignore
//! let layout = Layout::new(&S16);
//! let theme = Theme::new(&layout, Choice::Builtin(LedEffect::Rainbow), &pins);
//! let mut ripples = Ripples::new();
//! // Each frame:
//! let pressed = layout.keys_from_pins(sample.0);
//! ripples.update(pressed, now_ms);
//! let mut input = Input::new(now_ms, pressed, brightness);
//! input.caps = caps_keys;
//! let leds: [Rgb8; 16] = compose(&layout, &theme, &ripples, &input);
//! ```

#![no_std]
#![warn(clippy::unwrap_used)]
#![cfg_attr(not(test), warn(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap))]

mod brightness;
mod colour;
mod compose;
mod layout;
mod ripple;
pub mod sets;
mod theme;

pub use colour::Rgb8;
pub use compose::{CAPS_MARK, Input, compose};
pub use layout::{KeySet, Layout, MAX_KEYS};
pub use ripple::Ripples;
pub use theme::{Choice, Theme, builtin};
