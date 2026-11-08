//! The global `added` (field 20, M6 part 3, owner 2026-11-08): what the
//! pad does with a controller on its host port. Codes: 0 off, 1 merge,
//! 2 relay. Not set: off, and not written at the default.

use minicbor::Encoder;
use minicbor::encode::write::Cursor;
use pad_boards::haute42_cosmox::{S13, S16};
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

#[test]
fn added_is_global_field_20() {
    for (a, code) in [(Added::Off, 0u8), (Added::Merge, 1), (Added::Relay, 2)] {
        let rec = GlobalRecord { added: Some(a), ..Default::default() };
        let want = cbor(|e| {
            e.map(1).unwrap().u8(20).unwrap().u8(code).unwrap();
        });
        assert_eq!(encode(&rec), want, "{a:?}");
        assert_eq!(decode_section::<GlobalRecord>(&want).unwrap().resolve(&S16).unwrap().added, a);
    }
}

#[test]
fn unset_is_off_and_not_encoded() {
    for model in [&S16, &S13] {
        assert_eq!(factory_global(model).added, Added::Off);
        assert_eq!(factory_global(model).to_record().added, None);
        assert_eq!(factory_global(model).to_sparse_record(model).added, None);
    }
    let relay = Global { added: Added::Relay, ..factory_global(&S16) };
    assert_eq!(relay.to_sparse_record(&S16).added, Some(Added::Relay));
    // Merge is stored as it is (it does nothing yet in the firmware).
    let merge = Global { added: Added::Merge, ..factory_global(&S16) };
    assert_eq!(merge.to_record().added, Some(Added::Merge));
}

/// A code from a newer firmware reads as not set: off.
#[test]
fn an_unknown_code_is_off() {
    let bytes = cbor(|e| {
        e.map(2).unwrap().u8(20).unwrap().u8(9).unwrap().u8(14).unwrap().bool(false).unwrap();
    });
    let rec = decode_section::<GlobalRecord>(&bytes).unwrap();
    assert_eq!((rec.added, rec.zen_tap), (None, Some(false)));
    assert_eq!(rec.resolve(&S16).unwrap().added, Added::Off);
}

#[test]
fn merge_sets_added() {
    let mut g = GlobalRecord { added: Some(Added::Relay), ..Default::default() };
    g.merge_from(&GlobalRecord::default());
    assert_eq!(g.added, Some(Added::Relay), "a write without it keeps it");
    g.merge_from(&GlobalRecord { added: Some(Added::Off), ..Default::default() });
    assert_eq!(g.added, Some(Added::Off));
}

/// Golden bytes of a Global with `added` relay (a new fixture): the
/// factory record with {20: 2} at the end and one entry more.
/// `PAD_CONFIG_BLESS=1` writes it.
#[test]
fn golden_global_with_added_relay() {
    let g = Global { added: Added::Relay, ..factory_global(&S16) };
    let bytes = encode(&g.to_record());
    let path = fixture("global-added-relay-s16.cbor");
    if std::env::var_os("PAD_CONFIG_BLESS").is_some() {
        std::fs::write(&path, &bytes).unwrap();
    }
    let want = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(bytes, want, "the encoding changed");
    let factory = std::fs::read(fixture("factory-global-s16.cbor")).unwrap();
    let mut grown = vec![factory[0] + 1];
    grown.extend_from_slice(&factory[1..]);
    grown.extend_from_slice(&[0x14, 0x02]);
    assert_eq!(want, grown);
    assert_eq!(decode_section::<GlobalRecord>(&want).unwrap().resolve(&S16).unwrap(), g);
}
