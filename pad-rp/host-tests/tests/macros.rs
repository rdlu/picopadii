//! The macros on the channel (decision 2026-11-10, configuration
//! §7.1.1), phase 1: the pad stores, reads, writes, hashes and reverts
//! the sections (the player: `macro_player.rs`). The section bytes are padii-proto's
//! golden fixture.
mod pad;

use pad::*;
use padii_config::crc::crc32;

fn fixture(name: &str) -> Vec<u8> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/padii-proto/tests/fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn entry(pad: &mut Pad<'_>, slot: u8) -> ProfileEntry {
    pad.profiles().into_iter().find(|e| e.slot == slot).unwrap()
}

fn macros(m: &[Option<Macro<'_>>]) -> Vec<u8> {
    let mut r = MacrosRecord::new();
    for x in m {
        r.push(*x).unwrap();
    }
    let mut buf = [0u8; 2048];
    let n = encode_section(&r, &mut buf).unwrap();
    buf[..n].to_vec()
}

fn ok(f: &[u8]) {
    assert!(matches!(reply(f), Reply::Done { .. }), "{:?}", reply(f));
}

/// A slot's macros: unsaved after `Apply`, read back, hashed, then
/// written by `Save` to key `0x40 + n`, and read again after a boot.
#[test]
fn a_slots_macros_are_a_config_section() {
    let mut flash = MockFlash::new();
    let fireball = fixture("macros-fireball.cbor");
    {
        let mut pad = Pad::boot(&mut flash);
        let t = pad.hello();
        let mut seq = 0;
        let gen_before = pad.status().profiles_gen;
        ok(&pad.transaction(t, &mut seq, &[(SectionRef::Macros(0), &fireball)], false));
        assert_eq!(pad.section(t, &mut seq, SectionRef::Macros(0)), fireball);
        assert_eq!(entry(&mut pad, 0).macros_hash, Some(crc32(&fireball)));
        let st = pad.status();
        assert_eq!(st.unsaved_profiles, Some(0b1));
        assert_ne!(st.flags & status_flags::UNSAVED, 0);
        assert!(st.profiles_gen > gen_before, "a sync sees the change");
        seq += 1;
        pad.done(t, seq, &Request::Save(Save { force: None }));
        assert_eq!(pad.status().flags & status_flags::UNSAVED, 0);
        let mut buf = [0u8; 1024];
        let n = block_on(pad.flash.0.load(0x40, &mut buf)).unwrap().unwrap();
        assert_eq!(&buf[..n], &fireball[..]);
    }
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    assert_eq!(entry(&mut pad, 0).macros_hash, Some(crc32(&fireball)));
    assert_eq!(pad.section(t, &mut seq, SectionRef::Macros(0)), fireball);
    assert_eq!(pad.section(t, &mut seq, SectionRef::Macros(1)), Vec::<u8>::new());
}

/// `Revert` drops unsaved macros, and a switch keeps them (they are in the
/// overlay, not in the active profile).
#[test]
fn revert_drops_them_and_a_switch_keeps_them() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let fireball = fixture("macros-fireball.cbor");
    let p = record(&profile_rec(SocdCode::FirstWins));
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Profile(1), &p), (SectionRef::Macros(1), &fireball)], false));
    seq += 1;
    pad.done(t, seq, &Request::Save(Save { force: None }));
    let s = Step { hold_ms: 5, ..Step::default() }.with_input(0).unwrap();
    let other = macros(&[None, Some(Macro::once(&[s]))]);
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Macros(1), &other)], false));
    assert_eq!(entry(&mut pad, 1).macros_hash, Some(crc32(&other)));
    // A switch to slot 1 and back: the unsaved macros stay.
    seq += 1;
    pad.done(t, seq, &Request::SetProfile(SetProfile { slot: 1, persist: false, confirm: None }));
    assert_eq!(pad.section(t, &mut seq, SectionRef::Macros(1)), other);
    assert_eq!(pad.status().unsaved_profiles, Some(0b10));
    seq += 1;
    pad.done(t, seq, &Request::Revert(Revert {}));
    assert_eq!(pad.section(t, &mut seq, SectionRef::Macros(1)), fireball);
    assert_eq!(entry(&mut pad, 1).macros_hash, Some(crc32(&fireball)));
    assert_eq!(pad.status().flags & status_flags::UNSAVED, 0);
}

/// An empty section, or one with no macro, removes them; `ClearProfile`
/// removes them with the slot.
#[test]
fn removing_and_clearing() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let fireball = fixture("macros-fireball.cbor");
    let p = record(&profile_rec(SocdCode::FirstWins));
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Profile(2), &p), (SectionRef::Macros(2), &fireball)], false));
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Macros(0), &fireball)], false));
    seq += 1;
    pad.done(t, seq, &Request::Save(Save { force: None }));
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Macros(0), &[])], false));
    assert_eq!(entry(&mut pad, 0).macros_hash, None);
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Macros(0), &macros(&[None, None]))], false));
    assert_eq!(entry(&mut pad, 0).macros_hash, None);
    seq += 1;
    pad.done(t, seq, &Request::ClearProfile(ClearProfile { slot: 2 }));
    seq += 1;
    pad.done(t, seq, &Request::Save(Save { force: None }));
    let mut buf = [0u8; 1024];
    assert_eq!(block_on(pad.flash.0.load(0x40, &mut buf)).unwrap(), None);
    assert_eq!(block_on(pad.flash.0.load(0x42, &mut buf)).unwrap(), None);
}

