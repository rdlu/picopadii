//! The game screen's sections on the channel (2026-11-06, design
//! §6.8.8): a stored slot's go to the image region at `Apply`, outside
//! `Save` and `Revert`; the game slot's stay in RAM. The labels and the
//! screen part are padii-proto's golden fixtures.
mod pad;

use pad::*;
use padii_config::crc::crc32;
use padii_config::images::{ActionPlace, ActionRecord, LabelsRecord, encode_labels};

fn fixture(name: &str) -> Vec<u8> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/padii-proto/tests/fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn splash() -> Vec<u8> {
    (0..1024).map(|i| (i % 251) as u8).collect()
}

fn labels(font: Option<u8>, actions: &[ActionRecord<'_>]) -> Vec<u8> {
    let r = LabelsRecord { schema: Some(1), font, actions: heapless::Vec::from_slice(actions).unwrap() };
    let mut buf = [0u8; 1024];
    let n = encode_labels(&r, &mut buf).unwrap();
    buf[..n].to_vec()
}

fn entry(pad: &mut Pad<'_>, slot: u8) -> ProfileEntry {
    pad.profiles().into_iter().find(|e| e.slot == slot).unwrap()
}

/// The three sections of a slot: written at `Apply` in one write, read
/// back as sent, their hashes in the slot list, and nothing unsaved.
#[test]
fn a_slots_images_go_to_the_flash_at_apply() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let (l, s, sp) = (fixture("labels-silksong.cbor"), fixture("screen-images.cbor"), splash());
    let gen_before = pad.status().profiles_gen;
    let parts = [(SectionRef::Labels(0), &l[..]), (SectionRef::Screen(0), &s[..]), (SectionRef::Splash(0), &sp[..])];
    let f = pad.transaction(t, &mut seq, &parts, false);
    assert!(matches!(reply(&f), Reply::Done { .. }), "{:?}", reply(&f));
    assert_eq!(pad.flash.2.writes, 1, "one write for the slot");
    for (section, bytes) in parts {
        assert_eq!(pad.section(t, &mut seq, section), bytes, "{section:?}");
    }
    let e = entry(&mut pad, 0);
    assert_eq!((e.labels_hash, e.screen_hash, e.splash_hash), (Some(crc32(&l)), Some(crc32(&s)), Some(crc32(&sp))));
    let st = pad.status();
    assert_eq!(st.flags & status_flags::UNSAVED, 0, "images are never unsaved");
    assert!(st.profiles_gen > gen_before, "a sync sees the change");
    // Revert and Save leave them.
    seq += 1;
    pad.done(t, seq, &Request::Revert(Revert {}));
    seq += 1;
    pad.done(t, seq, &Request::Save(Save { force: None }));
    assert_eq!(pad.section(t, &mut seq, SectionRef::Labels(0)), l);
}

/// The positioned fixture passes the checks, and a profile write keeps
/// the images.
#[test]
fn a_profile_write_keeps_the_images() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let l = fixture("labels-sf6-positions.cbor");
    let f = pad.transaction(t, &mut seq, &[(SectionRef::Labels(0), &l)], false);
    assert!(matches!(reply(&f), Reply::Done { .. }), "{:?}", reply(&f));
    let p = record(&profile_rec(SocdCode::FirstWins));
    pad.transaction(t, &mut seq, &[(SectionRef::Profile(0), &p)], false);
    assert_eq!(entry(&mut pad, 0).labels_hash, Some(crc32(&l)));
    assert_eq!(pad.flash.2.writes, 1);
}

