//! The rules of §8.4 between versions: an unknown field is skipped, a
//! missing optional field is `None`, an unknown code is "not set", an
//! unknown message is a clean error.

use minicbor::Encoder;
use minicbor::encode::write::Cursor;
use padii_config::InputMode;
use padii_proto::error::Code;
use padii_proto::*;

/// CBOR written with `f`.
fn cbor(f: impl FnOnce(&mut Encoder<&mut Cursor<&mut [u8]>>)) -> Vec<u8> {
    let mut buf = [0u8; 512];
    let mut cur = Cursor::new(&mut buf[..]);
    f(&mut Encoder::new(&mut cur));
    let n = cur.position();
    buf[..n].to_vec()
}

#[test]
fn an_unknown_field_is_skipped() {
    // [7, {0: 41, 9: "from a newer host", 10: [1, 2]}]
    let b = cbor(|e| {
        e.array(2).unwrap().u8(7).unwrap().map(3).unwrap();
        e.u8(0).unwrap().u32(41).unwrap();
        e.u8(9).unwrap().str("from a newer host").unwrap();
        e.u8(10).unwrap().array(2).unwrap().u8(1).unwrap().u8(2).unwrap();
    });
    assert_eq!(Request::decode(&b).unwrap(), Request::Begin(Begin { expect_config_gen: 41 }));

    // A Status reply with a field 40 from a newer pad.
    let b = cbor(|e| {
        e.array(2).unwrap().u8(2).unwrap().map(9).unwrap();
        for (k, v) in [(0u8, 1u64), (1, 2), (2, 0), (3, 99), (4, 5), (5, 6), (6, 0), (7, 8)] {
            e.u8(k).unwrap().u64(v).unwrap();
        }
        e.u8(40).unwrap().map(1).unwrap().u8(0).unwrap().bool(true).unwrap();
    });
    let Reply::Status(s) = Reply::decode(&b).unwrap() else { panic!() };
    assert_eq!((s.mode, s.profile, s.uptime_ms, s.event_seq), (Some(InputMode::Hid), 2, 99, 8));
}

#[test]
fn a_missing_optional_field_is_none() {
    // [13, {0: 3}]: a rename with neither field changes nothing.
    let b = cbor(|e| {
        e.array(2).unwrap().u8(13).unwrap().map(1).unwrap().u8(0).unwrap().u8(3).unwrap();
    });
    assert_eq!(
        Request::decode(&b).unwrap(),
        Request::SetProfileMeta(SetProfileMeta { slot: 3, name: None, enabled: None })
    );
    // [10, {}]: a Save with no force.
    assert_eq!(Request::decode(&[0x82, 0x0A, 0xA0]).unwrap(), Request::Save(Save { force: None }));
    // [9, {}]: a Done with nothing set.
    assert_eq!(Reply::decode(&[0x82, 0x09, 0xA0]).unwrap(), Reply::Done { to: 9, done: Done::default() });
    // A Status from a pad built before 2026-10-28 (fields 0-7 only): the
    // unsaved sections, the modes and the two gens are `None`.
    let b = cbor(|e| {
        e.array(2).unwrap().u8(2).unwrap().map(8).unwrap();
        for (k, v) in [(0u8, 0u64), (1, 0), (2, 1), (3, 99), (4, 5), (5, 6), (6, 0), (7, 8)] {
            e.u8(k).unwrap().u64(v).unwrap();
        }
    });
    let Reply::Status(s) = Reply::decode(&b).unwrap() else { panic!() };
    assert_eq!(s.flags, status_flags::UNSAVED);
    assert_eq!((s.unsaved_profiles, s.unsaved_presets, s.presets_gen, s.channel_gen), (None, None, None, None));
    assert_eq!((s.next_mode, s.default_mode), (None, None));
}

/// A Hello reply from a pad built before 2026-11-02: the golden reply
/// without its last entry (field 20, the name). It decodes, with no
/// name.
#[test]
fn a_hello_without_the_name() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/01-hello.rep.cbor");
    let new = std::fs::read(path).unwrap();
    // [1, {… 20: "Haute42 S16 2C6A"}]: 0x82 0x01, a map of 21 entries (0xB5),
    // and the name last: 0x14, 0x70 (text of 16 bytes), the text.
    let name = b"Haute42 S16 2C6A";
    assert_eq!(&new[..3], &[0x82, 0x01, 0xB5]);
    assert_eq!(&new[new.len() - 18..new.len() - 16], &[0x14, 0x70]);
    assert_eq!(&new[new.len() - 16..], name);
    let mut old = new[..new.len() - 18].to_vec();
    old[2] = 0xB4;
    let Reply::Hello(h) = Reply::decode(&old).unwrap() else { panic!("not a Hello reply") };
    assert_eq!(h.name, None);
    let Reply::Hello(h) = Reply::decode(&new).unwrap() else { panic!("not a Hello reply") };
    assert_eq!(h.name, Some("Haute42 S16 2C6A"));
}

