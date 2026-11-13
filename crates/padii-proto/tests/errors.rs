//! The error codes, their groups and padii-config's validation errors; the
//! `ignored` list.

use padii_boards::haute42_cosmox::S16;
use padii_config::*;
use padii_proto::error::{Code, Group, config_code};
use padii_proto::ignored::{ignored_fields, known_fields};
use padii_proto::{Error, SectionRef};
use std::collections::BTreeSet;

#[test]
fn codes_are_unique_and_in_their_group() {
    let nums: BTreeSet<u16> = Code::ALL.iter().map(|c| *c as u16).collect();
    assert_eq!(nums.len(), Code::ALL.len(), "a code twice");
    for c in Code::ALL {
        assert_eq!(Code::from_u16(c as u16), Some(c));
        assert_ne!(Group::of(c as u16), Group::Unknown, "{c:?}");
        assert!(!c.text().is_empty());
    }
    assert_eq!(Group::of(Code::BadToken as u16), Group::Transport);
    assert_eq!(Group::of(Code::BadCrc as u16), Group::Validation);
    assert_eq!(Group::of(Code::NewerConfig as u16), Group::State);
    assert_eq!(Group::of(Code::WriteFailed as u16), Group::Storage);
    assert_eq!(Group::of(Code::NotSupported as u16), Group::Capability);
    assert_eq!((Code::NotSupported as u16, Code::TooLarge as u16), (500, 501));
    assert_eq!(Code::ReplyEvicted as u16, 306);
    assert_eq!(Group::of(Code::ReplyEvicted as u16), Group::State);
    assert!(Code::ALL.iter().all(|c| c.text().len() <= padii_proto::error::TEXT_LEN));
    // 104 and 108 moved to 5xx before the first release; never reused.
    assert_eq!((Code::from_u16(104), Code::from_u16(108)), (None, None));
    // A code from a newer pad keeps its group.
    assert_eq!(Group::of(250), Group::Validation);
    assert_eq!(Error { code: 250, text: None, path: None, confirm_token: None }.code(), None);
}

#[test]
fn every_validation_error_has_a_code() {
    let kinds = [
        (ErrorKind::KeyNotOnModel, 201),
        (ErrorKind::KeySetTwice, 202),
        (ErrorKind::OutOfRange { min: 0, max: 1 }, 203),
        (ErrorKind::TooLong { max: 16 }, 204),
        (ErrorKind::TooMany { max: 32 }, 205),
        (ErrorKind::UnknownModel, 206),
        (ErrorKind::NoPreset, 216),
        (ErrorKind::LearnAtPlugIn, 200),
    ];
    for (k, n) in kinds {
        assert_eq!(config_code(k) as u16, n, "{k:?}");
        assert_eq!(Group::of(n), Group::Validation);
    }
}

#[test]
fn a_validation_error_has_its_path() {
    // A key that the S16 does not have.
    let mut map = KeyMap::new();
    map.set(padii_boards::KeyId(60), KeyAction::Button(Button::South)).unwrap();
    let rec = ProfileRecord { map: Some(map), ..Default::default() };
    let e = Error::from_config(&rec.resolve(Slot::Stored(3), &S16).unwrap_err());
    assert_eq!(e.code(), Some(Code::KeyNotOnModel));
    assert_eq!(e.path, WireText::new("profile[3].map[60]"));
    assert_eq!(e.to_string(), "error 201 at profile[3].map[60]: key not on this model");

    let rec = GlobalRecord { led_brightness: Some(101), ..Default::default() };
    let e = Error::from_config(&rec.resolve(&S16).unwrap_err());
    assert_eq!(e.code(), Some(Code::OutOfRange));
    assert_eq!(e.path, WireText::new("global.led_brightness"));
    assert_eq!(e.text, WireText::new("out of range (0–100)"));
}

/// Learn mode as a mode at plug-in: `200 Invalid` with the field's path
/// (owner, 2026-10-28), from a global record and from a profile.
#[test]
fn learn_at_plug_in_is_invalid() {
    let rec = GlobalRecord { default_mode: Some(InputMode::Learn), ..Default::default() };
    let e = Error::from_config(&rec.resolve(&S16).unwrap_err());
    assert_eq!(e.to_string(), "error 200 at global.default_mode: learn mode is for one boot only");
    let rec = ProfileRecord { mode: Some(InputMode::Learn), ..Default::default() };
    let e = Error::from_config(&rec.resolve(Slot::Stored(2), &S16).unwrap_err());
    assert_eq!(e.to_string(), "error 200 at profile[2].mode: learn mode is for one boot only");
}

