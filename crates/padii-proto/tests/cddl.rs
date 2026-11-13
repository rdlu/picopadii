//! The CDDL spec (`padii-proto.cddl`, design §8.4) against the code: every
//! golden fixture validates against it (with the `cddl` crate), and it
//! has a rule for every Rust message type, so the spec cannot drift.

mod common;

use common::*;
use padii_proto::frame::split;
use padii_proto::{CDDL, Reply, Request};
use std::collections::BTreeSet;

/// Validates CBOR `bytes` against `rule` of the spec.
fn validate(rule: &str, bytes: &[u8]) -> Result<(), String> {
    // The crate validates against the first rule of the file.
    let spec = format!("start = {rule}\n{CDDL}");
    cddl::validate_cbor_from_slice(&spec, bytes, None).map_err(|e| e.to_string())
}

fn rules() -> BTreeSet<String> {
    CDDL.lines()
        .filter_map(|l| {
            let (name, _) = l.split_once('=')?;
            let name = name.trim();
            (!name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
                .then(|| name.to_string())
        })
        .collect()
}

#[test]
fn the_spec_parses() {
    cddl::cddl_from_str(CDDL, true).unwrap();
}

/// Validates each `(rule, bytes)` pair. One CDDL parse (the slow part, half
/// a second in a debug build): the items go in one array, checked against
/// `[rule1, rule2, …]`; on a failure, each item again on its own, to name
/// it.
fn validate_all(items: &[(String, &'static str, Vec<u8>)]) -> Vec<String> {
    let rules: Vec<&str> = items.iter().map(|(_, r, _)| *r).collect();
    let mut array = vec![0x99];
    array.extend_from_slice(&(items.len() as u16).to_be_bytes());
    for (_, _, b) in items {
        array.extend_from_slice(b);
    }
    let spec = format!("all = [{}]\n{CDDL}", rules.join(", "));
    if cddl::validate_cbor_from_slice(&spec, &array, None).is_ok() {
        return Vec::new();
    }
    items
        .iter()
        .filter_map(|(name, rule, b)| validate(rule, b).err().map(|e| format!("{name} as {rule}: {e}")))
        .collect()
}

#[test]
fn every_fixture_validates() {
    let mut items = Vec::new();
    for s in samples() {
        // The fixture file, not the sample: the golden test checks they
        // are the same bytes.
        let bytes = std::fs::read(fixture(&s.name)).unwrap();
        let specific = match s.rule {
            Rule::Request => Some(request_rule(&Request::decode(&bytes).unwrap())),
            Rule::Reply => Some(reply_rule(&Reply::decode(&bytes).unwrap())),
            Rule::ModelData | Rule::LedPreset | Rule::Labels | Rule::Screen | Rule::Macros | Rule::Variant => None,
        };
        for rule in [Some(s.rule.name()), specific, s.rule.is_message().then_some("message")].into_iter().flatten() {
            items.push((s.name.clone(), rule, bytes.clone()));
        }
    }
    for (name, frame) in frames() {
        let (h, msg) = split(&frame).unwrap();
        if h.is_pending() {
            assert!(msg.is_empty());
            continue;
        }
        let rule = if h.is_reply() { "reply" } else { "request" };
        items.push((name, rule, msg.to_vec()));
    }
    let failed = validate_all(&items);
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// The combined check fails when one item is bad.
#[test]
fn one_bad_item_fails_the_combined_check() {
    let items = vec![
        ("ok".to_string(), "status", vec![0x82, 0x02, 0xA0]),
        ("bad".to_string(), "hello", vec![0x82, 0x01, 0xA0]), // no nonce
    ];
    assert_eq!(validate_all(&items).len(), 1);
}

/// The spec refuses what the code would refuse: the check is not a
/// rubber stamp.
#[test]
fn the_spec_refuses_bad_messages() {
    // [8, {0: [2, 16], 1: 0, 2: h''}]: slot 16 does not exist.
    assert!(validate("request", &[0x82, 0x08, 0xA3, 0x00, 0x82, 0x02, 0x10, 0x01, 0x00, 0x02, 0x40]).is_err());
    // [13, {0: 1, 1: "a name of 17 bytes"}]
    let mut long = vec![0x82, 0x0D, 0xA2, 0x00, 0x01, 0x01, 0x71];
    long.extend_from_slice(b"seventeen bytes!!");
    assert!(validate("request", &long).is_err());
    // [6, {0: [6, 16], 1: 0}]: LED preset 16 does not exist; 15 does.
    assert!(validate("request", &[0x82, 0x06, 0xA2, 0x00, 0x82, 0x06, 0x10, 0x01, 0x00]).is_err());
    assert!(validate("request", &[0x82, 0x06, 0xA2, 0x00, 0x82, 0x06, 0x0F, 0x01, 0x00]).is_ok());
    // A preset: {4: 101} a speed over 100; {5: 0x1000000} a colour over 24 bits.
    assert!(validate("led-preset", &[0xA1, 0x04, 0x18, 0x65]).is_err());
    assert!(validate("led-preset", &[0xA1, 0x05, 0x1A, 0x01, 0x00, 0x00, 0x00]).is_err());
    assert!(validate("led-preset", &[0xA1, 0x04, 0x18, 0x64]).is_ok());
    // Rumble as light: [0], [1], [2, 0x40C0B0]; [2] has no colour, and
    // a colour over 24 bits is refused.
    for ok in [&[0x81, 0x00][..], &[0x81, 0x01], &[0x82, 0x02, 0x1A, 0x00, 0x40, 0xC0, 0xB0]] {
        assert!(validate("rumble-leds", ok).is_ok(), "{ok:02X?}");
    }
    assert!(validate("rumble-leds", &[0x81, 0x02]).is_err());
    assert!(validate("rumble-leds", &[0x82, 0x02, 0x1A, 0x01, 0x00, 0x00, 0x00]).is_err());
    assert!(validate("rumble-leds", &[0x82, 0x00, 0x00]).is_err());
    // The rumble speed: 80 and 100 are fine, 101 is refused.
    assert!(validate("rumble-speed", &[0x18, 0x50]).is_ok());
    assert!(validate("rumble-speed", &[0x18, 0x64]).is_ok());
    assert!(validate("rumble-speed", &[0x18, 0x65]).is_err());
    // The merge's dead zone (2026-11-13): 0 and 50 are fine, 51 is refused.
    assert!(validate("added-dead-zone", &[0x00]).is_ok());
    assert!(validate("added-dead-zone", &[0x18, 0x32]).is_ok());
    assert!(validate("added-dead-zone", &[0x18, 0x33]).is_err());
    assert!(validate("added-sticks", &[0x02]).is_ok());
    assert!(validate("added-sticks", &[0x03]).is_err());
    // [19, {0: 16}]: preset slot 16 does not exist.
    assert!(validate("request", &[0x82, 0x13, 0xA1, 0x00, 0x10]).is_err());
    assert!(validate("request", &[0x82, 0x13, 0xA1, 0x00, 0x0F]).is_ok());
    // A SectionData without config_gen: [6, {0: [4], 1: 0, 2: 0, 3: h'', 4: 0}].
    let no_gen = [0x82, 0x06, 0xA5, 0x00, 0x81, 0x04, 0x01, 0x00, 0x02, 0x00, 0x03, 0x40, 0x04, 0x00];
    assert!(validate("reply", &no_gen).is_err());
    let mut with_gen = no_gen.to_vec();
    with_gen[2] = 0xA6;
    with_gen.extend_from_slice(&[0x05, 0x01]);
    assert!(validate("reply", &with_gen).is_ok());
    // The Hello head of any major: {0: magic, 1: 3, 2: 0, 3: 1, 4: "x"}.
    let head = [0xA5, 0x00, 0x1A, 0x50, 0x41, 0x44, 0x50, 0x01, 0x03, 0x02, 0x00, 0x03, 0x01, 0x04, 0x61, b'x'];
    assert!(validate("hello-head-body", &head).is_ok());
    assert!(validate("hello-reply-body", &head).is_err());
    // [99, {}]: no such message.
    assert!(validate("request", &[0x82, 0x18, 0x63, 0xA0]).is_err());
    // [1, {0: "x"}]: a nonce is a number.
    assert!(validate("request", &[0x82, 0x01, 0xA1, 0x00, 0x61, b'x']).is_err());
    // An unknown field is fine: [1, {0: 1, 99: "new"}].
    assert!(validate("request", &[0x82, 0x01, 0xA2, 0x00, 0x01, 0x18, 0x63, 0x63, b'n', b'e', b'w']).is_ok());
}

/// The spec has a rule for each Rust message and part (`common::TYPES`),
/// and for each request and reply (the exhaustive matches in `common`).
#[test]
fn the_spec_names_every_type() {
    let rules = rules();
    let mut missing: Vec<String> =
        TYPES.iter().filter(|(_, rule)| !rules.contains(*rule)).map(|(ty, rule)| format!("{ty} ({rule})")).collect();
    for s in samples() {
        let rule = match s.rule {
            Rule::Request => request_rule(&Request::decode(&s.bytes).unwrap()),
            Rule::Reply => reply_rule(&Reply::decode(&s.bytes).unwrap()),
            Rule::ModelData | Rule::LedPreset | Rule::Labels | Rule::Screen | Rule::Macros | Rule::Variant => {
                s.rule.name()
            }
        };
        if !rules.contains(rule) {
            missing.push(rule.into());
        }
    }
    assert!(missing.is_empty(), "no CDDL rule for: {missing:?}");
    // Every message rule is in the request or reply choice.
    let text: String = CDDL.lines().map(|l| l.split(';').next().unwrap()).collect::<Vec<_>>().join("\n");
    let choice = |name: &str| {
        let start = text.find(&format!("\n{name} = ")).unwrap();
        let rest = &text[start + 1..];
        let end = rest.find("\n\n").unwrap();
        rest[..end].to_string()
    };
    let (req, rep) = (choice("request"), choice("reply"));
    for s in samples() {
        match s.rule {
            Rule::Request => assert!(req.contains(request_rule(&Request::decode(&s.bytes).unwrap()))),
            Rule::Reply => assert!(rep.contains(reply_rule(&Reply::decode(&s.bytes).unwrap()))),
            Rule::ModelData | Rule::LedPreset | Rule::Labels | Rule::Screen | Rule::Macros | Rule::Variant => {}
        }
    }
}
