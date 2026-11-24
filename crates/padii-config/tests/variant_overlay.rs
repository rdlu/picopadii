//! The key map overlay of a variant (owner, 2026-11-24, configuration
//! §7.1.2): keys 4 and 5, the checks, and the merge over a profile.

use padii_boards::haute42_cosmox::{S16, keys};
use padii_config::codes::{Button, Direction};
use padii_config::text::WireText;
use padii_config::{
    KeyAction, MAX_VARIANT_LEN, OverlayError, OverlayErrorKind, OverlayField, VariantError, VariantRecord,
    decode_section, encode_variant, factory_default,
};

fn named(name: &str) -> VariantRecord {
    VariantRecord { name: WireText::new(name).unwrap(), ..VariantRecord::new() }
}

fn encode(v: &VariantRecord) -> Vec<u8> {
    let mut buf = [0u8; MAX_VARIANT_LEN];
    let n = encode_variant(v, &mut buf).unwrap();
    buf[..n].to_vec()
}

fn overlay_error(field: OverlayField, key: padii_boards::KeyId, kind: OverlayErrorKind) -> VariantError {
    VariantError::Overlay(OverlayError { field, key, kind })
}

#[test]
fn the_overlay_round_trips() {
    let mut v = named("Modern");
    v.map.set(keys::B1, KeyAction::Button(Button::North)).unwrap();
    v.map.set(keys::R2, KeyAction::None).unwrap();
    v.shift.set(keys::B2, KeyAction::Macro(3)).unwrap();
    assert!(v.has_overlay());
    let bytes = encode(&v);
    let back: VariantRecord = decode_section(&bytes).unwrap();
    assert_eq!(back, v);
    assert_eq!(back.check(), Ok(()));
    assert_eq!(back.check_model(&S16), Ok(()));
}

#[test]
fn an_empty_overlay_is_left_out() {
    let v = named("x");
    assert!(!v.has_overlay());
    let bytes = encode(&v);
    // {1: "x", 3: []} with the schema: three pairs, no key 4 or 5.
    assert_eq!(bytes[0], 0xA3);
    // An empty map on the wire reads as no overlay, and encodes the same
    // as an absent key.
    let mut with_empty = bytes.clone();
    with_empty[0] = 0xA5;
    with_empty.extend_from_slice(&[0x04, 0xA0, 0x05, 0xA0]);
    let back: VariantRecord = decode_section(&with_empty).unwrap();
    assert_eq!(back, v);
    assert_eq!(encode(&back), bytes);
}

#[test]
fn a_variant_with_an_overlay_and_no_macros_is_valid() {
    let mut v = named("Layout only");
    v.map.set(keys::L1, KeyAction::Dpad(Direction::Up)).unwrap();
    assert!(v.macros.is_empty());
    assert_eq!(v.check(), Ok(()));
}

#[test]
fn the_checks_with_no_model() {
    let mut twice = named("x");
    twice.map.0.push((keys::B1, KeyAction::None)).unwrap();
    twice.map.0.push((keys::B1, KeyAction::Button(Button::South))).unwrap();
    assert_eq!(twice.check(), Err(overlay_error(OverlayField::Map, keys::B1, OverlayErrorKind::Twice)));

    let mut twice = named("x");
    twice.shift.0.push((keys::B2, KeyAction::None)).unwrap();
    twice.shift.0.push((keys::B2, KeyAction::None)).unwrap();
    assert_eq!(twice.check(), Err(overlay_error(OverlayField::Shift, keys::B2, OverlayErrorKind::Twice)));

    let mut index = named("x");
    index.shift.set(keys::B3, KeyAction::Macro(16)).unwrap();
    assert_eq!(index.check(), Err(overlay_error(OverlayField::Shift, keys::B3, OverlayErrorKind::MacroIndex)));
    index.shift.set(keys::B3, KeyAction::Macro(15)).unwrap();
    assert_eq!(index.check(), Ok(()));
}

#[test]
fn the_checks_with_the_model() {
    // The S16's Fn key is the turbo key (ID 20): it cannot move.
    assert_eq!(S16.fn_key, Some(keys::TURBO));
    let mut fn_key = named("x");
    fn_key.map.set(keys::TURBO, KeyAction::Button(Button::South)).unwrap();
    assert_eq!(fn_key.check(), Ok(()));
    assert_eq!(fn_key.check_model(&S16), Err(overlay_error(OverlayField::Map, keys::TURBO, OverlayErrorKind::FnKey)));

    let mut off = named("x");
    off.shift.set(padii_boards::KeyId(60), KeyAction::None).unwrap();
    assert_eq!(
        off.check_model(&S16),
        Err(overlay_error(OverlayField::Shift, padii_boards::KeyId(60), OverlayErrorKind::NotOnModel))
    );
}

#[test]
fn the_merge_replaces_only_the_named_keys() {
    let profile = factory_default(&S16);
    let mut v = named("x");
    v.map.set(keys::B1, KeyAction::Button(Button::North)).unwrap();
    v.shift.set(keys::B2, KeyAction::Macro(0)).unwrap();
    // Skipped: the Fn key and a key that is not on the model.
    v.map.set(keys::TURBO, KeyAction::Button(Button::South)).unwrap();
    v.map.set(padii_boards::KeyId(60), KeyAction::None).unwrap();

    let mut merged = profile.clone();
    merged.lay_variant(&v, &S16);
    assert_eq!(merged.map.get(keys::B1), Some(&KeyAction::Button(Button::North)));
    assert_eq!(merged.shift.get(keys::B2), Some(&KeyAction::Macro(0)));
    assert_eq!(merged.map.get(keys::TURBO), profile.map.get(keys::TURBO));
    assert_eq!(merged.map.get(padii_boards::KeyId(60)), None);
    // Every other key, SOCD, the D-pad mode and the Fn tap: the profile's.
    for (k, a) in profile.map.iter().filter(|(k, _)| *k != keys::B1) {
        assert_eq!(merged.map.get(k), Some(a));
    }
    assert_eq!(merged.map.len(), profile.map.len());
    assert_eq!(merged.settings, profile.settings);
    assert_eq!(merged.fn_tap, profile.fn_tap);

    // No overlay: no change.
    let mut same = profile.clone();
    same.lay_variant(&named("y"), &S16);
    assert_eq!(same, profile);
}
