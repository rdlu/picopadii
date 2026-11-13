//! The encoding rules of §8.4: fixed field indexes, "not set" is not
//! "zero", unknown fields and codes are skipped, every section round
//! trips.

use minicbor::Encoder;
use minicbor::encode::write::Cursor;
use padii_boards::haute42_cosmox::{S16, keys};
use padii_config::*;

/// Writes CBOR with `f` into a buffer and returns the bytes.
fn cbor(f: impl FnOnce(&mut Encoder<&mut Cursor<&mut [u8]>>)) -> Vec<u8> {
    let mut buf = [0u8; 256];
    let mut cur = Cursor::new(&mut buf[..]);
    f(&mut Encoder::new(&mut cur));
    let n = cur.position();
    buf[..n].to_vec()
}

fn encode<R: Record>(r: &R) -> Vec<u8> {
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(r, &mut buf).unwrap();
    buf[..n].to_vec()
}

#[test]
fn an_empty_record_is_an_empty_map() {
    assert_eq!(encode(&ProfileRecord::default()), [0xA0]);
    assert_eq!(encode(&GlobalRecord::default()), [0xA0]);
    let r: ProfileRecord = decode_section(&[0xA0]).unwrap();
    assert_eq!(r, ProfileRecord::default());
}

#[test]
fn fields_are_keyed_by_their_index() {
    let r = ProfileRecord { four_way: Some(false), ..Default::default() };
    // {4: false}: "false" is sent, so it is set, not missing.
    assert_eq!(encode(&r), [0xA1, 0x04, 0xF4]);
    let g = GlobalRecord { fn_hold_ms: Some(5000), ..Default::default() };
    assert_eq!(encode(&g), [0xA1, 0x06, 0x19, 0x13, 0x88]);
}

#[test]
fn key_actions_and_buttons_have_stable_codes() {
    let mut map = KeyMap::new();
    map.set(keys::B1, KeyAction::Button(Button::South)).unwrap();
    map.set(keys::UP, KeyAction::Dpad(Direction::Up)).unwrap();
    map.set(keys::TURBO, KeyAction::None).unwrap();
    map.set(keys::A2, KeyAction::Turbo).unwrap();
    let r = ProfileRecord { map: Some(map), ..Default::default() };
    #[rustfmt::skip]
    let want = [
        0xA1, 0x01, 0xA4,
        0x03, 0x82, 0x02, 0x00, // up: [dpad, up]
        0x04, 0x82, 0x01, 0x00, // b1: [button, south]
        0x11, 0x81, 0x03,       // a2: [turbo]
        0x14, 0x81, 0x00,       // turbo: [none]
    ];
    assert_eq!(encode(&r), want);
    for (i, b) in Button::ALL.iter().enumerate() {
        assert_eq!(*b as usize, i);
    }
    let names: Vec<_> = Button::ALL.iter().map(|b| b.name()).collect();
    assert_eq!(
        names,
        [
            "south", "east", "west", "north", "tl", "tr", "tl2", "tr2", "select", "start", "thumbl", "thumbr", "mode",
            "misc1", "c", "gripl", "gripr"
        ]
    );
}

/// The system actions of the shift layer (M2 part C): codes 4–10, one
/// element each, and none of them reaches the pin map.
#[test]
fn system_actions_have_stable_codes() {
    for (i, a) in KeyAction::SYSTEM.iter().enumerate() {
        let code = 4 + i as u8;
        assert_eq!(
            cbor(|e| {
                e.encode(a).unwrap();
            }),
            [0x81, code],
            "{a:?}"
        );
        assert_eq!(minicbor::decode::<KeyAction>(&[0x81, code]).unwrap(), *a);
        assert!(a.is_system());
        assert_eq!(a.action(), padii_core::Action::None);
    }
    for a in [KeyAction::None, KeyAction::Turbo, KeyAction::Button(Button::South), KeyAction::Dpad(Direction::Up)] {
        assert!(!a.is_system());
    }
    // A macro (2026-11-10): code 11 and its index, `[11, 3]` by hand
    // (RFC 8949: array head 0x82, then two small integers). Not a system
    // action, and the pin map gets nothing.
    let m = KeyAction::Macro(3);
    assert_eq!(
        cbor(|e| {
            e.encode(m).unwrap();
        }),
        [0x82, 0x0B, 0x03]
    );
    assert_eq!(minicbor::decode::<KeyAction>(&[0x82, 0x0B, 0x03]).unwrap(), m);
    assert!(!m.is_system());
    assert_eq!(m.action(), padii_core::Action::None);
    // A code from a newer firmware still drops the key, as before.
    let bytes = cbor(|e| {
        e.map(1).unwrap().u8(keys::B1.0).unwrap().array(1).unwrap().u8(12).unwrap();
    });
    let m: KeyMap<KeyAction, MAX_SHIFT_KEYS> = minicbor::decode(&bytes).unwrap();
    assert!(m.is_empty());
}

