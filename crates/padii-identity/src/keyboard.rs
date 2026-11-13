//! The keyboard, for the PC (tier 1): a HID keyboard whose report is the
//! boot keyboard report, so BIOS/UEFI setup screens and KVM switches read
//! it too (HID 1.11 §4.2, Appendix B.1). Each pad input sends the key of
//! the [`Keymap`].
//!
//! The ID is the pid.codes test PID `1209:0002` (design §8.6).
//!
//! # The report (8 bytes, no report ID)
//!
//! | Byte | Field |
//! |---|---|
//! | 0 | modifiers: bit `n` is usage `0xE0 + n` (LeftControl … RightGUI) |
//! | 1 | reserved, 0 |
//! | 2–7 | up to six key usages (Keyboard/Keypad page), 0 for none |
//!
//! Six keys at once (6KRO), plus any modifiers. With a seventh key, the
//! six key bytes all read `ErrorRollOver` (0x01) and the modifiers stay,
//! as HID 1.11 Appendix C asks; the host keeps the keys it had.
//!
//! # NKRO
//!
//! Not now. With SOCD cleaning there are at most two directions, so a
//! profile needs seven keys (not counting modifiers) at once only for a
//! seven-button chord. An NKRO bitmap report is not the boot report, so it
//! needs a second interface (or a report protocol switch that some hosts
//! get wrong) and more endpoint data each poll. Worth it only if a profile
//! shows the need; then it goes in as a second interface next to this
//! one, which stays for BIOS and KVMs.

use crate::Feedback;
use crate::descriptors::{Descriptors, Device, Endpoint, EndpointKind::Interrupt, Interface};
use crate::hid::{self, CLASS_HID, DT_HID};
use padii_core::{Dpad, Frame};

/// The input report length.
pub const REPORT_LEN: usize = 8;

/// The highest key usage the report descriptor allows in the key array.
/// `0xA4` (ExSel) is the last key usage before the reserved block
/// 0xA5–0xAF (HID Usage Tables §10), so F13–F24 (0x68–0x73) fit; the
/// modifiers (0xE0–0xE7) go in byte 0, never in the array.
pub const MAX_KEY: u8 = 0xA4;

/// `ErrorRollOver`: in every key slot when too many keys are down.
pub const ERROR_ROLL_OVER: u8 = 0x01;

/// The report descriptor: HID 1.11 Appendix E.6 (the example boot
/// keyboard), with one change: the key array's Logical and Usage Maximum
/// are [`MAX_KEY`] instead of 101 (0x65), so F13–F24 and the other keys
/// up to 0xA4 can be sent. The boot report format does not change (byte 2
/// to 7 are still one key usage each).
#[rustfmt::skip]
pub const REPORT_DESCRIPTOR: &[u8] = &[
    0x05, 0x01,       // Usage Page (Generic Desktop)
    0x09, 0x06,       // Usage (Keyboard)
    0xA1, 0x01,       // Collection (Application)
    // Byte 0: the eight modifiers.
    0x05, 0x07,       //   Usage Page (Keyboard/Keypad)
    0x19, 0xE0,       //   Usage Minimum (LeftControl)
    0x29, 0xE7,       //   Usage Maximum (RightGUI)
    0x15, 0x00,       //   Logical Minimum (0)
    0x25, 0x01,       //   Logical Maximum (1)
    0x75, 0x01,       //   Report Size (1)
    0x95, 0x08,       //   Report Count (8)
    0x81, 0x02,       //   Input (Data, Variable, Absolute)
    // Byte 1: reserved.
    0x95, 0x01,       //   Report Count (1)
    0x75, 0x08,       //   Report Size (8)
    0x81, 0x01,       //   Input (Constant)
    // Output: the five LEDs, then 3 bits of padding.
    0x95, 0x05,       //   Report Count (5)
    0x75, 0x01,       //   Report Size (1)
    0x05, 0x08,       //   Usage Page (LEDs)
    0x19, 0x01,       //   Usage Minimum (Num Lock)
    0x29, 0x05,       //   Usage Maximum (Kana)
    0x91, 0x02,       //   Output (Data, Variable, Absolute)
    0x95, 0x01,       //   Report Count (1)
    0x75, 0x03,       //   Report Size (3)
    0x91, 0x01,       //   Output (Constant)
    // Bytes 2-7: the key array.
    0x95, 0x06,       //   Report Count (6)
    0x75, 0x08,       //   Report Size (8)
    0x15, 0x00,       //   Logical Minimum (0)
    0x26, MAX_KEY, 0x00, // Logical Maximum (164): two bytes, as 0xA4 alone is negative
    0x05, 0x07,       //   Usage Page (Keyboard/Keypad)
    0x19, 0x00,       //   Usage Minimum (0)
    0x29, MAX_KEY,    //   Usage Maximum (0xA4)
    0x81, 0x00,       //   Input (Data, Array, Absolute)
    0xC0,             // End Collection
];

