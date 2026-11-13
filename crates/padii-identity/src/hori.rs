//! Switch (HORI): a wired pad that the Nintendo Switch takes with no
//! handshake, the HORI Pokkén Tournament (DX) Pro Pad, `0F0D:0092`.
//!
//! # Where each byte comes from
//!
//! No byte dump of a real Pokkén pad is public that we could find, so this
//! identity is built from three independent sources and the specs:
//!
//! 1. **progmem/Switch-Fightstick** (`Descriptors.c`, `Joystick.h`, 2017):
//!    the first open firmware that the Switch 1 took as this pad. It gives
//!    the IDs, the strings, one HID interface with an interrupt IN and an
//!    interrupt OUT endpoint, and the report descriptor below, which it
//!    says it widened from HORI's to 16 buttons ("The Switch will make use
//!    of 14 of those buttons"). brianuuu/AutoController_swsh (README) says
//!    the stock descriptor has every button but Home and Capture, which
//!    the widened one adds.
//! 2. **SDL** (`src/joystick/hidapi/SDL_hidapi_switch.c`,
//!    `HandleInputOnlyControllerState`; `0F0D:0092` is a
//!    `k_eControllerType_SwitchInputOnlyController` in
//!    `controller_list.h`): an independent host reading the same 8-byte
//!    report: byte 0 `0x01` Y, `0x02` B, `0x04` A, `0x08` X, `0x10` L,
//!    `0x20` R, `0x40` ZL, `0x80` ZR; byte 1 `0x01` Minus, `0x02` Plus,
//!    `0x04` L-stick, `0x08` R-stick, `0x10` Home, `0x20` Capture; byte 2
//!    the hat 0–7 from up, clockwise, anything else centred; bytes 3–6 the
//!    sticks, 0–255.
//! 3. **GP2040-CE** (`headers/drivers/switch/SwitchDescriptors.h`), read
//!    as a skeptical reference: the same report descriptor, byte for byte
//!    (86 bytes), the same IDs and strings and no serial number, but 1 ms
//!    endpoints, OUT before IN.
//!
//! Each item of [`REPORT_DESCRIPTOR`] is checked against HID 1.11 §6.2.2
//! (the item encoding) in its comment, and the host tests parse it.
//!
//! Choices of ours, which the real Switch must confirm:
//!
//! - `bInterval` 1 (1 ms) on both endpoints. Switch-Fightstick uses 5; the
//!   console polls at its own rate (often said to be 8 ms; not measured
//!   here), so 1 only lets it poll as fast as it wants.
//! - No serial string (`iSerialNumber` 0), as Switch-Fightstick.
//! - The 8-byte OUT report is read and dropped. Switch-Fightstick calls it
//!   a mirror of the inputs; nothing is known to need an answer.
//!
//! # The report (8 bytes, no report ID)
//!
//! | Byte | Field |
//! |---|---|
//! | 0 | Y, B, A, X, L, R, ZL, ZR (bit 0 first) |
//! | 1 | Minus, Plus, L-stick, R-stick, Home, Capture; bits 6–7 unused buttons 15–16 |
//! | 2 | hat in bits 0–3: 0 up, clockwise, 8 centred; bits 4–7 constant 0 |
//! | 3, 4 | left stick X, Y: 0 left/up, 0x80 centre, 0xFF right/down |
//! | 5, 6 | right stick X, Y (usages Z, Rz) |
//! | 7 | vendor byte, 0 |
//!
//! The logical buttons go by position, as the Switch's face buttons sit:
//! South is B, East is A, West is Y, North is X.

use crate::descriptors::{Descriptors, Device, Endpoint, EndpointKind::Interrupt, Interface};
use crate::hid::{self, CLASS_HID, DT_HID};
use padii_core::{Buttons, Frame};

/// The input report length.
pub const REPORT_LEN: usize = 8;
/// The output report length.
pub const OUT_REPORT_LEN: usize = 8;

