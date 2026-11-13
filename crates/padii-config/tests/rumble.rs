//! Rumble as light: the profile's field 16 `rumble` (owner, 2026-10-29:
//! the effect and the colour as two choices), the old field 12
//! `rumble_leds` (read only, mapped to field 16) and field 15
//! `rumble_speed`. The expected bytes are written by hand from the CDDL
//! and FIELDS.md, not from the encoder.

use minicbor::Encoder;
use minicbor::encode::write::Cursor;
use padii_boards::haute42_cosmox::S16;
use padii_config::leds::rumble::params;
use padii_config::*;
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

fn old(r: RumbleLeds) -> ProfileRecord {
    ProfileRecord { rumble_leds: Some(r), ..Default::default() }
}

fn new(r: RumbleRecord) -> ProfileRecord {
    ProfileRecord { rumble: Some(r), ..Default::default() }
}

fn resolve(r: &ProfileRecord) -> Profile {
    r.resolve(Slot::Stored(0), &S16).unwrap()
}

fn rumble(effect: RumbleEffect, colour: RumbleColour, blink_by: BlinkBy) -> Rumble {
    Rumble { effect: effect.code(), colour, blink_by }
}

// --- Field 16 ----------------------------------------------------------------

/// `{16: {…}}`: each part by hand. 16 is `0x10`; a map of n pairs is
/// `0xA0 + n`.
#[test]
fn the_parts() {
    let teal = RumbleColour::Solid(SolidColour::Teal.code());
    let cases: [(Rumble, &[u8]); 6] = [
        // Not set at all: an empty map.
        (Rumble::DEFAULT, &[0xA1, 0x10, 0xA0]),
        // {0: 8}: Lightning, its own colour (white).
        (Rumble::of(RumbleEffect::Lightning), &[0xA1, 0x10, 0xA1, 0x00, 0x08]),
        // {0: 2, 1: 0}: Colour, teal.
        (rumble(RumbleEffect::Colour, teal, BlinkBy::Both), &[0xA1, 0x10, 0xA2, 0x00, 0x02, 0x01, 0x00]),
        // {2: 0x123456, 3: 1}: Blink to an exact colour, by the rate.
        (
            rumble(RumbleEffect::Blink, RumbleColour::Exact(Rgb(0x12_3456)), BlinkBy::Rate),
            &[0xA1, 0x10, 0xA2, 0x02, 0x1A, 0x00, 0x12, 0x34, 0x56, 0x03, 0x01],
        ),
        // {0: 4, 3: 2}: Blink dim by the depth.
        (
            rumble(RumbleEffect::BlinkDim, RumbleColour::Own, BlinkBy::Depth),
            &[0xA1, 0x10, 0xA2, 0x00, 0x04, 0x03, 0x02],
        ),
        // {0: 10}: Glacier melt.
        (Rumble::of(RumbleEffect::GlacierMelt), &[0xA1, 0x10, 0xA1, 0x00, 0x0A]),
    ];
    for (r, want) in cases {
        assert_eq!(encode(&new(r.to_record())), want, "{r:?}");
        let got: ProfileRecord = decode_section(want).unwrap();
        assert_eq!(got.rumble.unwrap().resolve(SectionId::Profile(0), "rumble").unwrap(), r, "{r:?}");
    }
}

/// A reader skips a part it does not know (a later parameter), and an
/// unknown `BlinkBy` reads as Both.
#[test]
fn an_unknown_part_is_skipped() {
    // {16: {0: 9, 7: [1, 2], 3: 9}}
    let b = cbor(|e| {
        e.map(1).unwrap().u8(16).unwrap().map(3).unwrap();
        e.u8(0).unwrap().u8(9).unwrap();
        e.u8(7).unwrap().array(2).unwrap().u8(1).unwrap().u8(2).unwrap();
        e.u8(3).unwrap().u8(9).unwrap();
    });
    let p = resolve(&decode_section(&b).unwrap());
    assert_eq!(p.rumble, Rumble::of(RumbleEffect::Fire));
}

