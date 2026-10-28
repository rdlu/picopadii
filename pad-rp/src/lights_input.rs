//! What the lights task gives the composer (`pad-lights`, design §6.5,
//! M3 parts C to E), from the config and the snapshot:
//!
//! - [`led_choice`]: the LED choice that runs, with the menu's preview.
//! - [`KeyActions`]: each model key's action in the running pin map, made
//!   once per LED choice. From it, each frame: the keys in their turbo
//!   off half ([`KeyActions::turbo_off`], part D), and once per choice the
//!   keys that give Caps Lock in keyboard mode ([`KeyActions::sending`]).
//! - [`rumble_level`]: the rumble level of the snapshot (part E).
//!
//! Pure: no hardware types. The host tests in `pad-rp/host-tests`
//! include this file.

use pad_boards::Model;
use pad_config::{Global, LedRef, LedSetting, Profile, resolve_leds};
use pad_core::{Action, Buttons, Dpad, PinMap};
use pad_identity::keyboard::Keymap;
use pad_lights::{KeySet, MAX_KEYS};

/// The LED choice that runs (`pad_config::resolve_leds`). `preview`:
/// the OLED menu's LEDs entry is open on this setting, and the lights
/// show it in place of the global setting until Start or Back.
pub fn led_choice(
    global: &Global,
    preview: Option<LedSetting>,
    profile: &Profile,
    has_preset: impl Fn(u8) -> bool,
) -> LedRef {
    match preview {
        Some(leds) if leds != global.leds => {
            let g = Global { leds, ..global.clone() };
            resolve_leds(&g, profile, has_preset)
        }
        _ => resolve_leds(global, profile, has_preset),
    }
}

/// Each model key's GPIO and action in the running pin map, by key index
/// (the model file's order, as `pad_lights::Layout` has them).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeyActions {
    len: usize,
    gpio: [u8; MAX_KEYS],
    action: [Action; MAX_KEYS],
}

impl KeyActions {
    /// No keys: the lights before the first LED choice.
    pub const EMPTY: Self = Self { len: 0, gpio: [0; MAX_KEYS], action: [Action::None; MAX_KEYS] };

    pub fn new(model: &Model, pins: &PinMap) -> Self {
        let mut k = Self::EMPTY;
        for (i, key) in model.keys.iter().take(MAX_KEYS).enumerate() {
            k.gpio[i] = key.gpio;
            k.action[i] = pins.0.get(usize::from(key.gpio)).copied().unwrap_or_default();
            k.len = i + 1;
        }
        k
    }

    /// The keys in their turbo off half (part D): a pressed key with
    /// turbo on whose button or direction is in `held` (turbo's off half
    /// put back) and not in `out` (what the report has). A button that
    /// another key also gives stays in `out`, so its turbo key stays lit.
    /// `pins`: the debounced pins; `turbo`: the GPIOs with turbo on.
    pub fn turbo_off(&self, pins: u64, turbo: u64, held: (Buttons, Dpad), out: (Buttons, Dpad)) -> KeySet {
        let candidates = pins & turbo;
        if candidates == 0 || held == out {
            return KeySet::EMPTY;
        }
        let mut off = KeySet::EMPTY;
        for i in 0..self.len {
            if candidates >> self.gpio[i] & 1 == 0 {
                continue;
            }
            let dropped = match self.action[i] {
                Action::None => false,
                Action::Button(b) => held.0.contains(b) && !out.0.contains(b),
                Action::Dpad(d) => held.1.contains(d) && !out.1.contains(d),
            };
            if dropped {
                off = off.with(i);
            }
        }
        off
    }

    /// The keys that send keyboard key `usage` in keyboard mode (`map`:
    /// the keyboard identity's keymap): the Caps Lock mark goes on them.
    pub fn sending(&self, map: &Keymap, usage: u8) -> KeySet {
        let mut set = KeySet::EMPTY;
        if usage == 0 {
            return set;
        }
        let dirs = [Dpad::UP, Dpad::DOWN, Dpad::LEFT, Dpad::RIGHT];
        for i in 0..self.len {
            // As `keyboard::encode_with` reads the map: each button bit
            // and each direction of the action.
            let sends = match self.action[i] {
                Action::None => false,
                Action::Button(b) => (0..32).any(|n| b.0 >> n & 1 == 1 && map.buttons[n] == usage),
                Action::Dpad(d) => dirs.iter().zip(map.dpad).any(|(x, k)| d.contains(*x) && k == usage),
            };
            if sends {
                set = set.with(i);
            }
        }
        set
    }
}

/// The rumble level for the lights: the stronger of the two motors
/// (XInput's left and right), 0 to 255.
pub fn rumble_level(rumble: (u8, u8)) -> u8 {
    rumble.0.max(rumble.1)
}
