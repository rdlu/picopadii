//! Power cuts during a save (M2 exit test 3, the host half).
//!
//! A history is a list of saves (a key and a value length). Before each
//! save of the history, the same save runs again on a copy of the flash,
//! once for each of its steps (each write and each sector erase) and each
//! kind of cut ([`Cut`]). After each cut: power on, open, and
//!
//! - the open finds our map (`Valid`): a cut never formats the region,
//! - the open finds the stored keys: every key with a value is in its set
//!   (a key outside the set loads as none with no flash read),
//! - when the open repairs the map (it writes), a cut at each step of
//!   that repair leaves all of the above true at the next open,
//! - the saved key reads back its old value or its new one, exactly,
//! - every other key reads back its value,
//! - a save after the cut works and reads back.
//!
//! Each history runs until the region has wrapped at least twice. It also
//! counts the steps, the erases and the bytes of each save: the worst case
//! of erases is the input pause (design §9.4).

mod common;

use std::collections::BTreeMap;

use common::*;
use padii_store::{Error, MAX_VALUE, Opened, RP2040_REGION, SECTOR};
use sequential_storage::cache::Cache;
use sequential_storage::map::{MapConfig, MapStorage};

/// The model: each key's value.
type Values = BTreeMap<u16, Vec<u8>>;

/// The stored keys that the open found hold every key that the map has:
/// a map with no cache, over a copy of the flash, loads each key in
/// `0..keys`. Call it right after the open, before a load changes the
/// set. Returns the keys in the set that have no value (a save the cut
/// stopped before its record).
fn check_keys(store: &mut Mock<'_>, keys: u16, at: &str) -> usize {
    let set = store.keys().unwrap_or_else(|| panic!("{at}: the open did not find the keys")).to_vec();
    let mut copy = (**store.flash()).clone();
    copy.cut_at = None;
    copy.dead = false;
    let mut map = MapStorage::<u16, _, _>::new(
        copy,
        MapConfig::try_new(RP2040_REGION.start + SECTOR..RP2040_REGION.end).unwrap(),
        Cache::new_uncached(),
    );
    let mut buf = [0u8; MAX_VALUE + 64];
    let mut extra = 0;
    for key in 0..keys {
        let has = block_on(map.fetch_item::<&[u8]>(&mut buf, &key)).unwrap_or_else(|e| panic!("{at}: {e:?}")).is_some();
        assert!(!has || set.contains(&key), "{at}: key {key} has a value but is not in the set {set:?}");
        extra += usize::from(!has && set.contains(&key));
    }
    extra
}

fn check_all(store: &mut Mock<'_>, values: &Values, skip: Option<u16>) {
    for (&key, want) in values {
        if Some(key) != skip {
            assert_eq!(load(store, key).as_ref(), Some(want), "key {key}");
        }
    }
}

#[derive(Default, Debug)]
struct Cost {
    saves: u32,
    cuts: u64,
    /// Cuts in the repair that the open after a cut runs.
    open_cuts: u64,
    read_old: u64,
    read_new: u64,
    worst_steps: usize,
    worst_erases: u64,
    worst_bytes: u64,
    /// Saves by their erases: none, one, two, three, four or more.
    by_erases: [u32; 5],
    wraps: u64,
}

