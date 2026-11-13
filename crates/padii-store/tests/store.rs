//! The store without power cuts: the API, the region, wear, a full
//! region, corruption, and foreign data in the region (the GP2040-CE
//! config).

mod common;

use common::*;
use padii_store::{Error, LAYOUT_VERSION, MAX_VALUE, Opened, PAGES, REGION_LEN, RP2040_REGION, SECTOR, Store};

#[test]
fn a_blank_region_is_formatted_and_loads_nothing() {
    let mut f = MockFlash::new();
    let (mut store, opened) = open(&mut f);
    assert_eq!(opened, Opened::FormattedForeign);
    assert_eq!(load(&mut store, 0), None);
    // The format is kept: the next open finds it.
    let (_, opened) = open(&mut f);
    assert_eq!(opened, Opened::Valid);
}

#[test]
fn store_load_remove() {
    let mut f = MockFlash::new();
    let (mut store, _) = open(&mut f);
    block_on(store.store(1, b"one")).unwrap();
    block_on(store.store(2, &[7; MAX_VALUE])).unwrap();
    block_on(store.store(3, b"")).unwrap();
    block_on(store.store(1, b"uno")).unwrap();
    assert_eq!(load(&mut store, 1).as_deref(), Some(&b"uno"[..]));
    assert_eq!(load(&mut store, 2), Some(vec![7; MAX_VALUE]));
    assert_eq!(load(&mut store, 3), Some(vec![]));
    block_on(store.remove(1)).unwrap();
    assert_eq!(load(&mut store, 1), None);
    assert_eq!(load(&mut store, 2), Some(vec![7; MAX_VALUE]));
    // Removing a key that has no value is fine.
    block_on(store.remove(9)).unwrap();
    let (mut store, opened) = open(&mut f);
    assert_eq!(opened, Opened::Valid);
    assert_eq!(load(&mut store, 1), None);
    assert_eq!(load(&mut store, 2), Some(vec![7; MAX_VALUE]));
}

#[test]
fn the_errors() {
    let mut f = MockFlash::new();
    let (mut store, _) = open(&mut f);
    assert_eq!(block_on(store.store(1, &[0; MAX_VALUE + 1])), Err(Error::TooBig));
    block_on(store.store(1, b"too long")).unwrap();
    let mut small = [0u8; 4];
    assert_eq!(block_on(store.load(1, &mut small)), Err(Error::BufferTooSmall(8)));

    let r = block_on(Store::open(&mut f, RP2040_REGION.start..RP2040_REGION.end - SECTOR));
    assert_eq!(r.err(), Some(Error::Region));
}

#[test]
fn the_region() {
    assert_eq!(RP2040_REGION, 0x1F_0000..0x20_0000);
    assert_eq!(REGION_LEN, 64 * 1024);
    // One header sector, 15 map pages.
    assert_eq!(PAGES, 15);
    // An RP2350 build with 4 MB of flash.
    assert_eq!(padii_store::region(4 * 1024 * 1024), 0x3F_0000..0x40_0000);
    // The store never leaves its range: the mock panics outside it, and
    // the tests here and in power_cut.rs all run on it.
}

/// Many saves: the pages are used in turn, so the erases spread evenly,
/// and the region never fills with old records.
#[test]
fn wear_over_many_saves() {
    let mut f = MockFlash::new();
    let (mut store, _) = open(&mut f);
    const SAVES: u32 = 20_000;
    for s in 0..SAVES {
        let key = (s % 17) as u16;
        let len = if key == 0 { 200 } else { 1024 };
        block_on(store.store(key, &sized(key, s, len))).unwrap();
    }
    for key in 0..17u16 {
        let last = (0..SAVES).rev().find(|s| s % 17 == key as u32).unwrap();
        let len = if key == 0 { 200 } else { 1024 };
        assert_eq!(load(&mut store, key), Some(sized(key, last, len)), "key {key}");
    }
    // The map sectors; the header sector is erased once, by the format.
    assert_eq!(f.erases[0], 1);
    let map = &f.erases[1..];
    let (min, max) = (*map.iter().min().unwrap(), *map.iter().max().unwrap());
    let per_save = f.total_erases() as f64 / SAVES as f64;
    println!(
        "wear: {SAVES} saves of ~1 KB, {} erases ({per_save:.3} per save), per sector {min}..={max}; \
         at 100 000 erases per sector: {:.0} saves",
        f.total_erases(),
        100_000.0 * 15.0 / per_save
    );
    assert!(max - min <= 1, "uneven wear: {map:?}");
    // About one sector per four 1 KB records, plus the copies.
    assert!(per_save < 0.5, "{per_save} erases per save");
}

