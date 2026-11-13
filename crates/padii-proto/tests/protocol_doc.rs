//! `PROTOCOL.md` agrees with the code: the constants, the EP0 requests,
//! the message table (IDs, names, fields, kinds), the reply fields, the
//! status flags, the error codes, the capabilities, the events and the
//! USB identities. A new message, field or code fails here until the
//! page has it.

mod common;

use minicbor::encode::write::Cursor;
use minicbor::{Decoder, Encode};
use padii_proto::ep0::{Ep0Op, OP_COLLECT};
use padii_proto::frame::HEADER_LEN;
use padii_proto::usb::{IDENTITIES, PACKET_LEN, REQUEST_TYPE_IN};
use padii_proto::*;
use std::fmt::Debug;

fn page() -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/PROTOCOL.md");
    std::fs::read_to_string(path).unwrap()
}

/// The rows of the first table after the heading `heading` (the whole
/// line), without the header row; each cell trimmed.
fn table(heading: &str) -> Vec<Vec<String>> {
    let page = page();
    let mut lines = page.lines().skip_while(|l| *l != heading);
    assert!(lines.next().is_some(), "PROTOCOL.md has no heading {heading:?}");
    lines
        .skip_while(|l| !l.starts_with('|'))
        .take_while(|l| l.starts_with('|'))
        .skip(2)
        .map(|l| l.trim_matches('|').split('|').map(|c| c.trim().to_string()).collect())
        .collect()
}

fn plain(cell: &str) -> &str {
    cell.trim_matches('`')
}

fn encode<T: Encode<()> + ?Sized>(v: &T) -> Vec<u8> {
    let mut buf = [0u8; 2048];
    let mut c = Cursor::new(&mut buf[..]);
    minicbor::encode(v, &mut c).unwrap();
    let n = c.position();
    buf[..n].to_vec()
}

/// The name of a value as `Debug` gives it, without its fields.
fn variant<T: Debug>(v: &T) -> String {
    format!("{v:?}").split(['(', ' ']).next().unwrap().to_string()
}

/// The field indexes of a map type with every field set, with the
/// field names from `Debug`; both in the order of the declaration.
fn fields<R: Encode<()> + Debug>(full: &R) -> Vec<(String, String)> {
    let bytes = encode(full);
    let mut d = Decoder::new(&bytes);
    let n = d.map().unwrap().unwrap();
    let mut idx = Vec::new();
    for _ in 0..n {
        idx.push(d.u64().unwrap().to_string());
        d.skip().unwrap();
    }
    let dbg = format!("{full:#?}");
    let names: Vec<String> = dbg
        .lines()
        .filter_map(|l| l.strip_prefix("    "))
        .filter(|l| !l.starts_with(' '))
        .filter_map(|l| l.split_once(':').map(|(n, _)| n.to_string()))
        .collect();
    assert_eq!(idx.len(), names.len(), "every field must be set: {dbg}");
    idx.into_iter().zip(names).collect()
}

/// The first two cells of each row: the index and the name.
fn index_names(heading: &str) -> Vec<(String, String)> {
    table(heading).iter().map(|r| (r[0].clone(), plain(&r[1]).to_string())).collect()
}

/// The field names in a `Debug` text `Name { a: …, b: … }`, at the top
/// level only.
fn debug_fields(dbg: &str) -> Vec<String> {
    let Some(start) = dbg.find('{') else {
        return Vec::new();
    };
    let inner = &dbg[start + 1..dbg.rfind('}').unwrap()];
    let (mut out, mut depth, mut at_name, mut name) = (Vec::new(), 0, true, String::new());
    for c in inner.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ':' if depth == 0 && at_name => {
                out.push(name.trim().to_string());
                at_name = false;
            }
            ',' if depth == 0 => {
                at_name = true;
                name.clear();
            }
            _ if at_name => name.push(c),
            _ => {}
        }
    }
    out
}

