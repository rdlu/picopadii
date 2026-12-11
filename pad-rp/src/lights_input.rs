//! What the lights task gives the composer (`padii-lights`, design §6.5,
//! M3 parts C to E), from the config and the snapshot:
//!
//! - [`led_choice`]: the effect and the colours that run, with the
//!   menu's preview ([`LedsPreview`]).
//! - [`key_colours`]: the running profile's own key colours (field 17)
//!   that show, with the preview.
//! - [`KeyActions`]: each model key's action in the running pin map, made
//!   once per LED choice. From it, each frame: the keys in their turbo
//!   off half ([`KeyActions::turbo_off`], part D), and once per choice the
//!   keys that give Caps Lock in keyboard mode ([`KeyActions::sending`]).
//! - [`wake_sign`]: the wake sign's white blinks of the Home keys
//!   (`suspend.rs`, 2026-11-04).
//! - [`rumble_level`]: the rumble level of the snapshot (part E), or
//!   the Rumble page's preview level ([`RumblePreview`], owner
//!   2026-10-29).
//!
//! Pure: no hardware types. The host tests in `pad-rp/host-tests`
//! include this file.

use crate::suspend::Shown;
use padii_boards::Model;
use padii_config::{EffectChoice, Global, KeyColours, LedChoice, LedColours, Profile, Rumble, resolve_leds};
use padii_core::{Action, Buttons, Dpad, PinMap};
use padii_identity::keyboard::Keymap;
use padii_lights::{KeySet, MAX_KEYS};

/// The OLED menu's LEDs entry is open: the global effect and colours as
/// chosen there (`None`: from the profile). The lights show them in
/// place of the global settings until Start or Back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LedsPreview {
    pub effect: Option<EffectChoice>,
    pub colours: Option<LedColours>,
}

/// The effect and the colours that run (`padii_config::resolve_leds`),
/// with the menu's `preview`.
pub fn led_choice(
    global: &Global,
    preview: Option<LedsPreview>,
    profile: &Profile,
    has_preset: impl Fn(u8) -> bool,
) -> LedChoice {
    match preview {
        Some(p) if (p.effect, p.colours) != (global.led_effect, global.led_colours) => {
            let g = Global { led_effect: p.effect, led_colours: p.colours, ..global.clone() };
            resolve_leds(&g, profile, has_preset)
        }
        Some(_) | None => resolve_leds(global, profile, has_preset),
    }
}

/// The running profile's own key colours that show (field 17), with the
/// menu's `preview`: the global "colours for every profile" (or its
/// preview) hides them (`padii_config::key_colours`).
pub fn key_colours<'a>(global: &Global, preview: Option<LedsPreview>, profile: &'a Profile) -> Option<&'a KeyColours> {
    match preview {
        Some(p) if p.colours.is_some() => None,
        Some(_) => profile.key_colours.as_ref(),
        None => padii_config::key_colours(global, profile),
    }
}

/// Each model key's GPIO and action in the running pin map, by key index
/// (the model file's order, as `padii_lights::Layout` has them).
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
        for (i, action) in self.action.iter().take(self.len).enumerate() {
            // As `keyboard::encode_with` reads the map: each button bit
            // and each direction of the action.
            let sends = match *action {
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

    /// The keys whose action has button `b` (Home: the keys of the wake
    /// sign, `suspend.rs`).
    pub fn with_button(&self, b: Buttons) -> KeySet {
        let mut set = KeySet::EMPTY;
        for (i, action) in self.action.iter().take(self.len).enumerate() {
            if let Action::Button(x) = *action
                && x.contains(b)
            {
                set = set.with(i);
            }
        }
        set
    }

    /// Every key of the model.
    pub fn all(&self) -> KeySet {
        (0..self.len).fold(KeySet::EMPTY, KeySet::with)
    }
}

/// The wake sign on the LEDs (`suspend.rs`; 2026-11-04): what the
/// composer takes. `home`: the keys that send Home and have an LED
/// ([`KeyActions::with_button`], `Layout::lit`);
/// `all`: every key; `quiet`: the LEDs are dim or dark now (zen, zen
/// off, or a bus suspend); `setting`: the brightness setting; `level`:
/// the brightness that shows now.
///
/// Returns the keys white in this frame, the keys forced off, and the
/// brightness. With no sign: nothing changes. With a sign: the Home keys
/// blink white over the effect; with no lit key that sends Home (the
/// S16's Home key has no LED, owner 2026-11-04), every key blinks, the
/// same 3 times. When `quiet`, the other keys are dark and the sign shows
/// at the setting, so it shows in zen and zen off too. A setting of 0
/// (the owner's LEDs off) shows nothing.
pub fn wake_sign(home: KeySet, all: KeySet, shown: Shown, quiet: bool, setting: u8, level: u8) -> (KeySet, KeySet, u8) {
    if shown.sign.is_none() {
        return (KeySet::EMPTY, KeySet::EMPTY, level);
    }
    let keys = if home == KeySet::EMPTY { all } else { home };
    let white = if shown.blink { keys } else { KeySet::EMPTY };
    if quiet { (white, KeySet(all.0 & !white.0), setting) } else { (white, KeySet::EMPTY, level) }
}

/// The rumble level for the lights: the stronger of the two motors
/// (XInput's left and right), 0 to 255; while the Rumble page previews
/// (`preview`), at least [`RUMBLE_PREVIEW_LEVEL`].
pub fn rumble_level(rumble: (u8, u8), preview: bool) -> u8 {
    let level = rumble.0.max(rumble.1);
    if preview { level.max(RUMBLE_PREVIEW_LEVEL) } else { level }
}

/// The rumble strength of the Rumble page's preview: 75 % (191 of 255),
/// a strong rumble that still leaves room above it (the blink rate and
/// depth follow the strength).
pub const RUMBLE_PREVIEW_LEVEL: u8 = 191;

/// The OLED menu's Rumble page is open (owner, 2026-10-29): the rumble
/// (effect, colour) and the speed as chosen there. The lights show them in place of the
/// profile's, as if a rumble of [`RUMBLE_PREVIEW_LEVEL`] were on, until
/// the page closes. No host rumble is faked on core 0.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RumblePreview {
    pub rumble: Rumble,
    pub speed: u8,
}

/// The rumble and its speed that the lights take, and whether they preview:
/// the profile's, or the Rumble page's `preview`.
pub fn rumble_choice(profile: &Profile, preview: Option<RumblePreview>) -> (Rumble, u8, bool) {
    match preview {
        Some(p) => (p.rumble, p.speed, true),
        None => (profile.rumble, profile.rumble_speed, false),
    }
}