/// The known field lists are the indexes of padii-config's records: a
/// record with every field set has exactly those keys.
#[test]
fn known_fields_match_the_records() {
    fn keys_of<R: Record>(r: &R) -> Vec<u64> {
        let mut buf = [0u8; MAX_SECTION_LEN];
        let n = encode_section(r, &mut buf).unwrap();
        let mut d = minicbor::Decoder::new(&buf[..n]);
        let len = d.map().unwrap().unwrap();
        (0..len)
            .map(|_| {
                let k = d.u64().unwrap();
                d.skip().unwrap();
                k
            })
            .collect()
    }
    // Every optional field set: a field the factory leaves unset (the
    // turbo ones, zen_tap, name, added) is missed otherwise.
    let global = GlobalRecord {
        sidebar: Some(Sidebar::Icons),
        inverted_bar: Some(true),
        turbo_rate: Some(12),
        zen_tap: Some(false),
        leds: Some(OldLedSetting::FromProfile),
        led_fallback: Some(OldLedRef::Custom(0)),
        led_effect: Some(EffectSpeed::STATIC),
        led_colours: Some(LedColours::Default),
        effect_fallback: Some(EffectSpeed::STATIC),
        colours_fallback: Some(LedColours::Custom(1)),
        name: padii_proto::padii_config::WireText::new("Pad"),
        added: Some(padii_proto::padii_config::Added::Relay),
        ..factory_global(&S16).to_record()
    };
    assert_eq!(keys_of(&global), known_fields(SectionRef::Global));
    assert_eq!(keys_of(&factory_meta().to_record()), known_fields(SectionRef::ProfileMeta(0)));
    assert_eq!(keys_of(&ModelRecord::for_model(&S16)), known_fields(SectionRef::ModelId));
    let profile = ProfileRecord {
        mode: Some(InputMode::XInput),
        leds: Some(OldLedRef::Custom(0)),
        turbo: Some(KeySet::new()),
        rumble_leds: Some(RumbleLeds::Off),
        led_effect: Some(EffectSpeed::STATIC),
        led_colours: Some(LedColours::Default),
        rumble_speed: Some(80),
        rumble: Some(RumbleRecord::default()),
        key_colours: Some(KeyColours::default()),
        variants: Some(padii_proto::padii_config::IdList::new()),
        favourites: Some(padii_proto::padii_config::IdList::new()),
        added_buttons: Some(false),
        added_sticks: Some(padii_proto::padii_config::AddedSticks::Swap),
        added_dead_zone: Some(20),
        added_gyro: Some(false),
        added_rumble: Some(false),
        ..factory_default(&S16).to_record()
    };
    assert_eq!(keys_of(&profile), known_fields(SectionRef::Profile(0)));
    let preset =
        LedPreset { pressed: Some(Rgb(0)), old_effect: Some(EffectSpeed::STATIC), ..LedPreset::default() }.to_record();
    assert_eq!(keys_of(&preset), known_fields(SectionRef::LedPreset(0)));
}

#[test]
fn unknown_fields_are_listed() {
    // {0: 1, 4: true, 30: 1, 31: "x", "k": 0}: 30 and 31 are not profile
    // fields; "k" is not even a number.
    let b = [0xA5, 0x00, 0x01, 0x04, 0xF5, 0x18, 0x1E, 0x01, 0x18, 0x1F, 0x61, b'x', 0x61, b'k', 0x00];
    let got = ignored_fields(SectionRef::Profile(3), &b).unwrap();
    assert!(!got.more);
    let paths: Vec<&str> = got
        .paths
        .iter()
        .map(|p| match p {
            WireText::Ok(s) => s.as_str(),
            WireText::TooLong(_) => "",
        })
        .collect();
    assert_eq!(paths, ["profile[3].#30", "profile[3].#31", "profile[3].#?"]);
    // The factory sections have none.
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(&factory_default(&S16).to_record(), &mut buf).unwrap();
    assert!(ignored_fields(SectionRef::GameSlot, &buf[..n]).unwrap().is_empty());
    let n = encode_section(&factory_meta().to_record(), &mut buf).unwrap();
    assert!(ignored_fields(SectionRef::ProfileMeta(15), &buf[..n]).unwrap().is_empty());
}