const HID_DESCRIPTOR: [u8; 7] = hid::class_descriptor(REPORT_DESCRIPTOR.len());

const DEVICE: Device = Device {
    usb_version: 0x0200,
    class: 0x00,
    subclass: 0x00,
    protocol: 0x00,
    max_packet_size_0: 64,
    vendor_id: 0x1209,
    product_id: 0x0002,
    release: 0x0100,
    manufacturer: "picopadii",
    product: "picopadii Keyboard",
    serial: "",
    max_power_ma: 500,
    self_powered: false,
    remote_wakeup: false,
};

/// The boot keyboard interface (subclass 1, protocol 1; HID 1.11 §4.2,
/// §4.3) with one interrupt IN endpoint of 8 bytes (Appendix B: the boot
/// keyboard report fits one 8-byte packet). The LEDs come as SET_REPORT
/// on EP0, as there is no OUT endpoint (HID 1.11 §7.2.2).
const KEYBOARD: Interface = Interface {
    class: CLASS_HID,
    subclass: 1,
    protocol: 1,
    string: None,
    class_descriptors: &[(DT_HID, &HID_DESCRIPTOR)],
    endpoints: &[Endpoint { address: 0x81, kind: Interrupt, max_packet_size: 8, interval: 1 }],
};

/// The firmware's set (M2 part C): the keyboard and the control channel's
/// vendor interface as interface 1 ([`crate::channel`]), with `bcdUSB`
/// 2.10 for the BOS and its MS OS 2.0 descriptors (WinUSB on interface 1).
pub const DESCRIPTORS: Descriptors = Descriptors {
    device: Device { usb_version: 0x0210, ..DEVICE },
    interfaces: &[KEYBOARD, crate::channel::INTERFACE],
    ms_os_20: Some(&MS_OS_20),
    webusb: false,
    iads: false,
};

/// The MS OS 2.0 set: WinUSB on interface 1.
pub const MS_OS_20: [u8; crate::channel::SET_LEN] = crate::channel::ms_os_20_set(1);

/// The keyboard alone: the build without the vendor interface (the
/// fallback; the channel is then EP0 only).
pub const DESCRIPTORS_NO_CHANNEL: Descriptors =
    Descriptors { device: DEVICE, interfaces: &[KEYBOARD], ms_os_20: None, webusb: false, iads: false };

/// Which key each pad input sends: a Keyboard/Keypad page usage
/// (HID Usage Tables §10), a modifier (0xE0–0xE7), or 0 for none. Keys
/// above [`MAX_KEY`] that are not modifiers are not sent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Keymap {
    /// Up, down, left, right.
    pub dpad: [u8; 4],
    /// By the bit of [`padii_core::Buttons`]: entry `n` is the key of
    /// `Buttons(1 << n)`.
    pub buttons: [u8; 32],
}

/// Keyboard/Keypad page usages (HID Usage Tables 1.4 §10) for the default
/// keymap and the tests.
pub mod key {
    pub const A: u8 = 0x04;
    pub const C: u8 = 0x06;
    pub const E: u8 = 0x08;
    pub const Q: u8 = 0x14;
    pub const R: u8 = 0x15;
    pub const S: u8 = 0x16;
    pub const V: u8 = 0x19;
    pub const W: u8 = 0x1A;
    pub const X: u8 = 0x1B;
    pub const Z: u8 = 0x1D;
    pub const ENTER: u8 = 0x28;
    pub const ESCAPE: u8 = 0x29;
    pub const CAPS_LOCK: u8 = 0x39;
    pub const F1: u8 = 0x3A;
    pub const F2: u8 = 0x3B;
    pub const RIGHT: u8 = 0x4F;
    pub const LEFT: u8 = 0x50;
    pub const DOWN: u8 = 0x51;
    pub const UP: u8 = 0x52;
    pub const LEFT_CONTROL: u8 = 0xE0;
    pub const LEFT_SHIFT: u8 = 0xE1;
    pub const RIGHT_GUI: u8 = 0xE7;
}

/// The default keymap, until the profile gives one: the arrows, and
/// letters on the two rows of the left hand.
pub const DEFAULT_KEYMAP: Keymap = {
    let mut buttons = [0u8; 32];
    buttons[0] = key::Z; // South
    buttons[1] = key::X; // East
    buttons[2] = key::A; // West
    buttons[3] = key::S; // North
    buttons[4] = key::Q; // TL
    buttons[5] = key::W; // TR
    buttons[6] = key::E; // TL2
    buttons[7] = key::R; // TR2
    buttons[8] = key::ESCAPE; // Select
    buttons[9] = key::ENTER; // Start
    buttons[10] = key::C; // ThumbL
    buttons[11] = key::V; // ThumbR
    buttons[12] = key::F1; // Mode
    buttons[13] = key::F2; // Misc1
    Keymap { dpad: [key::UP, key::DOWN, key::LEFT, key::RIGHT], buttons }
};

