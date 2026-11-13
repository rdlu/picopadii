//! The HID identities: the HID gamepad, the keyboard, the Switch
//! (HORI) and the learn identity. For each: the configuration parses, the HID descriptor points
//! at the report descriptor, the report descriptor parses and gives the
//! encoder's length, and frames decode, through the parsed descriptor, to
//! the usages the identity promises.

mod common;

use common::{Report, check_hid_descriptor, check_strings, config, parse, parse_report_descriptor, usage};
use padii_core::PinSample;
use padii_core::{Buttons, Dpad, Frame};
use padii_identity::{Descriptors, hid_gamepad, hori, keyboard, learn};

const DESKTOP: u16 = 0x01;
const KEYS: u16 = 0x07;
const BUTTON: u16 = 0x09;
const X: u32 = usage(DESKTOP, 0x30);
const Y: u32 = usage(DESKTOP, 0x31);
const Z: u32 = usage(DESKTOP, 0x32);
const RX: u32 = usage(DESKTOP, 0x33);
const RY: u32 = usage(DESKTOP, 0x34);
const RZ: u32 = usage(DESKTOP, 0x35);
const HAT: u32 = usage(DESKTOP, 0x39);

fn frame(buttons: Buttons) -> Frame {
    Frame { buttons, ..Frame::default() }
}

/// The checks every HID identity shares; returns the parsed report.
fn check_identity(d: &Descriptors, report_descriptor: &[u8], report_len: usize) -> Report {
    let p = parse(&config(d));
    check_strings(d, &p);
    check_hid_descriptor(&p, report_descriptor);
    let device = d.device_descriptor();
    assert_eq!(device[4], 0, "class at the interface");
    assert_eq!(device[16], 0, "no serial number");
    let r = parse_report_descriptor(report_descriptor);
    assert_eq!(r.input_bits / 8, report_len, "the input report length");
    // The IN endpoint holds a whole report in one packet.
    let ep_in = d.interfaces[0].endpoints.iter().find(|e| e.is_in()).unwrap();
    assert!(ep_in.max_packet_size as usize >= report_len);
    r
}

// --- the HID gamepad -----------------------------------------------------

#[test]
fn hid_gamepad_descriptors() {
    let d = &hid_gamepad::DESCRIPTORS;
    let r = check_identity(d, hid_gamepad::REPORT_DESCRIPTOR, hid_gamepad::REPORT_LEN);
    assert_eq!(&d.device_descriptor()[8..12], &[0x09, 0x12, 0x01, 0x00], "1209:0001");
    assert_eq!(r.application, usage(DESKTOP, 0x05), "Game Pad");
    assert_eq!(parse(&config(d)).interfaces, [(0, 0, 0, vec![0x81]), (0x70, 0x02, 4, vec![0x87, 0x07])]);
    let alone = parse(&config(&hid_gamepad::DESCRIPTORS_NO_CHANNEL));
    assert_eq!(alone.interfaces, [(0, 0, 0, vec![0x81])]);
    assert_eq!((r.output_bits, r.feature_bits), (0, 0));
    let hat = r.fields.iter().find(|f| f.usages == [HAT]).unwrap();
    assert_eq!((hat.logical, hat.size, hat.flags & 0x40), ((0, 7), 4, 0x40), "hat 0-7 with a null state");
    let buttons: Vec<u32> = hid_gamepad::BUTTON_USAGES.iter().map(|&u| usage(BUTTON, u as u16)).collect();
    assert_eq!(r.fields[0].usages, buttons);
}

#[test]
fn hid_gamepad_neutral() {
    let r = parse_report_descriptor(hid_gamepad::REPORT_DESCRIPTOR);
    let report = hid_gamepad::encode(&Frame::default());
    for (u, v) in r.decode(&report) {
        let want = match u {
            X | Y | RX | RY => 0x80,
            HAT => 8,
            _ => 0,
        };
        assert_eq!(v, want, "usage {u:#x}");
    }
}

