//! `padctl host`: the host port's record as text, from pad-proto's golden
//! replies (`25-host-port*.rep.cbor`, `26-host-send*.rep.cbor`).

use pad_proto::{Incoming, Reply, decode_reply_frame, frame::Header};
use padctl::host::{changes, parse_hex, send_line, show};

fn reply(name: &str) -> Reply<'static> {
    let path = format!("{}/../../crates/pad-proto/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let msg = std::fs::read(path).unwrap();
    let mut frame = Header::reply(0, 0).to_bytes().to_vec();
    frame.extend_from_slice(&msg);
    let frame: &'static [u8] = frame.leak();
    match decode_reply_frame(frame) {
        Ok(Incoming::Reply(_, r)) => r,
        other => panic!("{name}: {other:?}"),
    }
}

fn golden(name: &str) -> pad_proto::HostPortReply {
    let Reply::HostPort(r) = reply(name) else { panic!("{name} is not a HostPort reply") };
    r
}

#[test]
fn a_wired_360_pad() {
    let s = show(&golden("25-host-port.rep.cbor"));
    assert!(s.contains("attached:    yes"), "{s}");
    assert!(s.contains("attaches:    3 (enumerated 2, failed 1, retries 1); detaches: 2"), "{s}");
    assert!(s.contains("last error:  timeout"), "{s}");
    assert!(s.contains("id:        045e:028e"), "{s}");
    assert!(s.contains("speed:     full"), "{s}");
    assert!(s.contains("class:     ff/ff/ff (vendor)"), "{s}");
    assert!(s.contains("interface 0: ff/5d/01 (vendor, Xbox 360 (XInput))"), "{s}");
    assert!(s.contains("interface 3: ff/fd/13 (vendor)"), "{s}");
    assert!(s.contains("USB:       2.00"), "{s}");
    assert!(s.contains("config:    153 bytes"), "{s}");
    assert!(s.contains("longest gap: 1.18 ms between two frames"), "{s}");
    // Step 2 (2026-11-07): the input endpoint, the reports, core 1's wait.
    assert!(s.contains("input:     interface 0, endpoint 81"), "{s}");
    assert!(s.contains("reports:   1234, last: 00 14 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00\n"), "{s}");
    assert!(s.contains("core 1 wait: 15.06 ms"), "{s}");
    assert!(s.contains("places:    oled 0f000123, lights 04000456, config 0a000007, events 01000002"), "{s}");
    // The send (2026-11-07): the OUT endpoint, the count, the log.
    assert!(s.contains("output:    endpoint 02 (padctl host send)"), "{s}");
    assert!(s.contains("sends:       1\n"), "{s}");
    assert!(s.contains("log (the last 5 of 7 events):"), "{s}");
    assert!(s.contains("     41.000 s detach\n"), "{s}");
    assert!(s.contains("     52.180 s enumerated 045e:028e\n"), "{s}");
    assert!(s.contains("     52.189 s first-report\n"), "{s}");
    assert!(s.contains("     60.002 s send: sent\n"), "{s}");
}

/// `padctl host send`: the reply's line.
#[test]
fn send_replies() {
    let Reply::HostSend(r) = reply("26-host-send.rep.cbor") else { panic!() };
    assert_eq!(send_line(&r), "   61.250 s send: sent, after 3 NAKs");
    let Reply::HostSend(r) = reply("26-host-send-no-device.rep.cbor") else { panic!() };
    assert_eq!(send_line(&r), "    1.200 s send: no-device");
    // The long-packet fix (2026-11-07): each kind of try apart.
    let r = pad_proto::host::HostSendReply {
        result: Some(pad_proto::host::HostSendResult::NoAnswer),
        time_ms: 2_000,
        naks: 1,
        no_answers: 10,
        bad_handshakes: 1,
        bad_pid: Some(0x2D),
    };
    assert_eq!(
        send_line(&r),
        "    2.000 s send: no-answer, after 1 NAK, 10 no answers, 1 bad handshake, last bad PID 2d"
    );
}

/// `--watch`: the reports each second, on the pad's clock.
#[test]
fn report_rates() {
    use padctl::host::report_rate;
    assert_eq!(report_rate(Some(1_000), 10, Some(1_200), 35), Some(125.0));
    assert_eq!(report_rate(None, 10, Some(1_200), 35), None);
    assert_eq!(report_rate(Some(1_200), 10, Some(1_200), 10), None);
}