/// Encodes a frame with the [`DEFAULT_KEYMAP`].
pub fn encode(f: &Frame) -> [u8; REPORT_LEN] {
    encode_with(f, &DEFAULT_KEYMAP)
}

/// Encodes a frame as the 8-byte boot report. Keys go into the array in
/// input order (the D-pad, then the buttons by bit); a key that two
/// inputs send goes once.
pub fn encode_with(f: &Frame, map: &Keymap) -> [u8; REPORT_LEN] {
    let directions = [Dpad::UP, Dpad::DOWN, Dpad::LEFT, Dpad::RIGHT];
    let dpad = directions.iter().zip(map.dpad).filter(|(d, _)| f.dpad.contains(**d)).map(|(_, k)| k);
    let buttons = (0..32).filter(|n| f.buttons.0 & (1 << n) != 0).map(|n| map.buttons[n]);

    let mut report = [0u8; REPORT_LEN];
    let mut keys = 0;
    for k in dpad.chain(buttons) {
        match k {
            0xE0..=0xE7 => report[0] |= 1 << (k - 0xE0),
            0x04..=MAX_KEY if report[2..2 + keys.min(6)].contains(&k) => {}
            0x04..=MAX_KEY => {
                if keys < 6 {
                    report[2 + keys] = k;
                }
                keys += 1;
            }
            // 0 (no key), 1–3 (error codes) and usages outside the
            // descriptor's range.
            _ => {}
        }
    }
    if keys > 6 {
        report[2..].fill(ERROR_ROLL_OVER);
    }
    report
}

/// The LED bits of an output report (SET_REPORT, report type Output):
/// bit 0 Num Lock, 1 Caps Lock, 2 Scroll Lock, 3 Compose, 4 Kana.
pub fn feedback(out: &[u8]) -> Option<Feedback> {
    match out {
        [leds] => Some(Feedback { rumble: None, led: Some(leds & 0x1F) }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use padii_core::Buttons;

    fn frame(buttons: u32, dpad: u8) -> Frame {
        Frame { buttons: Buttons(buttons), dpad: Dpad(dpad), ..Frame::default() }
    }

    #[test]
    fn neutral_is_all_zero() {
        assert_eq!(encode(&Frame::default()), [0; 8]);
    }

    #[test]
    fn default_keys() {
        assert_eq!(encode(&frame(Buttons::SOUTH.0, 0)), [0, 0, key::Z, 0, 0, 0, 0, 0]);
        let r = encode(&frame((Buttons::START | Buttons::NORTH).0, (Dpad::UP.0) | Dpad::RIGHT.0));
        assert_eq!(r, [0, 0, key::UP, key::RIGHT, key::S, key::ENTER, 0, 0]);
    }

    #[test]
    fn modifiers_go_in_byte_0() {
        let mut map = DEFAULT_KEYMAP;
        map.buttons[0] = key::LEFT_SHIFT;
        map.buttons[1] = key::RIGHT_GUI;
        let r = encode_with(&frame((Buttons::SOUTH | Buttons::EAST | Buttons::WEST).0, 0), &map);
        assert_eq!(r, [0x02 | 0x80, 0, key::A, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn six_keys_then_roll_over() {
        let six = frame(0b11_1111, 0);
        assert_eq!(encode(&six)[2..], [key::Z, key::X, key::A, key::S, key::Q, key::W]);
        let mut map = DEFAULT_KEYMAP;
        map.buttons[6] = key::LEFT_CONTROL;
        // Six keys and a modifier: no roll-over.
        assert_eq!(encode_with(&frame(0b111_1111, 0), &map)[..3], [0x01, 0, key::Z]);
        // Seven keys: roll-over, the modifier stays.
        map.buttons[7] = key::R;
        let r = encode_with(&frame(0b1111_1111, 0), &map);
        assert_eq!(r, [0x01, 0, 1, 1, 1, 1, 1, 1]);
    }

    #[test]
    fn a_key_twice_counts_once() {
        let mut map = DEFAULT_KEYMAP;
        map.buttons[1] = key::Z;
        assert_eq!(encode_with(&frame(0b11, 0), &map)[2..4], [key::Z, 0]);
        // Six distinct keys from seven inputs: no roll-over.
        assert_eq!(encode_with(&frame(0b111_1111, 0), &map)[2..], [key::Z, key::A, key::S, key::Q, key::W, key::E]);
    }

    #[test]
    fn keys_outside_the_range_are_dropped() {
        let mut map = DEFAULT_KEYMAP;
        map.buttons[0] = MAX_KEY + 1;
        map.buttons[1] = 0;
        map.buttons[2] = ERROR_ROLL_OVER;
        assert_eq!(encode_with(&frame(0b111, 0), &map), [0; 8]);
    }

    #[test]
    fn led_feedback() {
        assert_eq!(feedback(&[0x02]).unwrap().led, Some(0x02));
        assert_eq!(feedback(&[0xFF]).unwrap().led, Some(0x1F));
        assert_eq!(feedback(&[]), None);
    }
}
