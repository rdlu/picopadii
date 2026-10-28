//! What the lights task gives the composer (M3 parts C to E,
//! `pad-rp/src/lights_input.rs`): the LED choice with the menu's
//! preview, the keys in their turbo off half, the keys that send Caps
//! Lock, the rumble level. The expected keys come from the S16's factory
//! pin map (`profile::PIN_MAP`).

use pad_boards::KeyId;
use pad_config::{Global, LedEffect, LedRef, LedSetting, Profile, factory_default, factory_global};
use pad_core::{Buttons, Dpad, PinMap};
use pad_identity::keyboard::{DEFAULT_KEYMAP, Keymap, key};
use pad_lights::KeySet;
use pad_rp_host_tests::board::{MODEL, gpio, keys};
use pad_rp_host_tests::lights_input::{KeyActions, led_choice, rumble_level};
use pad_rp_host_tests::profile::PIN_MAP;

/// The key index (the model file's order) of `id`.
fn at(id: KeyId) -> usize {
    MODEL.keys.iter().position(|k| k.id == id).unwrap()
}

fn set(ids: &[KeyId]) -> KeySet {
    ids.iter().fold(KeySet::EMPTY, |s, id| s.with(at(*id)))
}

fn pin(id: KeyId) -> u64 {
    1 << gpio(id)
}

fn config() -> (Global, Profile) {
    (factory_global(&MODEL), factory_default(&MODEL))
}

const NONE: (Buttons, Dpad) = (Buttons::NONE, Dpad::NONE);

#[test]
fn the_choice_follows_the_settings_and_the_preview() {
    let (mut g, mut p) = config();
    let none = |_| false;
    // The factory config: no profile choice, the fallback (Pressed).
    assert_eq!(led_choice(&g, None, &p, none), LedRef::Builtin(LedEffect::Pressed));
    p.leds = Some(LedRef::Builtin(LedEffect::Chase));
    assert_eq!(led_choice(&g, None, &p, none), LedRef::Builtin(LedEffect::Chase));
    // The menu's preview wins while it shows; "From profile" there is the
    // profile's choice, also when the global setting forces an effect.
    let rainbow = Some(LedSetting::Builtin(LedEffect::Rainbow));
    assert_eq!(led_choice(&g, rainbow, &p, none), LedRef::Builtin(LedEffect::Rainbow));
    g.leds = LedSetting::Builtin(LedEffect::Static);
    assert_eq!(led_choice(&g, None, &p, none), LedRef::Builtin(LedEffect::Static));
    assert_eq!(led_choice(&g, Some(LedSetting::FromProfile), &p, none), LedRef::Builtin(LedEffect::Chase));
    // A custom slot runs only when it holds a preset.
    g.leds = LedSetting::FromProfile;
    p.leds = Some(LedRef::Custom(2));
    assert_eq!(led_choice(&g, None, &p, none), LedRef::Builtin(LedEffect::Pressed));
    assert_eq!(led_choice(&g, None, &p, |n| n == 2), LedRef::Custom(2));
    assert_eq!(led_choice(&g, Some(LedSetting::Custom(5)), &p, |n| n == 5), LedRef::Custom(5));
}

/// Part D: a held turbo key is in its off half when its button is in
/// `held` (turbo's off half put back) and not in `out` (the report).
#[test]
fn turbo_off_keys() {
    let k = KeyActions::new(&MODEL, &PIN_MAP);
    let b1 = pin(keys::B1);
    let south = (Buttons::SOUTH, Dpad::NONE);
    // B1 (south) with turbo, held, in its off half: dark.
    assert_eq!(k.turbo_off(b1, b1, south, NONE), set(&[keys::B1]));
    // Its on half: lit.
    assert_eq!(k.turbo_off(b1, b1, south, south), KeySet::EMPTY);
    // Turbo off for B1: never dark (`held` and `out` differ for another
    // turbo key, B2).
    let both = (Buttons(Buttons::SOUTH.0 | Buttons::EAST.0), Dpad::NONE);
    assert_eq!(k.turbo_off(b1 | pin(keys::B2), pin(keys::B2), both, south), set(&[keys::B2]));
    // Not pressed: not dark (a released key is not in the sample).
    assert_eq!(k.turbo_off(0, b1, south, NONE), KeySet::EMPTY);
    // L3 (turbo) and L3B (no turbo) both give ThumbL: the report keeps it
    // from L3B, so L3 stays lit.
    let thumb = (Buttons::THUMBL, Dpad::NONE);
    let pins = pin(keys::L3) | pin(keys::L3B);
    assert_eq!(k.turbo_off(pins, pin(keys::L3), thumb, thumb), KeySet::EMPTY);
    // A direction: Up with turbo, dropped from the report's D-pad.
    let up = (Buttons::NONE, Dpad::UP);
    assert_eq!(k.turbo_off(pin(keys::UP), pin(keys::UP), up, NONE), set(&[keys::UP]));
    // No map (learn mode): never dark.
    let none = KeyActions::new(&MODEL, &PinMap::default());
    assert_eq!(none.turbo_off(b1, b1, south, NONE), KeySet::EMPTY);
}

/// Proposal 6: the mark goes on the keys that send Caps Lock.
#[test]
fn the_keys_that_send_a_key() {
    let k = KeyActions::new(&MODEL, &PIN_MAP);
    // The default keymap has no Caps Lock key: no key shows the mark.
    assert_eq!(k.sending(&DEFAULT_KEYMAP, key::CAPS_LOCK), KeySet::EMPTY);
    // Z is South (B1); Up is the D-pad's up (Up and Up2).
    assert_eq!(k.sending(&DEFAULT_KEYMAP, key::Z), set(&[keys::B1]));
    assert_eq!(k.sending(&DEFAULT_KEYMAP, key::UP), set(&[keys::UP, keys::UP2]));
    // A keymap with Caps Lock on ThumbL (bit 10): L3 and L3B.
    let mut map = Keymap { ..DEFAULT_KEYMAP };
    map.buttons[10] = key::CAPS_LOCK;
    assert_eq!(k.sending(&map, key::CAPS_LOCK), set(&[keys::L3, keys::L3B]));
    // Usage 0 is "no key", never a match.
    assert_eq!(k.sending(&DEFAULT_KEYMAP, 0), KeySet::EMPTY);
}

#[test]
fn the_rumble_level_is_the_stronger_motor() {
    assert_eq!([(0, 0), (200, 10), (10, 255)].map(rumble_level), [0, 200, 255]);
}
