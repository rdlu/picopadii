//! The zen settings (round 15): the global `zen_tap` (field 14, a bool:
//! a Fn tap alone cycles the zen mode; unset is on, the behaviour before
//! the field) and the quick function `ZenCycle` (code 12, on R3 in the
//! factory quick table).

use minicbor::Encoder;
use minicbor::encode::write::Cursor;
use pad_boards::haute42_cosmox::{S13, S16, keys};
use pad_config::*;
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

#[test]
fn zen_tap_is_global_field_14() {
    let rec = GlobalRecord { zen_tap: Some(false), ..Default::default() };
    let want = cbor(|e| {
        e.map(1).unwrap().u8(14).unwrap().bool(false).unwrap();
    });
    assert_eq!(encode(&rec), want);
    assert_eq!(decode_section::<GlobalRecord>(&want).unwrap(), rec);
}

#[test]
fn zen_tap_unset_is_on_and_not_encoded() {
    for model in [&S16, &S13] {
        assert!(factory_global(model).zen_tap);
        assert_eq!(factory_global(model).to_record().zen_tap, None);
        assert_eq!(GlobalRecord::default().resolve(model).unwrap().zen_tap, true);
    }
    let off = GlobalRecord { zen_tap: Some(false), ..Default::default() }.resolve(&S16).unwrap();
    assert!(!off.zen_tap);
    assert_eq!(off.to_record().zen_tap, Some(false));
    // A sparse save writes it only when off; on again, unset again.
    assert_eq!(off.to_sparse_record(&S16).zen_tap, Some(false));
    let on = Global { zen_tap: true, ..off };
    assert_eq!(on.to_sparse_record(&S16).zen_tap, None);
    // A record that sets it on explicitly resolves the same.
    let rec = GlobalRecord { zen_tap: Some(true), ..Default::default() };
    assert_eq!(rec.resolve(&S16).unwrap(), factory_global(&S16));
}

#[test]
fn merge_sets_zen_tap() {
    let mut g = GlobalRecord { zen_tap: Some(true), ..Default::default() };
    g.merge_from(&GlobalRecord { turbo_rate: Some(5), ..Default::default() });
    assert_eq!(g.zen_tap, Some(true), "a write without it keeps it");
    g.merge_from(&GlobalRecord { zen_tap: Some(false), ..Default::default() });
    assert_eq!(g.zen_tap, Some(false));
}

#[test]
fn the_zen_cycle_is_quick_code_12() {
    let mut quick = KeyMap::new();
    quick.set(keys::B3, QuickFn::ZenCycle).unwrap();
    let rec = GlobalRecord { quick: Some(quick), ..Default::default() };
    let want = cbor(|e| {
        e.map(1).unwrap().u8(8).unwrap().map(1).unwrap().u8(keys::B3.0).unwrap();
        e.array(1).unwrap().u8(12).unwrap();
    });
    assert_eq!(encode(&rec), want);
    let g = decode_section::<GlobalRecord>(&want).unwrap().resolve(&S16).unwrap();
    assert_eq!(g.quick.get(keys::B3), Some(&QuickFn::ZenCycle));
    // The factory one: R3, on both models; a record that clears it keeps
    // the clearing (`None` over the default).
    for model in [&S16, &S13] {
        assert_eq!(factory_global(model).quick.get(keys::R3), Some(&QuickFn::ZenCycle));
    }
    let mut cleared = factory_global(&S16);
    cleared.quick.set(keys::R3, QuickFn::None).unwrap();
    let sparse = cleared.to_sparse_record(&S16);
    assert_eq!(sparse.quick.unwrap().get(keys::R3), Some(&QuickFn::None));
}

/// Golden bytes of a Global with `zen_tap` off (a new fixture): the
/// factory record with {14: false} at the end and one entry more.
/// `PAD_CONFIG_BLESS=1` writes it.
#[test]
fn golden_global_with_zen_tap_off() {
    let g = Global { zen_tap: false, ..factory_global(&S16) };
    let bytes = encode(&g.to_record());
    let path = fixture("global-zen-tap-off-s16.cbor");
    if std::env::var_os("PAD_CONFIG_BLESS").is_some() {
        std::fs::write(&path, &bytes).unwrap();
    }
    let want = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(bytes, want, "the encoding changed");
    let factory = std::fs::read(fixture("factory-global-s16.cbor")).unwrap();
    let mut grown = vec![factory[0] + 1];
    grown.extend_from_slice(&factory[1..]);
    grown.extend_from_slice(&[0x0E, 0xF4]);
    assert_eq!(want, grown);
    assert_eq!(decode_section::<GlobalRecord>(&want).unwrap().resolve(&S16).unwrap(), g);
}
