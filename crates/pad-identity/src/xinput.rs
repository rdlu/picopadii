//! XInput: the Xbox 360 controller identity, for the PC (tier 1).
//!
//! The descriptors are those of a GP2040-CE S16 in XInput mode, read from
//! sysfs (fixture `tests/fixtures/xinput-s16-gp2040.bin`;
//! [`DESCRIPTORS_NO_CHANNEL`]), with the control channel's vendor
//! interface as a fifth one ([`DESCRIPTORS`], M2 part C), and two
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

/// The firmware's set (M2 part C): the four interfaces of the capture
/// and the control channel's vendor interface as interface 4
/// ([`crate::channel`]). The device descriptor differs from the capture
/// in `bcdUSB` only: 2.10, so that Windows reads the BOS and its MS OS
/// 2.0 descriptors (with the CCGP feature: the device class is `0xFF`).
pub const DESCRIPTORS: Descriptors = Descriptors {
    device: Device { usb_version: 0x0210, ..DEVICE },
    interfaces: &[GAMEPAD, HEADSET, MODULE, SECURITY, crate::channel::INTERFACE],
    ms_os_20: Some(&MS_OS_20),
};

/// The MS OS 2.0 set: CCGP, and WinUSB on interface 4.
pub const MS_OS_20: [u8; crate::channel::SET_LEN_CCGP] = crate::channel::ms_os_20_set(4, true);

/// The four interfaces of the capture, byte for byte: the build without
/// the vendor interface (the fallback, if a host refuses the fifth
/// interface; the channel is then EP0 only).
pub const DESCRIPTORS_NO_CHANNEL: Descriptors =
    Descriptors { device: DEVICE, interfaces: &[GAMEPAD, HEADSET, MODULE, SECURITY], ms_os_20: None };

/// The descriptor test of `docs/spike-m0.md`, set 1: only the gamepad.
pub const DESCRIPTORS_IF0: Descriptors = Descriptors { device: DEVICE, interfaces: &[GAMEPAD], ms_os_20: None };

/// The descriptor test, set 2: the gamepad and the security interface,
/// which becomes interface 1.
pub const DESCRIPTORS_IF01: Descriptors =
    Descriptors { device: DEVICE, interfaces: &[GAMEPAD, SECURITY], ms_os_20: None };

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

/// `bRequest` of the XInput capabilities requests: vendor, to the
/// interface, device to host, `wIndex` 0 (the gamepad).
///
/// The Windows driver (xusb22) sends both for `XInputGetCapabilities`:
/// `wValue` 0x0100 asks for [`CAPS_INPUT`] (20 bytes), `wValue` 0x0000 for
/// [`CAPS_RUMBLE`] (8 bytes). Linux xpad sends the input one when the pad
/// opens (its "magic message", `0xC1 0x01 0x0100`, 20 bytes), because
/// some third-party pads wait for it before they send reports; it drops
/// the reply, and logs a warning if the request fails or comes back
/// short. A first-party wired pad stalls both, and xusb22 then fills the
/// capabilities itself; third-party pads answer them.
pub const CAPS_REQUEST: u8 = 0x01;

/// The input capabilities: the input report layout, each field the mask
/// of what the pad can report. All the buttons of the report, full
/// triggers, and 10-bit sticks (0xFFC0), the values `XInputGetCapabilities`
/// is said to give for a wired Xbox 360 pad (not checked on Windows). Bytes 14–17 are reserved, 18–19 the
/// flags (`XINPUT_CAPS_*`): none.
pub const CAPS_INPUT: [u8; REPORT_LEN] =
    [0x00, 0x14, 0xFF, 0xF7, 0xFF, 0xFF, 0xC0, 0xFF, 0xC0, 0xFF, 0xC0, 0xFF, 0xC0, 0xFF, 0, 0, 0, 0, 0, 0];

/// The rumble capabilities: the rumble report layout, both motors with
/// full resolution.
pub const CAPS_RUMBLE: [u8; 8] = [0x00, 0x08, 0x00, 0xFF, 0xFF, 0x00, 0x00, 0x00];

/// The reply to a vendor, interface, IN request, or `None` to stall it.
/// The glue checks the request type; the stack cuts the reply to
/// `wLength`.
pub fn capabilities(request: u8, value: u16, interface: u16) -> Option<&'static [u8]> {
    match (request, value, interface) {
        (CAPS_REQUEST, 0x0100, 0) => Some(&CAPS_INPUT),
        (CAPS_REQUEST, 0x0000, 0) => Some(&CAPS_RUMBLE),
        _ => None,
    }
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
    fn input_capabilities_cover_the_report() {
        // Every button and direction that the report can carry.
        let all = Frame { buttons: Buttons(u32::MAX), dpad: Dpad(0x0F), ..Frame::default() };
        let r = encode(&all);
        assert_eq!(CAPS_INPUT[..4], r[..4]);
        assert_eq!(CAPS_INPUT[4..6], [0xFF, 0xFF]);
        for at in [6, 8, 10, 12] {
            assert_eq!(i16::from_le_bytes([CAPS_INPUT[at], CAPS_INPUT[at + 1]]), -64, "stick at {at}: 10 bits");
        }
        assert_eq!(CAPS_INPUT[14..], [0; 6]);
    }

    #[test]
    fn capabilities_requests() {
        // xpad's probe request: wValue 0x0100, wIndex 0, 20 bytes back.
        assert_eq!(capabilities(0x01, 0x0100, 0).map(<[u8]>::len), Some(20));
        assert_eq!(capabilities(0x01, 0x0000, 0), Some(&CAPS_RUMBLE[..]));
        assert_eq!(CAPS_RUMBLE[..2], [0x00, 0x08]);
        assert_eq!(capabilities(0x01, 0x0100, 1), None);
        assert_eq!(capabilities(0x01, 0x0200, 0), None);
        assert_eq!(capabilities(0x02, 0x0100, 0), None);
    }

    #[test]
    fn feedback_rumble_and_led() {
        assert_eq!(feedback(&[0x00, 0x08, 0x00, 0x10, 0x20, 0, 0, 0]).unwrap().rumble, Some((0x10, 0x20)));
        assert_eq!(feedback(&[0x01, 0x03, 0x06]).unwrap().led, Some(0x06));
        assert_eq!(feedback(&[0x02, 0x00]), None);
    }
}