/// An RGB wins over a colour code; the write then has the RGB only.
#[test]
fn rgb_wins_over_the_code() {
    let r = RumbleRecord { colour: Some(2), rgb: Some(Rgb(0x0A0B0C)), ..Default::default() };
    let p = resolve(&new(r));
    assert_eq!(p.rumble.colour, RumbleColour::Exact(Rgb(0x0A0B0C)));
    assert_eq!(p.rumble.to_record(), RumbleRecord { rgb: Some(Rgb(0x0A0B0C)), ..Default::default() });
    let e = new(RumbleRecord { rgb: Some(Rgb(0x0100_0000)), ..Default::default() })
        .resolve(Slot::Stored(0), &S16)
        .unwrap_err();
    assert_eq!((e.field, e.kind), ("rumble", ErrorKind::OutOfRange { min: 0, max: Rgb::MAX }));
}

/// Not set: Blink with no colour, Both: not encoded, so the factory
/// record and its hash do not change. The same value sent by a host is
/// unset again.
#[test]
fn the_default_is_not_encoded() {
    let f = factory_default(&S16);
    assert_eq!(f.rumble, Rumble::DEFAULT);
    assert_eq!(f.rumble.plays(), RumbleEffect::Blink);
    assert_eq!(f.rumble.rgb(), None);
    assert_eq!(f.to_record().rumble, None);
    assert_eq!(f.to_sparse_record(&S16).rumble, None);
    let p = resolve(&new(RumbleRecord { effect: Some(3), ..Default::default() }));
    assert_eq!(p, f);
    assert_eq!(p.content_hash(), f.content_hash());
}

/// An unknown effect or colour code: a stored record keeps it (after a
/// downgrade), the lights play Blink (and teal), and it encodes back as
/// it came, so it is there after an upgrade. A write is refused with
/// the part's path.
#[test]
fn an_unknown_code_is_kept_and_refused_on_a_write() {
    let rec = new(RumbleRecord { effect: Some(200), colour: Some(77), ..Default::default() });
    let p = resolve(&rec);
    assert_eq!(p.rumble.effect, 200);
    assert_eq!(p.rumble.known(), None);
    assert_eq!(p.rumble.plays(), RumbleEffect::Blink);
    assert_eq!(p.rumble.colour, RumbleColour::Solid(77));
    assert_eq!(p.rumble.rgb(), Some(DEFAULT_RUMBLE_COLOUR));
    // The codes come back out unchanged: {16: {0: 200, 1: 77}}.
    assert_eq!(
        encode(&ProfileRecord { schema: None, ..p.to_sparse_record(&S16) }),
        [0xA1, 0x10, 0xA2, 0x00, 0x18, 0xC8, 0x01, 0x18, 0x4D]
    );
    let e = p.check_codes(SectionId::Profile(3)).unwrap_err();
    assert_eq!((e.field, e.kind), ("rumble.effect", ErrorKind::UnknownCode));
    assert_eq!(e.to_string(), "profile[3].rumble.effect: not a code this firmware knows");
    let known_effect = resolve(&new(RumbleRecord { effect: Some(2), colour: Some(77), ..Default::default() }));
    let e = known_effect.check_codes(SectionId::GameSlot).unwrap_err();
    assert_eq!((e.field, e.kind), ("rumble.colour", ErrorKind::UnknownCode));
    for e in RumbleEffect::ALL {
        for c in SolidColour::ALL {
            let r = Rumble { effect: e.code(), colour: RumbleColour::Solid(c.code()), blink_by: BlinkBy::Both };
            assert!(r.check_codes(SectionId::Profile(0)).is_ok());
        }
    }
}