/// An empty section clears its part; the others stay.
#[test]
fn an_empty_section_clears_its_part() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let (l, sp) = (fixture("labels-silksong.cbor"), splash());
    pad.transaction(t, &mut seq, &[(SectionRef::Labels(0), &l), (SectionRef::Splash(0), &sp)], false);
    let f = pad.transaction(t, &mut seq, &[(SectionRef::Splash(0), &[])], false);
    assert!(matches!(reply(&f), Reply::Done { .. }), "{:?}", reply(&f));
    let e = entry(&mut pad, 0);
    assert_eq!((e.labels_hash, e.splash_hash), (Some(crc32(&l)), None));
    assert!(pad.section(t, &mut seq, SectionRef::Splash(0)).is_empty());
}

/// A slot must hold a profile after the `Apply`: alone, an empty slot is
/// refused; with its profile in the same transaction, it is taken.
#[test]
fn an_image_needs_a_profile_in_its_slot() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let l = fixture("labels-silksong.cbor");
    let f = pad.transaction(t, &mut seq, &[(SectionRef::Labels(5), &l)], false);
    assert_eq!(code(&error_of(&f)), Code::BadSlot);
    assert_eq!(pad.flash.2.writes, 0);
    let p = record(&profile_rec(SocdCode::FirstWins));
    let f = pad.transaction(t, &mut seq, &[(SectionRef::Profile(5), &p), (SectionRef::Labels(5), &l)], false);
    assert!(matches!(reply(&f), Reply::Done { .. }), "{:?}", reply(&f));
    assert_eq!(entry(&mut pad, 5).labels_hash, Some(crc32(&l)));
    // The game slot's need the game slot.
    let f = pad.transaction(t, &mut seq, &[(SectionRef::GameLabels, &l)], false);
    assert_eq!(code(&error_of(&f)), Code::BadSlot);
}

/// The checks of `Apply`: each bad section is refused with its code and
/// path, and nothing is written.
#[test]
fn bad_images_are_refused() {
    use ActionPlace::*;
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let at = |x, y| At { x, y };
    let overlap = labels(
        Some(3),
        &[ActionRecord::new(Some(0), at(0, 0), "A", ""), ActionRecord::new(Some(1), at(10, 0), "B", "")],
    );
    let mixed =
        labels(Some(3), &[ActionRecord::new(Some(0), at(0, 0), "A", ""), ActionRecord::new(Some(1), Flow, "B", "")]);
    let small = labels(None, &[ActionRecord::new(Some(0), Flow, "Jump", "")]);
    let same = labels(None, &[ActionRecord::new(Some(0), Flow, "A", ""), ActionRecord::new(Some(0), Flow, "B", "")]);
    let font = labels(Some(9), &[]);
    let half = labels(None, &[ActionRecord { x: Some(3), ..ActionRecord::new(Some(0), Flow, "A", "") }]);
    let screen = {
        let r = padii_config::ScreenRecord { icon_10: Some(&[0; 19]), ..Default::default() };
        let mut b = [0u8; 64];
        let n = padii_config::images::encode_screen(&r, &mut b).unwrap();
        b[..n].to_vec()
    };
    // The section, its bytes, the code, the path and the text.
    type Case<'a> = (SectionRef, Vec<u8>, Code, Option<&'a str>, Option<&'a str>);
    let cases: [Case<'_>; 9] = [
        (SectionRef::Labels(0), overlap, Code::Invalid, Some("labels[0].actions[1]"), Some("Overlap(0, 1)")),
        (SectionRef::Labels(0), mixed, Code::Invalid, Some("labels[0].actions[1]"), Some("NoPosition(1)")),
        (SectionRef::Labels(0), small, Code::Invalid, Some("labels[0].actions[0]"), Some("NotCapital(0)")),
        (SectionRef::Labels(0), same, Code::Invalid, Some("labels[0].actions[1]"), Some("SameInput(0, 1)")),
        (SectionRef::Labels(0), font, Code::UnknownCode, Some("labels[0].font"), None),
        (SectionRef::Labels(0), half, Code::Invalid, Some("labels[0].actions[0]"), None),
        (SectionRef::Labels(0), vec![0x01], Code::BadRecord, None, None),
        (SectionRef::Screen(0), screen, Code::Invalid, Some("screen[0].icon_10"), None),
        (SectionRef::Splash(0), vec![0; 100], Code::BadLength, None, None),
    ];
    for (section, bytes, want, path, text) in cases {
        let e = error_of(&pad.transaction(t, &mut seq, &[(section, &bytes)], false));
        assert_eq!(code(&e), want, "{section:?} {e}");
        if let Some(p) = path {
            assert_eq!(e.path, WireText::new(p), "{e}");
        }
        if let Some(x) = text {
            assert_eq!(e.text, WireText::new(x), "{e}");
        }
    }
    // Longer than the part's room: refused at the Put.
    seq += 1;
    let generation = pad.status().config_gen;
    pad.done(t, seq, &Request::Begin(Begin { expect_config_gen: generation }));
    let big = [0u8; 448];
    let mut offset = 0;
    let mut last = None;
    for _ in 0..3 {
        seq += 1;
        let f = pad.request(t, seq, &Request::Put(Put { section: SectionRef::Screen(0), offset, bytes: &big }));
        offset += 448;
        last = Some(f);
        if matches!(reply(last.as_ref().unwrap()), Reply::Error(_)) {
            break;
        }
    }
    assert_eq!(code(&error_of(&last.unwrap())), Code::BadLength);
    assert_eq!(pad.flash.2.writes, 0);
}