/// The Switch button bits of bytes 0 and 1, little endian
/// (Switch-Fightstick `Joystick.h`, SDL `HandleInputOnlyControllerState`).
pub mod button {
    pub const Y: u16 = 1 << 0;
    pub const B: u16 = 1 << 1;
    pub const A: u16 = 1 << 2;
    pub const X: u16 = 1 << 3;
    pub const L: u16 = 1 << 4;
    pub const R: u16 = 1 << 5;
    pub const ZL: u16 = 1 << 6;
    pub const ZR: u16 = 1 << 7;
    pub const MINUS: u16 = 1 << 8;
    pub const PLUS: u16 = 1 << 9;
    pub const LSTICK: u16 = 1 << 10;
    pub const RSTICK: u16 = 1 << 11;
    pub const HOME: u16 = 1 << 12;
    pub const CAPTURE: u16 = 1 << 13;
}

/// The report descriptor (Switch-Fightstick `JoystickReport`).
#[rustfmt::skip]
pub const REPORT_DESCRIPTOR: &[u8] = &[
    0x05, 0x01,       // Usage Page (Generic Desktop)
    0x09, 0x05,       // Usage (Game Pad)
    0xA1, 0x01,       // Collection (Application)
    // Bytes 0-1: 16 buttons.
    0x15, 0x00,       //   Logical Minimum (0)
    0x25, 0x01,       //   Logical Maximum (1)
    0x35, 0x00,       //   Physical Minimum (0)
    0x45, 0x01,       //   Physical Maximum (1)
    0x75, 0x01,       //   Report Size (1)
    0x95, 0x10,       //   Report Count (16)
    0x05, 0x09,       //   Usage Page (Button)
    0x19, 0x01,       //   Usage Minimum (Button 1)
    0x29, 0x10,       //   Usage Maximum (Button 16)
    0x81, 0x02,       //   Input (Data, Variable, Absolute)
    // Byte 2: the hat, then a constant nibble.
    0x05, 0x01,       //   Usage Page (Generic Desktop)
    0x25, 0x07,       //   Logical Maximum (7)
    0x46, 0x3B, 0x01, //   Physical Maximum (315)
    0x75, 0x04,       //   Report Size (4)
    0x95, 0x01,       //   Report Count (1)
    0x65, 0x14,       //   Unit (English Rotation: degrees)
    0x09, 0x39,       //   Usage (Hat Switch)
    0x81, 0x42,       //   Input (Data, Variable, Absolute, Null State)
    0x65, 0x00,       //   Unit (None)
    0x95, 0x01,       //   Report Count (1)
    0x81, 0x01,       //   Input (Constant)
    // Bytes 3-6: the sticks.
    0x26, 0xFF, 0x00, //   Logical Maximum (255)
    0x46, 0xFF, 0x00, //   Physical Maximum (255)
    0x09, 0x30,       //   Usage (X)
    0x09, 0x31,       //   Usage (Y)
    0x09, 0x32,       //   Usage (Z)
    0x09, 0x35,       //   Usage (Rz)
    0x75, 0x08,       //   Report Size (8)
    0x95, 0x04,       //   Report Count (4)
    0x81, 0x02,       //   Input (Data, Variable, Absolute)
    // Byte 7: one vendor byte.
    0x06, 0x00, 0xFF, //   Usage Page (Vendor Defined 0xFF00)
    0x09, 0x20,       //   Usage (0x20)
    0x95, 0x01,       //   Report Count (1)
    0x81, 0x02,       //   Input (Data, Variable, Absolute)
    // The 8-byte output report.
    0x0A, 0x21, 0x26, //   Usage (0x2621)
    0x95, 0x08,       //   Report Count (8)
    0x91, 0x02,       //   Output (Data, Variable, Absolute)
    0xC0,             // End Collection
];

const HID_DESCRIPTOR: [u8; 7] = hid::class_descriptor(REPORT_DESCRIPTOR.len());

const DEVICE: Device = Device {
    usb_version: 0x0200,
    class: 0x00,
    subclass: 0x00,
    protocol: 0x00,
    max_packet_size_0: 64,
    vendor_id: 0x0F0D,
    product_id: 0x0092,
    release: 0x0100,
    manufacturer: "HORI CO.,LTD.",
    product: "POKKEN CONTROLLER",
    serial: "",
    max_power_ma: 500,
    self_powered: false,
    remote_wakeup: false,
};

