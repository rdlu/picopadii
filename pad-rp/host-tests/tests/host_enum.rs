//! The root port's enumeration in the order of a Switch 1 (2026-11-11;
//! `src/host_enum.rs`).
//!
//! The golden SETUP packets are the capture round, stage 1
//! (`docs/m6-rounds.md`, 2026-11-11): a Switch 1 that enumerates the S16
//! in Switch Pro mode. The descriptors are padii-identity's fixtures
//! (captures of real devices; its README names the sources).

use pad_rp_host_tests::host_enum::{ADDRESS, ENUMERATION, EnumFacts, EnumStep, FIRST_READ_LEN, hid_report};
use pad_rp_host_tests::host_record::Device;

fn fixture(name: &str) -> Vec<u8> {
    let path = format!("{}/../../crates/padii-identity/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// Hex text to bytes.
fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

/// The capture's SETUP packets after the second bus reset, up to string 0
/// (`wLength` 0xFF). The Switch gave address 3.
const SWITCH_1_SETUPS: [&str; 10] = [
    "8006000100000800",
    "8006000100001200",
    "0005030000000000",
    "8006000200000900",
    "8006000200002900",
    "8006000300008200",
    "0009010000000000",
    "8006000200002900",
    "810600220000cb00",
    "800600030000ff00",
];
/// The capture's first SETUP, before the second reset.
const SWITCH_1_FIRST: &str = "8006000100001200";

/// The device descriptor and the configuration descriptor of a fixture
/// (18 bytes, then `wTotalLength` bytes).
fn descriptors(name: &str) -> (Device, Vec<u8>) {
    let b = fixture(name);
    let device = Device::parse(&b).unwrap();
    let total = usize::from(u16::from_le_bytes([b[20], b[21]]));
    (device, b[18..18 + total].to_vec())
}

/// The SETUP packets of [`ENUMERATION`] for a configuration descriptor,
/// with the Switch's address.
fn setups(config: &[u8], address: u8) -> Vec<Vec<u8>> {
    let mut f = EnumFacts { address, ..EnumFacts::default() };
    let mut out = Vec::new();
    for step in ENUMERATION {
        if let Some(s) = step.setup(&f) {
            out.push(s.to_vec());
        }
        match step {
            EnumStep::Config9 => assert!(f.header(&config[..9])),
            EnumStep::Config => f.hid = hid_report(config),
            EnumStep::Device8
            | EnumStep::Device18
            | EnumStep::SetAddress
            | EnumStep::Languages(_)
            | EnumStep::SetConfiguration
            | EnumStep::ConfigAgain
            | EnumStep::HidReport => {}
        }
    }
    out
}

/// A genuine Pro Controller's descriptors (the S16's device side has the
/// same) give the Switch's SETUP packets, `wLength` for `wLength`.
#[test]
fn the_switch_1_order() {
    let (device, config) = descriptors("switch-pro-tmk.bin");
    assert_eq!((device.vid, device.pid), (0x057E, 0x2009));
    let want: Vec<Vec<u8>> = SWITCH_1_SETUPS.iter().map(|s| hex(s)).collect();
    assert_eq!(setups(&config, 3), want);
    assert_eq!(hex(SWITCH_1_FIRST)[6], u8::try_from(FIRST_READ_LEN).unwrap());
    assert_eq!(hid_report(&config), Some((0, 203)));
    assert_eq!(ADDRESS, 1);
}

/// What a failure ends: the device descriptor, the address, the
/// configuration and `SET_CONFIGURATION` are needed; string 0, the second
/// configuration read and the HID report descriptor are not.
#[test]
fn the_needed_steps() {
    let needed: Vec<bool> = ENUMERATION.iter().map(|s| s.needed()).collect();
    assert_eq!(needed, [true, true, true, true, true, false, true, false, false, false]);
    assert_eq!(EnumStep::Device8.tries(), 10);
    assert_eq!(EnumStep::Device18.tries(), 5);
}

/// A device with no HID interface (a wired 360 pad's vendor class): no
/// HID report descriptor read; the other steps stay.
#[test]
fn no_hid_interface() {
    let (_, config) = descriptors("xinput-s16-gp2040.bin");
    assert_eq!(hid_report(&config), None);
    let s = setups(&config, 1);
    assert_eq!(s.len(), SWITCH_1_SETUPS.len() - 1);
    assert!(s.iter().all(|s| s[..4] != [0x81, 0x06, 0x00, 0x22]));
}

/// A HID descriptor in an interface's alternate setting 1 does not count;
/// a bad length ends the walk.
#[test]
fn the_hid_walk() {
    // Configuration (9), interface 0 alt 1 with HID, interface 2 alt 0
    // with HID (report descriptor of 0x0141 bytes).
    let mut c = vec![0x09, 0x02, 0, 0, 0x02, 0x01, 0x00, 0x80, 0x32];
    c.extend([0x09, 0x04, 0x00, 0x01, 0x00, 0x03, 0x00, 0x00, 0x00]);
    c.extend([0x09, 0x21, 0x11, 0x01, 0x00, 0x01, 0x22, 0x20, 0x00]);
    c.extend([0x09, 0x04, 0x02, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00]);
    c.extend([0x09, 0x21, 0x11, 0x01, 0x00, 0x01, 0x22, 0x41, 0x01]);
    let total = u16::try_from(c.len()).unwrap().to_le_bytes();
    c[2..4].copy_from_slice(&total);
    assert_eq!(hid_report(&c), Some((2, 0x0141)));
    c[27] = 0x40;
    assert_eq!(hid_report(&c), None);
}
