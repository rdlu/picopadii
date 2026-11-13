//! `padctl capture get` (2026-11-11): the text of a capture log. Both
//! fixtures are by hand: `capture.bin` from the format table of
//! padii-proto's `capture.rs`, `capture.txt` the lines that the table says.

use padctl::capture::text;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

#[test]
fn a_capture_reads_as_its_lines() {
    let want = String::from_utf8(fixture("capture.txt")).unwrap();
    assert_eq!(text(&fixture("capture.bin")).unwrap(), want);
}

/// A log of the xsm3 build (header byte 6, bit 0) has the warning
/// line after the first header line; the rest is the same.
#[test]
fn an_xsm3_capture_has_the_warning() {
    use padii_proto::capture::{HEAD_LEN, HEADER_LEN, crc_start};
    let mut bytes = fixture("capture.bin");
    assert!(!padctl::capture::is_xsm3(&bytes));
    bytes[6] = 0x01;
    let mut head = [0u8; HEAD_LEN];
    head.copy_from_slice(&bytes[..HEAD_LEN]);
    let mut c = crc_start(&head);
    c.update(&bytes[HEADER_LEN..]);
    bytes[HEAD_LEN..HEADER_LEN].copy_from_slice(&c.finish().to_le_bytes());
    assert!(padctl::capture::is_xsm3(&bytes));
    let want = String::from_utf8(fixture("capture.txt")).unwrap();
    let (first, rest) = want.split_once('\n').unwrap();
    let want = format!("{first}\n# warning: made with the xsm3 build: keep it private\n{rest}");
    assert_eq!(text(&bytes).unwrap(), want);
}

#[test]
fn a_bad_capture_is_an_error() {
    let mut bytes = fixture("capture.bin");
    let last = bytes.len() - 1;
    bytes[last] ^= 0x01;
    assert_eq!(text(&bytes).unwrap_err(), "the capture fails its CRC-32");
    assert_eq!(text(&[0xFF; 64]).unwrap_err(), "not a capture (no USBL magic)");
}
