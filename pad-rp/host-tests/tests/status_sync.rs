//! What `Status` tells a host to keep its view equal to the pad's (owner
//! decisions A to D of 2026-10-28, design §8.10): the unsaved sections,
//! the next restart's mode, `presets_gen` and `channel_gen`; and learn
//! mode refused as a mode at plug-in.
mod pad;

use pad::*;
use pad_rp_host_tests::front::StatusFields;
use padii_config::crc::crc32;
use padii_proto::VariantUse;

fn fixture(name: &str) -> Vec<u8> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/padii-proto/tests/fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The firmware's own Status encoder (`front.rs`, not minicbor) gives
/// the bytes of the golden fixture, which is written by hand from the
/// CDDL.
#[test]
fn the_status_bytes_are_the_fixture() {
    let mut front = Front::new();
    front.publish_status(StatusFields {
        mode: InputMode::XInput as u8,
        profile: 1,
        flags: status_flags::UNSAVED
            | status_flags::RESTART_PENDING
            | status_flags::UNSAVED_GLOBAL
            | status_flags::ONE_BOOT,
        config_gen: 42,
        profiles_gen: 7,
        last_result: 0,
        unsaved_profiles: 0b110,
        unsaved_presets: 0b1,
        next_mode: InputMode::Switch as u8,
        default_mode: InputMode::Hid as u8,
        presets_gen: 3,
        channel_gen: 40,
        game_hashes: [None; 4],
        storage: None,
        variant: None,
        variant_hash: None,
        variants: None,
    });
    let now = Now { uptime_ms: 3_600_000, ..NOW };
    let mut buf = [0u8; 512];
    let n = front.control_in(&Ep0Op::Status.setup(512), &now, || 1, &mut buf).unwrap();
    assert_eq!(&buf[8..n], &fixture("02-status-sync.rep.cbor")[..]);
    // The longest: every field at its most. One frame; three 64-byte
    // packets at most since the variants (2026-11-11: 145 bytes).
    front.publish_status(StatusFields {
        mode: u8::MAX,
        profile: u8::MAX,
        flags: u32::MAX,
        config_gen: u32::MAX,
        profiles_gen: u32::MAX,
        last_result: u16::MAX,
        unsaved_profiles: u16::MAX,
        unsaved_presets: u16::MAX,
        next_mode: u8::MAX,
        default_mode: u8::MAX,
        presets_gen: u32::MAX,
        channel_gen: u32::MAX,
        game_hashes: [Some(u32::MAX); 4],
        storage: Some(StorageUse { used: u32::MAX, capacity: u32::MAX, largest: u16::MAX, image_slots: u8::MAX }),
        variant: Some(u8::MAX),
        variant_hash: Some(u32::MAX),
        variants: Some(VariantUse { used: u32::MAX, capacity: u32::MAX, largest: u16::MAX, count: u16::MAX }),
    });
    let now = Now { uptime_ms: u64::MAX, ..NOW };
    let n = front.control_in(&Ep0Op::Status.setup(512), &now, || 1, &mut buf).unwrap();
    assert!(n <= 192, "{n} bytes");
}

/// The game slot's image hashes (2026-11-06): the firmware's encoder
/// gives padii-proto's fixture, with a part that is not set left out.
#[test]
fn the_status_bytes_with_game_images_are_the_fixture() {
    let mut front = Front::new();
    front.publish_status(StatusFields {
        mode: InputMode::XInput as u8,
        profile: 2,
        flags: status_flags::GAME_SLOT,
        config_gen: 50,
        profiles_gen: 12,
        last_result: 0,
        unsaved_profiles: 0,
        unsaved_presets: 0,
        next_mode: InputMode::XInput as u8,
        default_mode: InputMode::XInput as u8,
        presets_gen: 3,
        channel_gen: 50,
        game_hashes: [Some(crc32(&fixture("labels-silksong.cbor"))), None, Some(crc32(&[0u8; 1024])), None],
        storage: None,
        variant: None,
        variant_hash: None,
        variants: None,
    });
    let now = Now { uptime_ms: 3_600_000, ..NOW };
    let mut buf = [0u8; 512];
    let n = front.control_in(&Ep0Op::Status.setup(512), &now, || 1, &mut buf).unwrap();
    assert_eq!(&buf[8..n], &fixture("02-status-game-screen.rep.cbor")[..]);
}

