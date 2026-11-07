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
use pad_proto::host::{HostFailure, HostInterface, HostPort, HostReport, HostSpeed};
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

/// The input endpoint of each capture, as its endpoint descriptors say
/// (bytes read in the fixtures: `07 05 81 03 …`).
#[test]
fn input_endpoints_of_the_captures() {
    use pad_rp_host_tests::host_record::{InputEndpoint, input_endpoint};
    let ep = |interface, address, max_packet, interval| InputEndpoint { interface, address, max_packet, interval };
    // The 360 pad: interface 0 (ff/5d/01), endpoint 0x81, 32 bytes, each
    // frame. Interfaces 1 and 2 (ff/5d/03, ff/5d/02) are not read.
    let capture = fixture("xinput-s16-gp2040.bin");
    assert_eq!(input_endpoint(split(&capture).1), Some(ep(0, 0x81, 32, 1)));
    // The DS3: the OUT endpoint 0x02 comes first; 0x81 is the input.
    let capture = fixture("ds3-gimx-lsusb.bin");
    assert_eq!(input_endpoint(split(&capture).1), Some(ep(0, 0x81, 64, 1)));
    // The Switch Pro Controller: 0x81, 64 bytes, each 8 frames.
    let capture = fixture("switch-pro-tmk.bin");
    assert_eq!(input_endpoint(split(&capture).1), Some(ep(0, 0x81, 64, 8)));
    // The HID spec's boot keyboard (E.7): 0x81, 8 bytes, each 10 frames.
    assert_eq!(input_endpoint(&HID_SPEC_KEYBOARD), Some(ep(0, 0x81, 8, 10)));
}

/// No input endpoint: a class that the pad does not read, an endpoint of
/// an alternate setting, an OUT or bulk endpoint, a broken descriptor.
#[test]
fn no_input_endpoint() {
    use pad_rp_host_tests::host_record::input_endpoint;
    // Mass storage (class 8) in place of HID.
    let mut b = HID_SPEC_KEYBOARD;
    b[14] = 0x08;
    assert_eq!(input_endpoint(&b), None);
    // The interface at alternate setting 1.
    let mut b = HID_SPEC_KEYBOARD;
    b[12] = 1;
    assert_eq!(input_endpoint(&b), None);
    // An OUT endpoint (0x01), then a bulk IN endpoint (bmAttributes 2).
    let mut b = HID_SPEC_KEYBOARD;
    b[29] = 0x01;
    assert_eq!(input_endpoint(&b), None);
    let mut b = HID_SPEC_KEYBOARD;
    b[30] = 0x02;
    assert_eq!(input_endpoint(&b), None);
    // Shorter than wTotalLength.
    assert_eq!(input_endpoint(&HID_SPEC_KEYBOARD[..30]), None);
    // The 360 pad's security interface (ff/fd/13) alone is not read: the
    // capture's input interface turned into another vendor subclass.
    let capture = fixture("xinput-s16-gp2040.bin");
    let mut config = split(&capture).1.to_vec();
    // Interface 0's descriptor starts at byte 9: subclass at 9 + 6.
    assert_eq!(&config[9..18], &[0x09, 0x04, 0x00, 0x00, 0x02, 0xFF, 0x5D, 0x01, 0x00]);
    config[15] = 0x47;
    assert_eq!(input_endpoint(&config), None);
}

/// The retries of one attach: four tries at most, the back-off doubles
/// from 250 ms; a failure that a retry cannot fix gives up at once.
#[test]
fn the_retries() {
    use pad_rp_host_tests::host_record::{MAX_TRIES, Next, Tries};
    assert_eq!(MAX_TRIES, 4);
    let mut t = Tries::new();
    assert_eq!(t.failed(HostFailure::Timeout), Next::Retry { after_ms: 250 });
    assert_eq!(t.failed(HostFailure::Stall), Next::Retry { after_ms: 500 });
    assert_eq!(t.failed(HostFailure::BadPacket), Next::Retry { after_ms: 1000 });
    assert_eq!(t.failed(HostFailure::Timeout), Next::GiveUp);
    assert_eq!(t.failed(HostFailure::Timeout), Next::GiveUp, "still given up");
    for f in HostFailure::ALL {
        let retry = !matches!(f, HostFailure::Disconnected | HostFailure::TooLarge | HostFailure::NoPipe);
        let want = if retry { Next::Retry { after_ms: 250 } } else { Next::GiveUp };
        assert_eq!(Tries::new().failed(f), want, "{f:?}");
    }
    // The worst case of an attach: three back-offs, 1.75 s.
    let mut t = Tries::new();
    let mut waits = 0;
    while let Next::Retry { after_ms } = t.failed(HostFailure::Timeout) {
        waits += after_ms;
    }
    assert_eq!(waits, 1750);
}

