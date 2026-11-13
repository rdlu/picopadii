//! The turbo fields (round 12): the profile's turbo keys (field 11, a
//! list of key IDs) and the global turbo rate (field 13). Both are unset
//! at their defaults, so the factory fixtures and the factory profile's
//! hash are as before.

use minicbor::Encoder;
use minicbor::encode::write::Cursor;
use padii_boards::KeyId;
use padii_boards::haute42_cosmox::{S13, S16, keys};
use padii_config::*;
use std::path::PathBuf;

fn encode<R: Record>(r: &R) -> Vec<u8> {
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(r, &mut buf).unwrap();
    buf[..n].to_vec()
}

fn cbor(f: impl FnOnce(&mut Encoder<&mut Cursor<&mut [u8]>>)) -> Vec<u8> {
    let mut buf = [0u8; 256];
    let mut c = Cursor::new(&mut buf[..]);
    f(&mut Encoder::new(&mut c));
    let n = c.position();
    buf[..n].to_vec()
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn set(keys: &[KeyId]) -> Option<KeySet<MAX_MAP_KEYS>> {
    Some(KeySet(keys.iter().copied().collect()))
}

#[test]
fn the_turbo_keys_are_field_11_a_list_of_key_ids() {
    let rec = ProfileRecord { turbo: set(&[keys::B1, keys::LEFT]), ..Default::default() };
    let want = cbor(|e| {
        e.map(1).unwrap().u8(11).unwrap().array(2).unwrap().u8(keys::B1.0).unwrap().u8(keys::LEFT.0).unwrap();
    });
    assert_eq!(encode(&rec), want);
    assert_eq!(decode_section::<ProfileRecord>(&want).unwrap(), rec);
}

#[test]
fn the_rate_is_global_field_13() {
    let rec = GlobalRecord { turbo_rate: Some(20), ..Default::default() };
    let want = cbor(|e| {
        e.map(1).unwrap().u8(13).unwrap().u8(20).unwrap();
    });
    assert_eq!(encode(&rec), want);
    assert_eq!(decode_section::<GlobalRecord>(&want).unwrap(), rec);
}

#[test]
fn defaults_are_not_encoded() {
    assert_eq!(factory_default(&S16).to_record().turbo, None);
    assert_eq!(factory_global(&S16).to_record().turbo_rate, None);
    assert_eq!(factory_global(&S16).turbo_rate, 10);
    // An empty list sent by a host resolves to none, and is unset again.
    let rec = ProfileRecord { turbo: set(&[]), ..Default::default() };
    let p = rec.resolve(Slot::Stored(0), &S16).unwrap();
    assert!(p.turbo.is_empty());
    assert_eq!(p.to_record().turbo, None);
}

#[test]
fn resolve_sorts_and_checks_the_keys() {
    let rec = ProfileRecord { turbo: set(&[keys::LEFT, keys::B1]), ..Default::default() };
    let p = rec.resolve(Slot::Stored(2), &S16).unwrap();
    let mut sorted: Vec<KeyId> = vec![keys::B1, keys::LEFT];
    sorted.sort();
    assert_eq!(p.turbo.iter().collect::<Vec<_>>(), sorted);
    // Twice, or not on the model: refused with the key.
    let twice = ProfileRecord { turbo: set(&[keys::B1, keys::B1]), ..Default::default() };
    let e = twice.resolve(Slot::Stored(2), &S16).unwrap_err();
    assert_eq!((e.field, e.key, e.kind), ("turbo", Some(keys::B1), ErrorKind::KeySetTwice));
    let off = ProfileRecord { turbo: set(&[keys::L3B]), ..Default::default() };
    let e = off.resolve(Slot::Stored(2), &S13).unwrap_err();
    assert_eq!((e.field, e.key, e.kind), ("turbo", Some(keys::L3B), ErrorKind::KeyNotOnModel));
    // A special key is a valid entry: the firmware never runs it.
    let start = ProfileRecord { turbo: set(&[keys::S2]), ..Default::default() };
    let p = start.resolve(Slot::Stored(2), &S16).unwrap();
    assert_eq!(p.turbo_pins(&S16), 0);
}

#[test]
fn the_rate_has_limits() {
    for (r, ok) in [(1, false), (2, true), (10, true), (30, true), (31, false)] {
        let rec = GlobalRecord { turbo_rate: Some(r), ..Default::default() };
        match rec.resolve(&S16) {
            Ok(g) => assert!(ok && g.turbo_rate == r, "{r}"),
            Err(e) => {
                assert!(!ok, "{r}");
                assert_eq!((e.field, e.kind), ("turbo_rate", ErrorKind::OutOfRange { min: 2, max: 30 }));
            }
        }
    }
}

#[test]
fn the_turbo_keys_change_the_hash() {
    let mut p = factory_default(&S16);
    let before = p.content_hash();
    p.toggle_turbo(&S16, keys::B1).unwrap();
    assert_ne!(p.content_hash(), before);
    p.toggle_turbo(&S16, keys::B1).unwrap();
    assert_eq!(p.content_hash(), before);
}

#[test]
fn merge_sets_the_turbo_fields() {
    let mut p = ProfileRecord::default();
    p.merge_from(&ProfileRecord { turbo: set(&[keys::B2]), ..Default::default() });
    assert_eq!(p.turbo.unwrap().len(), 1);
    let mut g = GlobalRecord::default();
    g.merge_from(&GlobalRecord { turbo_rate: Some(5), ..Default::default() });
    assert_eq!(g.turbo_rate, Some(5));
}

/// Golden bytes of a profile with turbo on B1 and Left (a new fixture:
/// the old ones are unchanged). `PAD_CONFIG_BLESS=1` writes it.
#[test]
fn golden_profile_with_turbo() {
    let mut p = factory_default(&S16);
    p.toggle_turbo(&S16, keys::B1).unwrap();
    p.toggle_turbo(&S16, keys::LEFT).unwrap();
    let bytes = encode(&p.to_record());
    let path = fixture("profile-turbo-s16.cbor");
    if std::env::var_os("PAD_CONFIG_BLESS").is_some() {
        std::fs::write(&path, &bytes).unwrap();
    }
    let want = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(bytes, want, "the encoding changed");
    // The factory fixture with {11: [the two keys, sorted]} at the end
    // and one entry more.
    let factory = std::fs::read(fixture("factory-profile-s16.cbor")).unwrap();
    let mut grown = vec![0xAA];
    grown.extend_from_slice(&factory[1..]);
    let (a, b) = if keys::B1 < keys::LEFT { (keys::B1, keys::LEFT) } else { (keys::LEFT, keys::B1) };
    grown.extend_from_slice(&[0x0B, 0x82, a.0, b.0]);
    assert_eq!(want, grown);
    assert_eq!(decode_section::<ProfileRecord>(&want).unwrap().resolve(Slot::Stored(0), &S16).unwrap(), p);
}

#[test]
fn key_bits_hold_ids_below_64() {
    let mut b = KeyBits::new();
    assert!(b.is_empty());
    b.insert(KeyId(20)).unwrap();
    b.insert(KeyId(3)).unwrap();
    b.insert(KeyId(63)).unwrap();
    assert_eq!(b.insert(KeyId(64)), Err(KeyId(64)));
    assert!(b.contains(KeyId(3)) && !b.contains(KeyId(4)) && !b.contains(KeyId(200)));
    assert_eq!(b.iter().collect::<Vec<_>>(), [KeyId(3), KeyId(20), KeyId(63)]);
    let set: KeySet<4> = b.to_set();
    assert_eq!(set.0.as_slice(), [KeyId(3), KeyId(20), KeyId(63)]);
    assert!(b.remove(KeyId(20)) && !b.remove(KeyId(20)));
    // Every key of the boards so far fits.
    for k in padii_boards::haute42_cosmox::BOARD.inputs {
        assert!(k.id.0 < KeyBits::LIMIT, "{:?}", k.id);
    }
}
