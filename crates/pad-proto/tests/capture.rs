//! The capture log (2026-11-11): the bytes of the format table in
//! `src/capture.rs`, written here by hand, read back; the recorder writes
//! the same bytes; the stream limit; a full log.

use pad_proto::capture::*;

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
    let crc = pad_config::crc::crc32(&[&head[..], &body[..]].concat());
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
    ];
    for (i, e) in events.iter().enumerate() {
        assert_eq!(usize::from(e.code()), i, "{e:?}");
    }
}
