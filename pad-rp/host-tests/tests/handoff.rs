//! The restart hand-off (`pad-rp/src/handoff.rs`): the record in the RAM
//! that a watchdog reset keeps, and the boot that uses it. The game slot
//! through the channel's boot: `game_restart.rs`.

#[path = "../../../crates/padii-store/tests/common/mod.rs"]
mod mock;

use mock::{MockFlash, block_on};
use pad_rp_host_tests::board::{MODEL, keys};
use pad_rp_host_tests::config::{self, Config};
use pad_rp_host_tests::handoff::{self, Handoff, LEN};
use pad_rp_host_tests::mode::Mode;
use padii_config::*;
use padii_core::SocdMode;

fn record(cfg: &Config, h: Handoff) -> [u8; LEN] {
    with_game(cfg, None, h)
}

fn with_game(cfg: &Config, game: Option<&Profile>, h: Handoff) -> [u8; LEN] {
    let mut rec = [0xA5u8; LEN];
    handoff::write(cfg, game, h, &mut rec);
    rec
}

/// The record's CRC, computed here as the layout says: bytes 0–15, then
/// the variant pick and the data from byte 20 to `end`.
fn seal(rec: &mut [u8; LEN], end: usize) {
    let mut c = padii_config::crc::Crc32::new();
    c.update(&rec[0..16]);
    c.update(&rec[20..end]);
    rec[16..20].copy_from_slice(&c.finish().to_le_bytes());
}

/// A game slot with every LED and key value long: about the largest
/// record a `ProfileRecord` encodes to.
fn large_game() -> Profile {
    let mut p = factory_default(&MODEL);
    for k in MODEL.keys.iter().take(MAX_SHIFT_KEYS) {
        let _ = p.shift.set(k.id, KeyAction::Button(Button::Misc1));
    }
    p.mode = Some(InputMode::Keyboard);
    p.settings.socd = SocdMode::FirstWins;
    p.led_effect = Some(EffectChoice::Effect(EffectSpeed { effect: LedEffect::Ripple, speed: 100 }));
    p.led_colours = Some(LedColours::Custom(15));
    p.rumble = Rumble {
        effect: RumbleEffect::Blink.code(),
        colour: RumbleColour::Exact(Rgb(0xFF_FFFF)),
        blink_by: BlinkBy::Depth,
    };
    // Field 17: every key with all four parts, and the default entry.
    let full = KeyLed::new(Some(Rgb(0xFF_FFFF)), Some(-3), Some(Rgb(0xFF_FFFF)), Some(3));
    let mut keys = KeyMap::new();
    for k in MODEL.keys.iter().take(MAX_KEY_COLOURS) {
        let _ = keys.set(k.id, full);
    }
    p.key_colours = Some(KeyColours { default: Some(full), keys: Some(keys) });
    p
}

const H: Handoff = Handoff { mode: Mode::Switch, slot: 0, picked: true, back: None, variant_pick: None };

#[test]
fn a_clean_config_carries_only_the_mode_and_the_slot() {
    let cfg = Config::factory(&MODEL);
    let rec = record(&cfg, Handoff { slot: 3, ..H });
    let r = handoff::read(&rec).unwrap();
    assert_eq!(r.handoff, Handoff { slot: 3, ..H });
    assert_eq!(r.parts, [None, None, None]);
    assert_eq!(r.game, None);
    assert_eq!(handoff::game(&r, &MODEL), None);
}

#[test]
fn the_game_slot_comes_back() {
    let cfg = Config::factory(&MODEL);
    let mut game = factory_default(&MODEL);
    game.settings.socd = SocdMode::FirstWins;
    let rec = with_game(&cfg, Some(&game), H);
    let r = handoff::read(&rec).unwrap();
    assert_eq!(r.parts, [None, None, None], "the game slot is not an unsaved section");
    assert!(r.game.is_some());
    assert_eq!(handoff::game(&r, &MODEL), Some(game));
}

/// A game slot's own key colours (field 17) come back after a restart.
#[test]
fn the_game_slot_keeps_its_key_colours() {
    let cfg = Config::factory(&MODEL);
    let game = large_game();
    assert!(game.key_colours.is_some());
    let rec = with_game(&cfg, Some(&game), H);
    let r = handoff::read(&rec).unwrap();
    assert_eq!(handoff::game(&r, &MODEL), Some(game));
}

