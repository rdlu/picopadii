//! The HID gamepad ("DInput"), for the PC (tier 1): a plain HID game pad
//! that needs no driver on Windows (the HID class driver, DirectInput,
//! Windows.Gaming.Input), Linux (`hid-generic`, then `hid-input` to
//! evdev), macOS, and SDL and Steam on top of them.
//!
//! The ID is the pid.codes test PID `1209:0001` (design §8.6).
//!
//! # The report (9 bytes, no report ID)
//!
//! | Byte | Bits | Field |
//! |---|---|---|
//! | 0 | 0–7 | buttons: South, East, West, North, TL, TR, TL2, TR2 |
//! | 1 | 0–5 | buttons: Select, Start, Mode, ThumbL, ThumbR, Misc1; bits 6–7 padding |
//! | 2 | 0–3 | hat: 0 up, clockwise, 8 centred; bits 4–7 padding |
//! | 3, 4 | | left stick X, Y: 0 left/up, 0x80 centre, 0xFF right/down |
//! | 5, 6 | | right stick X, Y (usages Rx, Ry) |
//! | 7, 8 | | left trigger (Z), right trigger (Rz): 0 released, 0xFF full |
//!
//! # Why these usages
//!
//! The button usages are not 1–14 in a row. Linux maps button usage `n`
//! of a Game Pad application to the key code `BTN_GAMEPAD + n - 1` for
//! `n` ≤ 16, then to `BTN_TRIGGER_HAPPY` (drivers/hid/hid-input.c,
//! `hidinput_configure_usage`, `case HID_UP_BUTTON`). So each logical
//! button takes the usage that lands on its Linux gamepad code
//! (Documentation/input/gamepad.rst), the same codes as xpad gives an
//! Xbox 360 pad:
//!
//! | Logical | Usage | evdev |
//! |---|---|---|
//! | South | 1 | `BTN_SOUTH` 0x130 |
//! | East | 2 | `BTN_EAST` 0x131 |
//! | West | 4 | `BTN_X` 0x133 |
//! | North | 5 | `BTN_Y` 0x134 |
//! | TL, TR | 7, 8 | `BTN_TL`, `BTN_TR` |
//! | TL2, TR2 | 9, 10 | `BTN_TL2`, `BTN_TR2` |
//! | Select, Start, Mode | 11, 12, 13 | `BTN_SELECT`, `BTN_START`, `BTN_MODE` |
//! | ThumbL, ThumbR | 14, 15 | `BTN_THUMBL`, `BTN_THUMBR` |
//! | Misc1 | 17 | `BTN_TRIGGER_HAPPY1` 0x2C0 |
//!
//! West and North follow xpad (Xbox X is `BTN_X`, Xbox Y is `BTN_Y`), not
//! the `BTN_WEST`/`BTN_NORTH` aliases of the header, because SDL's guess
//! for an evdev pad that is not Sony's reads X from `BTN_X` and Y from
//! `BTN_Y` (src/joystick/linux/SDL_sysjoystick.c,
//! `LINUX_JoystickGetGamepadMapping`). Usages 3 (`BTN_C`), 6 (`BTN_Z`)
//! and 16 are skipped; a usage list (one Usage item per bit) is how a
//! report descriptor names bits that are not in a row (HID 1.11
//! §6.2.2.8: the usages are given to the fields in order). Hosts that
//! number buttons by index see buttons 1–14 with no gap; the button
//! numbers on Windows are not checked yet.
//!
//! The axes follow the same convention: left stick `ABS_X`/`ABS_Y`, right
//! stick `ABS_RX`/`ABS_RY`, triggers `ABS_Z`/`ABS_RZ` (hid-input maps
//! Generic Desktop 0x30–0x35 to `ABS_X`–`ABS_RZ`). SDL's guess takes the
//! right stick from `ABS_RX`/`ABS_RY` and the triggers from `ABS_Z`/
//! `ABS_RZ` when there is no `ABS_HAT2*` or `ABS_GAS`/`ABS_BRAKE`. A
//! digital TL2/TR2 sets both its button and a full trigger, as XInput
//! does.

use crate::descriptors::{Descriptors, Device, Endpoint, EndpointKind::Interrupt, Interface};
use crate::hid::{self, CLASS_HID, DT_HID};
use padii_core::{Buttons, Frame};