/// A host port reply of the first host-port build (2026-11-06: fields 0
/// to 16) decodes: the counts of step 2 (`retries`, `reports`) are 0, the
/// place markers empty.
#[test]
fn a_host_port_reply_without_the_step_2_fields() {
    let b = cbor(|e| {
        e.array(2).unwrap().u8(25).unwrap().map(6).unwrap();
        e.u8(0).unwrap().bool(true).unwrap();
        e.u8(1).unwrap().u8(1).unwrap();
        e.u8(2).unwrap().u8(0).unwrap();
        e.u8(3).unwrap().u8(1).unwrap();
        e.u8(4).unwrap().u8(0).unwrap();
        e.u8(15).unwrap().array(0).unwrap();
    });
    let Reply::HostPort(r) = Reply::decode(&b).unwrap() else { panic!() };
    assert_eq!(r, HostPortReply { attached: true, attaches: 1, enumerated: 1, ..HostPortReply::default() });
}

/// The send (2026-11-07): a result and an event kind of a newer pad read
/// as not set; the fields after them still decode.
#[test]
fn a_newer_send_result_and_event_kind() {
    let b = cbor(|e| {
        e.array(2).unwrap().u8(26).unwrap().map(3).unwrap();
        e.u8(0).unwrap().u8(99).unwrap();
        e.u8(1).unwrap().u16(500).unwrap();
        e.u8(2).unwrap().u8(2).unwrap();
    });
    let Reply::HostSend(r) = Reply::decode(&b).unwrap() else { panic!() };
    assert_eq!(r, HostSendReply { result: None, time_ms: 500, naks: 2, ..HostSendReply::default() });
    let b = cbor(|e| {
        e.array(2).unwrap().u8(25).unwrap().map(7).unwrap();
        e.u8(0).unwrap().bool(false).unwrap();
        e.u8(1).unwrap().u8(0).unwrap();
        e.u8(2).unwrap().u8(0).unwrap();
        e.u8(3).unwrap().u8(0).unwrap();
        e.u8(4).unwrap().u8(0).unwrap();
        e.u8(15).unwrap().array(0).unwrap();
        e.u8(28).unwrap().array(1).unwrap().map(3).unwrap();
        e.u8(0).unwrap().u8(99).unwrap();
        e.u8(1).unwrap().u8(7).unwrap();
        e.u8(4).unwrap().u8(99).unwrap();
    });
    let Reply::HostPort(r) = Reply::decode(&b).unwrap() else { panic!() };
    assert_eq!(r.log.iter().copied().collect::<Vec<_>>(), [HostEvent { time_ms: 7, ..HostEvent::default() }]);
}

#[test]
fn a_missing_required_field_is_a_bad_message() {
    // [14, {0: 1}]: SetProfile with no persist.
    let e = Request::decode(&[0x82, 0x0E, 0xA1, 0x00, 0x01]).unwrap_err();
    assert_eq!(e, Code::BadMessage);
}

