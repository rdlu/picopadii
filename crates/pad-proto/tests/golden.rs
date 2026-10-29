//! Golden bytes: every message of `common::samples`, some whole frames,
//! the EP0 setup packets, and the S16's model data and model hash. A
//! change in the encoding fails here; a deliberate one rewrites the
//! fixtures with `PAD_PROTO_BLESS=1 cargo test -p pad-proto --test golden`
//! and is reviewed as a wire change: gamepadii tests against the same
//! files. The fixtures of a released minor are never rewritten; a new
//! minor adds files.

mod common;

use common::*;
use pad_boards::haute42_cosmox::{BOARD, S16};
use pad_proto::ep0::Ep0Op;
use pad_proto::*;

fn check(name: &str, bytes: &[u8]) {
    let path = fixture(name);
    if std::env::var_os("PAD_PROTO_BLESS").is_some() {
        std::fs::write(&path, bytes).unwrap();
    }
    let want = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(bytes, &want[..], "{name}: the encoding changed");
}

#[test]
fn every_message() {
    for s in samples() {
        check(&s.name, &s.bytes);
        // The fixture decodes, and encodes to the same bytes.
        let mut buf = [0u8; 2048];
        let n = match s.rule {
            Rule::Request => Request::decode(&s.bytes).unwrap().encode(&mut buf).unwrap(),
            Rule::Reply => Reply::decode(&s.bytes).unwrap().encode(&mut buf).unwrap(),
            Rule::ModelData => {
                let m: ModelData = minicbor::decode(&s.bytes).unwrap();
                let mut cur = minicbor::encode::write::Cursor::new(&mut buf[..]);
                minicbor::encode(&m, &mut cur).unwrap();
                cur.position()
            }
            Rule::LedPreset => {
                let r: pad_config::LedPresetRecord = pad_config::decode_section(&s.bytes).unwrap();
                pad_config::encode_section(&r, &mut buf).unwrap()
            }
        };
        assert_eq!(&buf[..n], &s.bytes[..], "{}: no round trip", s.name);
    }
}

#[test]
fn every_message_id_has_a_sample() {
    let s = samples();
    let mut reqs = std::collections::BTreeSet::new();
    let mut reps = std::collections::BTreeSet::new();
    for x in &s {
        match x.rule {
            Rule::Request => {
                reqs.insert(Request::decode(&x.bytes).unwrap().id());
            }
            Rule::Reply => {
                reps.insert(Reply::decode(&x.bytes).unwrap().id());
            }
            Rule::ModelData | Rule::LedPreset => {}
        }
    }
    let all: std::collections::BTreeSet<u8> = (1..=21).collect();
    assert_eq!(reqs, all, "a request without a sample");
    let mut with_error = all.clone();
    with_error.insert(0);
    assert_eq!(reps, with_error, "a reply without a sample");
}

#[test]
fn whole_frames() {
    for (name, bytes) in frames() {
        check(&name, &bytes);
    }
}

#[test]
fn setup_packets() {
    let ops = [
        ("hello", Ep0Op::Hello(Hello { nonce: 0x1234 })),
        ("status", Ep0Op::Status),
        ("list-profiles", Ep0Op::ListProfiles(ListProfiles { first: 0 })),
        ("events", Ep0Op::Events(Events { since: 300 })),
        ("input-state", Ep0Op::InputState),
        ("submit", Ep0Op::Submit),
        ("collect", Ep0Op::Collect { seq: 7 }),
        ("list-led-presets", Ep0Op::ListLedPresets(ListLedPresets { first: 4 })),
        ("list-choices", Ep0Op::ListChoices(ListChoices { kind: 1, first: 12 })),
    ];
    let mut all = Vec::new();
    for (name, op) in ops {
        let len = if op == Ep0Op::Submit { 13 } else { MAX_FRAME_LEN as u16 };
        let setup = op.setup(len);
        assert_eq!(Ep0Op::parse(&setup), Some(op), "{name}");
        all.extend_from_slice(&setup.to_bytes());
    }
    // One file, 8 bytes per request, in the order above.
    check("ep0-setup-packets.bin", &all);
}

