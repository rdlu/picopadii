//! Records are checked against the model; an error names the field.

use padii_boards::KeyId;
use padii_boards::haute42_cosmox::{BOARD, S13, S16, keys};
use padii_config::*;

fn map(entries: &[(KeyId, KeyAction)]) -> KeyMap<KeyAction, MAX_MAP_KEYS> {
    KeyMap(entries.iter().copied().collect())
}

#[test]
fn a_key_that_the_model_lacks_is_refused_with_its_path() {
    let r = ProfileRecord { map: Some(map(&[(keys::L3B, KeyAction::None)])), ..Default::default() };
    assert!(r.resolve(Slot::Stored(3), &S16).is_ok());
    let err = r.resolve(Slot::Stored(3), &S13).unwrap_err();
    assert_eq!(err.kind, ErrorKind::KeyNotOnModel);
    assert_eq!(err.named(&BOARD).to_string(), "profile[3].map[l3b]: key not on this model");
    assert_eq!(err.to_string(), "profile[3].map[18]: key not on this model");
    // A key ID that no board input has.
    let r = ProfileRecord { map: Some(map(&[(KeyId(200), KeyAction::None)])), ..Default::default() };
    assert_eq!(
        r.resolve(Slot::Game, &S16).unwrap_err().named(&BOARD).to_string(),
        "game.map[200]: key not on this model"
    );
}

#[test]
fn shift_quick_and_boot_keys_are_checked_too() {
    let r = ProfileRecord {
        shift: Some(KeyMap([(KeyId(30), KeyAction::Turbo)].into_iter().collect())),
        ..Default::default()
    };
    assert_eq!(
        r.resolve(Slot::Stored(0), &S16).unwrap_err().to_string(),
        "profile[0].shift[30]: key not on this model"
    );

    let g = GlobalRecord {
        quick: Some(KeyMap([(keys::L3B, QuickFn::ThemeCycle)].into_iter().collect())),
        ..Default::default()
    };
    assert!(g.resolve(&S16).is_ok());
    assert_eq!(g.resolve(&S13).unwrap_err().named(&BOARD).to_string(), "global.quick[l3b]: key not on this model");

    let g = GlobalRecord {
        quick: Some(KeyMap([(keys::L3, QuickFn::Favorite(16))].into_iter().collect())),
        ..Default::default()
    };
    assert_eq!(g.resolve(&S16).unwrap_err().named(&BOARD).to_string(), "global.quick[l3]: out of range (0–15)");

    let g = GlobalRecord {
        boot_keys: Some(KeyMap([(keys::L3B, Some(InputMode::Hid))].into_iter().collect())),
        ..Default::default()
    };
    assert_eq!(g.resolve(&S13).unwrap_err().named(&BOARD).to_string(), "global.boot_keys[l3b]: key not on this model");
}

#[test]
fn a_key_set_twice_is_refused() {
    let r = ProfileRecord {
        map: Some(map(&[(keys::B1, KeyAction::None), (keys::B2, KeyAction::None), (keys::B1, KeyAction::Turbo)])),
        ..Default::default()
    };
    assert_eq!(
        r.resolve(Slot::Stored(1), &S16).unwrap_err().named(&BOARD).to_string(),
        "profile[1].map[b1]: key set twice"
    );
}

#[test]
fn numbers_out_of_range_are_refused() {
    let cases: [(GlobalRecord, &str); 4] = [
        (
            GlobalRecord { default_profile: Some(16), ..Default::default() },
            "global.default_profile: out of range (0–15)",
        ),
        (
            GlobalRecord { led_brightness: Some(101), ..Default::default() },
            "global.led_brightness: out of range (0–100)",
        ),
        (GlobalRecord { fn_hold_ms: Some(100), ..Default::default() }, "global.fn_hold_ms: out of range (500–10000)"),
        (
            GlobalRecord { fn_hold_ms: Some(10_001), ..Default::default() },
            "global.fn_hold_ms: out of range (500–10000)",
        ),
    ];
    for (g, want) in cases {
        assert_eq!(g.resolve(&S16).unwrap_err().to_string(), want);
    }
    let g = GlobalRecord { theme: Some(WireText::TooLong(30)), ..Default::default() };
    assert_eq!(g.resolve(&S16).unwrap_err().to_string(), "global.theme: longer than 24 bytes");
}

#[test]
fn too_many_boot_keys_after_the_defaults() {
    // Five defaults plus four new keys: more than eight.
    let extra = [keys::L1, keys::L2, keys::R1, keys::B4];
    let g = GlobalRecord {
        boot_keys: Some(KeyMap(extra.iter().map(|k| (*k, Some(InputMode::Hid))).collect())),
        ..Default::default()
    };
    assert_eq!(g.resolve(&S16).unwrap_err().to_string(), "global.boot_keys: more than 8 keys");
}

#[test]
fn the_model_id() {
    assert_eq!(resolve_model(&ModelRecord::default(), &BOARD).unwrap().id, "haute42-s16");
    let r = ModelRecord { model_id: WireText::new("haute42-s13"), ..Default::default() };
    assert_eq!(resolve_model(&r, &BOARD).unwrap().id, "haute42-s13");
    let r = ModelRecord { model_id: WireText::new("haute42-s99"), ..Default::default() };
    assert_eq!(resolve_model(&r, &BOARD).unwrap_err().to_string(), "model.id: not a model of this board");
}

