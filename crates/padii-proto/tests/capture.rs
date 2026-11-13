//! The capture log (2026-11-11): the bytes of the format table in
//! `src/capture.rs`, written here by hand, read back; the recorder writes
//! the same bytes; the stream limit; a full log.

use padii_proto::capture::*;

/// The Switch Pro's stream reports: `0x30` on IN 1.
const SWITCH_PRO: [Stream; 1] = [Stream { ep: 0x81, id: Some(0x30) }];
const STREAM_REPORT: u8 = 0x30;

/// The log of the format table, by hand: an attach at 10 000 µs, a
/// GET_DESCRIPTOR of the device descriptor, its IN data stage (18 bytes,
/// the length only), an OUT report `80 02` padded to 64 bytes, the
/// address 5, and 3 stream reports from 40 000 µs to 40 016 µs.
fn entries() -> Vec<u8> {
    [
        &[0x00, 0x01, 0x10, 0x27, 0x00, 0x00, 0x00][..],
        &[0x01, 0x08, 0x20, 0x4E, 0x00, 0x00, 0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 0x40, 0x00],
        &[0x04, 0x02, 0x84, 0x4E, 0x00, 0x00, 0x80, 0x12],
        &[0x02, 0x04, 0x30, 0x75, 0x00, 0x00, 0x01, 0x40, 0x80, 0x02],
        &[0x00, 0x02, 0x38, 0x75, 0x00, 0x00, 0x07, 0x05],
        &[0x00, 0x09, 0x50, 0x9C, 0x00, 0x00, 0x0D, 0x03, 0x00, 0x00, 0x00, 0x40, 0x9C, 0x00, 0x00],
    ]
    .concat()
}

/// The header of [`entries`]: stopped for the time (2) at 31 000 000 µs,
/// 6 entries, 1 dropped, 3 stream reports not in full.
fn log() -> Vec<u8> {
    let body = entries();
    let mut head = vec![0x55, 0x53, 0x42, 0x4C, 0x01, 0x02, 0x00, 0x00];
    head.extend((body.len() as u32).to_le_bytes());
    head.extend(6u32.to_le_bytes());
    head.extend(1u32.to_le_bytes());
    head.extend(3u32.to_le_bytes());
    head.extend(31_000_000u32.to_le_bytes());
    let crc = padii_config::crc::crc32(&[&head[..], &body[..]].concat());
    [head, crc.to_le_bytes().to_vec(), body].concat()
}

const LINES: &str = "\
10000 event - - attach
20000 setup 00 8 8006000100004000
20100 in 80 18 -
30000 out 01 64 80020000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000
30008 event - - address 5
40016 event - - skipped count=3 first=40000
";

#[test]
fn a_log_reads_as_the_format_table_says() {
    let bytes = log();
    let c = Capture::parse(&bytes).unwrap();
    assert_eq!(c.stop, Some(Stop::Time));
    assert_eq!((c.entries, c.dropped, c.skipped, c.stop_us), (6, 1, 3, 31_000_000));
    assert_eq!(c.len(), bytes.len());
    let text: String = c.iter().map(|e| format!("{}\n", e.unwrap())).collect();
    assert_eq!(text, LINES);
    // Bytes after the log do not count (the flash after it).
    let more = [&bytes[..], &[0xFF; 40]].concat();
    assert_eq!(Capture::parse(&more).unwrap().len(), bytes.len());
}

#[test]
fn the_recorder_writes_the_same_bytes() {
    let mut r = Recorder::<256>::new();
    r.set_streams(&SWITCH_PRO);
    r.event(10_000, Event::Attach);
    r.setup(20_000, &[0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 0x40, 0x00]);
    r.input_len(20_100, EP0_IN, 18);
    let mut report = [0u8; 64];
    report[..2].copy_from_slice(&[0x80, 0x02]);
    r.out(30_000, 0x01, &report);
    r.event(30_008, Event::Address(5));
    // Four stream reports in full after the reset, then a count.
    let mut stream = [0u8; 64];
    stream[0] = STREAM_REPORT;
    for t in 0..STREAM_KEPT {
        r.input(35_000 + u32::from(t), 0x81, &stream);
    }
    for t in [40_000, 40_008, 40_016] {
        r.input(t, 0x81, &stream);
    }
    let mut want = entries();
    // The four kept stream reports sit before the count.
    let kept: Vec<u8> = (0..STREAM_KEPT)
        .flat_map(|t| [&[0x03, 0x03][..], &(35_000 + u32::from(t)).to_le_bytes(), &[0x81, 0x40, 0x30]].concat())
        .collect();
    let at = want.len() - 15;
    want.splice(at..at, kept);
    let bytes = r.finish(Stop::Time, 31_000_000).to_vec();
    assert_eq!(&bytes[HEADER_LEN..], &want[..]);
    let c = Capture::parse(&bytes).unwrap();
    assert_eq!((c.entries, c.dropped, c.skipped), (10, 0, 3));
}

