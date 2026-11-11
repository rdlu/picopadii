//! The variants on the channel (2026-11-11, configuration §7.1.2): the
//! section `[0x72, id]` goes to the variants area at `Apply`, outside
//! `Save` and `Revert`; `ListVariants` lists the area; `SelectVariant`
//! picks the running profile's variant in RAM. The variant bytes are
//! pad-proto's golden fixture.
mod pad;

use pad::*;
use pad_config::crc::crc32;
use pad_proto::{ListVariants, SelectVariant};

fn fixture(name: &str) -> Vec<u8> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/pad-proto/tests/fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn ok(f: &[u8]) {
    assert!(matches!(reply(f), Reply::Done { .. }), "{:?}", reply(f));
}

fn list(pad: &mut Pad<'_>, t: u32, seq: &mut u16, first: u8) -> pad_proto::VariantList {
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
