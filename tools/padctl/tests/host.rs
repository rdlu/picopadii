//! `padctl host`: the host port's record as text, from pad-proto's golden
//! replies (`25-host-port*.rep.cbor`).

use pad_proto::{Incoming, Reply, decode_reply_frame, frame::Header};
use padctl::host::show;

fn golden(name: &str) -> pad_proto::HostPortReply {
    let path = format!("{}/../../crates/pad-proto/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let msg = std::fs::read(path).unwrap();
    let mut frame = Header::reply(0, 0).to_bytes().to_vec();
    frame.extend_from_slice(&msg);
    let Ok(Incoming::Reply(_, Reply::HostPort(r))) = decode_reply_frame(&frame) else {
        panic!("{name} is not a HostPort reply")
    };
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