/// The input report length.
pub const REPORT_LEN: usize = 9;

/// The report descriptor. Item encoding: HID 1.11 §6.2.2 (short items:
/// one prefix byte `tag << 4 | type << 2 | size`, then 0, 1, 2 or 4 data
/// bytes, little endian; signed for Logical and Physical Min/Max, so 255
/// needs two bytes).
#[rustfmt::skip]
pub const REPORT_DESCRIPTOR: &[u8] = &[
    0x05, 0x01,       // Usage Page (Generic Desktop)
    0x09, 0x05,       // Usage (Game Pad)
    0xA1, 0x01,       // Collection (Application)
    // Bytes 0-1: 14 buttons, then 2 bits of padding.
    0x05, 0x09,       //   Usage Page (Button)
    0x15, 0x00,       //   Logical Minimum (0)
    0x25, 0x01,       //   Logical Maximum (1)
    0x75, 0x01,       //   Report Size (1)
    0x95, 0x0E,       //   Report Count (14)
    0x09, 0x01,       //   Usage (Button 1)  South
    0x09, 0x02,       //   Usage (Button 2)  East
    0x09, 0x04,       //   Usage (Button 4)  West
    0x09, 0x05,       //   Usage (Button 5)  North
    0x09, 0x07,       //   Usage (Button 7)  TL
    0x09, 0x08,       //   Usage (Button 8)  TR
    0x09, 0x09,       //   Usage (Button 9)  TL2
    0x09, 0x0A,       //   Usage (Button 10) TR2
    0x09, 0x0B,       //   Usage (Button 11) Select
    0x09, 0x0C,       //   Usage (Button 12) Start
    0x09, 0x0D,       //   Usage (Button 13) Mode
    0x09, 0x0E,       //   Usage (Button 14) ThumbL
    0x09, 0x0F,       //   Usage (Button 15) ThumbR
    0x09, 0x11,       //   Usage (Button 17) Misc1
    0x81, 0x02,       //   Input (Data, Variable, Absolute)
    0x95, 0x02,       //   Report Count (2)
    0x81, 0x03,       //   Input (Constant, Variable, Absolute): padding
    // Byte 2: the hat in the low nibble, then 4 bits of padding.
    0x05, 0x01,       //   Usage Page (Generic Desktop)
    0x25, 0x07,       //   Logical Maximum (7)
    0x35, 0x00,       //   Physical Minimum (0)
    0x46, 0x3B, 0x01, //   Physical Maximum (315)
    0x65, 0x14,       //   Unit (English Rotation: degrees)
    0x75, 0x04,       //   Report Size (4)
    0x95, 0x01,       //   Report Count (1)
    0x09, 0x39,       //   Usage (Hat Switch)
    0x81, 0x42,       //   Input (Data, Variable, Absolute, Null State)
    0x65, 0x00,       //   Unit (None)
    0x45, 0x00,       //   Physical Maximum (0): physical = logical again
    0x81, 0x03,       //   Input (Constant, Variable, Absolute): padding
    // Bytes 3-8: six 8-bit axes.
    0x26, 0xFF, 0x00, //   Logical Maximum (255)
    0x75, 0x08,       //   Report Size (8)
    0x95, 0x06,       //   Report Count (6)
    0x09, 0x30,       //   Usage (X)   left stick
    0x09, 0x31,       //   Usage (Y)
    0x09, 0x33,       //   Usage (Rx)  right stick
    0x09, 0x34,       //   Usage (Ry)
    0x09, 0x32,       //   Usage (Z)   left trigger
    0x09, 0x35,       //   Usage (Rz)  right trigger
    0x81, 0x02,       //   Input (Data, Variable, Absolute)
    0xC0,             // End Collection
];

const HID_DESCRIPTOR: [u8; 7] = hid::class_descriptor(REPORT_DESCRIPTOR.len());

const DEVICE: Device = Device {
    usb_version: 0x0200,
    // Class at the interface (USB 2.0 §9.6.1).
    class: 0x00,
    subclass: 0x00,
    protocol: 0x00,
    max_packet_size_0: 64,
    vendor_id: 0x1209,
    product_id: 0x0001,
    release: 0x0100,
    manufacturer: "picopadii",
    product: "picopadii",
    serial: "",
    max_power_ma: 500,
    self_powered: false,
    remote_wakeup: false,
};