/// One request of each message.
fn requests() -> Vec<Request<'static>> {
    vec![
        Request::Hello(Hello::default()),
        Request::Status(Status {}),
        Request::ListProfiles(ListProfiles::default()),
        Request::Events(Events::default()),
        Request::InputState(InputState {}),
        Request::GetSection(GetSection { section: SectionRef::Global, offset: 0 }),
        Request::Begin(Begin::default()),
        Request::Put(Put { section: SectionRef::Global, offset: 0, bytes: &[] }),
        Request::Apply(Apply::default()),
        Request::Save(Save::default()),
        Request::Revert(Revert {}),
        Request::ClearProfile(ClearProfile::default()),
        Request::SetProfileMeta(SetProfileMeta::default()),
        Request::SetProfile(SetProfile::default()),
        Request::ClearGameSlot(ClearGameSlot {}),
        Request::SetMode(SetMode::default()),
        Request::Restart(Restart::default()),
        Request::FactoryReset(FactoryReset::default()),
        Request::ClearLedPreset(ClearLedPreset::default()),
        Request::ListLedPresets(ListLedPresets::default()),
        Request::ListChoices(ListChoices::default()),
        Request::PutSecret(PutSecret { kind: Some(SecretKind::Xsm3), bytes: &[] }),
        Request::EraseSecret(EraseSecret::default()),
        Request::SecretStatus(SecretStatus::default()),
        Request::HostPort(HostPort {}),
        Request::HostSend(HostSend { bytes: &[] }),
        Request::HostControl(HostControl { request_type: 0, request: 0, value: 0, index: 0, length: 0, data: &[] }),
        Request::HostSwitch(HostSwitch::default()),
        Request::GetCapture(GetCapture::default()),
        Request::ClearCapture(ClearCapture {}),
        Request::ArmCapture(ArmCapture {}),
        Request::ListVariants(ListVariants::default()),
        Request::SelectVariant(SelectVariant::default()),
        Request::RelayDelay(RelayDelay::default()),
    ]
}

#[test]
fn messages() {
    let rows = table("## Messages");
    let reqs = requests();
    assert_eq!(rows.len(), reqs.len(), "one row for each request");
    for (row, req) in rows.iter().zip(&reqs) {
        let id = req.id();
        assert_eq!(row[0], id.to_string());
        // `Name { a, b }`: the name, then the fields.
        let cell = plain(&row[1]);
        let (name, rest) = cell.split_once(' ').unwrap_or((cell, ""));
        assert_eq!(name, variant(req), "the request with ID {id}");
        let doc: Vec<String> = rest
            .trim_matches(['{', '}', ' '])
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let dbg = format!("{req:?}");
        assert_eq!(doc, debug_fields(&dbg[dbg.find('(').unwrap() + 1..]), "the fields of {name}");
        let kind = if req.is_direct_read() { "direct" } else { "submit" };
        assert_eq!(row[3], kind, "the kind of {name}");
        assert_eq!(Reply::takes_done(id), plain(&row[2]) == "Done", "the reply of {name}");
    }
    // No other ID is a request.
    for id in 0..=u8::MAX {
        let known = reqs.iter().any(|r| r.id() == id);
        // `[id, {}]`, the ID in its shortest form.
        let msg: &[u8] = if id < 24 { &[0x82, id, 0xA0] } else { &[0x82, 0x18, id, 0xA0] };
        let unknown = Request::decode(msg) == Err(error::Code::UnknownMessage);
        assert_eq!(known, !unknown, "message ID {id}");
    }
}

#[test]
fn constants() {
    let want = [
        ("MAJOR", MAJOR.to_string()),
        ("MINOR", MINOR.to_string()),
        ("HELLO_MAGIC", format!("0x{HELLO_MAGIC:08X}")),
        ("HEADER_LEN", HEADER_LEN.to_string()),
        ("MAX_FRAME_LEN", MAX_FRAME_LEN.to_string()),
        ("HOST_READ_LEN", HOST_READ_LEN.to_string()),
        ("CHUNK_LEN", CHUNK_LEN.to_string()),
        ("PACKET_LEN", PACKET_LEN.to_string()),
        ("MAX_EVENTS", MAX_EVENTS.to_string()),
        ("MAX_IGNORED", MAX_IGNORED.to_string()),
        ("MAX_CAPS", MAX_CAPS.to_string()),
    ];
    let doc: Vec<(String, String)> =
        table("## Constants").iter().map(|r| (plain(&r[0]).to_string(), plain(&r[1]).to_string())).collect();
    let want: Vec<(String, String)> = want.into_iter().map(|(n, v)| (n.to_string(), v)).collect();
    assert_eq!(doc, want);
}

