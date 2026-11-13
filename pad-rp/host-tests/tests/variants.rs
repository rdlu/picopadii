//! The variants on the channel (2026-11-11, configuration §7.1.2): the
//! section `[0x72, id]` goes to the variants area at `Apply`, outside
//! `Save` and `Revert`; `ListVariants` lists the area; `SelectVariant`
//! picks the running profile's variant in RAM. The variant bytes are
//! padii-proto's golden fixture.
mod pad;

use pad::*;
use padii_config::crc::crc32;
use padii_proto::{ListVariants, SelectVariant};

fn fixture(name: &str) -> Vec<u8> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/padii-proto/tests/fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn ok(f: &[u8]) {
    assert!(matches!(reply(f), Reply::Done { .. }), "{:?}", reply(f));
}

fn list(pad: &mut Pad<'_>, t: u32, seq: &mut u16, first: u8) -> padii_proto::VariantList {
    *seq += 1;
    let f = pad.request(t, *seq, &Request::ListVariants(ListVariants { first }));
    match reply(&f) {
        Reply::ListVariants(l) => l,
        other => panic!("{other:?}"),
    }
}

/// A variant record with `name`, and its bytes.
fn variant(name: &str) -> Vec<u8> {
    let mut r = VariantRecord::new();
    r.name = WireText::new(name).unwrap();
    let mut buf = [0u8; 2048];
    let n = encode_variant(&r, &mut buf).unwrap();
    buf[..n].to_vec()
}

/// The active profile (slot 0) with a `variants` list.
fn profile_with(variants: &[u8]) -> Vec<u8> {
    let mut p = profile_rec(SocdCode::Neutral);
    p.variants = IdList::of(variants);
    record(&p)
}

/// A variant goes to the flash at `Apply`, with no `Save`: it is there
/// after a boot. `Revert` does not touch it, and an empty section
/// deletes it.
#[test]
fn a_variant_is_saved_at_apply() {
    let mut flash = MockFlash::new();
    let scorpion = fixture("variant-scorpion.cbor");
    let mut images = {
        let mut pad = Pad::boot(&mut flash);
        let t = pad.hello();
        let mut seq = 0;
        ok(&pad.transaction(t, &mut seq, &[(SectionRef::Variant(7), &scorpion)], false));
        assert_eq!(pad.flash.2.variants.get(7), Some(&scorpion[..]));
        let st = pad.status();
        assert_eq!(st.flags & status_flags::UNSAVED, 0, "a variant is not a config section");
        let u = st.variants.expect("the area's use");
        assert_eq!((u.count, u.capacity), (1, 30 * 4094));
        assert_eq!(pad.section(t, &mut seq, SectionRef::Variant(7)), scorpion);
        seq += 1;
        pad.done(t, seq, &Request::Revert(Revert {}));
        assert_eq!(pad.flash.2.variants.get(7), Some(&scorpion[..]));
        core::mem::take(&mut pad.flash.2)
    };
    // The RAM area stands for the flash: give it to the next boot.
    let mut pad = Pad::boot(&mut flash);
    core::mem::swap(&mut pad.flash.2, &mut images);
    let t = pad.hello();
    let mut seq = 0;
    let l = list(&mut pad, t, &mut seq, 0);
    let e: Vec<_> = l.entries.iter().map(|e| (e.id, e.len, e.hash)).collect();
    assert_eq!(e, [(7, scorpion.len() as u16, crc32(&scorpion))]);
    assert_eq!(l.next, None);
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Variant(7), &[])], false));
    assert_eq!(pad.flash.2.variants.get(7), None);
    assert!(list(&mut pad, t, &mut seq, 0).entries.is_empty());
    assert!(pad.section(t, &mut seq, SectionRef::Variant(7)).is_empty());
}

/// The pad stores the canonical encoding of a variant.
#[test]
fn the_pad_stores_the_canonical_bytes() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let bytes = variant("Sub-Zero");
    // The same map with an unknown field 9 (a newer host): the pad keeps
    // the fields it knows.
    let mut longer = bytes.clone();
    longer[0] += 1;
    longer.extend_from_slice(&[0x09, 0x01]);
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Variant(3), &longer)], false));
    assert_eq!(pad.flash.2.variants.get(3), Some(&bytes[..]));
}