/// The record through a step 2 session: a failed try and a retry, the
/// enumeration, the polls with their reports, a poll failure, the detach;
/// then a new attach clears the reports.
#[test]
fn the_record_with_retries_and_reports() {
    use pad_rp_host_tests::host_record::{Record, input_endpoint};
    let mut r = Record::new();
    r.attach(HostSpeed::Full);
    r.failed(HostFailure::Timeout);
    r.retry();
    let capture = fixture("ds3-gimx-lsusb.bin");
    let (d, config) = split(&capture);
    r.enumerated(&d, config).unwrap();
    let ep = input_endpoint(config).unwrap();
    r.polling(&ep);
    // Two reports of the DS3's 49 bytes (its report ID 0x01 first), then
    // a report longer than 64 bytes: its first 64.
    let mut report = [0u8; 49];
    report[0] = 0x01;
    r.report(&report);
    report[3] = 0x10;
    r.report(&report);
    let x = r.reply().clone();
    assert!(x.attached);
    assert_eq!((x.attaches, x.enumerated, x.failures, x.retries), (1, 1, 1, 1));
    assert_eq!((x.report_interface, x.report_endpoint, x.reports), (Some(0), Some(0x81), 2));
    assert_eq!(x.last_report.as_ref().map(HostReport::as_slice), Some(&report[..]));
    assert_eq!(x.last_failure, Some(HostFailure::Timeout), "the try's failure");
    r.report(&[0xAB; 70]);
    assert_eq!(r.reply().last_report.as_ref().map(HostReport::as_slice), Some(&[0xAB; 64][..]));
    // A poll that stops: the reason, no new count.
    r.poll_failed(HostFailure::Stall);
    assert_eq!((r.reply().failures, r.reply().last_failure), (1, Some(HostFailure::Stall)));
    // The detach keeps the last device's reports; the next attach clears them.
    r.detach();
    assert_eq!((r.reply().reports, r.reply().report_endpoint), (3, Some(0x81)));
    r.attach(HostSpeed::Low);
    let n = r.reply();
    assert_eq!((n.reports, n.last_report.clone(), n.report_interface, n.report_endpoint), (0, None, None, None));
    assert_eq!(n.retries, 1, "the retries are since the boot");
}

/// The frame clock's numbers: the longest gap, and the longest delay of
/// core 1's tasks with the place markers at that time.
#[test]
fn the_record_of_the_frame_clock() {
    use pad_rp_host_tests::host_record::Record;
    let mut r = Record::new();
    assert_eq!((r.reply().longest_wait_us, r.reply().late_places.len()), (None, 0));
    r.late(15_060, &[0x0500_0012, 0x0400_0034, 0x0200_0056, 0x0100_0078]);
    r.late(2_000, &[1, 2, 3, 4]);
    let x = r.reply();
    assert_eq!(x.longest_wait_us, Some(15_060));
    assert_eq!(x.late_places.iter().copied().collect::<Vec<_>>(), [0x0500_0012, 0x0400_0034, 0x0200_0056, 0x0100_0078]);
    r.late(15_160, &[5, 6, 7, 8]);
    assert_eq!(r.reply().longest_wait_us, Some(15_160));
    assert_eq!(r.reply().late_places.iter().copied().collect::<Vec<_>>(), [5, 6, 7, 8]);
}

/// The frame interrupt's next alarm: 30 µs before the next frame; while a
/// transfer holds the bus at the frame's time, again after 5 µs, until
/// 50 µs past the frame; then the frame after. Also across the wrap of the
/// timer's low word.
#[test]
fn the_frame_alarm() {
    use pad_rp_host_tests::host_record::{FRAME_US, GIVE_UP_US, LEAD_US, RETRY_US, frame_alarm};
    assert_eq!((LEAD_US, RETRY_US, GIVE_UP_US, FRAME_US), (30, 5, 50, 1000));
    for base in [0u32, 1_000_000, u32::MAX - 500] {
        let at = |dt: u32| base.wrapping_add(dt);
        // The step started the frame: the next one is 1 ms later.
        assert_eq!(frame_alarm(at(10), at(1000), false), at(970));
        // Early (the step did nothing): the same frame.
        assert_eq!(frame_alarm(at(900), at(1000), false), at(970));
        // Held, the frame far away: its time minus the lead.
        assert_eq!(frame_alarm(at(500), at(1000), true), at(970));
        // Held at the frame's time, before and after it: again shortly.
        assert_eq!(frame_alarm(at(975), at(1000), true), at(980));
        assert_eq!(frame_alarm(at(1030), at(1000), true), at(1035));
        // Held 50 µs past the frame: the transfer starts it; the next.
        assert_eq!(frame_alarm(at(1050), at(1000), true), at(1970));
        // The transfer started the frame already (the next frame moved).
        assert_eq!(frame_alarm(at(1003), at(2000), true), at(1970));
    }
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