#[test]
fn ep0_requests() {
    let ops = [
        Ep0Op::Hello(Hello::default()),
        Ep0Op::Status,
        Ep0Op::ListProfiles(ListProfiles::default()),
        Ep0Op::Events(Events::default()),
        Ep0Op::InputState,
        Ep0Op::ListLedPresets(ListLedPresets::default()),
        Ep0Op::ListChoices(ListChoices::default()),
        Ep0Op::Submit,
        Ep0Op::Collect { seq: 1 },
    ];
    let rows = table("## EP0 requests");
    assert_eq!(rows.len(), ops.len());
    for (row, op) in rows.iter().zip(ops) {
        let s = op.setup(512);
        assert_eq!(plain(&row[0]), format!("0x{:04X}", s.index), "{op:?}");
        let dir = if s.request_type == REQUEST_TYPE_IN { "IN" } else { "OUT" };
        assert_eq!(row[1], dir, "{op:?}");
        let what = plain(row[3].split([':', ' ']).next().unwrap());
        assert_eq!(what, variant(&op), "{op:?}");
        assert_eq!(Ep0Op::parse(&s).map(|p| variant(&p)), Some(variant(&op)));
    }
    assert_eq!(OP_COLLECT, 0x21);
}

#[test]
fn hello_reply() {
    let full = HelloReply {
        profile_name: Some(NameLimit { chars: 24, bytes: 96 }),
        variant_name: Some(NameLimit { chars: 20, bytes: 80 }),
        macro_name_len: Some(12),
        variant_short_len: Some(6),
        ..common::hello_reply()
    };
    assert_eq!(index_names("## HelloReply"), fields(&full));
}

#[test]
fn variant_list() {
    let full = VariantList { entries: List::new(), next: Some(0), storage: Some(VariantUse::default()) };
    assert_eq!(index_names("## VariantList"), fields(&full));
}

#[test]
fn status_reply() {
    let full = StatusReply {
        mode: Some(InputMode::Hid),
        profile: 0,
        flags: 0,
        uptime_ms: 0,
        config_gen: 0,
        profiles_gen: 0,
        last_result: 0,
        event_seq: 0,
        unsaved_profiles: Some(0),
        unsaved_presets: Some(0),
        next_mode: Some(InputMode::Hid),
        default_mode: Some(InputMode::Hid),
        presets_gen: Some(0),
        channel_gen: Some(0),
        game_labels_hash: Some(0),
        game_screen_hash: Some(0),
        game_splash_hash: Some(0),
        game_macros_hash: Some(0),
        storage: Some(StorageUse { used: 0, capacity: 0, largest: 0, image_slots: 0 }),
        variant: Some(0),
        variant_hash: Some(0),
        variants: Some(VariantUse { used: 0, capacity: 0, largest: 0, count: 0 }),
    };
    assert_eq!(index_names("## StatusReply"), fields(&full));
}

#[test]
fn profile_entry() {
    let full = ProfileEntry {
        slot: 0,
        name: padii_config::WireText::new("x").unwrap(),
        enabled: true,
        hash: 0,
        labels_hash: Some(0),
        screen_hash: Some(0),
        splash_hash: Some(0),
        macros_hash: Some(0),
    };
    assert_eq!(index_names("## ProfileEntry"), fields(&full));
}

#[test]
fn status_flags() {
    use status_flags::*;
    let want = [
        (UNSAVED, "UNSAVED"),
        (SYSTEM_LAYER, "SYSTEM_LAYER"),
        (NEWER_CONFIG, "NEWER_CONFIG"),
        (GAME_SLOT, "GAME_SLOT"),
        (RESTART_PENDING, "RESTART_PENDING"),
        (TRANSACTION, "TRANSACTION"),
        (UNSAVED_GLOBAL, "UNSAVED_GLOBAL"),
        (UNSAVED_MODEL, "UNSAVED_MODEL"),
        (ONE_BOOT, "ONE_BOOT"),
    ];
    let want: Vec<(String, String)> = want.iter().map(|(v, n)| (v.to_string(), n.to_string())).collect();
    assert_eq!(index_names("## Status flags"), want);
}

#[test]
fn done() {
    let full = Done {
        effect: Some(Effect::Live),
        ignored: Some(List::new()),
        config_gen: Some(0),
        profiles_gen: Some(0),
        hashes: Some(List::new()),
        game_hash: Some(0),
        staged: Some(0),
        ignored_more: Some(true),
    };
    assert_eq!(index_names("## Done"), fields(&full));
}