#[test]
fn the_game_slot_and_the_unsaved_sections_together() {
    let mut cfg = Config::factory(&MODEL);
    cfg.edit_global(|g| g.led_brightness = 90);
    cfg.edit_meta(|m| m.name = "Fighter".try_into().unwrap());
    cfg.edit_profile(|p| p.settings.socd = SocdMode::Neutral);
    let game = large_game();
    let rec = with_game(&cfg, Some(&game), Handoff { picked: false, ..H });
    let r = handoff::read(&rec).unwrap();
    assert!(r.parts.iter().all(Option::is_some));
    let mut next = Config::factory(&MODEL);
    handoff::restore(&mut next, &r, &MODEL);
    assert_eq!((next.global.clone(), next.meta.clone(), next.profile.clone()), (cfg.global, cfg.meta, cfg.profile));
    assert_eq!(next.unsaved_parts().count(), 3);
    assert_eq!(handoff::game(&r, &MODEL), Some(game));
}

#[test]
fn unsaved_sections_come_back_unsaved() {
    let mut cfg = Config::factory(&MODEL);
    cfg.edit_global(|g| g.led_brightness = 90);
    cfg.edit_meta(|m| m.name = "A long name 16 b".try_into().unwrap());
    cfg.edit_profile(|p| {
        p.settings.socd = SocdMode::Neutral;
        for k in [keys::B1, keys::B2, keys::B3, keys::B4, keys::L1, keys::L2] {
            p.shift.set(k, KeyAction::Button(Button::Mode)).unwrap();
        }
    });
    let rec = record(&cfg, Handoff { picked: false, ..H });
    let r = handoff::read(&rec).unwrap();
    assert!(r.parts.iter().all(Option::is_some));
    // The next boot: the flash config, then the hand-off over it.
    let mut next = Config::factory(&MODEL);
    handoff::restore(&mut next, &r, &MODEL);
    assert_eq!(
        (next.global.clone(), next.meta.clone(), next.profile.clone()),
        (cfg.global.clone(), cfg.meta.clone(), cfg.profile.clone())
    );
    assert!(next.unsaved() && next.switch_loses_changes());
    assert_eq!(next.unsaved_parts().count(), 3);
    assert_eq!(next.global.default_mode, InputMode::XInput, "apply now does not change the default");
}

#[test]
fn a_picked_mode_becomes_the_default_in_ram() {
    let cfg = Config::factory(&MODEL);
    let rec = record(&cfg, H);
    let mut next = Config::factory(&MODEL);
    handoff::restore(&mut next, &handoff::read(&rec).unwrap(), &MODEL);
    assert_eq!(next.global.default_mode, InputMode::Switch);
    assert!(next.unsaved(), "the save key makes it the default");
    assert!(!next.switch_loses_changes());
    // Picking the flash's default changes nothing.
    let rec = record(&cfg, Handoff { mode: Mode::XInput, ..H });
    let mut next = Config::factory(&MODEL);
    handoff::restore(&mut next, &handoff::read(&rec).unwrap(), &MODEL);
    assert!(!next.unsaved());
}

/// Round 10: HID picked (the default mode unsaved in RAM), then XInput
/// picked: the default is the flash's again, nothing unsaved.
#[test]
fn picking_back_the_saved_mode_leaves_nothing_unsaved() {
    let mut cfg = Config::factory(&MODEL);
    cfg.edit_global(|g| g.default_mode = InputMode::Hid);
    let rec = record(&cfg, Handoff { mode: Mode::XInput, ..H });
    let mut next = Config::factory(&MODEL);
    handoff::restore(&mut next, &handoff::read(&rec).unwrap(), &MODEL);
    assert_eq!(next.global.default_mode, InputMode::XInput);
    assert!(!next.unsaved());
}