/// The check of pass 1: a variant with no name fails with its path, and
/// nothing of the transaction is written.
#[test]
fn a_bad_variant_fails_the_whole_apply() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let good = variant("Kitana");
    let bad = variant("");
    let f = pad.transaction(t, &mut seq, &[(SectionRef::Variant(1), &good), (SectionRef::Variant(2), &bad)], false);
    let e = error_of(&f);
    assert_eq!(code(&e), Code::Invalid);
    assert_eq!(e.path.as_ref().and_then(|p| p.as_str()), Some("variant[2].name"));
    assert_eq!(pad.flash.2.variants.get(1), None);
    let f = pad.transaction(t, &mut seq, &[(SectionRef::Variant(1), &[0xFF, 0x00])], false);
    assert_eq!(code(&error_of(&f)), Code::BadRecord);
}

/// `ListVariants` gives 32 variants at most, and `next` for the rest.
#[test]
fn the_list_has_pages() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let bytes = variant("Jax");
    for id in 10..50 {
        pad.flash.2.variants.save(id, &bytes).unwrap();
    }
    let mut seq = 0;
    let l = list(&mut pad, t, &mut seq, 0);
    assert_eq!(l.entries.len(), 32);
    assert_eq!(l.entries.iter().next().map(|e| e.id), Some(10));
    assert_eq!(l.next, Some(42));
    assert_eq!(l.storage.map(|u| u.count), Some(40));
    let l = list(&mut pad, t, &mut seq, 42);
    let ids: Vec<u8> = l.entries.iter().map(|e| e.id).collect();
    assert_eq!(ids, (42..50).collect::<Vec<u8>>());
    assert_eq!(l.next, None);
}

/// The active variant: the profile's default, then the pick of
/// `SelectVariant` (in RAM). An ID out of the profile's list fails; a
/// new game slot drops the pick.
#[test]
fn select_picks_the_active_variant() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let scorpion = fixture("variant-scorpion.cbor");
    let sonya = variant("Sonya");
    assert_eq!(pad.status().variant, None, "no variants list");
    let p = profile_with(&[7, 9]);
    let parts: &[(SectionRef, &[u8])] =
        &[(SectionRef::Variant(7), &scorpion), (SectionRef::Variant(9), &sonya), (SectionRef::Profile(0), &p)];
    ok(&pad.transaction(t, &mut seq, parts, false));
    let st = pad.status();
    assert_eq!((st.variant, st.variant_hash), (Some(7), Some(crc32(&scorpion))));
    seq += 1;
    pad.done(t, seq, &Request::SelectVariant(SelectVariant { id: Some(9) }));
    let st = pad.status();
    assert_eq!((st.variant, st.variant_hash), (Some(9), Some(crc32(&sonya))));
    seq += 1;
    let e = pad.error(t, seq, &Request::SelectVariant(SelectVariant { id: Some(8) }));
    assert_eq!(code(&e), Code::Invalid);
    assert_eq!(pad.status().variant, Some(9));
    seq += 1;
    pad.done(t, seq, &Request::SelectVariant(SelectVariant { id: None }));
    let st = pad.status();
    assert_eq!((st.variant, st.variant_hash), (None, None));
    // A game slot with its own list: its default is active.
    let mut game = profile_rec(SocdCode::Neutral);
    game.variants = IdList::of(&[9]);
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::GameSlot, &record(&game))], false));
    assert_eq!(pad.status().variant, Some(9));
    seq += 1;
    pad.done(t, seq, &Request::ClearGameSlot(ClearGameSlot {}));
    assert_eq!(pad.status().variant, Some(7), "the pick went with the game");
}

/// `Hello` says the limits of the names and the capability.
#[test]
fn hello_has_the_name_limits() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let f = pad.ep0_in(Ep0Op::Hello(Hello { nonce: 1 })).unwrap();
    let Reply::Hello(h) = reply(&f) else { panic!() };
    assert!(h.capabilities.has(Cap::Variants));
    assert_eq!(h.name_len, 96);
    assert_eq!(h.profile_name, Some(NameLimit { chars: 24, bytes: 96 }));
    assert_eq!(h.variant_name, Some(NameLimit { chars: 20, bytes: 80 }));
    assert_eq!((h.macro_name_len, h.variant_short_len), (Some(12), Some(6)));
}

/// A variant whose macro 0 is the fireball fixture's (Down, Down +
/// Right, Right + West).
fn fireball_variant(name: &str) -> Vec<u8> {
    let macros: MacrosRecord = decode_section(&fixture("macros-fireball.cbor")).unwrap();
    let mut r = VariantRecord::new();
    r.name = WireText::new(name).unwrap();
    r.macros = macros;
    r.macros.schema = None;
    let mut buf = [0u8; 2048];
    let n = encode_variant(&r, &mut buf).unwrap();
    buf[..n].to_vec()
}