#[test]
fn the_codes_and_names() {
    for (i, e) in RumbleEffect::ALL.iter().enumerate() {
        assert_eq!(usize::from(e.code()), i, "codes from 0 with no gap");
        assert_eq!(RumbleEffect::from_code(e.code()), Some(*e));
        assert!(e.name().len() <= 16);
    }
    assert_eq!(RumbleEffect::from_code(11), None);
    let names = RumbleEffect::ALL.map(RumbleEffect::name);
    assert_eq!(
        names,
        [
            "Off",
            "Dim",
            "Colour",
            "Blink",
            "Blink dim",
            "Fast rainbow",
            "Fast chase",
            "Earthquake",
            "Lightning",
            "Fire",
            "Glacier melt"
        ]
    );
    for (i, c) in SolidColour::ALL.iter().enumerate() {
        assert_eq!(usize::from(c.code()), i);
        assert_eq!(SolidColour::from_code(c.code()), Some(*c));
        assert!(c.rgb().is_valid());
    }
    assert_eq!(SolidColour::Teal.rgb(), Rgb(0x40C0B0));
    assert_eq!(
        SolidColour::ALL.map(SolidColour::name),
        ["Teal", "White", "Red", "Orange", "Yellow", "Green", "Cyan", "Blue", "Indigo", "Purple", "Pink"]
    );
}

/// The stable keys (2026-10-29, gamepadii's profile files): kebab-case,
/// unique, and `from_key` gives back each value.
#[test]
fn the_keys() {
    let kebab = |k: &str| !k.is_empty() && k.bytes().all(|b| b.is_ascii_lowercase() || b == b'-');
    let effects: Vec<_> = RumbleEffect::ALL.iter().map(|e| e.key()).collect();
    assert_eq!(
        effects,
        [
            "off",
            "dim",
            "colour",
            "blink",
            "blink-dim",
            "fast-rainbow",
            "fast-chase",
            "earthquake",
            "lightning",
            "fire",
            "glacier-melt"
        ]
    );
    for e in RumbleEffect::ALL {
        assert_eq!(RumbleEffect::from_key(e.key()), Some(e));
        assert!(kebab(e.key()), "{e:?}");
        assert_eq!(effects.iter().filter(|k| **k == e.key()).count(), 1);
    }
    let colours: Vec<_> = SolidColour::ALL.iter().map(|c| c.key()).collect();
    assert_eq!(
        colours,
        ["teal", "white", "red", "orange", "yellow", "green", "cyan", "blue", "indigo", "purple", "pink"]
    );
    for c in SolidColour::ALL {
        assert_eq!(SolidColour::from_key(c.key()), Some(c));
        assert!(kebab(c.key()), "{c:?}");
        assert_eq!(colours.iter().filter(|k| **k == c.key()).count(), 1);
    }
    assert_eq!(RumbleEffect::from_key("Blink"), None);
    assert_eq!(SolidColour::from_key(""), None);
}

/// Each effect says what it uses: Fire and Glacier melt have their own
/// palette (no colour); only the blinks use `BlinkBy`.
#[test]
fn the_parameters() {
    use params::{BLINK_BY, COLOUR, SPEED};
    let p = |e: RumbleEffect| e.params();
    assert_eq!(p(RumbleEffect::Off), 0);
    assert_eq!(p(RumbleEffect::Dim), 0);
    assert_eq!(p(RumbleEffect::Colour), COLOUR);
    assert_eq!(p(RumbleEffect::Blink), COLOUR | BLINK_BY | SPEED);
    assert_eq!(p(RumbleEffect::BlinkDim), BLINK_BY | SPEED);
    assert_eq!(p(RumbleEffect::Lightning), COLOUR | SPEED);
    for e in [RumbleEffect::FastRainbow, RumbleEffect::FastChase, RumbleEffect::Earthquake] {
        assert_eq!(p(e), SPEED);
    }
    for e in [RumbleEffect::Fire, RumbleEffect::GlacierMelt] {
        assert_eq!(p(e), SPEED, "{e:?}: its own palette");
    }
    assert_eq!(RumbleEffect::Colour.own_colour(), Some(SolidColour::Teal));
    assert_eq!(RumbleEffect::Lightning.own_colour(), Some(SolidColour::White));
    assert_eq!(RumbleEffect::Blink.own_colour(), None);
    assert_eq!(Rumble::of(RumbleEffect::Lightning).rgb(), Some(SolidColour::White.rgb()));
}

