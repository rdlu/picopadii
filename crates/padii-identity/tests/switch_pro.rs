//! The Switch Pro identity against the capture and the specs.
//!
//! The expected bytes come from `fixtures/switch-pro-tmk.bin` (a real
//! Pro Controller's descriptors) and from the samples and layouts of the
//! RE notes and of the kernel's `hid-nintendo.c`, written here by hand
//! (`fixtures/README.md` lists each source). They do not come from the
//! code under test.

mod common;

use common::{check_strings, config, parse};
use padii_core::{Buttons, Dpad, Frame};
use padii_identity::switch_pro::{DESCRIPTORS, REPORT_DESCRIPTOR, REPORT_LEN, SwitchPro};

const CAPTURE: &[u8] = include_bytes!("fixtures/switch-pro-tmk.bin");

/// The MAC of the RE notes' samples, 7C:BB:8A:EA:30:57.
const MAC: [u8; 6] = [0x7C, 0xBB, 0x8A, 0xEA, 0x30, 0x57];
/// No rumble (`bluetooth_hid_notes.md`).
const NEUTRAL: [u8; 8] = [0x00, 0x01, 0x40, 0x40, 0x00, 0x01, 0x40, 0x40];

fn next(p: &mut SwitchPro, f: &Frame) -> Option<[u8; REPORT_LEN]> {
    let mut out = [0u8; REPORT_LEN];
    p.next_report(f, &mut out).then_some(out)
}

/// An output report `01`: packet number, rumble, subcommand, arguments.
fn subcmd(id: u8, args: &[u8]) -> Vec<u8> {
    let mut r = vec![0x01, 0x00];
    r.extend_from_slice(&NEUTRAL);
    r.push(id);
    r.extend_from_slice(args);
    r.resize(REPORT_LEN, 0);
    r
}

/// Sends a subcommand and returns the `0x21` reply.
fn ask(p: &mut SwitchPro, id: u8, args: &[u8]) -> [u8; REPORT_LEN] {
    p.output(&subcmd(id, args));
    let r = next(p, &Frame::default()).expect("a reply");
    assert_eq!(r[0], 0x21, "a subcommand reply");
    assert_eq!(r[14], id, "the reply names its subcommand (the kernel matches byte 14)");
    r
}

// --- the descriptors -----------------------------------------------------

#[test]
fn device_descriptor_is_the_capture() {
    assert_eq!(DESCRIPTORS.device_descriptor(), CAPTURE[..18]);
}

#[test]
fn config_descriptor_is_the_capture() {
    let c = config(&DESCRIPTORS);
    assert_eq!(c, CAPTURE[18..18 + 41]);
    let p = parse(&c);
    assert_eq!(p.interfaces, [(0, 0, 0, vec![0x81, 0x01])], "one HID interface, IN 1 and OUT 1");
    check_strings(&DESCRIPTORS, &p);
}

#[test]
fn report_descriptor_is_the_capture() {
    assert_eq!(REPORT_DESCRIPTOR, &CAPTURE[18 + 41..]);
    assert_eq!(REPORT_DESCRIPTOR.len(), 203, "wDescriptorLength in the capture");
}

// --- the USB commands ----------------------------------------------------

#[test]
fn usb_status_gives_type_and_mac() {
    let mut p = SwitchPro::new(MAC);
    p.output(&[0x80, 0x01]);
    let r = next(&mut p, &Frame::default()).unwrap();
    // `USB-HID-Notes.md`: `81 01 00 02 57 30 ea 8a bb 7c` for a right
    // Joy-Con (type 2); a Pro Controller is type 3.
    assert_eq!(r[..10], [0x81, 0x01, 0x00, 0x03, 0x57, 0x30, 0xEA, 0x8A, 0xBB, 0x7C]);
    assert!(r[10..].iter().all(|b| *b == 0));
    assert_eq!(next(&mut p, &Frame::default()), None, "one reply, no stream yet");
}

#[test]
fn the_kernels_usb_init() {
    // `joycon_init`: 80 02, 80 03, 80 02 each wait for `81 cmd`; 80 04
    // has no reply.
    let mut p = SwitchPro::new(MAC);
    for cmd in [0x02, 0x03, 0x02] {
        p.output(&[0x80, cmd]);
        let r = next(&mut p, &Frame::default()).unwrap();
        assert_eq!(r[..2], [0x81, cmd]);
        assert!(r[2..].iter().all(|b| *b == 0));
    }
    assert!(!p.streaming());
    p.output(&[0x80, 0x04]);
    assert!(!p.has_reply());
    assert!(p.streaming(), "the pad talks over USB now");
    assert_eq!(next(&mut p, &Frame::default()).unwrap()[0], 0x30);
}