#[test]
fn secret_status_reply() {
    let full = SecretStatusReply {
        kind: Some(SecretKind::Xsm3),
        stored: true,
        crc: Some(0),
        in_use: true,
        answered: 0,
        refused: 0,
        last_refusal: Some(1),
        longest_us: Some(0),
    };
    assert_eq!(index_names("## SecretStatusReply"), fields(&full));
}

#[test]
fn host_port_reply() {
    let mut interfaces = List::new();
    interfaces.push(HostInterface::default()).unwrap();
    let full = HostPortReply {
        attached: true,
        attaches: 0,
        detaches: 0,
        enumerated: 0,
        failures: 0,
        last_failure: Some(HostFailure::Timeout),
        speed: Some(HostSpeed::Full),
        vid: Some(0),
        pid: Some(0),
        class: Some(0),
        subclass: Some(0),
        protocol: Some(0),
        bcd_usb: Some(0),
        max_packet0: Some(0),
        config_len: Some(0),
        interfaces,
        longest_gap_us: Some(0),
        retries: 0,
        report_interface: Some(0),
        report_endpoint: Some(0),
        reports: 0,
        last_report: Some(padii_proto::HostReport::new()),
        longest_wait_us: Some(0),
        late_places: padii_proto::List::from_slice(&[0]),
        out_endpoint: Some(0),
        last_report_ms: Some(0),
        sends: 0,
        events: 0,
        log: padii_proto::List::new(),
        in_bad_crc: 0,
        in_toggle_drops: 0,
        in_bad_packets: 0,
    };
    assert_eq!(index_names("## HostPortReply"), fields(&full));
    assert_eq!(index_names("### HostInterface"), fields(&HostInterface::default()));
    let event = HostEvent {
        kind: Some(HostEventKind::Send),
        time_ms: 0,
        vid: Some(0),
        pid: Some(0),
        result: Some(HostSendResult::Sent),
        control: Some(HostControlResult::Done),
        value: Some(0),
    };
    assert_eq!(index_names("### HostEvent"), fields(&event));
}

#[test]
fn host_send_reply() {
    let full = HostSendReply {
        result: Some(HostSendResult::Sent),
        time_ms: 0,
        naks: 0,
        no_answers: 0,
        bad_handshakes: 0,
        bad_pid: Some(0),
    };
    assert_eq!(index_names("## HostSendReply"), fields(&full));
}

#[test]
fn relay_delay_reply() {
    let full = RelayDelayReply { replaced: Some(0), ..RelayDelayReply::default() };
    assert_eq!(index_names("## RelayDelayReply"), fields(&full));
    assert_eq!(index_names("### Delays"), fields(&Delays::default()));
    let edges: Vec<String> = DELAY_EDGES_US.iter().map(u32::to_string).collect();
    let text = page().split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(text.contains(&format!("{}, {} µs", edges[..6].join(", "), edges[6])), "the edges");
}

#[test]
fn host_control_reply() {
    let full = HostControlReply {
        result: Some(HostControlResult::Done),
        time_ms: 0,
        data: Some(HostControlData::from_slice(&[0])),
    };
    assert_eq!(index_names("## HostControlReply"), fields(&full));
}

/// The control transfer's results (2026-11-07). The next code does not
/// decode.
#[test]
fn host_control_codes() {
    let results: Vec<(String, String)> =
        HostControlResult::ALL.iter().enumerate().map(|(i, r)| (i.to_string(), r.name().to_string())).collect();
    assert_eq!(index_names("### Host control results"), results);
    for (i, r) in HostControlResult::ALL.iter().enumerate() {
        assert_eq!(encode(r), encode(&(i as u64)), "{r:?}");
    }
    let next = HostControlResult::ALL.len() as u64;
    assert!(minicbor::decode::<HostControlResult>(&encode(&next)).is_err(), "host control result {next}");
}