#[test]
fn hid_gamepad_button_usages() {
    let r = parse_report_descriptor(hid_gamepad::REPORT_DESCRIPTOR);
    // Usage n reads as BTN_GAMEPAD + n - 1 on Linux (hid-input.c), and
    // from 17 as BTN_TRIGGER_HAPPY1 + n - 17.
    let cases = [
        (Buttons::SOUTH, 1, 0x130),
        (Buttons::EAST, 2, 0x131),
        (Buttons::WEST, 4, 0x133),
        (Buttons::NORTH, 5, 0x134),
        (Buttons::TL, 7, 0x136),
        (Buttons::TR, 8, 0x137),
        (Buttons::TL2, 9, 0x138),
        (Buttons::TR2, 10, 0x139),
        (Buttons::SELECT, 11, 0x13A),
        (Buttons::START, 12, 0x13B),
        (Buttons::MODE, 13, 0x13C),
        (Buttons::THUMBL, 14, 0x13D),
        (Buttons::THUMBR, 15, 0x13E),
        (Buttons::MISC1, 17, 0x2C0),
    ];
    for (b, n, evdev) in cases {
        let linux = if n <= 16 { 0x130 + n - 1 } else { 0x2C0 + n - 17 };
        assert_eq!(linux, evdev, "{b:?}");
        let pressed: Vec<u32> = r
            .decode(&hid_gamepad::encode(&frame(b)))
            .into_iter()
            .filter(|(u, v)| *u >> 16 == BUTTON as u32 && *v == 1)
            .map(|(u, _)| u & 0xFFFF)
            .collect();
        assert_eq!(pressed, [n as u32], "{b:?}");
    }
}

#[test]
fn hid_gamepad_axes_and_hat() {
    let r = parse_report_descriptor(hid_gamepad::REPORT_DESCRIPTOR);
    let f = Frame {
        buttons: Buttons::TL2,
        dpad: Dpad(Dpad::UP.0 | Dpad::LEFT.0),
        left: (0, 0xFFFF),
        right: (0xFFFF, 0x4000),
        right_trigger: 0x33,
        ..Frame::default()
    };
    let report = hid_gamepad::encode(&f);
    let get = |u| r.get(&report, u);
    assert_eq!((get(X), get(Y), get(RX), get(RY)), (0, 0xFF, 0xFF, 0x40));
    assert_eq!((get(Z), get(RZ)), (0xFF, 0x33), "digital TL2 is a full left trigger");
    assert_eq!(get(HAT), 7);
}

// --- the keyboard --------------------------------------------------------

#[test]
fn keyboard_descriptors() {
    let d = &keyboard::DESCRIPTORS;
    let r = check_identity(d, keyboard::REPORT_DESCRIPTOR, keyboard::REPORT_LEN);
    assert_eq!(&d.device_descriptor()[8..12], &[0x09, 0x12, 0x02, 0x00], "1209:0002");
    assert_eq!(r.application, usage(DESKTOP, 0x06), "Keyboard");
    // The boot keyboard interface (HID 1.11 §4.2, §4.3).
    assert_eq!(parse(&config(d)).interfaces, [(1, 1, 0, vec![0x81]), (0x70, 0x02, 4, vec![0x87, 0x07])]);
    assert_eq!(parse(&config(&keyboard::DESCRIPTORS_NO_CHANNEL)).interfaces, [(1, 1, 0, vec![0x81])]);
    assert_eq!(d.interfaces[0].endpoints[0].max_packet_size, 8);
    // The LED output report: 5 LEDs and padding, one byte.
    assert_eq!((r.output_bits, r.feature_bits), (8, 0));
}

/// The boot report layout of HID 1.11 Appendix B.1: the report descriptor
/// must describe exactly it, as the BIOS reads it with no descriptor.
#[test]
fn keyboard_report_is_the_boot_report() {
    let r = parse_report_descriptor(keyboard::REPORT_DESCRIPTOR);
    let inputs: Vec<_> = r.fields.iter().filter(|f| f.tag == 8).collect();
    let layout: Vec<_> = inputs.iter().map(|f| (f.offset, f.size, f.count, f.constant(), f.variable())).collect();
    assert_eq!(layout, [(0, 1, 8, false, true), (8, 8, 1, true, false), (16, 8, 6, false, false)]);
    let modifiers: Vec<u32> = (0xE0..=0xE7).map(|u| usage(KEYS, u)).collect();
    assert_eq!(inputs[0].usages, modifiers);
    assert_eq!(inputs[2].logical, (0, keyboard::MAX_KEY as i32));
}

#[test]
fn keyboard_keys_through_the_descriptor() {
    use keyboard::key;
    let r = parse_report_descriptor(keyboard::REPORT_DESCRIPTOR);
    let mut map = keyboard::DEFAULT_KEYMAP;
    map.buttons[1] = key::LEFT_SHIFT;
    let f = Frame { buttons: Buttons::SOUTH | Buttons::EAST, dpad: Dpad::DOWN, ..Frame::default() };
    let mut on: Vec<u32> =
        r.decode(&keyboard::encode_with(&f, &map)).into_iter().filter(|(_, v)| *v != 0).map(|(u, _)| u).collect();
    on.sort();
    assert_eq!(on, [usage(KEYS, key::Z as u16), usage(KEYS, key::DOWN as u16), usage(KEYS, key::LEFT_SHIFT as u16)]);
}

