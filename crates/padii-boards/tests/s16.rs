//! The S16 data equals what the M0 firmware uses (the firmware's `board.rs`,
//! verified on the S16 on 2026-10-25), so the firmware can switch to
//! `padii-boards` with no change in behaviour. The M0 values are copied
//! here: padii-boards does not depend on the firmware.
//!
//! One addition since M0: the Turbo key on GPIO 14 (GP2040-CE data, not
//! yet checked on the S16). M0 had no input there.

use padii_boards::haute42_cosmox::{BOARD, INPUT_GPIOS, LED_COUNT, S13, S16, keys};
use padii_boards::{BOARDS, ColorOrder, KeyId, Platform, Size, Status};

/// `board::INPUT_PINS`.
const M0_INPUT_PINS: [u8; 20] = [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 16, 17, 18, 19, 20, 21, 26, 27];
/// `board::LED_COUNT`, `board::LED_PINS`.
const M0_LED_COUNT: usize = 16;
const M0_LED_PINS: [u8; 16] = [5, 3, 4, 2, 10, 11, 12, 13, 6, 7, 8, 9, 27, 18, 19, 26];
/// `board::BOOTSEL_AT_BOOT`, `BOOTSEL_HOTKEY`, `BOOTSEL_HOLD_MS`.
const M0_BOOTSEL_AT_BOOT: u64 = 1 << 16 | 1 << 17;
const M0_BOOTSEL_HOTKEY: u64 = 1 << 16 | 1 << 17 | 1 << 20;
const M0_BOOTSEL_HOLD_MS: u32 = 2000;
/// `board::SCREEN_ADDRESSES`; the bus is I2C0, SDA GPIO 0, SCL GPIO 1
/// (`main.rs`), the LED data pin GPIO 28, GRB (`lights.rs`).
const M0_SCREEN_ADDRESSES: [u8; 2] = [0x3C, 0x3D];
/// `board::SCREEN_KEYS`: GPIO, centre x and y in pixels, radius.
const M0_SCREEN_KEYS: [(u8, i32, i32, u32); 20] = [
    (27, 47, 19, 4),
    (5, 32, 27, 4),
    (3, 42, 27, 4),
    (4, 50, 32, 4),
    (26, 40, 45, 4),
    (18, 64, 17, 4),
    (2, 53, 49, 5),
    (19, 66, 45, 4),
    (21, 77, 15, 2),
    (20, 84, 15, 2),
    (16, 91, 15, 2),
    (17, 98, 15, 2),
    (10, 59, 27, 4),
    (11, 69, 25, 4),
    (12, 79, 25, 4),
    (13, 89, 27, 4),
    (6, 59, 37, 4),
    (7, 69, 35, 4),
    (8, 79, 35, 4),
    (9, 89, 37, 4),
];

/// The keys that the owner placed (2026-11-06), with their x in tenths
/// of a mm: A2, A1, S1 and S2 between Y and LB; L3 and X on a slight
/// slant above A.
const OWNER_X: [(u8, i32); 6] = [(21, 1440), (20, 1650), (16, 1860), (17, 2070), (18, 1170), (10, 1140)];

/// The Turbo key, added after M0 (GP2040-CE: `GPIO_PIN_14 =
/// BUTTON_PRESS_TURBO`).
const TURBO_GPIO: u8 = 14;

#[test]
fn input_pins_are_m0_and_turbo() {
    // The M0 keys keep their key IDs 0 to 19; Turbo is the next one.
    let mut pins = M0_INPUT_PINS.to_vec();
    pins.push(TURBO_GPIO);
    pins.sort();
    assert_eq!(INPUT_GPIOS[..], pins);
    assert_eq!(BOARD.input(keys::TURBO).unwrap().gpio, TURBO_GPIO);
    assert_eq!(keys::TURBO, KeyId(20));
    let mask = M0_INPUT_PINS.iter().fold(1u64 << TURBO_GPIO, |m, p| m | 1 << p);
    assert_eq!(BOARD.input_mask(), mask);
    // Every board input is a key of the S16.
    assert_eq!(S16.mask(), mask);
    assert_eq!(S16.keys.len(), 21);
    // Not a common key until a round finds it on every model.
    assert!(!BOARD.common_keys.contains(&keys::TURBO));
}

/// Turbo: a small key in the small-key row (same y), above Left, with
/// no LED and no platform label (the owner: small, in that row).
#[test]
fn s16_turbo_key() {
    let turbo = S16.key(keys::TURBO).unwrap();
    let left = S16.key(keys::LEFT).unwrap();
    let a2 = S16.key(keys::A2).unwrap();
    assert_eq!(turbo.size, Size::Small);
    assert_eq!(turbo.y, a2.y);
    assert_eq!(turbo.x, left.x);
    assert!(turbo.y < left.y);
    assert!(turbo.leds.is_empty());
    for p in [Platform::Xbox, Platform::Ps, Platform::Switch, Platform::Ps3] {
        assert_eq!(turbo.labels.get(p), None);
    }
}

/// The S16's Fn key is the Turbo key (configuration §7.4); the S13 has
/// none until a case shows one (it uses the fallback combo).
#[test]
fn fn_keys() {
    assert_eq!(S16.fn_key, Some(keys::TURBO));
    assert_eq!(S13.fn_key, None);
}

#[test]
fn led_chain_matches_m0() {
    assert_eq!(LED_COUNT, M0_LED_COUNT);
    assert_eq!(BOARD.leds.count as usize, M0_LED_COUNT);
    assert_eq!(BOARD.leds.pin, 28);
    assert_eq!(BOARD.leds.order, ColorOrder::Grb);
    for (i, gpio) in M0_LED_PINS.iter().enumerate() {
        assert_eq!(S16.led_gpio(i as u8), Some(*gpio), "LED {i}");
    }
    assert_eq!(S16.led_gpio(16), None);
}