#[test]
fn host_switch_reply() {
    let full = HostSwitchReply {
        state: Some(SwitchState::Stopped),
        stop: Some(SwitchStop::NoReply),
        step: Some(0),
        attempts: 0,
        auto: true,
        mac: Some([0; 6]),
        firmware: Some([0; 2]),
        kind: Some(0),
        product: Some(padii_proto::HostReport::new()),
        reports: 0,
        rate: 0,
        gaps: 0,
        bad: 0,
        last_ms: Some(0),
        buttons: Some(0),
        sticks: padii_proto::List::from_slice(&[0]),
        raw_sticks: padii_proto::List::from_slice(&[0]),
        accel: padii_proto::List::from_slice(&[0]),
        gyro: padii_proto::List::from_slice(&[0]),
        battery: Some(0),
        timer: Some(0),
        stick_cal: true,
        imu_cal: Some([0; 24]),
        rumble: Some([0; 8]),
        rumbles: 0,
        resends: 0,
        send_failures: 0,
        relay: Some(full_relay()),
        trace: Some(full_trace()),
    };
    assert_eq!(index_names("## HostSwitchReply"), fields(&full));
    assert_eq!(index_names("### Host relay"), fields(&full_relay()));
    assert_eq!(index_names("### Host trace"), fields(&full_trace()));
    // The step is an array: its fields in their order.
    let step = full_step();
    let names: Vec<(String, String)> =
        debug_fields(&format!("{step:?}")).into_iter().enumerate().map(|(i, n)| (i.to_string(), n)).collect();
    assert_eq!(index_names("### Host step"), names);
    let bytes = encode(&step);
    assert_eq!(Decoder::new(&bytes).array().unwrap(), Some(names.len() as u64));
}

fn full_step() -> padii_proto::HostStep {
    padii_proto::HostStep {
        kind: Some(padii_proto::HostStepKind::Attach),
        time_ms: 0,
        value: Some(0),
        failure: Some(padii_proto::HostFailure::Timeout),
        addr: Some(0),
        request: Some(0),
        value_hi: Some(0),
        stage: Some(padii_proto::HostStage::Setup),
        answer: Some(padii_proto::HostAnswer::BadPid),
        bad_pid: Some(0),
        setups: Some(0),
    }
}

fn full_trace() -> padii_proto::HostTrace {
    padii_proto::HostTrace {
        first_line: Some(padii_proto::HostLine::Full),
        empty_samples: 0,
        resumes: 0,
        steps: padii_proto::List::from_slice(&[full_step()]),
        dropped: 0,
    }
}

/// The attach trace's open codes (2026-11-09). The next code does not
/// decode.
#[test]
fn host_trace_codes() {
    fn check<T: Encode<()> + for<'b> minicbor::Decode<'b, ()> + Debug>(heading: &str, all: &[T], name: fn(&T) -> &str) {
        let doc: Vec<(String, String)> =
            all.iter().enumerate().map(|(i, x)| (i.to_string(), name(x).to_string())).collect();
        assert_eq!(index_names(heading), doc);
        for (i, x) in all.iter().enumerate() {
            assert_eq!(encode(x), encode(&(i as u64)), "{x:?}");
        }
        let next = all.len() as u64;
        assert!(minicbor::decode::<T>(&encode(&next)).is_err(), "{heading} {next}");
    }
    use padii_proto::{HostAnswer, HostLine, HostStage, HostStepKind};
    check("### Host lines", &HostLine::ALL, |x| x.name());
    check("### Host step kinds", &HostStepKind::ALL, |x| x.name());
    check("### Host stages", &HostStage::ALL, |x| x.name());
    check("### Host answers", &HostAnswer::ALL, |x| x.name());
    // The adopt failures (2026-11-09) are a code in a step's `value`.
    let doc: Vec<(String, String)> =
        padii_proto::HostAdoptFailure::ALL.iter().map(|f| (f.code().to_string(), f.name().to_string())).collect();
    assert_eq!(index_names("### Host adopt failures"), doc);
    for f in padii_proto::HostAdoptFailure::ALL {
        assert_eq!(padii_proto::HostAdoptFailure::from_code(f.code()), Some(f));
    }
    let next = u16::try_from(padii_proto::HostAdoptFailure::ALL.len()).unwrap();
    assert_eq!(padii_proto::HostAdoptFailure::from_code(next), None);
}

fn full_relay() -> padii_proto::HostRelay {
    padii_proto::HostRelay {
        added: Some(padii_proto::padii_config::Added::Relay),
        active: true,
        fresh: true,
        age_ms: Some(0),
        relayed: 0,
        neutral: 0,
        rumbles: 0,
        rumble: Some([0; 8]),
    }
}

