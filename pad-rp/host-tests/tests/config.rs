//! The config at run time (M2 part D, `pad-rp/src/config.rs`): the boot
//! load over padii-store's mock flash, the mode at plug-in, a profile
//! switch between two passes, and the RAM config's counter and unsaved
//! flag. Nothing here saves unless a test asks.

#[path = "../../../crates/padii-store/tests/common/mod.rs"]
mod mock;

use mock::{MockFlash, block_on};
use pad_rp_host_tests::board::{self, MODEL, keys};
use pad_rp_host_tests::config::{self, Config, Fault, Part, Runtime, SaveError};
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::profile;
use padii_boards::KeyId;
use padii_config::*;
use padii_core::{Action, Buttons, Dpad, Frame, PinSample, Pipeline};
use padii_store::{Opened, RP2040_REGION, Store};

type S<'a> = Store<&'a mut MockFlash>;

fn put<R: Record>(store: &mut S<'_>, id: SectionId, rec: &R) {
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(rec, &mut buf).unwrap();
    put_bytes(store, id, &buf[..n]);
}

fn put_bytes(store: &mut S<'_>, id: SectionId, bytes: &[u8]) {
    block_on(store.store(config::key(id).unwrap(), bytes)).unwrap();
}

fn boot(store: &mut S<'_>) -> config::Boot {
    block_on(config::boot(store, &MODEL, None))
}

fn fetch<'b>(store: &mut S<'_>, id: SectionId, buf: &'b mut [u8; MAX_SECTION_LEN]) -> config::Fetched<'b> {
    match block_on(store.load(config::key(id).unwrap(), buf)) {
        Ok(Some(n)) => Ok(Some(&buf[..n])),
        Ok(None) => Ok(None),
        Err(e) => Err(e),
    }
}

/// What the service does on a switch, with the store in place of core 0.
fn switch(cfg: &mut Config, store: &mut S<'_>, slot: u8) {
    let mut buf = [0u8; MAX_SECTION_LEN];
    let meta = config::meta_from(fetch(store, SectionId::ProfileMeta(slot), &mut buf), slot);
    let p = config::profile_from(fetch(store, SectionId::Profile(slot), &mut buf), slot, &MODEL);
    cfg.switch(slot, meta, p);
}

/// What the service does on a save request.
fn save(cfg: &mut Config, store: &mut S<'_>, force: bool) -> Vec<Result<(), SaveError>> {
    let parts: Vec<Part> = cfg.unsaved_parts().collect();
    let mut buf = [0u8; MAX_SECTION_LEN];
    parts
        .into_iter()
        .map(|part| {
            let (key, n, generation) = cfg.encode(&MODEL, part, &mut buf, force)?;
            block_on(store.store(key, &buf[..n])).unwrap();
            cfg.saved(part, generation);
            Ok(())
        })
        .collect()
}

fn gpio(k: KeyId) -> usize {
    board::gpio(k) as usize
}

fn held(keys: &[KeyId]) -> PinSample {
    PinSample(board::BOARD.mask(keys))
}

/// A profile for slot 2: B1 is B (east), SOCD neutral, the Switch mode.
fn fight() -> ProfileRecord {
    let mut map = KeyMap::new();
    map.set(keys::B1, KeyAction::Button(Button::East)).unwrap();
    ProfileRecord {
        schema: Some(SCHEMA_VERSION),
        map: Some(map),
        socd: Some(SocdCode::Neutral),
        mode: Some(InputMode::Switch),
        ..Default::default()
    }
}

// --- boot ---------------------------------------------------------------------

#[test]
fn empty_storage_boots_the_factory_default_which_is_m1() {
    let mut flash = MockFlash::new();
    let (mut store, opened) = mock::open(&mut flash);
    assert_eq!(opened, Opened::FormattedForeign);
    let b = boot(&mut store);
    assert!(b.issues.is_empty());
    let cfg = b.config;
    assert_eq!(cfg.slot, 0);
    assert_eq!(cfg.meta.name.as_str(), profile::PROFILE_NAME);
    assert_eq!(cfg.profile, factory_default(&MODEL));
    assert_eq!(cfg.global, factory_global(&MODEL));
    assert!(!cfg.unsaved() && !cfg.newer());
    // M1's behaviour in every mode: the compiled pin map and settings.
    for mode in Mode::ALL {
        let rt = cfg.runtime(&MODEL, mode);
        assert_eq!(rt.pin_map, *profile::pin_map_for(mode), "{mode:?}");
        assert_eq!(rt.settings, profile::settings_for(mode), "{mode:?}");
    }
    // And M1's mode at plug-in: no key, XInput.
    let mode =
        config::plug_in_mode(None, cfg.profile.mode.map(config::mode_of), config::mode_of(cfg.global.default_mode));
    assert_eq!(mode, profile::DEFAULT_MODE);
}

