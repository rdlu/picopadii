//! A profile's key colours (field 17, owner 2026-10-29) in the composer:
//! the rest and pressed colours, the brightness steps, off, zen, and the
//! colours of field 14 under them. Each expected value is worked out by
//! hand in the comments from the rules (FIELDS.md, the CIE L* curve),
//! not from the composer's output.

use padii_boards::{Face, Key, KeyId, Labels, Model, ModelStatus, Shape, Size, Status};
use padii_config::{DEFAULT_RUMBLE_SPEED, EffectSpeed, KeyColours, KeyLed, KeyMap, LedEffect, LedPreset, Rgb, Rumble};
use padii_core::PinMap;
use padii_lights::{Colours, Input, KeySet, Layout, Look, Motion, Rgb8, Theme, compose};

const NO_LABELS: Labels = Labels { xbox: None, ps: None, switch: None };

const fn key(id: u8, x: u16, leds: &'static [u8]) -> Key {
    Key {
        id: KeyId(id),
        gpio: id,
        face: Face::Top,
        x,
        y: 100,
        size: Size::Large,
        shape: Shape::Round,
        leds,
        labels: NO_LABELS,
    }
}

/// Four keys in a line; the LED chain runs right to left: LED 3 is under
/// key 0. A key on GPIO `n` has ID `n`.
const LINE: Model = Model {
    id: "test-line",
    name: "Line",
    status: ModelStatus {
        keys: Status::Unverified,
        leds: Status::Unverified,
        positions: Status::Unverified,
        labels: Status::Unverified,
    },
    plate_width: 300,
    plate_height: 200,
    large: 100,
    small: 50,
    jumbo: None,
    fn_key: None,
    keys: &[key(0, 0, &[3]), key(1, 100, &[2]), key(2, 200, &[1]), key(3, 300, &[0])],
};

const WHITE: u32 = 0xFF_FFFF;

fn grey(v: u8) -> Rgb8 {
    Rgb8::new(v, v, v)
}

fn led(rest: Option<u32>, rest_b: Option<i8>, pressed: Option<u32>, pressed_b: Option<i8>) -> KeyLed {
    KeyLed::new(rest.map(Rgb), rest_b, pressed.map(Rgb), pressed_b)
}

fn colours(default: Option<KeyLed>, keys: &[(u8, KeyLed)]) -> KeyColours {
    let mut m = KeyMap::new();
    for (k, e) in keys {
        m.set(KeyId(*k), *e).unwrap();
    }
    KeyColours { default, keys: (!m.is_empty()).then_some(m) }
}

fn theme(effect: LedEffect, c: Colours<'_>, keys: &KeyColours) -> Theme {
    let look = Look {
        effect: EffectSpeed::new(effect),
        colours: c,
        rumble: Rumble::DEFAULT,
        rumble_speed: DEFAULT_RUMBLE_SPEED,
    };
    Theme::with_keys(&Layout::new(&LINE), look, &PinMap::empty(), Some(keys))
}

/// LEDs 0–3: keys 3, 2, 1, 0.
fn frame(theme: &Theme, input: Input) -> [Rgb8; 4] {
    compose(&Layout::new(&LINE), theme, &Motion::new(), &input)
}

fn all_pressed() -> KeySet {
    (0..4).fold(KeySet::EMPTY, KeySet::with)
}

/// The default entry white +1 at rest; key 1 pressed white -1; key 2 off
/// at rest; key 3 off when pressed.
fn sample() -> KeyColours {
    colours(
        Some(led(Some(WHITE), Some(1), None, None)),
        &[
            (1, led(None, None, Some(WHITE), Some(-1))),
            (2, led(Some(0), None, None, None)),
            (3, led(None, None, Some(0), None)),
        ],
    )
}

/// White at a level, `255 × Y(L)` rounded, `Y(L) = ((L + 16) / 116)³`:
/// 60 → 0.2812 × 255 = 71.7 → 72; 50 → 46.97 → 47; 40 → 28.7 → 29;
/// 30 → 15.9 → 16; 10 → 2.87 → 3.
#[test]
fn rest_and_pressed_with_steps() {
    let t = theme(LedEffect::Pressed, Colours::Default, &sample());
    // At rest, global 50: keys 0, 1 and 3 white at 50 + 1 step = 60; key
    // 2 off.
    let rest = frame(&t, Input::new(0, KeySet::EMPTY, 50));
    assert_eq!(rest, [grey(72), Rgb8::OFF, grey(72), grey(72)]);
    // Pressed: key 0 has no pressed part: the default colours' pressed
    // white, no step (50). Key 1: white -1 step (40). Key 2: off at rest,
    // but its press is its own: the default colours' white (50). Key 3:
    // pressed off.
    let pressed = frame(&t, Input::new(0, all_pressed(), 50));
    assert_eq!(pressed, [Rgb8::OFF, grey(47), grey(29), grey(47)]);
}

