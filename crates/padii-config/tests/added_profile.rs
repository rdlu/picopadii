//! A profile's merge settings (fields 20 to 24, owner 2026-11-13):
//! `added_buttons`, `added_sticks` (0 off, 1 on, 2 swap),
//! `added_dead_zone` (0–50 %), `added_gyro`, `added_rumble`. Not set: on,
//! on, 10, on, on; not written at the default.

use minicbor::Encoder;
use minicbor::encode::write::Cursor;
use padii_boards::haute42_cosmox::{S13, S16};
use padii_config::*;
use padii_core::merge::{Setup, Sticks};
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

const ALL_CHANGED: AddedSettings =
    AddedSettings { buttons: false, sticks: AddedSticks::Swap, dead_zone: 25, gyro: false, rumble: false };

#[test]
fn the_defaults_are_all_on_and_ten_percent() {
    let d = AddedSettings::DEFAULT;
    assert_eq!((d.buttons, d.sticks, d.dead_zone, d.gyro, d.rumble), (true, AddedSticks::On, 10, true, true));
    for model in [&S16, &S13] {
        let p = factory_default(model);
        assert_eq!(p.added, d);
        let (full, sparse) = (p.to_record(), p.to_sparse_record(model));
        for r in [&full, &sparse] {
            assert_eq!(
                (r.added_buttons, r.added_sticks, r.added_dead_zone, r.added_gyro, r.added_rumble),
                (None, None, None, None, None)
            );
        }
    }
    assert_eq!(d.to_core(), Setup { buttons: true, sticks: Sticks::On, dead_zone: 10 });
}

/// The CBOR of each field, by hand from RFC 8949: keys 20 to 23 are one
/// byte (0x14 to 0x17), key 24 is `18 18`; false is `f4`, 25 is `18 19`.
#[test]
fn the_fields_are_20_to_24() {
    let rec = ProfileRecord {
        added_buttons: Some(false),
        added_sticks: Some(AddedSticks::Swap),
        added_dead_zone: Some(25),
        added_gyro: Some(false),
        added_rumble: Some(false),
        ..Default::default()
    };
    let want = [0xA5, 0x14, 0xF4, 0x15, 0x02, 0x16, 0x18, 0x19, 0x17, 0xF4, 0x18, 0x18, 0xF4];
    assert_eq!(encode(&rec), want);
    let p = decode_section::<ProfileRecord>(&want).unwrap().resolve(Slot::Stored(0), &S16).unwrap();
    assert_eq!(p.added, ALL_CHANGED);
    assert_eq!(p.added.to_core(), Setup { buttons: false, sticks: Sticks::Swap, dead_zone: 25 });
    for (code, s) in [(0u8, AddedSticks::Off), (1, AddedSticks::On), (2, AddedSticks::Swap)] {
        let b = cbor(|e| {
            e.map(1).unwrap().u8(21).unwrap().u8(code).unwrap();
        });
        assert_eq!(decode_section::<ProfileRecord>(&b).unwrap().added_sticks, Some(s));
    }
}

#[test]
fn a_dead_zone_over_50_is_refused() {
    let rec = |v| ProfileRecord { added_dead_zone: Some(v), ..Default::default() };
    assert_eq!(rec(50).resolve(Slot::Stored(0), &S16).unwrap().added.dead_zone, 50);
    assert_eq!(rec(0).resolve(Slot::Stored(0), &S16).unwrap().added.dead_zone, 0);
    let e = rec(51).resolve(Slot::Stored(0), &S16).unwrap_err();
    assert_eq!(e.field, "added_dead_zone");
    assert_eq!(e.kind, ErrorKind::OutOfRange { min: 0, max: 50 });
}

/// A code from a newer firmware reads as not set: on.
#[test]
fn an_unknown_sticks_code_is_on() {
    let bytes = cbor(|e| {
        e.map(2).unwrap().u8(21).unwrap().u8(9).unwrap().u8(23).unwrap().bool(false).unwrap();
    });
    let rec = decode_section::<ProfileRecord>(&bytes).unwrap();
    assert_eq!((rec.added_sticks, rec.added_gyro), (None, Some(false)));
    assert_eq!(rec.resolve(Slot::Stored(0), &S16).unwrap().added.sticks, AddedSticks::On);
}

#[test]
fn only_a_change_is_written() {
    let p = Profile { added: AddedSettings { dead_zone: 0, ..AddedSettings::DEFAULT }, ..factory_default(&S16) };
    for r in [p.to_record(), p.to_sparse_record(&S16)] {
        assert_eq!((r.added_dead_zone, r.added_buttons, r.added_sticks), (Some(0), None, None));
    }
    let mut r = ProfileRecord { added_gyro: Some(false), ..Default::default() };
    r.merge_from(&ProfileRecord::default());
    assert_eq!(r.added_gyro, Some(false), "a write without it keeps it");
    r.merge_from(&ProfileRecord { added_gyro: Some(true), added_rumble: Some(false), ..Default::default() });
    assert_eq!((r.added_gyro, r.added_rumble), (Some(true), Some(false)));
}

/// Golden bytes of a profile with every merge field changed (a new
/// fixture): the factory record with the five fields at the end, by hand
/// as above. `PAD_CONFIG_BLESS=1` writes it.
#[test]
fn golden_profile_with_the_merge_fields() {
    let p = Profile { added: ALL_CHANGED, ..factory_default(&S16) };
    let bytes = encode(&p.to_record());
    let path = fixture("profile-added-s16.cbor");
    if std::env::var_os("PAD_CONFIG_BLESS").is_some() {
        std::fs::write(&path, &bytes).unwrap();
    }
    let want = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(bytes, want, "the encoding changed");
    let factory = std::fs::read(fixture("factory-profile-s16.cbor")).unwrap();
    // A map of 9 entries (0xA9) becomes one of 14 (0xAE).
    let mut grown = vec![factory[0] + 5];
    grown.extend_from_slice(&factory[1..]);
    grown.extend_from_slice(&[0x14, 0xF4, 0x15, 0x02, 0x16, 0x18, 0x19, 0x17, 0xF4, 0x18, 0x18, 0xF4]);
    assert_eq!(want, grown);
    assert_eq!(decode_section::<ProfileRecord>(&want).unwrap().resolve(Slot::Stored(0), &S16).unwrap(), p);
}