#[test]
fn capture_data() {
    let full = CaptureData { total: 0, offset: 0, bytes: &[], armed: true, recording: Some(0) };
    assert_eq!(index_names("## CaptureData"), fields(&full));
}

/// The Switch host's open codes (2026-11-07). The next code does not
/// decode.
#[test]
fn host_switch_codes() {
    let states: Vec<(String, String)> =
        SwitchState::ALL.iter().enumerate().map(|(i, s)| (i.to_string(), s.name().to_string())).collect();
    assert_eq!(index_names("### Switch states"), states);
    let stops: Vec<(String, String)> =
        SwitchStop::ALL.iter().enumerate().map(|(i, s)| (i.to_string(), s.name().to_string())).collect();
    assert_eq!(index_names("### Switch stops"), stops);
    for (i, s) in SwitchState::ALL.iter().enumerate() {
        assert_eq!(encode(s), encode(&(i as u64)), "{s:?}");
    }
    for (i, s) in SwitchStop::ALL.iter().enumerate() {
        assert_eq!(encode(s), encode(&(i as u64)), "{s:?}");
    }
    let next = SwitchState::ALL.len() as u64;
    assert!(minicbor::decode::<SwitchState>(&encode(&next)).is_err(), "switch state {next}");
    let next = SwitchStop::ALL.len() as u64;
    assert!(minicbor::decode::<SwitchStop>(&encode(&next)).is_err(), "switch stop {next}");
}

/// The send's open codes: the results and the event kinds, with their
/// names. The next code does not decode.
#[test]
fn host_send_codes() {
    let results: Vec<(String, String)> =
        HostSendResult::ALL.iter().enumerate().map(|(i, r)| (i.to_string(), r.name().to_string())).collect();
    assert_eq!(index_names("### Host send results"), results);
    let kinds: Vec<(String, String)> =
        HostEventKind::ALL.iter().enumerate().map(|(i, k)| (i.to_string(), k.name().to_string())).collect();
    assert_eq!(index_names("### Host event kinds"), kinds);
    for (i, r) in HostSendResult::ALL.iter().enumerate() {
        assert_eq!(encode(r), encode(&(i as u64)), "{r:?}");
    }
    for (i, k) in HostEventKind::ALL.iter().enumerate() {
        assert_eq!(encode(k), encode(&(i as u64)), "{k:?}");
    }
    let next = HostSendResult::ALL.len() as u64;
    assert!(minicbor::decode::<HostSendResult>(&encode(&next)).is_err(), "host send result {next}");
    let next = HostEventKind::ALL.len() as u64;
    assert!(minicbor::decode::<HostEventKind>(&encode(&next)).is_err(), "host event kind {next}");
}

/// The host port's open codes: the speeds and the failures, with their
/// names. The next code does not decode (a field reads it as not set).
#[test]
fn host_port_codes() {
    let speeds: Vec<(String, String)> =
        HostSpeed::ALL.iter().enumerate().map(|(i, s)| (i.to_string(), s.name().to_string())).collect();
    assert_eq!(index_names("### Host speeds"), speeds);
    let failures: Vec<(String, String)> =
        HostFailure::ALL.iter().enumerate().map(|(i, f)| (i.to_string(), f.name().to_string())).collect();
    assert_eq!(index_names("### Host failures"), failures);
    for (i, s) in HostSpeed::ALL.iter().enumerate() {
        assert_eq!(encode(s), encode(&(i as u64)), "{s:?}");
    }
    for (i, f) in HostFailure::ALL.iter().enumerate() {
        assert_eq!(encode(f), encode(&(i as u64)), "{f:?}");
    }
    let next = HostFailure::ALL.len() as u64;
    assert!(minicbor::decode::<HostFailure>(&encode(&next)).is_err(), "host failure {next}");
    let next = HostSpeed::ALL.len() as u64;
    assert!(minicbor::decode::<HostSpeed>(&encode(&next)).is_err(), "host speed {next}");
}

