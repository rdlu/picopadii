//! The board data and the compiled profile give the firmware exactly
//! what the M0 firmware had (verified on the S16 on 2026-10-25): the same
//! pins, the same pin map, the same LED order, the same key combos. And
//! the boot keys pick the modes as `profile::BOOT_KEYS` says.
//!
//! One input more than M0: the Turbo key on GPIO 14 (GP2040-CE data, not
//! yet checked on the S16). It gets its pull-up and is read with the
//! others, but the profile does not map it: in learn mode it is bit 14,
//! in the game modes it sends nothing.

use pad_rp_host_tests::board::{self, keys};
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::profile::{self, BOOT_KEYS, DEFAULT_MODE, boot_mode};
use padii_boards::KeyId;
use padii_core::{Action, Buttons, Dpad, Frame, PinMap, PinSample, Pipeline, SocdMode};
use padii_identity::learn;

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
fn the_board_data_is_the_m0_data_and_turbo() {
    let mut pins = M0_INPUT_PINS.to_vec();
    pins.push(14);
    pins.sort();
    assert_eq!(board::INPUT_GPIOS[..], pins);
    assert_eq!(board::gpio(keys::TURBO), 14);
    assert_eq!(board::INPUT_MASK, M0_INPUT_PINS.iter().fold(1 << 14, |m, p| m | 1 << p));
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
    // Turbo has no action yet (M2 makes it the Fn key).
    assert_eq!(profile::PIN_MAP.0[usize::from(board::gpio(keys::TURBO))], Action::None);
}

