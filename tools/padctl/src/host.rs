//! `padctl host` (2026-11-06): the host port's record as text. Read
//! only: what the pad saw on its USB host port since the boot.
//!
//! `padctl host send` and `padctl host --watch` (2026-11-07): the bytes
//! of a send, its reply, and the changes of the record between two reads.

use pad_proto::host::{
    HostEvent, HostEventKind, HostFailure, HostPortReply, HostSendReply, HostSendResult, MAX_HOST_REPORT,
};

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
    show_send(r, &mut s);
    s
}

/// The log and the send (2026-11-07) in [`show`]'s text.
fn show_send(r: &HostPortReply, s: &mut String) {
    if let Some(e) = r.out_endpoint {
        *s += &format!("  output:    endpoint {e:02x} (padctl host send)\n");
    } else if r.report_endpoint.is_some() {
        *s += "  output:    no interrupt OUT endpoint\n";
    }
    if r.sends > 0 {
        *s += &format!("sends:       {}\n", r.sends);
    }
    if !r.log.is_empty() {
        *s += &format!("log (the last {} of {} events):\n", r.log.len(), r.events);
        for e in r.log.iter() {
            *s += &format!("  {}\n", event_line(e));
        }
    }
}

/// A time of the pad's record (ms since the boot) as seconds.
pub fn time_text(ms: u32) -> String {
    format!("{:>9.3} s", f64::from(ms) / 1000.0)
}

/// One event of the log: its time, its kind, the device's ID or the send's
/// result.
pub fn event_line(e: &HostEvent) -> String {
    let kind = e.kind.map_or("(a newer kind)", HostEventKind::name);
    let mut s = format!("{} {kind}", time_text(e.time_ms));
    if let (Some(v), Some(p)) = (e.vid, e.pid) {
        s += &format!(" {v:04x}:{p:04x}");
    }
    if e.kind == Some(HostEventKind::Send) {
        s += &format!(": {}", e.result.map_or("(a newer result)", HostSendResult::name));
    }
    s
}

/// The reply of `padctl host send`.
pub fn send_line(r: &HostSendReply) -> String {
    let result = r.result.map_or("(a newer result)", HostSendResult::name);
    let naks = match r.naks {
        0 => String::new(),
        1 => ", after 1 NAK".to_string(),
        n => format!(", after {n} NAKs"),
    };
    format!("{} send: {result}{naks}", time_text(r.time_ms))
}

/// The bytes of `padctl host send`: hex pairs, in one word or in many
/// (`80 02`, `8002`, `80,02`, `0x80 0x02`). At most 64 bytes.
pub fn parse_hex(words: &[&str]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    for w in words.iter().flat_map(|w| w.split(',')).filter(|w| !w.is_empty()) {
        let digits = w.strip_prefix("0x").or_else(|| w.strip_prefix("0X")).unwrap_or(w);
        if digits.is_empty() || !digits.len().is_multiple_of(2) {
            return Err(format!("{w}: give each byte as two hex digits (80 02, or 8002)"));
        }
        for pair in digits.as_bytes().chunks(2) {
            let text = std::str::from_utf8(pair).map_err(|_| format!("{w}: not hex"))?;
            out.push(u8::from_str_radix(text, 16).map_err(|_| format!("{w}: not hex"))?);
        }
    }
    if out.len() > MAX_HOST_REPORT {
        return Err(format!("{} bytes: one send takes at most {MAX_HOST_REPORT}", out.len()));
    }
    Ok(out)
}

/// What changed from `before` to `now` for `padctl host --watch`: the new
/// events of the log, a new report, a new failure. One line each. `None`
/// before: the first read, with the whole log.
pub fn changes(before: Option<&HostPortReply>, now: &HostPortReply) -> Vec<String> {
    let mut out = Vec::new();
    let Some(b) = before else {
        let id = match (now.vid, now.pid) {
            (Some(v), Some(p)) => format!(", {v:04x}:{p:04x}"),
            _ => String::new(),
        };
        let attached = if now.attached { "attached" } else { "no device attached" };
        out.push(format!("{attached}{id}; {} reports, {} sends; the log:", now.reports, now.sends));
        out.extend(now.log.iter().map(event_line));
        if let Some(r) = &now.last_report {
            out.push(report_line(now.last_report_ms, now.reports, None, r.as_slice()));
        }
        return out;
    };
    // The new events: the log has the last of them.
    let new = usize::try_from(now.events.wrapping_sub(b.events)).unwrap_or(usize::MAX);
    if new > now.log.len() {
        out.push(format!("({} events not seen: more than the log keeps)", new - now.log.len()));
    }
    out.extend(now.log.iter().skip(now.log.len().saturating_sub(new)).map(event_line));
    if now.failures != b.failures || now.last_failure != b.last_failure {
        let f = now.last_failure.map_or("(none)", HostFailure::name);
        out.push(format!("failure: {f} (failed tries since the boot: {})", now.failures));
    }
    if let Some(r) = &now.last_report
        && (b.last_report.as_ref() != Some(r) || now.attaches != b.attaches)
    {
        let since = if now.attaches == b.attaches { Some(b.reports) } else { None };
        out.push(report_line(now.last_report_ms, now.reports, since, r.as_slice()));
    }
    out
}

/// A report line: its time, its count (and the new ones since the last
/// read), its length and all its bytes.
fn report_line(ms: Option<u32>, reports: u32, since: Option<u32>, bytes: &[u8]) -> String {
    let time = ms.map_or_else(|| " ".repeat(11), time_text);
    let new = since.map_or(String::new(), |s| format!(", +{}", reports.wrapping_sub(s)));
    format!("{time} report #{reports}{new}, {} bytes: {}", bytes.len(), hex(bytes))
}
