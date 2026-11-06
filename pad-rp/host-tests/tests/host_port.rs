//! The host port's record (2026-11-06; `src/host_record.rs`) and its
//! request on the channel.
//!
//! The descriptors are captures (pad-identity's fixtures, its README
//! names the sources) and the boot keyboard of the HID spec: never bytes
//! from the code under test.
//!
//! With `--no-default-features` (the default firmware's channel), the
//! request answers `500` and Hello does not list `HostPort`.
mod pad;

use pad::*;
use pad_proto::host::{HostFailure, HostInterface, HostPort, HostSpeed};
use pad_rp_host_tests::host_record::{Device, parse_config};

/// pad-identity's fixtures: captures.
fn fixture(name: &str) -> Vec<u8> {
    let path = format!("{}/../../crates/pad-identity/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// A capture's device descriptor (18 bytes) and the configuration
/// descriptor after it (`wTotalLength` bytes).
fn split(capture: &[u8]) -> (Device, &[u8]) {
    let device = Device::parse(capture).unwrap();
    let rest = &capture[18..];
    let total = usize::from(u16::from_le_bytes([rest[2], rest[3]]));
    (device, &rest[..total])
}

/// The boot keyboard of the HID spec (Device Class Definition for HID
/// 1.11, Appendix E.4 to E.7): the configuration, interface, HID and
/// endpoint descriptors, 34 bytes.
const HID_SPEC_KEYBOARD: [u8; 34] = [
    0x09, 0x02, 0x22, 0x00, 0x01, 0x01, 0x00, 0xA0, 0x32, // E.4 configuration
    0x09, 0x04, 0x00, 0x00, 0x01, 0x03, 0x01, 0x01, 0x00, // E.5 interface: HID, boot, keyboard
    0x09, 0x21, 0x01, 0x01, 0x00, 0x01, 0x22, 0x3F, 0x00, // E.6 HID
    0x07, 0x05, 0x81, 0x03, 0x08, 0x00, 0x0A, // E.7 endpoint 1 IN, interrupt
];

fn iface(number: u8, class: u8, subclass: u8, protocol: u8) -> HostInterface {
    HostInterface { number, class, subclass, protocol }
}

/// The S16's XInput capture: the identity of a wired Xbox 360 pad, four
/// vendor interfaces.
#[test]
fn an_xinput_capture() {
    let capture = fixture("xinput-s16-gp2040.bin");
    let (d, config) = split(&capture);
    assert_eq!((d.vid, d.pid, d.class, d.subclass, d.protocol), (0x045E, 0x028E, 0xFF, 0xFF, 0xFF));
    assert_eq!((d.bcd_usb, d.max_packet0), (0x0200, 64));
    let c = parse_config(config).unwrap();
    assert_eq!(c.total_len, 153);
    let want = [
        iface(0, 0xFF, 0x5D, 0x01),
        iface(1, 0xFF, 0x5D, 0x03),
        iface(2, 0xFF, 0x5D, 0x02),
        iface(3, 0xFF, 0xFD, 0x13),
    ];
    assert_eq!(c.interfaces.iter().copied().collect::<Vec<_>>(), want);
}

/// A real Switch Pro Controller (tmk's dump) and a DualShock 3 (GIMX's
/// lsusb): one HID interface each, class 0 on the device.
#[test]
fn hid_pad_captures() {
    for (name, vid, pid) in [("switch-pro-tmk.bin", 0x057E, 0x2009), ("ds3-gimx-lsusb.bin", 0x054C, 0x0268)] {
        let capture = fixture(name);
        let (d, config) = split(&capture);
        assert_eq!((d.vid, d.pid, d.class), (vid, pid, 0), "{name}");
        let c = parse_config(config).unwrap();
        assert_eq!(c.total_len, 41, "{name}");
        assert_eq!(c.interfaces.iter().copied().collect::<Vec<_>>(), [iface(0, 3, 0, 0)], "{name}");
    }
}

#[test]
fn the_hid_spec_keyboard() {
    let c = parse_config(&HID_SPEC_KEYBOARD).unwrap();
    assert_eq!(c.total_len, 34);
    assert_eq!(c.interfaces.iter().copied().collect::<Vec<_>>(), [iface(0, 3, 1, 1)]);
}

/// Broken descriptors: each is a `BadDescriptor`, never a panic.
#[test]
fn broken_descriptors() {
    let good = HID_SPEC_KEYBOARD;
    // Shorter than wTotalLength.
    assert_eq!(parse_config(&good[..30]), Err(HostFailure::BadDescriptor));
    // Not a configuration descriptor first.
    let mut b = good;
    b[1] = 0x04;
    assert_eq!(parse_config(&b), Err(HostFailure::BadDescriptor));
    // A descriptor of length 0 or 1 (it would never end).
    let mut b = good;
    b[9] = 0;
    assert_eq!(parse_config(&b), Err(HostFailure::BadDescriptor));
    // A descriptor that runs past wTotalLength.
    let mut b = good;
    b[27] = 9;
    assert_eq!(parse_config(&b), Err(HostFailure::BadDescriptor));
    // A short interface descriptor.
    let mut b = good;
    b[9] = 5;
    b[14] = 9;
    assert_eq!(parse_config(&b[..]), Err(HostFailure::BadDescriptor));
    assert_eq!(parse_config(&[]), Err(HostFailure::BadDescriptor));
    assert_eq!(Device::parse(&[0x12, 0x01]), None);
    assert_eq!(Device::parse(&[0x12, 0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]), None);
}

/// Alternate settings repeat an interface number: only setting 0 counts.
/// Past eight interfaces, the first eight.
#[test]
fn alternate_settings_and_many_interfaces() {
    let mut b = vec![0x09, 0x02, 0, 0, 10, 0x01, 0x00, 0x80, 0x32];
    for n in 0..10u8 {
        b.extend([0x09, 0x04, n, 0x00, 0x00, 0x01, 0x02, 0x00, 0x00]);
        b.extend([0x09, 0x04, n, 0x01, 0x01, 0x01, 0x02, 0x00, 0x00]);
    }
    let total = u16::try_from(b.len()).unwrap().to_le_bytes();
    b[2..4].copy_from_slice(&total);
    let c = parse_config(&b).unwrap();
    assert_eq!(c.interfaces.len(), 8);
    let numbers: Vec<u8> = c.interfaces.iter().map(|i| i.number).collect();
    assert_eq!(numbers, [0, 1, 2, 3, 4, 5, 6, 7]);
}

/// The record through an owner's round: nothing, a keyboard, a failed
/// attach, a 360 pad, a detach.
#[test]
fn the_record() {
    use pad_rp_host_tests::host_record::Record;
    let mut r = Record::new();
    assert_eq!(*r.reply(), pad_proto::HostPortReply::default());
    r.tick(1_000);
    r.tick(1_400);
    r.tick(900);
    assert_eq!(r.reply().longest_gap_us, Some(1_400));

    // A keyboard (the HID spec's, low speed).
    r.attach(HostSpeed::Low);
    let keyboard = Device { bcd_usb: 0x0110, class: 0, subclass: 0, protocol: 0, max_packet0: 8, vid: 0x1234, pid: 1 };
    r.enumerated(&keyboard, &HID_SPEC_KEYBOARD).unwrap();
    let k = r.reply().clone();
    assert!(k.attached);
    assert_eq!((k.attaches, k.enumerated, k.failures, k.detaches), (1, 1, 0, 0));
    assert_eq!((k.speed, k.vid, k.config_len), (Some(HostSpeed::Low), Some(0x1234), Some(34)));
    r.detach();
    // The last device stays after the detach.
    assert!(!r.reply().attached);
    assert_eq!((r.reply().detaches, r.reply().vid), (1, Some(0x1234)));
    r.detach();
    assert_eq!(r.reply().detaches, 1, "a second detach does not count");

    // A failed attach clears the last device's fields.
    r.attach(HostSpeed::Full);
    r.failed(HostFailure::Timeout);
    let f = r.reply().clone();
    assert_eq!((f.attaches, f.failures, f.last_failure), (2, 1, Some(HostFailure::Timeout)));
    assert_eq!((f.vid, f.config_len, f.interfaces.len()), (None, None, 0));
    r.detach();

    // The 360 capture.
    let capture = fixture("xinput-s16-gp2040.bin");
    let (d, config) = split(&capture);
    r.attach(HostSpeed::Full);
    r.enumerated(&d, config).unwrap();
    let x = r.reply().clone();
    assert_eq!((x.attaches, x.enumerated, x.failures, x.detaches), (3, 2, 1, 2));
    assert_eq!(x.last_failure, Some(HostFailure::Timeout), "the last failure stays");
    assert_eq!((x.vid, x.pid, x.interfaces.len()), (Some(0x045E), Some(0x028E), 4));
    assert_eq!(x.longest_gap_us, Some(1_400));

    // A configuration descriptor that does not parse: a failure, with the
    // device descriptor's fields kept.
    r.attach(HostSpeed::Full);
    assert_eq!(r.enumerated(&d, &config[..20]), Err(HostFailure::BadDescriptor));
    let b = r.reply();
    assert_eq!((b.failures, b.last_failure, b.vid), (2, Some(HostFailure::BadDescriptor), Some(0x045E)));
    assert_eq!(b.enumerated, 2);
}

/// The channel answers with the record that the firmware copies in.
#[cfg(feature = "host-port")]
#[test]
fn the_channel_answers_with_the_record() {
    use pad_rp_host_tests::host_record::Record;
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let f = pad.ep0_in(Ep0Op::Hello(Hello { nonce: 1 })).unwrap();
    let Reply::Hello(h) = reply(&f) else { panic!() };
    assert!(h.capabilities.has(Cap::HostPort));
    let f = pad.request(t, 1, &Request::HostPort(HostPort {}));
    let Reply::HostPort(r) = reply(&f) else { panic!("{:?}", reply(&f)) };
    assert_eq!(r, pad_proto::HostPortReply::default());
    let mut rec = Record::new();
    rec.attach(HostSpeed::Low);
    rec.enumerated(&Device::parse(&fixture("ds3-gimx-lsusb.bin")).unwrap(), &HID_SPEC_KEYBOARD).unwrap();
    pad.svc.set_host_port(rec.reply());
    let f = pad.request(t, 2, &Request::HostPort(HostPort {}));
    let Reply::HostPort(r) = reply(&f) else { panic!() };
    assert_eq!(&r, rec.reply());
    // Read only: no banner, no config change.
    assert!(pad.pcs.is_empty(), "{:?}", pad.pcs);
}

/// The default firmware: no capability, `500`.
#[cfg(not(feature = "host-port"))]
#[test]
fn the_default_build_has_no_host_port() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let f = pad.ep0_in(Ep0Op::Hello(Hello { nonce: 1 })).unwrap();
    let Reply::Hello(h) = reply(&f) else { panic!() };
    assert!(!h.capabilities.has(Cap::HostPort));
    assert_eq!(code(&pad.error(t, 1, &Request::HostPort(HostPort {}))), Code::NotSupported);
}