/// The game slot's macros hash (2026-11-10): field 17, padii-proto's
/// fixture.
#[test]
fn the_status_bytes_with_game_macros_are_the_fixture() {
    let mut front = Front::new();
    front.publish_status(StatusFields {
        mode: InputMode::XInput as u8,
        profile: 2,
        flags: status_flags::GAME_SLOT,
        config_gen: 7,
        profiles_gen: 2,
        last_result: 0,
        unsaved_profiles: 0,
        unsaved_presets: 0,
        next_mode: InputMode::XInput as u8,
        default_mode: InputMode::XInput as u8,
        presets_gen: 0,
        channel_gen: 7,
        game_hashes: [None, None, None, Some(crc32(&fixture("macros-fireball.cbor")))],
        storage: None,
        variant: None,
        variant_hash: None,
        variants: None,
    });
    let now = Now { uptime_ms: 60_000, ..NOW };
    let mut buf = [0u8; 512];
    let n = front.control_in(&Ep0Op::Status.setup(512), &now, || 1, &mut buf).unwrap();
    assert_eq!(&buf[8..n], &fixture("02-status-game-macros.rep.cbor")[..]);
}

/// A pad with profiles in slots 0, 1 and 2.
fn three_profiles(flash: &mut MockFlash) {
    let (mut store, _) = block_on(Store::open(flash, RP2040_REGION)).unwrap();
    for n in 1..3 {
        put_section(&mut store, SectionId::Profile(n), &profile_rec(SocdCode::FirstWins));
        put_section(&mut store, SectionId::ProfileMeta(n), &meta_rec("Slot"));
    }
}

#[test]
fn status_names_each_unsaved_section() {
    let mut flash = MockFlash::new();
    three_profiles(&mut flash);
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let s = pad.status();
    assert_eq!((s.unsaved_profiles, s.unsaved_presets, s.flags & status_flags::UNSAVED), (Some(0), Some(0), 0));

    // The active slot (0): its content.
    let mut seq = 0;
    let p = record(&profile_rec(SocdCode::UpPriority));
    pad.transaction(t, &mut seq, &[(SectionRef::Profile(0), &p)], false);
    let s = pad.status();
    assert_eq!(s.unsaved_profiles, Some(0b1));
    assert_eq!(s.flags & (status_flags::UNSAVED | status_flags::UNSAVED_GLOBAL), status_flags::UNSAVED);

    // Another slot: its name only.
    seq += 1;
    pad.done(t, seq, &Request::SetProfileMeta(SetProfileMeta { slot: 2, name: WireText::new("Two"), enabled: None }));
    assert_eq!(pad.status().unsaved_profiles, Some(0b101));

    // A preset, and the globals.
    let preset =
        record(&LedPresetRecord { schema: Some(SCHEMA_VERSION), name: WireText::new("Fire"), ..Default::default() });
    let g = record(&GlobalRecord { schema: Some(SCHEMA_VERSION), led_brightness: Some(50), ..Default::default() });
    pad.transaction(t, &mut seq, &[(SectionRef::LedPreset(3), &preset), (SectionRef::Global, &g)], false);
    let s = pad.status();
    assert_eq!((s.unsaved_profiles, s.unsaved_presets), (Some(0b101), Some(0b1000)));
    assert_ne!(s.flags & status_flags::UNSAVED_GLOBAL, 0);
    assert_eq!(s.flags & status_flags::UNSAVED_MODEL, 0);

    // A pad-side edit that undoes the active slot's change: no longer
    // unsaved (unsaved means "differs from the flash").
    pad.cfg.edit_profile(|p| *p = profile_rec(SocdCode::Neutral).resolve(Slot::Stored(0), &MODEL).unwrap());
    let factory = factory_default(&MODEL);
    pad.cfg.edit_profile(|p| *p = factory.clone());
    pad.publish();
    assert_eq!(pad.status().unsaved_profiles, Some(0b100));

    // A save clears every bit.
    seq += 1;
    pad.done(t, seq, &Request::Save(Save { force: None }));
    let s = pad.status();
    assert_eq!((s.unsaved_profiles, s.unsaved_presets), (Some(0), Some(0)));
    assert_eq!(s.flags & (status_flags::UNSAVED | status_flags::UNSAVED_GLOBAL), 0);

    // A cleared slot is unsaved until a save; a revert drops it.
    seq += 1;
    pad.done(t, seq, &Request::ClearProfile(ClearProfile { slot: 1 }));
    assert_eq!(pad.status().unsaved_profiles, Some(0b10));
    seq += 1;
    pad.done(t, seq, &Request::Revert(Revert {}));
    assert_eq!(pad.status().unsaved_profiles, Some(0));
}

