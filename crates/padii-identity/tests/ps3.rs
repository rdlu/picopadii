//! The PS3 (DualShock 3) identity against the sources.
//!
//! The expected bytes come from `fixtures/ds3-gimx-lsusb.bin` and from
//! the sources of `src/ps3.rs` (Linux `hid-sony.c`, GIMX, vivid, an
//! `lsusb -v` of a real pad), written here by hand
//! (`fixtures/README.md` lists each source). They do not come from the
//! code under test.

mod common;

use common::{check_strings, config, parse};
use padii_core::{Buttons, Dpad, Frame};
use padii_identity::ps3::{
    DESCRIPTORS, FEATURE_MAX, Features, REPORT_DESCRIPTOR, REPORT_LEN, encode, feature, feedback,
};

const FIXTURE: &[u8] = include_bytes!("fixtures/ds3-gimx-lsusb.bin");

// --- the descriptors -----------------------------------------------------

#[test]
fn device_descriptor_is_the_fixture() {
    assert_eq!(DESCRIPTORS.device_descriptor(), FIXTURE[..18]);
}

#[test]
fn config_descriptor_is_the_fixture() {
    let c = config(&DESCRIPTORS);
    assert_eq!(c, FIXTURE[18..18 + 41]);
    let p = parse(&c);
    assert_eq!(p.interfaces, [(0, 0, 0, vec![0x02, 0x81])], "one HID interface, OUT 2 then IN 1 (lsusb)");
    check_strings(&DESCRIPTORS, &p);
    assert_eq!(DESCRIPTORS.device.manufacturer, "Sony", "GIMX");
    assert_eq!(DESCRIPTORS.device.product, "PLAYSTATION(R)3 Controller", "GIMX");
}

#[test]
fn report_descriptor_is_the_fixture() {
    assert_eq!(REPORT_DESCRIPTOR, &FIXTURE[18 + 41..]);
}

/// The checks that hid-sony makes on a real pad's descriptor: v3.10
/// takes 148 bytes with `0x75` at byte 83 as a Sixaxis; the current
/// driver finds a clone by `95 0D` at 23 and `29 0D` at 37 (13 buttons),
/// where a real pad has 19.
#[test]
fn report_descriptor_passes_the_kernel_checks() {
    assert_eq!(REPORT_DESCRIPTOR.len(), 148);
    assert_eq!(REPORT_DESCRIPTOR[83], 0x75);
    assert_eq!(REPORT_DESCRIPTOR[23..25], [0x95, 0x13]);
    assert_eq!(REPORT_DESCRIPTOR[37..39], [0x29, 0x13]);
}

/// The bits of each report, by type and report ID (HID 1.11 §6.2.2:
/// Report ID, Size and Count are globals; a Main item adds Size × Count).
fn report_bits(d: &[u8]) -> Vec<(u8, u8, usize)> {
    let (mut at, mut id, mut size, mut count) = (0, 0u8, 0usize, 0usize);
    let mut out: Vec<(u8, u8, usize)> = Vec::new();
    while at < d.len() {
        let prefix = d[at];
        let n = [0, 1, 2, 4][(prefix & 3) as usize];
        let value = d[at + 1..at + 1 + n].iter().rev().fold(0usize, |acc, b| acc << 8 | *b as usize);
        match prefix & 0xFC {
            0x84 => id = value as u8,
            0x74 => size = value,
            0x94 => count = value,
            0x80 | 0x90 | 0xB0 => {
                let tag = prefix >> 4;
                match out.iter_mut().find(|(t, i, _)| *t == tag && *i == id) {
                    Some(r) => r.2 += size * count,
                    None => out.push((tag, id, size * count)),
                }
            }
            _ => {}
        }
        at += 1 + n;
    }
    out
}

#[test]
fn report_lengths() {
    let bits = report_bits(REPORT_DESCRIPTOR);
    // Input 1: 48 bytes and the ID, the 49 bytes of hid-sony.
    assert!(bits.contains(&(0x8, 1, 48 * 8)));
    assert_eq!(REPORT_LEN, 49);
    assert!(bits.contains(&(0x9, 1, 48 * 8)), "output 1: 48 bytes");
    for id in [1, 2, 0xEE, 0xEF] {
        assert!(bits.contains(&(0xB, id, 48 * 8)), "feature {id:#x}: 48 bytes");
    }
    assert_eq!(bits.len(), 6);
}

// --- the input report ----------------------------------------------------

/// GIMX's default report (`ds3.c`, `default_report`): ID 1, sticks at
/// 128, the status bytes, the motion at 512, 512, 400, 512 (big endian).
#[rustfmt::skip]
const GIMX_NEUTRAL: [u8; REPORT_LEN] = [
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x80, 0x80,
    0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00,
    0x03, 0x05, 0x10, 0x00, 0x00, 0x00, 0x00, 0x02, 0xFF, 0x77, 0x01, 0x80,
    0x02, 0x00, 0x02, 0x00, 0x01, 0x90, 0x02, 0x00,
];