/// The model hash in Hello: the CRC-32 of the model data fixture.
#[test]
fn model_hash_of_the_s16() {
    let hash = model_hash(&BOARD, &S16);
    let path = fixture("model-data-s16.crc32");
    if std::env::var_os("PAD_PROTO_BLESS").is_some() {
        std::fs::write(&path, format!("{hash:08x}\n")).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap();
    assert_eq!(u32::from_str_radix(want.trim(), 16).unwrap(), hash, "the model hash changed");
    // The same bytes as the fixture (`every_message` compares them).
    assert_eq!(pad_config::crc::crc32(&model_data_bytes()), hash);
}

/// The view that the firmware encodes and the decoded form agree.
#[test]
fn model_view_and_model_data_agree() {
    for board in pad_boards::BOARDS {
        for model in board.models {
            let view = ModelView::new(board, model);
            let mut a = [0u8; 4096];
            let mut cur = minicbor::encode::write::Cursor::new(&mut a[..]);
            minicbor::encode(view, &mut cur).unwrap();
            let n = cur.position();
            let mut b = [0u8; 4096];
            let mut cur = minicbor::encode::write::Cursor::new(&mut b[..]);
            minicbor::encode(view.data(), &mut cur).unwrap();
            let m = cur.position();
            assert_eq!(&a[..n], &b[..m], "{}", model.id);
            let decoded: ModelData = minicbor::decode(&a[..n]).unwrap();
            assert_eq!(decoded, view.data());
        }
    }
}

/// The preset fixture is pad-config's: the same record, the same bytes.
#[test]
fn the_led_preset_is_pad_configs() {
    let theirs = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("pad-config/tests/fixtures/led-preset-s16.cbor");
    assert_eq!(std::fs::read(theirs).unwrap(), led_preset_bytes());
}

/// `ListChoices` by hand, from the CDDL and FIELDS.md (2026-10-29), not
/// from the encoder: the request, the first effect entries and the
/// first colour entry.
#[test]
fn choices_by_hand() {
    // [21, {0: 1, 1: 4}]
    let fixture_bytes = std::fs::read(fixture("21-list-choices-colours.req.cbor")).unwrap();
    assert_eq!(fixture_bytes, [0x82, 0x15, 0xA2, 0x00, 0x01, 0x01, 0x04]);
    // [21, {0: 0, 1: 11, 2: [{0: 0, 1: "Off", 2: 0, 5: "off"} (8 entries),
    //  {0: 1, 1: "Dim", 2: 0, 5: "dim"},
    //  {0: 2, 1: "Colour", 2: 1, 4: 0, 5: "colour"}, …]}]
    let b = std::fs::read(fixture("21-choice-list.rep.cbor")).unwrap();
    let head = [0x82, 0x15, 0xA4, 0x00, 0x00, 0x01, 0x0B, 0x02, 0x88];
    assert_eq!(&b[..head.len()], head);
    let off = [0xA4, 0x00, 0x00, 0x01, 0x63, b'O', b'f', b'f', 0x02, 0x00, 0x05, 0x63, b'o', b'f', b'f'];
    let dim = [0xA4, 0x00, 0x01, 0x01, 0x63, b'D', b'i', b'm', 0x02, 0x00, 0x05, 0x63, b'd', b'i', b'm'];
    let colour = [
        0xA5, 0x00, 0x02, 0x01, 0x66, b'C', b'o', b'l', b'o', b'u', b'r', 0x02, 0x01, 0x04, 0x00, 0x05, 0x66, b'c',
        b'o', b'l', b'o', b'u', b'r',
    ];
    let mut want = head.to_vec();
    want.extend_from_slice(&off);
    want.extend_from_slice(&dim);
    want.extend_from_slice(&colour);
    assert_eq!(&b[..want.len()], want);
    // [21, {0: 1, 1: 11, 2: [{0: 0, 1: "Teal", 3: 0x40C0B0, 5: "teal"}, …], 3: 8}]
    let b = std::fs::read(fixture("21-choice-list-colours.rep.cbor")).unwrap();
    let want = [
        0x82, 0x15, 0xA4, 0x00, 0x01, 0x01, 0x0B, 0x02, 0x88, 0xA4, 0x00, 0x00, 0x01, 0x64, b'T', b'e', b'a', b'l',
        0x03, 0x1A, 0x00, 0x40, 0xC0, 0xB0, 0x05, 0x64, b't', b'e', b'a', b'l',
    ];
    assert_eq!(&b[..want.len()], want);
    // A kind the pad does not have: [21, {0: 9, 1: 0, 2: []}]
    let b = std::fs::read(fixture("21-choice-list-unknown-kind.rep.cbor")).unwrap();
    assert_eq!(b, [0x82, 0x15, 0xA3, 0x00, 0x09, 0x01, 0x00, 0x02, 0x80]);
}
