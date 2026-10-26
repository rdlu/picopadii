//! Golden bytes: the factory sections of the S16 and the factory
//! profile's hash. A change in the encoding fails here; a deliberate one
//! rewrites the fixtures with `PAD_CONFIG_BLESS=1 cargo test -p
//! pad-config --test golden` and is reviewed as a wire change (gamepadii
//! and pad-proto test against the same bytes).

use pad_boards::haute42_cosmox::S16;
use pad_config::*;
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn check<R: Record + PartialEq + core::fmt::Debug>(name: &str, rec: &R) {
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(rec, &mut buf).unwrap();
    let bytes = &buf[..n];
    let path = fixture(name);
    if std::env::var_os("PAD_CONFIG_BLESS").is_some() {
        std::fs::write(&path, bytes).unwrap();
    }
    let want = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(bytes, &want[..], "{name}: the encoding changed");
    // The fixture decodes to the same record.
    assert_eq!(&decode_section::<R>(&want).unwrap(), rec);
}

#[test]
fn factory_global() {
    check("factory-global-s16.cbor", &pad_config::factory_global(&S16).to_record());
}

#[test]
fn factory_profile() {
    check("factory-profile-s16.cbor", &factory_default(&S16).to_record());
}

#[test]
fn factory_meta() {
    check("factory-meta.cbor", &pad_config::factory_meta().to_record());
}

#[test]
fn model_id() {
    check("model-s16.cbor", &ModelRecord::for_model(&S16));
}

/// The hash of the factory profile: the CRC-32 of the profile fixture's
/// bytes without field 0 (the schema version), so a host can check it.
#[test]
fn factory_profile_hash() {
    let p = factory_default(&S16);
    let hash = p.content_hash();
    println!("factory profile hash: {hash:#010x}");
    let path = fixture("factory-profile-s16.crc32");
    if std::env::var_os("PAD_CONFIG_BLESS").is_some() {
        std::fs::write(&path, format!("{hash:08x}\n")).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap();
    assert_eq!(u32::from_str_radix(want.trim(), 16).unwrap(), hash, "the profile hash changed");

    // The same value from the bytes: the fixture is {0: 1, 1: …, …}; with
    // field 0 left out the map has one entry less.
    let bytes = std::fs::read(fixture("factory-profile-s16.cbor")).unwrap();
    assert_eq!(&bytes[..3], &[0xA9, 0x00, 0x01], "{{0: 1, …}} with 9 fields");
    let mut content = vec![0xA8];
    content.extend_from_slice(&bytes[3..]);
    assert_eq!(pad_config::crc::crc32(&content), hash);

    // A rename or a cycle flag does not touch it: they are another section.
    let renamed = ProfileMeta { name: "Fight".try_into().unwrap(), enabled: false };
    assert_ne!(renamed, pad_config::factory_meta());
    assert_eq!(factory_default(&S16).content_hash(), hash);
}