#[test]
fn foreign_data_boots_the_factory_default() {
    // A region full of something else (the GP2040-CE config is formatted
    // the same way; padii-store tests it byte for byte).
    let mut flash = MockFlash::new();
    for (i, b) in flash.data.iter_mut().enumerate() {
        *b = (i * 7 + 3) as u8;
    }
    let (mut store, opened) = mock::open(&mut flash);
    assert_eq!(opened, Opened::FormattedForeign);
    let b = boot(&mut store);
    assert!(b.issues.is_empty());
    assert_eq!(b.config.profile, factory_default(&MODEL));
    assert_eq!(b.config.global, factory_global(&MODEL));
}

#[test]
fn a_valid_stored_profile_is_the_starting_one() {
    let mut flash = MockFlash::new();
    let (mut store, _) = mock::open(&mut flash);
    let global = GlobalRecord { default_profile: Some(2), default_mode: Some(InputMode::Hid), ..Default::default() };
    put(&mut store, SectionId::Global, &global);
    let meta = ProfileMetaRecord { name: WireText::new("Fight"), ..Default::default() };
    put(&mut store, SectionId::ProfileMeta(2), &meta);
    put(&mut store, SectionId::Profile(2), &fight());

    let b = boot(&mut store);
    assert!(b.issues.is_empty(), "{:?}", b.issues);
    let cfg = b.config;
    assert_eq!(cfg.slot, 2);
    assert_eq!(cfg.meta.name.as_str(), "Fight");
    assert_eq!(cfg.global.default_mode, InputMode::Hid);
    assert_eq!(cfg.profile.mode, Some(InputMode::Switch));
    let rt = cfg.runtime(&MODEL, Mode::Switch);
    assert_eq!(rt.pin_map.0[gpio(keys::B1)], Action::Button(Buttons::EAST));
    assert_eq!(rt.pin_map.0[gpio(keys::B2)], Action::Button(Buttons::EAST));
    assert_eq!(rt.settings.socd, padii_core::SocdMode::Neutral);
}

#[test]
fn a_corrupt_profile_section_is_the_factory_profile_and_an_issue() {
    let mut flash = MockFlash::new();
    let (mut store, _) = mock::open(&mut flash);
    let global = GlobalRecord { default_mode: Some(InputMode::Keyboard), ..Default::default() };
    put(&mut store, SectionId::Global, &global);
    // Not CBOR of a profile: a map with a key and no value.
    put_bytes(&mut store, SectionId::Profile(0), &[0xA1, 0x01]);
    let b = boot(&mut store);
    assert_eq!(b.issues.len(), 1);
    assert_eq!(b.issues[0].section, SectionId::Profile(0));
    assert_eq!(b.issues[0].fault, Fault::Decode);
    assert_eq!(b.config.profile, factory_default(&MODEL));
    // The other sections still come from the flash.
    assert_eq!(b.config.global.default_mode, InputMode::Keyboard);
    assert_eq!(b.config.meta.name.as_str(), "Default");
    // The broken section is not "unsaved": the next boot gives the same.
    assert!(!b.config.unsaved());
}

#[test]
fn a_profile_that_the_model_refuses_is_the_factory_profile() {
    let mut flash = MockFlash::new();
    let (mut store, _) = mock::open(&mut flash);
    let mut map = KeyMap::new();
    map.set(KeyId(200), KeyAction::None).unwrap();
    put(&mut store, SectionId::Profile(0), &ProfileRecord { map: Some(map), ..Default::default() });
    let b = boot(&mut store);
    assert_eq!(b.issues.len(), 1);
    let Fault::Invalid(e) = b.issues[0].fault else { panic!("{:?}", b.issues[0]) };
    assert_eq!(e.to_string(), "profile[0].map[200]: key not on this model");
    assert_eq!(b.config.profile, factory_default(&MODEL));
}

