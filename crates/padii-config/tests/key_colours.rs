//! The profile's field 17 `key_colours` (owner, 2026-10-29): the
//! encoding, the validation, the resolution order and the game slot.
//! The expected bytes are written by hand from the CDDL and FIELDS.md,
//! not from the encoder.

use padii_boards::KeyId;
use padii_boards::haute42_cosmox::S16;
use padii_config::*;
use std::path::PathBuf;

fn encode<R: Record>(r: &R) -> Vec<u8> {
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(r, &mut buf).unwrap();
    buf[..n].to_vec()
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

/// b1 and b2 (`KEY_NAMES`: key IDs 4 and 5).
const B1: KeyId = KeyId(4);
const B2: KeyId = KeyId(5);

fn led(rest: Option<u32>, rest_b: Option<i8>, pressed: Option<u32>, pressed_b: Option<i8>) -> KeyLed {
    KeyLed::new(rest.map(Rgb), rest_b, pressed.map(Rgb), pressed_b)
}

/// The fixture's field: a default entry with all four parts, b1 red with
/// a pressed step of -2, b2 off at rest.
fn sample() -> KeyColours {
    let mut keys = KeyMap::new();
    keys.set(B1, led(Some(0xFF2020), None, None, Some(-2))).unwrap();
    keys.set(B2, led(Some(0), None, None, None)).unwrap();
    KeyColours { default: Some(led(Some(0x203040), Some(0), Some(0xFFFFFF), Some(-1))), keys: Some(keys) }
}

fn with(k: KeyColours) -> ProfileRecord {
    ProfileRecord { key_colours: Some(k), ..Default::default() }
}

fn resolve(r: &ProfileRecord) -> Result<Profile, ConfigError> {
    r.resolve(Slot::Stored(0), &S16)
}

/// The field 17 bytes, by hand:
/// `17: {0: {0: 0x203040, 1: 0, 2: 0xFFFFFF, 3: -1},
///       1: {4: {0: 0xFF2020, 3: -2}, 5: {0: 0}}}`.
const FIELD_17: [u8; 36] = [
    0x11, 0xA2, //
    0x00, 0xA4, 0x00, 0x1A, 0x00, 0x20, 0x30, 0x40, 0x01, 0x00, 0x02, 0x1A, 0x00, 0xFF, 0xFF, 0xFF, 0x03, 0x20, //
    0x01, 0xA2, //
    0x04, 0xA2, 0x00, 0x1A, 0x00, 0xFF, 0x20, 0x20, 0x03, 0x21, //
    0x05, 0xA1, 0x00, 0x00,
];

/// Golden bytes: the factory profile with field 17 at the end (a new
/// fixture, written by hand).
#[test]
fn golden_profile_with_key_colours() {
    let p = Profile { key_colours: Some(sample()), ..factory_default(&S16) };
    let factory = std::fs::read(fixture("factory-profile-s16.cbor")).unwrap();
    let mut want = factory.clone();
    want[0] += 1;
    want.extend_from_slice(&FIELD_17);
    let path = fixture("profile-key-colours-s16.cbor");
    assert_eq!(std::fs::read(&path).unwrap(), want, "the fixture is the bytes by hand");
    assert_eq!(encode(&p.to_record()), want, "the encoding changed");
    assert_eq!(resolve(&decode_section(&want).unwrap()).unwrap(), p);
    // Not set: the factory record and its hash do not change.
    assert_eq!(factory_default(&S16).to_record().key_colours, None);
    assert_ne!(p.content_hash(), factory_default(&S16).content_hash());
}

#[test]
fn resolution_order() {
    let k = sample();
    // b1: its own rest colour and pressed step; the default entry's
    // rest step and pressed colour.
    assert_eq!(k.of(B1), led(Some(0xFF2020), Some(0), Some(0xFFFFFF), Some(-2)));
    // b2: off at rest.
    assert_eq!(k.of(B2), led(Some(0), Some(0), Some(0xFFFFFF), Some(-1)));
    // A key that is not listed: the default entry.
    assert_eq!(k.of(KeyId(0)), led(Some(0x203040), Some(0), Some(0xFFFFFF), Some(-1)));
    // No default entry: a part that is not set stays `None` (the
    // profile's colours give it, with no step).
    let k = KeyColours { default: None, ..sample() };
    assert_eq!(k.of(KeyId(0)), KeyLed::NONE);
    assert_eq!(k.of(B1), led(Some(0xFF2020), None, None, Some(-2)));
}

#[test]
fn validation() {
    let err = |k: KeyColours| resolve(&with(k)).unwrap_err();
    let s = SectionId::Profile(0);
    let signed = ErrorKind::OutOfRangeSigned { min: -3, max: 3 };

    // A step out of range, in a key's entry: the path names the parts by
    // number (1: the keys, 3: the pressed brightness), then the key.
    let mut keys = KeyMap::new();
    keys.set(B1, led(None, None, None, Some(4))).unwrap();
    let e = err(KeyColours { default: None, keys: Some(keys) });
    assert_eq!((e.section, e.field, e.key, e.kind), (s, "key_colours.1.3", Some(B1), signed));
    assert_eq!(e.to_string(), "profile[0].key_colours.1.3[4]: out of range (-3 to 3)");

    // In the default entry.
    let e = err(KeyColours { default: Some(led(None, Some(-4), None, None)), keys: None });
    assert_eq!((e.field, e.key, e.kind), ("key_colours.0.1", None, signed));

    // The ends are valid.
    assert!(resolve(&with(KeyColours { default: Some(led(None, Some(-3), None, Some(3))), keys: None })).is_ok());

    // A colour over 24 bits.
    let e = err(KeyColours { default: Some(led(None, None, Some(0x100_0000), None)), keys: None });
    assert_eq!((e.field, e.kind), ("key_colours.0.2", ErrorKind::OutOfRange { min: 0, max: 0xFF_FFFF }));

    // A key the model does not have, as `map` refuses it.
    let mut keys = KeyMap::new();
    keys.set(KeyId(31), led(Some(1), None, None, None)).unwrap();
    let e = err(KeyColours { default: None, keys: Some(keys) });
    assert_eq!((e.field, e.key, e.kind), ("key_colours.1", Some(KeyId(31)), ErrorKind::KeyNotOnModel));

    // A key twice.
    let mut keys = KeyMap::new();
    keys.0.push((B1, led(Some(1), None, None, None))).unwrap();
    keys.0.push((B1, led(Some(2), None, None, None))).unwrap();
    let e = err(KeyColours { default: None, keys: Some(keys) });
    assert_eq!((e.key, e.kind), (Some(B1), ErrorKind::KeySetTwice));
}

/// A step that does not fit an `i8` does not decode: the record is bad.
/// The longest path fits a wire path (32 bytes).
#[test]
fn the_longest_path_fits() {
    let e = ConfigError {
        section: SectionId::Profile(15),
        field: "key_colours.1.3",
        key: Some(KeyId(20)),
        kind: ErrorKind::KeyNotOnModel,
    };
    let path = e.to_string();
    let path = path.split(':').next().unwrap();
    assert_eq!(path, "profile[15].key_colours.1.3[20]");
    assert!(path.len() <= 32);
}

#[test]
fn a_step_out_of_i8_does_not_decode() {
    // {17: {0: {1: 200}}}
    let bytes = [0xA1, 0x11, 0xA1, 0x00, 0xA1, 0x01, 0x18, 0xC8];
    assert!(decode_section::<ProfileRecord>(&bytes).is_err());
}

/// More than 24 keys do not decode (the size limit, decision 2026-10-29).
#[test]
fn at_most_24_keys() {
    // {17: {1: {0: {}, 1: {}, … 24: {}}}}
    let mut bytes = vec![0xA1, 0x11, 0xA1, 0x01, 0xB8, 25];
    for k in 0..25u8 {
        bytes.extend_from_slice(&[k, 0xA0]);
    }
    assert!(decode_section::<ProfileRecord>(&bytes).is_err());
    assert_eq!(MAX_KEY_COLOURS, 24);
}

/// The pad drops empty entries and parts: one encoding for each value.
#[test]
fn one_encoding() {
    let mut keys = KeyMap::new();
    keys.set(B1, KeyLed::NONE).unwrap();
    let p = resolve(&with(KeyColours { default: Some(KeyLed::NONE), keys: Some(keys) })).unwrap();
    assert_eq!(p.key_colours, None);
    // Keys come out sorted.
    let mut keys = KeyMap::new();
    keys.0.push((B2, led(Some(2), None, None, None))).unwrap();
    keys.0.push((B1, led(Some(1), None, None, None))).unwrap();
    let p = resolve(&with(KeyColours { default: None, keys: Some(keys) })).unwrap();
    let got: Vec<KeyId> = p.key_colours.unwrap().keys.unwrap().iter().map(|(k, _)| k).collect();
    assert_eq!(got, [B1, B2]);
}

/// The game slot resolves the field as a stored slot does, and its path
/// starts with `game`.
#[test]
fn the_game_slot_carries_it() {
    let r = with(sample());
    let p = r.resolve(Slot::Game, &S16).unwrap();
    assert_eq!(p.key_colours, Some(sample()));
    let back: ProfileRecord = decode_section(&encode(&p.to_record())).unwrap();
    assert_eq!(back.resolve(Slot::Game, &S16).unwrap(), p);
    let bad = with(KeyColours { default: Some(led(None, Some(9), None, None)), keys: None });
    let e = bad.resolve(Slot::Game, &S16).unwrap_err();
    assert_eq!(e.to_string(), "game.key_colours.0.1: out of range (-3 to 3)");
}

/// Field 17 shows over field 14 ("from profile"); the global "colours
/// for every profile" hides it. A sparse save keeps it.
#[test]
fn the_global_setting() {
    let p = resolve(&ProfileRecord {
        led_colours: Some(LedColours::Set(ColourSet::Jewels)),
        key_colours: Some(sample()),
        ..Default::default()
    })
    .unwrap();
    let g = factory_global(&S16);
    assert_eq!(key_colours(&g, &p), Some(&sample()));
    // Field 14 stays: field 17 paints over it.
    assert_eq!(resolve_leds(&g, &p, |_| false).colours, LedColours::Set(ColourSet::Jewels));
    let all = Global { led_colours: Some(LedColours::Default), ..g };
    assert_eq!(key_colours(&all, &p), None);
    assert_eq!(p.to_sparse_record(&S16).key_colours, Some(sample()));
}

/// An entry's codec: a part of a later firmware is skipped, and a colour
/// over 24 bits decodes and is refused by validation with its path.
#[test]
fn entry_codec() {
    // {17: {0: {0: 0xFF2020, 9: 1}}}: part 9 is unknown.
    let bytes = [0xA1, 0x11, 0xA1, 0x00, 0xA2, 0x00, 0x1A, 0x00, 0xFF, 0x20, 0x20, 0x09, 0x01];
    let r: ProfileRecord = decode_section(&bytes).unwrap();
    let p = resolve(&r).unwrap();
    assert_eq!(p.key_colours.unwrap().default, Some(led(Some(0xFF2020), None, None, None)));
    // {17: {0: {2: 0xFFFFFFFF}}}
    let bytes = [0xA1, 0x11, 0xA1, 0x00, 0xA1, 0x02, 0x1A, 0xFF, 0xFF, 0xFF, 0xFF];
    let e = resolve(&decode_section(&bytes).unwrap()).unwrap_err();
    assert_eq!((e.field, e.kind), ("key_colours.0.2", ErrorKind::OutOfRange { min: 0, max: 0xFF_FFFF }));
    // Each part alone round-trips, and off is a colour (not "not set").
    for e in [
        led(Some(0), None, None, None),
        led(None, Some(-3), None, None),
        led(None, None, Some(0), None),
        led(None, None, None, Some(3)),
    ] {
        let rec = with(KeyColours { default: Some(e), keys: None });
        let back: ProfileRecord = decode_section(&encode(&rec)).unwrap();
        assert_eq!(back.key_colours.unwrap().default, Some(e));
    }
    assert_eq!(led(Some(0), None, None, None).rest(), Some(Rgb(0)));
    assert_eq!(KeyLed::NONE.rest(), None);
}
