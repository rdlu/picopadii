//! `padctl host` (2026-11-06): the host port's record as text. Read
//! only: what the pad saw on its USB host port since the boot.

use pad_proto::host::HostPortReply;

/// A name for a USB class code (the USB-IF's defined class codes); `None`
/// for a code that this list does not have.
pub fn class_name(class: u8, subclass: u8, protocol: u8) -> Option<&'static str> {
    Some(match (class, subclass, protocol) {
        (0x00, _, _) => "per interface",
        (0x03, 0x01, 0x01) => "HID, boot keyboard",
        (0x03, 0x01, 0x02) => "HID, boot mouse",
        (0x03, _, _) => "HID",
        (0x08, _, _) => "mass storage",
        (0x09, _, _) => "hub",
        (0x01, _, _) => "audio",
        (0x02, _, _) | (0x0A, _, _) => "CDC",
        (0x0E, _, _) => "video",
        (0xE0, _, _) => "wireless",
        (0xEF, _, _) => "miscellaneous",
        (0xFF, 0x5D, _) => "vendor, Xbox 360 (XInput)",
        (0xFF, 0x47, 0xD0) => "vendor, Xbox One (GIP)",
        (0xFF, _, _) => "vendor",
        _ => return None,
    })
}

fn class_text(class: u8, subclass: u8, protocol: u8) -> String {
    let codes = format!("{class:02x}/{subclass:02x}/{protocol:02x}");
    match class_name(class, subclass, protocol) {
        Some(n) => format!("{codes} ({n})"),
        None => codes,
    }
}

/// The names of the tasks in `late_places`, in the firmware's order.
const LATE_TASKS: [&str; 4] = ["oled", "lights", "config", "events"];

/// Bytes as hex pairs: `01 7f 80`.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

/// The record as text: the counts, then the last device.
pub fn show(r: &HostPortReply) -> String {
    let mut s = String::new();
    s += &format!("attached:    {}\n", if r.attached { "yes" } else { "no" });
    s += &format!(
        "attaches:    {} (enumerated {}, failed {}, retries {}); detaches: {}\n",
        r.attaches, r.enumerated, r.failures, r.retries, r.detaches
    );
    if let Some(f) = r.last_failure {
        s += &format!("last error:  {}\n", f.name());
    }
    if let Some(us) = r.longest_gap_us {
        let note = if us > 3_000 { " (over 3 ms: a full-speed device can suspend)" } else { "" };
        s += &format!("longest gap: {:.2} ms between two frames{note}\n", f64::from(us) / 1000.0);
    }
    if let Some(us) = r.longest_wait_us {
        s += &format!("core 1 wait: {:.2} ms at most between two runs of a 1 ms task\n", f64::from(us) / 1000.0);
        if !r.late_places.is_empty() {
            let places: Vec<String> =
                r.late_places.iter().zip(LATE_TASKS).map(|(p, name)| format!("{name} {p:08x}")).collect();
            s += &format!("  places:    {}\n", places.join(", "));
        }
    }
    if r.attaches == 0 {
        s += "no device since the boot\n";
        return s;
    }
    s += if r.attached { "the device:\n" } else { "the last device (detached):\n" };
    if let Some(speed) = r.speed {
        s += &format!("  speed:     {}\n", speed.name());
    }
    if let (Some(v), Some(p)) = (r.vid, r.pid) {
        s += &format!("  id:        {v:04x}:{p:04x}\n");
    }
    if let (Some(c), Some(sc), Some(p)) = (r.class, r.subclass, r.protocol) {
        s += &format!("  class:     {}\n", class_text(c, sc, p));
    }
    if let Some(b) = r.bcd_usb {
        s += &format!("  USB:       {:x}.{:02x}\n", b >> 8, b & 0xFF);
    }
    if let Some(m) = r.max_packet0 {
        s += &format!("  EP0 size:  {m}\n");
    }
    if let Some(n) = r.config_len {
        s += &format!("  config:    {n} bytes\n");
    }
    for i in r.interfaces.iter() {
        s += &format!("  interface {}: {}\n", i.number, class_text(i.class, i.subclass, i.protocol));
    }
    if r.vid.is_none() {
        s += "  no descriptor read: see the last error\n";
    }
    if let (Some(i), Some(e)) = (r.report_interface, r.report_endpoint) {
        s += &format!("  input:     interface {i}, endpoint {e:02x}\n");
    } else if r.config_len.is_some() {
        s += "  input:     no HID or XInput endpoint to read\n";
    }
    if r.reports > 0 || r.report_endpoint.is_some() {
        match &r.last_report {
            Some(b) => s += &format!("  reports:   {}, last: {}\n", r.reports, hex(b.as_slice())),
            None => s += &format!("  reports:   {}\n", r.reports),
        }
    }
    s
}
