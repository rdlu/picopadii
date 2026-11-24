//! The key map overlay of a variant (owner, 2026-11-24, configuration
//! §7.1.2): `Apply` checks it against the model, and the running
//! variant's overlay reaches core 0 in the runtime. The section reads
//! keep the stored records. The overlay bytes are padii-proto's golden
//! fixture `variant-layout.cbor`.
mod pad;

use pad::*;
use padii_config::codes::Button;
use padii_config::crc::crc32;
use padii_proto::SelectVariant;

fn fixture(name: &str) -> Vec<u8> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/padii-proto/tests/fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn ok(f: &[u8]) {
    assert!(matches!(reply(f), Reply::Done { .. }), "{:?}", reply(f));
}

/// A variant record named `name` with `edit` applied, and its bytes.
fn variant_with(name: &str, edit: impl FnOnce(&mut VariantRecord)) -> Vec<u8> {
    let mut r = VariantRecord::new();
    r.name = WireText::new(name).unwrap();
    edit(&mut r);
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

/// What the config service does after a wake: the running variant's
/// bytes go through `running_record`, which takes its overlay.
fn wake(pad: &mut Pad<'_>) {
    block_on(pad.svc.refresh_variants(&pad.cfg, &mut pad.flash));
    let want = pad.svc.running_macros(&pad.cfg);
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = block_on(pad.svc.running_macros_bytes(&pad.cfg, want, &mut pad.flash, &mut buf));
    let _ = pad.svc.running_record(want, &buf[..n]);
}

/// The action of `key` in the profile that the input loop runs.
fn running(pad: &mut Pad<'_>, key: padii_boards::KeyId) -> Option<KeyAction> {
    pad.svc.running_profile(&pad.cfg, &MODEL).map.get(key).copied()
}

#[test]
fn hello_has_the_capability() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let f = pad.ep0_in(Ep0Op::Hello(Hello { nonce: 1 })).unwrap();
    let Reply::Hello(h) = reply(&f) else { panic!() };
    assert!(h.capabilities.has(Cap::VariantLayouts));
}

/// `Apply` refuses an overlay with the Fn key, a key that is not on the
/// model, or a key set twice; nothing of the transaction is written.
#[test]
fn apply_checks_the_overlay() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let good = fixture("variant-layout.cbor");
    let cases: [(Vec<u8>, Code, &str); 3] = [
        (variant_with("Fn", |r| r.map.set(keys::TURBO, KeyAction::None).unwrap()), Code::Invalid, "variant[2].map"),
        (
            variant_with("Off", |r| r.shift.set(padii_boards::KeyId(60), KeyAction::None).unwrap()),
            Code::KeyNotOnModel,
            "variant[2].shift",
        ),
        (
            variant_with("Twice", |r| {
                r.map.0.push((keys::B1, KeyAction::None)).unwrap();
                r.map.0.push((keys::B1, KeyAction::None)).unwrap();
            }),
            Code::KeySetTwice,
            "variant[2].map",
        ),
    ];
    for (bad, want, path) in cases {
        let parts: &[(SectionRef, &[u8])] = &[(SectionRef::Variant(1), &good), (SectionRef::Variant(2), &bad)];
        let e = error_of(&pad.transaction(t, &mut seq, parts, false));
        assert_eq!(code(&e), want, "{path}");
        assert_eq!(e.path.as_ref().and_then(|p| p.as_str()), Some(path));
        assert_eq!(pad.flash.2.variants.get(1), None);
    }
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Variant(1), &good)], false));
    assert_eq!(pad.flash.2.variants.get(1), Some(&good[..]), "the canonical bytes");
}

