//! What the HID identities share: the HID class descriptor, the class
//! requests, the hat switch and the 8-bit axes.
//!
//! Sources: "Device Class Definition for HID 1.11" (USB-IF, 2001), §6.2.1
//! (HID descriptor), §7.1 (GET_DESCRIPTOR of the report descriptor), §7.2
//! (class requests); "HID Usage Tables" 1.4, §4 (Generic Desktop page,
//! Hat Switch 0x39).

use padii_core::Dpad;

/// `bDescriptorType` of the HID descriptor (HID 1.11 §7.1, table 7.1).
pub const DT_HID: u8 = 0x21;
/// `bDescriptorType` of the report descriptor.
pub const DT_REPORT: u8 = 0x22;

/// The class requests (HID 1.11 §7.2, table 7.2), `bmRequestType` 0xA1
/// (IN) or 0x21 (OUT), `wIndex` the interface.
pub const GET_REPORT: u8 = 0x01;
pub const GET_IDLE: u8 = 0x02;
pub const GET_PROTOCOL: u8 = 0x03;
pub const SET_REPORT: u8 = 0x09;
pub const SET_IDLE: u8 = 0x0A;
pub const SET_PROTOCOL: u8 = 0x0B;

/// `bInterfaceClass` of HID; `bInterfaceSubClass` 1 is the boot
/// interface, and its `bInterfaceProtocol` 1 the keyboard (HID 1.11
/// §4.2, §4.3).
pub const CLASS_HID: u8 = 0x03;

/// The body of the HID descriptor (HID 1.11 §6.2.1), the bytes after
/// `bLength` and `bDescriptorType`, for one report descriptor of `len`
/// bytes: `bcdHID` 1.11, `bCountryCode` 0 (not localised),
/// `bNumDescriptors` 1, then the report descriptor's type and
/// `wDescriptorLength`. Goes into [`Interface::class_descriptors`] as
/// `(DT_HID, &body)`.
///
/// [`Interface::class_descriptors`]: crate::Interface::class_descriptors
pub const fn class_descriptor(len: usize) -> [u8; 7] {
    assert!(len <= u16::MAX as usize);
    [0x11, 0x01, 0x00, 0x01, DT_REPORT, len as u8, (len >> 8) as u8]
}

/// The hat value for no direction: outside the logical range 0–7, so the
/// field's Null State flag makes hosts read it as centred (HID 1.11
/// §6.2.2.5, Input item bit 6).
pub const HAT_CENTER: u8 = 8;

/// The D-pad as a hat switch: 0 up, then clockwise in steps of 45°
/// (HID Usage Tables §4.3, Hat Switch: "Logical Minimum 0 … the
/// direction of the first position is north, increasing clockwise"; the
/// descriptors give Physical 0–315 in degrees). Linux reads it the same
/// way (`hid_hat_to_axis` in drivers/hid/hid-input.c).
///
/// padii-core cleans the D-pad (SOCD) before an identity sees it. If both
/// directions of an axis still come in, that axis is neutral here, so the
/// value is always valid.
pub fn hat(d: Dpad) -> u8 {
    let up = d.contains(Dpad::UP) && !d.contains(Dpad::DOWN);
    let down = d.contains(Dpad::DOWN) && !d.contains(Dpad::UP);
    let left = d.contains(Dpad::LEFT) && !d.contains(Dpad::RIGHT);
    let right = d.contains(Dpad::RIGHT) && !d.contains(Dpad::LEFT);
    match (up, down, left, right) {
        (true, _, false, false) => 0,
        (true, _, false, true) => 1,
        (false, false, false, true) => 2,
        (_, true, false, true) => 3,
        (_, true, false, false) => 4,
        (_, true, true, _) => 5,
        (false, false, true, _) => 6,
        (true, _, true, _) => 7,
        _ => HAT_CENTER,
    }
}

/// A stick axis on padii-core's `u16` scale (0 left or up, 0x8000 centre)
/// as an 8-bit HID axis (0 left or up, 0x80 centre, 0xFF right or down).
/// HID Y grows downwards (Usage Tables §4.2, X/Y/Z "increasing values
/// … right … down …"), as padii-core's does, so there is no inversion.
///
/// The one place where the stick scale changes; the HID gamepad and the
/// Switch encoders both go through it.
pub const fn axis8(v: u16) -> u8 {
    (v >> 8) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hat_values() {
        let d = |bits: &[Dpad]| {
            let mut x = Dpad::NONE;
            for b in bits {
                x |= *b;
            }
            hat(x)
        };
        assert_eq!(d(&[]), HAT_CENTER);
        assert_eq!(d(&[Dpad::UP]), 0);
        assert_eq!(d(&[Dpad::UP, Dpad::RIGHT]), 1);
        assert_eq!(d(&[Dpad::RIGHT]), 2);
        assert_eq!(d(&[Dpad::DOWN, Dpad::RIGHT]), 3);
        assert_eq!(d(&[Dpad::DOWN]), 4);
        assert_eq!(d(&[Dpad::DOWN, Dpad::LEFT]), 5);
        assert_eq!(d(&[Dpad::LEFT]), 6);
        assert_eq!(d(&[Dpad::UP, Dpad::LEFT]), 7);
        // Opposites cancel on their axis only.
        assert_eq!(d(&[Dpad::UP, Dpad::DOWN]), HAT_CENTER);
        assert_eq!(d(&[Dpad::UP, Dpad::DOWN, Dpad::LEFT]), 6);
        assert_eq!(d(&[Dpad::LEFT, Dpad::RIGHT, Dpad::UP]), 0);
        assert_eq!(d(&[Dpad::UP, Dpad::DOWN, Dpad::LEFT, Dpad::RIGHT]), HAT_CENTER);
    }

    #[test]
    fn every_dpad_state_gives_a_valid_hat() {
        for bits in 0..16 {
            assert!(hat(Dpad(bits)) <= HAT_CENTER);
        }
    }

    #[test]
    fn axis_scale() {
        assert_eq!(axis8(0), 0);
        assert_eq!(axis8(0x8000), 0x80);
        assert_eq!(axis8(0xFFFF), 0xFF);
    }

    #[test]
    fn class_descriptor_length() {
        assert_eq!(class_descriptor(0x1234), [0x11, 0x01, 0, 1, 0x22, 0x34, 0x12]);
    }
}
