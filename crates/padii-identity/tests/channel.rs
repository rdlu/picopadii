//! The control channel's vendor interface in the PC identities (M2 part
//! C, design §8.11): the second interface of the HID gamepad and the
//! keyboard, their BOS and MS OS 2.0 descriptors. The XInput identity has
//! none (Windows, Code 10 with it: `src/channel.rs`).
//!
//! The capture of the real device stays the reference
//! (`xinput-s16-gp2040.bin`, `tests/xinput_descriptors.rs`); the
//! firmware's sets are new expected fixtures, `<identity>-channel.bin`
//! (the device descriptor and the configuration, as sysfs shows them),
//! `-bos.bin` and `-msos20.bin`. A deliberate change rewrites them with
//! `PAD_IDENTITY_BLESS=1 cargo test -p padii-identity --test channel`.

mod common;

use common::{check_strings, config, parse};
use padii_identity::{Descriptors, channel, hid_gamepad, hori, keyboard, learn, xinput, xinput_plus};
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn check_fixture(name: &str, bytes: &[u8]) {
    let path = fixture(name);
    if std::env::var_os("PAD_IDENTITY_BLESS").is_some() {
        std::fs::write(&path, bytes).unwrap();
    }
    let want = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(bytes, &want[..], "{name}: the descriptors changed");
}

fn sysfs(d: &Descriptors) -> Vec<u8> {
    let mut v = d.device_descriptor().to_vec();
    v.extend_from_slice(&config(d));
    v
}

fn bos(d: &Descriptors) -> Vec<u8> {
    let mut buf = [0u8; 64];
    let n = d.write_bos(&mut buf).unwrap();
    buf[..n].to_vec()
}

const CAPTURE: &[u8] = include_bytes!("fixtures/xinput-s16-gp2040.bin");