/// Live values that do not fit: the save fails with `Full` and changes
/// nothing; after removals, saves work again (the old records are
/// collected).
#[test]
fn a_full_region() {
    let mut f = MockFlash::new();
    let (mut store, _) = open(&mut f);
    let mut stored = 0u16;
    loop {
        match block_on(store.store(stored, &sized(stored, 1, 1024))) {
            Ok(()) => stored += 1,
            Err(Error::Full) => break,
            Err(e) => panic!("{e:?}"),
        }
        assert!(stored < 64, "never full");
    }
    println!("full: {stored} values of 1 KB fit in the 60 KB map");
    // The map keeps one page free for the collection, and each page has
    // its markers and the record headers: 14 pages of three 1 KB values.
    assert!(stored >= 40, "only {stored} values of 1 KB fit");
    for key in 0..stored {
        assert_eq!(load(&mut store, key), Some(sized(key, 1, 1024)));
    }
    // The failed save changed nothing: it fails again the same way.
    assert_eq!(block_on(store.store(stored, &sized(stored, 1, 1024))), Err(Error::Full));
    assert_eq!(load(&mut store, stored), None);
    for key in 0..stored / 2 {
        block_on(store.remove(key)).unwrap();
    }
    // Room again, and the region stays usable over many saves.
    for s in 0..500u32 {
        let key = stored + (s % 8) as u16;
        block_on(store.store(key, &sized(key, s, 1024))).unwrap();
    }
    for key in stored / 2..stored {
        assert_eq!(load(&mut store, key), Some(sized(key, 1, 1024)));
    }
}

/// The bytes of the record that a save wrote: the range that changed.
fn written(before: &[u8], after: &[u8]) -> std::ops::Range<usize> {
    let start = before.iter().zip(after).position(|(a, b)| a != b).unwrap();
    let end = before.len() - before.iter().rev().zip(after.iter().rev()).position(|(a, b)| a != b).unwrap();
    start..end
}

/// A flipped bit in a record: its CRC fails, and the key reads as an
/// older value or none, never the damaged bytes. The other keys stay.
#[test]
fn a_corrupted_record_is_never_read() {
    for (target, flip_at) in [(1u16, 0.5), (1, 0.05), (2, 0.9)] {
        let mut f = MockFlash::new();
        let (mut store, _) = open(&mut f);
        for key in 0..4u16 {
            block_on(store.store(key, &value(key, 1))).unwrap();
        }
        let before = store.flash().data.clone();
        block_on(store.store(target, &value(target, 2))).unwrap();
        let r = written(&before, &store.flash().data);
        let at = r.start + ((r.len() as f64 * flip_at) as usize).min(r.len() - 1);
        store.flash().data[at] ^= 0x10;

        let mut f = f.power_on();
        let (mut store, opened) = open(&mut f);
        assert_eq!(opened, Opened::Valid);
        let got = load(&mut store, target);
        assert!(
            which(&got, &[Some(value(target, 1)), None]).is_some(),
            "key {target}, flip at {flip_at}: read the damaged record"
        );
        for key in (0..4u16).filter(|&k| k != target) {
            assert_eq!(load(&mut store, key), Some(value(key, 1)));
        }
        block_on(store.store(target, &value(target, 3))).unwrap();
        assert_eq!(load(&mut store, target), Some(value(target, 3)));
    }
}

/// A whole page of noise in a working map (a page that went bad): no key
/// reads garbage; the keys of other pages stay; the map works on.
#[test]
fn a_page_of_noise() {
    for page in [1usize, 2, 6] {
        let mut f = MockFlash::new();
        let (mut store, _) = open(&mut f);
        for s in 0..40u32 {
            let key = (s % 6) as u16;
            block_on(store.store(key, &value(key, s))).unwrap();
        }
        let mut seed = 0x1234_5678u32 ^ page as u32;
        for b in &mut f.data[page * SECTOR as usize..(page + 1) * SECTOR as usize] {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *b = (seed >> 24) as u8;
        }
        let mut f = f.power_on();
        let (mut store, opened) = open(&mut f);
        assert_eq!(opened, Opened::Valid);
        let mut kept = 0;
        for key in 0..6u16 {
            let got = load(&mut store, key);
            // Its value of some save, or none: never noise.
            let ok = got.is_none() || (0..40).any(|s| got == Some(value(key, s)));
            assert!(ok, "page {page}: key {key} read noise");
            kept += usize::from(got.is_some());
        }
        println!("noise in map page {page}: {kept} of 6 keys read a value");
        block_on(store.store(2, &value(2, 99))).unwrap();
        assert_eq!(load(&mut store, 2), Some(value(2, 99)));
    }
}