/// What the config service does after a wake (stage D): the hash of the
/// active variant, then the running macros, as core 0 gets them.
fn posted(pad: &mut Pad<'_>) -> (channel::RunningMacros, padii_core::MacroSet) {
    block_on(pad.svc.refresh_variants(&pad.cfg, &mut pad.flash));
    let want = pad.svc.running_macros(&pad.cfg);
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = block_on(pad.svc.running_macros_bytes(&pad.cfg, want, &mut pad.flash, &mut buf));
    let mut set = padii_core::MacroSet::new();
    match pad.svc.running_record(want, &buf[..n]) {
        Some(r) => r.to_set(&mut set),
        None => set.clear(),
    }
    pad.svc.note_active_variant(&pad.cfg);
    (want, set)
}

/// Stage D: a profile with a `variants` list plays the active variant's
/// macros, not its own. A pick, a write and a delete of the variant
/// change what core 0 gets; a missing variant gives no macros.
#[test]
fn the_active_variants_macros_run() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let fire = fireball_variant("Liu Kang");
    let plain = variant("Sonya");
    let own = fixture("macros-fireball.cbor");
    // The profile's own macros are there too: the list wins.
    let p = profile_with(&[3, 4, 5]);
    let parts: &[(SectionRef, &[u8])] = &[
        (SectionRef::Variant(3), &fire),
        (SectionRef::Variant(4), &plain),
        (SectionRef::Profile(0), &p),
        (SectionRef::Macros(0), &own),
    ];
    ok(&pad.transaction(t, &mut seq, parts, false));
    let (want, set) = posted(&mut pad);
    assert_eq!(want, channel::RunningMacros { slot: Some(0), variant: Some(3), hash: Some(crc32(&fire)) });
    assert!(!set.is_empty(), "the default variant's macros");
    // A pick of a variant with no macros: none for core 0.
    seq += 1;
    pad.done(t, seq, &Request::SelectVariant(SelectVariant { id: Some(4) }));
    let (want, set) = posted(&mut pad);
    assert_eq!(want.variant, Some(4));
    assert!(set.is_empty());
    // ID 5 is in the list and not on the pad: no macros, no error.
    seq += 1;
    pad.done(t, seq, &Request::SelectVariant(SelectVariant { id: Some(5) }));
    let (want, set) = posted(&mut pad);
    assert_eq!(want, channel::RunningMacros { slot: Some(0), variant: Some(5), hash: None });
    assert!(set.is_empty());
    // The variant comes: its macros run at the next wake.
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Variant(5), &fire)], false));
    let (want, set) = posted(&mut pad);
    assert_eq!(want.hash, Some(crc32(&fire)));
    assert!(!set.is_empty());
    // A delete: no macros again.
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Variant(5), &[])], false));
    let (want, set) = posted(&mut pad);
    assert_eq!(want.hash, None);
    assert!(set.is_empty());
    // A profile with no list: its own macros, as before.
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Profile(0), &profile_with(&[]))], false));
    let (want, set) = posted(&mut pad);
    assert_eq!(want, channel::RunningMacros { slot: Some(0), variant: None, hash: Some(crc32(&own)) });
    assert!(!set.is_empty());
}

/// The variant pick goes into the restart's hand-off and comes back:
/// a restart in another mode keeps the character.
#[test]
fn a_restart_keeps_the_pick() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let p = profile_with(&[3, 4]);
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Profile(0), &p)], false));
    seq += 1;
    pad.done(t, seq, &Request::SelectVariant(SelectVariant { id: Some(4) }));
    let pick = pad.svc.variant_pick();
    assert_eq!(pick, Some(Some(4)));
    let mut svc = Box::new(Service::new(1));
    svc.restore_variant_pick(pick);
    assert_eq!(svc.active_variant(&pad.cfg), Some(4));
}

