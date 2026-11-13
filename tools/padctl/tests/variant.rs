//! `variant` and `set profile variants=…` (2026-11-11): the words and the
//! text of a variant, against padii-proto's golden fixture.

use padctl::{profile, variant};
use padii_proto::padii_config::{ProfileRecord, SCHEMA_VERSION};

fn fixture(name: &str) -> Vec<u8> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/padii-proto/tests/fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn the_words_of_a_variant() {
    assert_eq!(variant::id("255"), Ok(255));
    assert!(variant::id("256").is_err());
    assert_eq!(variant::pick("none"), Ok(None));
    assert_eq!(variant::pick("7"), Ok(Some(7)));
    assert_eq!(variant::ids("7, 9,12"), Ok(vec![7, 9, 12]));
    assert_eq!(variant::ids("none"), Ok(vec![]));
}

#[test]
fn a_variant_as_text() {
    let lines = variant::lines(&fixture("variant-scorpion.cbor")).unwrap();
    assert_eq!(lines[0], r#"name "UMK3 Scorpion", short "Scorp""#);
    assert!(lines[1].starts_with("macro-0: "), "{lines:?}");
    assert!(variant::lines(&[0xFF]).is_err());
}

#[test]
fn set_profile_variants() {
    let mut rec = ProfileRecord { schema: Some(SCHEMA_VERSION), ..ProfileRecord::default() };
    profile::set(&mut rec, "variants=7,9").unwrap();
    profile::set(&mut rec, "favourites=9").unwrap();
    assert_eq!(rec.variants.as_ref().map(|l| l.as_slice().to_vec()), Some(vec![7, 9]));
    assert_eq!(rec.favourites.as_ref().map(|l| l.as_slice().to_vec()), Some(vec![9]));
    profile::set(&mut rec, "variants=none").unwrap();
    assert_eq!(rec.variants, None);
    let many: Vec<String> = (0..7).map(|n| n.to_string()).collect();
    assert!(profile::set(&mut rec, &format!("favourites={}", many.join(","))).is_err(), "6 at most");
}
