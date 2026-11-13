//! The storage budget (configuration §7.2, decision 2026-11-10): every
//! section of the config schema at its largest, with the secret and the
//! storage test's key, fits the map, and the map keeps working over many
//! saves at that worst case. The macros (16 slots of 512 bytes) came on
//! 2026-11-10; this test is what picks their limit.

mod common;

use common::*;
use padii_config::SectionId;
use padii_store::Error;

/// The firmware's other keys: the XSM3 secret (448 bytes, `0x0100`) and
/// the storage test's counter (`0xFFFE`, a few bytes).
const OTHERS: [(u16, usize); 2] = [(0x0100, 448), (0xFFFE, 16)];

/// Every key of the schema with its largest length, and the others.
fn worst_case() -> Vec<(u16, usize)> {
    let schema = (0..=u8::MAX).filter_map(|k| SectionId::from_key(k).map(|id| (u16::from(k), id.max_len())));
    schema.chain(OTHERS).collect()
}

/// A small xorshift: the same order of saves each run.
fn next(x: &mut u32) -> u32 {
    *x ^= *x << 13;
    *x ^= *x >> 17;
    *x ^= *x << 5;
    *x
}

#[test]
fn the_worst_case_fits_and_keeps_working() {
    let all = worst_case();
    assert_eq!(all.len(), 66 + OTHERS.len(), "the schema's keys");
    let live: usize = all.iter().map(|(_, n)| n).sum();
    println!("worst case: {} keys, {live} bytes of values", all.len());
    let mut f = MockFlash::new();
    let (mut store, _) = open(&mut f);
    for (k, n) in &all {
        block_on(store.store(*k, &sized(*k, 0, *n))).unwrap_or_else(|e| panic!("key {k:#x}: {e:?}"));
    }
    // Saves at the worst case, in a random order: a profile, a macros
    // section, the globals, as a user edits them.
    let mut x = 0x2026_1110u32;
    for g in 1..3000u32 {
        let (k, n) = all[next(&mut x) as usize % all.len()];
        block_on(store.store(k, &sized(k, g, n))).unwrap_or_else(|e| panic!("save {g} of key {k:#x}: {e:?}"));
    }
    for (k, n) in &all {
        assert_eq!(load(&mut store, *k).map(|v| v.len()), Some(*n), "key {k:#x}");
    }
    // The room that is left: more 1 KB values until the map is full.
    let mut more = 0u16;
    loop {
        let k = 0x1000 + more;
        match block_on(store.store(k, &sized(k, 0, 1024))) {
            Ok(()) => more += 1,
            Err(Error::Full) => break,
            Err(e) => panic!("{e:?}"),
        }
    }
    println!("room left at the worst case: {more} values of 1 KB");
    assert!(more >= 8, "only {more} KB of room left");
}

/// The storage use (2026-11-10): it counts the newest records, and a
/// save of a value up to `largest` never fails with `Full`, in any state
/// that random saves and removals reach.
#[test]
fn a_value_up_to_largest_always_fits() {
    let mut f = MockFlash::new();
    let (mut store, _) = open(&mut f);
    assert_eq!(store.usage().map(|u| (u.used, u.largest)), Some((0, 1024)));
    let mut x = 0x5701_u32;
    let mut lens = std::collections::BTreeMap::new();
    let (mut fits, mut full) = (0, 0);
    for g in 0..6000u32 {
        let r = next(&mut x);
        let k = (r % 78) as u16;
        if r.is_multiple_of(13) {
            block_on(store.remove(k)).unwrap();
            lens.remove(&k);
            continue;
        }
        let n = 400 + (next(&mut x) % 625) as usize;
        let u = store.usage().unwrap();
        let want: u32 = lens.values().map(|&n: &usize| (n + padii_store::RECORD_OVERHEAD) as u32).sum();
        assert_eq!(u.used, want, "save {g}");
        match block_on(store.store(k, &sized(k, g, n))) {
            Ok(()) => {
                lens.insert(k, n);
                fits += 1;
            }
            Err(Error::Full) => {
                assert!(n > usize::from(u.largest), "save {g}: {n} bytes failed, largest {}", u.largest);
                full += 1;
                // Room again: remove this key and the biggest one.
                let _ = block_on(store.remove(k));
                lens.remove(&k);
                if let Some((&big, _)) = lens.iter().max_by_key(|(_, n)| **n) {
                    block_on(store.remove(big)).unwrap();
                    lens.remove(&big);
                }
            }
            Err(e) => panic!("{e:?}"),
        }
    }
    println!("{fits} saves, {full} full");
    assert!(full > 0, "the test never filled the map");
}

/// The use at the worst case of the schema, and when 1 KB values fill an
/// empty map.
#[test]
fn the_use_at_the_worst_case_and_at_full() {
    let mut f = MockFlash::new();
    let (mut store, _) = open(&mut f);
    for (k, n) in worst_case() {
        block_on(store.store(k, &sized(k, 0, n))).unwrap();
    }
    let u = store.usage().unwrap();
    println!("worst case: {u:?}");
    assert_eq!(u.capacity, 14 * 4094);
    assert_eq!(u.largest, 1024);
    let mut f = MockFlash::new();
    let (mut store, _) = open(&mut f);
    let mut k = 0;
    while block_on(store.store(k, &sized(k, 0, 1024))).is_ok() {
        k += 1;
    }
    block_on(store.remove(k)).unwrap();
    let u = store.usage().unwrap();
    println!("full of 1 KB values ({k}): {u:?}");
    assert!(u.largest < 1024);
    // The use after a reopen: the open finds the same lengths.
    let _ = store.into_flash();
    let (store, _) = open(&mut f);
    assert_eq!(store.usage(), Some(u));
}
