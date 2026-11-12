//! `padctl host` and `padctl host --watch`: the Switch host's record as
//! text (2026-11-07, M6 part 3). `padctl host rumble` and `padctl host
//! handshake`: the words of a `HostSwitch` request.

use crate::host::time_text;
use pad_proto::host_switch::NEUTRAL_RUMBLE;
use pad_proto::pad_config::Added;
use pad_proto::{
    HostAdoptFailure, HostAnswer, HostRelay, HostStep, HostStepKind, HostSwitch, HostSwitchReply, HostTrace,
    SwitchState,
};

/// Bytes as hex pairs: `01 7f 80`.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

/// A step code of the record as text: `80 02`, `subcommand 03`.
pub fn step_text(code: u16) -> String {
    let [hi, lo] = code.to_be_bytes();
    match hi {
        0x00 => "the empty report 00 00".into(),
        0x80 => format!("USB command 80 {lo:02x}"),
        0x01 => format!("subcommand {lo:02x}"),
        0x10 => "the rumble report 10".into(),
        0x03 => format!("string {lo} read"),
        0x81 => "the wait for the status reply 81 01".into(),
        0x30 => "the wait for the first full report".into(),
        _ => format!("{code:04x}"),
    }
}

fn state_text(r: &HostSwitchReply) -> String {
    let state = r.state.map_or("(a newer state)", SwitchState::name);
    let mut s = state.to_string();
    // 2026-11-12: the host waits for a device that does not answer yet.
    if r.state == Some(SwitchState::Waiting) {
        s += ": the device does not answer yet (a try each 1 s)";
    }
    if let Some(stop) = r.stop {
        s += &format!(": {}", stop.name());
    } else if r.state == Some(SwitchState::Stopped) {
        s += ": (a newer reason)";
    }
    if let Some(step) = r.step {
        s += &format!(", at {}", step_text(step));
    }
    s
}

/// The state in one line: `streaming`, `stopped: no-reply, at USB
/// command 80 02`.
pub fn state_line(r: &HostSwitchReply) -> String {
    state_text(r)
}

/// The record as text, for `padctl host` after the host port's record:
/// the Switch host, then the attach trace (2026-11-09).
pub fn show(r: &HostSwitchReply) -> String {
    let mut s = show_switch(r);
    if let Some(t) = &r.trace {
        s += &trace_text(t);
    }
    s
}

/// The attach trace (2026-11-09): the line after the boot, then each step.
pub fn trace_text(t: &HostTrace) -> String {
    let line = t.first_line.map_or("not sampled", |l| l.name());
    let mut s = String::from("attach trace (the first steps since the boot):\n");
    s += &format!(
        "  first sample: {line}; {} empty samples before the first attach; {} resumes\n",
        t.empty_samples, t.resumes
    );
    for step in t.steps.iter() {
        s += &format!("  {}\n", trace_step_line(step));
    }
    if t.dropped > 0 {
        s += &format!("  ({} later steps not kept)\n", t.dropped);
    }
    s
}

/// A control request as text: `GET_DESCRIPTOR device`, `SET_ADDRESS`.
fn request_text(request: u8, value_hi: u8) -> String {
    match (request, value_hi) {
        (6, 1) => "GET_DESCRIPTOR device".into(),
        (6, 2) => "GET_DESCRIPTOR configuration".into(),
        (6, 3) => "GET_DESCRIPTOR string".into(),
        (6, t) => format!("GET_DESCRIPTOR type {t}"),
        (5, _) => "SET_ADDRESS".into(),
        (9, _) => "SET_CONFIGURATION".into(),
        (r, _) => format!("request {r}"),
    }
}