// --- the subcommands -----------------------------------------------------

#[test]
fn device_info() {
    let mut p = SwitchPro::new(MAC);
    let r = ask(&mut p, 0x02, &[]);
    assert_eq!(r[13], 0x82);
    // `bluetooth_hid_subcommands_notes.md`, subcommand 0x02: firmware
    // `03 48`, type 3 (Pro), `02`, the MAC big endian, `01`, `01` (the
    // colours in the SPI). The kernel reads the type at data[2] and the
    // MAC at data[4..10].
    assert_eq!(r[15..27], [0x03, 0x48, 0x03, 0x02, 0x7C, 0xBB, 0x8A, 0xEA, 0x30, 0x57, 0x01, 0x01]);
}

#[test]
fn spi_read_of_the_notes_example() {
    // `bluetooth_hid_subcommands_notes.md`: request `10 80 60 00 00 18`,
    // reply `90 10 80 60 00 00 18` and the data.
    let mut p = SwitchPro::new(MAC);
    let r = ask(&mut p, 0x10, &[0x80, 0x60, 0x00, 0x00, 0x18]);
    assert_eq!(r[13..20], [0x90, 0x10, 0x80, 0x60, 0x00, 0x00, 0x18]);
    // 0x6080: the Pro's IMU horizontal offsets (-688, 0, 4038 as i16 LE),
    // then the stick parameters of the notes' sample in the 12-bit
    // packing: 019 4CD, 0AE E14, 2EE 2EE, 2EE 2EE.
    #[rustfmt::skip]
    let want = [
        0x50, 0xFD, 0x00, 0x00, 0xC6, 0x0F,
        0x19, 0xD0, 0x4C, 0xAE, 0x40, 0xE1, 0xEE, 0xE2, 0x2E, 0xEE, 0xE2, 0x2E,
        0xB4, 0x4A, 0xAB, 0x96, 0x64, 0x49,
    ];
    assert_eq!(r[20..20 + 0x18], want);
    assert!(r[20 + 0x18..].iter().all(|b| *b == 0));
}

/// The kernel's `joycon_read_stick_calibration`: 12-bit fields, the left
/// and the right stick in their own orders. Returns (min, centre, max)
/// for X and Y.
fn kernel_cal(raw: &[u8], left: bool) -> [(i32, i32, i32); 2] {
    let at = |byte: usize, shift: u32| -> i32 {
        let v = u32::from(raw[byte]) | u32::from(raw[byte + 1]) << 8;
        ((v >> shift) & 0xFFF) as i32
    };
    let (x_max, y_max, xc, yc, x_min, y_min) = if left {
        (at(0, 0), at(1, 4), at(3, 0), at(4, 4), at(6, 0), at(7, 4))
    } else {
        (at(6, 0), at(7, 4), at(0, 0), at(1, 4), at(3, 0), at(4, 4))
    };
    [(xc - x_min, xc, xc + x_max), (yc - y_min, yc, yc + y_max)]
}

