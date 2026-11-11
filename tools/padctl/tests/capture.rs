//! `padctl capture get` (2026-11-11): the text of a capture log. Both
//! fixtures are by hand: `capture.bin` from the format table of
//! pad-proto's `capture.rs`, `capture.txt` the lines that the table says.

use padctl::capture::text;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

#[test]
fn a_capture_reads_as_its_lines() {
    let want = String::from_utf8(fixture("capture.txt")).unwrap();
    assert_eq!(text(&fixture("capture.bin")).unwrap(), want);
}

#[test]
fn a_bad_capture_is_an_error() {
    let mut bytes = fixture("capture.bin");
    let last = bytes.len() - 1;
    bytes[last] ^= 0x01;
    assert_eq!(text(&bytes).unwrap_err(), "the capture fails its CRC-32");
    assert_eq!(text(&[0xFF; 64]).unwrap_err(), "not a capture (no USBL magic)");
}