/// One HID interface (not boot), interrupt IN and OUT, 64 bytes each.
const PAD: Interface = Interface {
    class: CLASS_HID,
    subclass: 0,
    protocol: 0,
    string: None,
    class_descriptors: &[(DT_HID, &HID_DESCRIPTOR)],
    endpoints: &[
        Endpoint { address: 0x81, kind: Interrupt, max_packet_size: 64, interval: 1 },
        Endpoint { address: 0x02, kind: Interrupt, max_packet_size: 64, interval: 1 },
    ],
};

pub const DESCRIPTORS: Descriptors =
    Descriptors { device: DEVICE, interfaces: &[PAD], ms_os_20: None, webusb: false, iads: false };

/// Logical button to Switch bit.
const BUTTONS: [(Buttons, u16); 14] = [
    (Buttons::SOUTH, button::B),
    (Buttons::EAST, button::A),
    (Buttons::WEST, button::Y),
    (Buttons::NORTH, button::X),
    (Buttons::TL, button::L),
    (Buttons::TR, button::R),
    (Buttons::TL2, button::ZL),
    (Buttons::TR2, button::ZR),
    (Buttons::SELECT, button::MINUS),
    (Buttons::START, button::PLUS),
    (Buttons::THUMBL, button::LSTICK),
    (Buttons::THUMBR, button::RSTICK),
    (Buttons::MODE, button::HOME),
    (Buttons::MISC1, button::CAPTURE),
];

/// Encodes a frame as the 8-byte input report. ZL and ZR are digital on
/// the Switch: only the TL2 and TR2 buttons press them, the analog
/// trigger values of the frame are not used.
pub fn encode(f: &Frame) -> [u8; REPORT_LEN] {
    let bits = BUTTONS.iter().filter(|(b, _)| f.buttons.contains(*b)).fold(0u16, |acc, (_, s)| acc | s);
    let [b0, b1] = bits.to_le_bytes();
    let [lx, ly, rx, ry] = sticks(f);
    [b0, b1, hid::hat(f.dpad), lx, ly, rx, ry, 0]
}

/// The stick bytes: left X, Y, right X, Y.
fn sticks(f: &Frame) -> [u8; 4] {
    [hid::axis8(f.left.0), hid::axis8(f.left.1), hid::axis8(f.right.0), hid::axis8(f.right.1)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use padii_core::Dpad;

    #[test]
    fn neutral() {
        assert_eq!(encode(&Frame::default()), [0, 0, 8, 0x80, 0x80, 0x80, 0x80, 0]);
    }

    #[test]
    fn button_table() {
        let cases: [(Buttons, [u8; 2]); 14] = [
            (Buttons::WEST, [0x01, 0]),
            (Buttons::SOUTH, [0x02, 0]),
            (Buttons::EAST, [0x04, 0]),
            (Buttons::NORTH, [0x08, 0]),
            (Buttons::TL, [0x10, 0]),
            (Buttons::TR, [0x20, 0]),
            (Buttons::TL2, [0x40, 0]),
            (Buttons::TR2, [0x80, 0]),
            (Buttons::SELECT, [0, 0x01]),
            (Buttons::START, [0, 0x02]),
            (Buttons::THUMBL, [0, 0x04]),
            (Buttons::THUMBR, [0, 0x08]),
            (Buttons::MODE, [0, 0x10]),
            (Buttons::MISC1, [0, 0x20]),
        ];
        for (b, want) in cases {
            assert_eq!(encode(&Frame { buttons: b, ..Frame::default() })[..2], want, "{b:?}");
        }
    }

    #[test]
    fn hat_sticks_and_analog_triggers() {
        let f = Frame {
            dpad: Dpad::LEFT,
            left: (0xFFFF, 0),
            right: (0x8000, 0x4000),
            left_trigger: 0xFF,
            ..Frame::default()
        };
        assert_eq!(encode(&f), [0, 0, 6, 0xFF, 0x00, 0x80, 0x40, 0]);
    }
}
