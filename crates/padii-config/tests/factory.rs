//! The factory defaults per model. The S16 profile equals the compiled
//! M1 profile: the firmware's host test `factory_profile.rs`.

use padii_boards::haute42_cosmox::{S13, S16, keys};
use padii_config::*;

#[test]
fn each_model_keeps_only_its_keys() {
    let s16 = factory_default(&S16);
    let s13 = factory_default(&S13);
    assert_eq!(s16.map.len(), 20);
    assert_eq!(s16.map.get(keys::TURBO), None, "turbo is the Fn key, unmapped");
    assert_eq!(s16.map.get(keys::L3B), Some(&KeyAction::Button(Button::Thumbl)));
    assert_eq!(s13.map.get(keys::L3B), None);
    for (k, _) in s13.map.iter() {
        assert!(S13.key(k).is_some());
    }
    assert_eq!(s16.fn_tap, KeyAction::Turbo);
    assert!(s16.shift.is_empty());
}

/// The shift layer: the pin map with each shift entry laid over it; a
/// key with no entry toggles turbo (round 12), so it gives nothing,
/// except the special keys and the Fn key.
#[test]
fn shift_map_lays_the_shift_layer_over_the_pin_map() {
    use padii_core::{Action, Buttons};
    let mut p = factory_default(&S16);
    let (base, _) = p.to_runtime(&S16);
    let gpio = |k| S16.key(k).unwrap().gpio as usize;
    let empty = p.shift_map(&S16, &base);
    for k in S16.keys {
        let g = k.gpio as usize;
        if SPECIAL_KEYS.contains(&k.id) || Some(k.id) == S16.fn_key {
            assert_eq!(empty.0[g], base.0[g], "{:?} keeps its action", k.id);
        } else {
            assert_eq!(empty.0[g], Action::None, "{:?} toggles turbo", k.id);
        }
    }
    p.shift.set(keys::B1, KeyAction::Button(Button::North)).unwrap();
    p.shift.set(keys::B2, KeyAction::None).unwrap();
    p.shift.set(keys::B3, KeyAction::Turbo).unwrap();
    p.shift.set(keys::L1, KeyAction::SocdCycle).unwrap();
    let shift = p.shift_map(&S16, &base);
    assert_eq!(shift.0[gpio(keys::B1)], Action::Button(Buttons::NORTH));
    assert_eq!(shift.0[gpio(keys::B2)], Action::None);
    assert_eq!(shift.0[gpio(keys::B3)], Action::None);
    assert_eq!(shift.0[gpio(keys::B4)], Action::None);
    assert_eq!(shift.0[gpio(keys::S2)], base.0[gpio(keys::S2)]);
    // Which Fn + key presses toggle turbo: no entry, or `turbo`.
    let toggles = p.turbo_toggle_pins(&S16);
    let bit = |k| 1u64 << gpio(k);
    for (k, want) in [
        (keys::B1, false),
        (keys::B2, false),
        (keys::B3, true),
        (keys::B4, true),
        (keys::L1, false),
        (keys::UP, true),
        (keys::S1, false),
        (keys::S2, false),
        (keys::A1, false),
        (keys::A2, false),
        (keys::TURBO, false),
    ] {
        assert_eq!(toggles & bit(k) != 0, want, "{k:?}");
        assert_eq!(p.fn_toggles_turbo(&S16, k), want, "{k:?}");
    }
}

/// The turbo keys: a toggle adds and removes; the special keys and the
/// Fn key never take turbo; the pins leave out a key that cannot have it.
#[test]
fn turbo_toggles_and_pins() {
    let mut p = factory_default(&S16);
    assert!(p.turbo.is_empty());
    assert_eq!(p.toggle_turbo(&S16, keys::B1), Some(true));
    assert_eq!(p.toggle_turbo(&S16, keys::LEFT), Some(true));
    assert_eq!(p.toggle_turbo(&S16, keys::B1), Some(false));
    assert_eq!(p.toggle_turbo(&S16, keys::B1), Some(true));
    for k in [keys::S1, keys::S2, keys::A1, keys::A2, keys::TURBO] {
        assert_eq!(p.toggle_turbo(&S16, k), None, "{k:?}");
    }
    // The S13 has no second L3.
    assert_eq!(p.toggle_turbo(&S13, keys::L3B), None);
    let gpio = |k| S16.key(k).unwrap().gpio;
    assert_eq!(p.turbo_pins(&S16), 1u64 << gpio(keys::B1) | 1u64 << gpio(keys::LEFT));
    // A record may name a special key (validation allows any key of the
    // model): kept, never run.
    p.turbo.insert(keys::S2).unwrap();
    assert_eq!(p.turbo_pins(&S16), 1u64 << gpio(keys::B1) | 1u64 << gpio(keys::LEFT));
}

#[test]
fn the_quick_functions_of_section_7_4() {
    for model in [&S16, &S13] {
        let g = factory_global(model);
        let q = |k| *g.quick.get(k).unwrap();
        // No favourites since round 9: the profiles layer has every slot.
        assert!([keys::B3, keys::B4, keys::R1, keys::L1].iter().all(|k| g.quick.get(*k).is_none()));
        assert_eq!(
            [q(keys::B1), q(keys::B2), q(keys::R2), q(keys::L2)],
            [QuickFn::ColourPrev, QuickFn::ColourNext, QuickFn::BrightnessDown, QuickFn::BrightnessUp]
        );
        assert_eq!(q(keys::UP2), QuickFn::InputMode);
        assert_eq!(q(keys::LEFT), QuickFn::SocdCycle);
        assert_eq!(q(keys::DOWN), QuickFn::DpadCycle);
        assert_eq!(q(keys::RIGHT), QuickFn::LedsToggle);
        assert_eq!(q(keys::UP), QuickFn::LedEffectCycle);
        // Round 15: the zen cycle on R3 (both models have it).
        assert_eq!(q(keys::R3), QuickFn::ZenCycle);
        assert_eq!(g.quick.len(), 10);
        assert!(g.zen_tap, "a Fn tap cycles zen, as before the setting");
        assert_eq!(g.fn_hold_ms, 3000);
        assert_eq!(g.theme.as_str(), "modern-b");
        assert_eq!(g.default_mode, InputMode::XInput);
        // The boot keys (owner, 2026-10-30).
        let b = |k| g.boot_keys.get(k).copied().flatten();
        assert_eq!(
            [b(keys::B1), b(keys::B2), b(keys::B3), b(keys::L2), b(keys::R1), b(keys::R2), b(keys::R3)],
            [
                Some(InputMode::SwitchPro),
                Some(InputMode::XInput),
                Some(InputMode::Hid),
                Some(InputMode::Switch),
                Some(InputMode::XInputPlus),
                Some(InputMode::Keyboard),
                Some(InputMode::Learn),
            ]
        );
        assert_eq!(b(keys::B4), None, "B4 stays free");
        assert_eq!(g.boot_keys.len(), 7);
    }
}
