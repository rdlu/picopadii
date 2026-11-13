//! The variants area (2026-11-11, configuration §7.1.2): the same map in
//! 128 KB, with its own header and a key for each of the 256 variant IDs.

mod common;

use common::*;
use padii_store::{
    MAX_VALUE, Opened, PAGE_ROOM, RECORD_OVERHEAD, SECTOR, Store, VARIANT_CAPACITY, VARIANT_KEYS, VARIANT_PAGES,
    VARIANT_REGION_LEN, VARIANTS, VariantStore,
};

fn open_variants(f: &mut MockFlash) -> (VariantStore<&mut MockFlash>, Opened) {
    block_on(VariantStore::open_area(f, BASE..BASE + VARIANT_REGION_LEN, VARIANTS)).expect("open")
}

#[test]
fn the_area() {
    assert_eq!(VARIANT_REGION_LEN, 128 * 1024);
    assert_eq!(VARIANT_PAGES, 31);
    assert_eq!(VARIANT_CAPACITY, 30 * PAGE_ROOM);
    assert_eq!(VARIANT_KEYS, 256);
    // A region of another length is refused.
    let mut f = MockFlash::with_len(VARIANT_REGION_LEN);
    let r = block_on(VariantStore::open_area(&mut f, BASE..BASE + VARIANT_REGION_LEN - SECTOR, VARIANTS));
    assert!(r.is_err());
}

#[test]
fn every_id_has_a_key_and_the_use_counts_them() {
    let mut f = MockFlash::with_len(VARIANT_REGION_LEN);
    let (mut store, opened) = open_variants(&mut f);
    assert_eq!(opened, Opened::FormattedForeign);
    // 256 variants of 300 bytes: about 79 KB.
    for id in 0..256u16 {
        block_on(store.store(id, &sized(id, 1, 300))).unwrap();
    }
    assert_eq!(store.keys().map(<[u16]>::len), Some(256));
    assert!(store.lens().unwrap().iter().all(|&n| n == 300));
    let u = store.usage().unwrap();
    assert_eq!(u.used as usize, 256 * (300 + RECORD_OVERHEAD));
    assert_eq!(u.capacity as usize, VARIANT_CAPACITY);
    assert!(u.largest as usize >= MAX_VALUE / 2, "{u:?}");
    // The open finds them all again, with no scan at a load.
    let (mut store, opened) = open_variants(&mut f);
    assert_eq!(opened, Opened::Valid);
    assert_eq!(store.keys().map(<[u16]>::len), Some(256));
    assert_eq!(load_v(&mut store, 200), Some(sized(200, 1, 300)));
    block_on(store.remove(200)).unwrap();
    assert_eq!(load_v(&mut store, 200), None);
}

/// Variants of 1 KB (the maximum): a page holds 3 of them, so about 87
/// fit, with saves over them (the collection). Smaller variants fill
/// the pages better.
#[test]
fn a_full_area_of_large_variants() {
    let mut f = MockFlash::with_len(VARIANT_REGION_LEN);
    let (mut store, _) = open_variants(&mut f);
    let n = PAGE_ROOM / (MAX_VALUE + RECORD_OVERHEAD) * (VARIANT_PAGES - 2);
    for round in 0..3 {
        for id in 0..n as u16 {
            block_on(store.store(id, &sized(id, round, MAX_VALUE))).unwrap();
        }
    }
    assert!(n >= 80, "{n}");
    for id in 0..n as u16 {
        assert_eq!(load_v(&mut store, id), Some(sized(id, 2, MAX_VALUE)));
    }
}

/// The settings header is not the variants header: each area formats the
/// other's.
#[test]
fn the_two_headers_differ() {
    let mut f = MockFlash::with_len(VARIANT_REGION_LEN);
    let _ = open_variants(&mut f);
    let r = block_on(Store::<_, VARIANT_PAGES, VARIANT_KEYS>::open_area(
        &mut f,
        BASE..BASE + VARIANT_REGION_LEN,
        padii_store::SETTINGS,
    ));
    assert_eq!(r.map(|(_, o)| o).ok(), Some(Opened::FormattedForeign));
}

fn load_v(store: &mut VariantStore<&mut MockFlash>, key: u16) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; MAX_VALUE];
    block_on(store.load(key, &mut buf)).unwrap().map(|n| buf[..n].to_vec())
}