#[test]
fn the_field_merges_whole() {
    let a = new(RumbleRecord { effect: Some(9), ..Default::default() });
    let mut m = ProfileRecord::default();
    m.merge_from(&a);
    m.merge_from(&ProfileRecord::default());
    assert_eq!(m.rumble, a.rumble);
    let base = factory_default(&S16);
    let p = Profile { rumble: Rumble::of(RumbleEffect::Fire), ..base.clone() };
    assert_ne!(p.content_hash(), base.content_hash());
}

/// Golden bytes of a profile with red lightning at speed 80 (a new
/// fixture, written by hand: the factory fixture with two entries more,
/// `{15: 80, 16: {0: 8, 1: 2}}` at the end).
#[test]
fn golden_profile_with_rumble() {
    let r = rumble(RumbleEffect::Lightning, RumbleColour::Solid(SolidColour::Red.code()), BlinkBy::Both);
    let p = Profile { rumble: r, rumble_speed: 80, ..factory_default(&S16) };
    let want = std::fs::read(fixture("profile-rumble-split-s16.cbor")).unwrap();
    assert_eq!(encode(&p.to_record()), want, "the encoding changed");
    let factory = std::fs::read(fixture("factory-profile-s16.cbor")).unwrap();
    assert_eq!(want[0], factory[0] + 2);
    assert_eq!(&want[1..factory.len()], &factory[1..]);
    assert_eq!(&want[factory.len()..], [0x0F, 0x18, 0x50, 0x10, 0xA2, 0x00, 0x08, 0x01, 0x02]);
    assert_eq!(resolve(&decode_section(&want).unwrap()), p);
}

// --- The old field 12 ---------------------------------------------------------

/// The old shapes still decode, and each maps to field 16 (the table of
/// `leds::rumble::old`). A write leaves field 12 out.
#[test]
fn old_values_map_to_the_new_field() {
    let own = RumbleColour::Own;
    let solid = |c: SolidColour| RumbleColour::Solid(c.code());
    let cases: [(&[u8], Rumble); 12] = [
        (&[0xA1, 0x0C, 0x81, 0x00], Rumble::of(RumbleEffect::Off)),
        (&[0xA1, 0x0C, 0x81, 0x01], Rumble::of(RumbleEffect::Dim)),
        // [2, 0x40C0B0]: teal is a solid colour exactly.
        (
            &[0xA1, 0x0C, 0x82, 0x02, 0x1A, 0x00, 0x40, 0xC0, 0xB0],
            rumble(RumbleEffect::Colour, solid(SolidColour::Teal), BlinkBy::Both),
        ),
        // [2, 0x123456]: an exact colour.
        (
            &[0xA1, 0x0C, 0x82, 0x02, 0x1A, 0x00, 0x12, 0x34, 0x56],
            rumble(RumbleEffect::Colour, RumbleColour::Exact(Rgb(0x123456)), BlinkBy::Both),
        ),
        (&[0xA1, 0x0C, 0x82, 0x03, 0x00], Rumble::DEFAULT),
        (&[0xA1, 0x0C, 0x82, 0x03, 0x01], rumble(RumbleEffect::Blink, own, BlinkBy::Rate)),
        (&[0xA1, 0x0C, 0x82, 0x04, 0x02], rumble(RumbleEffect::BlinkDim, own, BlinkBy::Depth)),
        (
            &[0xA1, 0x0C, 0x83, 0x05, 0x00, 0x1A, 0x00, 0x12, 0x34, 0x56],
            rumble(RumbleEffect::Blink, RumbleColour::Exact(Rgb(0x123456)), BlinkBy::Both),
        ),
        // [6, 1, 18]: Lavender blinks to purple.
        (&[0xA1, 0x0C, 0x83, 0x06, 0x01, 0x12], rumble(RumbleEffect::Blink, solid(SolidColour::Purple), BlinkBy::Rate)),
        (&[0xA1, 0x0C, 0x82, 0x07, 0x02], Rumble::of(RumbleEffect::FastRainbow)),
        (&[0xA1, 0x0C, 0x82, 0x07, 0x03], Rumble::of(RumbleEffect::FastChase)),
        // The fast ripple is the earthquake.
        (&[0xA1, 0x0C, 0x82, 0x07, 0x04], Rumble::of(RumbleEffect::Earthquake)),
    ];
    for (b, want) in cases {
        let p = resolve(&decode_section(b).unwrap());
        assert_eq!(p.rumble, want, "{b:x?}");
        let full = p.to_record();
        assert_eq!(full.rumble_leds, None, "a write leaves field 12 out");
        assert_eq!(resolve(&full).rumble, want);
    }
    // Every colour set gives a solid colour.
    for s in ColourSet::ALL {
        let r = RumbleLeds::BlinkSet(BlinkBy::Both, s).to_rumble();
        assert!(matches!(r.colour, RumbleColour::Solid(c) if SolidColour::from_code(c).is_some()), "{s:?}");
    }
}