#[test]
fn neutral_is_gimx_default() {
    assert_eq!(encode(&Frame::default()), GIMX_NEUTRAL);
}

#[test]
fn neutral_reads_as_hid_sony_reads_it() {
    let r = encode(&Frame::default());
    assert_ne!(r[1], 0xFF, "hid-sony drops a report with 0xFF at byte 1");
    assert_eq!(r[30], 5, "battery: index 5, 100 %");
    // The accelerometer X as hid-sony reads it (after its byte swap):
    // the 10-bit value less 511.
    let x = u16::from_be_bytes([r[41], r[42]]) as i32 - 511;
    assert_eq!(x, 1);
}

/// Each logical button: its bit (hid-sony's `sixaxis_keymap`: usage n is
/// bit n − 1 from byte 2) and its pressure byte (GIMX and vivid: 14–25 are
/// Up, Right, Down, Left, L2, R2, L1, R1, Triangle, Circle, Cross, Square).
#[test]
fn button_table() {
    let cases: [(Buttons, (usize, u8), Option<usize>); 13] = [
        (Buttons::SELECT, (2, 0x01), None),
        (Buttons::THUMBL, (2, 0x02), None),
        (Buttons::THUMBR, (2, 0x04), None),
        (Buttons::START, (2, 0x08), None),
        (Buttons::TL2, (3, 0x01), Some(18)),
        (Buttons::TR2, (3, 0x02), Some(19)),
        (Buttons::TL, (3, 0x04), Some(20)),
        (Buttons::TR, (3, 0x08), Some(21)),
        (Buttons::NORTH, (3, 0x10), Some(22)),
        (Buttons::EAST, (3, 0x20), Some(23)),
        (Buttons::SOUTH, (3, 0x40), Some(24)),
        (Buttons::WEST, (3, 0x80), Some(25)),
        (Buttons::MODE, (4, 0x01), None),
    ];
    for (b, (byte, bit), pressure) in cases {
        let r = encode(&Frame { buttons: b, ..Frame::default() });
        let mut want = GIMX_NEUTRAL;
        want[byte] = bit;
        if let Some(p) = pressure {
            want[p] = 0xFF;
        }
        assert_eq!(r, want, "{b:?}");
    }
}

#[test]
fn capture_has_no_button() {
    assert_eq!(encode(&Frame { buttons: Buttons::MISC1, ..Frame::default() }), GIMX_NEUTRAL);
}

#[test]
fn dpad_bits_and_pressure() {
    let cases = [(Dpad::UP, 0x10, 14), (Dpad::RIGHT, 0x20, 15), (Dpad::DOWN, 0x40, 16), (Dpad::LEFT, 0x80, 17)];
    for (d, bit, pressure) in cases {
        let r = encode(&Frame { dpad: d, ..Frame::default() });
        let mut want = GIMX_NEUTRAL;
        want[2] = bit;
        want[pressure] = 0xFF;
        assert_eq!(r, want, "{d:?}");
    }
    let r = encode(&Frame { dpad: Dpad::UP | Dpad::LEFT, ..Frame::default() });
    assert_eq!((r[2], r[14], r[17]), (0x90, 0xFF, 0xFF));
}

/// The sticks at bytes 6–9; L2 and R2 pressure (hid-sony: elements 8 and
/// 9 of the Pointer field from byte 10) from an analog trigger without
/// the button.
#[test]
fn sticks_and_analog_triggers() {
    let f = Frame {
        left: (0, 0xFFFF),
        right: (0xFFFF, 0x4000),
        left_trigger: 0x40,
        right_trigger: 0x20,
        ..Frame::default()
    };
    let r = encode(&f);
    assert_eq!(r[6..10], [0x00, 0xFF, 0xFF, 0x40]);
    assert_eq!((r[10 + 8], r[10 + 9]), (0x40, 0x20));
    assert_eq!(r[3], 0, "an analog trigger alone sets no button bit");
}

// --- the feature reports -------------------------------------------------

const PAD: [u8; 6] = [0x00, 0x06, 0xF5, 0xD7, 0x8B, 0x5D];

fn get(f: &Features, id: u8) -> [u8; FEATURE_MAX] {
    let mut out = [0u8; FEATURE_MAX];
    assert_eq!(f.get(id, &mut out), Some(FEATURE_MAX), "{id:#x}");
    out
}