/// One step of the trace in one line.
pub fn trace_step_line(t: &HostStep) -> String {
    let kind = t.kind.map_or("(a newer step)", HostStepKind::name);
    let mut s = format!("{} {kind}", time_text(t.time_ms).trim_start());
    match t.kind {
        Some(HostStepKind::Attach) => {
            s += if t.value == Some(1) { " (warm: a resume first)" } else { " (no resume)" };
        }
        Some(HostStepKind::Enumerated) => {
            if let Some(id) = t.value {
                s += &format!(" {id:04x}");
            }
        }
        Some(HostStepKind::FirstRead | HostStepKind::Enumeration) => {
            if let Some(ms) = t.value {
                s += &format!(" {ms} ms into the try");
            }
        }
        Some(HostStepKind::OldAddress) => {
            if t.failure.is_none() {
                s += ": it answered (the device kept its address)";
            }
        }
        // The session end (2026-11-09): its times are of the boot before.
        Some(HostStepKind::EndCommand) => {
            if let Some(c) = t.value {
                s += &format!(" {:02x} {:02x}", c >> 8, c & 0xFF);
            }
            s += " (the boot before)";
            if t.failure.is_none() {
                s += ": taken";
            }
        }
        Some(HostStepKind::EndReply) => {
            if let Some(c) = t.value {
                s += &format!(" {:02x} {:02x}", c >> 8, c & 0xFF);
            }
            s += " (the boot before)";
        }
        Some(HostStepKind::EndReset) => {
            s += " (the boot before)";
            if let Some(id) = t.value {
                s += &format!(": it answered, {id:04x}");
            }
        }
        // The carried session (2026-11-09): `carry-saved` has a time of
        // the boot before.
        Some(HostStepKind::CarrySaved) => {
            if let Some(id) = t.value {
                s += &format!(" {id:04x}");
            }
            if let Some(a) = t.addr {
                s += &format!(" on address {a}");
            }
            s += " (the boot before)";
        }
        Some(HostStepKind::Adopted) => {
            if let Some(id) = t.value {
                s += &format!(" {id:04x}");
            }
            if let Some(a) = t.addr {
                s += &format!(" on address {a}");
            }
            s += ": no reset, no enumeration";
        }
        Some(HostStepKind::AdoptFailed) => {
            let why =
                t.value.map(|c| HostAdoptFailure::from_code(c).map_or("(a newer reason)", HostAdoptFailure::name));
            if let Some(w) = why {
                s += &format!(" ({w})");
            }
        }
        Some(HostStepKind::FirstReport) => {
            if let Some(n) = t.value {
                s += &format!(" ({n} toggle drops)");
            }
        }
        Some(HostStepKind::Detach) | None => {}
    }
    if let Some(f) = t.failure {
        s += &format!(": {}", f.name());
    }
    if let (Some(req), Some(hi)) = (t.request, t.value_hi) {
        s += &format!("; {}", request_text(req, hi));
        if let Some(a) = t.addr {
            s += &format!(" on address {a}");
        }
        if let Some(stage) = t.stage {
            s += &format!(", {} stage", stage.name());
        }
        if let Some(a) = t.answer {
            s += &format!(", {}", a.name());
            if a == HostAnswer::BadPid
                && let Some(p) = t.bad_pid
            {
                s += &format!(" {p:02x}");
            }
        }
        if let Some(n) = t.setups {
            s += &format!(", {n} SETUPs");
        }
    }
    s
}

fn show_switch(r: &HostSwitchReply) -> String {
    let mut s = String::from("switch host:\n");
    s += &format!("  handshake: {} (automatic {})\n", state_text(r), if r.auto { "on" } else { "off" });
    if r.state == Some(SwitchState::Idle) {
        if let Some(b) = r.rumble {
            s += &format!("  rumble:    {} (set; it waits for a stream)\n", hex(&b));
        }
        if let Some(rl) = &r.relay {
            s += &relay_text(rl);
        }
        return s;
    }
    s += &format!("  attempts:  {} (resends {}, OUT reports not taken {})\n", r.attempts, r.resends, r.send_failures);
    if let Some(p) = &r.product {
        s += &format!("  product:   {}\n", String::from_utf8_lossy(p.as_slice()));
    }
    if let Some(m) = r.mac {
        let m: Vec<String> = m.iter().map(|b| format!("{b:02x}")).collect();
        s += &format!("  MAC:       {} (as the 81 01 reply has it)\n", m.join(":"));
    }
    if let Some([major, minor]) = r.firmware {
        s += &format!("  firmware:  {major:02x}.{minor:02x}");
        if let Some(k) = r.kind {
            let name = if k == 3 { " (Pro Controller)" } else { "" };
            s += &format!(", type {k}{name}");
        }
        s += "\n";
    }
    if let Some(c) = r.imu_cal {
        s += &format!("  IMU cal:   {} (not applied)\n", hex(&c));
    }
    s += &format!(
        "  sticks:    {} calibration\n",
        if r.stick_cal { "the controller's" } else { "the default (centre 800, 600 to each end)" }
    );
    s += &format!("  reports:   {} full, {}/s, {} gaps over 50 ms, {} too short\n", r.reports, r.rate, r.gaps, r.bad);
    if r.last_ms.is_some() {
        s += &format!("  input:     {}\n", input_text(r));
        if let Some(b) = r.battery {
            s += &format!("  battery:   {} (connection {:x})\n", b >> 4, b & 0x0F);
        }
    }
    match r.rumble {
        Some(b) => s += &format!("  rumble:    {} ({} reports 10 sent)\n", hex(&b), r.rumbles),
        None => s += &format!("  rumble:    neutral ({} reports 10 sent)\n", r.rumbles),
    }
    if let Some(rl) = &r.relay {
        s += &relay_text(rl);
    }
    s
}