/// The bytes of `padctl host send`: the forms of the round's messages.
#[test]
fn hex_bytes() {
    assert_eq!(parse_hex(&["80", "02"]), Ok(vec![0x80, 0x02]));
    assert_eq!(parse_hex(&["8002"]), Ok(vec![0x80, 0x02]));
    assert_eq!(parse_hex(&["80,02"]), Ok(vec![0x80, 0x02]));
    assert_eq!(parse_hex(&["0x80", "0X02"]), Ok(vec![0x80, 0x02]));
    let sub = "01 00 00 01 40 40 00 01 40 40 03 30";
    let words: Vec<&str> = sub.split(' ').collect();
    assert_eq!(parse_hex(&words), Ok(vec![0x01, 0, 0, 0x01, 0x40, 0x40, 0, 0x01, 0x40, 0x40, 0x03, 0x30]));
    assert!(parse_hex(&["8"]).is_err());
    assert!(parse_hex(&["zz"]).is_err());
    assert!(parse_hex(&["0x"]).is_err());
    assert_eq!(parse_hex(&["00"; 64]).map(|b| b.len()), Ok(64));
    assert!(parse_hex(&["00"; 65]).is_err());
}

/// `padctl host --watch`: the first read prints the log; then only the
/// new events, a new failure and a new report.
#[test]
fn watch_changes() {
    use pad_proto::host::{HostEvent, HostEventKind, HostFailure, HostReport, HostSendResult};
    let first = golden("25-host-port.rep.cbor");
    let lines = changes(None, &first);
    assert_eq!(lines[0], "attached, 045e:028e; 1234 reports, 1 sends; the log:");
    assert_eq!(lines.len(), 1 + 5 + 1, "{lines:#?}");
    assert!(lines[6].ends_with("report #1234, 20 bytes: 00 14 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00"));
    assert!(changes(Some(&first), &first).is_empty(), "no change, no line");
    // Two new events, a new failure, new report bytes (a full 64-byte
    // report: all of it shows).
    let mut now = first.clone();
    let send = HostEvent {
        kind: Some(HostEventKind::Send),
        time_ms: 70_000,
        result: Some(HostSendResult::NakTimeout),
        ..HostEvent::default()
    };
    let detach = HostEvent {
        kind: Some(HostEventKind::Detach),
        time_ms: 70_500,
        vid: Some(0x045E),
        pid: Some(0x028E),
        result: None,
    };
    now.log.0.push(send).unwrap();
    now.log.0.push(detach).unwrap();
    now.events += 2;
    now.failures += 1;
    now.last_failure = Some(HostFailure::Stall);
    let mut full = [0u8; 64];
    full[0] = 0x30;
    full[63] = 0xAB;
    now.last_report = Some(HostReport::from_slice(&full));
    now.last_report_ms = Some(70_100);
    now.reports += 25;
    let lines = changes(Some(&first), &now);
    assert_eq!(lines[0], "   70.000 s send: nak-timeout");
    assert_eq!(lines[1], "   70.500 s detach 045e:028e");
    assert_eq!(lines[2], "failure: stall (failed tries since the boot: 2)");
    assert!(lines[3].starts_with("   70.100 s report #1259, +25 (5/s), 64 bytes: 30 00"), "{}", lines[3]);
    assert!(lines[3].ends_with(" 00 ab"), "{}", lines[3]);
    assert_eq!(lines.len(), 4);
    // More new events than the log keeps.
    let mut many = now.clone();
    many.events += 20;
    assert!(changes(Some(&now), &many)[0].starts_with("(13 events not seen"), "{:?}", changes(Some(&now), &many));
    // Dropped IN packets (2026-11-07): a line in the watch and in `show`.
    let mut drops = now.clone();
    drops.in_bad_crc = 3;
    drops.in_toggle_drops = 1;
    assert_eq!(changes(Some(&now), &drops), ["IN dropped: +3 with a bad CRC, +1 of the wrong toggle"]);
    assert!(show(&drops).contains("IN dropped:  3 with a bad CRC, 1 of the wrong toggle (since the boot)\n"));
}

#[test]
fn a_failed_attach_and_no_device() {
    let s = show(&golden("25-host-port-failed.rep.cbor"));
    assert!(s.contains("last error:  stall"), "{s}");
    assert!(s.contains("speed:     low"), "{s}");
    assert!(s.contains("no descriptor read"), "{s}");
    let s = show(&golden("25-host-port-none.rep.cbor"));
    assert!(s.contains("attached:    no"), "{s}");
    assert!(s.contains("no device since the boot"), "{s}");
    assert!(!s.contains("longest gap"), "{s}");
}
