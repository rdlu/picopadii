//! The error codes, their groups and pad-config's validation errors; the
//! `ignored` list.

use pad_boards::haute42_cosmox::S16;
use pad_config::*;
use pad_proto::error::{Code, Group, config_code};
use pad_proto::ignored::{ignored_fields, known_fields};
use pad_proto::{Error, SectionRef};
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
    map.set(pad_boards::KeyId(60), KeyAction::Button(Button::South)).unwrap();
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

/// The known field lists are the indexes of pad-config's records: a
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
    let global =
        GlobalRecord { sidebar: Some(Sidebar::Icons), inverted_bar: Some(true), ..factory_global(&S16).to_record() };
    assert_eq!(keys_of(&global), known_fields(SectionRef::Global));
    assert_eq!(keys_of(&factory_meta().to_record()), known_fields(SectionRef::ProfileMeta(0)));
    assert_eq!(keys_of(&ModelRecord::for_model(&S16)), known_fields(SectionRef::ModelId));
    let profile = ProfileRecord {
        mode: Some(InputMode::XInput),
        leds: Some(LedRef::Custom(0)),
        ..factory_default(&S16).to_record()
    };
    assert_eq!(keys_of(&profile), known_fields(SectionRef::Profile(0)));
    let preset = LedPreset { pressed: Some(Rgb(0)), ..LedPreset::default() }.to_record();
    assert_eq!(keys_of(&preset), known_fields(SectionRef::LedPreset(0)));
}

#[test]
fn unknown_fields_are_listed() {
    // {0: 1, 4: true, 11: 1, 12: "x", "k": 0}: 11 and 12 are not profile
    // fields; "k" is not even a number.
    let b = [0xA5, 0x00, 0x01, 0x04, 0xF5, 0x0B, 0x01, 0x0C, 0x61, b'x', 0x61, b'k', 0x00];
    let got = ignored_fields(SectionRef::Profile(3), &b).unwrap();
    let paths: Vec<&str> = got
        .iter()
        .map(|p| match p {
            WireText::Ok(s) => s.as_str(),
            WireText::TooLong(_) => "",
        })
        .collect();
    assert_eq!(paths, ["profile[3].#11", "profile[3].#12", "profile[3].#?"]);
    // The factory sections have none.
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(&factory_default(&S16).to_record(), &mut buf).unwrap();
    assert!(ignored_fields(SectionRef::GameSlot, &buf[..n]).unwrap().is_empty());
    let n = encode_section(&factory_meta().to_record(), &mut buf).unwrap();
    assert!(ignored_fields(SectionRef::ProfileMeta(15), &buf[..n]).unwrap().is_empty());
}