/// A GP2040-CE config, as a 2 MB board has it after a UF2 of the new
/// firmware: the 32 KB at 0x101F8000 end with the footer (size, CRC,
/// magic 0xD2F1E365) and hold the protobuf before it. The open does not
/// take it for a map: it formats, and every key loads as none.
#[test]
fn the_gp2040_config_is_formatted() {
    for below in [None, Some(0x00u8), Some(0xA7)] {
        let mut f = MockFlash::new();
        let config = (padii_store::GP2040_CONFIG.start - RP2040_REGION.start) as usize;
        // Below the config: blank, zeros or old code.
        if let Some(b) = below {
            let mut x = b as u32;
            for byte in &mut f.data[..config] {
                x = x.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
                *byte = if b == 0 { 0 } else { (x >> 24) as u8 };
            }
        }
        // A protobuf-like body: field tags, varints, strings.
        let mut body = Vec::new();
        for field in 1..300u32 {
            body.push(((field % 15) << 3 | 2) as u8);
            let s = format!("gp2040 field {field}");
            body.push(s.len() as u8);
            body.extend_from_slice(s.as_bytes());
            body.push(((field % 15) << 3) as u8);
            body.extend_from_slice(&[0x96, 0x01]);
        }
        let region = &mut f.data[config..];
        region[..body.len()].copy_from_slice(&body);
        let end = region.len();
        region[end - 12..end - 8].copy_from_slice(&(body.len() as u32).to_le_bytes());
        region[end - 8..end - 4].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        region[end - 4..].copy_from_slice(&0xD2F1_E365u32.to_le_bytes());

        let (mut store, opened) = open(&mut f);
        assert_ne!(opened, Opened::Valid, "below {below:?}: the GP2040-CE config read as a map");
        for key in 0..64u16 {
            assert_eq!(load(&mut store, key), None, "below {below:?}");
        }
        block_on(store.store(1, b"ours")).unwrap();
        // Nothing of the old config is left.
        assert!(!f.data.windows(4).any(|w| w == 0xD2F1_E365u32.to_le_bytes()));
        assert!(!f.data.windows(12).any(|w| w == b"gp2040 field"));
        let (mut store, opened) = open(&mut f);
        assert_eq!(opened, Opened::Valid);
        assert_eq!(load(&mut store, 1).as_deref(), Some(&b"ours"[..]));
    }
}

/// A region of zeros (a different firmware's fill) is formatted too.
#[test]
fn a_region_of_zeros_is_formatted() {
    let mut f = MockFlash::new();
    f.data.fill(0);
    let (mut store, opened) = open(&mut f);
    assert_ne!(opened, Opened::Valid);
    assert_eq!(load(&mut store, 0), None);
}

/// A header of another layout version (a later firmware's map, then a
/// downgrade): the region is formatted, not read.
#[test]
fn another_layout_version_is_formatted() {
    let mut f = MockFlash::new();
    {
        let (mut store, _) = open(&mut f);
        block_on(store.store(1, b"theirs")).unwrap();
    }
    let v = LAYOUT_VERSION + 1;
    f.data[8..12].copy_from_slice(&v.to_le_bytes());
    f.data[12..16].copy_from_slice(&(!v).to_le_bytes());
    let (mut store, opened) = open(&mut f);
    assert_eq!(opened, Opened::FormattedOtherVersion(v));
    assert_eq!(load(&mut store, 1), None);
}

/// A bad header (a bit that rotted): the region is formatted. The header
/// is written once per format and never erased in between, so it is the
/// one place whose loss costs every value.
#[test]
fn a_bad_header_is_formatted() {
    let mut f = MockFlash::new();
    {
        let (mut store, _) = open(&mut f);
        block_on(store.store(1, b"lost")).unwrap();
    }
    f.data[3] ^= 0x04;
    let (mut store, opened) = open(&mut f);
    assert_eq!(opened, Opened::FormattedForeign);
    assert_eq!(load(&mut store, 1), None);
}
