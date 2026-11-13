//! The stored keys (configuration §7.2): a load of a key without a value
//! reads no flash, the set follows the saves, removals and formats, and
//! a load of a stored key reads only its record after the first load.
//! Also the cost of the channel's boot index on a store like the S16's
//! after the power-cut test (round 17).

mod common;

use common::*;
use padii_store::{CACHED_KEYS, KNOWN_KEYS, MAX_VALUE, RP2040_REGION, SECTOR};
use sequential_storage::cache::Cache;
use sequential_storage::cache::key_pointers::ArrayKeyPointers;
use sequential_storage::cache::page_pointers::ArrayPagePointers;
use sequential_storage::cache::page_states::ArrayPageStates;
use sequential_storage::map::{MapConfig, MapStorage};

/// Reads of a load.
fn reads_of(store: &mut Mock<'_>, key: u16) -> (Option<Vec<u8>>, u64) {
    let r0 = store.flash().reads;
    let v = load(store, key);
    (v, store.flash().reads - r0)
}

#[test]
fn a_missing_key_reads_no_flash() {
    let mut f = MockFlash::new();
    {
        let (mut store, _) = open(&mut f);
        for s in 0..500u32 {
            block_on(store.store(2, &sized(2, s, 150))).unwrap();
        }
        block_on(store.store(0x10, &value(0x10, 1))).unwrap();
    }
    let (mut store, _) = open(&mut f);
    assert_eq!(store.keys(), Some(&[2u16, 0x10][..]));
    for key in [0u16, 1, 3, 0x11, 0x2F, 0x3F, 0xFFFE] {
        assert_eq!(reads_of(&mut store, key), (None, 0), "key {key:#x}");
    }
    // A stored key reads its record only (the header, then the data): the
    // open found where it is.
    let (v, reads) = reads_of(&mut store, 0x10);
    assert_eq!(v, Some(value(0x10, 1)));
    assert!(reads <= 2, "{reads} reads for a cached key");
    let (v, reads) = reads_of(&mut store, 2);
    assert_eq!(v, Some(sized(2, 499, 150)));
    assert!(reads <= 2, "{reads} reads for the newest record");
}

#[test]
fn the_set_follows_saves_removals_and_formats() {
    let mut f = MockFlash::new();
    let (mut store, _) = open(&mut f);
    assert_eq!(store.keys(), Some(&[][..]));
    for key in [5u16, 1, 0xFFFE, 3] {
        block_on(store.store(key, &value(key, 1))).unwrap();
    }
    assert_eq!(store.keys(), Some(&[1u16, 3, 5, 0xFFFE][..]));
    block_on(store.store(3, &value(3, 2))).unwrap();
    block_on(store.remove(5)).unwrap();
    block_on(store.remove(7)).unwrap();
    assert_eq!(store.keys(), Some(&[1u16, 3, 0xFFFE][..]));
    assert_eq!(reads_of(&mut store, 5), (None, 0));
    assert_eq!(load(&mut store, 3), Some(value(3, 2)));

    // A reopen builds the same set from the flash.
    let (mut store, _) = open(&mut f);
    assert_eq!(store.keys(), Some(&[1u16, 3, 0xFFFE][..]));
    assert_eq!(load(&mut store, 0xFFFE), Some(value(0xFFFE, 1)));

    block_on(store.format()).unwrap();
    assert_eq!(store.keys(), Some(&[][..]));
    assert_eq!(reads_of(&mut store, 1), (None, 0));
    block_on(store.store(1, b"again")).unwrap();
    assert_eq!(store.keys(), Some(&[1u16][..]));
}

/// More keys than the set holds: the set is not complete, and a key that
/// it does not hold is found by a scan, as without the set. A format
/// makes it complete again.
#[test]
fn more_keys_than_the_set_holds() {
    let mut f = MockFlash::new();
    let (mut store, _) = open(&mut f);
    let n = KNOWN_KEYS as u16 + 6;
    for key in 0..n {
        block_on(store.store(key, &sized(key, 1, 40))).unwrap();
    }
    assert_eq!(store.keys(), None);
    for key in 0..n {
        assert_eq!(load(&mut store, key), Some(sized(key, 1, 40)), "key {key}");
    }
    assert_eq!(load(&mut store, n), None);
    let (mut store, _) = open(&mut f);
    assert_eq!(store.keys(), None);
    for key in 0..n {
        assert_eq!(load(&mut store, key), Some(sized(key, 1, 40)), "key {key}");
    }
    block_on(store.format()).unwrap();
    assert_eq!(store.keys(), Some(&[][..]));
}