/// The running variant's overlay is in the runtime; a pick of a variant
/// with no overlay, a delete, and a profile with no list take it out.
/// The profile's section read stays the stored record.
#[test]
fn the_running_variants_overlay_reaches_the_runtime() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let layout = fixture("variant-layout.cbor");
    let plain = variant_with("Classic", |_| {});
    let p = profile_with(&[7, 9]);
    let parts: &[(SectionRef, &[u8])] =
        &[(SectionRef::Variant(7), &layout), (SectionRef::Variant(9), &plain), (SectionRef::Profile(0), &p)];
    ok(&pad.transaction(t, &mut seq, parts, false));
    let stored = pad.cfg.profile.clone();
    let b1 = stored.map.get(keys::B1).copied();
    assert_ne!(b1, Some(KeyAction::Button(Button::North)));
    let plain_rt = pad.cfg.runtime(&MODEL, Mode::XInput);

    // Before the variant's bytes are read: the profile's map.
    assert_eq!(running(&mut pad, keys::B1), b1);
    wake(&mut pad);
    assert_eq!(pad.svc.layout_of().map(|m| m.variant), Some(Some(7)));
    assert_eq!(running(&mut pad, keys::B1), Some(KeyAction::Button(Button::North)));
    assert_eq!(running(&mut pad, keys::R2), Some(KeyAction::None));
    assert_eq!(pad.svc.running_profile(&pad.cfg, &MODEL).shift.get(keys::B2), Some(&KeyAction::Macro(0)));
    // The other keys and the settings stay the profile's.
    assert_eq!(running(&mut pad, keys::B3), stored.map.get(keys::B3).copied());
    let rt = pad.svc.runtime(&pad.cfg, &ENV);
    assert_ne!(rt.pin_map, plain_rt.pin_map);
    assert_eq!(rt.settings, plain_rt.settings);
    // The section read and the status stay the stored records.
    assert_eq!(pad.cfg.profile, stored);
    assert_eq!(pad.status().variant_hash, Some(crc32(&layout)));

    // A pick of the variant with no overlay: the profile's map at once,
    // and after its bytes are read.
    seq += 1;
    pad.done(t, seq, &Request::SelectVariant(SelectVariant { id: Some(9) }));
    assert_eq!(running(&mut pad, keys::B1), b1);
    wake(&mut pad);
    assert_eq!(pad.svc.layout_of(), None);
    assert_eq!(pad.svc.runtime(&pad.cfg, &ENV), plain_rt);

    // Back to 7, then a delete of 7: no overlay.
    seq += 1;
    pad.done(t, seq, &Request::SelectVariant(SelectVariant { id: Some(7) }));
    wake(&mut pad);
    assert_eq!(running(&mut pad, keys::B1), Some(KeyAction::Button(Button::North)));
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Variant(7), &[])], false));
    assert_eq!(running(&mut pad, keys::B1), b1, "the hash changed: the old overlay is not used");
    wake(&mut pad);
    assert_eq!(pad.svc.layout_of(), None);

    // A profile with no list: no overlay.
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Variant(7), &layout)], false));
    wake(&mut pad);
    assert_eq!(running(&mut pad, keys::B1), Some(KeyAction::Button(Button::North)));
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Profile(0), &profile_with(&[]))], false));
    assert_eq!(running(&mut pad, keys::B1), b1);
    wake(&mut pad);
    assert_eq!(pad.svc.layout_of(), None);
}

/// The hardware round's order (2026-11-24): the variant and a profile
/// with its list in another slot, then a switch to that slot, then a
/// wake. The overlay must be in the runtime.
#[test]
fn a_switch_to_a_slot_with_an_overlay_variant() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let layout = fixture("variant-layout.cbor");
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Variant(200), &layout)], false));
    let mut p = profile_rec(SocdCode::Neutral);
    p.variants = IdList::of(&[200]);
    let parts: &[(SectionRef, &[u8])] =
        &[(SectionRef::Profile(8), &record(&p)), (SectionRef::ProfileMeta(8), &record(&meta_rec("Overlay test")))];
    ok(&pad.transaction(t, &mut seq, parts, false));
    seq += 1;
    pad.done(t, seq, &Request::Save(Save { force: None }));
    wake(&mut pad);
    block_on(pad.svc.switch(&mut pad.cfg, &ENV, &mut pad.flash, 8));
    assert_eq!(pad.cfg.slot, 8);
    wake(&mut pad);
    assert_eq!(pad.svc.running_macros(&pad.cfg).variant, Some(200));
    assert_eq!(pad.svc.layout_of().map(|m| m.variant), Some(Some(200)));
    assert_eq!(running(&mut pad, keys::B1), Some(KeyAction::Button(Button::North)));
}