/// One HID interface, not boot (subclass 0, protocol 0), with one
/// interrupt IN endpoint polled each 1 ms. No OUT endpoint: the pad takes
/// no output reports.
const GAMEPAD: Interface = Interface {
    class: CLASS_HID,
    subclass: 0,
    protocol: 0,
    string: None,
    class_descriptors: &[(DT_HID, &HID_DESCRIPTOR)],
    endpoints: &[Endpoint { address: 0x81, kind: Interrupt, max_packet_size: 64, interval: 1 }],
};

/// The firmware's set (M2 part C): the gamepad and the control channel's
/// vendor interface as interface 1 ([`crate::channel`]), with `bcdUSB`
/// 2.10 for the BOS and its MS OS 2.0 descriptors (WinUSB on interface 1).
pub const DESCRIPTORS: Descriptors = Descriptors {
    device: Device { usb_version: 0x0210, ..DEVICE },
    interfaces: &[GAMEPAD, crate::channel::INTERFACE],
    ms_os_20: Some(&MS_OS_20),
    webusb: false,
    iads: false,
};

/// The MS OS 2.0 set: WinUSB on interface 1.
pub const MS_OS_20: [u8; crate::channel::SET_LEN] = crate::channel::ms_os_20_set(1);

/// The gamepad alone: the build without the vendor interface (the
/// fallback; the channel is then EP0 only).
pub const DESCRIPTORS_NO_CHANNEL: Descriptors =
    Descriptors { device: DEVICE, interfaces: &[GAMEPAD], ms_os_20: None, webusb: false, iads: false };

/// The report bits of byte 0 and byte 1, in bit order.
const BUTTONS: [Buttons; 14] = [
    Buttons::SOUTH,
    Buttons::EAST,
    Buttons::WEST,
    Buttons::NORTH,
    Buttons::TL,
    Buttons::TR,
    Buttons::TL2,
    Buttons::TR2,
    Buttons::SELECT,
    Buttons::START,
    Buttons::MODE,
    Buttons::THUMBL,
    Buttons::THUMBR,
    Buttons::MISC1,
];

/// The Button page usage of each entry of [`BUTTONS`] (the usage list of
/// [`REPORT_DESCRIPTOR`]).
pub const BUTTON_USAGES: [u8; 14] = [1, 2, 4, 5, 7, 8, 9, 10, 11, 12, 13, 14, 15, 17];

/// Encodes a frame as the 9-byte input report.
pub fn encode(f: &Frame) -> [u8; REPORT_LEN] {
    let mut bits = 0u16;
    for (n, b) in BUTTONS.iter().enumerate() {
        if f.buttons.contains(*b) {
            bits |= 1 << n;
        }
    }
    let [b0, b1] = bits.to_le_bytes();
    let [lx, ly, rx, ry] = sticks(f);
    let lt = if f.buttons.contains(Buttons::TL2) { 0xFF } else { f.left_trigger };
    let rt = if f.buttons.contains(Buttons::TR2) { 0xFF } else { f.right_trigger };
    [b0, b1, hid::hat(f.dpad), lx, ly, rx, ry, lt, rt]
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
        assert_eq!(encode(&Frame::default()), [0, 0, 8, 0x80, 0x80, 0x80, 0x80, 0, 0]);
    }

    #[test]
    fn each_button_on_its_bit() {
        for (n, b) in BUTTONS.iter().enumerate() {
            let r = encode(&Frame { buttons: *b, ..Frame::default() });
            assert_eq!(u16::from_le_bytes([r[0], r[1]]), 1 << n, "{b:?}");
        }
    }

    #[test]
    fn triggers_and_sticks() {
        let f = Frame {
            buttons: Buttons::TR2,
            left_trigger: 0x40,
            right_trigger: 0x10,
            left: (0, 0xFFFF),
            right: (0x4000, 0xC000),
            dpad: Dpad::DOWN,
            ..Frame::default()
        };
        assert_eq!(encode(&f), [0x80, 0, 4, 0x00, 0xFF, 0x40, 0xC0, 0x40, 0xFF]);
    }
}