/// Runs `plan` with a cut at every step of every save.
fn history(name: &str, plan: &[(u16, usize)]) -> Cost {
    let mut base = MockFlash::new();
    assert_eq!(open(&mut base).1, Opened::FormattedForeign);
    let mut values = Values::new();
    let mut generation = BTreeMap::<u16, u32>::new();
    let mut cost = Cost::default();

    for (save, &(key, len)) in plan.iter().enumerate() {
        let g = generation.entry(key).or_default();
        *g += 1;
        let bytes = sized(key, *g, len);
        let old = values.get(&key).cloned();

        // The save without a cut: its cost.
        let mut after = base.power_on();
        let (steps, erases, written) = {
            let (mut store, opened) = open(&mut after);
            assert_eq!(opened, Opened::Valid);
            let (s0, e0, b0) = (store.flash().steps, store.flash().total_erases(), store.flash().bytes_written);
            block_on(store.store(key, &bytes)).unwrap_or_else(|e| panic!("{name}: save {save}: {e:?}"));
            let f = store.flash();
            (f.steps - s0, f.total_erases() - e0, f.bytes_written - b0)
        };
        cost.saves += 1;
        cost.worst_steps = cost.worst_steps.max(steps);
        cost.worst_erases = cost.worst_erases.max(erases);
        cost.worst_bytes = cost.worst_bytes.max(written);
        cost.by_erases[(erases as usize).min(4)] += 1;

        // The same save, cut at each step.
        for step in 0..steps {
            for cut in CUTS {
                cost.cuts += 1;
                let at = format!("{name}: save {save} (key {key}), step {step} of {steps}, {cut:?}");
                let mut f = base.power_on();
                {
                    let (mut store, _) = open(&mut f);
                    let n = store.flash().steps + step;
                    store.flash().cut_at = Some((n, cut));
                    assert!(block_on(store.store(key, &bytes)).is_err(), "{at}: the cut did not happen");
                }
                let mut f = f.power_on();
                // The open repairs the map when the cut left a page half
                // erased (it writes): cut that too, at each of its steps.
                let open_steps = {
                    let mut g = f.power_on();
                    let s0 = g.steps;
                    open(&mut g);
                    g.steps - s0
                };
                for s in 0..open_steps {
                    for cut in CUTS {
                        cost.open_cuts += 1;
                        let at = format!("{at}, the open cut at step {s} {cut:?}");
                        let mut g = f.power_on();
                        g.cut_at = Some((g.steps + s, cut));
                        open(&mut g);
                        assert!(g.dead, "{at}: the cut did not happen");
                        let mut g = g.power_on();
                        let (mut store, opened) = open(&mut g);
                        assert_eq!(opened, Opened::Valid, "{at}: formatted");
                        check_keys(&mut store, 38, &at);
                        assert!(which(&load(&mut store, key), &[old.clone(), Some(bytes.clone())]).is_some(), "{at}");
                        check_all(&mut store, &values, Some(key));
                    }
                }
                let (mut store, opened) = open(&mut f);
                assert_eq!(opened, Opened::Valid, "{at}: formatted");
                check_keys(&mut store, 38, &at);
                match which(&load(&mut store, key), &[old.clone(), Some(bytes.clone())]) {
                    Some(0) => cost.read_old += 1,
                    Some(_) => cost.read_new += 1,
                    None => panic!("{at}: the key is neither old nor new"),
                }
                check_all(&mut store, &values, Some(key));

                // The store works after the cut.
                let next = sized(key, *g + 1000, len);
                block_on(store.store(key, &next)).unwrap_or_else(|e| panic!("{at}: the next save: {e:?}"));
                assert_eq!(load(&mut store, key), Some(next), "{at}");
                check_all(&mut store, &values, Some(key));
            }
        }

        base = after;
        values.insert(key, bytes);
    }

    // The map sectors (the header sector is erased only by a format).
    cost.wraps = base.erases[1..].iter().min().copied().unwrap_or(0);
    println!("{name}: {cost:?}; erases per sector {:?}", base.erases);
    assert!(cost.wraps >= 2, "{name}: the history must wrap the region twice");
    cost
}

/// Seven keys saved in turn, 40 bytes to 1 KB each (the value length
/// changes with each save).
#[test]
fn cuts_with_keys_saved_in_turn() {
    let plan: Vec<_> = (0..300u32).map(|s| ((s % 7) as u16, 40 + (s as usize * 389) % 985)).collect();
    let cost = history("in turn", &plan);
    assert!(cost.worst_erases <= 1);
}

/// The config of M2: the globals and 16 profiles of 1 KB saved once,
/// then one profile and the globals saved again and again. The cold
/// profiles are copied forward at each collection.
#[test]
fn cuts_with_cold_profiles_copied_forward() {
    let mut plan: Vec<_> = (0..17u16).map(|k| (k, if k == 0 { 200 } else { 1024 })).collect();
    plan.extend((0..150).map(|s| if s % 3 == 0 { (0, 200) } else { (5, 1024) }));
    let cost = history("cold profiles", &plan);
    assert!(cost.worst_erases <= 4, "the worst case of the docs (configuration §7.2)");
}

/// 38 KB of live values (38 keys of 1 KB) in the 60 KB map, saved in
/// turn: nearly every collection copies records forward.
#[test]
fn cuts_with_a_nearly_full_region() {
    let mut plan: Vec<_> = (0..38u16).map(|k| (k, 1024)).collect();
    plan.extend((0..30).map(|s| ((s * 7 % 38) as u16, 1024)));
    let cost = history("nearly full", &plan);
    assert!(cost.worst_erases <= 4, "the worst case of the docs (configuration §7.2)");
}

