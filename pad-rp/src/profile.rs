//! The M1 compiled profile: the pin map, the direction settings, the
//! default input mode and the boot keys; and the timing, which stays
//! compiled.
//!
//! Since M2 part D the firmware runs the config from the storage
//! (`config`), and an empty storage gives `padii-config`'s factory default.
//! The constants here are that factory data path as M1 had it: the host
//! tests (`factory_profile.rs`) hold `padii-config`'s factory default equal
//! to them, so a pad with empty storage behaves as M1 did. The firmware
//! itself no longer reads them (hence the `dead_code` allowances), except
//! the learn pin map, the timing and the test combos.
//!
//! Keys are named by their board key ID ([`board::keys`]), not by GPIO,
//! as on the wire (design §6.7).
//!
//! Pure: no hardware types. The host tests in `pad-rp/host-tests`
//! include this file.
#![allow(dead_code, reason = "the factory data path: the host tests read these, the firmware not")]

use crate::board::{self, gpio, keys};
use crate::mode::Mode;
use padii_boards::KeyId;
use padii_core::{Action, Buttons, Dpad, PinMap, PinSample, Settings, SocdMode};

const fn pin(id: KeyId) -> usize {
    gpio(id) as usize
}

/// The pin map: GP2040-CE's default action of each COSMOX pin, as the M0
/// round checked on the S16 (20 of 20 keys).
///
/// Not the Turbo key ([`keys::TURBO`], GPIO 14): there is no turbo yet,
/// and M2 makes it the Fn key. The input loop still reads it, so learn
/// mode reports it (bit 14) and the screen's key map draws it held; in
/// the game modes it sends nothing.
pub const PIN_MAP: PinMap = PinMap::empty()
    .with(pin(keys::UP), Action::Dpad(Dpad::UP))
    .with(pin(keys::DOWN), Action::Dpad(Dpad::DOWN))
    .with(pin(keys::RIGHT), Action::Dpad(Dpad::RIGHT))
    .with(pin(keys::LEFT), Action::Dpad(Dpad::LEFT))
    .with(pin(keys::B1), Action::Button(Buttons::SOUTH))
    .with(pin(keys::B2), Action::Button(Buttons::EAST))
    .with(pin(keys::R2), Action::Button(Buttons::TR2))
    .with(pin(keys::L2), Action::Button(Buttons::TL2))
    .with(pin(keys::B3), Action::Button(Buttons::WEST))
    .with(pin(keys::B4), Action::Button(Buttons::NORTH))
    .with(pin(keys::R1), Action::Button(Buttons::TR))
    .with(pin(keys::L1), Action::Button(Buttons::TL))
    .with(pin(keys::S1), Action::Button(Buttons::SELECT))
    .with(pin(keys::S2), Action::Button(Buttons::START))
    .with(pin(keys::L3), Action::Button(Buttons::THUMBL))
    .with(pin(keys::R3), Action::Button(Buttons::THUMBR))
    .with(pin(keys::A1), Action::Button(Buttons::MODE))
    .with(pin(keys::A2), Action::Button(Buttons::MISC1))
    .with(pin(keys::L3B), Action::Button(Buttons::THUMBL))
    .with(pin(keys::UP2), Action::Dpad(Dpad::UP));

/// The pin map of learn mode: none. The learn identity sends the
/// debounced pins themselves, so `map` and the direction stages have
/// nothing to do, and the frame stays neutral.
pub const LEARN_PIN_MAP: PinMap = PinMap::empty();

/// The pin map to run in `mode`. Chosen once, before the input loop.
pub const fn pin_map_for(mode: Mode) -> &'static PinMap {
    match mode {
        Mode::Learn => &LEARN_PIN_MAP,
        _ => &PIN_MAP,
    }
}

/// The M1 profile's number and name (the factory slot 0 and its meta).
pub const PROFILE: u8 = 1;
pub const PROFILE_NAME: &str = "Default";

/// The direction stages: SOCD last wins (owner, 2026-10-25), the D-pad as
/// the D-pad, no 4-way, no invert. [`settings_for`] adapts it to the host.
pub const SETTINGS: Settings = Settings { socd: SocdMode::LastWins, ..Settings::new() };

/// The settings to run in `mode`: SOCD "off" becomes neutral on a host
/// that needs clean directions ([`Mode::host_needs_clean_socd`]).
pub const fn settings_for(mode: Mode) -> Settings {
    Settings { socd: SETTINGS.socd.for_host(mode.host_needs_clean_socd()), ..SETTINGS }
}

/// The debounce window (design §9.5): presses show at once, releases
/// after this long with no pressed read.
pub const DEBOUNCE_US: u32 = padii_core::debounce::DEFAULT_WINDOW_US;

/// The key scan interval, in µs: a change waits at most this long before
/// it is armed (design §9.6).
pub const SCAN_US: u64 = 50;

/// The input mode when no boot key is held.
pub const DEFAULT_MODE: Mode = Mode::XInput;

