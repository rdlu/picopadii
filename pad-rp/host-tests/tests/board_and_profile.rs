//! The board data and the compiled profile give the firmware exactly
//! what the M0 firmware had (verified on the S16 on 2026-10-25): the same
//! pins, the same pin map, the same LED order, the same key combos. And
//! the boot keys pick the modes as `profile::BOOT_KEYS` says.

use pad_boards::KeyId;
use pad_core::{Action, Buttons, Dpad, PinMap, PinSample, SocdMode};
use pad_rp_host_tests::board::{self, keys};
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::profile::{self, BOOT_KEYS, DEFAULT_MODE, boot_mode};

/// The M0 `board::PIN_MAP`, by GPIO, as it was written by hand.
const M0_PIN_MAP: PinMap = PinMap::empty()
    .with(2, Action::Dpad(Dpad::UP))
    .with(3, Action::Dpad(Dpad::DOWN))
    .with(4, Action::Dpad(Dpad::RIGHT))
    .with(5, Action::Dpad(Dpad::LEFT))
    .with(6, Action::Button(Buttons::SOUTH))
    .with(7, Action::Button(Buttons::EAST))
    .with(8, Action::Button(Buttons::TR2))
    .with(9, Action::Button(Buttons::TL2))
    .with(10, Action::Button(Buttons::WEST))
    .with(11, Action::Button(Buttons::NORTH))
    .with(12, Action::Button(Buttons::TR))
    .with(13, Action::Button(Buttons::TL))
    .with(16, Action::Button(Buttons::SELECT))
    .with(17, Action::Button(Buttons::START))
    .with(18, Action::Button(Buttons::THUMBL))
    .with(19, Action::Button(Buttons::THUMBR))
    .with(20, Action::Button(Buttons::MODE))
    .with(21, Action::Button(Buttons::MISC1))
    .with(26, Action::Button(Buttons::THUMBL))
    .with(27, Action::Dpad(Dpad::UP));

const M0_INPUT_PINS: [u8; 20] = [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 16, 17, 18, 19, 20, 21, 26, 27];
const M0_LED_PINS: [u8; 16] = [5, 3, 4, 2, 10, 11, 12, 13, 6, 7, 8, 9, 27, 18, 19, 26];

fn held(keys: &[KeyId]) -> PinSample {
    PinSample(board::BOARD.mask(keys))
}

#[test]
fn the_board_data_is_the_m0_data() {
    assert_eq!(board::INPUT_GPIOS, M0_INPUT_PINS);
    assert_eq!(board::INPUT_MASK, M0_INPUT_PINS.iter().fold(0, |m, p| m | 1 << p));
    assert_eq!(board::LED_COUNT, 16);
    assert_eq!(board::LED_PINS, M0_LED_PINS);
    assert_eq!(board::BOOTSEL_AT_BOOT, 1 << 16 | 1 << 17);
    assert_eq!(board::BOOTSEL_HOTKEY, 1 << 16 | 1 << 17 | 1 << 20);
    assert_eq!(board::BOOTSEL_HOLD_MS, 2000);
    assert_eq!(board::SCREEN_ADDRESSES, [0x3C, 0x3D]);
    assert_eq!(profile::PANIC_TEST_KEYS, 1 << 16 | 1 << 17 | 1 << 21);
}

#[test]
fn the_pin_map_is_the_m0_pin_map() {
    assert_eq!(profile::PIN_MAP.0, M0_PIN_MAP.0);
}

#[test]
fn the_timing_is_the_m0_timing() {
    assert_eq!(profile::SCAN_US, 50);
    assert_eq!(profile::DEBOUNCE_US, 5000);
}

#[test]
fn nothing_held_gives_the_default() {
    assert_eq!(DEFAULT_MODE, Mode::XInput);
    assert_eq!(boot_mode(PinSample(0)), DEFAULT_MODE);
}

#[test]
fn each_boot_key_gives_its_mode() {
    let want = [(keys::B1, Mode::Switch), (keys::B2, Mode::XInput), (keys::B3, Mode::Hid), (keys::R2, Mode::Keyboard)];
    assert_eq!(BOOT_KEYS, want);
    for (key, mode) in BOOT_KEYS {
        assert_eq!(boot_mode(held(&[key])), mode, "key {}", key.0);
    }
    // Every mode has a key.
    for mode in Mode::ALL {
        assert!(BOOT_KEYS.iter().any(|(_, m)| *m == mode), "{mode:?}");
    }
}

#[test]
fn other_keys_do_not_count() {
    let boot: Vec<KeyId> = BOOT_KEYS.iter().map(|(k, _)| *k).collect();
    for input in board::BOARD.inputs.iter().filter(|i| !boot.contains(&i.id)) {
        assert_eq!(boot_mode(held(&[input.id])), DEFAULT_MODE, "{}", input.name);
        assert_eq!(boot_mode(held(&[input.id, keys::B3])), Mode::Hid, "{} + B3", input.name);
    }
}

#[test]
fn two_boot_keys_give_the_default() {
    for (a, _) in BOOT_KEYS {
        for (b, _) in BOOT_KEYS {
            if a != b {
                assert_eq!(boot_mode(held(&[a, b])), DEFAULT_MODE);
            }
        }
    }
    let all: Vec<KeyId> = BOOT_KEYS.iter().map(|(k, _)| *k).collect();
    assert_eq!(boot_mode(held(&all)), DEFAULT_MODE);
}

/// The boot keys stay clear of the combos: S1 + S2 at plug-in is
/// BOOTSEL (checked before the mode), S1 + S2 + A1 the BOOTSEL hotkey,
/// S1 + S2 + A2 the panic test. And they are common keys, so every model
/// of the board has them.
#[test]
fn boot_keys_are_common_keys_outside_the_combos() {
    let combos = board::BOOTSEL_AT_BOOT | board::BOOTSEL_HOTKEY | profile::PANIC_TEST_KEYS;
    for (key, _) in BOOT_KEYS {
        assert_eq!(board::BOARD.mask(&[key]) & combos, 0, "key {}", key.0);
        assert!(board::BOARD.common_keys.contains(&key), "key {}", key.0);
    }
}

#[test]
fn socd_default_is_last_wins() {
    assert_eq!(profile::SETTINGS.socd, SocdMode::LastWins);
}

#[test]
fn socd_off_becomes_neutral_on_the_switch_only() {
    for mode in Mode::ALL {
        let s = profile::settings_for(mode);
        assert_eq!(s.socd, profile::SETTINGS.socd, "the profile's mode is not off");
        assert_eq!(s.dpad_mode, profile::SETTINGS.dpad_mode);
        let off = SocdMode::Off.for_host(mode.host_needs_clean_socd());
        let want = if mode == Mode::Switch { SocdMode::Neutral } else { SocdMode::Off };
        assert_eq!(off, want, "{mode:?}");
    }
}

/// The screen's history shows the keys that map to a direction as the
/// D-pad, and the others by name.
#[test]
fn dpad_pins_are_the_direction_keys() {
    let want = board::BOARD.mask(&[keys::UP, keys::DOWN, keys::LEFT, keys::RIGHT, keys::UP2]);
    assert_eq!(profile::DPAD_PINS, want);
}