#[test]
fn an_unknown_code_is_not_set() {
    // SetMode { mode: 9 }: a mode from a newer host.
    let b = cbor(|e| {
        e.array(2).unwrap().u8(16).unwrap().map(2).unwrap();
        e.u8(0).unwrap().u8(9).unwrap();
        e.u8(1).unwrap().bool(false).unwrap();
    });
    assert_eq!(Request::decode(&b).unwrap(), Request::SetMode(SetMode { mode: None, one_boot: false }));

    // An event of a kind this host does not know, between two it knows.
    let b = cbor(|e| {
        e.array(2).unwrap().u8(4).unwrap().map(3).unwrap();
        e.u8(0).unwrap().array(3).unwrap();
        for (seq, kind) in [(1u16, 5u8), (2, 42), (3, 6)] {
            e.map(3).unwrap();
            e.u8(0).unwrap().u16(seq).unwrap();
            e.u8(1).unwrap().u32(100).unwrap();
            e.u8(2).unwrap().array(1).unwrap().u8(kind).unwrap();
        }
        e.u8(1).unwrap().u16(4).unwrap();
        e.u8(2).unwrap().bool(false).unwrap();
    });
    let Reply::Events(batch) = Reply::decode(&b).unwrap() else { panic!() };
    let kinds: Vec<_> = batch.events.iter().map(|e| (e.seq, e.kind)).collect();
    assert_eq!(kinds, [(1, Some(EventKind::GameSlotSet)), (2, None), (3, Some(EventKind::GameSlotCleared))]);

    // An input edge whose action is a newer code: the edge stays.
    let b = cbor(|e| {
        e.map(3).unwrap();
        e.u8(0).unwrap().u8(4).unwrap();
        e.u8(1).unwrap().bool(true).unwrap();
        e.u8(2).unwrap().array(1).unwrap().u8(77).unwrap();
    });
    let edge: InputEdge = minicbor::decode(&b).unwrap();
    assert_eq!(edge, InputEdge { key: 4, down: true, action: None, queued_us: None });

    // Hello's modes: an unknown mode is left out of the list.
    let b = cbor(|e| {
        e.array(3).unwrap().u8(0).unwrap().u8(40).unwrap().u8(4).unwrap();
    });
    let modes: List<InputMode, 16> = minicbor::decode(&b).unwrap();
    assert_eq!(modes.0.as_slice(), [InputMode::XInput, InputMode::Learn]);
}

/// The firmware side of part C added `SetProfile.confirm` (index 2) and
/// the system actions of the shift layer (`KeyAction` codes 4–10): the
/// bytes of before still decode, and a host from before reads the new
/// codes as "not set" (its decoder skips an unknown variant, as the
/// edge with code 77 above shows).
#[test]
fn the_part_c_additions_keep_the_old_bytes() {
    // [14, {0: 1, 1: false}]: a SetProfile from a host of before.
    let old = [0x82, 0x0E, 0xA2, 0x00, 0x01, 0x01, 0xF4];
    assert_eq!(
        Request::decode(&old).unwrap(),
        Request::SetProfile(SetProfile { slot: 1, persist: false, confirm: None })
    );
    // With no confirm, the new encoding is the old bytes.
    let mut buf = [0u8; 16];
    let n = Request::SetProfile(SetProfile { slot: 1, persist: false, confirm: None }).encode(&mut buf).unwrap();
    assert_eq!(buf[..n], old);
    // The new action codes in an input edge.
    for (code, action) in (4u8..).zip(padii_config::KeyAction::SYSTEM) {
        let b = cbor(|e| {
            e.map(3).unwrap();
            e.u8(0).unwrap().u8(9).unwrap();
            e.u8(1).unwrap().bool(true).unwrap();
            e.u8(2).unwrap().array(1).unwrap().u8(code).unwrap();
        });
        let edge: InputEdge = minicbor::decode(&b).unwrap();
        assert_eq!(edge.action, Some(action));
    }
    // 307 is a state error a host of before groups as 3xx.
    assert_eq!(Group::of(Code::UnsavedChanges as u16), Group::State);
}

#[test]
fn capabilities_are_a_set_of_numbers() {
    let caps = CapSet::new().with_cap(Cap::Ep0).with_cap(Cap::Transactions).with(200).with(5000);
    let mut buf = [0u8; 32];
    let mut cur = Cursor::new(&mut buf[..]);
    minicbor::encode(caps, &mut cur).unwrap();
    let n = cur.position();
    // 5000 does not fit the 256-bit set: not sent; [0, 4, 200], sorted.
    assert_eq!(&buf[..n], [0x83, 0x00, 0x04, 0x18, 0xC8]);
    // A pad's numbers that this host does not know are kept as numbers;
    // one too large to hold is skipped.
    let b = cbor(|e| {
        e.array(4).unwrap().u8(4).unwrap().u16(201).unwrap().u32(70_000).unwrap().u8(0).unwrap();
    });
    let got: CapSet = minicbor::decode(&b).unwrap();
    assert_eq!(got.iter().collect::<Vec<_>>(), [0, 4, 201]);
    assert!(got.has(Cap::Transactions) && !got.has(Cap::FactoryReset));
}

