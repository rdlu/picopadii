//! The XInput descriptors, compared with the capture from a GP2040-CE S16.
//!
//! The capture is the starting point, not the goal (design §5). The
//! smaller sets of the descriptor test (`docs/spike-m0.md`) must parse as
//! valid configurations. When M0 chooses a set, these tests check that
//! set and the capture stays as a reference.

use pad_identity::Descriptors;
use pad_identity::xinput::{DESCRIPTORS, DESCRIPTORS_IF0, DESCRIPTORS_IF01};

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

/// What a host learns from a configuration descriptor: for each
/// interface, `(bInterfaceSubClass, bInterfaceProtocol, iInterface, the
/// endpoint addresses)`.
#[derive(Debug, PartialEq)]
struct Parsed {
    interfaces: Vec<(u8, u8, u8, Vec<u8>)>,
}

/// Walks a configuration descriptor as a host does, and checks its
/// framing: the lengths, wTotalLength, bNumInterfaces, the interface
/// numbers in order, bNumEndpoints, and no endpoint address twice.
fn parse(config: &[u8]) -> Parsed {
    assert_eq!(config[..2], [9, 0x02]);
    assert_eq!(u16::from_le_bytes([config[2], config[3]]) as usize, config.len(), "wTotalLength");
    let mut interfaces: Vec<(u8, u8, u8, Vec<u8>)> = Vec::new();
    let mut endpoint_counts = Vec::new();
    let mut at = config[0] as usize;
    while at < config.len() {
        let (len, kind) = (config[at] as usize, config[at + 1]);
        assert!(len >= 2 && at + len <= config.len(), "descriptor at {at}");
        let d = &config[at..at + len];
        match kind {
            0x04 => {
                assert_eq!(len, 9);
                assert_eq!(d[2] as usize, interfaces.len(), "bInterfaceNumber");
                assert_eq!(d[3], 0, "bAlternateSetting");
                interfaces.push((d[6], d[7], d[8], Vec::new()));
                endpoint_counts.push(d[4] as usize);
            }
            0x05 => {
                assert_eq!(len, 7);
                interfaces.last_mut().expect("an endpoint before any interface").3.push(d[2]);
            }
            _ => assert!(!interfaces.is_empty(), "a class descriptor before any interface"),
        }
        at += len;
    }
    assert_eq!(config[4] as usize, interfaces.len(), "bNumInterfaces");
    let counts: Vec<usize> = interfaces.iter().map(|i| i.3.len()).collect();
    assert_eq!(counts, endpoint_counts, "bNumEndpoints");
    let mut addresses: Vec<u8> = interfaces.iter().flat_map(|i| i.3.iter().copied()).collect();
    let n = addresses.len();
    addresses.sort();
    addresses.dedup();
    assert_eq!(addresses.len(), n, "an endpoint address twice");
    Parsed { interfaces }
}

fn config(d: &Descriptors) -> Vec<u8> {
    let mut buf = [0u8; 256];
    let n = d.write_config(&mut buf).unwrap();
    buf[..n].to_vec()
}

/// Each iInterface leads to the interface's own string (the lookup that
/// the firmware's string handler uses), and only interfaces with a string
/// have one.
fn check_strings(d: &Descriptors, p: &Parsed) {
    for (i, parsed) in d.interfaces.iter().zip(&p.interfaces) {
        match i.string {
            Some(s) => assert_eq!(d.interface_string(parsed.2), Some(s)),
            None => assert_eq!(parsed.2, 0),
        }
    }
    let strings = d.interfaces.iter().filter(|i| i.string.is_some()).count() as u8;
    for index in [0, 1, 2, 3, 4 + strings] {
        assert_eq!(d.interface_string(index), None, "string {index}");
    }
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