/// 0xF2: hid-sony asks 17 bytes and reads the address at 4–9, most
/// significant first. The other bytes: GIMX's (vivid's are the same to
/// byte 15).
#[test]
fn pad_address() {
    let r = get(&Features::new(PAD), feature::PAD_ADDRESS);
    assert_eq!(
        r[..17],
        [0xF2, 0xFF, 0xFF, 0x00, 0x00, 0x06, 0xF5, 0xD7, 0x8B, 0x5D, 0x00, 0x03, 0x50, 0x81, 0xD8, 0x01, 0x8A]
    );
    // vivid's reply, `f2_reply`, with the same address.
    let vivid = [0xF2, 0xFF, 0xFF, 0x00, 0x00, 0x06, 0xF5, 0xD7, 0x8B, 0x5D, 0x00, 0x03, 0x50, 0x81, 0xD8, 0x01];
    assert_eq!(r[..16], vivid);
    assert!(r[17..].iter().all(|b| *b == 0));
}

/// 0xF5: the console writes `01 00` and its address (vivid's example
/// `01 00 F8 2F A8 68 9D CB`); a read gives it back (sixpair reads the
/// address at 2–7 of 8 bytes).
#[test]
fn host_address() {
    let mut f = Features::new(PAD);
    assert_eq!(get(&f, feature::HOST_ADDRESS)[..8], [0x01, 0x00, 0, 0, 0, 0, 0, 0]);
    f.set(feature::HOST_ADDRESS, &[0x01, 0x00, 0xF8, 0x2F, 0xA8, 0x68, 0x9D, 0xCB]);
    assert_eq!(f.host_address(), [0xF8, 0x2F, 0xA8, 0x68, 0x9D, 0xCB]);
    assert_eq!(get(&f, feature::HOST_ADDRESS)[..8], [0x01, 0x00, 0xF8, 0x2F, 0xA8, 0x68, 0x9D, 0xCB]);
    f.set(feature::HOST_ADDRESS, &[0x01, 0x00, 0xF8]);
    assert_eq!(f.host_address(), [0xF8, 0x2F, 0xA8, 0x68, 0x9D, 0xCB], "a short write changes nothing");
}

/// 0xEF: the selector written at byte 6 comes back at byte 7 (GIMX
/// `byte_6_ef`, vivid `ef_request`), in 0xF8 too (GIMX).
#[test]
fn calibration_selector() {
    let mut f = Features::new(PAD);
    assert_eq!(get(&f, feature::CALIBRATION)[..8], [0x00, 0xEF, 0x04, 0x00, 0x07, 0x03, 0x01, 0xB0]);
    f.set(feature::CALIBRATION, &[0, 0, 0, 0, 0, 0, 0xA0]);
    assert_eq!(get(&f, feature::CALIBRATION)[7], 0xA0);
    assert_eq!(get(&f, feature::F8)[..8], [0x00, 0x01, 0x00, 0x00, 0x07, 0x03, 0x01, 0xA0]);
}

/// 0x01: GIMX's reply. vivid's is the same but byte 4 (`0x0B`).
#[test]
fn constants() {
    let r = get(&Features::new(PAD), feature::CONSTANTS);
    #[rustfmt::skip]
    let vivid = [
        0x00, 0x01, 0x04, 0x00, 0x0b, 0x0c, 0x01, 0x02, 0x18, 0x18, 0x18, 0x18, 0x09, 0x0a, 0x10, 0x11,
        0x12, 0x13, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x02, 0x02, 0x02, 0x02, 0x00, 0x00, 0x00, 0x04,
        0x04, 0x04, 0x04, 0x00, 0x00, 0x04, 0x00, 0x01, 0x02, 0x07, 0x00, 0x17, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00,
    ];
    for (n, (a, b)) in r.iter().zip(vivid).enumerate() {
        if n == 4 {
            assert_eq!(*a, 0x07, "GIMX");
        } else {
            assert_eq!(*a, b, "byte {n}");
        }
    }
}

#[test]
fn f7_is_gimx() {
    let r = get(&Features::new(PAD), feature::F7);
    assert_eq!(r[..8], [0x01, 0x04, 0xC4, 0x02, 0xD6, 0x01, 0xEE, 0xFF]);
}

// --- the output report ---------------------------------------------------

/// hid-sony's default output report (`sixaxis_send_output_report`)
/// without its ID, with the right motor on, the left at 0x80 and LED 1
/// (`leds_bitmap |= led_state[0] << 1`).
#[test]
fn output_report_feedback() {
    #[rustfmt::skip]
    let mut r = [
        0x01, 0xFF, 0x00, 0xFF, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00,
        0xFF, 0x27, 0x10, 0x00, 0x32,
        0xFF, 0x27, 0x10, 0x00, 0x32,
        0xFF, 0x27, 0x10, 0x00, 0x32,
        0xFF, 0x27, 0x10, 0x00, 0x32,
        0x00, 0x00, 0x00, 0x00, 0x00,
    ];
    let fb = feedback(&r).unwrap();
    assert_eq!((fb.rumble, fb.led), (Some((0, 0)), Some(0)));
    r[2] = 1;
    r[4] = 0x80;
    r[9] = 0x02;
    let fb = feedback(&r).unwrap();
    assert_eq!((fb.rumble, fb.led), (Some((0x80, 0xFF)), Some(1)));
}