/// The relay's lines (2026-11-08): the setting, whether it runs, the age
/// of the last report, the counts and the PC's rumble.
pub fn relay_text(rl: &HostRelay) -> String {
    let added = match rl.added {
        Some(a @ (Added::Off | Added::Relay)) => a.key().to_string(),
        Some(Added::Merge) => "merge (stored; it does nothing yet)".to_string(),
        None => "(a newer value)".to_string(),
    };
    let mut s = format!("  added:     {added}\n");
    if !rl.active {
        if rl.added == Some(Added::Relay) {
            s += "  relay:     not active (the pad is not a Switch Pro in this boot)\n";
        }
        return s;
    }
    let age = rl.age_ms.map_or_else(|| "no report yet".to_string(), |a| format!("last report {a} ms ago"));
    let fresh = if rl.fresh { "fresh: copies" } else { "not fresh: neutral reports" };
    s += &format!("  relay:     active, {fresh}, {age}\n");
    s += &format!("  relayed:   {} copies, {} neutral reports\n", rl.relayed, rl.neutral);
    match rl.rumble {
        Some(b) => s += &format!("  PC rumble: {} ({} changes forwarded)\n", hex(&b), rl.rumbles),
        None => s += &format!("  PC rumble: neutral ({} changes forwarded)\n", rl.rumbles),
    }
    s
}

/// The relay's delays (2026-11-12, `RelayDelay`): for each interval the
/// copies, the mean, p50 and p99 (the upper edge of their bucket), the
/// longest, and the buckets.
pub fn delay_text(r: &pad_proto::RelayDelayReply) -> String {
    let secs = f64::from(r.since_ms) / 1000.0;
    let mut s = format!("relay delay (the last {secs:.1} s):\n");
    for (name, d) in [("to endpoint", &r.to_endpoint), ("to host", &r.to_host)] {
        if d.count == 0 {
            s += &format!("  {name:<12} no copy\n");
            continue;
        }
        let pct = |p: u8| d.percentile_us(p).map_or("-".to_string(), |us| format!("<= {us}"));
        s += &format!(
            "  {name:<12} {} copies, mean {} µs, p50 {} µs, p99 {} µs, max {} µs\n",
            d.count,
            d.mean_us(),
            pct(50),
            pct(99),
            d.max_us
        );
        let mut lower = 0;
        let parts: Vec<String> = d
            .buckets
            .iter()
            .enumerate()
            .map(|(i, n)| match pad_proto::DELAY_EDGES_US.get(i) {
                Some(&e) => {
                    let p = format!("{lower}-{e}:{n}");
                    lower = e;
                    p
                }
                None => format!("{lower}+:{n}"),
            })
            .collect();
        s += &format!("  {:<12} µs {}\n", "", parts.join(" "));
    }
    // Latest wins (2026-11-12): copies that a newer one replaced on the
    // IN endpoint before the host read them.
    if let Some(n) = r.replaced {
        s += &format!("  replaced     {n} copies (a newer copy took their place before the host read)\n");
    }
    s
}

