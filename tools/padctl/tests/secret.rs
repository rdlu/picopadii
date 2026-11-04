//! `padctl xsm3`: the key file parser and the status text, with a
//! made-up key file. No real key byte is in this file.

use pad_proto::secret::{SecretKind, SecretStatusReply, XSM3_LEN, XSM3_PARTS};
use padctl::secret::{crc, parse, show};

/// Made-up bytes of part `p`: `p * 0x11` XOR a counter, so a swap of
/// two parts changes the result.
fn part(p: usize, len: usize) -> Vec<u8> {
    (0..len).map(|i| (p as u8).wrapping_mul(0x11) ^ i as u8).collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A made-up key file, its parts in another order than the bytes'.
fn made_up() -> (String, Vec<u8>) {
    let mut text = String::from("# A made-up key file: not key material.\n\n");
    for p in [5, 0, 3, 1, 4, 2] {
        let (name, len) = XSM3_PARTS[p];
        text += &format!("{name} {}\n", hex(&part(p, len)));
    }
    let want = XSM3_PARTS.iter().enumerate().flat_map(|(p, (_, len))| part(p, *len)).collect();
    (text, want)
}

/// The file with each line changed by `f`.
fn edit(text: &str, f: impl Fn(&str) -> String) -> String {
    text.lines().map(f).collect::<Vec<_>>().join("\n")
}

#[test]
fn a_key_file_gives_the_parts_in_order() {
    let (text, want) = made_up();
    let got = parse(SecretKind::Xsm3, &text).unwrap();
    assert_eq!(got.len(), XSM3_LEN);
    assert_eq!(got, want);
    // Upper-case hex and spaces at the ends of a line are fine.
    let upper = edit(&text, |l| match l.split_once(' ') {
        Some((name, hex)) if !l.starts_with('#') => format!("  {name} {}  ", hex.to_uppercase()),
        _ => l.to_string(),
    });
    assert_eq!(parse(SecretKind::Xsm3, &upper).unwrap(), want);
}

/// Each error names the line or the field and never quotes a value.
#[test]
fn a_bad_key_file_is_refused_without_its_bytes() {
    let (text, _) = made_up();
    let on = |start: &'static str, f: fn(&str) -> String| {
        edit(&text, move |l| if l.starts_with(start) { f(l) } else { l.to_string() })
    };
    let k_1e = text.lines().find(|l| l.starts_with("k_1e")).unwrap().to_string();
    let cases: Vec<(String, &str)> = vec![
        (on("sbox", |_| String::new()), "no sbox"),
        (format!("{text}{k_1e}\n"), "k_1e again"),
        (on("k_1d", |l| l[..l.len() - 2].to_string()), "k_1d: 15 bytes, want 16"),
        (on("table", |l| l[..l.len() - 1].to_string()), "table: not hex"),
        (on("k_root_23", |l| l.replacen(' ', " g", 1)), "k_root_23: not hex"),
        (format!("{text}k_1f 00\n"), "not one of the fields"),
        // A broken line that starts with key bytes.
        (format!("{text}{} 00\n", hex(&part(9, 8))), "not one of the fields"),
        (format!("{text}abcdef\n"), "not `<field> <hex>`"),
    ];
    for (bad, want) in cases {
        let e = parse(SecretKind::Xsm3, &bad).unwrap_err();
        assert!(e.contains(want), "{e:?}, want {want:?}");
        // No run of 4 hex digits: no key byte in a message.
        for word in e.split(|c: char| !c.is_ascii_hexdigit()) {
            assert!(word.len() < 4, "{e:?} quotes {word:?}");
        }
    }
}

fn reply(stored: bool, in_use: bool, refusal: Option<u8>, answered: u32) -> SecretStatusReply {
    SecretStatusReply {
        kind: Some(SecretKind::Xsm3),
        stored,
        crc: stored.then_some(0x1234_ABCD),
        in_use,
        answered,
        refused: u32::from(refusal.is_some()),
        last_refusal: refusal,
        longest_us: (answered > 0).then_some(6_200),
    }
}

#[test]
fn the_status_text() {
    let s = show(SecretKind::Xsm3, &reply(true, true, None, 3), Some(0x1234_ABCD));
    assert!(s.contains("stored:   yes, CRC-32 1234abcd"), "{s}");
    assert!(s.contains("the same as the pad's"), "{s}");
    assert!(s.contains("in use:   yes"), "{s}");
    let s = show(SecretKind::Xsm3, &reply(true, false, Some(3), 0), Some(1));
    assert!(s.contains("NOT the pad's"), "{s}");
    assert!(s.contains("plug the pad in again"), "{s}");
    assert!(s.contains("the last: mac") && s.contains("can be wrong"), "{s}");
    let s = show(SecretKind::Xsm3, &reply(false, false, None, 0), None);
    assert!(s.contains("stored:   no") && s.contains("in use:   no\n"), "{s}");
}

#[test]
fn the_crc_is_pad_configs() {
    let (text, want) = made_up();
    assert_eq!(crc(&parse(SecretKind::Xsm3, &text).unwrap()), pad_proto::crc32(&want));
}