/// Round 11: the restored parts are unsaved only where they differ from
/// the flash of the next boot, and their undo after the restart is
/// clean.
#[test]
fn restored_parts_compare_with_the_flash() {
    let mut flash = MockFlash::new();
    let (mut store, _) = mock::open(&mut flash);
    let mut buf = [0u8; MAX_SECTION_LEN];
    // The flash has brightness 40.
    let mut cfg = block_on(config::boot(&mut store, &MODEL, None)).config;
    cfg.edit_global(|g| g.led_brightness = 40);
    let (key, n, _) = cfg.encode(&MODEL, config::Part::Global, &mut buf, false).unwrap();
    block_on(store.store(key, &buf[..n])).unwrap();
    // A RAM change to 90, then a restart in HID (not picked).
    let mut cfg = block_on(config::boot(&mut store, &MODEL, None)).config;
    cfg.edit_global(|g| g.led_brightness = 90);
    let rec = record(&cfg, Handoff { mode: Mode::Hid, picked: false, ..H });
    let mut next = block_on(config::boot(&mut store, &MODEL, None)).config;
    handoff::restore(&mut next, &handoff::read(&rec).unwrap(), &MODEL);
    assert_eq!(next.global.led_brightness, 90);
    assert_eq!(next.unsaved_parts().collect::<Vec<_>>(), [config::Part::Global]);
    // Back to 40 after the restart: the flash's, nothing unsaved.
    next.edit_global(|g| g.led_brightness = 40);
    assert!(!next.unsaved());

    // A change undone before the restart carries nothing.
    let mut cfg = block_on(config::boot(&mut store, &MODEL, None)).config;
    cfg.edit_profile(|p| p.settings.socd = SocdMode::Neutral);
    cfg.edit_profile(|p| p.settings.socd = SocdMode::LastWins);
    let rec = record(&cfg, Handoff { mode: Mode::Hid, picked: false, ..H });
    assert_eq!(handoff::read(&rec).unwrap().parts, [None, None, None]);
}

#[test]
fn the_largest_sections_fit() {
    let mut cfg = Config::factory(&MODEL);
    cfg.edit_global(|g| {
        g.theme = "a-theme-id-of-24-bytes-x".try_into().unwrap();
        for k in MODEL.keys {
            let _ = g.quick.set(k.id, QuickFn::Favorite(15));
        }
    });
    cfg.edit_profile(|p| {
        for k in MODEL.keys.iter().take(MAX_SHIFT_KEYS) {
            let _ = p.shift.set(k.id, KeyAction::Button(Button::Misc1));
        }
        p.mode = Some(InputMode::Keyboard);
        // The longest LED values: an effect at speed 100, a preset's
        // colours, a blink toward an exact colour.
        p.led_effect = Some(EffectChoice::Effect(EffectSpeed { effect: LedEffect::Ripple, speed: 100 }));
        p.led_colours = Some(LedColours::Custom(15));
        p.rumble = Rumble {
            effect: RumbleEffect::Blink.code(),
            colour: RumbleColour::Exact(Rgb(0xFF_FFFF)),
            blink_by: BlinkBy::Depth,
        };
    });
    cfg.edit_meta(|m| m.name = "0123456789abcdef".try_into().unwrap());
    let rec = record(&cfg, H);
    let r = handoff::read(&rec).unwrap();
    let mut next = Config::factory(&MODEL);
    handoff::restore(&mut next, &r, &MODEL);
    assert_eq!(next.profile, cfg.profile);
    assert_eq!(next.meta, cfg.meta);
    assert_eq!(next.global.quick, cfg.global.quick);
    // The size rule: the largest game slot fits beside them too.
    let game = large_game();
    let rec = with_game(&cfg, Some(&game), H);
    let r = handoff::read(&rec).unwrap();
    assert!(r.parts.iter().all(Option::is_some));
    assert_eq!(handoff::game(&r, &MODEL), Some(game));
}