#[test]
fn a_bus_reset_keeps_four_stream_reports_again() {
    let mut r = Recorder::<4096>::new();
    r.set_streams(&SWITCH_PRO);
    let stream = [STREAM_REPORT, 1, 2];
    for t in 0..10 {
        r.input(t, 0x81, &stream);
    }
    // A reply is in full, after the count.
    r.input(100, 0x81, &[0x21, 0x05]);
    r.event(200, Event::Reset);
    for t in 300..310 {
        r.input(t, 0x81, &stream);
    }
    // EP0's IN is never a stream report.
    r.input(400, EP0_IN, &stream);
    let bytes = r.finish(Stop::Full, 500).to_vec();
    let c = Capture::parse(&bytes).unwrap();
    let lines: Vec<String> = c.iter().map(|e| e.unwrap().to_string()).collect();
    assert_eq!(
        lines,
        [
            "0 in 81 3 300102",
            "1 in 81 3 300102",
            "2 in 81 3 300102",
            "3 in 81 3 300102",
            "9 event - - skipped count=6 first=4",
            "100 in 81 2 2105",
            "200 event - - reset",
            "300 in 81 3 300102",
            "301 in 81 3 300102",
            "302 in 81 3 300102",
            "303 in 81 3 300102",
            "309 event - - skipped count=6 first=304",
            "400 in 80 3 300102",
        ]
    );
    assert_eq!(c.skipped, 12);
    // The stop writes the count that waits.
    let mut r = Recorder::<4096>::new();
    r.set_streams(&SWITCH_PRO);
    for t in 0..6 {
        r.input(t, 0x81, &stream);
    }
    r.stop();
    r.event(10, Event::Detach);
    let bytes = r.finish(Stop::Time, 20).to_vec();
    let c = Capture::parse(&bytes).unwrap();
    let last = c.iter().last().unwrap().unwrap().to_string();
    assert_eq!(last, "5 event - - skipped count=2 first=4");
    assert_eq!(c.entries, 5);
}

#[test]
fn a_full_log_keeps_its_start_and_counts_the_rest() {
    // Room for the header and three 14-byte setups.
    let mut r = Recorder::<{ HEADER_LEN + 3 * 14 + 5 }>::new();
    for t in 0..5 {
        r.setup(t, &[0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 0x12, t as u8]);
    }
    assert!(r.is_full());
    // A short entry after the full one does not fit in the gap either.
    r.event(10, Event::Ack);
    assert_eq!((r.entries(), r.dropped()), (3, 3));
    let bytes = r.finish(Stop::Full, 11).to_vec();
    let c = Capture::parse(&bytes).unwrap();
    assert_eq!(c.stop, Some(Stop::Full));
    let times: Vec<u32> = c.iter().map(|e| e.unwrap().t_us).collect();
    assert_eq!(times, [0, 1, 2]);
    assert_eq!(c.dropped, 3);
}

#[test]
fn a_bad_log_does_not_read() {
    let good = log();
    assert_eq!(Capture::parse(&good[..20]).err(), Some(CaptureError::TooShort));
    assert_eq!(Capture::parse(&good[..good.len() - 1]).err(), Some(CaptureError::TooShort));
    let mut bad = good.clone();
    bad[0] = b'X';
    assert_eq!(Capture::parse(&bad).err(), Some(CaptureError::Magic));
    let mut bad = good.clone();
    bad[4] = 2;
    assert_eq!(Capture::parse(&bad).err(), Some(CaptureError::Version(2)));
    let mut bad = good.clone();
    *bad.last_mut().unwrap() ^= 1;
    assert_eq!(Capture::parse(&bad).err(), Some(CaptureError::Crc));
    // The erased flash.
    assert_eq!(Capture::parse(&[0xFF; 64]).err(), Some(CaptureError::Magic));
}

