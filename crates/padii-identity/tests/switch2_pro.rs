//! The Switch 2 Pro identity against a capture and the notes.
//!
//! The expected bytes come from `fixtures/switch2-pro-ndeadly.bin` and
//! from S2, the USB capture of a console with a Pro Controller 2 (ndeadly,
//! `switch2_controller_research`, `captures/usb/rumble-procon-gccon.pcapng.gz`),
//! written here by hand: each command, and the reply of the real
//! controller. `fixtures/README.md` lists the sources. They do not come
//! from the code under test.

mod common;

use common::{check_strings, config, parse};
use padii_core::{Buttons, Dpad, Frame};
use padii_identity::switch2_pro::{DESCRIPTORS, REPLY_MAX, REPORT_DESCRIPTOR, REPORT_LEN, Switch2Pro};

const FIXTURE: &[u8] = include_bytes!("fixtures/switch2-pro-ndeadly.bin");

/// S2's controller address, `3C:A9:AB:AB:2B:9E` (its `15 01` reply, in
/// reverse order).
const ADDRESS: [u8; 6] = [0x3C, 0xA9, 0xAB, 0xAB, 0x2B, 0x9E];

fn hex(s: &str) -> Vec<u8> {
    let s: String = s.split_whitespace().collect();
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn ask(p: &mut Switch2Pro, req: &str) -> Vec<u8> {
    let mut out = [0u8; REPLY_MAX];
    let (n, _) = p.command(&hex(req), &mut out);
    out[..n].to_vec()
}

// --- the descriptors -----------------------------------------------------

#[test]
fn device_descriptor_is_the_capture() {
    assert_eq!(DESCRIPTORS.device_descriptor(), FIXTURE[..18]);
}

/// S2's configuration, but for the string indexes that embassy-usb does
/// not write: `iConfiguration` 4 and the interface strings 5 and 6 (the
/// console reads no string, S2).
#[test]
fn config_descriptor_is_the_capture_but_the_strings() {
    let c = config(&DESCRIPTORS);
    let mut expected = FIXTURE[18..18 + 80].to_vec();
    assert_eq!((expected[6], expected[25], expected[65]), (4, 5, 6), "the capture's string indexes");
    expected[6] = 0;
    expected[25] = 0;
    expected[65] = 0;
    assert_eq!(c, expected);
    let p = parse(&c);
    assert_eq!(p.interfaces, [(0, 0, 0, vec![0x81, 0x01]), (0, 0, 0, vec![0x02, 0x82])]);
    assert_eq!(p.classes, [0x03, 0xFF]);
    check_strings(&DESCRIPTORS, &p);
}

#[test]
fn report_descriptor_is_the_notes() {
    assert_eq!(REPORT_DESCRIPTOR, &FIXTURE[18 + 80..]);
    assert_eq!(REPORT_DESCRIPTOR.len(), 97, "S2's HID descriptor: wDescriptorLength 0x61");
}

// --- EP0 ------------------------------------------------------------------

#[test]
fn ep0_vendor_requests() {
    let p = Switch2Pro::new(ADDRESS);
    let mut buf = [0u8; 64];
    // `C0 02`, 16 bytes: S2's reply (`010105…`), with firmware 3.0.0
    // (design §5.2, the version choice).
    assert_eq!(p.control_in(0x02, &mut buf), Some(16));
    assert_eq!(buf[..16], hex("0300000000000c0000009e2bababa93c"));
    // `C0 03`, 64 bytes: S2's layout, with our serial.
    assert_eq!(p.control_in(0x03, &mut buf), Some(64));
    assert_eq!(buf[..2], [0x01, 0x00]);
    assert_eq!(&buf[2..18], b"PADP0000000001\0\0");
    assert_eq!(buf[18..37], hex("7e056920010601232323a0a0a0e6e6e6323232"));
    assert!(buf[37..].iter().all(|&b| b == 0xFF));
    // `40 04`: taken. The channel's `0x70` is not this identity's.
    assert!(p.control_out(0x04));
    assert_eq!(p.control_in(0x70, &mut buf), None);
}

// --- the console's sequence (S2, in its order) -------------------------------

#[test]
fn the_console_sequence() {
    let mut p = Switch2Pro::new(ADDRESS);
    let mut r = [0u8; REPORT_LEN];
    assert!(!p.next_report(&Frame::default(), &mut r), "no report before the init");

    assert_eq!(ask(&mut p, "0391000d000800000100f3b9348c8178"), hex("0301000d00f8000001000000"));
    assert!(p.streaming(), "the reports start after 03 0D");
    assert_eq!(ask(&mut p, "0791000100000000"), hex("0701000100f8000000"));
    assert_eq!(ask(&mut p, "1691000100000000"), hex("1601000100f80000").into_iter().chain([0; 24]).collect::<Vec<_>>());
    assert_eq!(ask(&mut p, "15910001000e00000002f3b9348c8178f2b9348c8178"), hex("1501000100f800000104019e2bababa93c"));
    assert_eq!(ask(&mut p, "09910007000800000000000000000000"), hex("0901000700f80000"));
    assert_eq!(ask(&mut p, "0c9100020004000027000000"), hex("0c01000200f8000000000000"));
    assert_eq!(ask(&mut p, "0391000c0004000001000000"), hex("0301000c00f80000"));
    assert_eq!(ask(&mut p, "0a9100020004000003000000"), hex("0a01000200f80000"));
    assert_eq!(ask(&mut p, "09910007000800000100000000000000"), hex("0901000700f80000"));
    assert_eq!(p.lights(), 0x01);
    // The flash reads: S2's header and address; the data is ours.
    let left = ask(&mut p, "0291000400080000407e000080300100");
    assert_eq!(left.len(), 80);
    assert_eq!(left[..16], hex("0201000400f800004000000080300100"));
    assert_eq!(
        left[16..16 + 0x28],
        hex("01add99a555665a0000aa0000ae2200ee2200e9aadd99aadd90aa5500aa5502ff6622ff6620affff")
    );
    let user = ask(&mut p, "0291000400080000407e000040c01f00");
    assert_eq!(user[..16], hex("0201000400f800004000000040c01f00"));
    assert!(user[16..].iter().all(|&b| b == 0xFF), "no user calibration (S2: all FF)");
    assert_eq!(ask(&mut p, "0291000400080000107e000040300100").len(), 32);
    assert_eq!(ask(&mut p, "0291000400080000187e000000310100").len(), 40);
    assert_eq!(
        ask(&mut p, "1191000300000000"),
        hex("1101000300f8000001c0030000e7d01c3b7922a03a0ae89c4258a00b420ae89c4158a00b41")
    );
    let ff = ask(&mut p, "0291000400080000207e000060300100");
    assert_eq!(ff, hex("0201000400f800002000000060300100").into_iter().chain([0xFF; 32]).collect::<Vec<_>>());
    assert_eq!(ask(&mut p, "0a9100080014000001ffffffffffffffff3500460000000000000000"), hex("0a01000800f80000"));
    assert_eq!(ask(&mut p, "1191000100000000"), hex("1101000100f8000003000000"));
    let conf = ask(&mut p, "0c910006000a000004000000020201000a70");
    assert_eq!(conf.len(), 48);
    assert_eq!(conf[..16], hex("0c01000600f800000000000002000000"));
    assert_eq!(ask(&mut p, "0c9100040004000027000000"), hex("0c01000400f8000000000000"));
    assert_eq!(ask(&mut p, "0391000a0004000009000000"), hex("0301000a00f80000"));
    // S2's reply was `010105020c…` (1.1.5); the pad reports 3.0.0 (design
    // §5.2, the version choice).
    assert_eq!(ask(&mut p, "1091000100000000"), hex("1001000100f80000030000020c000000ffffffff"));
    assert_eq!(ask(&mut p, "0191000c00000000"), hex("0101000c00f8000061125010"));
    assert_eq!(ask(&mut p, "1891000100000000"), hex("1800000100f80000"), "not done, as S2's controller");
}

/// A first pairing (S1's order: `15 01`, `15 04`, `15 02`, `15 03`) with
/// S1's example keys: the answer is S1's.
#[test]
fn a_first_pairing() {
    let mut p = Switch2Pro::new(ADDRESS);
    assert_eq!(
        ask(&mut p, "15910002001100000030e5021273ed27869465d114dd1adda4")[..2],
        [0x15, 0x00],
        "no key yet: not done"
    );
    assert_eq!(
        ask(&mut p, "15910004001100000035 03e9298287 7124bea80c66 4615834b"),
        hex("1501000400f80000015cf6ee792cdf05e1ba2b6325c41a5f10")
    );
    assert_eq!(
        ask(&mut p, "1591000200110000006fc6df8ad8fedf15bb8c15e91f320544"),
        hex("1501000200f8000001134c97f511b9b6dd4d86fd40f536e9ed")
    );
    assert_eq!(ask(&mut p, "159100030001000000"), hex("1501000300f8000001"));
    assert!(p.ltk().is_some());
}

/// The console's init (S2's first commands), then a bus reset. The
/// identity has no call for a bus event: the pad stays powered, so the
/// state stays, and the next poll gets a report with no new init (design
/// §5, "The Switch identities across a sleep"). Then a console that
/// starts over sends the init again in the middle of the stream, and
/// gets S2's replies.
#[test]
fn the_state_stays_and_a_new_init_works_in_the_stream() {
    let mut p = Switch2Pro::new(ADDRESS);
    let init = [
        ("0391000d000800000100f3b9348c8178", "0301000d00f8000001000000"),
        ("15910001000e00000002f3b9348c8178f2b9348c8178", "1501000100f800000104019e2bababa93c"),
        ("09910007000800000100000000000000", "0901000700f80000"),
        ("0c9100040004000027000000", "0c01000400f8000000000000"),
    ];
    for (req, reply) in init {
        assert_eq!(ask(&mut p, req), hex(reply));
    }
    ask(&mut p, "15910004001100000035 03e9298287 7124bea80c66 4615834b");
    let key = p.ltk();
    assert!(key.is_some());
    let mut r = [0u8; REPORT_LEN];
    assert!(p.next_report(&Frame::default(), &mut r));
    let counter = r[1];

    // The bus reset: no call. The next poll.
    let f = Frame { buttons: Buttons::EAST, ..Frame::default() };
    assert!(p.next_report(&f, &mut r), "a report at the first poll");
    assert_eq!((r[0], r[1]), (0x09, counter.wrapping_add(1)), "report 0x09, the counter goes on");
    assert_eq!(r[3], 0x02, "A (S1, byte 3 bit 1)");
    assert_eq!(r[12], 0x38, "the features stay (bit 5)");
    assert_eq!(p.lights(), 0x01, "the player lights stay");
    assert_eq!(p.ltk(), key, "the pairing key stays");

    // A new init in the middle of the stream: S2's replies again.
    for (req, reply) in init {
        assert_eq!(ask(&mut p, req), hex(reply));
    }
    assert!(p.streaming());
    assert!(p.next_report(&Frame::default(), &mut r));
    assert_eq!(r[0], 0x09);
}

#[test]
fn firmware_update_and_flash_writes_are_not_done() {
    let mut p = Switch2Pro::new(ADDRESS);
    assert_eq!(ask(&mut p, "0d91000100000000")[..2], [0x0D, 0x00]);
    assert_eq!(ask(&mut p, "0291000500480000407e000000c01f00b2a1")[..2], [0x02, 0x00]);
    let mut out = [0u8; REPLY_MAX];
    assert_eq!(p.command(&hex("0301000d00f80000"), &mut out).0, 0, "a reply is not a request");
}

// --- the reports ------------------------------------------------------------

/// The report of S2 at rest, `09 00 23 000000 b7478c d44886 30`, with our
/// centre `0x800` (the controller's own sticks rest near it).
#[test]
fn report_at_rest_and_counter() {
    let mut p = Switch2Pro::new(ADDRESS);
    ask(&mut p, "0391000d000800000100f3b9348c8178");
    let mut r = [0u8; REPORT_LEN];
    assert!(p.next_report(&Frame::default(), &mut r));
    let rest = hex("0900230000000008800008803000000000");
    assert_eq!(r[..rest.len()], rest[..]);
    assert!(r[rest.len()..].iter().all(|&b| b == 0));
    assert!(p.next_report(&Frame::default(), &mut r));
    assert_eq!(r[1], 1, "the counter");
    // Feature bit 5 on: byte 12 is 0x38 (S1; S2 with features 0x27).
    ask(&mut p, "0c9100040004000027000000");
    p.next_report(&Frame::default(), &mut r);
    assert_eq!(r[12], 0x38);
}

/// Each button bit of S1's table. S2 shows these bytes for B (`01 00
/// 00`), the D-pad down (`00 01 00`), Home (`00 00 01`) and GR (`00 00
/// 04`).
#[test]
fn buttons() {
    let mut p = Switch2Pro::new(ADDRESS);
    ask(&mut p, "0391000d000800000100f3b9348c8178");
    let mut r = [0u8; REPORT_LEN];
    let mut check = |buttons: Buttons, dpad: Dpad, expected: [u8; 3]| {
        let f = Frame { buttons, dpad, ..Frame::default() };
        p.next_report(&f, &mut r);
        assert_eq!(r[3..6], expected, "{buttons:?} {dpad:?}");
    };
    check(Buttons::SOUTH, Dpad::NONE, [0x01, 0, 0]);
    check(Buttons::EAST, Dpad::NONE, [0x02, 0, 0]);
    check(Buttons::WEST, Dpad::NONE, [0x04, 0, 0]);
    check(Buttons::NORTH, Dpad::NONE, [0x08, 0, 0]);
    check(Buttons::TR, Dpad::NONE, [0x10, 0, 0]);
    check(Buttons::TR2, Dpad::NONE, [0x20, 0, 0]);
    check(Buttons::START, Dpad::NONE, [0x40, 0, 0]);
    check(Buttons::THUMBR, Dpad::NONE, [0x80, 0, 0]);
    check(Buttons::NONE, Dpad::DOWN, [0, 0x01, 0]);
    check(Buttons::NONE, Dpad::RIGHT, [0, 0x02, 0]);
    check(Buttons::NONE, Dpad::LEFT, [0, 0x04, 0]);
    check(Buttons::NONE, Dpad::UP, [0, 0x08, 0]);
    check(Buttons::TL, Dpad::NONE, [0, 0x10, 0]);
    check(Buttons::TL2, Dpad::NONE, [0, 0x20, 0]);
    check(Buttons::SELECT, Dpad::NONE, [0, 0x40, 0]);
    check(Buttons::THUMBL, Dpad::NONE, [0, 0x80, 0]);
    check(Buttons::MODE, Dpad::NONE, [0, 0, 0x01]);
    check(Buttons::MISC1, Dpad::NONE, [0, 0, 0x02]);
    // Byte 5: GR bit 2 (S2 shows a press), GL bit 3, C bit 4 (S1
    // `hid_reports.md`; S7 `NS2_BTN_PRO_GL`, `NS2_BTN_PRO_C`).
    check(Buttons::GRIPR, Dpad::NONE, [0, 0, 0x04]);
    check(Buttons::GRIPL, Dpad::NONE, [0, 0, 0x08]);
    check(Buttons::C, Dpad::NONE, [0, 0, 0x10]);
    check(Buttons::NONE, Dpad::LEFT | Dpad::RIGHT, [0, 0, 0]);
}

/// S2's rumble reports: the same sample for both actuators at `0x02` and
/// `0x12`. Amplitudes 11 (high) and 2 (low): level 5.
#[test]
fn rumble() {
    let mut p = Switch2Pro::new(ADDRESS);
    let mut r = hex("025b722d309c00000000000000000000005b722d309c00");
    r.resize(64, 0);
    assert_eq!(p.output(&r).rumble, Some((5, 5)));
    assert_eq!(p.output(&[0u8; 64]).rumble, None, "S2's zeros before the init: report 0");
    assert_eq!(p.output(&[]).rumble, None, "an empty packet");
}
