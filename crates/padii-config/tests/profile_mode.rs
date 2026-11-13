//! The profile's input mode (§7.4, decided 2026-10-26): field 9 of the
//! profile record, optional. A record without it (every record written
//! before the field) decodes as "not set", which is the global default
//! mode; the factory profile leaves it unset, so its bytes and its hash
//! are the same as before (`golden.rs`).

use minicbor::Encoder;
use minicbor::encode::write::Cursor;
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

#[test]
fn the_mode_is_field_9() {
    let r = ProfileRecord { mode: Some(InputMode::Switch), ..Default::default() };
    assert_eq!(encode(&r), [0xA1, 0x09, 0x03]);
    let p = r.resolve(Slot::Stored(2), &S16).unwrap();
    assert_eq!(p.mode, Some(InputMode::Switch));
    // The rest is the factory profile.
    assert_eq!(Profile { mode: None, ..p.clone() }, factory_default(&S16));
    // It round trips through the full record.
    assert_eq!(p.to_record().resolve(Slot::Stored(2), &S16).unwrap(), p);
}

#[test]
fn not_set_is_not_encoded() {
    let p = factory_default(&S16);
    assert_eq!(p.mode, None);
    let rec = p.to_record();
    assert_eq!(rec.mode, None);
    // Nine fields (0–8), as before the mode existed.
    assert_eq!(encode(&rec)[0], 0xA9);
}

/// The fixtures written before the field still decode, with no mode.
#[test]
fn old_records_decode_with_no_mode() {
    let bytes = std::fs::read(fixture("factory-profile-s16.cbor")).unwrap();
    let r: ProfileRecord = decode_section(&bytes).unwrap();
    assert_eq!(r.mode, None);
    assert_eq!(r.resolve(Slot::Stored(0), &S16).unwrap(), factory_default(&S16));
}

#[test]
fn an_unknown_mode_is_not_set_and_later_fields_still_decode() {
    // {9: 40, 4: true}: a mode from a newer firmware.
    let mut buf = [0u8; 16];
    let mut cur = Cursor::new(&mut buf[..]);
    let mut e = Encoder::new(&mut cur);
    e.map(2).unwrap().u8(9).unwrap().u8(40).unwrap().u8(4).unwrap().bool(true).unwrap();
    let n = cur.position();
    let r: ProfileRecord = decode_section(&buf[..n]).unwrap();
    assert_eq!(r, ProfileRecord { four_way: Some(true), ..Default::default() });
}

#[test]
fn the_mode_changes_the_hash() {
    let p = factory_default(&S16);
    let q = Profile { mode: Some(InputMode::Hid), ..p.clone() };
    assert_ne!(p.content_hash(), q.content_hash());
}

#[test]
fn merge_sets_the_mode() {
    let mut r = factory_default(&S16).to_record();
    r.merge_from(&ProfileRecord { mode: Some(InputMode::Keyboard), ..Default::default() });
    assert_eq!(r.mode, Some(InputMode::Keyboard));
    r.merge_from(&ProfileRecord::default());
    assert_eq!(r.mode, Some(InputMode::Keyboard));
}

/// Golden bytes of a profile with a mode, next to the factory ones (a
/// new fixture: the old ones are unchanged). `PAD_CONFIG_BLESS=1` writes
/// it.
#[test]
fn golden_profile_with_a_mode() {
    let rec = Profile { mode: Some(InputMode::Switch), ..factory_default(&S16) }.to_record();
    let bytes = encode(&rec);
    let path = fixture("profile-mode-switch-s16.cbor");
    if std::env::var_os("PAD_CONFIG_BLESS").is_some() {
        std::fs::write(&path, &bytes).unwrap();
    }
    let want = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(bytes, want, "the encoding changed");
    // The factory fixture with {9: 3} added at the end and one entry more.
    let factory = std::fs::read(fixture("factory-profile-s16.cbor")).unwrap();
    let mut grown = vec![0xAA];
    grown.extend_from_slice(&factory[1..]);
    grown.extend_from_slice(&[0x09, 0x03]);
    assert_eq!(want, grown);
}

/// Learn mode is never a mode at plug-in (owner, 2026-10-28): it has no
/// control channel and no Fn layer, so nothing could set it back. The
/// global `default_mode` and a profile's `mode` refuse it with a field
/// error; every other mode resolves.
#[test]
fn learn_is_not_a_mode_at_plug_in() {
    let g = GlobalRecord { default_mode: Some(InputMode::Learn), ..Default::default() };
    let e = g.resolve(&S16).unwrap_err();
    assert_eq!((e.section, e.field, e.kind), (SectionId::Global, "default_mode", ErrorKind::LearnAtPlugIn));
    let p = ProfileRecord { mode: Some(InputMode::Learn), ..Default::default() };
    let e = p.resolve(Slot::Stored(4), &S16).unwrap_err();
    assert_eq!((e.section, e.field, e.kind), (SectionId::Profile(4), "mode", ErrorKind::LearnAtPlugIn));
    assert!(p.resolve(Slot::Game, &S16).is_err());
    for m in [InputMode::XInput, InputMode::Hid, InputMode::Keyboard, InputMode::Switch] {
        let g = GlobalRecord { default_mode: Some(m), ..Default::default() };
        assert_eq!(g.resolve(&S16).unwrap().default_mode, m);
        let p = ProfileRecord { mode: Some(m), ..Default::default() };
        assert_eq!(p.resolve(Slot::Stored(4), &S16).unwrap().mode, Some(m));
    }
    // The boot keys still pick learn mode for one boot (R3).
    assert!(factory_global(&S16).boot_keys.iter().any(|(_, m)| *m == Some(InputMode::Learn)));
}