/// The checks of `Apply`: the code and the path of each refusal; nothing
/// changes.
#[test]
fn the_checks() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let s = Step { hold_ms: 5, ..Step::default() };
    let refused = |pad: &mut Pad<'_>, seq: &mut u16, section, bytes: &[u8]| {
        let e = error_of(&pad.transaction(t, seq, &[(section, bytes)], false));
        let path = match &e.path {
            Some(WireText::Ok(p)) => Some(p.as_str().to_string()),
            Some(WireText::TooLong(_)) | None => None,
        };
        (code(&e), path)
    };
    let at = |p: &str| Some(p.to_string());
    let zero = [s, Step { hold_ms: 0, ..s }];
    let r = refused(&mut pad, &mut seq, SectionRef::Macros(0), &macros(&[None, Some(Macro::once(&zero))]));
    assert_eq!(r, (Code::OutOfRange, at("macros[0][1].steps[1]")));
    let unknown = [Step { buttons: padii_core::Buttons(1 << 20), ..s }];
    let r = refused(&mut pad, &mut seq, SectionRef::Macros(0), &macros(&[Some(Macro::once(&unknown))]));
    assert_eq!(r, (Code::UnknownCode, at("macros[0][0].steps[0]")));
    let again = macros(&[Some(Macro { again: 5, ..Macro::once(&[s]) })]);
    assert_eq!(refused(&mut pad, &mut seq, SectionRef::Macros(0), &again), (Code::UnknownCode, at("macros[0][0]")));
    let none = macros(&[Some(Macro::once(&[]))]);
    assert_eq!(refused(&mut pad, &mut seq, SectionRef::Macros(0), &none), (Code::Invalid, at("macros[0][0]")));
    // Not a record; an empty slot; no game slot.
    assert_eq!(refused(&mut pad, &mut seq, SectionRef::Macros(0), &[0x01]).0, Code::BadRecord);
    let good = fixture("macros-fireball.cbor");
    assert_eq!(refused(&mut pad, &mut seq, SectionRef::Macros(5), &good).0, Code::BadSlot);
    assert_eq!(refused(&mut pad, &mut seq, SectionRef::GameMacros, &good).0, Code::BadSlot);
    // A slot of 16: the `Put` refuses it.
    let config_gen = pad.status().config_gen;
    seq += 1;
    pad.done(t, seq, &Request::Begin(Begin { expect_config_gen: config_gen }));
    seq += 1;
    let put = Request::Put(Put { section: SectionRef::Macros(16), offset: 0, bytes: &good });
    assert_eq!(code(&pad.error(t, seq, &put)), Code::BadSlot);
    assert_eq!(pad.status().flags & status_flags::UNSAVED, 0, "nothing changed");
}

/// A macro key in the key map: the pin map gives the host nothing; an
/// index of 16 or more is refused.
#[test]
fn a_macro_key_action() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let key =
        |a| ProfileRecord { map: Some(KeyMap([(keys::B1, a)].into_iter().collect())), ..ProfileRecord::default() };
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Profile(0), &record(&key(KeyAction::Macro(3))))], false));
    let rt = pad.svc.runtime(&pad.cfg, &ENV);
    let b1 = MODEL.key(keys::B1).unwrap().gpio as usize;
    assert_eq!(rt.pin_map.0[b1], padii_core::Action::None);
    let e = error_of(&pad.transaction(
        t,
        &mut seq,
        &[(SectionRef::Profile(0), &record(&key(KeyAction::Macro(16))))],
        false,
    ));
    assert_eq!(code(&e), Code::OutOfRange);
}

/// The game slot's macros: in RAM, in `Status` (field 17), cleared with
/// the game slot and by a new game slot profile, never saved.
#[test]
fn the_game_slots_macros_are_in_ram() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let fireball = fixture("macros-fireball.cbor");
    let p = record(&profile_rec(SocdCode::FirstWins));
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::GameSlot, &p), (SectionRef::GameMacros, &fireball)], false));
    assert_eq!(pad.section(t, &mut seq, SectionRef::GameMacros), fireball);
    assert_eq!(pad.status().game_macros_hash, Some(crc32(&fireball)));
    assert_eq!(pad.status().flags & status_flags::UNSAVED, 0, "the game slot is never unsaved");
    // A new game slot profile drops them, unless it brings its own.
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::GameSlot, &p)], false));
    assert_eq!(pad.status().game_macros_hash, None);
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::GameSlot, &p), (SectionRef::GameMacros, &fireball)], false));
    seq += 1;
    pad.done(t, seq, &Request::ClearGameSlot(ClearGameSlot {}));
    assert_eq!(pad.status().game_macros_hash, None);
    assert_eq!(pad.section(t, &mut seq, SectionRef::GameMacros), Vec::<u8>::new());
}
