//! The key file parser (`padii_client::secret`), with a made-up key file.
//! No real key byte is in this file.

use padii_client::secret::{KeyFileError, crc, field_names, parse};
use padii_proto::secret::{SecretKind, XSM3_LEN, XSM3_PARTS};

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
        let e = parse(SecretKind::Xsm3, &bad).unwrap_err().to_string();
        assert!(e.contains(want), "{e:?}, want {want:?}");
        // No run of 4 hex digits: no key byte in a message.
        for word in e.split(|c: char| !c.is_ascii_hexdigit()) {
            assert!(word.len() < 4, "{e:?} quotes {word:?}");
        }
    }
}

#[test]
fn the_crc_is_pad_configs() {
    let (text, want) = made_up();
    assert_eq!(crc(&parse(SecretKind::Xsm3, &text).unwrap()), padii_proto::crc32(&want));
}

/// The error kinds, for a tool that words its own text.
#[test]
fn the_error_kinds() {
    let (text, _) = made_up();
    let e = |t: &str| parse(SecretKind::Xsm3, t).unwrap_err();
    assert_eq!(e(&format!("{text}abcdef\n")), KeyFileError::BadLine { line: 9 });
    assert_eq!(e(&format!("{text}k_1f 00\n")), KeyFileError::UnknownField { line: 9 });
    let k_1e = text.lines().find(|l| l.starts_with("k_1e")).unwrap();
    assert_eq!(e(&format!("{text}{k_1e}\n")), KeyFileError::FieldAgain { line: 9, field: "k_1e" });
    assert_eq!(e("# only a comment\n"), KeyFileError::MissingFields { fields: field_names(SecretKind::Xsm3) });
    assert!(matches!(e(&text.replace("k_1d ", "k_1d zz")), KeyFileError::NotHex { field: "k_1d", .. }));
    assert_eq!(field_names(SecretKind::Xsm3), XSM3_PARTS.iter().map(|(p, _)| *p).collect::<Vec<_>>());
}
