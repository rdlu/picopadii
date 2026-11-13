//! The factory defaults: what a pad runs with empty or broken storage,
//! and what an unset field resolves to.
//!
//! The profile is the M1 compiled profile (the firmware's `profile.rs`):
//! GP2040-CE's default action of each COSMOX pin, SOCD last wins, the
//! Turbo key unmapped (it is the Fn key on the S16, §7.4). The globals
//! hold the quick functions and the boot keys of §7.4.
//!
//! The defaults name keys of the Haute42 COSMOX board, the only board so
//! far; each is kept only when the model has the key (the S13 has no
//! second L3). A second board brings its own table, or moves these into
//! the board data.

use crate::codes::{Button, Direction, InputMode, KeyAction, QuickFn};
use crate::keymap::KeyBits;
use crate::keymap::KeyMap;
use crate::leds::{DEFAULT_RUMBLE_SPEED, EffectChoice, LedColours, Rumble};
use crate::resolve::{Global, Profile, ProfileMeta};
use crate::{DEFAULT_FN_HOLD_MS, DEFAULT_LED_BRIGHTNESS, DEFAULT_THEME, DEFAULT_TURBO_RATE, DEFAULT_ZEN_TAP};
use heapless::String;
use padii_boards::haute42_cosmox::keys;
use padii_boards::{KeyId, Model};
use padii_core::{Settings, SocdMode};

use Button as B;
use Direction as D;
use KeyAction::{Button as Btn, Dpad as Dir};

/// The pin map of the M1 profile, by key.
const MAP: [(KeyId, KeyAction); 20] = [
    (keys::UP, Dir(D::Up)),
    (keys::DOWN, Dir(D::Down)),
    (keys::RIGHT, Dir(D::Right)),
    (keys::LEFT, Dir(D::Left)),
    (keys::B1, Btn(B::South)),
    (keys::B2, Btn(B::East)),
    (keys::R2, Btn(B::Tr2)),
    (keys::L2, Btn(B::Tl2)),
    (keys::B3, Btn(B::West)),
    (keys::B4, Btn(B::North)),
    (keys::R1, Btn(B::Tr)),
    (keys::L1, Btn(B::Tl)),
    (keys::S1, Btn(B::Select)),
    (keys::S2, Btn(B::Start)),
    (keys::L3, Btn(B::Thumbl)),
    (keys::R3, Btn(B::Thumbr)),
    (keys::A1, Btn(B::Mode)),
    (keys::A2, Btn(B::Misc1)),
    (keys::L3B, Btn(B::Thumbl)),
    (keys::UP2, Dir(D::Up)),
];

/// The quick functions (§7.4), on keys that the S16 and the S13 share.
/// No favourites since round 9 (2026-10-26): the profiles layer has a
/// key per slot, and the firmware ignores `QuickFn::Favorite`.
const QUICK: [(KeyId, QuickFn); 10] = [
    // Right hand, bottom row: the LED colour and brightness.
    (keys::B1, QuickFn::ColourPrev),
    (keys::B2, QuickFn::ColourNext),
    (keys::R2, QuickFn::BrightnessDown),
    (keys::L2, QuickFn::BrightnessUp),
    // Left hand.
    (keys::UP2, QuickFn::InputMode),
    (keys::LEFT, QuickFn::SocdCycle),
    (keys::DOWN, QuickFn::DpadCycle),
    (keys::RIGHT, QuickFn::LedsToggle),
    (keys::UP, QuickFn::LedEffectCycle),
    // The zen cycle (round 15) on R3: a key that never had a factory
    // quick function, so a record saved before round 9 (its favourites
    // on B3, B4, R1, L1) does not hide it.
    (keys::R3, QuickFn::ZenCycle),
];

/// The boot keys (§7.4; built in M1, the Switch Pro, HORI and XInput++
/// keys from the owner, 2026-10-30).
const BOOT_KEYS: [(KeyId, InputMode); 7] = [
    (keys::B1, InputMode::SwitchPro),
    (keys::B2, InputMode::XInput),
    (keys::B3, InputMode::Hid),
    (keys::L2, InputMode::Switch),
    (keys::R1, InputMode::XInputPlus),
    (keys::R2, InputMode::Keyboard),
    (keys::R3, InputMode::Learn),
];

/// The direction settings of the M1 profile: SOCD last wins (owner,
/// 2026-10-25), the D-pad as the D-pad, no 4-way, no invert.
pub const SETTINGS: Settings = Settings { socd: SocdMode::LastWins, ..Settings::new() };

/// The factory profile for `model`.
pub fn factory_default(model: &Model) -> Profile {
    let mut map = KeyMap::new();
    for (k, a) in MAP {
        if model.key(k).is_some() {
            // The map holds more keys than any model has.
            let _ = map.set(k, a);
        }
    }
    Profile {
        map,
        settings: SETTINGS,
        fn_tap: KeyAction::Turbo,
        shift: KeyMap::new(),
        mode: None,
        led_effect: None,
        led_colours: None,
        turbo: KeyBits::new(),
        rumble: Rumble::DEFAULT,
        rumble_speed: DEFAULT_RUMBLE_SPEED,
        key_colours: None,
        variants: heapless::Vec::new(),
        favourites: heapless::Vec::new(),
        added: crate::AddedSettings::DEFAULT,
    }
}

/// The name and flag of the factory profile (slot 0).
pub fn factory_meta() -> ProfileMeta {
    ProfileMeta { name: String::try_from("Default").unwrap_or_default(), enabled: true }
}

/// The factory global settings for `model`.
pub fn factory_global(model: &Model) -> Global {
    let mut quick = KeyMap::new();
    for (k, f) in QUICK {
        if model.key(k).is_some() {
            let _ = quick.set(k, f);
        }
    }
    let mut boot_keys = KeyMap::new();
    for (k, m) in BOOT_KEYS {
        if model.key(k).is_some() {
            let _ = boot_keys.set(k, Some(m));
        }
    }
    Global {
        default_profile: 0,
        theme: String::try_from(DEFAULT_THEME).unwrap_or_default(),
        inverted_bar: None,
        sidebar: None,
        led_brightness: DEFAULT_LED_BRIGHTNESS,
        fn_hold_ms: DEFAULT_FN_HOLD_MS,
        keep_layer_open: false,
        quick,
        default_mode: InputMode::XInput,
        boot_keys,
        led_effect: None,
        led_colours: None,
        effect_fallback: EffectChoice::DEFAULT,
        colours_fallback: LedColours::Default,
        turbo_rate: DEFAULT_TURBO_RATE,
        zen_tap: DEFAULT_ZEN_TAP,
        name: String::new(),
        added: crate::Added::Off,
    }
}