#[test]
fn a_corrupt_global_section_keeps_slot_0() {
    let mut flash = MockFlash::new();
    let (mut store, _) = mock::open(&mut flash);
    put_bytes(&mut store, SectionId::Global, &[0xFF, 0x00]);
    put(&mut store, SectionId::Profile(0), &fight());
    let b = boot(&mut store);
    assert_eq!(b.issues.len(), 1);
    assert_eq!(b.issues[0].section, SectionId::Global);
    assert_eq!(b.config.global, factory_global(&MODEL));
    assert_eq!(b.config.slot, 0);
    assert_eq!(b.config.profile.mode, Some(InputMode::Switch));
}

#[test]
fn a_record_from_a_newer_firmware_is_used_and_not_saved_over_unless_forced() {
    let mut flash = MockFlash::new();
    let (mut store, _) = mock::open(&mut flash);
    put(&mut store, SectionId::Profile(0), &ProfileRecord { schema: Some(SCHEMA_VERSION + 1), ..fight() });
    let mut cfg = boot(&mut store).config;
    assert!(cfg.newer());
    assert_eq!(cfg.profile.mode, Some(InputMode::Switch));
    cfg.edit_profile(|p| p.settings.four_way = true);
    assert_eq!(save(&mut cfg, &mut store, false), [Err(SaveError::NewerConfig)]);
    assert!(cfg.unsaved());
    assert_eq!(save(&mut cfg, &mut store, true), [Ok(())]);
    assert!(!cfg.unsaved() && !cfg.newer());
}

// --- the mode at plug-in ---------------------------------------------------------

#[test]
fn mode_precedence_for_every_combination() {
    let some = |m| Some(m);
    let options: Vec<Option<Mode>> = core::iter::once(None).chain(Mode::ALL.map(some)).collect();
    for &key in &options {
        for &prof in &options {
            for default in Mode::ALL {
                let want = key.or(prof).unwrap_or(default);
                assert_eq!(config::plug_in_mode(key, prof, default), want, "{key:?} {prof:?} {default:?}");
            }
        }
    }
    // The three rules by example.
    assert_eq!(config::plug_in_mode(Some(Mode::Hid), Some(Mode::Switch), Mode::XInput), Mode::Hid);
    assert_eq!(config::plug_in_mode(None, Some(Mode::Switch), Mode::XInput), Mode::Switch);
    assert_eq!(config::plug_in_mode(None, None, Mode::Keyboard), Mode::Keyboard);
}

#[test]
fn boot_keys_from_the_globals() {
    let g = factory_global(&MODEL);
    // One boot key: its mode, as M1.
    for (key, mode) in profile::BOOT_KEYS {
        assert_eq!(config::boot_key(&g, &MODEL, held(&[key])), Some(mode));
        assert_eq!(config::boot_key(&g, &MODEL, held(&[key, keys::L1])), Some(mode), "other keys do not count");
    }
    // None, or several: no boot key, the next rule decides.
    assert_eq!(config::boot_key(&g, &MODEL, held(&[])), None);
    assert_eq!(config::boot_key(&g, &MODEL, held(&[keys::B1, keys::B3])), None);
    assert_eq!(config::boot_key(&g, &MODEL, held(&[keys::L1])), None);
    // Every combination gives M1's mode with the factory profile.
    let ids: Vec<_> = profile::BOOT_KEYS.iter().map(|(k, _)| *k).collect();
    for bits in 0u32..1 << ids.len() {
        let keys: Vec<_> = (0..ids.len()).filter(|i| bits & 1 << i != 0).map(|i| ids[i]).collect();
        let key = config::boot_key(&g, &MODEL, held(&keys));
        let mode = config::plug_in_mode(key, None, config::mode_of(g.default_mode));
        assert_eq!(mode, profile::boot_mode(held(&keys)), "{keys:?}");
    }
    // A boot key that the globals remove, and one they add.
    let mut g2 = g.clone();
    g2.boot_keys.set(keys::B1, None).unwrap();
    g2.boot_keys.set(keys::L1, Some(InputMode::Hid)).unwrap();
    assert_eq!(config::boot_key(&g2, &MODEL, held(&[keys::B1])), None);
    assert_eq!(config::boot_key(&g2, &MODEL, held(&[keys::L1])), Some(Mode::Hid));
}