/// The game slot's sections stay in RAM: their hashes in `Status`, and
/// every clear of the game slot clears them.
#[test]
fn the_game_slots_images_are_in_ram() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let p = record(&profile_rec(SocdCode::FirstWins));
    let (l, sp) = (fixture("labels-silksong.cbor"), splash());
    let parts = [(SectionRef::GameSlot, &p[..]), (SectionRef::GameLabels, &l[..]), (SectionRef::GameSplash, &sp[..])];
    let f = pad.transaction(t, &mut seq, &parts, false);
    assert!(matches!(reply(&f), Reply::Done { .. }), "{:?}", reply(&f));
    assert_eq!(pad.flash.2.writes, 0, "no flash");
    let s = pad.status();
    assert_eq!((s.game_labels_hash, s.game_screen_hash, s.game_splash_hash), (Some(crc32(&l)), None, Some(crc32(&sp))));
    assert_eq!(pad.section(t, &mut seq, SectionRef::GameSplash), sp);
    assert_eq!(pad.svc.game_images().part(padii_config::ImagePart::Labels), &l[..]);
    seq += 1;
    pad.done(t, seq, &Request::ClearGameSlot(ClearGameSlot {}));
    let s = pad.status();
    assert_eq!((s.game_labels_hash, s.game_splash_hash), (None, None));
    assert!(pad.section(t, &mut seq, SectionRef::GameLabels).is_empty());
    // A change on the pad clears the game slot, and its images.
    pad.transaction(t, &mut seq, &parts, false);
    assert!(pad.svc.clear_game());
    pad.publish();
    assert_eq!(pad.status().game_labels_hash, None);
}