#[test]
fn stick_calibration_puts_the_stick_at_centre() {
    let mut p = SwitchPro::new(MAC);
    // The user calibration's magic (`B2 A1`) is absent: the console and
    // the kernel use the factory calibration.
    let r = ask(&mut p, 0x10, &[0x10, 0x80, 0x00, 0x00, 0x02]);
    assert_eq!(r[20..22], [0xFF, 0xFF]);
    let left = ask(&mut p, 0x10, &[0x3D, 0x60, 0x00, 0x00, 0x09]);
    let right = ask(&mut p, 0x10, &[0x46, 0x60, 0x00, 0x00, 0x09]);
    // Hand-packed: deltas 0x600 = `00 06 60`, centres 0x800 = `00 08 80`.
    assert_eq!(left[20..29], [0x00, 0x06, 0x60, 0x00, 0x08, 0x80, 0x00, 0x06, 0x60]);
    assert_eq!(right[20..29], [0x00, 0x08, 0x80, 0x00, 0x06, 0x60, 0x00, 0x06, 0x60]);
    let mut raw = [0u8; 10];
    raw[..9].copy_from_slice(&left[20..29]);
    assert_eq!(kernel_cal(&raw, true), [(0x200, 0x800, 0xE00); 2]);
    raw[..9].copy_from_slice(&right[20..29]);
    assert_eq!(kernel_cal(&raw, false), [(0x200, 0x800, 0xE00); 2]);

    // A neutral frame sends both sticks at the centre; a left-stick D-pad
    // mode's full up-right reaches the calibrated ends.
    p.output(&[0x80, 0x04]);
    let r = next(&mut p, &Frame::default()).unwrap();
    let stick = |b: &[u8]| {
        let x = u16::from(b[0]) | (u16::from(b[1]) & 0xF) << 8;
        let y = u16::from(b[1]) >> 4 | u16::from(b[2]) << 4;
        (x, y)
    };
    assert_eq!((stick(&r[6..9]), stick(&r[9..12])), ((0x800, 0x800), (0x800, 0x800)));
    let f = Frame { left: (0xFFFF, 0), ..Frame::default() };
    let r = next(&mut p, &f).unwrap();
    assert_eq!(stick(&r[6..9]), (0xE00, 0xE00), "right and up: the Switch's Y grows upwards");
}

#[test]
fn colours() {
    let mut p = SwitchPro::new(MAC);
    let r = ask(&mut p, 0x10, &[0x50, 0x60, 0x00, 0x00, 0x0C]);
    assert_eq!(r[20..32], [0x32, 0x32, 0x32, 0xFF, 0xFF, 0xFF, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32]);
}

#[test]
fn report_mode_starts_the_stream() {
    let mut p = SwitchPro::new(MAC);
    let r = ask(&mut p, 0x03, &[0x30]);
    assert_eq!(r[13], 0x80);
    assert!(p.streaming());
    let a = next(&mut p, &Frame::default()).unwrap();
    let b = next(&mut p, &Frame::default()).unwrap();
    assert_eq!(a[0], 0x30);
    assert_eq!(b[1], a[1].wrapping_add(1), "the timer counts the reports");
    assert!(a[13..].iter().all(|b| *b == 0), "the IMU is zeros");
}

#[test]
fn the_other_handshake_replies() {
    let mut p = SwitchPro::new(MAC);
    // Trigger times: ACK 0x83, seven u16 of zeros.
    let r = ask(&mut p, 0x04, &[]);
    assert_eq!(r[13], 0x83);
    assert!(r[15..29].iter().all(|b| *b == 0));
    // Plain ACKs.
    for (id, arg) in [(0x08, 0x00), (0x40, 0x01), (0x48, 0x01), (0x30, 0x01), (0x38, 0x00), (0x22, 0x01)] {
        assert_eq!(ask(&mut p, id, &[arg])[13], 0x80, "subcommand {id:#04x}");
    }
    assert!(p.imu_enabled() && p.vibration_enabled());
    // Get the player lights: ACK 0xB0 and the byte (subcommand notes).
    let r = ask(&mut p, 0x31, &[]);
    assert_eq!(r[13..16], [0xB0, 0x31, 0x01]);
    // "All subcommands that do nothing, reply back with ACK x80## and x03".
    let r = ask(&mut p, 0x00, &[]);
    assert_eq!(r[13..16], [0x80, 0x00, 0x03]);
    // Voltage: ACK 0xD0 and a u16 LE.
    let r = ask(&mut p, 0x50, &[]);
    assert_eq!(r[13..17], [0xD0, 0x50, 0x90, 0x06]);
    // SPI write: write protected (status 1).
    let r = ask(&mut p, 0x11, &[0x10, 0x80, 0x00, 0x00, 0x01, 0xB2]);
    assert_eq!(r[13..16], [0x80, 0x11, 0x01]);
}

/// The MCU's CRC-8 (polynomial `0x07`, start 0), as the RE notes give it
/// (the MCU data). Written here, not taken from the code under test.
fn crc8(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |mut c, b| {
        c ^= b;
        for _ in 0..8 {
            c = if c & 0x80 != 0 { (c << 1) ^ 0x07 } else { c << 1 };
        }
        c
    })
}