#[test]
fn a_profile_mode_that_is_not_the_running_one_is_pending() {
    let p = factory_default(&MODEL);
    for running in Mode::ALL {
        assert_eq!(config::pending_mode(&p, running), None, "no mode: never pending");
        for want in Mode::ALL {
            let q = Profile { mode: Some(input_mode(want)), ..p.clone() };
            let pending = config::pending_mode(&q, running);
            assert_eq!(pending, (want != running).then_some(want));
        }
    }
}

fn input_mode(m: Mode) -> InputMode {
    InputMode::ALL.into_iter().find(|i| config::mode_of(*i) == m).unwrap()
}

// --- a switch at run time ----------------------------------------------------------

fn pass(p: &mut Pipeline, rt: &Runtime, keys: &[KeyId], t: u64) -> Frame {
    let mut f = Frame::default();
    p.run(held(keys), t, &rt.pin_map, &mut f);
    f
}

#[test]
fn a_switch_between_passes_keeps_the_debounce_state_and_the_held_keys() {
    let factory = Config::factory(&MODEL).runtime(&MODEL, Mode::XInput);
    let fight =
        Runtime::of(&factory_global(&MODEL), &fight().resolve(Slot::Stored(2), &MODEL).unwrap(), &MODEL, Mode::XInput);
    let mut pipeline = Pipeline::new(factory.settings, profile::DEBOUNCE_US);
    let mut pin_map = factory.pin_map;
    let (mut shift_map, mut sys) = (factory.shift_map, padii_core::SystemKeys::new(factory.fn_setup));

    // B1 held: A (south).
    let f = pass(&mut pipeline, &factory, &[keys::B1], 0);
    assert_eq!(f.buttons, Buttons::SOUTH);

    // The switch, between two passes.
    fight.apply(&mut pipeline, &mut pin_map, &mut shift_map, &mut sys);
    assert_eq!(pin_map, fight.pin_map);
    assert_eq!(pipeline.settings, fight.settings);

    // B1 still held: still A, the action it went down with (a latched
    // key, owner 2026-11-02).
    let f = pass(&mut pipeline, &fight, &[keys::B1], 1_000);
    assert_eq!(f.buttons, Buttons::SOUTH);
    // B1 let go 1 ms after the switch: the debounce window that started
    // before the switch holds it (a new pipeline would drop it at once).
    let f = pass(&mut pipeline, &fight, &[], 2_000);
    assert_eq!(f.buttons, Buttons::SOUTH, "the release waits for the window");
    let mut fresh = Pipeline::new(fight.settings, profile::DEBOUNCE_US);
    assert_eq!(pass(&mut fresh, &fight, &[], 2_000).buttons, Buttons::NONE);
    let after = 2_000 + u64::from(profile::DEBOUNCE_US) + 1;
    assert_eq!(pass(&mut pipeline, &fight, &[], after).buttons, Buttons::NONE);
    // Pressed again: now B (east).
    assert_eq!(pass(&mut pipeline, &fight, &[keys::B1], after + 1_000).buttons, Buttons::EAST);
}

#[test]
fn a_switch_changes_socd_while_directions_are_held() {
    let factory = Config::factory(&MODEL).runtime(&MODEL, Mode::XInput);
    let fight =
        Runtime::of(&factory_global(&MODEL), &fight().resolve(Slot::Stored(2), &MODEL).unwrap(), &MODEL, Mode::XInput);
    let mut pipeline = Pipeline::new(factory.settings, profile::DEBOUNCE_US);
    let mut pin_map = factory.pin_map;
    let (mut shift_map, mut sys) = (factory.shift_map, padii_core::SystemKeys::new(factory.fn_setup));
    pass(&mut pipeline, &factory, &[keys::LEFT], 0);
    // Last wins: left then right gives right.
    assert_eq!(pass(&mut pipeline, &factory, &[keys::LEFT, keys::RIGHT], 100).dpad, Dpad::RIGHT);
    fight.apply(&mut pipeline, &mut pin_map, &mut shift_map, &mut sys);
    // Neutral: both cancel.
    assert_eq!(pass(&mut pipeline, &fight, &[keys::LEFT, keys::RIGHT], 200).dpad, Dpad::NONE);
}