/// The identities with the vendor interface (HID, keyboard), its index, and the
/// fixtures' name.
fn with_channel() -> [(&'static str, Descriptors, Descriptors, usize); 2] {
    [
        ("hid", hid_gamepad::DESCRIPTORS, hid_gamepad::DESCRIPTORS_NO_CHANNEL, 1),
        ("keyboard", keyboard::DESCRIPTORS, keyboard::DESCRIPTORS_NO_CHANNEL, 1),
    ]
}

#[test]
fn the_expected_fixtures() {
    for (name, d, _, _) in with_channel() {
        check_fixture(&format!("{name}-channel.bin"), &sysfs(&d));
        check_fixture(&format!("{name}-channel-bos.bin"), &bos(&d));
        check_fixture(&format!("{name}-channel-msos20.bin"), d.ms_os_20.unwrap());
    }
}

#[test]
fn the_vendor_interface_is_added_after_the_identitys_own() {
    for (name, d, alone, at) in with_channel() {
        let p = parse(&config(&d));
        check_strings(&d, &p);
        assert_eq!(d.channel_interface(), Some(at), "{name}");
        assert_eq!(alone.channel_interface(), None, "{name}");
        assert_eq!(p.interfaces.len(), at + 1, "{name}: the last interface");
        assert_eq!(p.classes[at], channel::CLASS);
        let (sub, proto, string, eps) = &p.interfaces[at];
        assert_eq!((*sub, *proto, eps.as_slice()), (0x70, 0x02, &[0x87, 0x07][..]), "{name}");
        assert_eq!(d.interface_string(*string), Some("pad-proto control channel"), "{name}");
        // The identity's own interfaces: the same bytes as without it,
        // after the configuration header.
        let (with, without) = (config(&d), config(&alone));
        assert_eq!(with[9..without.len()], without[9..], "{name}");
        assert_eq!((with[4], without[4]), (at as u8 + 1, at as u8), "{name}: bNumInterfaces");
        // The vendor interface: 9 + 7 + 7 bytes, two 64-byte interrupt
        // endpoints polled each 1 ms.
        let tail = &with[without.len()..];
        assert_eq!(tail.len(), 23);
        assert_eq!(tail[..9], [9, 0x04, at as u8, 0, 2, 0xFF, 0x70, 0x02, *string]);
        assert_eq!(tail[9..], [7, 0x05, 0x87, 0x03, 64, 0, 1, 7, 0x05, 0x07, 0x03, 64, 0, 1]);
        // The device: bcdUSB 2.10 (the BOS), the rest unchanged.
        let (dev, old) = (d.device_descriptor(), alone.device_descriptor());
        assert_eq!(dev[2..4], [0x10, 0x02], "{name}");
        assert_eq!(old[2..4], [0x00, 0x02], "{name}");
        assert_eq!((&dev[..2], &dev[4..]), (&old[..2], &old[4..]), "{name}");
    }
}

/// XInput: the capture's four interfaces, byte for byte, and no BOS
/// capability but the USB 2.0 extension (bcdUSB 2.00: a host does not
/// ask for it). The channel is on EP0 only.
#[test]
fn the_xinput_set_is_the_capture_without_a_vendor_interface() {
    let d = xinput::DESCRIPTORS;
    assert_eq!(sysfs(&d), CAPTURE);
    assert_eq!(d.channel_interface(), None);
    assert_eq!(d.ms_os_20, None);
    assert_eq!(parse(&config(&d)).interfaces.len(), 4);
    assert_eq!(bos(&d), [5, 0x0F, 12, 0, 1, 7, 0x10, 0x02, 0, 0, 0, 0]);
}

#[test]
fn the_console_and_learn_identities_have_no_channel() {
    for d in [hori::DESCRIPTORS, learn::DESCRIPTORS] {
        assert_eq!(d.channel_interface(), None);
        assert_eq!(d.ms_os_20, None);
        assert_eq!(d.device.usb_version, 0x0200);
        // The BOS embassy-usb serves: the USB 2.0 extension only (a host
        // does not ask for it below bcdUSB 2.01).
        assert_eq!(bos(&d), [5, 0x0F, 12, 0, 1, 7, 0x10, 0x02, 0, 0, 0, 0]);
    }
}

/// Walks a BOS descriptor (USB 3.2 §9.6.2): the header's total length and
/// count, each capability's `(type, body after the 3-byte header)`.
fn parse_bos(b: &[u8]) -> Vec<(u8, Vec<u8>)> {
    assert_eq!(b[..2], [5, 0x0F]);
    assert_eq!(u16::from_le_bytes([b[2], b[3]]) as usize, b.len(), "wTotalLength");
    let mut caps = Vec::new();
    let mut at = 5;
    while at < b.len() {
        let len = b[at] as usize;
        assert_eq!(b[at + 1], 0x10, "a device capability");
        caps.push((b[at + 2], b[at + 3..at + len].to_vec()));
        at += len;
    }
    assert_eq!(at, b.len());
    assert_eq!(b[4] as usize, caps.len(), "bNumDeviceCaps");
    caps
}

/// A registry property: its name and its strings.
type Property = (String, Vec<String>);

/// What a Windows host reads from an MS OS 2.0 set (Microsoft OS 2.0
/// Descriptors Specification, tables 10–16), written from the spec.
#[derive(Debug, Default, PartialEq)]
struct MsOs {
    windows: u32,
    ccgp: bool,
    /// (first interface, compatible ID, registry properties (name, data)).
    functions: Vec<(u8, String, Vec<Property>)>,
}

fn utf16(b: &[u8]) -> String {
    let units: Vec<u16> = b.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16(&units).unwrap()
}

fn parse_msos(b: &[u8]) -> MsOs {
    let u16_at = |at: usize| u16::from_le_bytes([b[at], b[at + 1]]) as usize;
    assert_eq!((u16_at(0), u16_at(2)), (10, 0), "the set header");
    assert_eq!(u16_at(8), b.len(), "the set's wTotalLength");
    let mut out = MsOs { windows: u32::from_le_bytes([b[4], b[5], b[6], b[7]]), ..MsOs::default() };
    let mut at = 10;
    let mut config_end = 0;
    let mut function_end = 0;
    while at < b.len() {
        let (len, kind) = (u16_at(at), u16_at(at + 2));
        match kind {
            // Configuration subset: its total covers the functions.
            1 => {
                assert_eq!((len, b[at + 4]), (8, 0), "configuration index 0");
                config_end = at + u16_at(at + 6);
                at += len;
                continue;
            }
            2 => {
                assert_eq!(len, 8);
                function_end = at + u16_at(at + 6);
                out.functions.push((b[at + 4], String::new(), Vec::new()));
            }
            3 => {
                assert_eq!(len, 20);
                let id: Vec<u8> = b[at + 4..at + 12].iter().copied().take_while(|c| *c != 0).collect();
                assert!(b[at + 12..at + 20].iter().all(|c| *c == 0), "no sub-compatible ID");
                out.functions.last_mut().unwrap().1 = String::from_utf8(id).unwrap();
            }
            4 => {
                assert_eq!(u16_at(at + 4), 7, "REG_MULTI_SZ");
                let name_len = u16_at(at + 6);
                let name = utf16(&b[at + 8..at + 8 + name_len]);
                let data_at = at + 8 + name_len;
                let data_len = u16_at(data_at);
                assert_eq!(10 + name_len + data_len, len);
                let data = utf16(&b[data_at + 2..data_at + 2 + data_len]);
                assert!(data.ends_with("\0\0"), "a multi-string ends with two NULs");
                let strings = data.trim_end_matches('\0').split('\0').map(String::from).collect();
                out.functions.last_mut().unwrap().2.push((name.trim_end_matches('\0').into(), strings));
            }
            6 => {
                assert_eq!(len, 4);
                assert!(out.functions.is_empty() && config_end == 0, "CCGP is a device-level feature");
                out.ccgp = true;
            }
            other => panic!("descriptor type {other} at {at}"),
        }
        at += len;
    }
    assert_eq!(config_end, b.len(), "the configuration subset's length");
    assert_eq!(function_end, b.len(), "the function subset's length");
    out
}

#[test]
fn ms_os_20_binds_winusb_to_the_vendor_interface_only() {
    for (name, d, _, at) in with_channel() {
        let set = d.ms_os_20.unwrap();
        let ms = parse_msos(set);
        let guids = vec![("DeviceInterfaceGUIDs".to_string(), vec![channel::DEVICE_INTERFACE_GUID.to_string()])];
        assert_eq!(
            ms,
            MsOs {
                windows: 0x0603_0000,
                // No CCGP feature: both are composite devices (class 0).
                ccgp: false,
                functions: vec![(at as u8, "WINUSB".into(), guids)],
            },
            "{name}"
        );
        // The BOS points at the set: its length and the vendor code 0x71.
        let caps = parse_bos(&bos(&d));
        assert_eq!(caps.len(), 2, "{name}");
        assert_eq!(caps[0], (0x02, vec![0, 0, 0, 0]), "{name}: USB 2.0 extension");
        let (kind, body) = &caps[1];
        assert_eq!(*kind, 0x05, "{name}: platform");
        assert_eq!(body[0], 0);
        assert_eq!(body[1..17], channel::MS_OS_20_PLATFORM_UUID);
        assert_eq!(u32::from_le_bytes(body[17..21].try_into().unwrap()), 0x0603_0000);
        assert_eq!(u16::from_le_bytes([body[21], body[22]]) as usize, set.len(), "{name}");
        assert_eq!((body[23], body[24]), (0x71, 0), "{name}: vendor code, no alternate enumeration");
    }
    // The UUID {D8DD60DF-4589-4CC7-9CD2-659D9E648A9F} in its wire order.
    let u = channel::MS_OS_20_PLATFORM_UUID;
    assert_eq!(u32::from_le_bytes(u[..4].try_into().unwrap()), 0xD8DD_60DF);
    assert_eq!(u16::from_le_bytes([u[4], u[5]]), 0x4589);
    assert_eq!(u16::from_le_bytes([u[6], u[7]]), 0x4CC7);
    assert_eq!(u[8..], [0x9C, 0xD2, 0x65, 0x9D, 0x9E, 0x64, 0x8A, 0x9F]);
}

/// The firmware builds each string in its 256-byte EP0 buffer, and every
/// reply must fit it (the M0 EP0 hang): the channel's string, the MS OS
/// 2.0 set and the BOS too.
#[test]
fn everything_fits_the_control_buffer() {
    const PAD_RP_CONTROL_BUF: usize = 256;
    assert!(2 + 2 * channel::STRING.len() < PAD_RP_CONTROL_BUF);
    for (name, d, _, _) in with_channel() {
        assert!(d.ms_os_20.unwrap().len() <= PAD_RP_CONTROL_BUF, "{name}");
        assert!(bos(&d).len() <= 64, "{name}: pad-rp's BOS buffer");
        assert!(config(&d).len() <= 256, "{name}: pad-rp's configuration buffer");
    }
}

/// XInput++ (M4 part C): a composite device (class 0) of our own ID with
/// the capture's gamepad interface as interface 0, byte for byte, and the
/// vendor interface as interface 1. The MS OS 2.0 set gives interface 0
/// the `XUSB10` compatible ID (xusb22) and interface 1 WinUSB.
#[test]
fn the_xinput_plus_set() {
    let d = xinput_plus::DESCRIPTORS;
    check_fixture("xinput-plus-channel.bin", &sysfs(&d));
    check_fixture("xinput-plus-channel-bos.bin", &bos(&d));
    check_fixture("xinput-plus-channel-msos20.bin", d.ms_os_20.unwrap());

    let dev = d.device_descriptor();
    // bcdUSB 2.10, class 0/0/0, 1209:0005, no serial.
    assert_eq!(dev[2..8], [0x10, 0x02, 0, 0, 0, 64]);
    assert_eq!(dev[8..12], [0x09, 0x12, 0x05, 0x00]);
    assert_eq!(dev[16], 0, "no serial: the vendor interface is the signature");

    let cfg = config(&d);
    let p = parse(&cfg);
    check_strings(&d, &p);
    assert_eq!(p.interfaces.len(), 2);
    assert_eq!(d.channel_interface(), Some(1));
    // The gamepad interface: 9 + 17 + 7 + 7 bytes after the configuration
    // header, the same as in the capture.
    let gamepad = 9 + 17 + 7 + 7;
    let capture_config = &CAPTURE[18..];
    assert_eq!(cfg[9..9 + gamepad], capture_config[9..9 + gamepad]);
    // The vendor interface, as in HID mode.
    let tail = &cfg[9 + gamepad..];
    assert_eq!(tail[..9], [9, 0x04, 1, 0, 2, 0xFF, 0x70, 0x02, p.interfaces[1].2]);
    assert_eq!(tail[9..], [7, 0x05, 0x87, 0x03, 64, 0, 1, 7, 0x05, 0x07, 0x03, 64, 0, 1]);
    // The configuration: the power and the remote wakeup of the capture.
    assert_eq!((cfg[4], cfg[7], cfg[8]), (2, capture_config[7], capture_config[8]));

    let guids = vec![("DeviceInterfaceGUIDs".to_string(), vec![channel::DEVICE_INTERFACE_GUID.to_string()])];
    assert_eq!(
        parse_msos(d.ms_os_20.unwrap()),
        MsOs {
            windows: 0x0603_0000,
            ccgp: false,
            functions: vec![(0, "XUSB10".into(), vec![]), (1, "WINUSB".into(), guids)],
        }
    );
    let caps = parse_bos(&bos(&d));
    assert_eq!(caps.len(), 2);
    let body = &caps[1].1;
    assert_eq!(u16::from_le_bytes([body[21], body[22]]) as usize, d.ms_os_20.unwrap().len());
    assert_eq!((body[23], body[24]), (0x71, 0));
    assert!(d.ms_os_20.unwrap().len() <= 256);
    assert!(bos(&d).len() <= 64, "pad-rp's BOS buffer");
    assert!(cfg.len() <= 256, "pad-rp's configuration buffer");
}

/// The config identity (M4 part C, host side): one vendor interface with
/// two bulk endpoints, `1209:0004`, the MS OS 2.0 set at the device level
/// and the WebUSB platform capability. The expected bytes come from the
/// specs: USB 2.0 §9.6 (the descriptors), the Microsoft OS 2.0
/// Descriptors Specification (a device with one function: the features
/// follow the set header), the WebUSB API spec ("WebUSB Platform
/// Capability Descriptor").
#[test]
fn the_config_identity() {
    let d = padii_identity::config::DESCRIPTORS;
    check_fixture("config.bin", &sysfs(&d));
    check_fixture("config-bos.bin", &bos(&d));
    check_fixture("config-msos20.bin", d.ms_os_20.unwrap());

    let dev = d.device_descriptor();
    assert_eq!(dev[2..8], [0x10, 0x02, 0, 0, 0, 64], "bcdUSB 2.10, class at the interface");
    assert_eq!(dev[8..12], [0x09, 0x12, 0x04, 0x00], "1209:0004 (design §8.6)");
    assert_eq!(dev[16], 0, "no serial");

    let cfg = config(&d);
    let p = parse(&cfg);
    check_strings(&d, &p);
    assert_eq!(d.channel_interface(), None, "not the vendor interface of §8.11");
    assert_eq!(cfg.len(), 9 + 9 + 7 + 7);
    assert_eq!(cfg[9..18], [9, 0x04, 0, 0, 2, 0xFF, 0x71, 0x02, 4]);
    assert_eq!(d.interface_string(4), Some("pad-proto config channel"));
    // Bulk (2), 64 bytes, bInterval 0 (USB 2.0 §9.6.6: ignored for bulk
    // at full speed).
    assert_eq!(cfg[18..], [7, 0x05, 0x81, 0x02, 64, 0, 0, 7, 0x05, 0x01, 0x02, 64, 0, 0]);

    // The MS OS 2.0 set: the header, then WINUSB and the GUID for the
    // whole device (no configuration or function subset).
    let set = d.ms_os_20.unwrap();
    let u16_at = |at: usize| u16::from_le_bytes([set[at], set[at + 1]]) as usize;
    assert_eq!((u16_at(0), u16_at(2)), (10, 0));
    assert_eq!(u32::from_le_bytes(set[4..8].try_into().unwrap()), 0x0603_0000);
    assert_eq!(u16_at(8), set.len());
    assert_eq!((u16_at(10), u16_at(12)), (20, 3), "the compatible ID");
    assert_eq!(set[14..22], *b"WINUSB\0\0");
    assert!(set[22..30].iter().all(|b| *b == 0), "no sub-compatible ID");
    assert_eq!((u16_at(30), u16_at(32), u16_at(34)), (set.len() - 30, 4, 7), "the registry property");
    let name_len = u16_at(36);
    assert_eq!(utf16(&set[38..38 + name_len]), "DeviceInterfaceGUIDs\0");
    let data_at = 38 + name_len;
    assert_eq!(u16_at(data_at) + data_at + 2, set.len());
    assert_eq!(utf16(&set[data_at + 2..]), format!("{}\0\0", channel::DEVICE_INTERFACE_GUID));

    // The BOS: the USB 2.0 extension, the MS OS 2.0 capability, then
    // WebUSB.
    let caps = parse_bos(&bos(&d));
    assert_eq!(caps.len(), 3);
    assert_eq!(caps[1].1[1..17], channel::MS_OS_20_PLATFORM_UUID);
    assert_eq!(u16::from_le_bytes([caps[1].1[21], caps[1].1[22]]) as usize, set.len());
    let (kind, web) = &caps[2];
    assert_eq!(*kind, 0x05, "platform");
    assert_eq!(web.len() + 3, 24, "bLength 24");
    assert_eq!(web[0], 0, "bReserved");
    // {3408B638-09A9-47A0-8BFD-A0768815B665} in its wire order.
    let u = &web[1..17];
    assert_eq!(u32::from_le_bytes(u[..4].try_into().unwrap()), 0x3408_B638);
    assert_eq!(u16::from_le_bytes([u[4], u[5]]), 0x09A9);
    assert_eq!(u16::from_le_bytes([u[6], u[7]]), 0x47A0);
    assert_eq!(u[8..], [0x8B, 0xFD, 0xA0, 0x76, 0x88, 0x15, 0xB6, 0x65]);
    assert_eq!(web[17..], [0x00, 0x01, 0x72, 0], "bcdVersion 1.00, vendor code 0x72, no landing page");
    assert!(bos(&d).len() <= 64, "pad-rp's BOS buffer");
}
