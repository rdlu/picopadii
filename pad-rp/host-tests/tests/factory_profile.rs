//! padii-config's factory profile is the compiled M1 profile
//! (`pad-rp/src/profile.rs`), so the firmware can switch to it with no
//! change in behaviour: the same pin map (the Turbo key unmapped), the
//! same direction settings, the same default mode and boot keys.

use pad_rp_host_tests::board::{self, MODEL, keys};
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::profile::{self, BOOT_KEYS, DEFAULT_MODE, PIN_MAP, SETTINGS};
use padii_config::{InputMode, Slot, factory_default, factory_global};
use padii_core::{Action, PinSample};

fn mode(m: InputMode) -> Mode {
    match m {
        InputMode::XInput => Mode::XInput,
        InputMode::Hid => Mode::Hid,
        InputMode::Keyboard => Mode::Keyboard,
        InputMode::Switch => Mode::Switch,
        InputMode::Learn => Mode::Learn,
        InputMode::SwitchPro => Mode::SwitchPro,
        InputMode::XInputPlus => Mode::XInputPlus,
        InputMode::Switch2Pro => Mode::Switch2Pro,
        InputMode::Ps3 => Mode::Ps3,
    }
}

#[test]
fn the_factory_profile_is_the_compiled_one() {
    let (pins, settings) = factory_default(&MODEL).to_runtime(&MODEL);
    assert_eq!(pins, PIN_MAP);
    assert_eq!(settings, SETTINGS);
    assert_eq!(pins.0[board::gpio(keys::TURBO) as usize], Action::None);
}

#[test]
fn an_empty_record_resolves_to_the_compiled_profile() {
    let p = padii_config::ProfileRecord::default().resolve(Slot::Stored(0), &MODEL).unwrap();
    assert_eq!(p.to_runtime(&MODEL), (PIN_MAP, SETTINGS));
}

#[test]
fn the_factory_globals_have_the_compiled_boot_keys() {
    let g = factory_global(&MODEL);
    assert_eq!(mode(g.default_mode), DEFAULT_MODE);
    let boot: Vec<_> = g.boot_keys.iter().map(|(k, m)| (k, mode(m.unwrap()))).collect();
    let mut want = BOOT_KEYS.to_vec();
    want.sort_by_key(|(k, _)| *k);
    assert_eq!(boot, want);
    assert_eq!(padii_config::factory_meta().name.as_str(), profile::PROFILE_NAME);

    // And the boot choice is the same for every combination of boot keys.
    let ids: Vec<_> = BOOT_KEYS.iter().map(|(k, _)| *k).collect();
    for bits in 0u32..1 << ids.len() {
        let held: Vec<_> = (0..ids.len()).filter(|i| bits & 1 << i != 0).map(|i| ids[i]).collect();
        let sample = PinSample(board::BOARD.mask(&held));
        assert_eq!(mode(g.boot_mode(|k| held.contains(&k))), profile::boot_mode(sample), "held {held:?}");
    }
}