#[test]
fn learn_mode_keeps_no_map_and_the_switch_cleans_socd() {
    let mut p = fight().resolve(Slot::Stored(2), &MODEL).unwrap();
    assert_eq!(Runtime::of(&factory_global(&MODEL), &p, &MODEL, Mode::Learn).pin_map, profile::LEARN_PIN_MAP);
    p.settings.socd = padii_core::SocdMode::Off;
    assert_eq!(
        Runtime::of(&factory_global(&MODEL), &p, &MODEL, Mode::Switch).settings.socd,
        padii_core::SocdMode::Neutral
    );
    assert_eq!(Runtime::of(&factory_global(&MODEL), &p, &MODEL, Mode::XInput).settings.socd, padii_core::SocdMode::Off);
}

#[test]
fn a_switch_loads_the_slot_from_flash_and_falls_back_for_an_empty_one() {
    let mut flash = MockFlash::new();
    let (mut store, _) = mock::open(&mut flash);
    put(&mut store, SectionId::Profile(2), &fight());
    let mut cfg = boot(&mut store).config;
    let g0 = cfg.generation();

    switch(&mut cfg, &mut store, 2);
    assert_eq!(cfg.slot, 2);
    assert_eq!(cfg.profile.mode, Some(InputMode::Switch));
    assert_eq!(cfg.meta.name.as_str(), "", "a slot with no meta is unnamed");
    assert_eq!(config::pending_mode(&cfg.profile, Mode::XInput), Some(Mode::Switch));
    assert!(cfg.generation() > g0);
    assert!(!cfg.unsaved());

    // An empty slot: the factory profile.
    switch(&mut cfg, &mut store, 5);
    assert_eq!(cfg.profile, factory_default(&MODEL));
    assert_eq!(config::pending_mode(&cfg.profile, Mode::XInput), None);
}

// --- the RAM config: config_gen, unsaved, saving ---------------------------------------

#[test]
fn config_gen_and_unsaved() {
    let mut cfg = Config::factory(&MODEL);
    assert_eq!((cfg.generation(), cfg.unsaved()), (0, false));
    // An edit that changes nothing is no change.
    cfg.edit_profile(|_| {});
    cfg.edit_global(|g| g.led_brightness = DEFAULT_LED_BRIGHTNESS);
    assert_eq!((cfg.generation(), cfg.unsaved()), (0, false));

    cfg.edit_profile(|p| p.settings.socd = padii_core::SocdMode::Neutral);
    assert_eq!(cfg.generation(), 1);
    cfg.edit_global(|g| g.led_brightness = 80);
    cfg.edit_meta(|m| m.name = "Main".try_into().unwrap());
    assert_eq!(cfg.generation(), 3);
    assert!(cfg.unsaved());
    assert_eq!(cfg.unsaved_parts().collect::<Vec<_>>(), Part::ALL);

    // A save of the profile, with a change made while it ran: the
    // profile stays unsaved.
    let mut buf = [0u8; MAX_SECTION_LEN];
    let (key, _, generation) = cfg.encode(&MODEL, Part::Profile, &mut buf, false).unwrap();
    assert_eq!(key, 0x10);
    cfg.edit_profile(|p| p.settings.four_way = true);
    cfg.saved(Part::Profile, generation);
    assert!(cfg.unsaved_parts().any(|p| p == Part::Profile));
    let (_, _, generation) = cfg.encode(&MODEL, Part::Profile, &mut buf, false).unwrap();
    cfg.saved(Part::Profile, generation);
    assert!(!cfg.unsaved_parts().any(|p| p == Part::Profile));
}

/// Round 11: unsaved means "differs from the flash". A change and its
/// undo leave nothing unsaved, in each part; `config_gen` still counts
/// both changes.
#[test]
fn a_change_and_its_undo_leave_nothing_unsaved() {
    let mut cfg = Config::factory(&MODEL);
    let socd = cfg.profile.settings.socd;
    cfg.edit_profile(|p| p.settings.socd = padii_core::SocdMode::Neutral);
    assert_eq!(cfg.unsaved_parts().collect::<Vec<_>>(), [Part::Profile]);
    cfg.edit_profile(|p| p.settings.socd = socd);
    assert!(!cfg.unsaved());
    assert_eq!(cfg.generation(), 2);

    // Two parts changed, one changed back: only the other is unsaved.
    cfg.edit_global(|g| g.led_brightness = 80);
    cfg.edit_meta(|m| m.name = "Main".try_into().unwrap());
    cfg.edit_global(|g| g.led_brightness = DEFAULT_LED_BRIGHTNESS);
    assert_eq!(cfg.unsaved_parts().collect::<Vec<_>>(), [Part::Meta]);
    assert!(cfg.switch_loses_changes());
    cfg.edit_meta(|m| m.name = factory_meta().name);
    assert!(!cfg.unsaved() && !cfg.switch_loses_changes());
}

