//! The learn identity (design §6.7, "Where the data comes from"): a plain
//! HID device where button *n* is GPIO *n*. The learn wizard
//! (`crates/padii-learn`, `tools/learn`) reads it through hidraw to find
//! which GPIO each key is on.
//!
//! It needs nothing from the model or the pin map: the report is the
//! debounced pin sample, as the pipeline's debounce gives it. No map, no
//! SOCD, no D-pad, no sticks. So it works on any board, with or without a
//! model file, and a key that the model does not know still shows.
//!
//! The ID is the pid.codes test PID `1209:0003` (design §8.6).
//!
//! # The report (6 bytes, no report ID)
//!
//! | Byte | Bits | Field |
//! |---|---|---|
//! | 0 | 0–7 | GPIO 0–7: bit *k* is GPIO *k* |
//! | 1 | 0–7 | GPIO 8–15 |
//! | 2–5 | | GPIO 16–47 |
//!
//! The 48 bits are the 48 GPIOs of the RP2350B (the most of any chip we
//! build for), 1 = pressed (the pin reads low), little endian: the report
//! is the low 6 bytes of [`PinSample`]'s `u64`. Bit *k* is button usage
//! *k* + 1 (Usage Minimum 1, Usage Maximum 48).
//!
//! # On Linux
//!
//! `hid-generic` binds and `hid-input` maps the buttons of a Game Pad
//! application (drivers/hid/hid-input.c, `case HID_UP_BUTTON`): usage *n*
//! ≤ 16 is `BTN_GAMEPAD + n - 1`, above that `BTN_TRIGGER_HAPPY + n -
//! 17`. So GPIO 0–15 read as 0x130–0x13F and GPIO 16–47 as 0x2C0–0x2DF
//! (`BTN_TRIGGER_HAPPY1` to `BTN_TRIGGER_HAPPY32`): every pin has an evdev
//! code ([`evdev_code`]), all below `KEY_MAX` (0x2FF). The wizard reads
//! the raw report through hidraw anyway: it needs no mapping, and the
//! node is the same on every host kernel.

use crate::descriptors::{Descriptors, Device, Endpoint, EndpointKind::Interrupt, Interface};
use crate::hid::{self, CLASS_HID, DT_HID};
use padii_core::PinSample;

/// The vendor and product ID.
pub const VID: u16 = 0x1209;
pub const PID: u16 = 0x0003;

/// The number of pins in the report: the GPIOs of the RP2350B.
pub const PINS: usize = 48;

/// The input report length.
pub const REPORT_LEN: usize = PINS / 8;

/// The report descriptor (item encoding: HID 1.11 §6.2.2).
#[rustfmt::skip]
pub const REPORT_DESCRIPTOR: &[u8] = &[
    0x05, 0x01,       // Usage Page (Generic Desktop)
    0x09, 0x05,       // Usage (Game Pad)
    0xA1, 0x01,       // Collection (Application)
    0x05, 0x09,       //   Usage Page (Button)
    0x19, 0x01,       //   Usage Minimum (Button 1)  GPIO 0
    0x29, PINS as u8, //   Usage Maximum (Button 48) GPIO 47
    0x15, 0x00,       //   Logical Minimum (0)
    0x25, 0x01,       //   Logical Maximum (1)
    0x75, 0x01,       //   Report Size (1)
    0x95, PINS as u8, //   Report Count (48)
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
    vendor_id: VID,
    product_id: PID,
    release: 0x0100,
    manufacturer: "picopadii",
    product: "picopadii Learn",
    serial: "",
    max_power_ma: 500,
    self_powered: false,
    remote_wakeup: false,
};

/// One HID interface, not boot, with one interrupt IN endpoint polled
/// each 1 ms. No OUT endpoint: the pad takes no output reports.
const LEARN: Interface = Interface {
    class: CLASS_HID,
    subclass: 0,
    protocol: 0,
    string: None,
    class_descriptors: &[(DT_HID, &HID_DESCRIPTOR)],
    endpoints: &[Endpoint { address: 0x81, kind: Interrupt, max_packet_size: 64, interval: 1 }],
};

pub const DESCRIPTORS: Descriptors =
    Descriptors { device: DEVICE, interfaces: &[LEARN], ms_os_20: None, webusb: false, iads: false };

/// Encodes the debounced pins as the 6-byte input report. Pins 48 and up
/// (none exist) are dropped.
pub fn encode(pins: PinSample) -> [u8; REPORT_LEN] {
    let b = pins.0.to_le_bytes();
    [b[0], b[1], b[2], b[3], b[4], b[5]]
}

/// The pin mask of a report: the inverse of [`encode`]. `None` if the
/// report is not [`REPORT_LEN`] bytes.
pub fn decode(report: &[u8]) -> Option<u64> {
    let r: &[u8; REPORT_LEN] = report.try_into().ok()?;
    let mut b = [0u8; 8];
    b[..REPORT_LEN].copy_from_slice(r);
    Some(u64::from_le_bytes(b))
}

/// The evdev key code that Linux's hid-input gives GPIO `pin` (see the
/// module comment), or `None` past the last pin.
pub const fn evdev_code(pin: usize) -> Option<u16> {
    if pin < 16 {
        Some(0x130 + pin as u16)
    } else if pin < PINS {
        Some(0x2C0 + (pin - 16) as u16)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral() {
        assert_eq!(encode(PinSample(0)), [0; REPORT_LEN]);
    }

    #[test]
    fn each_pin_on_its_bit() {
        for pin in 0..PINS {
            let r = encode(PinSample(1 << pin));
            assert_eq!(r[pin / 8], 1 << (pin % 8), "GPIO {pin}");
            assert_eq!(r.iter().map(|b| b.count_ones()).sum::<u32>(), 1, "GPIO {pin}");
            assert_eq!(decode(&r), Some(1 << pin));
        }
    }

    #[test]
    fn pins_past_47_are_dropped() {
        assert_eq!(encode(PinSample(u64::MAX)), [0xFF; REPORT_LEN]);
        assert_eq!(decode(&encode(PinSample(u64::MAX))), Some((1 << PINS) - 1));
        assert_eq!(decode(&[0; 5]), None);
        assert_eq!(decode(&[0; 7]), None);
    }

    #[test]
    fn evdev_codes() {
        assert_eq!(evdev_code(0), Some(0x130));
        assert_eq!(evdev_code(15), Some(0x13F));
        assert_eq!(evdev_code(16), Some(0x2C0));
        assert_eq!(evdev_code(47), Some(0x2DF));
        assert_eq!(evdev_code(48), None);
    }
}