#[test]
fn the_steps_stop_at_the_ends() {
    let up = colours(Some(led(Some(WHITE), Some(3), Some(WHITE), Some(-3))), &[]);
    let t = theme(LedEffect::Pressed, Colours::Default, &up);
    // 90 + 3 stops at 100: 255.
    assert_eq!(frame(&t, Input::new(0, KeySet::EMPTY, 90))[0], grey(255));
    // 7 - 3 stops at 1: white 0.28 rounds to 0, a lit key stays lit: 1.
    assert_eq!(frame(&t, Input::new(0, all_pressed(), 7))[0], grey(1));
    // Global off stays off.
    assert_eq!(frame(&t, Input::new(0, KeySet::EMPTY, 0)), [Rgb8::OFF; 4]);
    assert_eq!(frame(&t, Input::new(0, all_pressed(), 0)), [Rgb8::OFF; 4]);
}

/// Zen shows every key at its fixed level: the steps do not apply.
#[test]
fn zen_ignores_the_steps() {
    let t = theme(LedEffect::Pressed, Colours::Default, &sample());
    let mut zen = Input::new(0, KeySet::EMPTY, 10);
    zen.key_steps = false;
    // 10, not 10 + 1 step (15).
    assert_eq!(frame(&t, zen), [grey(3), Rgb8::OFF, grey(3), grey(3)]);
    // The same input with the steps: 15 → Y 0.0191 × 255 = 4.87 → 5.
    assert_eq!(frame(&t, Input::new(0, KeySet::EMPTY, 10)), [grey(5), Rgb8::OFF, grey(5), grey(5)]);
}

/// A key that no entry names, with no default entry, keeps the colours
/// of field 14 (here a custom preset): its colour, its pressed colour,
/// no step.
#[test]
fn an_unlisted_key_keeps_field_14() {
    let mut preset = LedPreset { pressed: Some(Rgb(0x00_FF00)), ..LedPreset::default() };
    for k in 0..4 {
        preset.colours.set(KeyId(k), Rgb(0x00_00FF)).unwrap();
    }
    // Only key 0, with a red rest colour and a step that does nothing at
    // 100.
    let k = colours(None, &[(0, led(Some(0xFF_0000), Some(1), None, None))]);
    let t = theme(LedEffect::Pressed, Colours::Custom(&preset), &k);
    let rest = frame(&t, Input::new(0, KeySet::EMPTY, 100));
    assert_eq!(rest, [Rgb8::new(0, 0, 255), Rgb8::new(0, 0, 255), Rgb8::new(0, 0, 255), Rgb8::new(255, 0, 0)]);
    // Pressed: key 0's pressed part falls back to the preset's pressed
    // colour, as every other key's.
    assert_eq!(frame(&t, Input::new(0, all_pressed(), 100)), [Rgb8::new(0, 255, 0); 4]);
}

/// The default entry off, one key lit: the others are dark, in Static
/// and in the rainbow, which runs over the one lit key's colour.
#[test]
fn the_default_entry_off_with_one_key_lit() {
    let k = colours(Some(led(Some(0), None, None, None)), &[(1, led(Some(0xFF_0000), None, None, None))]);
    let t = theme(LedEffect::Static, Colours::Default, &k);
    assert_eq!(frame(&t, Input::new(0, KeySet::EMPTY, 100)), [Rgb8::OFF, Rgb8::OFF, Rgb8::new(255, 0, 0), Rgb8::OFF]);
    let t = theme(LedEffect::Rainbow, Colours::Default, &k);
    for now in [0, 700, 1900, 3300] {
        let f = frame(&t, Input::new(now, KeySet::EMPTY, 100));
        assert_eq!([f[0], f[1], f[3]], [Rgb8::OFF; 3], "only key 1 is lit at {now} ms");
        assert_ne!(f[2], Rgb8::OFF);
    }
}

/// Without field 17, the theme is the one of `Theme::new`.
#[test]
fn no_key_colours_is_the_old_theme() {
    let l = Layout::new(&LINE);
    let look = Look {
        effect: EffectSpeed::new(LedEffect::Pressed),
        colours: Colours::Default,
        rumble: Rumble::DEFAULT,
        rumble_speed: DEFAULT_RUMBLE_SPEED,
    };
    assert_eq!(Theme::with_keys(&l, look, &PinMap::empty(), None), Theme::new(&l, look, &PinMap::empty()));
}