/// A save that fails stays in the set (it may have left a value) until
/// a load finds nothing, or until the next open's scan.
#[test]
fn a_failed_save_leaves_the_key_until_a_load() {
    let mut f = MockFlash::new();
    {
        let (mut store, _) = open(&mut f);
        let at = store.flash().steps;
        store.flash().cut_at = Some((at, Cut::Before));
        assert!(block_on(store.store(4, b"lost")).is_err());
        assert_eq!(store.keys(), Some(&[4u16][..]));
        // The flash works again (a driver error, not a power cut).
        store.flash().cut_at = None;
        store.flash().dead = false;
        assert_eq!(load(&mut store, 4), None);
        assert_eq!(store.keys(), Some(&[][..]));
        let at = store.flash().steps;
        store.flash().cut_at = Some((at, Cut::Before));
        assert!(block_on(store.store(4, b"lost")).is_err());
    }
    let mut f = f.power_on();
    let (store, _) = open(&mut f);
    // The open's scan finds no record of it.
    assert_eq!(store.keys(), Some(&[][..]));
}

// The old store's cache: 24 keys (round 16b and before).
type OldCache = Cache<ArrayPageStates<15>, ArrayPagePointers<15>, ArrayKeyPointers<u16, 24>, u16>;

/// The S16 after the power-cut test: the model, ~1700 saves of the
/// globals, slot 0's name and content and one more slot. Then the boot:
/// `config::boot` (3 loads), and the channel's index (the content and
/// the name of 16 slots, then 16 LED presets: 48 loads, round 16b).
/// Counts the reads with round 16b's store (no set, 24 cached keys) and
/// with this one. The sizes are near the S16's records.
#[test]
fn the_boot_index_on_a_worn_store() {
    let mut f = MockFlash::new();
    {
        let (mut store, _) = open(&mut f);
        block_on(store.store(0x01, &sized(1, 1, 24))).unwrap();
        for (key, len) in [(0x10u16, 600), (0x20, 24), (0x13, 600), (0x23, 24)] {
            block_on(store.store(key, &sized(key, 1, len))).unwrap();
        }
        for s in 0..1700u32 {
            block_on(store.store(0x02, &sized(2, s, 180))).unwrap();
        }
    }
    let boot: Vec<u16> =
        [0x02u16, 0x20, 0x10].into_iter().chain((0..16).flat_map(|n| [0x10 + n, 0x20 + n])).chain(0x30..0x40).collect();
    assert_eq!(boot.len(), 3 + 48);
    let revert = [0x02u16, 0x20, 0x10];

    // Round 16b: the map alone (no set, 24 cached keys).
    let mut old = f.power_on();
    old.reads = 0;
    let mut map = MapStorage::<u16, _, OldCache>::new(
        &mut old,
        MapConfig::try_new(RP2040_REGION.start + SECTOR..RP2040_REGION.end).unwrap(),
        Cache::new(ArrayPageStates::new(), ArrayPagePointers::new(), ArrayKeyPointers::new()),
    );
    let mut buf = [0u8; MAX_VALUE + 64];
    for key in &boot {
        block_on(map.fetch_item::<&[u8]>(&mut buf, key)).unwrap();
    }
    let old_boot = map.flash().reads;
    for key in &revert {
        block_on(map.fetch_item::<&[u8]>(&mut buf, key)).unwrap();
    }
    let old_revert = map.flash().reads - old_boot;
    let old_missing = {
        let r0 = map.flash().reads;
        block_on(map.fetch_item::<&[u8]>(&mut buf, &0x15)).unwrap();
        map.flash().reads - r0
    };

    // Now.
    let mut new = f.power_on();
    new.reads = 0;
    let (mut store, _) = open(&mut new);
    let open_reads = store.flash().reads;
    for &key in &boot {
        load(&mut store, key);
    }
    let new_boot = store.flash().reads - open_reads;
    let r0 = store.flash().reads;
    for &key in &revert {
        load(&mut store, key);
    }
    let new_revert = store.flash().reads - r0;
    println!(
        "worn store (1700 saves of the globals): one load of a missing key {old_missing} reads before, 0 now; \
         boot (3 + 48 loads) {old_boot} reads before; now the open {open_reads} + the loads {new_boot}; \
         revert (3 loads) {old_revert} reads before, {new_revert} now"
    );
    assert_eq!(store.keys(), Some(&[0x01u16, 0x02, 0x10, 0x13, 0x20, 0x23][..]));
    // After the open, each stored key is one record read (a header, then
    // the data), each missing key none.
    let stored = boot.iter().filter(|k| [0x02, 0x10, 0x13, 0x20, 0x23].contains(*k)).count() as u64;
    assert!(new_boot <= 2 * stored, "{new_boot} reads for the boot's loads");
    assert!(new_revert <= 2 * 3, "{new_revert} reads for a revert");
    // The open reads the map once to find the keys, then scans for each
    // stored key: less than one scan per key.
    assert!(open_reads < old_missing * 7, "{open_reads} reads at the open");
    const _: () = assert!(CACHED_KEYS >= 68);
}
