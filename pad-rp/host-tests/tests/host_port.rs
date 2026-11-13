//! The host port's record (2026-11-06; `src/host_record.rs`) and its
//! request on the channel.
//!
//! The descriptors are captures (padii-identity's fixtures, its README
//! names the sources) and the boot keyboard of the HID spec: never bytes
//! from the code under test.
//!
//! With `--no-default-features` (the default firmware's channel), the
//! request answers `500` and Hello does not list `HostPort`.
mod pad;

use pad::*;
use pad_rp_host_tests::host_record::{Device, parse_config};
use padii_proto::host::{HostFailure, HostInterface, HostPort, HostReport, HostSpeed};

/// padii-identity's fixtures: captures.
fn fixture(name: &str) -> Vec<u8> {
    let path = format!("{}/../../crates/padii-identity/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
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
    assert_eq!(*r.reply(), padii_proto::HostPortReply::default());
    r.tick(1_000);
    r.tick(1_400);
    r.tick(900);
    assert_eq!(r.reply().longest_gap_us, Some(1_400));

    // A keyboard (the HID spec's, low speed).
    r.attach(HostSpeed::Low, 0);
    let keyboard = Device { bcd_usb: 0x0110, class: 0, subclass: 0, protocol: 0, max_packet0: 8, vid: 0x1234, pid: 1 };
    r.enumerated(&keyboard, &HID_SPEC_KEYBOARD, 0).unwrap();
    let k = r.reply().clone();
    assert!(k.attached);
    assert_eq!((k.attaches, k.enumerated, k.failures, k.detaches), (1, 1, 0, 0));
    assert_eq!((k.speed, k.vid, k.config_len), (Some(HostSpeed::Low), Some(0x1234), Some(34)));
    r.detach(0);
    // The last device stays after the detach.
    assert!(!r.reply().attached);
    assert_eq!((r.reply().detaches, r.reply().vid), (1, Some(0x1234)));
    r.detach(0);
    assert_eq!(r.reply().detaches, 1, "a second detach does not count");

    // A failed attach clears the last device's fields.
    r.attach(HostSpeed::Full, 0);
    r.failed(HostFailure::Timeout);
    let f = r.reply().clone();
    assert_eq!((f.attaches, f.failures, f.last_failure), (2, 1, Some(HostFailure::Timeout)));
    assert_eq!((f.vid, f.config_len, f.interfaces.len()), (None, None, 0));
    r.detach(0);

    // The 360 capture.
    let capture = fixture("xinput-s16-gp2040.bin");
    let (d, config) = split(&capture);
    r.attach(HostSpeed::Full, 0);
    r.enumerated(&d, config, 0).unwrap();
    let x = r.reply().clone();
    assert_eq!((x.attaches, x.enumerated, x.failures, x.detaches), (3, 2, 1, 2));
    assert_eq!(x.last_failure, Some(HostFailure::Timeout), "the last failure stays");
    assert_eq!((x.vid, x.pid, x.interfaces.len()), (Some(0x045E), Some(0x028E), 4));
    assert_eq!(x.longest_gap_us, Some(1_400));

    // A configuration descriptor that does not parse: a failure, with the
    // device descriptor's fields kept.
    r.attach(HostSpeed::Full, 0);
    assert_eq!(r.enumerated(&d, &config[..20], 0), Err(HostFailure::BadDescriptor));
    let b = r.reply();
    assert_eq!((b.failures, b.last_failure, b.vid), (2, Some(HostFailure::BadDescriptor), Some(0x045E)));
    assert_eq!(b.enumerated, 2);
}

/// The input endpoint of each capture, as its endpoint descriptors say
/// (bytes read in the fixtures: `07 05 81 03 …`).
#[test]
fn input_endpoints_of_the_captures() {
    use pad_rp_host_tests::host_record::{Endpoint, input_endpoint};
    let ep = |interface, address, max_packet, interval| Endpoint { interface, address, max_packet, interval };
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

/// The retries of one attach: six tries at most (2026-11-09), the
/// back-off doubles from 250 ms up to 2 s; a failure that a retry cannot
/// fix gives up at once. A timeout after the six tries (a sleeping Pro
/// Controller, 2026-11-12) gets a retry each 2 s, with no end.
#[test]
fn the_retries() {
    use pad_rp_host_tests::host_record::{ASLEEP_RETRY_MS, MAX_TRIES, Next, Tries};
    assert_eq!(MAX_TRIES, 6);
    assert_eq!(ASLEEP_RETRY_MS, 2000);
    let mut t = Tries::new();
    assert_eq!(t.failed(HostFailure::Timeout), Next::Retry { after_ms: 250 });
    assert_eq!(t.failed(HostFailure::Stall), Next::Retry { after_ms: 500 });
    assert_eq!(t.failed(HostFailure::BadPacket), Next::Retry { after_ms: 1000 });
    assert_eq!(t.failed(HostFailure::Timeout), Next::Retry { after_ms: 2000 });
    assert_eq!(t.failed(HostFailure::Timeout), Next::Retry { after_ms: 2000 });
    let mut late = t;
    assert_eq!(t.failed(HostFailure::Stall), Next::GiveUp, "the sixth stall");
    assert_eq!(t.failed(HostFailure::Timeout), Next::Retry { after_ms: ASLEEP_RETRY_MS }, "a timeout goes on");
    for _ in 0..300 {
        assert_eq!(late.failed(HostFailure::Timeout), Next::Retry { after_ms: ASLEEP_RETRY_MS });
    }
    for f in HostFailure::ALL {
        let retry = !matches!(f, HostFailure::Disconnected | HostFailure::TooLarge | HostFailure::NoPipe);
        let want = if retry { Next::Retry { after_ms: 250 } } else { Next::GiveUp };
        assert_eq!(Tries::new().failed(f), want, "{f:?}");
    }
    // The worst case of an attach that gives up: five back-offs, 5.75 s.
    let mut t = Tries::new();
    let mut waits = 0;
    while let Next::Retry { after_ms } = t.failed(HostFailure::Stall) {
        waits += after_ms;
    }
    assert_eq!(waits, 5750);
}

/// The record through a step 2 session: a failed try and a retry, the
/// enumeration, the polls with their reports, a poll failure, the detach;
/// then a new attach clears the reports.
#[test]
fn the_record_with_retries_and_reports() {
    use pad_rp_host_tests::host_record::{Record, input_endpoint};
    let mut r = Record::new();
    r.attach(HostSpeed::Full, 0);
    r.failed(HostFailure::Timeout);
    r.retry();
    let capture = fixture("ds3-gimx-lsusb.bin");
    let (d, config) = split(&capture);
    r.enumerated(&d, config, 0).unwrap();
    let ep = input_endpoint(config).unwrap();
    r.polling(&ep, None);
    // Two reports of the DS3's 49 bytes (its report ID 0x01 first), then
    // a report longer than 64 bytes: its first 64.
    let mut report = [0u8; 49];
    report[0] = 0x01;
    r.report(&report, 0);
    report[3] = 0x10;
    r.report(&report, 0);
    let x = r.reply().clone();
    assert!(x.attached);
    assert_eq!((x.attaches, x.enumerated, x.failures, x.retries), (1, 1, 1, 1));
    assert_eq!((x.report_interface, x.report_endpoint, x.reports), (Some(0), Some(0x81), 2));
    assert_eq!(x.last_report.as_ref().map(HostReport::as_slice), Some(&report[..]));
    assert_eq!(x.last_failure, Some(HostFailure::Timeout), "the try's failure");
    r.report(&[0xAB; 70], 0);
    assert_eq!(r.reply().last_report.as_ref().map(HostReport::as_slice), Some(&[0xAB; 64][..]));
    // A poll that stops: the reason, no new count.
    r.poll_failed(HostFailure::Stall);
    assert_eq!((r.reply().failures, r.reply().last_failure), (1, Some(HostFailure::Stall)));
    // The detach keeps the last device's reports; the next attach clears them.
    r.detach(0);
    assert_eq!((r.reply().reports, r.reply().report_endpoint), (3, Some(0x81)));
    r.attach(HostSpeed::Low, 0);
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

/// A Switch Pro Controller's configuration, made by hand from the USB 2.0
/// layout (§9.6.3, §9.6.5, §9.6.6) and the HID class descriptor (HID 1.11
/// §6.2.1): one HID interface with two endpoints, IN 0x81 and OUT 0x01,
/// 64 bytes each, `bInterval` 8. The real controller's has the same
/// values (tmk's dump, padii-identity's `switch-pro-tmk.bin`).
const SWITCH_PRO_BY_HAND: [u8; 41] = [
    0x09, 0x02, 0x29, 0x00, 0x01, 0x01, 0x00, 0xA0, 0xFA, // configuration: 41 bytes, 1 interface
    0x09, 0x04, 0x00, 0x00, 0x02, 0x03, 0x00, 0x00, 0x00, // interface 0: 2 endpoints, HID
    0x09, 0x21, 0x11, 0x01, 0x00, 0x01, 0x22, 0xCB, 0x00, // HID 1.11, one report descriptor
    0x07, 0x05, 0x81, 0x03, 0x40, 0x00, 0x08, // endpoint 1 IN, interrupt, 64, 8 ms
    0x07, 0x05, 0x01, 0x03, 0x40, 0x00, 0x08, // endpoint 1 OUT, interrupt, 64, 8 ms
];

/// The OUT endpoint of the interface that the pad reads (2026-11-07), as
/// the endpoint descriptors of the captures say. No DS4 capture is in the
/// fixtures yet.
#[test]
fn output_endpoints() {
    use pad_rp_host_tests::host_record::{Endpoint, input_endpoint, output_endpoint};
    let ep = |interface, address, max_packet, interval| Endpoint { interface, address, max_packet, interval };
    // By hand: 0x01, 64 bytes, each 8 frames; the IN endpoint is 0x81.
    assert_eq!(input_endpoint(&SWITCH_PRO_BY_HAND), Some(ep(0, 0x81, 64, 8)));
    assert_eq!(output_endpoint(&SWITCH_PRO_BY_HAND, 0), Some(ep(0, 0x01, 64, 8)));
    // The OUT endpoint before the IN endpoint: the same.
    let mut b = SWITCH_PRO_BY_HAND;
    b[29] = 0x01;
    b[36] = 0x81;
    assert_eq!(output_endpoint(&b, 0), Some(ep(0, 0x01, 64, 8)));
    // Another interface number: none.
    assert_eq!(output_endpoint(&SWITCH_PRO_BY_HAND, 1), None);
    // The real Switch Pro Controller (`07 05 01 03 40 00 08`).
    let capture = fixture("switch-pro-tmk.bin");
    assert_eq!(output_endpoint(split(&capture).1, 0), Some(ep(0, 0x01, 64, 8)));
    // The DS3: 0x02 first (`07 05 02 03 40 00 01`).
    let capture = fixture("ds3-gimx-lsusb.bin");
    assert_eq!(output_endpoint(split(&capture).1, 0), Some(ep(0, 0x02, 64, 1)));
    // The 360 pad: interface 0's 0x02 (`07 05 02 03 20 00 08`), not
    // interface 1's 0x04.
    let capture = fixture("xinput-s16-gp2040.bin");
    assert_eq!(output_endpoint(split(&capture).1, 0), Some(ep(0, 0x02, 32, 8)));
    // The Switch 2 Pro: interface 0's 0x01 (`07 05 01 03 40 00 04`);
    // interface 1 has bulk endpoints only.
    let capture = fixture("switch2-pro-ndeadly.bin");
    let config = split(&capture).1;
    assert_eq!(input_endpoint(config), Some(ep(0, 0x81, 64, 4)));
    assert_eq!(output_endpoint(config, 0), Some(ep(0, 0x01, 64, 4)));
    assert_eq!(output_endpoint(config, 1), None);
    // The boot keyboard has no OUT endpoint.
    assert_eq!(output_endpoint(&HID_SPEC_KEYBOARD, 0), None);
    // A bulk OUT endpoint is not an interrupt one.
    let mut b = SWITCH_PRO_BY_HAND;
    b[37] = 0x02;
    assert_eq!(output_endpoint(&b, 0), None);
    // An OUT endpoint of alternate setting 1 only.
    let mut b = SWITCH_PRO_BY_HAND.to_vec();
    b.truncate(34);
    b.extend([0x09, 0x04, 0x00, 0x01, 0x01, 0x03, 0x00, 0x00, 0x00]);
    b.extend([0x07, 0x05, 0x01, 0x03, 0x40, 0x00, 0x08]);
    b[4] = 1;
    let total = u16::try_from(b.len()).unwrap().to_le_bytes();
    b[2..4].copy_from_slice(&total);
    assert_eq!(output_endpoint(&b, 0), None);
    // Shorter than wTotalLength.
    assert_eq!(output_endpoint(&SWITCH_PRO_BY_HAND[..40], 0), None);
}

/// The tries of one send: one each `bInterval`, for about 100 ms.
#[test]
fn send_tries() {
    use pad_rp_host_tests::host_record::{SEND_WINDOW_US, send_tries};
    assert_eq!(SEND_WINDOW_US, 100_000);
    assert_eq!(send_tries(8), 12);
    assert_eq!(send_tries(1), 100);
    assert_eq!(send_tries(0), 100);
    assert_eq!(send_tries(255), 1, "at least one try");
}

/// The answers of the tries that the device did not take (the long-packet
/// fix, 2026-11-07): each kind is counted, and the last one picks the
/// result.
#[test]
fn send_tally() {
    use pad_rp_host_tests::host_record::{SendTally, TryAnswer as A};
    use padii_proto::host::{HostSendReply, HostSendResult as R};
    let mut t = SendTally::new();
    assert_eq!((t.tries(), t.timeout()), (0, R::NakTimeout));
    assert_eq!(t.reply(R::Sent, 5), HostSendReply { result: Some(R::Sent), time_ms: 5, ..HostSendReply::default() });
    for a in [A::Nak, A::NoAnswer, A::Bad(0x2D), A::NoAnswer, A::Bad(0xC3)] {
        t.add(a);
    }
    assert_eq!((t.tries(), t.timeout()), (5, R::BadHandshake));
    let r = t.reply(t.timeout(), 70);
    assert_eq!((r.naks, r.no_answers, r.bad_handshakes, r.bad_pid), (1, 2, 2, Some(0xC3)));
    t.add(A::NoAnswer);
    assert_eq!(t.timeout(), R::NoAnswer);
    t.add(A::Nak);
    assert_eq!(t.timeout(), R::NakTimeout);
    // The result after an ACK keeps the counts of the tries before it.
    assert_eq!(t.reply(R::Sent, 80).no_answers, 3);
}

/// The hand-off of a send between the config service and the host task.
#[test]
fn the_send_box() {
    use pad_rp_host_tests::host_record::SendBox;
    use padii_proto::host::{HostSendReply, HostSendResult as R};
    let reply = |r, time_ms| HostSendReply { result: Some(r), time_ms, naks: 0, ..HostSendReply::default() };
    let mut b = SendBox::new();
    // No device that the host task polls.
    assert_eq!(b.submit(&[0x80, 0x02], 10), Err(reply(R::NoDevice, 10)));
    // A device with no OUT endpoint.
    b.open(None);
    assert_eq!(b.submit(&[0x80, 0x02], 11), Err(reply(R::NoOutEndpoint, 11)));
    // The Switch Pro's: 64 bytes.
    b.open(Some(64));
    assert_eq!(b.submit(&[0; 65], 12), Err(reply(R::TooLarge, 12)));
    assert_eq!(b.take(), None, "nothing queued");
    assert_eq!(b.submit(&[0x80, 0x02], 13), Ok(()));
    assert_eq!(b.submit(&[0x80, 0x04], 14), Err(reply(R::Busy, 14)));
    assert_eq!(b.collect(), None, "not sent yet");
    assert_eq!(b.take().as_ref().map(HostReport::as_slice), Some(&[0x80, 0x02][..]));
    assert_eq!(b.take(), None, "taken once");
    assert_eq!(b.submit(&[0x80, 0x04], 15), Err(reply(R::Busy, 15)), "busy while it sends");
    let sent = HostSendReply { result: Some(R::Sent), time_ms: 20, naks: 3, ..HostSendReply::default() };
    b.finish(sent);
    assert_eq!(b.collect(), Some(sent));
    assert_eq!(b.collect(), None, "collected once");
    // All 64 bytes fit; a smaller endpoint takes fewer.
    assert_eq!(b.submit(&[0; 64], 21), Ok(()));
    b.take();
    b.finish(sent);
    b.collect();
    b.open(Some(8));
    assert_eq!(b.submit(&[0; 9], 22), Err(reply(R::TooLarge, 22)));
    // The polls stop: a queued send gets `no-device`, a send in the
    // middle `failed`; then no device.
    assert_eq!(b.submit(&[0x01], 23), Ok(()));
    b.close(24);
    assert_eq!(b.collect(), Some(reply(R::NoDevice, 24)));
    b.open(Some(64));
    assert_eq!(b.submit(&[0x01], 25), Ok(()));
    b.take();
    b.close(26);
    b.finish(sent);
    assert_eq!(b.collect(), Some(reply(R::Failed, 26)), "the late finish does not count");
    assert_eq!(b.submit(&[0x01], 27), Err(reply(R::NoDevice, 27)));
    // A reply that no one collected: the next send replaces it.
    b.open(Some(64));
    assert_eq!(b.submit(&[0x01], 28), Ok(()));
    b.take();
    b.finish(sent);
    assert_eq!(b.submit(&[0x02], 29), Ok(()));
    assert_eq!(b.take().as_ref().map(HostReport::as_slice), Some(&[0x02][..]));
}

/// The log of the record (2026-11-07): the 8BitDo dongle's round as the
/// host task writes it. An attach as XInput, its enumeration, a detach
/// (the dongle changes its mode), an attach as a Switch Pro, the polls
/// with the OUT endpoint, a send, the first report.
#[test]
fn the_record_log() {
    use pad_rp_host_tests::host_record::{Record, input_endpoint, output_endpoint};
    use padii_proto::host::{HostEvent, HostEventKind as K, HostSendReply, HostSendResult};
    let ev = |kind, time_ms, id: Option<(u16, u16)>| HostEvent {
        kind: Some(kind),
        time_ms,
        vid: id.map(|i| i.0),
        pid: id.map(|i| i.1),
        ..HostEvent::default()
    };
    let mut r = Record::new();
    let xinput = fixture("xinput-s16-gp2040.bin");
    let (x, x_config) = split(&xinput);
    r.attach(HostSpeed::Full, 1_000);
    r.enumerated(&x, x_config, 1_080).unwrap();
    let ep = input_endpoint(x_config).unwrap();
    let out = output_endpoint(x_config, ep.interface);
    r.polling(&ep, out.as_ref());
    assert_eq!(r.reply().out_endpoint, Some(0x02));
    r.detach(9_500);
    let pro = fixture("switch-pro-tmk.bin");
    let (p, p_config) = split(&pro);
    r.attach(HostSpeed::Full, 10_000);
    let a = r.reply().clone();
    assert_eq!((a.out_endpoint, a.last_report_ms), (None, None), "the attach clears them");
    r.enumerated(&p, p_config, 10_090).unwrap();
    let ep = input_endpoint(p_config).unwrap();
    let out = output_endpoint(p_config, ep.interface);
    r.polling(&ep, out.as_ref());
    let sent =
        HostSendReply { result: Some(HostSendResult::Sent), time_ms: 40_000, naks: 0, ..HostSendReply::default() };
    r.sent(&sent);
    r.report(&[0x81, 0x02], 40_008);
    r.report(&[0x81, 0x02, 0x00], 40_016);
    let x = r.reply().clone();
    assert_eq!((x.out_endpoint, x.last_report_ms, x.sends, x.events), (Some(0x01), Some(40_016), 1, 7));
    let send = HostEvent { result: Some(HostSendResult::Sent), ..ev(K::Send, 40_000, None) };
    let want = [
        ev(K::Attach, 1_000, None),
        ev(K::Enumerated, 1_080, Some((0x045E, 0x028E))),
        ev(K::Detach, 9_500, Some((0x045E, 0x028E))),
        ev(K::Attach, 10_000, None),
        ev(K::Enumerated, 10_090, Some((0x057E, 0x2009))),
        send,
        ev(K::FirstReport, 40_008, None),
    ];
    assert_eq!(x.log.iter().copied().collect::<Vec<_>>(), want, "one first report only");
    // A full 64-byte report stays whole (the IMU block of a 0x30 report
    // is its last 36 bytes).
    let mut full = [0u8; 64];
    full[0] = 0x30;
    full[63] = 0x5A;
    r.report(&full, 40_024);
    assert_eq!(r.reply().last_report.as_ref().map(HostReport::as_slice), Some(&full[..]));
    // A detach with no enumeration has no ID; the log keeps the last 8.
    r.detach(41_000);
    r.attach(HostSpeed::Low, 42_000);
    r.detach(42_500);
    let x = r.reply().clone();
    assert_eq!(x.events, 10);
    assert_eq!(x.log.len(), 8);
    assert_eq!(x.log.iter().next().copied(), Some(ev(K::Detach, 9_500, Some((0x045E, 0x028E)))));
    assert_eq!(x.log.iter().last().copied(), Some(ev(K::Detach, 42_500, None)));
    assert_eq!(x.sends, 1, "the sends are since the boot");
}

/// A fake host task for the channel: it sends at once and the device takes
/// the bytes after 2 NAKs.
#[cfg(feature = "host-port")]
struct FakeLink(std::sync::Mutex<pad_rp_host_tests::host_record::SendBox>);

#[cfg(feature = "host-port")]
impl pad_rp_host_tests::channel::HostLink for FakeLink {
    fn submit(&self, bytes: &[u8]) -> Result<(), padii_proto::HostSendReply> {
        self.0.lock().unwrap().submit(bytes, 7)
    }

    fn poll_done(&self, _: &mut core::task::Context<'_>) -> core::task::Poll<padii_proto::HostSendReply> {
        use padii_proto::host::{HostSendReply, HostSendResult};
        let mut b = self.0.lock().unwrap();
        if b.take().is_some() {
            b.finish(HostSendReply {
                result: Some(HostSendResult::Sent),
                time_ms: 9,
                naks: 2,
                ..HostSendReply::default()
            });
        }
        b.collect().map_or(core::task::Poll::Pending, core::task::Poll::Ready)
    }

    fn submit_control(&self, c: &padii_proto::HostControl<'_>) -> Option<padii_proto::HostControlReply> {
        CONTROL.lock().unwrap().submit(c, 7)
    }

    /// The device answers each IN with string 0 (US English only).
    fn poll_control(&self, _: &mut core::task::Context<'_>) -> core::task::Poll<padii_proto::HostControlReply> {
        use padii_proto::host::{HostControlData, HostControlReply, HostControlResult};
        let mut b = CONTROL.lock().unwrap();
        if let Some(c) = b.take() {
            let data = c.is_in().then(|| HostControlData::from_slice(&[0x04, 0x03, 0x09, 0x04]));
            b.finish(HostControlReply { result: Some(HostControlResult::Done), time_ms: 11, data });
        }
        b.collect().map_or(core::task::Poll::Pending, core::task::Poll::Ready)
    }

    fn switch(&self, req: &padii_proto::HostSwitch) -> padii_proto::HostSwitchReply {
        SWITCH.lock().unwrap().request(req, 13)
    }

    /// The pure part of the firmware's reply, at 5000 ms.
    fn relay_delay(&self, reset: bool) -> padii_proto::RelayDelayReply {
        pad_rp_host_tests::relay_delay::reply(reset, 5_000)
    }
}

/// The fake host task's Switch host.
#[cfg(feature = "host-port")]
static SWITCH: std::sync::Mutex<pad_rp_host_tests::host_switch::SwitchHost> =
    std::sync::Mutex::new(pad_rp_host_tests::host_switch::SwitchHost::new());

/// `HostSwitch` (2026-11-07): the capability, `500` with no host task, a
/// read, the rumble and the automatic handshake.
#[cfg(feature = "host-port")]
#[test]
fn the_channel_runs_the_switch_host() {
    use pad_rp_host_tests::host_record::SendBox;
    use padii_proto::{HostSwitch, SwitchState};
    static LINK: std::sync::LazyLock<FakeLink> =
        std::sync::LazyLock::new(|| FakeLink(std::sync::Mutex::new(SendBox::new())));
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let f = pad.ep0_in(Ep0Op::Hello(Hello { nonce: 1 })).unwrap();
    let Reply::Hello(h) = reply(&f) else { panic!() };
    assert!(h.capabilities.has(Cap::HostSwitch));
    let read = Request::HostSwitch(HostSwitch::default());
    assert_eq!(code(&pad.error(t, 1, &read)), Code::NotSupported, "no host task");
    pad.svc.set_host_link(&*LINK);
    let f = pad.request(t, 2, &read);
    let Reply::HostSwitch(r) = reply(&f) else { panic!("{:?}", reply(&f)) };
    assert_eq!((r.state, r.auto, r.rumble), (Some(SwitchState::Idle), true, None));
    let buzz = [0x28, 0x88, 0x60, 0x61, 0x28, 0x88, 0x60, 0x61];
    let f = pad.request(t, 3, &Request::HostSwitch(HostSwitch { rumble: Some(buzz), auto: Some(false) }));
    let Reply::HostSwitch(r) = reply(&f) else { panic!() };
    assert_eq!((r.auto, r.rumble), (false, Some(buzz)));
    let f = pad.request(t, 4, &Request::HostSwitch(HostSwitch { rumble: None, auto: Some(true) }));
    let Reply::HostSwitch(r) = reply(&f) else { panic!() };
    assert!(r.auto);
    // No banner, no config change.
    assert!(pad.pcs.is_empty(), "{:?}", pad.pcs);
}

/// `RelayDelay` (2026-11-12): the capability, `500` with no host task, a
/// read with no copy yet, and the reset's time.
#[cfg(feature = "host-port")]
#[test]
fn the_channel_reads_the_relay_delays() {
    use pad_rp_host_tests::host_record::SendBox;
    use padii_proto::RelayDelay;
    static LINK: std::sync::LazyLock<FakeLink> =
        std::sync::LazyLock::new(|| FakeLink(std::sync::Mutex::new(SendBox::new())));
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let f = pad.ep0_in(Ep0Op::Hello(Hello { nonce: 1 })).unwrap();
    let Reply::Hello(h) = reply(&f) else { panic!() };
    assert!(h.capabilities.has(Cap::RelayDelay));
    let read = Request::RelayDelay(RelayDelay { reset: false });
    assert_eq!(code(&pad.error(t, 1, &read)), Code::NotSupported, "no host task");
    pad.svc.set_host_link(&*LINK);
    let f = pad.request(t, 2, &Request::RelayDelay(RelayDelay { reset: true }));
    let Reply::RelayDelay(r) = reply(&f) else { panic!("{:?}", reply(&f)) };
    assert_eq!((r.to_endpoint.count, r.to_host.count), (0, 0));
    // The fake's clock stays at 5000 ms: 0 ms since that reset.
    let f = pad.request(t, 3, &read);
    let Reply::RelayDelay(r) = reply(&f) else { panic!() };
    assert_eq!((r.to_endpoint.count, r.since_ms), (0, 0));
    assert!(pad.pcs.is_empty(), "{:?}", pad.pcs);
}

/// The fake host task's control transfers.
#[cfg(feature = "host-port")]
static CONTROL: std::sync::Mutex<pad_rp_host_tests::host_record::ControlBox> =
    std::sync::Mutex::new(pad_rp_host_tests::host_record::ControlBox::new());

/// `HostControl` (2026-11-07): the capability, a refusal, the host task's
/// reply with the IN data, and a bad request.
#[cfg(feature = "host-port")]
#[test]
fn the_channel_runs_a_control_transfer() {
    use pad_rp_host_tests::host_record::SendBox;
    use padii_proto::host::{HostControl, HostControlResult};
    static LINK: std::sync::LazyLock<FakeLink> =
        std::sync::LazyLock::new(|| FakeLink(std::sync::Mutex::new(SendBox::new())));
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let f = pad.ep0_in(Ep0Op::Hello(Hello { nonce: 1 })).unwrap();
    let Reply::Hello(h) = reply(&f) else { panic!() };
    assert!(h.capabilities.has(Cap::HostControl));
    let get = HostControl { request_type: 0x80, request: 0x06, value: 0x0300, index: 0, length: 255, data: &[] };
    assert_eq!(code(&pad.error(t, 1, &Request::HostControl(get))), Code::NotSupported, "no host task");
    pad.svc.set_host_link(&*LINK);
    let f = pad.request(t, 2, &Request::HostControl(get));
    let Reply::HostControl(r) = reply(&f) else { panic!("{:?}", reply(&f)) };
    assert_eq!((r.result, r.time_ms, r.data), (Some(HostControlResult::NoDevice), 7, None));
    CONTROL.lock().unwrap().open();
    let f = pad.request(t, 3, &Request::HostControl(get));
    let Reply::HostControl(r) = reply(&f) else { panic!() };
    assert_eq!(r.result, Some(HostControlResult::Done));
    assert_eq!(r.data.unwrap().as_slice(), [0x04, 0x03, 0x09, 0x04]);
    let idle = HostControl { request_type: 0x21, request: 0x0A, value: 0, index: 0, length: 0, data: &[] };
    let f = pad.request(t, 4, &Request::HostControl(idle));
    let Reply::HostControl(r) = reply(&f) else { panic!() };
    assert_eq!((r.result, r.data), (Some(HostControlResult::Done), None));
    let long = HostControl { length: 256, ..get };
    let f = pad.request(t, 5, &Request::HostControl(long));
    let Reply::HostControl(r) = reply(&f) else { panic!() };
    assert_eq!(r.result, Some(HostControlResult::BadRequest));
    assert!(pad.pcs.is_empty(), "{:?}", pad.pcs);
}

/// `HostSend` (2026-11-07): the capability, the host task's reply, a
/// refusal, and `500` with no host task.
#[cfg(feature = "host-port")]
#[test]
fn the_channel_sends() {
    use pad_rp_host_tests::host_record::SendBox;
    use padii_proto::host::{HostSend, HostSendReply, HostSendResult};
    static LINK: std::sync::LazyLock<FakeLink> =
        std::sync::LazyLock::new(|| FakeLink(std::sync::Mutex::new(SendBox::new())));
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let f = pad.ep0_in(Ep0Op::Hello(Hello { nonce: 1 })).unwrap();
    let Reply::Hello(h) = reply(&f) else { panic!() };
    assert!(h.capabilities.has(Cap::HostSend));
    let send = Request::HostSend(HostSend { bytes: &[0x80, 0x02] });
    assert_eq!(code(&pad.error(t, 1, &send)), Code::NotSupported, "no host task");
    pad.svc.set_host_link(&*LINK);
    let f = pad.request(t, 2, &send);
    let Reply::HostSend(r) = reply(&f) else { panic!("{:?}", reply(&f)) };
    assert_eq!(
        r,
        HostSendReply { result: Some(HostSendResult::NoDevice), time_ms: 7, naks: 0, ..HostSendReply::default() }
    );
    LINK.0.lock().unwrap().open(Some(64));
    let f = pad.request(t, 3, &send);
    let Reply::HostSend(r) = reply(&f) else { panic!() };
    assert_eq!(
        r,
        HostSendReply { result: Some(HostSendResult::Sent), time_ms: 9, naks: 2, ..HostSendReply::default() }
    );
    let f = pad.request(t, 4, &Request::HostSend(HostSend { bytes: &[0; 65] }));
    let Reply::HostSend(r) = reply(&f) else { panic!() };
    assert_eq!(r.result, Some(HostSendResult::TooLarge));
    // No banner, no config change.
    assert!(pad.pcs.is_empty(), "{:?}", pad.pcs);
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
    assert_eq!(r, padii_proto::HostPortReply::default());
    let mut rec = Record::new();
    rec.attach(HostSpeed::Low, 0);
    rec.enumerated(&Device::parse(&fixture("ds3-gimx-lsusb.bin")).unwrap(), &HID_SPEC_KEYBOARD, 0).unwrap();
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
    assert!(!h.capabilities.has(Cap::HostSend));
    assert_eq!(code(&pad.error(t, 1, &Request::HostPort(HostPort {}))), Code::NotSupported);
    let send = Request::HostSend(padii_proto::host::HostSend { bytes: &[0x80, 0x02] });
    assert_eq!(code(&pad.error(t, 2, &send)), Code::NotSupported);
    assert!(!h.capabilities.has(Cap::HostSwitch));
    let switch = Request::HostSwitch(padii_proto::HostSwitch::default());
    assert_eq!(code(&pad.error(t, 3, &switch)), Code::NotSupported);
}

/// The control transfer's hand-off (2026-11-07): the checks of a request,
/// busy, the reply, and the close in the middle of a transfer.
#[test]
fn control_box() {
    use pad_rp_host_tests::host_record::{ControlBox, control_reply};
    use padii_proto::host::{HostControl, HostControlReply, HostControlResult as R};
    let mut b = ControlBox::new();
    // String 1 in US English (USB 2.0 §9.4.3).
    let get = HostControl { request_type: 0x80, request: 0x06, value: 0x0301, index: 0x0409, length: 255, data: &[] };
    assert_eq!(b.submit(&get, 1), Some(control_reply(R::NoDevice, 1)));
    let too_long = HostControl { length: 256, ..get };
    assert_eq!(b.submit(&too_long, 1), Some(control_reply(R::BadRequest, 1)), "a bad request before no device");
    b.open();
    let refuse = |c: HostControl<'_>| b.clone().submit(&c, 2).unwrap().result;
    assert_eq!(refuse(too_long), Some(R::BadRequest), "IN over 255");
    assert_eq!(refuse(HostControl { data: &[1], ..get }), Some(R::BadRequest), "data with an IN");
    let out = HostControl { request_type: 0x21, request: 0x09, value: 0x0200, index: 0, length: 2, data: &[1, 2] };
    assert_eq!(refuse(HostControl { length: 3, ..out }), Some(R::BadRequest), "OUT data not wLength");
    assert_eq!(refuse(HostControl { length: 65, data: &[0; 65], ..out }), Some(R::BadRequest), "OUT over 64");
    assert_eq!(b.submit(&get, 3), None);
    assert_eq!(b.submit(&out, 3), Some(control_reply(R::Busy, 3)));
    let c = b.take().unwrap();
    assert_eq!(c.setup, [0x80, 0x06, 0x01, 0x03, 0x09, 0x04, 0xFF, 0x00]);
    assert!(c.is_in());
    assert_eq!((c.value(), c.length()), (0x0301, 255));
    assert_eq!(b.take(), None);
    assert_eq!(b.collect(), None, "not done yet");
    let done = HostControlReply { result: Some(R::Done), time_ms: 5, data: None };
    b.finish(done.clone());
    assert_eq!(b.collect(), Some(done));
    assert_eq!(b.collect(), None);
    // A detach while the host task runs a transfer: `failed`; a queued one:
    // `no-device`. Then the box refuses.
    assert_eq!(b.submit(&out, 6), None);
    assert_eq!(b.take().unwrap().data.as_slice(), [1, 2]);
    b.close(7);
    assert_eq!(b.collect(), Some(control_reply(R::Failed, 7)));
    b.open();
    assert_eq!(b.submit(&out, 8), None);
    b.close(9);
    assert_eq!(b.collect(), Some(control_reply(R::NoDevice, 9)));
    assert_eq!(b.submit(&out, 10), Some(control_reply(R::NoDevice, 10)));
}

/// Each control transfer goes into the log with its time, its result and
/// its `wValue` (2026-11-07): the round compares a drop with them.
#[test]
fn the_log_has_the_control_transfers() {
    use pad_rp_host_tests::host_record::{Record, control_reply};
    use padii_proto::host::{HostControlResult, HostEventKind};
    let mut r = Record::new();
    r.controlled(&control_reply(HostControlResult::Done, 3_100), 0x0301);
    r.controlled(&control_reply(HostControlResult::Timeout, 3_700), 0x2200);
    let log = &r.reply().log.0;
    assert_eq!(r.reply().events, 2);
    assert_eq!(log[0].kind, Some(HostEventKind::Control));
    assert_eq!((log[0].time_ms, log[0].control, log[0].value), (3_100, Some(HostControlResult::Done), Some(0x0301)));
    assert_eq!((log[1].time_ms, log[1].control, log[1].value), (3_700, Some(HostControlResult::Timeout), Some(0x2200)));
    assert_eq!((log[1].result, log[1].vid), (None, None));
    assert_eq!(r.reply().sends, 0, "a control transfer is not a send");
}

/// The root port's first read (2026-11-11, as a Switch 1: 18 bytes asked
/// on address 0; 64 before, as Linux): the 18-byte reply of each device,
/// and a first packet of 8 bytes, give
/// `bMaxPacketSize0`. The bytes of the receivers are the usbmon captures
/// of the Linux binds (`docs/m6-rounds.md`, 2026-11-07); the keyboard's
/// are the pad's own keyboard identity (`keyboard-channel.bin`).
#[test]
fn the_first_read() {
    use pad_rp_host_tests::host_enum::FIRST_READ_LEN;
    use pad_rp_host_tests::host_record::first_descriptor;
    assert_eq!(FIRST_READ_LEN, 18);
    let ultimate =
        [0x12, 0x01, 0x00, 0x02, 0xFF, 0xFF, 0xFF, 0x40, 0xC8, 0x2D, 0x06, 0x31, 0x14, 0x01, 0x01, 0x02, 0x03, 0x01];
    let ultimate_switch =
        [0x12, 0x01, 0x00, 0x02, 0x00, 0x00, 0x00, 0x40, 0x7E, 0x05, 0x09, 0x20, 0x00, 0x02, 0x01, 0x02, 0x03, 0x01];
    let pro3 =
        [0x12, 0x01, 0x00, 0x02, 0x00, 0x00, 0x00, 0x40, 0xC8, 0x2D, 0x0B, 0x31, 0x00, 0x01, 0x01, 0x02, 0x00, 0x01];
    for d in [&ultimate[..], &ultimate_switch, &pro3, &fixture("keyboard-channel.bin")[..18]] {
        assert_eq!(first_descriptor(d), Some(64), "{d:02x?}");
        assert!(Device::parse(d).is_some(), "the full read after the reset still parses: {d:02x?}");
    }
    // A low-speed device sends one packet of 8 bytes first.
    let low = [0x12, 0x01, 0x10, 0x01, 0x00, 0x00, 0x00, 0x08];
    assert_eq!(first_descriptor(&low), Some(8));
    // Not a device descriptor: too short, another type, a bad size.
    assert_eq!(first_descriptor(&ultimate[..7]), None);
    assert_eq!(first_descriptor(&[0x09, 0x02, 0x29, 0x00, 0x01, 0x01, 0x00, 0xA0]), None);
    assert_eq!(first_descriptor(&[0x12, 0x01, 0x00, 0x02, 0x00, 0x00, 0x00, 0x07]), None);
}