fn paths(section: SectionRef, bytes: &[u8]) -> Vec<String> {
    ignored_fields(section, bytes)
        .unwrap()
        .paths
        .iter()
        .map(|p| match p {
            WireText::Ok(s) => s.to_string(),
            WireText::TooLong(_) => "?".into(),
        })
        .collect()
}

fn cbor(f: impl FnOnce(&mut minicbor::Encoder<&mut minicbor::encode::write::Cursor<&mut [u8]>>)) -> Vec<u8> {
    let mut buf = [0u8; 512];
    let mut cur = minicbor::encode::write::Cursor::new(&mut buf[..]);
    f(&mut minicbor::Encoder::new(&mut cur));
    let n = cur.position();
    buf[..n].to_vec()
}

/// A key whose action is a newer firmware's code is dropped by the decode
/// (the key keeps its default): listed by its key ID.
#[test]
fn keys_dropped_for_an_unknown_code_are_listed() {
    // {1: {4: [1, 0], 5: [40], 6: [2, 9]}, 2: 9, 7: [40], 8: {12: [41, 1]}, 10: [7, 0]}
    let b = cbor(|e| {
        e.map(5).unwrap();
        e.u8(1).unwrap().map(3).unwrap();
        e.u8(4).unwrap().array(2).unwrap().u8(1).unwrap().u8(0).unwrap();
        e.u8(5).unwrap().array(1).unwrap().u8(40).unwrap();
        e.u8(6).unwrap().array(2).unwrap().u8(2).unwrap().u8(9).unwrap();
        e.u8(2).unwrap().u8(9).unwrap();
        e.u8(7).unwrap().array(1).unwrap().u8(40).unwrap();
        e.u8(8).unwrap().map(1).unwrap().u8(12).unwrap().array(2).unwrap().u8(41).unwrap().u8(1).unwrap();
        e.u8(10).unwrap().array(2).unwrap().u8(7).unwrap().u8(0).unwrap();
    });
    // The record still decodes, without them.
    let rec: ProfileRecord = decode_section(&b).unwrap();
    assert_eq!(rec.map.as_ref().unwrap().len(), 1);
    assert_eq!((rec.socd, rec.fn_tap, rec.leds), (None, None, None));
    assert_eq!(
        paths(SectionRef::Profile(3), &b),
        [
            "profile[3].map[5]",
            // An unknown direction inside a known action code.
            "profile[3].map[6]",
            "profile[3].socd",
            "profile[3].fn_tap",
            "profile[3].shift[12]",
            "profile[3].leds",
        ]
    );
    assert_eq!(paths(SectionRef::GameSlot, &b)[0], "game.map[5]");

    // The global record: a quick function, a boot key's mode, the LED
    // setting; a boot key set to null removes it and is known.
    let g = cbor(|e| {
        e.map(3).unwrap();
        e.u8(8).unwrap().map(1).unwrap().u8(2).unwrap().array(1).unwrap().u8(99).unwrap();
        e.u8(10).unwrap().map(2).unwrap();
        e.u8(1).unwrap().null().unwrap();
        e.u8(3).unwrap().u8(30).unwrap();
        e.u8(11).unwrap().array(2).unwrap().u8(1).unwrap().u8(15).unwrap();
    });
    let _: GlobalRecord = decode_section(&g).unwrap();
    assert_eq!(paths(SectionRef::Global, &g), ["global.quick[2]", "global.boot_keys[3]", "global.leds"]);

    // A retired colour set (Black Six, 31) is an unknown code: the field
    // is listed. Global {16: [1, 31], 18: [1, 31]}; profile {14: [1, 31]}.
    let black_six = [0x82, 0x01, 0x18, 0x1F];
    let mut g = vec![0xA2, 0x10];
    g.extend(black_six);
    g.push(0x12);
    g.extend(black_six);
    assert_eq!(paths(SectionRef::Global, &g), ["global.led_colours", "global.colours_fallback"]);
    let mut p = vec![0xA1, 0x0E];
    p.extend(black_six);
    assert_eq!(paths(SectionRef::Profile(2), &p), ["profile[2].led_colours"]);

    // A preset with an effect from a newer firmware.
    let p = cbor(|e| {
        e.map(1).unwrap().u8(3).unwrap().u8(12).unwrap();
    });
    assert_eq!(paths(SectionRef::LedPreset(0), &p), ["led_preset[0].effect"]);

    // The factory records have none.
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(&factory_global(&S16).to_record(), &mut buf).unwrap();
    assert!(paths(SectionRef::Global, &buf[..n]).is_empty());
}