#[test]
fn learn_mode_is_one_boot_only() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let before = pad.status();
    let e = pad.error(t, 1, &Request::SetMode(SetMode { mode: Some(InputMode::Learn), one_boot: false }));
    assert_eq!(e.to_string(), "error 200 at global.default_mode: learn mode is for one boot only");
    // Nothing changed.
    let s = pad.status();
    assert_eq!(pad.cfg.global.default_mode, InputMode::XInput);
    assert_eq!((s.config_gen, s.flags & status_flags::RESTART_PENDING), (before.config_gen, 0));
    assert_eq!(s.last_result, Code::Invalid as u16);

    // The same through a global record.
    let mut seq = 1;
    let g = record(&GlobalRecord {
        schema: Some(SCHEMA_VERSION),
        default_mode: Some(InputMode::Learn),
        ..Default::default()
    });
    let e = error_of(&pad.transaction(t, &mut seq, &[(SectionRef::Global, &g)], false));
    assert_eq!(e.to_string(), "error 200 at global.default_mode: learn mode is for one boot only");
    // And through a profile's mode.
    let p = record(&ProfileRecord { schema: Some(SCHEMA_VERSION), mode: Some(InputMode::Learn), ..Default::default() });
    let e = error_of(&pad.transaction(t, &mut seq, &[(SectionRef::Profile(0), &p)], false));
    assert_eq!(e.to_string(), "error 200 at profile[0].mode: learn mode is for one boot only");

    // For one boot: taken.
    seq += 1;
    pad.done(t, seq, &Request::SetMode(SetMode { mode: Some(InputMode::Learn), one_boot: true }));
    let s = pad.status();
    assert_eq!((s.next_mode, s.default_mode), (Some(InputMode::Learn), Some(InputMode::XInput)));
    assert_ne!(s.flags & status_flags::ONE_BOOT, 0);
    seq += 1;
    pad.done(t, seq, &Request::Restart(Restart { into: Some(RestartTarget::Pad) }));
    assert_eq!(pad.after, After::Restart(Mode::Learn));
}

#[test]
fn status_has_the_next_restarts_mode() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let s = pad.status();
    assert_eq!((s.next_mode, s.default_mode), (Some(InputMode::XInput), Some(InputMode::XInput)));
    assert_eq!(s.flags & status_flags::ONE_BOOT, 0);

    // The default: unsaved globals, and the next mode.
    pad.done(t, 1, &Request::SetMode(SetMode { mode: Some(InputMode::Hid), one_boot: false }));
    let s = pad.status();
    assert_eq!((s.next_mode, s.default_mode), (Some(InputMode::Hid), Some(InputMode::Hid)));
    assert_ne!(s.flags & status_flags::UNSAVED_GLOBAL, 0);
    assert_eq!(s.flags & status_flags::ONE_BOOT, 0);

    // The active profile's mode wins over the default.
    let mut seq = 1;
    let p =
        record(&ProfileRecord { schema: Some(SCHEMA_VERSION), mode: Some(InputMode::Keyboard), ..Default::default() });
    pad.transaction(t, &mut seq, &[(SectionRef::Profile(0), &p)], false);
    let s = pad.status();
    assert_eq!((s.next_mode, s.default_mode), (Some(InputMode::Keyboard), Some(InputMode::Hid)));

    // A one-boot mode wins over both.
    seq += 1;
    pad.done(t, seq, &Request::SetMode(SetMode { mode: Some(InputMode::Switch), one_boot: true }));
    let s = pad.status();
    assert_eq!(s.next_mode, Some(InputMode::Switch));
    assert_ne!(s.flags & status_flags::ONE_BOOT, 0);
    seq += 1;
    pad.done(t, seq, &Request::Restart(Restart { into: Some(RestartTarget::Pad) }));
    assert_eq!(pad.after, After::Restart(Mode::Switch));

    // A revert drops the one-boot mode and the edits.
    seq += 1;
    pad.done(t, seq, &Request::Revert(Revert {}));
    let s = pad.status();
    assert_eq!((s.next_mode, s.default_mode), (Some(InputMode::XInput), Some(InputMode::XInput)));
    assert_eq!(s.flags & status_flags::ONE_BOOT, 0);
}

#[test]
fn channel_gen_tells_a_pad_change_from_a_channel_change() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    assert_eq!(pad.status().channel_gen, Some(0));
    let mut seq = 0;
    let g = record(&GlobalRecord { schema: Some(SCHEMA_VERSION), led_brightness: Some(50), ..Default::default() });
    pad.transaction(t, &mut seq, &[(SectionRef::Global, &g)], false);
    let s = pad.status();
    assert_eq!(s.channel_gen, Some(s.config_gen));
    // A read changes nothing.
    pad.section(t, &mut seq, SectionRef::Global);
    assert_eq!(pad.status().channel_gen, Some(s.config_gen));
    // The pad's own change (the system layer): config_gen goes past it.
    pad.cfg.edit_global(|g| g.led_brightness = 60);
    pad.publish();
    let after = pad.status();
    assert!(after.config_gen > s.config_gen);
    assert_eq!(after.channel_gen, Some(s.config_gen));
}

