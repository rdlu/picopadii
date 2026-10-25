//! XInput: the Xbox 360 controller identity, for the PC (tier 1).
//!
//! The descriptors are those of a GP2040-CE S16 in XInput mode, read from
//! sysfs (fixture `tests/fixtures/xinput-s16-gp2040.bin`), and two
//! smaller sets of interfaces for the descriptor test of
//! `docs/spike-m0.md`. The report is the 20-byte Xbox 360 input report.

use crate::Feedback;
use crate::descriptors::{Descriptors, Device, Endpoint, EndpointKind::Interrupt, Interface};
use pad_core::{Buttons, Dpad, Frame};

/// The input report length.
pub const REPORT_LEN: usize = 20;

/// The device descriptor fields of the capture.
const DEVICE: Device = Device {
    usb_version: 0x0200,
    class: 0xFF,
    subclass: 0xFF,
    protocol: 0xFF,
    max_packet_size_0: 64,
    vendor_id: 0x045E,
    product_id: 0x028E,
    release: 0x0114,
    manufacturer: "©Microsoft Corporation",
    product: "Controller",
    serial: "035362E",
    max_power_ma: 500,
    self_powered: false,
    remote_wakeup: true,
};

/// The gamepad: reports in, rumble and LED out.
const GAMEPAD: Interface = Interface {
    class: 0xFF,
    subclass: 0x5D,
    protocol: 0x01,
    string: None,
    class_descriptors: &[(
        0x21,
        &[0x00, 0x01, 0x01, 0x25, 0x81, 0x14, 0x00, 0x00, 0x00, 0x00, 0x13, 0x02, 0x08, 0x00, 0x00],
    )],
    endpoints: &[ep(0x81, 1), ep(0x02, 8)],
};

/// The headset port. No traffic, but xusb22 may expect it.
const HEADSET: Interface = Interface {
    class: 0xFF,
    subclass: 0x5D,
    protocol: 0x03,
    string: None,
    class_descriptors: &[(
        0x21,
        &[
            0x00, 0x01, 0x01, 0x01, 0x83, 0x40, 0x01, 0x04, 0x20, 0x16, 0x85, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x16,
            0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ],
    )],
    endpoints: &[ep(0x83, 2), ep(0x04, 4), ep(0x85, 64), ep(0x06, 16)],
};

/// The plug-in module port.
const MODULE: Interface = Interface {
    class: 0xFF,
    subclass: 0x5D,
    protocol: 0x02,
    string: None,
    class_descriptors: &[(0x21, &[0x00, 0x01, 0x01, 0x22, 0x86, 0x03, 0x00])],
    endpoints: &[ep(0x86, 16)],
};

/// The security interface (XSM3). No endpoints.
const SECURITY: Interface = Interface {
    class: 0xFF,
    subclass: 0xFD,
    protocol: 0x13,
    string: Some("Xbox Security Method 3, Version 1.00, © 2005 Microsoft Corporation. All rights reserved."),
    class_descriptors: &[(0x41, &[0x00, 0x01, 0x01, 0x03])],
    endpoints: &[],
};

/// The four interfaces of the capture.
pub const DESCRIPTORS: Descriptors = Descriptors { device: DEVICE, interfaces: &[GAMEPAD, HEADSET, MODULE, SECURITY] };

/// The descriptor test of `docs/spike-m0.md`, set 1: only the gamepad.
pub const DESCRIPTORS_IF0: Descriptors = Descriptors { device: DEVICE, interfaces: &[GAMEPAD] };

/// The descriptor test, set 2: the gamepad and the security interface,
/// which becomes interface 1.
pub const DESCRIPTORS_IF01: Descriptors = Descriptors { device: DEVICE, interfaces: &[GAMEPAD, SECURITY] };

const fn ep(address: u8, interval: u8) -> Endpoint {
    Endpoint { address, kind: Interrupt, max_packet_size: 32, interval }
}