/// Field 16 wins over field 12.
#[test]
fn the_new_field_wins() {
    let r = ProfileRecord {
        rumble_leds: Some(RumbleLeds::Dim),
        rumble: Some(RumbleRecord { effect: Some(9), ..Default::default() }),
        ..Default::default()
    };
    assert_eq!(resolve(&r).rumble, Rumble::of(RumbleEffect::Fire));
}

#[test]
fn old_values_are_still_checked() {
    for e in [LedEffect::Pressed, LedEffect::Static] {
        let err = old(RumbleLeds::Fast(e)).resolve(Slot::Stored(1), &S16).unwrap_err();
        assert_eq!((err.field, err.kind), ("rumble_leds", ErrorKind::OutOfRange { min: 2, max: 4 }));
    }
    let err = old(RumbleLeds::Colour(Rgb(0x0100_0000))).resolve(Slot::Stored(1), &S16).unwrap_err();
    assert_eq!(err.field, "rumble_leds");
    // {12: [3]}: a part is missing. {12: [9]}: an unknown code is not set.
    assert!(decode_section::<ProfileRecord>(&[0xA1, 0x0C, 0x81, 0x03]).is_err());
    let r: ProfileRecord = decode_section(&[0xA1, 0x0C, 0x81, 0x09]).unwrap();
    assert_eq!(r, ProfileRecord::default());
}

/// The fixtures of the old field (written before 2026-10-29) still read,
/// with the mapped values. Their bytes do not change.
#[test]
fn old_golden_profiles() {
    let teal = RumbleColour::Solid(SolidColour::Teal.code());
    let cases = [
        ("profile-rumble-colour-s16.cbor", rumble(RumbleEffect::Colour, teal, BlinkBy::Both), 50),
        ("profile-rumble-blink-s16.cbor", rumble(RumbleEffect::Blink, teal, BlinkBy::Both), 50),
        ("profile-rumble-speed-s16.cbor", rumble(RumbleEffect::Blink, RumbleColour::Own, BlinkBy::Rate), 80),
    ];
    for (name, r, speed) in cases {
        let bytes = std::fs::read(fixture(name)).unwrap();
        let p = resolve(&decode_section(&bytes).unwrap());
        assert_eq!(p, Profile { rumble: r, rumble_speed: speed, ..factory_default(&S16) }, "{name}");
    }
}

#[test]
fn the_default_colour_is_a_soft_teal() {
    assert_eq!(DEFAULT_RUMBLE_COLOUR, Rgb(0x40C0B0));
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
}

/// The rates in thousandths of a blink a second, by hand: lo = 4 000 +
/// 60 × speed, hi = 12 000 + 180 × speed; depth only the middle.
#[test]
fn the_blink_rates_by_speed() {
    use padii_config::leds::rumble::{blink_rates, fast_effect_speed};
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
