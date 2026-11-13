//! What the lights task gives the composer (M3 parts C to E,
//! `pad-rp/src/lights_input.rs`): the effect and the colours with the
//! menu's preview, the keys in their turbo off half, the keys that send Caps
//! Lock, the rumble level. The expected keys come from the S16's factory
//! pin map (`profile::PIN_MAP`).

use pad_rp_host_tests::board::{MODEL, gpio, keys};
use pad_rp_host_tests::lights_input::{
    KeyActions, LedsPreview, RUMBLE_PREVIEW_LEVEL, RumblePreview, key_colours, led_choice, rumble_choice, rumble_level,
};
use pad_rp_host_tests::profile::PIN_MAP;
use padii_boards::KeyId;
use padii_config::{
    ColourSet, EffectChoice, EffectSpeed, Global, KeyColours, KeyLed, LedChoice, LedColours, LedEffect, Profile, Rgb,
    Rumble, RumbleEffect, factory_default, factory_global,
};
use padii_core::{Buttons, Dpad, PinMap};
use padii_identity::keyboard::{DEFAULT_KEYMAP, Keymap, key};
use padii_lights::KeySet;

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

fn fx(effect: LedEffect) -> EffectChoice {
    EffectChoice::Effect(EffectSpeed::new(effect))
}

fn choice(effect: EffectChoice, colours: LedColours) -> LedChoice {
    LedChoice { effect, colours }
}

/// The profile's key colours (field 17, 2026-10-29) show with "from
/// profile" and with field 14; the global colours for every profile (or
/// their preview) hide them.
#[test]
fn the_key_colours_follow_the_global_setting() {
    let (mut g, mut p) = config();
    assert_eq!(key_colours(&g, None, &p), None);
    let k = KeyColours { default: Some(KeyLed::NONE.with_rest(Some(Rgb(0x20_3040)))), keys: None };
    p.key_colours = Some(k.clone());
    p.led_colours = Some(LedColours::Set(ColourSet::Jewels));
    assert_eq!(key_colours(&g, None, &p), Some(&k));
    let from_profile = LedsPreview { effect: None, colours: None };
    assert_eq!(key_colours(&g, Some(from_profile), &p), Some(&k));
    let all = LedsPreview { effect: None, colours: Some(LedColours::Default) };
    assert_eq!(key_colours(&g, Some(all), &p), None);
    g.led_colours = Some(LedColours::Default);
    assert_eq!(key_colours(&g, None, &p), None);
    // The menu's "From profile" preview shows them again.
    assert_eq!(key_colours(&g, Some(from_profile), &p), Some(&k));
}

/// Round 18: the effect and the colours resolve each on its own.
#[test]
fn the_choice_follows_the_settings_and_the_preview() {
    let (mut g, mut p) = config();
    let none = |_| false;
    // The factory config: no profile choice, the fallbacks (Pressed, the
    // default colours).
    assert_eq!(led_choice(&g, None, &p, none), choice(fx(LedEffect::Pressed), LedColours::Default));
    p.led_effect = Some(fx(LedEffect::Chase));
    p.led_colours = Some(LedColours::Set(ColourSet::Jewels));
    let chase_jewels = choice(fx(LedEffect::Chase), LedColours::Set(ColourSet::Jewels));
    assert_eq!(led_choice(&g, None, &p, none), chase_jewels);
    // The menu's preview wins while it shows; "From profile" there is the
    // profile's choice, also when the global setting forces one.
    let rainbow = LedsPreview { effect: Some(fx(LedEffect::Rainbow)), colours: None };
    let want = choice(fx(LedEffect::Rainbow), LedColours::Set(ColourSet::Jewels));
    assert_eq!(led_choice(&g, Some(rainbow), &p, none), want);
    g.led_effect = Some(fx(LedEffect::Static));
    g.led_colours = Some(LedColours::Default);
    assert_eq!(led_choice(&g, None, &p, none), choice(fx(LedEffect::Static), LedColours::Default));
    let from_profile = LedsPreview { effect: None, colours: None };
    assert_eq!(led_choice(&g, Some(from_profile), &p, none), chase_jewels);
    // A preset runs only when its slot holds one.
    g.led_effect = None;
    g.led_colours = None;
    p.led_colours = Some(LedColours::Custom(2));
    assert_eq!(led_choice(&g, None, &p, none), choice(fx(LedEffect::Chase), LedColours::Default));
    assert_eq!(led_choice(&g, None, &p, |n| n == 2), choice(fx(LedEffect::Chase), LedColours::Custom(2)));
    let custom = LedsPreview { effect: Some(EffectChoice::OfPreset(5)), colours: Some(LedColours::Custom(5)) };
    let want = choice(EffectChoice::OfPreset(5), LedColours::Custom(5));
    assert_eq!(led_choice(&g, Some(custom), &p, |n| n == 5), want);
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
    assert_eq!([(0, 0), (200, 10), (10, 255)].map(|r| rumble_level(r, false)), [0, 200, 255]);
}

/// The Rumble page's preview (owner, 2026-10-29): the lights see a
/// rumble of 75 % with no host rumble, and a stronger host rumble still
/// shows as it is.
#[test]
fn the_rumble_preview_is_a_fixed_strength() {
    assert_eq!(RUMBLE_PREVIEW_LEVEL, 191);
    assert_eq!([(0, 0), (200, 10), (10, 255)].map(|r| rumble_level(r, true)), [191, 200, 255]);
}

/// The lights take the page's style and speed in place of the profile's
/// while it previews, and the profile's otherwise.
#[test]
fn the_rumble_choice_takes_the_preview() {
    let profile = factory_default(&MODEL);
    assert_eq!(rumble_choice(&profile, None), (profile.rumble, profile.rumble_speed, false));
    let quake = Rumble::of(RumbleEffect::Earthquake);
    let p = RumblePreview { rumble: quake, speed: 100 };
    assert_eq!(rumble_choice(&profile, Some(p)), (quake, 100, true));
}
