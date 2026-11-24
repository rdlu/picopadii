//! Golden bytes: every message of `common::samples`, some whole frames,
//! the EP0 setup packets, and the S16's model data and model hash. A
//! change in the encoding fails here; a deliberate one rewrites the
//! fixtures with `PAD_PROTO_BLESS=1 cargo test -p padii-proto --test golden`
//! and is reviewed as a wire change: gamepadii tests against the same
//! files. The fixtures of a released minor are never rewritten; a new
//! minor adds files.

mod common;

use common::*;
use padii_boards::haute42_cosmox::{BOARD, S16};
use padii_proto::ep0::Ep0Op;
use padii_proto::*;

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
                let r: padii_config::LedPresetRecord = padii_config::decode_section(&s.bytes).unwrap();
                padii_config::encode_section(&r, &mut buf).unwrap()
            }
            Rule::Labels => {
                let r = padii_config::images::decode_labels(&s.bytes).unwrap();
                padii_config::images::encode_labels(&r, &mut buf).unwrap()
            }
            Rule::Screen => {
                let r = padii_config::images::decode_screen(&s.bytes).unwrap();
                padii_config::images::encode_screen(&r, &mut buf).unwrap()
            }
            Rule::Macros => {
                let r: padii_config::MacrosRecord = padii_config::decode_section(&s.bytes).unwrap();
                padii_config::encode_macros(&r, &mut buf).unwrap()
            }
            Rule::Variant => {
                let r: padii_config::VariantRecord = padii_config::decode_section(&s.bytes).unwrap();
                padii_config::encode_variant(&r, &mut buf).unwrap()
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
            Rule::ModelData | Rule::LedPreset | Rule::Labels | Rule::Screen | Rule::Macros | Rule::Variant => {}
        }
    }
    let all: std::collections::BTreeSet<u8> = (1..=34).collect();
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
    assert_eq!(padii_config::crc::crc32(&model_data_bytes()), hash);
}

/// The view that the firmware encodes and the decoded form agree.
#[test]
fn model_view_and_model_data_agree() {
    for board in padii_boards::BOARDS {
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

/// The shape and the Fn key by hand, from the CDDL (2026-11-02): the
/// S16's Fn key is Turbo (input 20, board.toml); the C16-S's L3 is a
/// pill of 39.0 mm at 120°; a round key has no field 8.
#[test]
fn shape_and_fn_key_by_hand() {
    let s16 = model_data_bytes();
    assert_eq!(s16[0], 0xAA, "a map of 10");
    assert_eq!(&s16[s16.len() - 2..], [0x09, 0x14], "9: 20 at the end");
    let m: ModelData = minicbor::decode(&s16).unwrap();
    assert_eq!(m.fn_key, Some(20));
    assert!(m.keys.iter().all(|k| k.shape.is_none()), "the S16's keys are round");

    use padii_boards::haute42_cosmox_m_ultra::{BOARD as ULTRA, C16_S, keys};
    let mut buf = [0u8; 4096];
    let mut cur = minicbor::encode::write::Cursor::new(&mut buf[..]);
    minicbor::encode(ModelView::new(&ULTRA, &C16_S), &mut cur).unwrap();
    let n = cur.position();
    let m: ModelData = minicbor::decode(&buf[..n]).unwrap();
    let l3 = m.keys.iter().find(|k| k.id == keys::L3.0).unwrap();
    // 8: {0: 1, 1: 390, 2: 120}
    let want = [0x08, 0xA3, 0x00, 0x01, 0x01, 0x19, 0x01, 0x86, 0x02, 0x18, 0x78];
    assert!(buf[..n].windows(want.len()).any(|w| w == want), "the pill's bytes");
    assert_eq!(l3.shape, Some(ShapeData { kind: Some(ShapeCode::Pill), length: Some(390), angle: Some(120) }));
    // A newer pad's kind decodes as "not set": the host draws it round.
    let newer = [0xA3, 0x00, 0x07, 0x01, 0x19, 0x01, 0x86, 0x02, 0x18, 0x78];
    let s: ShapeData = minicbor::decode(&newer).unwrap();
    assert_eq!(s.kind, None);
}

/// The preset fixture is padii-config's: the same record, the same bytes.
#[test]
fn the_led_preset_is_pad_configs() {
    let theirs = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("padii-config/tests/fixtures/led-preset-s16.cbor");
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

/// The macros (2026-11-10) by hand from RFC 8949: the section codes and
/// the fixture's meaning, not from the encoder.
#[test]
fn macros_by_hand() {
    use padii_config::{Macro, MacrosRecord, Step};
    use padii_proto::msg::SectionRef;
    let enc = |s: SectionRef| {
        let mut buf = [0u8; 8];
        let mut c = minicbor::encode::write::Cursor::new(&mut buf[..]);
        minicbor::encode(s, &mut c).unwrap();
        let n = c.position();
        buf[..n].to_vec()
    };
    // [0x70, 2]: array of 2, 0x70 needs one more byte (0x18 0x70).
    assert_eq!(enc(SectionRef::Macros(2)), [0x82, 0x18, 0x70, 0x02]);
    assert_eq!(enc(SectionRef::GameMacros), [0x81, 0x18, 0x71]);
    assert_eq!(SectionRef::Macros(2).section_id(), Some(padii_config::SectionId::Macros(2)));
    assert_eq!(SectionRef::Macros(2).max_len(), 512);
    let r: MacrosRecord = padii_config::decode_section(&MACROS_FIREBALL).unwrap();
    // Input numbers: 33 down, 35 right, 2 west.
    let s = |inputs: &[u8]| inputs.iter().fold(Step::pause(17), |s, &i| s.with_input(i).unwrap());
    let want = [s(&[33]), s(&[33, 35]), s(&[35, 2])];
    assert_eq!(r.get(0), Some(Macro::once(&want)));
    assert_eq!(r.len(), 1);
}

/// The storage use (2026-11-10), by hand from RFC 8949: `Status` field
/// 18 is the last pair of the fixture.
#[test]
fn storage_use_by_hand() {
    let f = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/02-status-storage.rep.cbor")).unwrap();
    #[rustfmt::skip]
    let tail = [
        0x12,             // 18:
        0x84,             // array of 4
        0x19, 0x7C, 0xA0, // used 31 904
        0x19, 0xDF, 0xE4, // capacity 57 316
        0x19, 0x04, 0x00, // largest 1024
        0x03,             // image_slots 3
    ];
    assert!(f.ends_with(&tail), "{f:02x?}");
}

/// The overlay fixture (2026-11-24) decodes to the keys and actions that
/// its CDDL comment names.
#[test]
fn the_variant_overlay_fixture() {
    use padii_boards::haute42_cosmox::keys;
    use padii_config::KeyAction;
    use padii_config::codes::Button;
    let r: padii_config::VariantRecord = padii_config::decode_section(&common::variant_layout()).unwrap();
    assert_eq!(r.name(), "SF6 Modern");
    assert!(r.macros.is_empty());
    assert_eq!(r.map.get(keys::B1), Some(&KeyAction::Button(Button::North)));
    assert_eq!(r.map.get(keys::R2), Some(&KeyAction::None));
    assert_eq!(r.map.len(), 2);
    assert_eq!(r.shift.get(keys::B2), Some(&KeyAction::Macro(0)));
    assert_eq!(r.shift.len(), 1);
    assert_eq!(r.check(), Ok(()));
    assert_eq!(r.check_model(&padii_boards::haute42_cosmox::S16), Ok(()));
}