/// After a save the saved values are the baseline: a change is unsaved,
/// its undo is clean, and the values before the save are a change now.
#[test]
fn a_save_moves_the_baseline() {
    let mut flash = MockFlash::new();
    let (mut store, _) = mock::open(&mut flash);
    let mut cfg = boot(&mut store).config;
    cfg.edit_global(|g| g.led_brightness = 40);
    assert!(save(&mut cfg, &mut store, false).iter().all(Result::is_ok));
    assert!(!cfg.unsaved());
    cfg.edit_global(|g| g.led_brightness = 50);
    assert_eq!(cfg.unsaved_parts().collect::<Vec<_>>(), [Part::Global]);
    cfg.edit_global(|g| g.led_brightness = 40);
    assert!(!cfg.unsaved(), "back to the saved value");
    cfg.edit_global(|g| g.led_brightness = DEFAULT_LED_BRIGHTNESS);
    assert!(cfg.unsaved(), "the factory value is not the flash's any more");
    // A boot from that flash agrees.
    let mut again = boot(&mut store).config;
    assert_eq!(again.global.led_brightness, 40);
    again.edit_global(|g| g.led_brightness = 40);
    assert!(!again.unsaved());
}

/// A switch loads the slot as the flash has it: its baseline. A change
/// to the new slot and its undo are clean; a revert is clean.
#[test]
fn a_switch_and_a_revert_set_the_baseline() {
    let mut flash = MockFlash::new();
    let (mut store, _) = mock::open(&mut flash);
    put(&mut store, SectionId::Profile(2), &fight());
    let mut cfg = boot(&mut store).config;
    switch(&mut cfg, &mut store, 2);
    assert!(!cfg.unsaved());
    let socd = cfg.profile.settings.socd;
    cfg.edit_profile(|p| p.settings.socd = padii_core::SocdMode::FirstWins);
    cfg.edit_profile(|p| p.settings.socd = socd);
    assert!(!cfg.unsaved());
    // The factory profile is a change on this slot.
    cfg.edit_profile(|p| *p = factory_default(&MODEL));
    assert!(cfg.switch_loses_changes());
    // Revert: the flash's again, clean.
    cfg.edit_global(|g| g.led_brightness = 5);
    let mut buf = [0u8; MAX_SECTION_LEN];
    let g = config::global_from(fetch(&mut store, SectionId::Global, &mut buf), &MODEL);
    let m = config::meta_from(fetch(&mut store, SectionId::ProfileMeta(2), &mut buf), 2);
    let p = config::profile_from(fetch(&mut store, SectionId::Profile(2), &mut buf), 2, &MODEL);
    cfg.revert(g, m, p);
    assert!(!cfg.unsaved());
    cfg.edit_global(|g| g.led_brightness = 5);
    assert!(cfg.unsaved());
}

#[test]
fn a_switch_drops_the_old_profiles_unsaved_changes_but_not_the_globals() {
    let mut flash = MockFlash::new();
    let (mut store, _) = mock::open(&mut flash);
    let mut cfg = boot(&mut store).config;
    cfg.edit_profile(|p| p.settings.four_way = true);
    cfg.edit_global(|g| g.led_brightness = 10);
    let g = cfg.generation();
    switch(&mut cfg, &mut store, 1);
    assert_eq!(cfg.unsaved_parts().collect::<Vec<_>>(), [Part::Global]);
    assert_eq!(cfg.generation(), g + 1);
    // Back to slot 0: the flash's profile, without the edit.
    switch(&mut cfg, &mut store, 0);
    assert!(!cfg.profile.settings.four_way);
}