/// Turbo held: the game modes send a neutral frame, learn mode bit 14.
#[test]
fn turbo_is_read_but_not_mapped() {
    let turbo = PinSample(1 << board::gpio(keys::TURBO));
    for mode in Mode::ALL {
        let mut p = Pipeline::new(profile::settings_for(mode), profile::DEBOUNCE_US);
        let mut frame = Frame::default();
        let pins = p.run(turbo, 1000, profile::pin_map_for(mode), &mut frame);
        assert_eq!(pins, turbo, "{mode:?}: the debounced pins have it");
        assert_eq!(frame, Frame::default(), "{mode:?}: no action");
    }
    assert_eq!(learn::decode(&learn::encode(turbo)), Some(1 << 14));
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
    // The owner's set (2026-10-30).
    let want = [
        (keys::B1, Mode::SwitchPro),
        (keys::B2, Mode::XInput),
        (keys::B3, Mode::Hid),
        (keys::L2, Mode::Switch),
        (keys::R1, Mode::XInputPlus),
        (keys::R2, Mode::Keyboard),
        (keys::R3, Mode::Learn),
    ];
    assert_eq!(BOOT_KEYS, want);
    for (key, mode) in BOOT_KEYS {
        assert_eq!(boot_mode(held(&[key])), mode, "key {}", key.0);
    }
    // Every mode has a key, but the Switch 2 Pro (none yet: M4 part B)
    // and the PS3 (none yet: the owner picks it, M6).
    for mode in Mode::ALL {
        let none = matches!(mode, Mode::Switch2Pro | Mode::Ps3);
        assert_eq!(BOOT_KEYS.iter().any(|(_, m)| *m == mode), !none, "{mode:?}");
    }
    // B4 stays free.
    assert!(BOOT_KEYS.iter().all(|(k, _)| *k != keys::B4));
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
fn socd_off_becomes_neutral_on_the_consoles_only() {
    // The Switch identities: the HORI pad, the Switch Pro and the Switch
    // 2 Pro; and the PS3 (design §6, the `socd` stage).
    for mode in Mode::ALL {
        let s = profile::settings_for(mode);
        assert_eq!(s.socd, profile::SETTINGS.socd, "the profile's mode is not off");
        assert_eq!(s.dpad_mode, profile::SETTINGS.dpad_mode);
        let off = SocdMode::Off.for_host(mode.host_needs_clean_socd());
        let want = if matches!(mode, Mode::Switch | Mode::SwitchPro | Mode::Switch2Pro | Mode::Ps3) {
            SocdMode::Neutral
        } else {
            SocdMode::Off
        };
        assert_eq!(off, want, "{mode:?}");
    }
}

/// Learn mode's boot key is outside the eight keys that GP2040-CE reads
/// at boot (B1-B4, L1, L2, R1, R2), so every platform mode keeps its slot.
#[test]
fn the_learn_key_is_outside_the_gp2040_boot_keys() {
    let gp2040 = [keys::B1, keys::B2, keys::B3, keys::B4, keys::L1, keys::L2, keys::R1, keys::R2];
    let (learn, _) = BOOT_KEYS.iter().find(|(_, m)| *m == Mode::Learn).unwrap();
    assert!(!gp2040.contains(learn));
}

/// The capture key (2026-11-11): L3, a common key that is no factory boot
/// key and in no combo, and not one of the keys that GP2040-CE reads at
/// boot (they stay free for platform modes).
#[test]
fn the_capture_key_is_free() {
    let key = profile::CAPTURE_KEY;
    assert_eq!(key, keys::L3);
    assert!(BOOT_KEYS.iter().all(|(k, _)| *k != key));
    let combos = board::BOOTSEL_AT_BOOT
        | board::BOOTSEL_HOTKEY
        | profile::PANIC_TEST_KEYS
        | profile::STORAGE_TEST_KEYS
        | profile::STALL_TEST_KEYS
        | profile::STALL_TEST_CHANNEL_KEYS;
    assert_eq!(profile::CAPTURE_AT_BOOT & combos, 0);
    assert!(board::BOARD.common_keys.contains(&key));
    let gp2040 = [keys::B1, keys::B2, keys::B3, keys::B4, keys::L1, keys::L2, keys::R1, keys::R2];
    assert!(!gp2040.contains(&key));
}

/// L3 with each mode's boot key arms a capture in that mode (2026-11-11):
/// L3 is not a boot key, so the boot key alone picks the mode. L3 alone:
/// the mode at plug-in. Learn mode (R3 + L3) and a restart or a crash
/// (the keys are the layer's) arm nothing.
#[test]
fn l3_with_a_boot_key_arms_a_capture_in_its_mode() {
    use profile::CaptureArm::{Key, Off};
    for (key, mode) in BOOT_KEYS {
        let both = held(&[key, keys::L3]);
        assert_eq!(boot_mode(both), mode, "{key:?}");
        let want = if mode == Mode::Learn { Off } else { Key };
        assert_eq!(profile::capture_armed(both, mode, false, false), want, "{mode:?}");
        assert_eq!(profile::capture_armed(both, mode, true, false), Off, "{mode:?} after a restart");
        assert_eq!(profile::capture_armed(held(&[key]), mode, false, false), Off, "{mode:?} with no L3");
    }
    let l3 = held(&[keys::L3]);
    assert_eq!(boot_mode(l3), DEFAULT_MODE);
    assert_eq!(profile::capture_armed(l3, DEFAULT_MODE, false, false), Key);
    // L3b (the thumb key at the left of Up) is not the capture key.
    assert_eq!(profile::capture_armed(held(&[keys::L3B]), DEFAULT_MODE, false, false), Off);
}

/// The arm marker (2026-11-11) arms a capture at a plug-in in any mode
/// but learn mode; after a restart or a crash it waits.
#[test]
fn the_arm_marker_arms_the_next_plug_in() {
    use profile::CaptureArm::{Key, Marker, Off};
    let none = PinSample(0);
    for mode in Mode::ALL {
        let want = if mode == Mode::Learn { Off } else { Marker };
        assert_eq!(profile::capture_armed(none, mode, false, true), want, "{mode:?}");
        assert_eq!(profile::capture_armed(none, mode, true, true), Off, "{mode:?}");
    }
    // The key and the marker: the key (the marker is erased all the same).
    assert_eq!(profile::capture_armed(held(&[keys::L3]), Mode::Ps3, false, true), Key);
}

/// Learn mode runs no map: the frame stays neutral whatever is pressed,
/// and the report is the debounced pins. The other modes keep the
/// profile's map.
#[test]
fn learn_mode_has_no_pin_map() {
    use padii_core::{Frame, Pipeline};
    for mode in Mode::ALL {
        let want: &PinMap = if mode == Mode::Learn { &PinMap::empty() } else { &profile::PIN_MAP };
        assert_eq!(profile::pin_map_for(mode), want, "{mode:?}");
    }
    let mut pipeline = Pipeline::new(profile::settings_for(Mode::Learn), profile::DEBOUNCE_US);
    let mut frame = Frame::default();
    let all = PinSample(board::INPUT_MASK);
    let sample = pipeline.run(all, 1000, profile::pin_map_for(Mode::Learn), &mut frame);
    assert_eq!(sample, all);
    assert_eq!(frame, Frame::default());
    let mut out = [0u8; pad_rp_host_tests::mode::MAX_REPORT];
    let n = Mode::Learn.encode(&frame, sample, &mut out);
    assert_eq!(&out[..n], &padii_identity::learn::encode(all));
}