/// The `Save` of a cleared slot clears its images; before the `Save`,
/// they stay. A `Revert` clears the images of a slot that only RAM held.
#[test]
fn a_cleared_slot_loses_its_images_at_the_save() {
    let mut flash = MockFlash::new();
    {
        let (mut store, _) = block_on(Store::open(&mut flash, RP2040_REGION)).unwrap();
        put_section(&mut store, SectionId::Profile(3), &profile_rec(SocdCode::FirstWins));
        put_section(&mut store, SectionId::ProfileMeta(3), &meta_rec("Three"));
    }
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let l = fixture("labels-silksong.cbor");
    pad.transaction(t, &mut seq, &[(SectionRef::Labels(3), &l)], false);
    seq += 1;
    pad.done(t, seq, &Request::ClearProfile(ClearProfile { slot: 3 }));
    assert_eq!(pad.flash.2.hash(3, padii_config::ImagePart::Labels), Some(crc32(&l)), "kept until the Save");
    seq += 1;
    pad.done(t, seq, &Request::Save(Save { force: None }));
    assert_eq!(pad.flash.2.hash(3, padii_config::ImagePart::Labels), None);

    // A new slot with images, then Revert: the slot and its images go.
    let p = record(&profile_rec(SocdCode::FirstWins));
    pad.transaction(t, &mut seq, &[(SectionRef::Profile(7), &p), (SectionRef::Labels(7), &l)], false);
    assert_eq!(pad.flash.2.hash(7, padii_config::ImagePart::Labels), Some(crc32(&l)));
    seq += 1;
    pad.done(t, seq, &Request::Revert(Revert {}));
    assert_eq!(pad.flash.2.hash(7, padii_config::ImagePart::Labels), None);
    assert!(pad.profiles().iter().all(|e| e.slot != 7));
}

/// With the image hashes all 16 entries do not fit one frame: the pad
/// sends the ones that fit and `next`.
#[test]
fn the_slot_list_pages_with_images() {
    let mut flash = MockFlash::new();
    {
        let (mut store, _) = block_on(Store::open(&mut flash, RP2040_REGION)).unwrap();
        for n in 1..16 {
            put_section(&mut store, SectionId::Profile(n), &profile_rec(SocdCode::FirstWins));
            put_section(&mut store, SectionId::ProfileMeta(n), &meta_rec("0123456789abcdef"));
        }
    }
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let (l, s, sp) = (fixture("labels-silksong.cbor"), fixture("screen-images.cbor"), splash());
    for n in 0..16 {
        let parts =
            [(SectionRef::Labels(n), &l[..]), (SectionRef::Screen(n), &s[..]), (SectionRef::Splash(n), &sp[..])];
        pad.transaction(t, &mut seq, &parts, false);
    }
    let mut all = Vec::new();
    let mut first = 0;
    let mut pages = 0;
    loop {
        let f = pad.ep0_in(Ep0Op::ListProfiles(ListProfiles { first })).unwrap();
        assert!(f.len() <= MAX_FRAME_LEN);
        let Reply::ListProfiles(list) = reply(&f) else { panic!() };
        all.extend(list.entries.iter().cloned());
        pages += 1;
        match list.next {
            Some(n) => first = n,
            None => break,
        }
    }
    assert_eq!(pages, 2);
    assert_eq!(all.iter().map(|e| e.slot).collect::<Vec<_>>(), (0..16).collect::<Vec<_>>());
    assert!(all.iter().all(|e| e.splash_hash == Some(crc32(&sp))));
}

/// The factory reset erases the images.
#[test]
fn the_factory_reset_erases_the_images() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let l = fixture("labels-silksong.cbor");
    pad.transaction(t, &mut seq, &[(SectionRef::Labels(0), &l)], false);
    seq += 1;
    let e = pad.error(t, seq, &Request::FactoryReset(FactoryReset { confirm_token: None }));
    seq += 1;
    pad.done(t, seq, &Request::FactoryReset(FactoryReset { confirm_token: e.confirm_token }));
    assert_eq!(pad.flash.2.hash(0, padii_config::ImagePart::Labels), None);
}

// --- round 1's findings (2026-11-06) ------------------------------------------

