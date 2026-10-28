//! Rumble as light (M3 part E): the profile's `rumble_leds`, field 12.
//! `[0]` off, `[1]` dim (the default), `[2, rgb]` a colour. The expected
//! bytes are written by hand from the CDDL, not from the encoder.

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
fn the_three_shapes() {
    // {12: [0]}, {12: [1]}, {12: [2, 0x40C0B0]}
    let cases: [(RumbleLeds, &[u8]); 3] = [
        (RumbleLeds::Off, &[0xA1, 0x0C, 0x81, 0x00]),
        (RumbleLeds::Dim, &[0xA1, 0x0C, 0x81, 0x01]),
        (RumbleLeds::Colour(Rgb(0x40C0B0)), &[0xA1, 0x0C, 0x82, 0x02, 0x1A, 0x00, 0x40, 0xC0, 0xB0]),
    ];
    for (r, want) in cases {
        assert_eq!(encode(&rec(r)), want, "{r:?}");
        assert_eq!(decode_section::<ProfileRecord>(want).unwrap(), rec(r));
    }
}

#[test]
fn the_default_is_dim_and_not_encoded() {
    let p = factory_default(&S16);
    assert_eq!(p.rumble_leds, RumbleLeds::Dim);
    assert_eq!(RumbleLeds::default(), RumbleLeds::Dim);
    assert_eq!(p.to_record().rumble_leds, None);
    assert_eq!(p.to_sparse_record(&S16).rumble_leds, None);
    // Dim sent by a host resolves to the default and is unset again.
    let p = rec(RumbleLeds::Dim).resolve(Slot::Stored(0), &S16).unwrap();
    assert_eq!(p, factory_default(&S16));
    assert_eq!(p.content_hash(), factory_default(&S16).content_hash());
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
    for r in [RumbleLeds::Off, RumbleLeds::Colour(DEFAULT_RUMBLE_COLOUR)] {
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
    let names = [RumbleLeds::Off, RumbleLeds::Dim, RumbleLeds::Colour(Rgb(0))].map(RumbleLeds::name);
    assert_eq!(names, ["Off", "Dim", "Colour"]);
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