/// The boot keys (configuration §7.4; owner, 2026-10-30): hold one key
/// at plug-in to start in its mode for this boot. B1 is the Switch Pro,
/// L2 the HORI pad, R1 XInput++; B4 stays free. B2, B3 and R2 are where
/// the GP2040-CE defaults put the same kinds of mode (B2 XInput, B3 the
/// HID mode it calls DInput, R2 keyboard), so a player coming from the
/// fork keeps the habit. None is S1, S2, A1 or A2, the keys of the BOOTSEL and
/// panic-test combos, and all are common keys of the board (every model
/// has them).
///
/// R3 is learn mode. It is outside the eight keys that GP2040-CE reads
/// at boot (B1–B4, L1, L2, R1, R2), so the platform modes keep those
/// keys (B4 and L1 stay free for platform modes to come). It is a thumb
/// key on the S16 and a top-row key on the S13, so it is not held by
/// accident at plug-in, and it is a common key.
///
/// The firmware reads the boot keys from the global settings
/// (`config::boot_key`); this table and [`boot_mode`] are the factory
/// set that the host tests compare with.
pub const BOOT_KEYS: [(KeyId, Mode); 7] = [
    (keys::B1, Mode::SwitchPro),
    (keys::B2, Mode::XInput),
    (keys::B3, Mode::Hid),
    (keys::L2, Mode::Switch),
    (keys::R1, Mode::XInputPlus),
    (keys::R2, Mode::Keyboard),
    (keys::R3, Mode::Learn),
];

/// The mode for the keys held at plug-in. One boot key held: its mode.
/// None, or several boot keys at once: the default. Keys that are not
/// boot keys do not count.
pub fn boot_mode(held: PinSample) -> Mode {
    let mut chosen = None;
    for (key, mode) in BOOT_KEYS {
        if held.is_pressed(pin(key)) {
            if chosen.is_some() {
                return DEFAULT_MODE;
            }
            chosen = Some(mode);
        }
    }
    chosen.unwrap_or(DEFAULT_MODE)
}

/// The capture key (2026-11-11, `capture/mod.rs`): held at plug-in, it
/// arms a capture of what the host does to the device side, in the mode
/// of that boot. With a boot key it is that key's mode (B1 + L3 the
/// Switch Pro, B2 + L3 XInput, …); alone, the mode at plug-in. L3 (the
/// key above X, B3; not L3b): not a factory boot key, in no combo
/// (BOOTSEL, the test builds'), a common key of every model, and on the
/// S16 next to the boot keys' columns, so one hand holds both.
pub const CAPTURE_KEY: KeyId = keys::L3;
pub const CAPTURE_AT_BOOT: u64 = board::BOARD.mask(&[CAPTURE_KEY]);

/// What arms a capture for this boot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CaptureArm {
    /// No capture.
    Off,
    /// The capture key held at plug-in.
    Key,
    /// The arm marker on the flash (`ArmCapture`, the menu): the arming
    /// erases it.
    Marker,
}

/// A capture for this boot: the capture key held at plug-in or the arm
/// marker on the flash (`marker`). Never in learn mode, and only at a
/// plug-in: not after a restart or a crash (the keys there are not boot
/// keys, and the marker waits for the next plug-in).
pub const fn capture_armed(held: PinSample, mode: Mode, after_reset: bool, marker: bool) -> CaptureArm {
    if after_reset || matches!(mode, Mode::Learn) {
        CaptureArm::Off
    } else if CAPTURE_AT_BOOT != 0 && held.0 & CAPTURE_AT_BOOT == CAPTURE_AT_BOOT {
        CaptureArm::Key
    } else if marker {
        CaptureArm::Marker
    } else {
        CaptureArm::Off
    }
}

/// `panic-test` builds: held for [`PANIC_TEST_HOLD_MS`], panics, to try
/// the crash record. S1 + S2 + A2.
pub const PANIC_TEST_KEYS: u64 = board::BOARD.mask(&[keys::S1, keys::S2, keys::A2]);
pub const PANIC_TEST_HOLD_MS: u64 = 2000;

/// `storage-test` builds: held for [`STORAGE_TEST_HOLD_MS`], saves the
/// test counter again and again while held (`storage::request_save`). S2 + A2: the BOOTSEL
/// combo (S1 + S2 + A1) has no A2.
pub const STORAGE_TEST_KEYS: u64 = board::BOARD.mask(&[keys::S2, keys::A2]);
pub const STORAGE_TEST_HOLD_MS: u64 = 1000;

/// `stall-test` builds (with `core1-watch`): held for
/// [`STALL_TEST_HOLD_MS`], core 1 stops in a busy loop, and the core 1
/// stall watch fires (design §6.5.1). S1 + A2: not in a BOOTSEL combo.
pub const STALL_TEST_KEYS: u64 = board::BOARD.mask(&[keys::S1, keys::A2]);
/// `stall-test` builds: held for [`STALL_TEST_HOLD_MS`], the config
/// service stops; the watch fires at the next channel request. A1 + A2.
pub const STALL_TEST_CHANNEL_KEYS: u64 = board::BOARD.mask(&[keys::A1, keys::A2]);
pub const STALL_TEST_HOLD_MS: u64 = 2000;