#[test]
fn presets_gen_goes_up_when_a_preset_changes() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let gen0 = pad.status().presets_gen.unwrap();
    let mut seq = 0;
    let preset =
        record(&LedPresetRecord { schema: Some(SCHEMA_VERSION), name: WireText::new("Fire"), ..Default::default() });
    pad.transaction(t, &mut seq, &[(SectionRef::LedPreset(0), &preset)], false);
    let gen1 = pad.status().presets_gen.unwrap();
    assert!(gen1 > gen0);
    // A global change: the preset list is the same.
    let g = record(&GlobalRecord { schema: Some(SCHEMA_VERSION), led_brightness: Some(50), ..Default::default() });
    pad.transaction(t, &mut seq, &[(SectionRef::Global, &g)], false);
    assert_eq!(pad.status().presets_gen, Some(gen1));
    seq += 1;
    pad.done(t, seq, &Request::ClearLedPreset(ClearLedPreset { slot: 0 }));
    assert!(pad.status().presets_gen.unwrap() > gen1);
}

/// The storage's use (2026-11-10): field 18, padii-proto's fixture.
#[test]
fn the_status_bytes_with_the_storage_use_are_the_fixture() {
    let mut front = Front::new();
    front.publish_status(StatusFields {
        mode: InputMode::XInput as u8,
        profile: 0,
        flags: 0,
        config_gen: 3,
        profiles_gen: 1,
        last_result: 0,
        unsaved_profiles: 0,
        unsaved_presets: 0,
        next_mode: InputMode::XInput as u8,
        default_mode: InputMode::XInput as u8,
        presets_gen: 0,
        channel_gen: 3,
        game_hashes: [None; 4],
        storage: Some(StorageUse { used: 31_904, capacity: 57_316, largest: 1024, image_slots: 3 }),
        variant: None,
        variant_hash: None,
        variants: None,
    });
    let now = Now { uptime_ms: 60_000, ..NOW };
    let mut buf = [0u8; 512];
    let n = front.control_in(&Ep0Op::Status.setup(512), &now, || 1, &mut buf).unwrap();
    assert_eq!(&buf[8..n], &fixture("02-status-storage.rep.cbor")[..]);
}

/// The variants (2026-11-11): fields 19 to 21, padii-proto's fixture.
#[test]
fn the_status_bytes_with_the_variants_are_the_fixture() {
    let mut front = Front::new();
    front.publish_status(StatusFields {
        mode: InputMode::XInput as u8,
        profile: 2,
        flags: 0,
        config_gen: 9,
        profiles_gen: 3,
        last_result: 0,
        unsaved_profiles: 0,
        unsaved_presets: 0,
        next_mode: InputMode::XInput as u8,
        default_mode: InputMode::XInput as u8,
        presets_gen: 0,
        channel_gen: 9,
        game_hashes: [None; 4],
        storage: None,
        variant: Some(7),
        variant_hash: Some(crc32(&fixture("variant-scorpion.cbor"))),
        variants: Some(VariantUse { used: 2_150, capacity: 122_820, largest: 1024, count: 2 }),
    });
    let now = Now { uptime_ms: 60_000, ..NOW };
    let mut buf = [0u8; 512];
    let n = front.control_in(&Ep0Op::Status.setup(512), &now, || 1, &mut buf).unwrap();
    assert_eq!(&buf[8..n], &fixture("02-status-variants.rep.cbor")[..]);
}

/// The pad's own use: the boot takes it from the store, a save moves it,
/// and the image slots count.
#[test]
fn the_storage_use_follows_the_store() {
    let mut flash = MockFlash::new();
    three_profiles(&mut flash);
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let u = pad.status().storage.expect("the store knows its keys");
    assert_eq!(u.capacity, 14 * 4094);
    assert_eq!(u.image_slots, 0);
    assert_eq!(u.largest, 1024);
    let before = u.used;
    let mut seq = 0;
    let p = record(&profile_rec(SocdCode::UpPriority));
    pad.transaction(t, &mut seq, &[(SectionRef::Profile(5), &p)], false);
    assert_eq!(pad.status().storage.unwrap().used, before, "not saved yet");
    seq += 1;
    pad.done(t, seq, &Request::Save(Save { force: None }));
    let after = pad.status().storage.unwrap().used;
    assert!(after > before + 10, "{before} -> {after}");
    let splash = [0u8; 1024];
    pad.transaction(t, &mut seq, &[(SectionRef::Splash(1), &splash)], false);
    assert_eq!(pad.status().storage.unwrap().image_slots, 1);
}
