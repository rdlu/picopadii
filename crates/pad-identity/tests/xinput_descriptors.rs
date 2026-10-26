//! The XInput descriptors, compared with the capture from a GP2040-CE S16.
//!
//! The capture is the starting point, not the goal (design §5). The
//! smaller sets of the descriptor test (`docs/spike-m0.md`) must parse as
//! valid configurations. The capture stays the reference of the real
//! device: `DESCRIPTORS_NO_CHANNEL` is it byte for byte. The firmware's
//! set with the control channel's fifth interface is checked in
//! `tests/channel.rs`.

mod common;

use common::{check_strings, config, parse};
use pad_identity::xinput::{DESCRIPTORS_IF0, DESCRIPTORS_IF01, DESCRIPTORS_NO_CHANNEL as DESCRIPTORS};

const CAPTURE: &[u8] = include_bytes!("fixtures/xinput-s16-gp2040.bin");

#[test]
fn device_descriptor_matches_the_capture() {
    assert_eq!(DESCRIPTORS.device_descriptor(), CAPTURE[..18]);
}

#[test]
fn config_descriptor_matches_the_capture() {
    let mut buf = [0u8; 256];
    let n = DESCRIPTORS.write_config(&mut buf).unwrap();
    assert_eq!(buf[..n], CAPTURE[18..], "\nours:    {:02x?}\ncapture: {:02x?}", &buf[..n], &CAPTURE[18..]);
}

#[test]
fn the_capture_parses_with_four_interfaces() {
    let p = parse(&CAPTURE[18..]);
    assert_eq!(p.interfaces.len(), 4);
    assert_eq!(p, parse(&config(&DESCRIPTORS)));
    check_strings(&DESCRIPTORS, &p);
}

#[test]
fn interface_0_alone_is_a_valid_configuration() {
    let c = config(&DESCRIPTORS_IF0);
    let p = parse(&c);
    assert_eq!(p.interfaces, [(0x5D, 0x01, 0, vec![0x81, 0x02])]);
    check_strings(&DESCRIPTORS_IF0, &p);
    // After the header, the same bytes as the capture up to the end of
    // interface 0.
    let full = config(&DESCRIPTORS);
    assert_eq!(c[5..], full[5..c.len()]);
}

#[test]
fn interface_0_and_security_is_a_valid_configuration() {
    let c = config(&DESCRIPTORS_IF01);
    let p = parse(&c);
    assert_eq!(p.interfaces, [(0x5D, 0x01, 0, vec![0x81, 0x02]), (0xFD, 0x13, 4, vec![])]);
    check_strings(&DESCRIPTORS_IF01, &p);
    // The security interface is the capture's last 15 bytes, renumbered
    // from 3 to 1.
    let full = config(&DESCRIPTORS);
    let (ours, theirs) = (&c[c.len() - 15..], &full[full.len() - 15..]);
    assert_eq!((ours[2], theirs[2]), (1, 3));
    assert_eq!(ours[3..], theirs[3..]);
}

#[test]
fn the_variants_share_the_device_descriptor() {
    let device = DESCRIPTORS.device_descriptor();
    assert_eq!(DESCRIPTORS_IF0.device_descriptor(), device);
    assert_eq!(DESCRIPTORS_IF01.device_descriptor(), device);
}

/// The firmware builds each string descriptor in its EP0 control buffer
/// (256 bytes in pad-rp), and embassy-usb panics when it does not fit. The
/// security string is 178 bytes: a 64-byte buffer hung the M0 spike after
/// SET_CONFIGURATION (2026-10-25).
#[test]
fn every_string_descriptor_fits_the_control_buffer() {
    const PAD_RP_CONTROL_BUF: usize = 256;
    let d = &DESCRIPTORS.device;
    let interface_strings = (4..=255).map_while(|i| DESCRIPTORS.interface_string(i));
    let strings = [d.manufacturer, d.product, d.serial].into_iter().chain(interface_strings);
    let longest = strings.map(|s| 2 + 2 * s.encode_utf16().count()).max().unwrap();
    assert_eq!(longest, 178);
    // embassy-usb needs one byte more than the descriptor (`pos + 2 < len`).
    assert!(longest < PAD_RP_CONTROL_BUF);
}