/// The reply to `21 21` (the MCU configuration). Provisional, to check
/// with the stage 2 capture: the bytes of joycontrol's
/// `_command_set_nfc_ir_mcu_config` (written from its `data[16]`, which
/// is report byte 15: its `data[0]` is the Bluetooth header `0xA1`).
#[test]
fn the_mcu_configuration_reply() {
    let mut p = SwitchPro::new(MAC);
    // The Switch 1's `21 21` (the capture round, stage 1): argument `21`,
    // the rest zeros.
    let r = ask(&mut p, 0x21, &[0x21]);
    assert_eq!(r[13], 0xA0, "ACK 0xA0 (RE notes)");
    assert_eq!(r[15..23], [0x01, 0x00, 0xFF, 0x00, 0x08, 0x00, 0x1B, 0x01]);
    assert!(r[23..48].iter().all(|b| *b == 0));
    assert_eq!(r[48], 0xC8);
    assert_eq!(crc8(&r[15..48]), r[48], "byte 48 is the CRC-8 of bytes 15 to 47");
    assert!(r[49..].iter().all(|b| *b == 0));
}

#[test]
fn a_reply_carries_the_state() {
    let mut p = SwitchPro::new(MAC);
    p.output(&subcmd(0x02, &[]));
    let f = Frame { buttons: Buttons::EAST, ..Frame::default() };
    let mut out = [0u8; REPORT_LEN];
    assert!(p.next_report(&f, &mut out));
    assert_eq!(out[..13], [0x21, 0x00, 0x81, 0x08, 0x00, 0x00, 0x00, 0x08, 0x80, 0x00, 0x08, 0x80, 0x70]);
}

// --- the input report ----------------------------------------------------

#[test]
fn buttons_and_dpad() {
    // `bluetooth_hid_notes.md`, "Standard input report - buttons":
    // byte 3 Y X B A SR SL R ZR; byte 4 Minus Plus RS LS Home Capture;
    // byte 5 Down Up Right Left SR SL L ZL.
    let cases: [(Buttons, [u8; 3]); 14] = [
        (Buttons::WEST, [0x01, 0, 0]),
        (Buttons::NORTH, [0x02, 0, 0]),
        (Buttons::SOUTH, [0x04, 0, 0]),
        (Buttons::EAST, [0x08, 0, 0]),
        (Buttons::TR, [0x40, 0, 0]),
        (Buttons::TR2, [0x80, 0, 0]),
        (Buttons::SELECT, [0, 0x01, 0]),
        (Buttons::START, [0, 0x02, 0]),
        (Buttons::THUMBR, [0, 0x04, 0]),
        (Buttons::THUMBL, [0, 0x08, 0]),
        (Buttons::MODE, [0, 0x10, 0]),
        (Buttons::MISC1, [0, 0x20, 0]),
        (Buttons::TL, [0, 0, 0x40]),
        (Buttons::TL2, [0, 0, 0x80]),
    ];
    let mut p = SwitchPro::new(MAC);
    p.output(&[0x80, 0x04]);
    for (b, want) in cases {
        let r = next(&mut p, &Frame { buttons: b, ..Frame::default() }).unwrap();
        assert_eq!(r[3..6], want, "{b:?}");
    }
    let dpad = [(Dpad::DOWN, 0x01), (Dpad::UP, 0x02), (Dpad::RIGHT, 0x04), (Dpad::LEFT, 0x08)];
    for (d, want) in dpad {
        let r = next(&mut p, &Frame { dpad: d, ..Frame::default() }).unwrap();
        assert_eq!(r[3..6], [0, 0, want], "{d:?}");
    }
    let both = Frame { dpad: Dpad(Dpad::LEFT.0 | Dpad::RIGHT.0 | Dpad::UP.0), ..Frame::default() };
    assert_eq!(next(&mut p, &both).unwrap()[5], 0x02, "opposites cancel on their axis");
}

// --- the feedback --------------------------------------------------------

#[test]
fn rumble_needs_the_vibration_enabled() {
    let mut p = SwitchPro::new(MAC);
    // The rumble table's example on the right actuator
    // (`rumble_data_table.md`: HF 0x01A8 HA 0x88, LF 0x63 LA 0x804D):
    // amplitude 0.501, level 127.
    let rumble = [0x10, 0x00, 0x00, 0x01, 0x40, 0x40, 0xA8, 0x89, 0xE3, 0x4D];
    assert_eq!(p.output(&rumble).rumble, Some((0, 0)), "the vibration is off");
    ask(&mut p, 0x48, &[0x01]);
    assert_eq!(p.output(&rumble).rumble, Some((0, 127)));
    assert!(!p.has_reply(), "rumble only asks for no reply");
    let fb = p.output(&subcmd(0x00, &[]));
    assert_eq!(fb.rumble, Some((0, 0)), "the neutral rumble of a subcommand report stops it");
}

