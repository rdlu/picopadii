//! `padctl host`: the host port's record as text, from padii-proto's golden
//! replies (`25-host-port*.rep.cbor`, `26-host-send*.rep.cbor`,
//! `27-host-control*.rep.cbor`).

use padctl::host::{ControlArgs, changes, control_lines, event_line, parse_control, parse_hex, send_line, show};
use padii_proto::{Incoming, Reply, decode_reply_frame, frame::Header};

fn reply(name: &str) -> Reply<'static> {
    let path = format!("{}/../../crates/padii-proto/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let msg = std::fs::read(path).unwrap();
    let mut frame = Header::reply(0, 0).to_bytes().to_vec();
    frame.extend_from_slice(&msg);
    let frame: &'static [u8] = frame.leak();
    match decode_reply_frame(frame) {
        Ok(Incoming::Reply(_, r)) => r,
        other => panic!("{name}: {other:?}"),
    }
}

fn golden(name: &str) -> padii_proto::HostPortReply {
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
    let r = padii_proto::host::HostSendReply {
        result: Some(padii_proto::host::HostSendResult::NoAnswer),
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
    use padii_proto::host::{HostEvent, HostEventKind, HostFailure, HostReport, HostSendResult};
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
        ..HostEvent::default()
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
    drops.in_bad_packets = 2;
    assert_eq!(changes(Some(&now), &drops), ["IN dropped: +3 with a bad CRC, +1 of the wrong toggle, +2 bad packets"]);
    assert!(
        show(&drops).contains("IN dropped:  3 with a bad CRC, 1 of the wrong toggle, 2 bad packets (since the boot)\n")
    );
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

/// `padctl host control` (2026-11-07): the golden replies as text.
#[test]
fn control_replies() {
    let Reply::HostControl(r) = reply("27-host-control.rep.cbor") else { panic!() };
    assert_eq!(control_lines(&r), ["    3.120 s control: done, 4 bytes in", "  04 03 09 04"]);
    let Reply::HostControl(r) = reply("27-host-control-no-device.rep.cbor") else { panic!() };
    assert_eq!(control_lines(&r), ["    0.900 s control: no-device"]);
    // 20 bytes: two lines.
    let long = padii_proto::HostControlReply { data: Some(padii_proto::HostControlData::from_slice(&[0xAA; 20])), ..r };
    let lines = control_lines(&long);
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[2], "  aa aa aa aa");
}

/// The words of `padctl host control`: hex fields, a decimal length, OUT
/// data, and the refusals.
#[test]
fn control_words() {
    let string0 = parse_control(&["80", "06", "0300", "0000", "255"]).unwrap();
    assert_eq!(
        string0,
        ControlArgs { request_type: 0x80, request: 0x06, value: 0x0300, index: 0, length: 255, data: vec![] }
    );
    let idle = parse_control(&["21", "0A", "0000", "0000", "0"]).unwrap();
    assert_eq!((idle.request_type, idle.request, idle.length), (0x21, 0x0A, 0));
    let report = parse_control(&["81", "06", "2200", "0000", "203"]).unwrap();
    assert_eq!((report.value, report.length), (0x2200, 203));
    let hex_len = parse_control(&["80", "06", "0x0100", "0", "0x12"]).unwrap();
    assert_eq!((hex_len.value, hex_len.length), (0x0100, 18));
    let out = parse_control(&["21", "09", "0200", "0000", "2", "01", "02"]).unwrap();
    assert_eq!(out.data, [1, 2]);
    assert!(parse_control(&["80", "06", "0300", "0000"]).is_err(), "no LENGTH");
    assert!(parse_control(&["80", "06", "0300", "0000", "256"]).is_err(), "IN over 255");
    assert!(parse_control(&["80", "06", "0300", "0000", "2", "01", "02"]).is_err(), "DATA with an IN");
    assert!(parse_control(&["21", "09", "0200", "0000", "3", "01", "02"]).is_err(), "LENGTH not the DATA");
    assert!(parse_control(&["180", "06", "0300", "0000", "2"]).is_err(), "TYPE over a byte");
    assert!(parse_control(&["80", "06", "zz", "0000", "2"]).is_err(), "not hex");
}

/// A control transfer in the log: its result and its `wValue`.
#[test]
fn control_events() {
    use padii_proto::host::{HostControlResult, HostEvent, HostEventKind};
    let e = HostEvent {
        kind: Some(HostEventKind::Control),
        time_ms: 3_100,
        control: Some(HostControlResult::Done),
        value: Some(0x0301),
        ..HostEvent::default()
    };
    assert_eq!(event_line(&e), "    3.100 s control: done, wValue 0301");
}

fn switch_golden(name: &str) -> padii_proto::HostSwitchReply {
    let Reply::HostSwitch(r) = reply(name) else { panic!("{name} is not a HostSwitch reply") };
    r
}

/// The Switch host (2026-11-07): the Pro 3 receiver streaming, the
/// Ultimate receiver stopped, and no Switch device (`28-host-switch*`).
#[test]
fn switch_records() {
    use padctl::host_switch::show;
    let s = show(&switch_golden("28-host-switch.rep.cbor"));
    assert!(s.contains("handshake: streaming (automatic on)"), "{s}");
    assert!(s.contains("product:   Pro Controller"), "{s}");
    assert!(s.contains("MAC:       e4:17:d8:a5:95:d3"), "{s}");
    assert!(s.contains("firmware:  03.48, type 3 (Pro Controller)"), "{s}");
    assert!(s.contains("13513 full, 83/s, 0 gaps"), "{s}");
    assert!(s.contains("buttons 000000 L   +161   +483 R   -161  +1080 gyro     -2    -19    -19"), "{s}");
    assert!(s.contains("rumble:    28 88 60 61 28 88 60 61 (16 reports 10 sent)"), "{s}");
    let s = show(&switch_golden("28-host-switch-no-stream.rep.cbor"));
    assert!(s.contains("stopped: no-stream, at the wait for the first full report"), "{s}");
    assert!(s.contains("MAC:       e4:17:d8:80:3d:fb"), "{s}");
    let s = show(&switch_golden("28-host-switch-idle.rep.cbor"));
    assert_eq!(s, "switch host:\n  handshake: idle (automatic on)\n");
}

/// The relay (2026-11-08) and the Adapter 2's placeholder
/// (`28-host-switch-relay`, `28-host-switch-placeholder`).
#[test]
fn relay_records() {
    use padctl::host_switch::show;
    let s = show(&switch_golden("28-host-switch-relay.rep.cbor"));
    assert!(s.contains("added:     relay"), "{s}");
    assert!(s.contains("relay:     active, fresh: copies, last report 3 ms ago"), "{s}");
    assert!(s.contains("relayed:   2460 copies, 12 neutral reports"), "{s}");
    assert!(s.contains("PC rumble: 28 88 60 61 28 88 60 61 (4 changes forwarded)"), "{s}");
    let s = show(&switch_golden("28-host-switch-placeholder.rep.cbor"));
    assert!(s.contains("handshake: placeholder (automatic on)"), "{s}");
    assert!(s.contains("added:     off"), "{s}");
    assert!(!s.contains("relay:"), "{s}");
}

#[test]
fn switch_watch() {
    use padctl::host_switch::changes;
    let idle = switch_golden("28-host-switch-idle.rep.cbor");
    let streaming = switch_golden("28-host-switch.rep.cbor");
    assert_eq!(changes(None, &idle), ["            switch: idle"]);
    let lines = changes(Some(&idle), &streaming);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].ends_with("switch: streaming"), "{lines:?}");
    assert!(lines[1].contains("switch 83/s buttons 000000"), "{lines:?}");
    // The IMU's noise alone prints nothing; a button does.
    let mut next = streaming.clone();
    next.gyro = padii_proto::List::from_slice(&[-5, -17, -20]);
    next.last_ms = Some(219_012);
    assert!(changes(Some(&streaming), &next).is_empty());
    next.buttons = Some(0x08);
    let lines = changes(Some(&streaming), &next);
    assert!(lines[0].contains("buttons 000008"), "{lines:?}");
}

