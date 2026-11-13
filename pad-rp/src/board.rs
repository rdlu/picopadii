//! The board and the model of this build, from `padii-boards` (design
//! §6.7): the input GPIOs, the LED chain, the screen bus and the BOOTSEL
//! keys. The firmware reads the hardware facts only from here.
//!
//! The COSMOX board and the S16 model; the data was checked on the S16
//! in the M0 round (`crates/padii-boards/boards/haute42-cosmox/`). What the
//! player chooses (the pin map, the timing, the input mode) is in
//! [`crate::profile`].
//!
//! Pure data and const fns, no hardware types: the host tests in
//! `pad-rp/host-tests` include this file.

use padii_boards::KeyId;
pub use padii_boards::haute42_cosmox::{BOARD, INPUT_GPIOS, LED_COUNT, S16 as MODEL, keys};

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

/// The GPIO of the key above each LED, in chain order. Since M3 the
/// lights take each key's LEDs from `padii_lights::Layout`; the host tests
/// hold this against the M0 round.
#[allow(dead_code, reason = "the host tests read it, the firmware not since M3")]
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

/// The analog sticks of the board (design §6.7). None on the COSMOX:
/// the input loop's stick code is behind [`HAS_STICKS`], a const, so it
/// costs nothing there.
pub const STICKS: &[padii_boards::Stick] = BOARD.sticks;
pub const HAS_STICKS: bool = !STICKS.is_empty();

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
/// the LED data pin 28, the free measure pin 22, and the host port's 23
/// and 24. The board data must agree, and no input may take them.
pub const SCREEN_I2C: (u8, u8, u8) = (0, 0, 1);
pub const LED_PIN: u8 = 28;
pub const MEASURE_PIN: u8 = 22;
/// The host port's D+ and D- (`host_port.rs`, the `host-port` build:
/// PIO0 takes them by type). The board must reserve both.
pub const HOST_PORT: (u8, u8) = (23, 24);

const fn reserved(pin: u8) -> bool {
    let mut i = 0;
    while i < BOARD.reserved.len() {
        if BOARD.reserved[i] == pin {
            return true;
        }
        i += 1;
    }
    false
}

const _: () = {
    let s = BOARD.screen;
    assert!(s.i2c == SCREEN_I2C.0 && s.sda == SCREEN_I2C.1 && s.scl == SCREEN_I2C.2, "screen bus");
    assert!(BOARD.leds.pin == LED_PIN, "LED pin");
    assert!(matches!(BOARD.leds.order, padii_boards::ColorOrder::Grb), "LED colour order");
    assert!(reserved(HOST_PORT.0) && reserved(HOST_PORT.1), "the host port's pins are not reserved");
    let typed = 1u64 << SCREEN_I2C.1
        | 1 << SCREEN_I2C.2
        | 1 << LED_PIN
        | 1 << MEASURE_PIN
        | 1 << HOST_PORT.0
        | 1 << HOST_PORT.1;
    assert!(INPUT_MASK & typed == 0, "an input on a typed pin");
    // The ADC takes the stick pins by number (`adc.rs`): none may be a
    // typed pin or an input.
    let mut i = 0;
    while i < STICKS.len() {
        let pins = 1u64 << STICKS[i].x.gpio | 1 << STICKS[i].y.gpio;
        assert!(pins & (typed | INPUT_MASK) == 0, "a stick on a typed pin or an input");
        i += 1;
    }
    // The input loop reads GPIO bank 0 in one word.
    assert!(INPUT_MASK >> 32 == 0, "an input above GPIO 31");
};