#[test]
fn an_unknown_message_is_a_clean_error() {
    assert_eq!(Request::decode(&[0x82, 0x18, 0x63, 0xA0]).unwrap_err(), Code::UnknownMessage);
    assert_eq!(Reply::decode(&[0x82, 0x18, 0x63, 0xA0]).unwrap_err(), Code::UnknownMessage);
    // Not [id, body].
    assert_eq!(Request::decode(&[0xA0]).unwrap_err(), Code::BadFrame);
    assert_eq!(Request::decode(&[0x83, 0x01, 0xA0, 0x00]).unwrap_err(), Code::BadFrame);
    // Bytes after the message.
    assert_eq!(Request::decode(&[0x82, 0x02, 0xA0, 0x00]).unwrap_err(), Code::BadFrame);
    // A body of the wrong shape.
    assert_eq!(Request::decode(&[0x82, 0x02, 0x80]).unwrap_err(), Code::BadMessage);
}

/// A reply from a later minor of this major: every reply keeps decoding
/// with fields added. Each golden reply with a field 99 added at the end
/// of its body map still decodes to the same value.
#[test]
fn every_golden_reply_takes_a_new_field() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut n = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        if !(name.ends_with(".rep.cbor") || name.ends_with(".req.cbor")) {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let grown = add_field(&bytes);
        if name.ends_with(".rep.cbor") {
            assert_eq!(Reply::decode(&grown).unwrap(), Reply::decode(&bytes).unwrap(), "{name}");
        } else {
            assert_eq!(Request::decode(&grown).unwrap(), Request::decode(&bytes).unwrap(), "{name}");
        }
        n += 1;
    }
    assert!(n > 30);
}

/// `[id, {…}]` with `99: "new"` added to the body map. The map's header
/// is one byte (a length below 23), or `0xB8` and a length byte (the host
/// port's reply has 24 fields, 2026-11-07).
fn add_field(msg: &[u8]) -> Vec<u8> {
    let mut v = msg.to_vec();
    assert_eq!(v[0], 0x82);
    let at = if v[1] < 24 { 2 } else { 3 };
    match v[at] {
        0xA0..0xB7 => v[at] += 1,
        0xB7 => {
            v[at] = 0xB8;
            v.insert(at + 1, 24);
        }
        0xB8 => {
            assert!(v[at + 1] < u8::MAX, "a map of at most 255 fields");
            v[at + 1] += 1;
        }
        h => panic!("not a map of a known header: {h:#04x}"),
    }
    v.extend_from_slice(&[0x18, 0x63, 0x63, b'n', b'e', b'w']);
    v
}

/// A Hello reply from a pad of another major: its head decodes, whatever
/// else the reply has; the full reply does not.
#[test]
fn the_hello_head_decodes_from_any_major() {
    // [1, {0: magic, 1: 3, 2: 0, 3: 0x1234, 4: "a token as text", 30: [1, 2]}]
    let b = cbor(|e| {
        e.array(2).unwrap().u8(1).unwrap().map(6).unwrap();
        e.u8(0).unwrap().u32(HELLO_MAGIC).unwrap();
        e.u8(1).unwrap().u16(3).unwrap();
        e.u8(2).unwrap().u16(0).unwrap();
        e.u8(3).unwrap().u16(0x1234).unwrap();
        e.u8(4).unwrap().str("a token as text").unwrap();
        e.u8(30).unwrap().array(2).unwrap().u8(1).unwrap().u8(2).unwrap();
    });
    let head = HelloHead::from_message(&b).unwrap();
    assert_eq!(head, HelloHead { magic: HELLO_MAGIC, major: 3, minor: 0, nonce: 0x1234 });
    assert!(!head.is_ours());
    assert_eq!(Reply::decode(&b).unwrap_err(), Code::BadMessage);

    // The golden reply of this major, as a whole frame.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/01-hello.rep.cbor");
    let mut frame = frame::Header::reply(0, 0).to_bytes().to_vec();
    frame.extend_from_slice(&std::fs::read(path).unwrap());
    let head = HelloHead::from_frame(&frame).unwrap();
    assert!(head.is_ours());
    assert_eq!((head.major, head.minor, head.nonce), (MAJOR, MINOR, 0x1234));

    // An error reply is not a Hello; a body without the head is refused.
    assert_eq!(HelloHead::from_message(&[0x82, 0x00, 0xA1, 0x00, 0x18, 0x65]).unwrap_err(), Code::UnknownMessage);
    assert_eq!(HelloHead::from_message(&[0x82, 0x01, 0xA1, 0x01, 0x03]).unwrap_err(), Code::BadMessage);
}
