//! A `Status` read at once after a write's reply shows the write
//! (2026-11-10, design §8.10): core 0 answers an EP0 `Status` from the
//! published data at any time, so core 1 publishes it before the reply.
//!
//! The test pad publishes nothing after a request (`Pad::step`): only
//! `serve` does. Each read below comes after the reply with no other
//! step between. The expected values come from the rules of `Status`
//! (protocol §8.10) and from the fixture's CRC, not from the code
//! under test.
mod pad;

use pad::*;
use padii_config::crc::crc32;

fn fixture(name: &str) -> Vec<u8> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/padii-proto/tests/fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn ok(f: &[u8]) {
    assert!(matches!(reply(f), Reply::Done { .. }), "{:?}", reply(f));
}

fn flag(s: &StatusReply, bit: u32) -> bool {
    s.flags & bit != 0
}

fn macros_hash(pad: &mut Pad<'_>, slot: u8) -> Option<u32> {
    pad.profiles().into_iter().find(|e| e.slot == slot).unwrap().macros_hash
}

/// `padctl game clear` read the game slot flag back as on (S16,
/// 2026-11-10). A game slot put sets the flag; `ClearGameSlot` clears
/// it; each in the first `Status` after the reply.
#[test]
fn game_put_and_clear() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let p = record(&profile_rec(SocdCode::FirstWins));
    let before = pad.status();
    assert!(!flag(&before, status_flags::GAME_SLOT));
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::GameSlot, &p)], false));
    let s = pad.status();
    assert!(flag(&s, status_flags::GAME_SLOT), "the game slot is set");
    assert!(!flag(&s, status_flags::UNSAVED), "the game slot is never unsaved");
    assert_ne!(s.channel_gen, before.channel_gen, "the channel changed the config");
    seq += 1;
    pad.done(t, seq, &Request::ClearGameSlot(ClearGameSlot {}));
    assert!(!flag(&pad.status(), status_flags::GAME_SLOT), "the game slot is clear");
}

/// A slot's macros: the slot is unsaved, `profiles_gen` goes up, and its
/// `ProfileEntry` has the section's CRC.
#[test]
fn macros_put_to_a_slot() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let fireball = fixture("macros-fireball.cbor");
    let before = pad.status();
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Macros(0), &fireball)], false));
    let s = pad.status();
    assert!(flag(&s, status_flags::UNSAVED));
    assert_eq!(s.unsaved_profiles, Some(0b1));
    assert!(s.profiles_gen > before.profiles_gen);
    assert_eq!(macros_hash(&mut pad, 0), Some(crc32(&fireball)));
}

/// The game slot's macros (gamepadii, 2026-11-10): field 17 has the new
/// CRC in the first `Status`, and none after `ClearGameSlot`.
#[test]
fn macros_put_to_the_game_slot() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let fireball = fixture("macros-fireball.cbor");
    let p = record(&profile_rec(SocdCode::FirstWins));
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::GameSlot, &p), (SectionRef::GameMacros, &fireball)], false));
    assert_eq!(pad.status().game_macros_hash, Some(crc32(&fireball)));
    // A second put with other macros: the new CRC at once.
    let s = Step { hold_ms: 5, ..Step::default() }.with_input(0).unwrap();
    let mut other = MacrosRecord::new();
    other.push(Some(Macro::once(&[s]))).unwrap();
    let other = record(&other);
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::GameMacros, &other)], false));
    assert_eq!(pad.status().game_macros_hash, Some(crc32(&other)));
    seq += 1;
    pad.done(t, seq, &Request::ClearGameSlot(ClearGameSlot {}));
    assert_eq!(pad.status().game_macros_hash, None);
}

/// `Save`: nothing is unsaved, and field 18 has the store's use after
/// the save (core 0's storage task writes it before the save's waiter
/// wakes).
#[test]
fn save() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let fireball = fixture("macros-fireball.cbor");
    let used = pad.status().storage.expect("the store knows its keys").used;
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Macros(0), &fireball)], false));
    assert!(flag(&pad.status(), status_flags::UNSAVED));
    seq += 1;
    pad.done(t, seq, &Request::Save(Save { force: None }));
    let s = pad.status();
    assert!(!flag(&s, status_flags::UNSAVED));
    assert_eq!(s.unsaved_profiles, Some(0));
    let store = pad.flash.0.usage().unwrap();
    let u = s.storage.unwrap();
    assert!(u.used > used, "the macros take room");
    assert_eq!((u.used, u.capacity, u.largest), (store.used, store.capacity, store.largest));
}

/// `Revert`: nothing is unsaved, and the slot's macros are the flash's
/// (none) again.
#[test]
fn revert() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let fireball = fixture("macros-fireball.cbor");
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Macros(0), &fireball)], false));
    assert!(flag(&pad.status(), status_flags::UNSAVED));
    seq += 1;
    pad.done(t, seq, &Request::Revert(Revert {}));
    let s = pad.status();
    assert!(!flag(&s, status_flags::UNSAVED));
    assert_eq!(s.unsaved_profiles, Some(0));
    assert_eq!(macros_hash(&mut pad, 0), None);
}
