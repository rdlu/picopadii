//! The board and the model of this build, from `pad-boards` (design
//! §6.7): the input GPIOs, the LED chain, the screen bus and the BOOTSEL
//! keys. The firmware reads the hardware facts only from here.
//!
//! The COSMOX board and the S16 model; the data was checked on the S16
//! in the M0 round (`crates/pad-boards/boards/haute42-cosmox/`). What the
//! player chooses (the pin map, the timing, the input mode) is in
//! [`crate::profile`].
//!
//! Pure data and const fns, no hardware types: the host tests in
//! `pad-rp/host-tests` include this file.

use pad_boards::KeyId;
pub use pad_boards::haute42_cosmox::{BOARD, INPUT_GPIOS, LED_COUNT, S16 as MODEL, keys};

/// The GPIO of a key of the board. A key that the board does not have
/// fails the build (in a const) or panics.
pub const fn gpio(id: KeyId) -> u8 {
    match BOARD.input(id) {
        Some(input) => input.gpio,
        None => panic!("no such key on the board"),
    }
}

/// The GPIO mask of the inputs, as a pin sample sees them.
pub const INPUT_MASK: u64 = BOARD.input_mask();

/// The GPIO of the key above each LED, in chain order.
pub const LED_PINS: [u8; LED_COUNT] = {
    let mut pins = [0u8; LED_COUNT];
    let mut i = 0;
    while i < LED_COUNT {
        pins[i] = match MODEL.led_gpio(i as u8) {
            Some(gpio) => gpio,
            None => panic!("an LED with no key above it"),
        };
        i += 1;
    }
    pins
};

/// Held at plug-in: restart into BOOTSEL (S1 + S2 on the COSMOX).
pub const BOOTSEL_AT_BOOT: u64 = BOARD.bootsel_at_boot_mask();

/// Held for [`BOOTSEL_HOLD_MS`] while running: restart into BOOTSEL
/// (S1 + S2 + A1 on the COSMOX).
pub const BOOTSEL_HOTKEY: u64 = BOARD.bootsel_hotkey_mask();
pub const BOOTSEL_HOLD_MS: u64 = BOARD.bootsel.hold_ms as u64;

/// The OLED's I2C addresses to try, in order.
pub const SCREEN_ADDRESSES: [u8; BOARD.screen.addresses.len()] = {
    let mut out = [0u8; BOARD.screen.addresses.len()];
    let mut i = 0;
    while i < out.len() {
        out[i] = BOARD.screen.addresses[i];
        i += 1;
    }
    out
};

/// The GPIOs that `main` takes as typed peripherals (the HAL types fix
/// them at build time): the screen's I2C0 on GPIO 0 (SDA) and 1 (SCL),
/// the LED data pin 28, and the free measure pin 22. The board data must
/// agree, and no input may take them.
pub const SCREEN_I2C: (u8, u8, u8) = (0, 0, 1);
pub const LED_PIN: u8 = 28;
pub const MEASURE_PIN: u8 = 22;

const _: () = {
    let s = BOARD.screen;
    assert!(s.i2c == SCREEN_I2C.0 && s.sda == SCREEN_I2C.1 && s.scl == SCREEN_I2C.2, "screen bus");
    assert!(BOARD.leds.pin == LED_PIN, "LED pin");
    assert!(matches!(BOARD.leds.order, pad_boards::ColorOrder::Grb), "LED colour order");
    let typed = 1u64 << SCREEN_I2C.1 | 1 << SCREEN_I2C.2 | 1 << LED_PIN | 1 << MEASURE_PIN;
    assert!(INPUT_MASK & typed == 0, "an input on a typed pin");
    // The input loop reads GPIO bank 0 in one word.
    assert!(INPUT_MASK >> 32 == 0, "an input above GPIO 31");
};

/// One circle per key on the OLED: the GPIO, then the centre (x, y) and
/// the radius in pixels. From GP2040-CE's `Haute42COSMOX` layout
/// "Haute42|COSMOX G16/S16" (`DEFAULT_BOARD_LAYOUT_A_ALT2` and `_B_ALT2`);
/// checked on the S16 in the M0 round. The S16 model file has the same
/// positions in mm (`crates/pad-boards/tests/s16.rs`); the main screen
/// (pad-screen) will draw from those. Its rows start under a status bar
/// of about 13 pixels; `screen` moves them down to clear its two text
/// lines.
pub const SCREEN_KEYS: [(u8, i32, i32, u32); 20] = [
    // Left: the directions, L3, R3, and the small keys of the top row.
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
    // Right: the eight action keys.
    (10, 59, 27, 4),
    (11, 69, 25, 4),
    (12, 79, 25, 4),
    (13, 89, 27, 4),
    (6, 59, 37, 4),
    (7, 69, 35, 4),
    (8, 79, 35, 4),
    (9, 89, 37, 4),
];
