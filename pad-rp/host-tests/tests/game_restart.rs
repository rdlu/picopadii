//! The game slot through a restart in another mode (decision 2026-10-29,
//! "The game slot for a game launcher"): a host puts it with `Apply`,
//! the restart's hand-off carries it (`handoff.rs`), and the next boot
//! runs it again (`Service::restore_game`, then
//! `Service::check_game_presets` after the slot index).
mod pad;

use pad::*;
use pad_rp_host_tests::handoff::{self, Handoff, LEN};

/// The restart as the firmware does it: the record from the RAM config
/// and the game slot (`restart::restart`).
fn restart(pad: &Pad, mode: Mode) -> Box<[u8; LEN]> {
    let mut rec = Box::new([0u8; LEN]);
    let h = Handoff { mode, slot: pad.cfg.slot, picked: false, back: None, variant_pick: None };
    handoff::write(&pad.cfg, pad.svc.game(), h, &mut rec);
    rec
}

/// The boot after the restart, as `main` and `config_service::run` do
/// it: the flash config, the hand-off's sections over it, the game slot,
/// the slot index, the preset check.
fn boot_after<'a>(flash: &'a mut MockFlash, rec: &[u8; LEN]) -> (Pad<'a>, Result<(), ConfigError>) {
    let mut pad = Pad::boot(flash);
    let r = handoff::read(rec).expect("the record checks");
    handoff::restore(&mut pad.cfg, &r, &MODEL);
    pad.svc.restore_game(handoff::game(&r, &MODEL));
    let checked = pad.svc.check_game_presets();
    pad.publish();
    (pad, checked)
}

fn game_rec(socd: SocdCode, mode: Option<InputMode>) -> ProfileRecord {
    ProfileRecord { mode, ..profile_rec(socd) }
}

#[test]
fn the_game_slot_is_active_after_a_restart() {
    let mut flash = MockFlash::new();
    let rec = {
        let mut pad = Pad::boot(&mut flash);
        let t = pad.hello();
        let mut seq = 0;
        let p = record(&game_rec(SocdCode::FirstWins, None));
        let f = pad.transaction(t, &mut seq, &[(SectionRef::GameSlot, &p)], false);
        assert!(matches!(reply(&f), Reply::Done { .. }), "{:?}", reply(&f));
        // An unsaved change of the active profile too.
        let mine = record(&profile_rec(SocdCode::Neutral));
        pad.transaction(t, &mut seq, &[(SectionRef::Profile(0), &mine)], false);
        assert_ne!(pad.status().flags & status_flags::GAME_SLOT, 0);
        restart(&pad, Mode::Hid)
    };
    let (mut pad, checked) = boot_after(&mut flash, &rec);
    assert_eq!(checked, Ok(()));
    let s = pad.status();
    assert_ne!(s.flags & status_flags::GAME_SLOT, 0, "Status shows the game slot");
    assert_ne!(s.flags & status_flags::UNSAVED, 0, "the active profile's change stays unsaved");
    assert_eq!(pad.svc.runtime(&pad.cfg, &ENV).settings.socd, padii_core::SocdMode::FirstWins, "the game slot runs");
    assert_eq!(pad.cfg.profile.settings.socd, padii_core::SocdMode::Neutral, "the active profile under it");
    // The host reads the same game slot back.
    let t = pad.hello();
    let mut seq = 0;
    let bytes = pad.section(t, &mut seq, SectionRef::GameSlot);
    let back: ProfileRecord = decode_section(&bytes).unwrap();
    assert_eq!(back.resolve(Slot::Game, &MODEL).unwrap().settings.socd, padii_core::SocdMode::FirstWins);
    // ClearGameSlot after the restart: the active profile runs.
    seq += 1;
    pad.done(t, seq, &Request::ClearGameSlot(ClearGameSlot {}));
    assert_eq!(pad.status().flags & status_flags::GAME_SLOT, 0);
    assert_eq!(pad.svc.runtime(&pad.cfg, &ENV).settings.socd, padii_core::SocdMode::Neutral);
}

#[test]
fn no_game_slot_carries_none() {
    let mut flash = MockFlash::new();
    let rec = restart(&Pad::boot(&mut flash), Mode::Switch);
    let (mut pad, checked) = boot_after(&mut flash, &rec);
    assert_eq!(checked, Ok(()));
    assert!(!pad.svc.game_active());
    assert_eq!(pad.status().flags & status_flags::GAME_SLOT, 0);
}