/// The wait for a device that does not answer yet (2026-11-12): one line
/// for the state, with its step; the tries each second change nothing.
#[test]
fn switch_waiting() {
    use padctl::host_switch::{changes, state_line};
    let r = padii_proto::HostSwitchReply {
        state: Some(padii_proto::SwitchState::Waiting),
        step: Some(0x0000),
        attempts: 1,
        ..padii_proto::HostSwitchReply::new(true)
    };
    let line = state_line(&r);
    assert!(line.starts_with("waiting: the device does not answer yet (a try each 1 s), at "), "{line}");
    let lines = changes(None, &r);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(!lines[0].contains("attempt"), "{lines:?}");
    let mut later = r.clone();
    later.resends = 9;
    later.send_failures = 10;
    assert!(changes(Some(&r), &later).is_empty());
}

#[test]
fn rumble_words() {
    use padctl::host_switch::{parse_handshake, parse_rumble};
    assert_eq!(parse_rumble(&["off"]).unwrap(), [0x00, 0x01, 0x40, 0x40, 0x00, 0x01, 0x40, 0x40]);
    assert_eq!(parse_rumble(&["68", "0"]).unwrap(), [0x28, 0x88, 0x60, 0x62, 0x00, 0x01, 0x40, 0x40]);
    let raw = parse_rumble(&["raw", "28", "88", "60", "61", "2888", "6061"]).unwrap();
    assert_eq!(raw, [0x28, 0x88, 0x60, 0x61, 0x28, 0x88, 0x60, 0x61]);
    assert!(parse_rumble(&["101", "0"]).is_err());
    assert!(parse_rumble(&["raw", "28 88"]).is_err());
    assert!(parse_rumble(&[]).is_err());
    assert_eq!(parse_handshake("off").unwrap().auto, Some(false));
    assert!(parse_handshake("maybe").is_err());
}