#[test]
fn player_lights() {
    let mut p = SwitchPro::new(MAC);
    let fb = p.output(&subcmd(0x30, &[0x03]));
    assert_eq!(fb.led, Some(0x03));
    assert_eq!(p.lights().shown(), 0x03);
    assert_eq!(next(&mut p, &Frame::default()).unwrap()[13..15], [0x80, 0x30]);
}

/// The kernel's USB init (`joycon_init`), then the console's subcommands
/// for the report mode (`03 30`), the player lights and the vibration.
fn streaming_pad() -> SwitchPro {
    let mut p = SwitchPro::new(MAC);
    for cmd in [0x02, 0x03, 0x02] {
        p.output(&[0x80, cmd]);
        next(&mut p, &Frame::default());
    }
    p.output(&[0x80, 0x04]);
    ask(&mut p, 0x03, &[0x30]);
    ask(&mut p, 0x30, &[0x01]);
    ask(&mut p, 0x48, &[0x01]);
    p
}

/// A console sleep can suspend, resume or reset the bus. The pad stays
/// powered, so it keeps the handshake: the next poll gets a full report,
/// with no new handshake (design §5, "The Switch identities across a
/// sleep").
#[test]
fn a_bus_reset_keeps_the_stream() {
    let mut p = streaming_pad();
    let timer = next(&mut p, &Frame::default()).unwrap()[1];
    p.bus_reset();
    assert!(p.streaming());
    assert_eq!(p.lights().0, 0x01, "the player lights stay");
    assert!(p.vibration_enabled(), "the vibration stays");
    let f = Frame { buttons: Buttons::EAST, ..Frame::default() };
    let r = next(&mut p, &f).expect("a report at the first poll");
    assert_eq!(r[0], 0x30, "a full report");
    assert_eq!(r[1], timer.wrapping_add(1), "the timer goes on");
    assert_eq!(r[3], 0x08, "A (`bluetooth_hid_notes.md`, byte 3 bit 3)");
}

/// The host's request went with the bus: its reply does not come after
/// the reset.
#[test]
fn a_bus_reset_drops_the_waiting_reply() {
    let mut p = streaming_pad();
    p.output(&subcmd(0x02, &[]));
    assert!(p.has_reply());
    p.bus_reset();
    assert!(!p.has_reply());
    assert_eq!(next(&mut p, &Frame::default()).unwrap()[0], 0x30);
}

/// A host that starts over (the kernel's resume calls `joycon_init`
/// again) sends the handshake in the middle of the stream. Each request
/// gets its reply before the next full report.
#[test]
fn a_new_handshake_in_the_middle_of_the_stream() {
    let mut p = streaming_pad();
    p.bus_reset();
    assert_eq!(next(&mut p, &Frame::default()).unwrap()[0], 0x30);
    for cmd in [0x01, 0x02, 0x03, 0x02] {
        p.output(&[0x80, cmd]);
        let r = next(&mut p, &Frame::default()).unwrap();
        assert_eq!(r[..2], [0x81, cmd], "the reply goes before the stream");
    }
    p.output(&[0x80, 0x04]);
    assert!(!p.has_reply());
    let r = ask(&mut p, 0x30, &[0x02]);
    assert_eq!(r[13], 0x80);
    assert_eq!(p.lights().0, 0x02, "the new player lights");
    let r = ask(&mut p, 0x03, &[0x30]);
    assert_eq!(r[13], 0x80);
    assert_eq!(next(&mut p, &Frame::default()).unwrap()[0], 0x30);
}

#[test]
fn short_or_unknown_reports_change_nothing() {
    let mut p = SwitchPro::new(MAC);
    for r in [&[][..], &[0x80], &[0x01, 0x00, 0x00], &[0x11, 0x00], &[0x82, 0x01]] {
        assert_eq!(p.output(r), Default::default(), "{r:02x?}");
        assert!(!p.has_reply());
    }
}