/// Encodes a frame as the 20-byte input report.
pub fn encode(f: &Frame) -> [u8; REPORT_LEN] {
    let b = f.buttons;
    let bit = |on: bool, mask: u8| if on { mask } else { 0 };

    let byte2 = bit(f.dpad.contains(Dpad::UP), 0x01)
        | bit(f.dpad.contains(Dpad::DOWN), 0x02)
        | bit(f.dpad.contains(Dpad::LEFT), 0x04)
        | bit(f.dpad.contains(Dpad::RIGHT), 0x08)
        | bit(b.contains(Buttons::START), 0x10)
        | bit(b.contains(Buttons::SELECT), 0x20)
        | bit(b.contains(Buttons::THUMBL), 0x40)
        | bit(b.contains(Buttons::THUMBR), 0x80);
    let byte3 = bit(b.contains(Buttons::TL), 0x01)
        | bit(b.contains(Buttons::TR), 0x02)
        | bit(b.contains(Buttons::MODE), 0x04)
        | bit(b.contains(Buttons::SOUTH), 0x10)
        | bit(b.contains(Buttons::EAST), 0x20)
        | bit(b.contains(Buttons::WEST), 0x40)
        | bit(b.contains(Buttons::NORTH), 0x80);

    // A digital L2/R2 is a full pull; an analog trigger wins when larger.
    let lt = if b.contains(Buttons::TL2) { 0xFF } else { f.left_trigger };
    let rt = if b.contains(Buttons::TR2) { 0xFF } else { f.right_trigger };

    let [lx0, lx1] = axis(f.left.0).to_le_bytes();
    let [ly0, ly1] = axis_inverted(f.left.1).to_le_bytes();
    let [rx0, rx1] = axis(f.right.0).to_le_bytes();
    let [ry0, ry1] = axis_inverted(f.right.1).to_le_bytes();

    [0x00, REPORT_LEN as u8, byte2, byte3, lt, rt, lx0, lx1, ly0, ly1, rx0, rx1, ry0, ry1, 0, 0, 0, 0, 0, 0]
}

/// `u16` (0 = left) to XInput `i16` (negative = left), centre exact.
fn axis(v: u16) -> i16 {
    (v as i32 - 0x8000) as i16
}

/// `u16` (0 = up) to XInput `i16` (positive = up), centre exact.
fn axis_inverted(v: u16) -> i16 {
    (0x8000 - v as i32).min(i16::MAX as i32) as i16
}

/// Decodes an output report from the host: rumble or the player LED.
pub fn feedback(out: &[u8]) -> Option<Feedback> {
    match out {
        [0x00, 0x08, _, left, right, ..] => Some(Feedback { rumble: Some((*left, *right)), led: None }),
        [0x01, 0x03, pattern, ..] => Some(Feedback { rumble: None, led: Some(*pattern) }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pad_core::frame::STICK_CENTER;

    #[test]
    fn neutral_frame_is_all_zero_after_the_header() {
        let r = encode(&Frame::default());
        assert_eq!(r[..2], [0x00, 0x14]);
        assert!(r[2..].iter().all(|&b| b == 0), "{r:02x?}");
    }

    #[test]
    fn buttons_land_on_their_bits() {
        let f = Frame {
            buttons: Buttons::SOUTH | Buttons::START | Buttons::MODE | Buttons::THUMBR,
            dpad: Dpad::LEFT,
            ..Frame::default()
        };
        let r = encode(&f);
        assert_eq!(r[2], 0x04 | 0x10 | 0x80);
        assert_eq!(r[3], 0x04 | 0x10);
    }

    #[test]
    fn digital_triggers_are_full_pulls() {
        let f = Frame { buttons: Buttons::TL2, right_trigger: 0x40, ..Frame::default() };
        let r = encode(&f);
        assert_eq!((r[4], r[5]), (0xFF, 0x40));
    }

    #[test]
    fn stick_extremes_and_y_inversion() {
        let f = Frame { left: (0, 0), right: (0xFFFF, 0xFFFF), ..Frame::default() };
        let r = encode(&f);
        let at = |i: usize| i16::from_le_bytes([r[i], r[i + 1]]);
        assert_eq!(at(6), i16::MIN); // left X: full left
        assert_eq!(at(8), i16::MAX); // left Y: full up
        assert_eq!(at(10), 0x7FFF); // right X: full right
        assert_eq!(at(12), -0x7FFF); // right Y: full down
        let c = Frame { left: (STICK_CENTER, STICK_CENTER), ..Frame::default() };
        assert_eq!(encode(&c)[6..10], [0, 0, 0, 0]);
    }

    #[test]
    fn feedback_rumble_and_led() {
        assert_eq!(feedback(&[0x00, 0x08, 0x00, 0x10, 0x20, 0, 0, 0]).unwrap().rumble, Some((0x10, 0x20)));
        assert_eq!(feedback(&[0x01, 0x03, 0x06]).unwrap().led, Some(0x06));
        assert_eq!(feedback(&[0x02, 0x00]), None);
    }
}