/// The recent variants (the variant layer's R2 and L2): the last two
/// active ones before the active one; a switch of the profile clears
/// them.
#[test]
fn the_recent_variants() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let p = profile_with(&[1, 2, 3, 4]);
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Profile(0), &p), (SectionRef::Profile(1), &p)], false));
    pad.svc.note_active_variant(&pad.cfg);
    assert_eq!(pad.svc.recent_variants(&pad.cfg), [None, None]);
    let pick = |pad: &mut Pad<'_>, id| {
        assert!(pad.svc.pick_variant(&pad.cfg, id));
        pad.svc.note_active_variant(&pad.cfg);
    };
    pick(&mut pad, 2);
    assert_eq!(pad.svc.recent_variants(&pad.cfg), [Some(1), None]);
    pick(&mut pad, 3);
    assert_eq!(pad.svc.recent_variants(&pad.cfg), [Some(2), Some(1)]);
    pick(&mut pad, 2);
    assert_eq!(pad.svc.recent_variants(&pad.cfg), [Some(3), Some(1)], "the active one is not recent");
    pick(&mut pad, 4);
    assert_eq!(pad.svc.recent_variants(&pad.cfg), [Some(2), Some(3)]);
    assert!(!pad.svc.pick_variant(&pad.cfg, 9), "not in the list");
    seq += 1;
    pad.done(t, seq, &Request::Save(Save { force: None }));
    seq += 1;
    pad.done(t, seq, &Request::SetProfile(SetProfile { slot: 1, persist: false, confirm: None }));
    pad.svc.note_active_variant(&pad.cfg);
    assert_eq!(pad.svc.recent_variants(&pad.cfg), [None, None]);
}

/// Tournament mode (M9) turns off every macro, the variants' too (owner,
/// 2026-11-11). A variant's macros go into core 0's one player, so the
/// player's off switch (`MacroPlayer::set_enabled`, which the relay uses
/// now) stops them as it stops a profile's own.
#[test]
fn the_players_off_switch_stops_a_variants_macros() {
    let fire = fireball_variant("Liu Kang");
    let mut rec = Box::new(VariantRecord::new());
    decode_variant_into(&fire, &mut rec).unwrap();
    let mut set = padii_core::MacroSet::new();
    rec.macros.to_set(&mut set);
    let mut player = padii_core::MacroPlayer::new();
    player.load(&set);
    let gpio = usize::from(MODEL.key(keys::B1).unwrap().gpio);
    player.set_keys(padii_core::MacroKeys::NONE.with_game(gpio, Some(0)));
    let pin = 1u64 << gpio;
    assert_ne!(player.update(pin, 0, 0).1, padii_core::Dpad::NONE, "on: it plays");
    player.update(0, 0, 1_000_000);
    player.set_enabled(false);
    assert_eq!(player.update(pin, 0, 2_000_000), (padii_core::Buttons::NONE, padii_core::Dpad::NONE));
    assert_eq!(player.playing(), None);
}

/// The screen's names (stage D3): read from the variants area for the IDs
/// that a page needs, the short label from the name when the variant has
/// no short name. A write of a variant clears the table: the new name
/// shows. More IDs than the table holds: the ones asked for last stay.
#[test]
fn the_screen_learns_the_names() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let mut short = VariantRecord::new();
    short.name = WireText::new("Ultimate Scorpion").unwrap();
    short.short = Some(WireText::new("Scorp").unwrap());
    let mut buf = [0u8; 2048];
    let n = encode_variant(&short, &mut buf).unwrap();
    let names: Vec<Vec<u8>> = (0..20).map(|i| variant(&format!("Fighter {i}"))).collect();
    let mut sections: Vec<(SectionRef, &[u8])> = vec![(SectionRef::Variant(1), &buf[..n])];
    sections.extend(names.iter().enumerate().map(|(i, b)| (SectionRef::Variant(10 + i as u8), &b[..])));
    ok(&pad.transaction(t, &mut seq, &sections, false));
    let mut table = channel::Names::new();
    block_on(pad.svc.learn_variant_names(&mut pad.flash, &[1, 10, 99], &mut table));
    assert_eq!(table.get(1), Some(("Ultimate Scorpion", "Scorp")));
    assert_eq!(table.get(10), Some(("Fighter 0", "Fighte")));
    assert_eq!(table.get(99), None, "not on the pad");
    // A new name for variant 10: the table learns it again.
    let renamed = variant("Kitana");
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Variant(10), &renamed)], false));
    block_on(pad.svc.learn_variant_names(&mut pad.flash, &[10], &mut table));
    assert_eq!(table.get(10), Some(("Kitana", "Kitana")));
    // Twenty IDs, sixteen at a time: the last sixteen asked for are there.
    let all: Vec<u8> = (10..30).collect();
    block_on(pad.svc.learn_variant_names(&mut pad.flash, &all[..channel::NAMES], &mut table));
    let tail = &all[all.len() - channel::NAMES..];
    block_on(pad.svc.learn_variant_names(&mut pad.flash, tail, &mut table));
    for id in tail {
        assert!(table.get(*id).is_some(), "{id}");
    }
}
