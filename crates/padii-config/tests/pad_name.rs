//! The pad's name (global field 19, owner 2026-11-02) and the effective
//! name. The expected short serials are the CRC-16/CCITT-FALSE values of
//! a separate implementation (Python, the catalogue's algorithm), not of
//! the code under test.

use padii_boards::haute42_cosmox::S16;
use padii_config::pad_name::{EFFECTIVE_NAME_LEN, MODEL_NAME_PART, default_name, longest_effective_name, short_serial};
use padii_config::*;
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn encode(rec: &GlobalRecord) -> Vec<u8> {
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(rec, &mut buf).unwrap();
    buf[..n].to_vec()
}

/// The S16's flash ID as padctl prints it (`uid: 433030383835362e`).
const S16_UID: [u8; 8] = [0x43, 0x30, 0x30, 0x38, 0x38, 0x35, 0x36, 0x2E];

#[test]
fn short_serials() {
    assert_eq!(short_serial(&S16_UID), 0x9AB9);
    // One digit of the ASCII ID changed: another serial.
    assert_eq!(short_serial(&[0x43, 0x30, 0x30, 0x38, 0x38, 0x35, 0x37, 0x2E]), 0xA988);
    // padii-proto's Hello fixture, vpad, the host tests, the RP2350 (zeros).
    assert_eq!(short_serial(&[0xE6, 0x61, 0x38, 0x52, 0x83, 0x2F, 0x1A, 0x2B]), 0x2C6A);
    assert_eq!(short_serial(b"vpad\0\0\0\x01"), 0x1FDB);
    assert_eq!(short_serial(&[1, 2, 3, 4, 5, 6, 7, 8]), 0x4792);
    assert_eq!(short_serial(&[0; 8]), 0x313E);
}

#[test]
fn effective_names() {
    assert_eq!(S16.name, "Haute42 S16");
    assert_eq!(effective_name("", &S16, &S16_UID), "Haute42 S16 9AB9");
    assert_eq!(effective_name("Rodrigo's pad", &S16, &S16_UID), "Rodrigo's pad");
    assert_eq!(default_name(&S16, &[0; 8]), "Haute42 S16 313E");
}

/// Every model's default name fits, with its model name whole (the
/// longest is 30 bytes; the cut at [`MODEL_NAME_PART`] is for a later
/// one).
#[test]
fn every_model_default_name() {
    for board in padii_boards::BOARDS {
        for model in board.models {
            assert!(model.name.len() <= MODEL_NAME_PART, "{}", model.name);
            let n = default_name(model, &S16_UID);
            assert_eq!(n.as_str(), format!("{} 9AB9", model.name));
            assert!(n.len() <= longest_effective_name(model));
            assert!(longest_effective_name(model) <= EFFECTIVE_NAME_LEN);
        }
    }
    assert_eq!(longest_effective_name(&S16), PAD_NAME_LEN);
}

#[test]
fn not_set_by_default() {
    let g = factory_global(&S16);
    assert!(g.name.is_empty());
    assert_eq!(g.to_record().name, None);
    assert_eq!(g.to_sparse_record(&S16).name, None);
    // An empty name is not set: a save does not write it.
    let rec = GlobalRecord { name: WireText::new(""), ..Default::default() };
    let g = rec.resolve(&S16).unwrap();
    assert_eq!(g, factory_global(&S16));
    assert_eq!(g.to_sparse_record(&S16).name, None);
}

#[test]
fn set_name_round_trips() {
    // 24 bytes of UTF-8: the longest name (ç and ã are two bytes each).
    let name = "Ação no S16 do Rodrigo";
    assert_eq!(name.len(), PAD_NAME_LEN);
    let rec = GlobalRecord { name: WireText::new(name), ..Default::default() };
    let g = rec.resolve(&S16).unwrap();
    assert_eq!(g.name, name);
    assert_eq!(g.to_sparse_record(&S16).name, WireText::new(name));
    let back = decode_section::<GlobalRecord>(&encode(&g.to_record())).unwrap();
    assert_eq!(back.resolve(&S16).unwrap(), g);
    assert_eq!(effective_name(&g.name, &S16, &S16_UID), name);
}

#[test]
fn a_long_name_is_refused() {
    let bytes = {
        // {19: 25 × "x"}: a hand-made section, longer than the field.
        let mut b = vec![0xA1, 0x13, 0x78, 25];
        b.extend_from_slice(&[b'x'; 25]);
        b
    };
    let rec = decode_section::<GlobalRecord>(&bytes).unwrap();
    let e = rec.resolve(&S16).unwrap_err();
    assert_eq!((e.section, e.field, e.kind), (SectionId::Global, "name", ErrorKind::TooLong { max: 24 }));
}

/// The factory global section with a name: its bytes are the factory
/// fixture's with one more entry, `19: "Pad do Rodrigo"` (`13 6E …`).
/// `PAD_CONFIG_BLESS=1` writes it.
#[test]
fn golden_global_with_name() {
    let g = Global { name: "Pad do Rodrigo".try_into().unwrap(), ..factory_global(&S16) };
    let bytes = encode(&g.to_record());
    let path = fixture("global-name-s16.cbor");
    if std::env::var_os("PAD_CONFIG_BLESS").is_some() {
        std::fs::write(&path, &bytes).unwrap();
    }
    let want = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(bytes, want, "the encoding changed");
    let factory = std::fs::read(fixture("factory-global-s16.cbor")).unwrap();
    let mut grown = vec![factory[0] + 1];
    grown.extend_from_slice(&factory[1..]);
    grown.extend_from_slice(&[0x13, 0x6E]);
    grown.extend_from_slice(b"Pad do Rodrigo");
    assert_eq!(want, grown);
    assert_eq!(decode_section::<GlobalRecord>(&want).unwrap().resolve(&S16).unwrap(), g);
}