#[test]
fn the_codes_are_fixed() {
    let stops: Vec<(u8, &str)> = Stop::ALL.iter().map(|s| (s.code(), s.name())).collect();
    assert_eq!(stops, [(1, "full"), (2, "time"), (3, "no-configuration")]);
    let events = [
        Event::Attach,
        Event::Detach,
        Event::Reset,
        Event::Suspend,
        Event::Resume,
        Event::PowerOn,
        Event::PowerOff,
        Event::Address(0),
        Event::Configured,
        Event::Deconfigured,
        Event::Ack,
        Event::Stall,
        Event::Abort,
        Event::Skipped { count: 0, first_us: 0 },
        Event::Repeated { ep: 0, count: 0, first_us: 0 },
    ];
    for (i, e) in events.iter().enumerate() {
        assert_eq!(usize::from(e.code()), i, "{e:?}");
    }
}

/// The lines of a finished log.
fn lines<const N: usize>(r: &mut Recorder<N>) -> Vec<String> {
    let bytes = r.finish(Stop::Time, 1_000_000).to_vec();
    let c = Capture::parse(&bytes).unwrap();
    c.iter().map(|e| e.unwrap().to_string()).collect()
}

/// A mode whose stream is every report on its endpoint (the HID
/// gamepad): any first byte counts; another endpoint does not.
#[test]
fn a_stream_of_every_report_on_an_endpoint() {
    let mut r = Recorder::<4096>::new();
    r.set_streams(&[Stream { ep: 0x81, id: None }]);
    for t in 0..6u32 {
        r.input(t, 0x81, &[t as u8, 0x80, 0x80]);
    }
    // The channel's vendor IN endpoint is not a stream.
    r.input(10, 0x82, &[0x01, 0x02]);
    assert_eq!(
        lines(&mut r),
        [
            "0 in 81 3 008080",
            "1 in 81 3 018080",
            "2 in 81 3 028080",
            "3 in 81 3 038080",
            "5 event - - skipped count=2 first=4",
            "10 in 82 2 0102",
        ]
    );
}

/// XInput's stream is the input report (type 0x00); its LED report
/// (type 0x01) stays in full. No stream set: all in full.
#[test]
fn a_stream_of_one_report_type() {
    let mut r = Recorder::<4096>::new();
    r.set_streams(&[Stream { ep: 0x81, id: Some(0x00) }]);
    let input = [0x00, 0x14, 0x10];
    for t in 0..5 {
        r.input(t, 0x81, &input);
    }
    r.input(5, 0x81, &[0x01, 0x03, 0x06]);
    let l = lines(&mut r);
    assert_eq!(l[4], "4 event - - skipped count=1 first=4");
    assert_eq!(l[5], "5 in 81 3 010306");
    let mut r = Recorder::<4096>::new();
    for t in 0..6 {
        r.input(t, 0x81, &input);
    }
    assert_eq!(lines(&mut r).len(), 6);
    assert!(!Stream { ep: 0x81, id: Some(0x30) }.matches(0x81, &[0x21]));
    assert!(!Stream { ep: EP0_IN, id: None }.matches(EP0_IN, &[]), "EP0 is never a stream");
}