#[test]
fn a_map_lays_over_the_defaults_key_by_key() {
    // Swap b1 and b2, unmap a2; the rest stays as the factory has it.
    let r = ProfileRecord {
        map: Some(map(&[
            (keys::B2, KeyAction::Button(Button::South)),
            (keys::B1, KeyAction::Button(Button::East)),
            (keys::A2, KeyAction::None),
        ])),
        ..Default::default()
    };
    let p = r.resolve(Slot::Stored(0), &S16).unwrap();
    let f = factory_default(&S16);
    assert_eq!(p.map.len(), f.map.len());
    for (k, a) in p.map.iter() {
        let want = match k {
            keys::B1 => KeyAction::Button(Button::East),
            keys::B2 => KeyAction::Button(Button::South),
            keys::A2 => KeyAction::None,
            _ => *f.map.get(k).unwrap(),
        };
        assert_eq!(*a, want, "key {k:?}");
    }
    // The order of the write does not change the hash.
    assert_ne!(p.content_hash(), f.content_hash());
    let again = ProfileRecord {
        map: Some(map(&[
            (keys::A2, KeyAction::None),
            (keys::B1, KeyAction::Button(Button::East)),
            (keys::B2, KeyAction::Button(Button::South)),
        ])),
        ..Default::default()
    };
    assert_eq!(again.resolve(Slot::Stored(0), &S16).unwrap().content_hash(), p.content_hash());
}

#[test]
fn a_removed_default_stays_removed_through_a_save() {
    let g = GlobalRecord { boot_keys: Some(KeyMap([(keys::R3, None)].into_iter().collect())), ..Default::default() };
    let resolved = g.resolve(&S16).unwrap();
    let again = resolved.to_record().resolve(&S16).unwrap();
    assert_eq!(again, resolved);
    assert_eq!(again.boot_keys.get(keys::R3), Some(&None));
}

/// A macro key (2026-11-10): any index loads, so a stored record is kept;
/// a write with an index of 16 or more is refused with its key's path.
/// As the Fn tap a macro is kept and does nothing.
#[test]
fn a_macro_index_past_the_last_is_refused_on_a_write() {
    let ok = ProfileRecord {
        map: Some(map(&[(keys::B1, KeyAction::Macro(15))])),
        fn_tap: Some(KeyAction::Macro(0)),
        ..Default::default()
    };
    let p = ok.resolve(Slot::Stored(3), &S16).unwrap();
    assert_eq!(p.check_codes(SectionId::Profile(3)), Ok(()));
    assert_eq!(p.fn_tap.action(), padii_core::Action::None);
    let shift = KeyMap([(keys::B2, KeyAction::Macro(16))].into_iter().collect());
    let bad = ProfileRecord { shift: Some(shift), ..Default::default() };
    let p = bad.resolve(Slot::Game, &S16).unwrap();
    let err = p.check_codes(SectionId::GameSlot).unwrap_err();
    assert_eq!(err.kind, ErrorKind::OutOfRange { min: 0, max: 15 });
    assert_eq!(err.named(&BOARD).to_string(), "game.shift[b2]: out of range (0–15)");
}

/// A profile's variant list and favourites (2026-11-11): no ID twice, and
/// each favourite in the list.
#[test]
fn the_variant_lists() {
    let rec = |v: &[u8], f: &[u8]| ProfileRecord {
        variants: Some(IdList::of(v).unwrap()),
        favourites: Some(IdList::of(f).unwrap()),
        ..Default::default()
    };
    let p = rec(&[9, 4, 255], &[255, 9]).resolve(Slot::Stored(5), &S16).unwrap();
    assert_eq!((p.variants.as_slice(), p.favourites.as_slice()), (&[9, 4, 255][..], &[255, 9][..]));
    assert_eq!(p.default_variant(), Some(9));
    let err = |r: ProfileRecord| r.resolve(Slot::Stored(5), &S16).unwrap_err().to_string();
    assert_eq!(err(rec(&[1, 2, 1], &[])), "profile[5].variants: in the list twice");
    assert_eq!(err(rec(&[1, 2], &[2, 2])), "profile[5].favourites: in the list twice");
    assert_eq!(err(rec(&[1, 2], &[3])), "profile[5].favourites: not in the profile's variants");
    // The toggle keeps the rule.
    let mut p = rec(&[1, 2, 3, 4, 5, 6, 7], &[]).resolve(Slot::Stored(5), &S16).unwrap();
    assert_eq!(p.toggle_favourite(8), None);
    for id in 1..=6 {
        assert_eq!(p.toggle_favourite(id), Some(true));
    }
    assert_eq!(p.toggle_favourite(7), None, "six at most");
    assert_eq!(p.toggle_favourite(3), Some(false));
    assert_eq!(p.favourites.as_slice(), &[1, 2, 4, 5, 6]);
    // No list: the profile's own macros.
    let p = ProfileRecord::default().resolve(Slot::Stored(5), &S16).unwrap();
    assert!(!p.uses_variants());
}