#[test]
fn no_save_happens_without_a_request() {
    let mut flash = MockFlash::new();
    let (written, erases) = {
        let (mut store, _) = mock::open(&mut flash);
        put(&mut store, SectionId::Profile(2), &fight());
        let f = store.flash();
        (f.bytes_written, f.total_erases())
    };
    let mut store = block_on(Store::open(&mut flash, RP2040_REGION)).unwrap().0;
    let mut cfg = boot(&mut store).config;
    cfg.edit_profile(|p| p.settings.invert_x = true);
    cfg.edit_global(|g| g.default_profile = 2);
    cfg.edit_meta(|m| m.enabled = false);
    switch(&mut cfg, &mut store, 2);
    switch(&mut cfg, &mut store, 0);
    for mode in Mode::ALL {
        let _ = cfg.runtime(&MODEL, mode);
    }
    assert!(cfg.unsaved());
    let f = store.flash();
    assert_eq!((f.bytes_written, f.total_erases()), (written, erases), "boot, edits and switches write nothing");

    // A request saves, and the next boot has it.
    assert!(save(&mut cfg, &mut store, false).iter().all(Result::is_ok));
    assert!(!cfg.unsaved());
    assert!(store.flash().bytes_written > written);
    let again = boot(&mut store).config;
    assert_eq!(again.slot, 2);
    assert_eq!(again.profile.mode, Some(InputMode::Switch));
}

#[test]
fn saved_sections_round_trip_through_a_boot() {
    let mut flash = MockFlash::new();
    let (mut store, _) = mock::open(&mut flash);
    let mut cfg = boot(&mut store).config;
    cfg.edit_profile(|p| p.mode = Some(InputMode::Hid));
    cfg.edit_meta(|m| m.name = "Main".try_into().unwrap());
    cfg.edit_global(|g| g.default_mode = InputMode::Keyboard);
    assert_eq!(save(&mut cfg, &mut store, false).len(), 3);
    let again = boot(&mut store).config;
    assert_eq!(again.profile, cfg.profile);
    assert_eq!(again.meta, cfg.meta);
    assert_eq!(again.global, cfg.global);
    assert!(!again.unsaved());
}

/// A save from the pad writes only what differs from the factory
/// defaults (round 9): the brightness alone here, so a later default
/// (the Fn hold of 3 s, after 5 s) reaches this pad. A value stored by
/// an older save (the owner's S16: every field, the hold 5000) stays: it
/// differs from today's default, so the next save keeps it too.
#[test]
fn a_save_writes_only_what_differs_from_the_defaults() {
    let mut flash = MockFlash::new();
    let (mut store, _) = mock::open(&mut flash);
    let mut cfg = boot(&mut store).config;
    cfg.edit_global(|g| g.led_brightness = 80);
    cfg.edit_profile(|p| p.settings.four_way = true);
    assert!(save(&mut cfg, &mut store, false).iter().all(Result::is_ok));
    let mut buf = [0u8; MAX_SECTION_LEN];
    let Ok(Some(g)) = fetch(&mut store, SectionId::Global, &mut buf) else { panic!() };
    let g: GlobalRecord = decode_section(g).unwrap();
    assert_eq!(g, GlobalRecord { schema: Some(SCHEMA_VERSION), led_brightness: Some(80), ..Default::default() });
    let Ok(Some(p)) = fetch(&mut store, SectionId::Profile(0), &mut buf) else { panic!() };
    let p: ProfileRecord = decode_section(p).unwrap();
    assert_eq!(p, ProfileRecord { schema: Some(SCHEMA_VERSION), four_way: Some(true), ..Default::default() });
    let again = boot(&mut store).config;
    assert_eq!((again.global, again.profile), (cfg.global.clone(), cfg.profile.clone()));

    // The round 8 record: every field written, the hold 5000.
    let old = GlobalRecord { fn_hold_ms: Some(5000), ..factory_global(&MODEL).to_record() };
    put(&mut store, SectionId::Global, &old);
    let mut cfg = boot(&mut store).config;
    assert_eq!(cfg.global.fn_hold_ms, 5000);
    cfg.edit_global(|g| g.led_brightness = 50);
    save(&mut cfg, &mut store, false);
    let Ok(Some(g)) = fetch(&mut store, SectionId::Global, &mut buf) else { panic!() };
    let g: GlobalRecord = decode_section(g).unwrap();
    assert_eq!((g.fn_hold_ms, g.led_brightness, g.theme), (Some(5000), Some(50), None));
}

#[test]
fn schema_keys_are_not_the_storage_test_key() {
    for slot in 0..MAX_PROFILES as u8 {
        for id in [SectionId::Profile(slot), SectionId::ProfileMeta(slot)] {
            assert_ne!(config::key(id), Some(0xFFFE));
        }
    }
    assert_eq!(config::key(SectionId::Global), Some(0x02));
    assert_eq!(config::key(SectionId::GameSlot), None);
}