/// An OUT packet the same as the last one on its endpoint is counted;
/// the first is in full; another packet ends the run; EP0 is never
/// counted; a bus reset starts again.
#[test]
fn repeated_out_packets_are_counted() {
    let mut r = Recorder::<4096>::new();
    let rumble = [0x00, 0x08, 0x00, 0x40, 0x40];
    for t in 0..5 {
        r.out(t, 0x02, &rumble);
    }
    // Another endpoint keeps its own last packet.
    r.out(10, 0x01, &rumble);
    r.out(11, 0x02, &rumble);
    // The same bytes with more zeros after them are another packet.
    r.out(12, 0x02, &[0x00, 0x08, 0x00, 0x40, 0x40, 0x00]);
    // EP0's data stages are always in full.
    r.out(20, EP0_OUT, &[0x01]);
    r.out(21, EP0_OUT, &[0x01]);
    r.event(30, Event::Reset);
    r.out(31, 0x02, &[0x00, 0x08, 0x00, 0x40, 0x40, 0x00]);
    assert_eq!(r.repeated(), 5);
    let bytes = r.finish(Stop::Time, 40).to_vec();
    let c = Capture::parse(&bytes).unwrap();
    let l: Vec<String> = c.iter().map(|e| e.unwrap().to_string()).collect();
    assert_eq!(
        l,
        [
            "0 out 02 5 0008004040",
            "4 event - - repeated ep=02 count=4 first=1",
            "10 out 01 5 0008004040",
            "11 event - - repeated ep=02 count=1 first=11",
            "12 out 02 6 000800404000",
            "20 out 00 1 01",
            "21 out 00 1 01",
            "30 event - - reset",
            "31 out 02 6 000800404000",
        ]
    );
    assert_eq!(c.repeated(), 5);
}

/// The Switch's `21 21` subcommands differ in their counter byte: each
/// is in full (the round of 2026-11-11 had one each 16 ms).
#[test]
fn the_switch_subcommands_with_a_counter_stay() {
    let mut r = Recorder::<4096>::new();
    r.set_streams(&SWITCH_PRO);
    for n in 0..4u8 {
        r.out(u32::from(n) * 16_000, 0x01, &[0x01, n, 0, 1, 0x40, 0x40, 0, 1, 0x40, 0x40, 0x21, 0x21]);
    }
    assert_eq!(r.repeated(), 0);
    assert_eq!(lines(&mut r).len(), 4);
}

/// With every slot taken, a new endpoint's packets are all in full.
#[test]
fn more_out_endpoints_than_slots() {
    let mut r = Recorder::<4096>::new();
    for ep in 1..=(OUT_SLOTS as u8 + 1) {
        r.out(0, ep, &[ep]);
        r.out(1, ep, &[ep]);
    }
    assert_eq!(r.repeated(), OUT_SLOTS as u32);
}

/// The XSM3 flag is header byte 6; a log with no flag reads as before.
#[test]
fn the_xsm3_flag() {
    let mut r = Recorder::<256>::new();
    r.set_flags(FLAG_XSM3);
    r.event(0, Event::Attach);
    let bytes = r.finish(Stop::Time, 1).to_vec();
    assert_eq!(bytes[6], 0x01);
    let c = Capture::parse(&bytes).unwrap();
    assert!(c.is_xsm3());
    assert!(!Capture::parse(&log()).unwrap().is_xsm3());
    // `clear` keeps the flags and the streams.
    r.clear();
    r.event(0, Event::Attach);
    assert!(Capture::parse(r.finish(Stop::Time, 1)).unwrap().is_xsm3());
}

/// The `repeated` event's bytes: code 14, the endpoint, the count, the
/// first time.
#[test]
fn the_repeated_event_bytes() {
    let mut r = Recorder::<256>::new();
    r.out(0x10, 0x02, &[0x05]);
    r.out(0x20, 0x02, &[0x05]);
    r.out(0x30, 0x02, &[0x05]);
    let bytes = r.finish(Stop::Time, 0x40).to_vec();
    let body = &bytes[HEADER_LEN..];
    assert_eq!(
        body,
        [
            &[0x02, 0x03, 0x10, 0x00, 0x00, 0x00, 0x02, 0x01, 0x05][..],
            &[0x00, 0x0A, 0x30, 0x00, 0x00, 0x00, 0x0E, 0x02, 0x02, 0x00, 0x00, 0x00, 0x20, 0x00, 0x00, 0x00],
        ]
        .concat()
    );
}

/// The arm marker: 16 bytes; the erased flash is no marker.
#[test]
fn the_arm_marker() {
    assert_eq!(&ARM_MARKER, b"USBA\x01\0\0\0arm-next");
    let mut page = [0xFF; MARKER_PAGE_LEN];
    assert!(!is_arm_marker(&page));
    page[..16].copy_from_slice(&ARM_MARKER);
    assert!(is_arm_marker(&page));
    assert!(!is_arm_marker(&ARM_MARKER[..15]));
}

// --- the host port (2026-11-11, the capture proxy's stage 2) ---------------------