/// Each part has its room at its maximum, so all of them always fit;
/// the record fits the linker scripts' `.handoff` region.
#[test]
fn the_size_rule() {
    assert_eq!(handoff::DATA_LEN, MAX_GLOBAL_LEN + MAX_META_LEN + MAX_PROFILE_LEN + MAX_PROFILE_LEN);
    assert_eq!(handoff::GAME_LEN, MAX_PROFILE_LEN);
    assert_eq!(LEN, 22 + 512 + 112 + 1024 + 1024);
    for (file, origin) in [("memory-rp2040.x", "0x20040100"), ("memory-rp235x.x", "0x20080100")] {
        let x = std::fs::read_to_string(format!("{}/../{file}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let want = format!("HANDOFF : ORIGIN = {origin}, LENGTH = {}", handoff::REGION_LEN);
        assert!(x.contains(&want), "{file}: {want}");
    }
}

/// Version 1 (before the game slot): its bytes 14–15 were 0, its region
/// smaller. A version-1 record with a right CRC is refused, not read.
#[test]
fn an_old_version_is_refused() {
    let cfg = Config::factory(&MODEL);
    let mut rec = record(&cfg, H);
    assert!(handoff::read(&rec).is_some());
    rec[4] = 1;
    seal(&mut rec, 22);
    assert!(handoff::read(&rec).is_none());
    // The same bytes with this version and the CRC made again: read.
    rec[4] = handoff::VERSION;
    seal(&mut rec, 22);
    assert!(handoff::read(&rec).is_some());
}

/// The variant pick (2026-11-11): a restart keeps the default, "no
/// variant" and a picked ID; an unknown pick tag is no record.
#[test]
fn the_variant_pick_comes_back() {
    let cfg = Config::factory(&MODEL);
    for pick in [None, Some(None), Some(Some(0)), Some(Some(7)), Some(Some(255))] {
        let h = Handoff { variant_pick: pick, ..H };
        assert_eq!(handoff::read(&record(&cfg, h)).unwrap().handoff, h);
    }
    let mut rec = record(&cfg, H);
    rec[20] = 3;
    seal(&mut rec, 22);
    assert!(handoff::read(&rec).is_none());
}

/// A power cut or a plug-out: the RAM holds other bytes, so the CRC
/// fails, and the game slot is gone with the rest.
#[test]
fn a_bad_crc_drops_the_game_slot() {
    let cfg = Config::factory(&MODEL);
    let game = large_game();
    let good = with_game(&cfg, Some(&game), H);
    assert!(handoff::read(&good).is_some());
    let n = u16::from_le_bytes([good[14], good[15]]) as usize;
    for at in [14, 15, 20, 21, 22, 22 + n / 2, 22 + n - 1] {
        let mut bad = good;
        bad[at] ^= 0x01;
        assert!(handoff::read(&bad).is_none(), "byte {at}");
    }
    // A game slot length over its room.
    let mut bad = good;
    bad[14..16].copy_from_slice(&(handoff::GAME_LEN as u16 + 1).to_le_bytes());
    seal(&mut bad, LEN);
    assert!(handoff::read(&bad).is_none());
}

#[test]
fn any_other_bytes_are_no_record() {
    let cfg = Config::factory(&MODEL);
    let good = record(&cfg, H);
    assert!(handoff::read(&[0u8; LEN]).is_none());
    assert!(handoff::read(&[0xFFu8; LEN]).is_none());
    // Each byte of the header and the data counts.
    for at in [0, 4, 5, 6, 7, 8, 14, 16, 19] {
        let mut bad = good;
        bad[at] ^= 0x01;
        assert!(handoff::read(&bad).is_none(), "byte {at}");
    }
    let mut dirty = cfg.clone();
    dirty.edit_profile(|p| p.settings.socd = SocdMode::Off);
    let good = record(&dirty, H);
    let mut bad = good;
    bad[25] ^= 0x80;
    assert!(handoff::read(&bad).is_none(), "a data byte");
    // A pseudo-random RAM after a power-up.
    let mut x = 0x1234_5678u32;
    for _ in 0..1000 {
        let mut ram = [0u8; LEN];
        for b in &mut ram {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            *b = x as u8;
        }
        ram[0..4].copy_from_slice(&handoff::MAGIC.to_le_bytes());
        ram[4] = handoff::VERSION;
        assert!(handoff::read(&ram).is_none());
    }
}

/// The boot after a restart: the hand-off's slot from the flash, then
/// its sections over it.
#[test]
fn the_boot_keeps_the_active_slot() {
    let mut flash = MockFlash::new();
    let (mut store, _) = mock::open(&mut flash);
    let rec = ProfileRecord { schema: Some(SCHEMA_VERSION), socd: Some(SocdCode::FirstWins), ..Default::default() };
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(&rec, &mut buf).unwrap();
    block_on(store.store(config::key(SectionId::Profile(3)).unwrap(), &buf[..n])).unwrap();
    let b = block_on(config::boot(&mut store, &MODEL, Some(3)));
    assert_eq!(b.config.slot, 3);
    assert_eq!(b.config.profile.settings.socd, SocdMode::FirstWins);
    // A slot out of range: the default profile.
    assert_eq!(block_on(config::boot(&mut store, &MODEL, Some(16))).config.slot, 0);
    assert_eq!(block_on(config::boot(&mut store, &MODEL, None)).config.slot, 0);
}