/// An `Apply` of image sections only shows no banner, for a stored slot
/// and for the game slot: a live preview puts images 2 to 4 times a
/// second. An `Apply` with a config section keeps the banner, and so
/// does `game put` (the game slot's profile).
#[test]
fn an_apply_of_images_only_shows_no_banner() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let (l, s, sp) = (fixture("labels-silksong.cbor"), fixture("screen-images.cbor"), splash());
    let all = [(SectionRef::Labels(0), &l[..]), (SectionRef::Screen(0), &s[..]), (SectionRef::Splash(0), &sp[..])];
    pad.transaction(t, &mut seq, &all, false);
    pad.transaction(t, &mut seq, &[(SectionRef::Splash(0), &sp)], false);
    assert_eq!(pad.pcs, [], "a stored slot's images");
    // The game slot: its profile shows the banner, its images do not.
    let p = record(&profile_rec(SocdCode::FirstWins));
    pad.transaction(t, &mut seq, &[(SectionRef::GameSlot, &p)], false);
    assert_eq!(pad.pcs, [Pc::Applied], "game put");
    for _ in 0..3 {
        pad.transaction(t, &mut seq, &[(SectionRef::GameLabels, &l)], false);
    }
    pad.transaction(t, &mut seq, &[(SectionRef::GameScreen, &s), (SectionRef::GameSplash, &sp)], false);
    assert_eq!(pad.pcs, [Pc::Applied], "the live preview: no banner");
    // Images with a config section: the banner.
    pad.transaction(t, &mut seq, &[(SectionRef::Labels(0), &l), (SectionRef::Profile(0), &p)], false);
    assert_eq!(pad.pcs, [Pc::Applied, Pc::Applied], "images and a profile");
    // The rule itself; an empty transaction keeps the banner.
    assert!(channel::images_only([SectionRef::GameLabels, SectionRef::Splash(3)].into_iter()));
    assert!(!channel::images_only([SectionRef::GameLabels, SectionRef::GameSlot].into_iter()));
    assert!(!channel::images_only([SectionRef::Global].into_iter()));
    assert!(!channel::images_only(core::iter::empty()));
}

/// A new profile in the game slot clears the game slot's images, except
/// the parts that come in the same `Apply`: a new game does not show
/// the old game's images (2026-11-06, with gamepadii). An `Apply` of
/// images only keeps the other parts.
#[test]
fn a_new_game_slot_profile_clears_the_old_images() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let p = record(&profile_rec(SocdCode::FirstWins));
    let q = record(&profile_rec(SocdCode::LastWins));
    let (l, s, sp) = (fixture("labels-silksong.cbor"), fixture("screen-images.cbor"), splash());
    let game = |pad: &mut Pad<'_>| {
        let st = pad.status();
        (st.game_labels_hash, st.game_screen_hash, st.game_splash_hash)
    };
    let first = [(SectionRef::GameSlot, &p[..]), (SectionRef::GameLabels, &l[..]), (SectionRef::GameScreen, &s[..])];
    pad.transaction(t, &mut seq, &first, false);
    pad.transaction(t, &mut seq, &[(SectionRef::GameSplash, &sp)], false);
    let full = (Some(crc32(&l)), Some(crc32(&s)), Some(crc32(&sp)));
    assert_eq!(game(&mut pad), full, "an Apply of images only keeps the other parts");
    // A new profile with its labels: the screen part and the splash go.
    pad.transaction(t, &mut seq, &[(SectionRef::GameSlot, &q), (SectionRef::GameLabels, &l)], false);
    assert_eq!(game(&mut pad), (Some(crc32(&l)), None, None));
    assert!(pad.section(t, &mut seq, SectionRef::GameSplash).is_empty());
    // A new profile alone: no images.
    pad.transaction(t, &mut seq, &[(SectionRef::GameSlot, &p)], false);
    assert_eq!(game(&mut pad), (None, None, None));
    assert!(pad.svc.game_images().part(padii_config::ImagePart::Labels).is_empty());
    // A refused Apply changes nothing.
    pad.transaction(t, &mut seq, &[(SectionRef::GameLabels, &l)], false);
    let f = pad.transaction(t, &mut seq, &[(SectionRef::GameSlot, &p), (SectionRef::GameSplash, &[1, 2, 3])], false);
    assert!(matches!(reply(&f), Reply::Error(_)), "{:?}", reply(&f));
    assert_eq!(game(&mut pad), (Some(crc32(&l)), None, None));
}