/// The host port's entries by hand: bit 7 of the kind. An attach at
/// 1 000 µs, a SETUP of the device descriptor, an OUT report `80 02` of 2
/// bytes on `01`, an IN reply `81 02` of 64 bytes on `81`.
#[test]
fn a_host_port_entry_has_bit_7_of_its_kind() {
    let body = [
        &[0x80, 0x01, 0xE8, 0x03, 0x00, 0x00, 0x00][..],
        &[0x81, 0x08, 0xD0, 0x07, 0x00, 0x00, 0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 0x12, 0x00],
        &[0x82, 0x04, 0xB8, 0x0B, 0x00, 0x00, 0x01, 0x02, 0x80, 0x02],
        &[0x83, 0x04, 0xA0, 0x0F, 0x00, 0x00, 0x81, 0x40, 0x81, 0x02],
    ]
    .concat();
    let mut r = Recorder::<256>::new();
    r.set_flags(FLAG_PROXY);
    r.side_event(Side::Host, 1_000, Event::Attach);
    r.side_setup(Side::Host, 2_000, &[0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 0x12, 0x00]);
    r.side_out(Side::Host, 3_000, 0x01, &[0x80, 0x02]);
    let mut reply = [0u8; 64];
    reply[..2].copy_from_slice(&[0x81, 0x02]);
    r.side_input(Side::Host, 4_000, 0x81, &reply);
    let bytes = r.finish(Stop::Time, 5_000).to_vec();
    assert_eq!(&bytes[HEADER_LEN..], &body[..]);
    assert_eq!(bytes[6], 0x02, "header byte 6, bit 1: the proxy");
    let c = Capture::parse(&bytes).unwrap();
    assert!(c.is_proxy() && !c.is_xsm3());
    let lines: Vec<String> = c.iter().map(|e| e.unwrap().to_string()).collect();
    let zeros = "00".repeat(62);
    assert_eq!(
        lines,
        [
            "1000 h-event - - attach".to_string(),
            "2000 h-setup 00 8 8006000100001200".to_string(),
            "3000 h-out 01 2 8002".to_string(),
            format!("4000 h-in 81 64 8102{zeros}"),
        ]
    );
    assert!(c.iter().all(|e| e.unwrap().side == Side::Host));
}

/// Each side counts its own stream reports and its own repeated OUT
/// packets; the counts go out with the side's mark.
#[test]
fn each_side_has_its_own_runs() {
    let mut r = Recorder::<4096>::new();
    r.set_streams(&SWITCH_PRO);
    r.set_side_streams(Side::Host, &SWITCH_PRO);
    let stream = [STREAM_REPORT, 1];
    // The proxy: each report of the device goes to the console.
    for t in 0..6 {
        r.side_input(Side::Host, 10 * t, 0x81, &stream);
        r.input(10 * t + 1, 0x81, &stream);
    }
    // The same rumble report on both sides, twice.
    for t in [100, 200] {
        r.out(t, 0x01, &[0x10, 0x00]);
        r.side_out(Side::Host, t + 1, 0x01, &[0x10, 0x00]);
    }
    // A host port attach starts its runs again, not the device side's.
    r.side_event(Side::Host, 300, Event::Attach);
    r.side_input(Side::Host, 310, 0x81, &stream);
    r.input(311, 0x81, &stream);
    let bytes = r.finish(Stop::Time, 400).to_vec();
    let c = Capture::parse(&bytes).unwrap();
    let lines: Vec<String> = c.iter().map(|e| e.unwrap().to_string()).collect();
    assert_eq!(
        lines,
        [
            "0 h-in 81 2 3001",
            "1 in 81 2 3001",
            "10 h-in 81 2 3001",
            "11 in 81 2 3001",
            "20 h-in 81 2 3001",
            "21 in 81 2 3001",
            "30 h-in 81 2 3001",
            "31 in 81 2 3001",
            "51 event - - skipped count=2 first=41",
            "50 h-event - - skipped count=2 first=40",
            "100 out 01 2 1000",
            "101 h-out 01 2 1000",
            "200 event - - repeated ep=01 count=1 first=200",
            "201 h-event - - repeated ep=01 count=1 first=201",
            "300 h-event - - attach",
            "310 h-in 81 2 3001",
            "311 event - - skipped count=1 first=311",
        ]
    );
    assert_eq!(c.skipped, 5);
}