/// A random history (a fixed seed) of saves and removals, with cuts
/// during the saves and during the repair that the next load or save runs: the
/// values stay old or new, and the region is never formatted.
#[test]
fn cuts_in_a_random_history() {
    const KEYS: u16 = 7;
    const ROUNDS: u32 = 3000;
    let mut rng = 0x2545_F491_4F6C_DD1Du64;
    let mut next = move |n: u64| {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng % n
    };
    let mut flash = MockFlash::new();
    open(&mut flash);
    // Per key: the values it may read as (after a cut, two).
    let mut may: Vec<Vec<Option<Vec<u8>>>> = vec![vec![None]; KEYS as usize];
    let mut generation = 0u32;
    let (mut cuts, mut load_cuts, mut open_cuts, mut extra_keys) = (0, 0, 0, 0);
    let mut cut_last = false;

    for round in 0..ROUNDS {
        // Power on and open, maybe cut: after a cut, the open's scan of
        // the keys (or a load) repairs the map, so it may write.
        flash = flash.power_on();
        if cut_last && next(2) == 0 {
            flash.cut_at = Some((flash.steps + next(4) as usize, CUTS[next(4) as usize]));
        }
        let (mut store, opened) = open(&mut flash);
        assert_eq!(opened, Opened::Valid, "round {round}: formatted");
        if store.flash().dead {
            open_cuts += 1;
            continue;
        }
        extra_keys += check_keys(&mut store, KEYS, &format!("round {round}"));
        let mut got = Vec::new();
        for key in 0..KEYS {
            let mut buf = [0u8; padii_store::MAX_VALUE];
            match block_on(store.load(key, &mut buf)) {
                Ok(n) => got.push(n.map(|n| buf[..n].to_vec())),
                Err(e) => {
                    assert_eq!(e, Error::Flash, "round {round}");
                    break;
                }
            }
        }
        if store.flash().dead {
            load_cuts += 1;
            continue;
        }
        store.flash().cut_at = None;
        for (key, got) in got.iter().enumerate() {
            let i = which(got, &may[key]).unwrap_or_else(|| panic!("round {round}: key {key} is none of its values"));
            may[key] = vec![may[key][i].clone()];
        }

        let key = next(KEYS as u64) as u16;
        let new = if next(8) == 0 {
            None
        } else {
            generation += 1;
            Some(value(key, generation))
        };
        // After a cut, the next save often is cut too: in the repair.
        if next(if cut_last { 2 } else { 3 }) == 0 {
            let at = store.flash().steps + next(6) as usize;
            store.flash().cut_at = Some((at, CUTS[next(4) as usize]));
        }
        let r = match &new {
            Some(v) => block_on(store.store(key, v)),
            None => block_on(store.remove(key)),
        };
        cut_last = store.flash().dead;
        if cut_last {
            cuts += 1;
            may[key as usize].push(new);
        } else {
            r.expect("an uncut save");
            may[key as usize] = vec![new];
        }
    }
    println!(
        "random: {ROUNDS} rounds, {cuts} cuts in a save or a removal, {open_cuts} in an open, {load_cuts} in a load; \
         {extra_keys} times a key in the set had no value"
    );
    assert!(cuts > ROUNDS / 8);
}

/// A cut at every step of a format: the next open finds the old map
/// whole (a cut that left the header sector as it was), or an empty map; then
/// the map works.
#[test]
fn cuts_during_the_format() {
    let mut base = MockFlash::new();
    {
        let (mut store, _) = open(&mut base);
        for key in 0..7 {
            block_on(store.store(key, &value(key, 1))).unwrap();
        }
    }
    let steps = {
        let mut f = base.power_on();
        let (mut store, _) = open(&mut f);
        let s0 = store.flash().steps;
        block_on(store.format()).unwrap();
        store.flash().steps - s0
    };
    for step in 0..steps {
        for cut in CUTS {
            let mut f = base.power_on();
            {
                let (mut store, _) = open(&mut f);
                let at = store.flash().steps + step;
                store.flash().cut_at = Some((at, cut));
                assert!(block_on(store.format()).is_err());
            }
            let mut f = f.power_on();
            let (mut store, _) = open(&mut f);
            let whole = step == 0 && cut == Cut::Before;
            for key in 0..7 {
                let want = if whole { Some(value(key, 1)) } else { None };
                assert_eq!(load(&mut store, key), want, "step {step}, {cut:?}, key {key}");
            }
            block_on(store.store(3, &value(3, 9))).unwrap();
            assert_eq!(load(&mut store, 3), Some(value(3, 9)));
        }
    }
}
