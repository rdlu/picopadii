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

// --- The rumble speed (round 20), field 15 ----------------------------------

/// `{15: 80}` and `{15: 0}`, written by hand: field 15, then the number
/// (80 is `0x18 0x50`; 0 is `0x00`).
#[test]
fn rumble_speed_bytes() {
    let rec = |v| ProfileRecord { rumble_speed: Some(v), ..Default::default() };
    for (v, want) in [(80, &[0xA1, 0x0F, 0x18, 0x50][..]), (0, &[0xA1, 0x0F, 0x00]), (100, &[0xA1, 0x0F, 0x18, 0x64])] {
        assert_eq!(encode(&rec(v)), want, "{v}");
        assert_eq!(decode_section::<ProfileRecord>(want).unwrap(), rec(v));
    }
}

/// Not set: 50, not encoded, so the factory record and its hash do not
/// change. 50 sent by a host is unset again. Over 100 is refused.
#[test]
fn rumble_speed_default_and_range() {
    let f = factory_default(&S16);
    assert_eq!(f.rumble_speed, DEFAULT_RUMBLE_SPEED);
    assert_eq!(DEFAULT_RUMBLE_SPEED, 50);
    assert_eq!(f.to_record().rumble_speed, None);
    assert_eq!(f.to_sparse_record(&S16).rumble_speed, None);
    let rec = |v| ProfileRecord { rumble_speed: Some(v), ..Default::default() };
    let p = rec(50).resolve(Slot::Stored(0), &S16).unwrap();
    assert_eq!(p, f);
    assert_eq!(p.content_hash(), f.content_hash());
    let p = rec(100).resolve(Slot::Stored(0), &S16).unwrap();
    assert_eq!(p.rumble_speed, 100);
    assert_ne!(p.content_hash(), f.content_hash());
    assert_eq!(p.to_sparse_record(&S16).rumble_speed, Some(100));
    let e = rec(101).resolve(Slot::Stored(0), &S16).unwrap_err();
    assert_eq!((e.field, e.kind), ("rumble_speed", ErrorKind::OutOfRange { min: 0, max: 100 }));
    let mut m = ProfileRecord::default();
    m.merge_from(&rec(0));
    m.merge_from(&ProfileRecord::default());
    assert_eq!(m.rumble_speed, Some(0));
}

/// The rates in thousandths of a blink a second, by hand: lo = 4 000 +
/// 60 × speed, hi = 12 000 + 180 × speed; depth only the middle.
#[test]
fn the_blink_rates_by_speed() {
    use pad_config::leds::rumble::{blink_rates, fast_effect_speed};
    assert_eq!(blink_rates(BlinkBy::Both, 0), (4_000, 12_000));
    assert_eq!(blink_rates(BlinkBy::Rate, 50), (7_000, 21_000));
    assert_eq!(blink_rates(BlinkBy::Rate, 100), (10_000, 30_000));
    assert_eq!(blink_rates(BlinkBy::Depth, 0), (8_000, 8_000));
    assert_eq!(blink_rates(BlinkBy::Depth, 50), (14_000, 14_000));
    assert_eq!(blink_rates(BlinkBy::Depth, 100), (20_000, 20_000));
    assert_eq!(blink_rates(BlinkBy::Both, 255), blink_rates(BlinkBy::Both, 100));
    // The fast effect: 100 + 150 × speed / 100.
    assert_eq!([0, 50, 80, 100, 255].map(fast_effect_speed), [100, 175, 220, 250, 250]);
}

/// Golden bytes of a profile that blinks off by the rate at speed 80 (a
/// new fixture, written by hand: the factory fixture with two entries
/// more, `{12: [3, 1], 15: 80}` at the end).
#[test]
fn golden_profile_with_rumble_speed() {
    let p = Profile { rumble_leds: RumbleLeds::BlinkOff(BlinkBy::Rate), rumble_speed: 80, ..factory_default(&S16) };
    let want = std::fs::read(fixture("profile-rumble-speed-s16.cbor")).unwrap();
    assert_eq!(encode(&p.to_record()), want, "the encoding changed");
    let factory = std::fs::read(fixture("factory-profile-s16.cbor")).unwrap();
    assert_eq!(want[0], factory[0] + 2);
    assert_eq!(&want[1..factory.len()], &factory[1..]);
    assert_eq!(&want[factory.len()..], [0x0C, 0x82, 0x03, 0x01, 0x0F, 0x18, 0x50]);
    assert_eq!(decode_section::<ProfileRecord>(&want).unwrap().resolve(Slot::Stored(0), &S16).unwrap(), p);
}