#[test]
fn at_most_eight_are_listed() {
    let b = cbor(|e| {
        e.map(1).unwrap().u8(1).unwrap().map(12).unwrap();
        for k in 0..12u8 {
            e.u8(k).unwrap().array(1).unwrap().u8(50).unwrap();
        }
    });
    let got = paths(SectionRef::Profile(0), &b);
    assert_eq!(got.len(), padii_proto::MAX_IGNORED);
    assert_eq!(got[7], "profile[0].map[7]");
    // `more` says that some were left out, and Done carries it.
    let ig = ignored_fields(SectionRef::Profile(0), &b).unwrap();
    assert!(ig.more);
    let mut done = padii_proto::Done::default();
    done.set_ignored(ig);
    assert_eq!((done.ignored.map(|l| l.len()), done.ignored_more), (Some(8), Some(true)));
    // Exactly 8: all listed, no `more`.
    let eight = cbor(|e| {
        e.map(1).unwrap().u8(1).unwrap().map(8).unwrap();
        for k in 0..8u8 {
            e.u8(k).unwrap().array(1).unwrap().u8(50).unwrap();
        }
    });
    let ig = ignored_fields(SectionRef::Profile(0), &eight).unwrap();
    assert_eq!((ig.paths.len(), ig.more), (8, false));
    let mut done = padii_proto::Done::default();
    done.set_ignored(ig);
    assert_eq!(done.ignored_more, None);
    // Nothing ignored: neither is set.
    let mut done = padii_proto::Done::default();
    done.set_ignored(Default::default());
    assert_eq!(done, padii_proto::Done::default());
}

#[test]
fn errors_are_std_errors() {
    fn is_error<E: core::error::Error>(_: &E) {}
    is_error(&Error::new(Code::Busy));
    is_error(&padii_proto::FrameError::Short);
    is_error(&padii_proto::ReadError::Changed);
}

/// Rumble as light (M3 part E): profile field 12 with a newer firmware's
/// code reads as "not set" and is listed; a known one is not.
#[test]
fn an_unknown_rumble_leds_code_is_listed() {
    // {12: [9]}
    let b = [0xA1, 0x0C, 0x81, 0x09];
    let rec: ProfileRecord = decode_section(&b).unwrap();
    assert_eq!(rec.rumble_leds, None);
    assert_eq!(paths(SectionRef::Profile(2), &b), ["profile[2].rumble_leds"]);
    // {12: [2, 0x40C0B0]}
    let b = [0xA1, 0x0C, 0x82, 0x02, 0x1A, 0x00, 0x40, 0xC0, 0xB0];
    assert!(paths(SectionRef::GameSlot, &b).is_empty());
}

/// A key colour step out of range (field 17, 2026-10-29): `203
/// OutOfRange`, and the longest path fits the wire's 32 bytes uncut.
#[test]
fn a_key_colour_step_out_of_range() {
    let mut keys = KeyMap::new();
    keys.set(padii_boards::KeyId(20), KeyLed::NONE.with_pressed_brightness(Some(-4))).unwrap();
    let rec = ProfileRecord { key_colours: Some(KeyColours { default: None, keys: Some(keys) }), ..Default::default() };
    let e = rec.resolve(Slot::Stored(15), &S16).unwrap_err();
    let w = Error::from_config(&e);
    assert_eq!(w.code(), Some(Code::OutOfRange));
    assert_eq!(w.path, WireText::new("profile[15].key_colours.1.3[20]"));
    assert_eq!(w.text, WireText::new("out of range (-3 to 3)"));
}

/// The macros (2026-11-10): an unknown field of the section is listed
/// with the section's path; a later field inside a macro is not.
#[test]
fn the_macros_unknown_fields() {
    // {0: 1, 1: [{0: [[1, 0, 5]], 9: 0}], 5: 0}
    let b = [0xA3, 0x00, 0x01, 0x01, 0x81, 0xA2, 0x00, 0x81, 0x83, 0x01, 0x00, 0x05, 0x09, 0x00, 0x05, 0x00];
    assert_eq!(paths(SectionRef::Macros(2), &b), ["macros[2].#5"]);
    assert_eq!(paths(SectionRef::GameMacros, &b), ["game.macros.#5"]);
}
