//! Rumble as light (M3 part E; the blinks from round 18): the profile's
//! `rumble_leds`, field 12. `[0]` off, `[1]` dim, `[2, rgb]` a colour,
//! `[3, by]` blink off (the default since round 18), `[4, by]` blink dim,
//! `[5, by, rgb]` blink to a colour, `[6, by, set]` blink to a colour
//! set, `[7, effect]` a fast effect. The expected bytes are written by
//! hand from the CDDL, not from the encoder.

use minicbor::Encoder;
use minicbor::encode::write::Cursor;
use pad_boards::haute42_cosmox::S16;
use pad_config::*;
use std::path::PathBuf;

fn encode<R: Record>(r: &R) -> Vec<u8> {
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(r, &mut buf).unwrap();
    buf[..n].to_vec()
}

fn cbor(f: impl FnOnce(&mut Encoder<&mut Cursor<&mut [u8]>>)) -> Vec<u8> {
    let mut buf = [0u8; 64];
    let mut c = Cursor::new(&mut buf[..]);
    f(&mut Encoder::new(&mut c));
    let n = c.position();
    buf[..n].to_vec()
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn rec(r: RumbleLeds) -> ProfileRecord {
    ProfileRecord { rumble_leds: Some(r), ..Default::default() }
}

#[test]
fn the_shapes() {
    // {12: [0]}, {12: [1]}, {12: [2, 0x40C0B0]}, then the blinks.
    let cases: [(RumbleLeds, &[u8]); 9] = [
        (RumbleLeds::Off, &[0xA1, 0x0C, 0x81, 0x00]),
        (RumbleLeds::Dim, &[0xA1, 0x0C, 0x81, 0x01]),
        (RumbleLeds::Colour(Rgb(0x40C0B0)), &[0xA1, 0x0C, 0x82, 0x02, 0x1A, 0x00, 0x40, 0xC0, 0xB0]),
        (RumbleLeds::BlinkOff(BlinkBy::Both), &[0xA1, 0x0C, 0x82, 0x03, 0x00]),
        (RumbleLeds::BlinkOff(BlinkBy::Rate), &[0xA1, 0x0C, 0x82, 0x03, 0x01]),
        (RumbleLeds::BlinkDim(BlinkBy::Depth), &[0xA1, 0x0C, 0x82, 0x04, 0x02]),
        (
            RumbleLeds::BlinkColour(BlinkBy::Both, Rgb(0x40C0B0)),
            &[0xA1, 0x0C, 0x83, 0x05, 0x00, 0x1A, 0x00, 0x40, 0xC0, 0xB0],
        ),
        (RumbleLeds::BlinkSet(BlinkBy::Rate, ColourSet::Lavender), &[0xA1, 0x0C, 0x83, 0x06, 0x01, 0x12]),
        (RumbleLeds::Fast(LedEffect::Ripple), &[0xA1, 0x0C, 0x82, 0x07, 0x04]),
    ];
    for (r, want) in cases {
        assert_eq!(encode(&rec(r)), want, "{r:?}");
        assert_eq!(decode_section::<ProfileRecord>(want).unwrap(), rec(r));
    }
}

/// The default is blink off (owner, round 18), not encoded: the factory
/// record and its hash do not change. `Dim`, the default before, is now
/// written as `[1]`.
#[test]
fn the_default_is_blink_off_and_not_encoded() {
    let p = factory_default(&S16);
    assert_eq!(p.rumble_leds, RumbleLeds::BlinkOff(BlinkBy::Both));
    assert_eq!(RumbleLeds::default(), RumbleLeds::DEFAULT);
    assert_eq!(p.to_record().rumble_leds, None);
    assert_eq!(p.to_sparse_record(&S16).rumble_leds, None);
    // Blink off sent by a host resolves to the default and is unset again.
    let p = rec(RumbleLeds::DEFAULT).resolve(Slot::Stored(0), &S16).unwrap();
    assert_eq!(p, factory_default(&S16));
    assert_eq!(p.content_hash(), factory_default(&S16).content_hash());
    // Dim is a choice now.
    let dim = Profile { rumble_leds: RumbleLeds::Dim, ..factory_default(&S16) };
    assert_eq!(dim.to_record().rumble_leds, Some(RumbleLeds::Dim));
    assert_eq!(dim.to_sparse_record(&S16).rumble_leds, Some(RumbleLeds::Dim));
}

#[test]
fn every_part_is_required() {
    // {12: [3]}, {12: [5, 0]}, {12: [7]}: a part is missing.
    for b in [&[0xA1, 0x0C, 0x81, 0x03][..], &[0xA1, 0x0C, 0x82, 0x05, 0x00], &[0xA1, 0x0C, 0x81, 0x07]] {
        assert!(decode_section::<ProfileRecord>(b).is_err(), "{b:x?}");
    }
    // {12: [3, 9]}: an unknown BlinkBy reads as not set.
    let r: ProfileRecord = decode_section(&[0xA1, 0x0C, 0x82, 0x03, 0x09]).unwrap();
    assert_eq!(r, ProfileRecord::default());
}

#[test]
fn a_fast_effect_moves_by_itself() {
    for e in [LedEffect::Pressed, LedEffect::Static] {
        let err = rec(RumbleLeds::Fast(e)).resolve(Slot::Stored(1), &S16).unwrap_err();
        assert_eq!((err.field, err.kind), ("rumble_leds", ErrorKind::OutOfRange { min: 2, max: 4 }));
    }
    for e in [LedEffect::Rainbow, LedEffect::Chase, LedEffect::Ripple] {
        assert!(rec(RumbleLeds::Fast(e)).resolve(Slot::Stored(1), &S16).is_ok());
    }
    let err = rec(RumbleLeds::BlinkColour(BlinkBy::Both, Rgb(0x0100_0000))).resolve(Slot::Stored(1), &S16);
    assert_eq!(err.unwrap_err().field, "rumble_leds");
}

#[test]
fn the_default_colour_is_a_soft_teal() {
    assert_eq!(DEFAULT_RUMBLE_COLOUR, Rgb(0x40C0B0));
    assert_eq!((DEFAULT_RUMBLE_COLOUR.r(), DEFAULT_RUMBLE_COLOUR.g(), DEFAULT_RUMBLE_COLOUR.b()), (0x40, 0xC0, 0xB0));
}

#[test]
fn an_unknown_code_reads_as_not_set() {
    // {12: [9], 4: true}: a code from a newer firmware.
    let b = cbor(|e| {
        e.map(2).unwrap();
        e.u8(12).unwrap().array(1).unwrap().u8(9).unwrap();
        e.u8(4).unwrap().bool(true).unwrap();
    });
    let r: ProfileRecord = decode_section(&b).unwrap();
    assert_eq!(r, ProfileRecord { four_way: Some(true), ..Default::default() });
}

#[test]
fn a_colour_is_required() {
    // {12: [2]}: the colour is missing. The record does not decode.
    let b = [0xA1, 0x0C, 0x81, 0x02];
    assert!(decode_section::<ProfileRecord>(&b).is_err());
}

#[test]
fn a_colour_over_24_bits_is_refused() {
    let e = rec(RumbleLeds::Colour(Rgb(0x0100_0000))).resolve(Slot::Stored(1), &S16).unwrap_err();
    assert_eq!((e.field, e.kind), ("rumble_leds", ErrorKind::OutOfRange { min: 0, max: Rgb::MAX }));
    let p = rec(RumbleLeds::Colour(Rgb(Rgb::MAX))).resolve(Slot::Stored(1), &S16).unwrap();
    assert_eq!(p.rumble_leds, RumbleLeds::Colour(Rgb(Rgb::MAX)));
}

#[test]
fn rumble_leds_change_the_hash_and_merge() {
    let base = factory_default(&S16);
    for r in [
        RumbleLeds::Off,
        RumbleLeds::Dim,
        RumbleLeds::Colour(DEFAULT_RUMBLE_COLOUR),
        RumbleLeds::Fast(LedEffect::Chase),
    ] {
        let p = Profile { rumble_leds: r, ..base.clone() };
        assert_ne!(p.content_hash(), base.content_hash(), "{r:?}");
        assert_eq!(p.to_sparse_record(&S16).rumble_leds, Some(r));
    }
    let mut m = ProfileRecord::default();
    m.merge_from(&rec(RumbleLeds::Off));
    assert_eq!(m.rumble_leds, Some(RumbleLeds::Off));
    m.merge_from(&ProfileRecord::default());
    assert_eq!(m.rumble_leds, Some(RumbleLeds::Off));
}

#[test]
fn names() {
    let b = BlinkBy::Both;
    let names = [
        RumbleLeds::Off,
        RumbleLeds::Dim,
        RumbleLeds::Colour(Rgb(0)),
        RumbleLeds::BlinkOff(b),
        RumbleLeds::BlinkDim(b),
        RumbleLeds::BlinkColour(b, Rgb(0)),
        RumbleLeds::BlinkSet(b, ColourSet::Grape),
        RumbleLeds::Fast(LedEffect::Rainbow),
    ]
    .map(RumbleLeds::name);
    assert_eq!(names, ["Off", "Dim", "Colour", "Blink off", "Blink dim", "Blink colour", "Blink set", "Fast effect"]);
    assert_eq!(BlinkBy::ALL.map(BlinkBy::name), ["Both", "Rate", "Depth"]);
}

/// Golden bytes of a profile with a teal rumble colour (a new fixture,
/// written by hand: the factory fixture with one entry more and
/// `{12: [2, 0x40C0B0]}` at the end). The old fixtures are unchanged.
#[test]
fn golden_profile_with_rumble_colour() {
    let p = Profile { rumble_leds: RumbleLeds::Colour(DEFAULT_RUMBLE_COLOUR), ..factory_default(&S16) };
    let path = fixture("profile-rumble-colour-s16.cbor");
    let want = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(encode(&p.to_record()), want, "the encoding changed");
    let factory = std::fs::read(fixture("factory-profile-s16.cbor")).unwrap();
    assert_eq!(want[0], factory[0] + 1);
    assert_eq!(&want[1..factory.len()], &factory[1..]);
    assert_eq!(&want[factory.len()..], [0x0C, 0x82, 0x02, 0x1A, 0x00, 0x40, 0xC0, 0xB0]);
    assert_eq!(decode_section::<ProfileRecord>(&want).unwrap().resolve(Slot::Stored(0), &S16).unwrap(), p);
}

/// Golden bytes of a profile that blinks to the teal (a new fixture,
/// written by hand: the factory fixture with one entry more and
/// `{12: [5, 0, 0x40C0B0]}` at the end).
#[test]
fn golden_profile_with_rumble_blink() {
    let p =
        Profile { rumble_leds: RumbleLeds::BlinkColour(BlinkBy::Both, DEFAULT_RUMBLE_COLOUR), ..factory_default(&S16) };
    let want = std::fs::read(fixture("profile-rumble-blink-s16.cbor")).unwrap();
    assert_eq!(encode(&p.to_record()), want, "the encoding changed");
    let factory = std::fs::read(fixture("factory-profile-s16.cbor")).unwrap();
    assert_eq!(want[0], factory[0] + 1);
    assert_eq!(&want[1..factory.len()], &factory[1..]);
    assert_eq!(&want[factory.len()..], [0x0C, 0x83, 0x05, 0x00, 0x1A, 0x00, 0x40, 0xC0, 0xB0]);
    assert_eq!(decode_section::<ProfileRecord>(&want).unwrap().resolve(Slot::Stored(0), &S16).unwrap(), p);
}