#[test]
fn every_section_round_trips() {
    let g = factory_global(&S16).to_record();
    assert_eq!(decode_section::<GlobalRecord>(&encode(&g)).unwrap(), g);
    let p = factory_default(&S16).to_record();
    assert_eq!(decode_section::<ProfileRecord>(&encode(&p)).unwrap(), p);
    let m = factory_meta().to_record();
    assert_eq!(decode_section::<ProfileMetaRecord>(&encode(&m)).unwrap(), m);
    let id = ModelRecord::for_model(&S16);
    assert_eq!(decode_section::<ModelRecord>(&encode(&id)).unwrap(), id);
    // And resolving the full record gives the same value back.
    assert_eq!(g.resolve(&S16).unwrap(), factory_global(&S16));
    assert_eq!(p.resolve(Slot::Stored(0), &S16).unwrap(), factory_default(&S16));
}

#[test]
fn an_unknown_field_is_skipped() {
    // {1: "Fight", 2: true, 99: [1, {"x": 2}]}: field 99 from a newer firmware.
    let bytes = cbor(|e| {
        e.map(3).unwrap();
        e.u8(1).unwrap().str("Fight").unwrap();
        e.u8(2).unwrap().bool(true).unwrap();
        e.u8(99).unwrap().array(2).unwrap().u8(1).unwrap().map(1).unwrap().str("x").unwrap().u8(2).unwrap();
    });
    let r: ProfileMetaRecord = decode_section(&bytes).unwrap();
    assert_eq!(r.name, WireText::new("Fight"));
    assert_eq!(r.enabled, Some(true));
}

#[test]
fn missing_fields_are_not_set() {
    // {0: 1, 2: 4}: only the schema and SOCD "off".
    let bytes = cbor(|e| {
        e.map(2).unwrap().u8(0).unwrap().u8(1).unwrap().u8(2).unwrap().u8(4).unwrap();
    });
    let r: ProfileRecord = decode_section(&bytes).unwrap();
    assert_eq!(r, ProfileRecord { schema: Some(1), socd: Some(SocdCode::Off), ..Default::default() });
    // The rest resolves to the factory profile.
    let p = r.resolve(Slot::Stored(2), &S16).unwrap();
    let f = factory_default(&S16);
    assert_eq!(p.map, f.map);
    assert_eq!(p.settings.socd, padii_core::SocdMode::Off);
    assert_eq!(p.settings.dpad_mode, f.settings.dpad_mode);
}

#[test]
fn an_unknown_code_in_a_field_is_not_set() {
    // {2: 77, 3: [9], 4: true, 7: [50, 1]}: a SOCD mode, a D-pad mode and an
    // action from the future; the fields after them still decode
    // (minicbor-derive alone loses the field after an unknown code).
    let bytes = cbor(|e| {
        e.map(4).unwrap().u8(2).unwrap().u8(77).unwrap().u8(3).unwrap().u8(9).unwrap();
        e.u8(4).unwrap().bool(true).unwrap();
        e.u8(7).unwrap().array(2).unwrap().u8(50).unwrap().u8(1).unwrap();
    });
    let r: ProfileRecord = decode_section(&bytes).unwrap();
    assert_eq!(r, ProfileRecord { four_way: Some(true), ..Default::default() });
    // A boot key with a mode from the future reads as not set.
    let bytes = cbor(|e| {
        e.map(2).unwrap().u8(10).unwrap().map(2).unwrap();
        e.u8(4).unwrap().u8(40).unwrap().u8(5).unwrap().null().unwrap();
        e.u8(9).unwrap().u8(1).unwrap();
    });
    let r: GlobalRecord = decode_section(&bytes).unwrap();
    let boot = r.boot_keys.unwrap();
    assert_eq!(boot.len(), 1);
    assert_eq!(boot.get(keys::B2), Some(&None));
    assert_eq!(r.default_mode, Some(InputMode::Hid));
}

#[test]
fn an_unknown_action_in_a_map_drops_that_key() {
    // {1: {4: [1, 0], 5: [42, "macro"], 8: [1, 99]}}: a new action kind
    // and a new button code; b1 stays.
    let bytes = cbor(|e| {
        e.map(1).unwrap().u8(1).unwrap().map(3).unwrap();
        e.u8(4).unwrap().array(2).unwrap().u8(1).unwrap().u8(0).unwrap();
        e.u8(5).unwrap().array(2).unwrap().u8(42).unwrap().str("macro").unwrap();
        e.u8(8).unwrap().array(2).unwrap().u8(1).unwrap().u8(99).unwrap();
    });
    let r: ProfileRecord = decode_section(&bytes).unwrap();
    let map = r.map.unwrap();
    assert_eq!(map.len(), 1);
    assert_eq!(map.get(keys::B1), Some(&KeyAction::Button(Button::South)));
}