#[test]
fn screen_and_bootsel_match_m0() {
    assert_eq!((BOARD.screen.i2c, BOARD.screen.sda, BOARD.screen.scl), (0, 0, 1));
    assert_eq!(BOARD.screen.addresses, M0_SCREEN_ADDRESSES);
    assert_eq!(BOARD.bootsel_at_boot_mask(), M0_BOOTSEL_AT_BOOT);
    assert_eq!(BOARD.bootsel_hotkey_mask(), M0_BOOTSEL_HOTKEY);
    assert_eq!(BOARD.bootsel.hold_ms, M0_BOOTSEL_HOLD_MS);
}

/// The S16 positions are the M0 screen layout at 3 mm per pixel, offset
/// by (22, 5) pixels (s16.toml), so a screen that scales them draws what
/// the M0 round checked. The sizes follow its radii too: 2 small, 4
/// large, 5 jumbo (the thumb Up key). The exceptions: the x of the keys
/// in `OWNER_X`, and the small size, from the owner's view of the pad.
#[test]
fn s16_positions_are_the_m0_screen_layout() {
    for (gpio, px, py, r) in M0_SCREEN_KEYS {
        let key = S16.key_by_gpio(gpio).unwrap();
        // The owner's placement (s16.toml), not the M0 layout.
        let x = match OWNER_X.iter().find(|(g, _)| *g == gpio) {
            Some((_, x)) => *x,
            None => (px - 22) * 30,
        };
        assert_eq!(i32::from(key.x), x, "GPIO {gpio} x");
        assert_eq!(i32::from(key.y), (py - 5) * 30, "GPIO {gpio} y");
        let size = match r {
            2 => Size::Small,
            4 => Size::Large,
            _ => Size::Jumbo,
        };
        assert_eq!(key.size, size, "GPIO {gpio} size");
        // The diameter is the M0 one at 3 mm per pixel, except the small
        // keys: 10 mm, the owner's view of the S16 (s16.toml).
        let diameter = if size == Size::Small { 100 } else { r * 2 * 30 };
        assert_eq!(u32::from(S16.diameter(key.size)), diameter, "GPIO {gpio} diameter");
    }
}

#[test]
fn statuses() {
    // Round 6 measured 20 keys; Turbo is not measured yet.
    assert_eq!(S16.status.keys, Status::Measured);
    assert_eq!(S16.status.leds, Status::Verified);
    assert_eq!(S16.status.positions, Status::Unverified);
    assert_eq!(S16.status.overall(), Status::Unverified);
    assert_eq!(S13.status.overall(), Status::Unverified);
    // 20 of 21 inputs verified in M0; Turbo not yet.
    assert_eq!(BOARD.status.inputs, Status::Verified);
}

#[test]
fn lookups() {
    // The COSMOX and the five other Haute42 boards (M4 part F), in
    // directory order.
    assert_eq!(BOARDS.len(), 6);
    assert_eq!(BOARDS[0], &BOARD);
    assert_eq!(BOARD.sticks, &[]);
    assert_eq!(BOARD.status.sticks, None);
    assert_eq!(BOARD.default_model, &S16);
    assert_eq!(BOARD.model("haute42-s13"), Some(&S13));
    assert_eq!(BOARD.input_by_name("up2").unwrap().gpio, 27);
    assert_eq!(BOARD.input(keys::L3B).unwrap().gpio, 26);
    assert_eq!(BOARD.input_by_gpio(2).unwrap().id, keys::UP);
    assert_eq!(BOARD.input(KeyId(200)), None);

    let b1 = S16.key(keys::B1).unwrap();
    assert_eq!(b1.labels.get(Platform::Xbox), Some("A"));
    assert_eq!(b1.labels.get(Platform::Ps), Some("Cross"));
    assert_eq!(b1.labels.get(Platform::Ps3), Some("Cross"));
    assert_eq!(S16.key(keys::LEFT).unwrap().labels.get(Platform::Xbox), None);
    assert_eq!(S16.diameter(Size::Large), 240);
}

/// The big thumb Up key is the only jumbo key, in both models.
#[test]
fn the_thumb_up_key_is_jumbo() {
    for model in [&S16, &S13] {
        let jumbo: Vec<_> = model.keys.iter().filter(|k| k.size == Size::Jumbo).map(|k| k.id).collect();
        assert_eq!(jumbo, [keys::UP], "{}", model.id);
        assert_eq!(model.diameter(Size::Jumbo), 300, "{}", model.id);
        assert_eq!(model.jumbo, Some(300));
    }
    assert_eq!(S16.key(keys::UP).unwrap().gpio, 2);
}

/// The S13: no second L3, and L3 and R3 are small keys in the top row.
/// No Turbo either: GP2040-CE's S13 layout does not draw GPIO 14.
#[test]
fn s13_shape() {
    assert_eq!(S13.keys.len(), 19);
    assert_eq!(S13.key(keys::L3B), None);
    assert_eq!(S13.key(keys::TURBO), None);
    assert_eq!(S13.mask(), BOARD.input_mask() & !(1 << 26 | 1 << 14));
    let small = S13.keys.iter().filter(|k| k.size == Size::Small).count();
    assert_eq!((S13.keys.len() - small, small), (13, 6));
    assert_eq!(S13.key(keys::L3).unwrap().size, Size::Small);
    // Every common key is in every model.
    for model in BOARD.models {
        for key in BOARD.common_keys {
            assert!(model.key(*key).is_some(), "{} lacks key {}", model.id, key.0);
        }
    }
}