/// The game slot's `mode` asks for no restart: its `Apply` makes no
/// pending mode, and the boot after a restart into another mode does
/// not restart again. The boot takes the hand-off's mode (`main`).
#[test]
fn a_game_slot_with_a_mode_makes_no_restart_loop() {
    let mut flash = MockFlash::new();
    let rec = {
        let mut pad = Pad::boot(&mut flash);
        let t = pad.hello();
        let mut seq = 0;
        let p = record(&game_rec(SocdCode::FirstWins, Some(InputMode::Switch)));
        pad.transaction(t, &mut seq, &[(SectionRef::GameSlot, &p)], false);
        assert_eq!(pad.after, After::Nothing, "the Apply does not restart");
        let s = pad.status();
        assert_eq!(s.flags & status_flags::RESTART_PENDING, 0);
        assert_eq!(config::pending_mode(pad.svc.profile(&pad.cfg), Mode::XInput), Some(Mode::Switch));
        assert_eq!(config::pending_mode(&pad.cfg.profile, Mode::XInput), None, "the screen's pending mode");
        assert_eq!(pad.svc.next_mode(&pad.cfg), Mode::XInput, "a Restart {{ Pad }} keeps the profile's mode");
        // The owner switches to HID in the menu: the restart.
        restart(&pad, Mode::Hid)
    };
    assert_eq!(handoff::read(&rec).unwrap().handoff.mode, Mode::Hid);
    let (mut pad, _) = boot_after(&mut flash, &rec);
    assert!(pad.svc.game_active());
    assert_eq!(pad.after, After::Nothing);
    let s = pad.status();
    assert_eq!(s.flags & status_flags::RESTART_PENDING, 0, "nothing restarts after the boot");
    assert_eq!(config::pending_mode(&pad.cfg.profile, Mode::Hid), None);
    // A second restart in the same mode keeps the game slot and the mode:
    // a fixed point, not a loop.
    let again = restart(&pad, Mode::Hid);
    let r = handoff::read(&again).unwrap();
    assert_eq!(r.handoff.mode, Mode::Hid);
    assert_eq!(handoff::game(&r, &MODEL).map(|g| g.mode), Some(Some(InputMode::Switch)));
}

/// A preset that only the overlay had (put in the same transaction, not
/// saved): the restart loses the overlay, so the preset is gone, and the
/// game slot stops, as `Apply` refuses a game slot with a missing preset.
/// A saved preset keeps it.
#[test]
fn a_gone_preset_drops_the_game_slot() {
    let preset =
        record(&LedPresetRecord { schema: Some(SCHEMA_VERSION), name: WireText::new("Fire"), ..Default::default() });
    let game = record(&ProfileRecord { led_colours: Some(LedColours::Custom(2)), ..profile_rec(SocdCode::Neutral) });
    for saved in [false, true] {
        let mut flash = MockFlash::new();
        let rec = {
            let mut pad = Pad::boot(&mut flash);
            let t = pad.hello();
            let mut seq = 0;
            let parts = [(SectionRef::LedPreset(2), preset.as_slice()), (SectionRef::GameSlot, game.as_slice())];
            let f = pad.transaction(t, &mut seq, &parts, false);
            assert!(matches!(reply(&f), Reply::Done { .. }), "{:?}", reply(&f));
            if saved {
                seq += 1;
                pad.done(t, seq, &Request::Save(Save { force: None }));
            }
            restart(&pad, Mode::Switch)
        };
        let (mut pad, checked) = boot_after(&mut flash, &rec);
        let game_flag = pad.status().flags & status_flags::GAME_SLOT != 0;
        if saved {
            assert_eq!(checked, Ok(()));
            assert!(game_flag);
        } else {
            let e = checked.unwrap_err();
            assert_eq!((e.section, e.field, e.kind), (SectionId::GameSlot, "led_colours", ErrorKind::NoPreset));
            assert!(!game_flag && !pad.svc.game_active());
            assert_eq!(pad.svc.runtime(&pad.cfg, &ENV), pad.cfg.runtime(&MODEL, Mode::XInput));
        }
    }
}