/// The secret kinds: their codes, names and lengths; the XSM3 parts and
/// refusal codes.
#[test]
fn secret_kinds() {
    let want: Vec<Vec<String>> = SecretKind::ALL
        .iter()
        .map(|k| vec![k.code().to_string(), format!("{k:?}").to_lowercase(), k.byte_len().to_string()])
        .collect();
    let doc: Vec<Vec<String>> =
        table("## Secret kinds").iter().map(|r| r[..3].iter().map(|c| plain(c).to_string()).collect()).collect();
    assert_eq!(doc, want);
    let parts: Vec<(String, String)> = padii_proto::secret::XSM3_PARTS
        .iter()
        .scan(0, |at, (name, len)| {
            let start = *at;
            *at += len;
            Some((format!("{start}–{}", *at - 1), name.to_string()))
        })
        .collect();
    assert_eq!(index_names("### The XSM3 secret"), parts);
    let refusals: Vec<(String, String)> = padii_proto::secret::XSM3_REFUSALS
        .iter()
        .enumerate()
        .map(|(i, n)| ((i + 1).to_string(), n.to_string()))
        .collect();
    assert_eq!(index_names("### XSM3 refusals"), refusals);
    for (i, n) in padii_proto::secret::XSM3_REFUSALS.iter().enumerate() {
        assert_eq!(SecretKind::Xsm3.refusal_name(i as u8 + 1), Some(*n));
    }
    assert_eq!(SecretKind::Xsm3.refusal_name(0), None);
    assert_eq!(SecretKind::Xsm3.refusal_name(5), None);
    // The code after the last is not a kind.
    let next = SecretKind::ALL.len() as u64;
    assert!(minicbor::decode::<SecretKind>(&encode(&next)).is_err(), "secret kind {next}");
}

/// The bytes of a `PutSecret` never show in its `Debug` text (a log, an
/// error message).
#[test]
fn put_secret_debug_hides_the_bytes() {
    let bytes = [0xA5u8; 8];
    let text = format!("{:?}", Request::PutSecret(PutSecret { kind: Some(SecretKind::Xsm3), bytes: &bytes }));
    assert!(text.contains("[8 bytes]"), "{text}");
    assert!(!text.contains("165") && !text.to_lowercase().contains("a5"), "{text}");
}

#[test]
fn error_codes() {
    let want: Vec<(String, String)> = error::Code::ALL.iter().map(|c| ((*c as u16).to_string(), variant(c))).collect();
    assert_eq!(index_names("## Error codes"), want);
}

#[test]
fn capabilities() {
    let want: Vec<(String, String)> = Cap::ALL.iter().map(|c| ((*c as u16).to_string(), variant(c))).collect();
    assert_eq!(index_names("## Capabilities"), want);
}

#[test]
fn events() {
    let kinds = [
        EventKind::Input(InputEdge { key: 0, down: true, action: None, queued_us: None }),
        EventKind::ProfileChanged(0),
        EventKind::ModeChanged(InputMode::Hid),
        EventKind::SystemLayer(true),
        EventKind::ConfigChanged(0),
        EventKind::GameSlotSet,
        EventKind::GameSlotCleared,
        EventKind::RestartPending,
    ];
    let want: Vec<(String, String)> = kinds
        .iter()
        .map(|k| {
            let bytes = encode(k);
            let mut d = Decoder::new(&bytes);
            d.array().unwrap();
            (d.u64().unwrap().to_string(), variant(k))
        })
        .collect();
    assert_eq!(index_names("## Events"), want);
    // The code after the last is not a kind.
    let next = kinds.len() as u64;
    for args in [&[next][..], &[next, 0]] {
        assert!(minicbor::decode::<EventKind>(&encode(args)).is_err(), "event kind {next}");
    }
}

#[test]
fn usb_identities() {
    let doc: Vec<Vec<String>> =
        table("## USB identities").iter().map(|r| r.iter().map(|c| plain(c).to_string()).collect()).collect();
    let want: Vec<Vec<String>> = IDENTITIES
        .iter()
        .map(|(vid, pid, name, vendor)| {
            let yes = if *vendor { "yes" } else { "no" };
            vec![format!("{vid:04X}"), format!("{pid:04X}"), name.to_string(), yes.to_string()]
        })
        .collect();
    assert_eq!(doc, want);
    let page = page();
    assert!(page.contains(&format!("`{}`", usb::SERIAL_MARK)));
    assert!(page.contains(usb::INTERFACE_STRING));
    assert!(page.contains(usb::DEVICE_INTERFACE_GUID));
}