/// The decoded input in one line: the buttons, the sticks, the gyro and
/// the accelerometer.
pub fn input_text(r: &HostSwitchReply) -> String {
    let buttons = r.buttons.map_or("------".into(), |b| format!("{b:06x}"));
    let st: Vec<String> = r.sticks.iter().map(|v| format!("{v:+6}")).collect();
    let gyro: Vec<String> = r.gyro.iter().map(|v| format!("{v:+6}")).collect();
    let accel: Vec<String> = r.accel.iter().map(|v| format!("{v:+6}")).collect();
    let (l, rt) = (st.get(..2).unwrap_or(&[]).join(" "), st.get(2..).unwrap_or(&[]).join(" "));
    format!("buttons {buttons} L {l} R {rt} gyro {} accel {}", gyro.join(" "), accel.join(" "))
}

/// A coarse copy of what `--watch` compares, so that the IMU's noise
/// alone does not print a line: the buttons exactly, the sticks in steps
/// of 1/64 of the range, the gyro in steps of 256.
fn coarse(r: &HostSwitchReply) -> (Option<u32>, Vec<i16>, Vec<i16>) {
    (r.buttons, r.sticks.iter().map(|v| v / 512).collect(), r.gyro.iter().map(|v| v / 256).collect())
}

/// What changed for `padctl host --watch`: the state, and the decoded
/// input when it moved. `None` before: the first read.
pub fn changes(before: Option<&HostSwitchReply>, now: &HostSwitchReply) -> Vec<String> {
    let mut out = Vec::new();
    let time = now.last_ms.map_or_else(|| " ".repeat(11), time_text);
    let new_state =
        before.is_none_or(|b| (b.state, b.stop, b.step, b.attempts) != (now.state, now.stop, now.step, now.attempts));
    if new_state {
        let mut line = format!("{time} switch: {}", state_text(now));
        if now.attempts > 1 {
            line += &format!(" (attempt {})", now.attempts);
        }
        out.push(line);
    }
    let moved = match before {
        None => now.last_ms.is_some(),
        Some(b) => now.last_ms.is_some() && (b.last_ms.is_none() || coarse(b) != coarse(now)),
    };
    if moved && now.state == Some(SwitchState::Streaming) {
        out.push(format!("{time} switch {}/s {}", now.rate, input_text(now)));
    }
    if let Some(b) = before
        && b.gaps != now.gaps
    {
        out.push(format!("{time} switch: +{} gaps over 50 ms", now.gaps.wrapping_sub(b.gaps)));
    }
    out
}

/// The words of `padctl host rumble`: `LEFT RIGHT` (amplitude steps 0 to
/// 100), `off`, or `raw` and 8 hex bytes.
pub fn parse_rumble(words: &[&str]) -> Result<[u8; 8], String> {
    match words {
        ["off"] => Ok(NEUTRAL_RUMBLE),
        ["raw", bytes @ ..] => {
            let b = crate::host::parse_hex(bytes)?;
            <[u8; 8]>::try_from(b.as_slice()).map_err(|_| format!("{} bytes: give the 8 bytes of a report 10", b.len()))
        }
        [l, r] => {
            let step = |w: &str| -> Result<u8, String> {
                let n: u8 = w.parse().map_err(|_| format!("{w}: give a step from 0 to 100"))?;
                if n > 100 {
                    return Err(format!("{n}: the step is 0 to 100 (above 100 is not safe for the actuators)"));
                }
                Ok(n)
            };
            Ok(pad_identity::switch_pro::rumble_bytes(step(l)?, step(r)?))
        }
        _ => Err("give LEFT RIGHT (0 to 100), off, or raw and 8 hex bytes".into()),
    }
}

/// The request of `padctl host handshake on|off`.
pub fn parse_handshake(word: &str) -> Result<HostSwitch, String> {
    match word {
        "on" => Ok(HostSwitch { rumble: None, auto: Some(true) }),
        "off" => Ok(HostSwitch { rumble: None, auto: Some(false) }),
        _ => Err(format!("{word}: give on or off")),
    }
}
