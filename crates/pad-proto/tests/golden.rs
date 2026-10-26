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
    let all: std::collections::BTreeSet<u8> = (1..=20).collect();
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