/// The attach trace (2026-11-09, `28-host-switch-trace`): a warm attach,
/// its failed first read with the stage and the answer, the read on the
/// old address, and the enumeration.
#[test]
fn attach_trace() {
    use padctl::host_switch::show;
    let s = show(&switch_golden("28-host-switch-trace.rep.cbor"));
    assert!(s.contains("first sample: full; 0 empty samples before the first attach; 1 resumes"), "{s}");
    assert!(s.contains("  0.412 s attach (warm: a resume first)\n"), "{s}");
    assert!(
        s.contains(
            "  0.913 s first-read 500 ms into the try: timeout; GET_DESCRIPTOR device on address 0, setup stage, \
             no-answer, 255 SETUPs\n"
        ),
        "{s}"
    );
    assert!(s.contains("  0.964 s old-address: timeout; GET_DESCRIPTOR device on address 1"), "{s}");
    assert!(s.contains("  9.120 s enumerated 310b\n"), "{s}");
}

/// The session end before a restart (2026-11-09, `28-host-switch-end`):
/// the steps of the boot before come first, with their own times.
#[test]
fn session_end_trace() {
    use padctl::host_switch::show;
    let s = show(&switch_golden("28-host-switch-end.rep.cbor"));
    assert!(s.contains("  41.230 s end-command 80 05 (the boot before): taken\n"), "{s}");
    assert!(s.contains("  41.246 s end-reply 81 05 (the boot before)\n"), "{s}");
    assert!(s.contains("  41.402 s end-reset (the boot before): it answered, 310b\n"), "{s}");
    assert!(s.contains("  0.498 s attach (warm: a resume first)\n"), "{s}");
    assert!(s.contains("  0.631 s enumerated 310b\n"), "{s}");
}

/// The carried session (2026-11-09, `28-host-switch-carry` and
/// `28-host-switch-carry-failed`): the carry of the boot before, the
/// adopt with no reset, the first report; and an adopt that failed.
#[test]
fn carried_session_trace() {
    use padctl::host_switch::show;
    let s = show(&switch_golden("28-host-switch-carry.rep.cbor"));
    assert!(s.contains("  52.310 s carry-saved 2009 on address 1 (the boot before)\n"), "{s}");
    assert!(s.contains("  0.402 s attach (warm: a resume first)\n"), "{s}");
    assert!(s.contains("  0.531 s adopted 2009 on address 1: no reset, no enumeration\n"), "{s}");
    assert!(s.contains("  0.540 s first-report (0 toggle drops)\n"), "{s}");
    let s = show(&switch_golden("28-host-switch-carry-failed.rep.cbor"));
    assert!(
        s.contains(
            "  0.733 s adopt-failed (check): timeout; GET_DESCRIPTOR device on address 1, data stage, nak, 1 SETUPs\n"
        ),
        "{s}"
    );
    assert!(s.contains("  9.020 s enumerated 310b\n"), "{s}");
}

/// The relay's delays (2026-11-12, `34-relay-delay*`).
#[test]
fn relay_delays() {
    use padctl::host_switch::delay_text;
    let Reply::RelayDelay(r) = reply("34-relay-delay.rep.cbor") else { panic!("not a RelayDelay reply") };
    let s = delay_text(&r);
    assert!(s.starts_with("relay delay (the last 12.0 s):\n"), "{s}");
    assert!(s.contains("to endpoint  1000 copies, mean 412 µs, p50 <= 500 µs, p99 <= 4000 µs, max 7950 µs"), "{s}");
    assert!(s.contains("0-250:180 250-500:420 500-1000:330"), "{s}");
    assert!(s.contains("16000+:0"), "{s}");
    assert!(s.contains("to host      998 copies, mean 5000 µs, p50 <= 8000 µs, p99 <= 9100 µs, max 9100 µs"), "{s}");
    let Reply::RelayDelay(r) = reply("34-relay-delay-none.rep.cbor") else { panic!() };
    assert_eq!(delay_text(&r), "relay delay (the last 0.0 s):\n  to endpoint  no copy\n  to host      no copy\n");
    assert!(!delay_text(&r).contains("replaced"));
    // Latest wins: the replaced copies.
    let Reply::RelayDelay(r) = reply("34-relay-delay-replaced.rep.cbor") else { panic!() };
    let s = delay_text(&r);
    assert!(s.contains("to endpoint  1120 copies"), "{s}");
    assert!(s.contains("to host      1000 copies, mean 4100 µs"), "{s}");
    assert!(s.ends_with("  replaced     120 copies (a newer copy took their place before the host read)\n"), "{s}");
}
