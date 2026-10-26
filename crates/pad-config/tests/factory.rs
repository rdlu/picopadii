//! The factory defaults per model. The S16 profile equals the compiled
//! M1 profile: `pad-rp/host-tests/tests/factory_profile.rs`.

use pad_boards::haute42_cosmox::{S13, S16, keys};
use pad_config::*;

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

#[test]
fn the_quick_functions_of_section_7_4() {
    for model in [&S16, &S13] {
        let g = factory_global(model);
        let q = |k| *g.quick.get(k).unwrap();
        assert_eq!([q(keys::B3), q(keys::B4), q(keys::R1), q(keys::L1)], [0, 1, 2, 3].map(QuickFn::Favorite));
        assert_eq!(
            [q(keys::B1), q(keys::B2), q(keys::R2), q(keys::L2)],
            [QuickFn::ColourPrev, QuickFn::ColourNext, QuickFn::BrightnessDown, QuickFn::BrightnessUp]
        );
        assert_eq!(q(keys::UP2), QuickFn::InputMode);
        assert_eq!(q(keys::LEFT), QuickFn::SocdCycle);
        assert_eq!(q(keys::DOWN), QuickFn::DpadCycle);
        assert_eq!(q(keys::RIGHT), QuickFn::LedsToggle);
        assert_eq!(q(keys::UP), QuickFn::LedEffectCycle);
        assert_eq!(g.quick.len(), 13);
        assert_eq!(g.fn_hold_ms, 5000);
        assert_eq!(g.theme.as_str(), "modern-b");
        assert_eq!(g.default_mode, InputMode::XInput);
        assert_eq!(g.boot_keys.len(), 5);
    }
}