#[test]
fn a_long_name_decodes_and_validation_refuses_it() {
    // 2026-11-11: 24 characters and 96 bytes (16 bytes before).
    let bytes = cbor(|e| {
        e.map(1).unwrap().u8(1).unwrap().str(&"x".repeat(97)).unwrap();
    });
    let r: ProfileMetaRecord = decode_section(&bytes).unwrap();
    assert_eq!(r.name, Some(WireText::TooLong(97)));
    let err = r.resolve(3).unwrap_err();
    assert_eq!(err.to_string(), "profile[3].name: longer than 96 bytes");
    // 25 characters: refused by the count of characters.
    let r = ProfileMetaRecord { name: WireText::new("Ultimate Mortal Kombat 3!"), ..Default::default() };
    assert_eq!(r.resolve(3).unwrap_err().to_string(), "profile[3].name: longer than 24 characters");
    // 24 characters fit: a game's title.
    let r = ProfileMetaRecord { name: WireText::new("Ultimate Mortal Kombat 3"), ..Default::default() };
    assert_eq!(r.resolve(0).unwrap().name.as_str(), "Ultimate Mortal Kombat 3");
    // 24 characters of 4 bytes: 96 bytes, valid.
    let r = ProfileMetaRecord { name: WireText::new(&"😀".repeat(24)), ..Default::default() };
    assert!(r.resolve(0).is_ok());
}

#[test]
fn bad_bytes_fail_cleanly() {
    assert!(matches!(decode_section::<ProfileRecord>(&[0xA0, 0x00]), Err(CodecError::TrailingBytes)));
    assert!(matches!(decode_section::<ProfileRecord>(&[0xA1, 0x01]), Err(CodecError::Decode(_))));
    assert!(matches!(decode_section::<ProfileRecord>(&[0x80]), Err(CodecError::Decode(_))));
    assert!(matches!(decode_section::<ModelRecord>(&[0xA0; MAX_MODEL_LEN + 1]), Err(CodecError::TooLarge)));
    let mut small = [0u8; 8];
    let p = factory_default(&S16).to_record();
    assert!(matches!(encode_section(&p, &mut small), Err(CodecError::BufferTooSmall)));
}

#[test]
fn a_map_with_too_many_keys_fails_the_decode() {
    let bytes = cbor(|e| {
        e.map(1).unwrap().u8(8).unwrap().map(17).unwrap();
        for k in 0..17 {
            e.u8(k).unwrap().array(1).unwrap().u8(0).unwrap();
        }
    });
    assert!(matches!(decode_section::<ProfileRecord>(&bytes), Err(CodecError::Decode(_))));
}

#[test]
fn section_keys() {
    let all = [SectionId::Model, SectionId::Global, SectionId::Profile(0), SectionId::Profile(15)]
        .into_iter()
        .chain([SectionId::ProfileMeta(0), SectionId::ProfileMeta(15)])
        .chain([SectionId::LedPreset(0), SectionId::LedPreset(15)])
        .chain([SectionId::Macros(0), SectionId::Macros(15)]);
    for id in all {
        assert_eq!(SectionId::from_key(id.key().unwrap()), Some(id));
    }
    assert_eq!(SectionId::Profile(3).key(), Some(0x13));
    assert_eq!(SectionId::ProfileMeta(3).key(), Some(0x23));
    assert_eq!(SectionId::GameSlot.key(), None);
    assert_eq!(SectionId::Profile(16).key(), None);
    assert_eq!(SectionId::LedPreset(3).key(), Some(0x33));
    assert_eq!(SectionId::LedPreset(16).key(), None);
    assert_eq!(SectionId::from_key(0x30), Some(SectionId::LedPreset(0)));
    // The macros (2026-11-10).
    assert_eq!(SectionId::Macros(3).key(), Some(0x43));
    assert_eq!(SectionId::Macros(16).key(), None);
    assert_eq!(SectionId::GameMacros.key(), None);
    assert_eq!(SectionId::from_key(0x40), Some(SectionId::Macros(0)));
    assert_eq!(SectionId::from_key(0x50), None);
    assert_eq!(Slot::Stored(4).macros(), SectionId::Macros(4));
    assert_eq!(Slot::Game.macros(), SectionId::GameMacros);
    // Every key of the schema is below 0x50, never the storage test's.
    for k in 0..=u8::MAX {
        if let Some(id) = SectionId::from_key(k) {
            assert_eq!(id.key(), Some(k));
            assert!(k < 0x50);
        }
    }
    assert_eq!(Slot::Game.meta(), None);
    assert_eq!(Slot::Stored(2).content(), SectionId::Profile(2));
}

#[test]
fn sections_by_id() {
    let p = factory_default(&S16).to_record();
    let bytes = encode(&p);
    let s = Section::decode(SectionId::Profile(4), &bytes).unwrap();
    assert_eq!(s, Section::Profile(4, p));
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = s.encode(&mut buf).unwrap();
    assert_eq!(&buf[..n], &bytes[..]);
    assert!(Section::decode(SectionId::Model, &[0xA1, 0x01, 0x01]).is_err());
}

#[test]
fn merge_sets_only_the_fields_sent() {
    let mut g = factory_global(&S16).to_record();
    let before = g.clone();
    g.merge_from(&GlobalRecord { led_brightness: Some(80), ..Default::default() });
    assert_eq!(g, GlobalRecord { led_brightness: Some(80), ..before });
}
