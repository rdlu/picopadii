//! The S16 data for the M0 spike, written by hand.
//!
//! M1 replaces this with `pad-boards` and the S16 model file. The pins
//! and the LED order come from GP2040-CE's `Haute42COSMOX` config and are
//! not verified on the S16 yet (design §6.7: `source: unverified`).

use pad_core::{Action, Buttons, Dpad, PinMap};

/// The input GPIOs, in the order that `main` configures them.
pub const INPUT_PINS: [u8; 20] = [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 16, 17, 18, 19, 20, 21, 26, 27];

pub const PIN_MAP: PinMap = PinMap::empty()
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

/// The number of LEDs in the chain (one under each large key).
pub const LED_COUNT: usize = 16;

/// The GPIO of the key above each LED, in chain order.
pub const LED_PINS: [u8; LED_COUNT] = [5, 3, 4, 2, 10, 11, 12, 13, 6, 7, 8, 9, 27, 18, 19, 26];

/// Held at plug-in: restart into BOOTSEL. S1 + S2 (GP2040-CE GPIO 16 and
/// 17, the Select and Start keys of the top row).
pub const BOOTSEL_AT_BOOT: u64 = 1 << 16 | 1 << 17;

/// Held for [`BOOTSEL_HOLD_MS`] while running: restart into BOOTSEL.
/// S1 + S2 + A1 (GPIO 16, 17, 20).
pub const BOOTSEL_HOTKEY: u64 = 1 << 16 | 1 << 17 | 1 << 20;
pub const BOOTSEL_HOLD_MS: u64 = 2000;

/// `panic-test` builds: held for [`PANIC_TEST_HOLD_MS`], panics, to try
/// the crash record. S1 + S2 + A2 (GPIO 16, 17, 21).
#[cfg(feature = "panic-test")]
pub const PANIC_TEST_KEYS: u64 = 1 << 16 | 1 << 17 | 1 << 21;
#[cfg(feature = "panic-test")]
pub const PANIC_TEST_HOLD_MS: u64 = 2000;

/// The debounce window (design §9.5): presses show at once, releases
/// after this long with no pressed read.
pub const DEBOUNCE_US: u32 = pad_core::debounce::DEFAULT_WINDOW_US;

/// The key scan interval, in µs: a change waits at most this long before
/// it is armed (design §9.6).
pub const SCAN_US: u64 = 50;

/// The OLED's I2C addresses to try, in order. The bus is I2C0 on GPIO 0
/// (SDA) and GPIO 1 (SCL), as in the COSMOX config (not verified).
pub const SCREEN_ADDRESSES: [u8; 2] = [0x3C, 0x3D];

/// One circle per key on the OLED: the GPIO, then the centre (x, y) and
/// the radius in pixels. From GP2040-CE's `Haute42COSMOX` layout
/// "Haute42|COSMOX G16/S16" (`DEFAULT_BOARD_LAYOUT_A_ALT2` and `_B_ALT2`),
/// **not verified**. Its rows start under a status bar of about 13
/// pixels; `screen` moves them down to clear its two text lines.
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