// --- the Switch (HORI) ---------------------------------------------------

#[test]
fn hori_descriptors() {
    let d = &hori::DESCRIPTORS;
    let r = check_identity(d, hori::REPORT_DESCRIPTOR, hori::REPORT_LEN);
    let dev = d.device_descriptor();
    assert_eq!(&dev[8..14], &[0x0D, 0x0F, 0x92, 0x00, 0x00, 0x01], "0f0d:0092, bcdDevice 1.00");
    assert_eq!(hori::REPORT_DESCRIPTOR.len(), 86, "wDescriptorLength 86, as Switch-Fightstick and GP2040-CE");
    assert_eq!(r.application, usage(DESKTOP, 0x05), "Game Pad");
    assert_eq!(parse(&config(d)).interfaces, [(0, 0, 0, vec![0x81, 0x02])]);
    assert_eq!(r.output_bits / 8, hori::OUT_REPORT_LEN);
    // 41 bytes, the wTotalLength of the configuration in GP2040-CE.
    assert_eq!(config(d).len(), 41);
}

/// The report bytes against SDL's reading of a `0F0D:0092` pad
/// (`HandleInputOnlyControllerState`), and the usages of the descriptor.
#[test]
fn hori_report_through_the_descriptor() {
    let r = parse_report_descriptor(hori::REPORT_DESCRIPTOR);
    let report = hori::encode(&Frame::default());
    assert_eq!(r.get(&report, HAT), 8);
    assert_eq!([X, Y, Z, RZ].map(|u| r.get(&report, u)), [0x80; 4]);
    // The Switch button n is HID button usage n + 1.
    for (b, bit) in [(Buttons::SOUTH, 1), (Buttons::EAST, 2), (Buttons::WEST, 0), (Buttons::MISC1, 13)] {
        let report = hori::encode(&frame(b));
        assert_eq!(r.get(&report, usage(BUTTON, bit + 1)), 1, "{b:?}");
    }
    let f = Frame { dpad: Dpad(Dpad::DOWN.0 | Dpad::RIGHT.0), right: (0, 0xFFFF), ..Frame::default() };
    let report = hori::encode(&f);
    assert_eq!((r.get(&report, HAT), r.get(&report, Z), r.get(&report, RZ)), (3, 0, 0xFF));
}

// --- the learn identity --------------------------------------------------

#[test]
fn learn_descriptors() {
    let d = &learn::DESCRIPTORS;
    let r = check_identity(d, learn::REPORT_DESCRIPTOR, learn::REPORT_LEN);
    assert_eq!(&d.device_descriptor()[8..12], &[0x09, 0x12, 0x03, 0x00], "1209:0003");
    assert_eq!(r.application, usage(DESKTOP, 0x05), "Game Pad");
    // No vendor interface: learn mode has no channel.
    assert_eq!(parse(&config(d)).interfaces, [(0, 0, 0, vec![0x81])]);
    assert_eq!((r.output_bits, r.feature_bits), (0, 0));
    // One field: 48 one-bit buttons, usages 1 to 48, no padding.
    let [f] = &r.fields[..] else { panic!("one field: {:?}", r.fields) };
    assert_eq!((f.offset, f.size, f.count, f.logical), (0, 1, learn::PINS, (0, 1)));
    let buttons: Vec<u32> = (1..=learn::PINS as u16).map(|n| usage(BUTTON, n)).collect();
    assert_eq!(f.usages, buttons);
}

/// GPIO n is button usage n + 1, through the parsed descriptor.
#[test]
fn learn_pin_n_is_button_n_plus_1() {
    let r = parse_report_descriptor(learn::REPORT_DESCRIPTOR);
    assert!(r.decode(&learn::encode(PinSample(0))).iter().all(|(_, v)| *v == 0));
    for pin in 0..learn::PINS {
        let pressed: Vec<u32> = r
            .decode(&learn::encode(PinSample(1 << pin)))
            .into_iter()
            .filter(|(_, v)| *v == 1)
            .map(|(u, _)| u)
            .collect();
        assert_eq!(pressed, [usage(BUTTON, pin as u16 + 1)], "GPIO {pin}");
    }
    // Several at once.
    let report = learn::encode(PinSample(1 << 2 | 1 << 27 | 1 << 47));
    let on: Vec<u32> = r.decode(&report).into_iter().filter(|(_, v)| *v == 1).map(|(u, _)| u & 0xFFFF).collect();
    assert_eq!(on, [3, 28, 48]);
}
