//! The control channel's vendor interface (design §8.11), as data: the
//! fifth interface of the XInput identity and the second of the HID
//! gamepad and the keyboard, and the Microsoft OS 2.0 descriptors that
//! bind WinUSB to it, and to it only.
//!
//! - **The interface:** class `0xFF`, subclass `0x70`, protocol `0x02`
//!   (the framing's major), the string `pad-proto control channel` (the
//!   passive signature a host reads in sysfs), one interrupt IN and one
//!   interrupt OUT endpoint of 64 bytes, polled each 1 ms. The values are
//!   pad-proto's (`pad_proto::usb`; its tests check that they agree). No
//!   driver matches the class codes, so xpad and usbhid keep their own
//!   interfaces and leave this one free.
//! - **Windows:** the device announces a Microsoft OS 2.0 descriptor set
//!   in its BOS (a platform capability, [`bos_platform_capability`]), so
//!   it needs `bcdUSB` 2.10. The set has a function subset for the
//!   vendor interface with the `WINUSB` compatible ID and the device
//!   interface GUID [`DEVICE_INTERFACE_GUID`]: Windows binds WinUSB to
//!   this interface and nothing else. The host reads the set with the
//!   vendor request [`MS_OS_20_VENDOR_CODE`], `wIndex` 7.
//! - **XInput only:** the device class is `0xFF` (not composite), so
//!   Windows would give the whole device to one driver. The set's
//!   device-level CCGP feature asks Windows to load its composite driver
//!   (usbccgp) all the same: each interface becomes a function of its
//!   own, xusb22 takes the gamepad by its `Class_FF&SubClass_5D&Prot_01`
//!   compatible ID, WinUSB takes the vendor interface. A hardware round
//!   must check this on Windows (docs/m2-plan.md); the fallback is the
//!   firmware's build without the vendor interface.

use crate::descriptors::{Endpoint, EndpointKind::Interrupt, Interface};

/// `bInterfaceClass` of the vendor interface.
pub const CLASS: u8 = 0xFF;
/// `bInterfaceSubClass`: no driver matches it.
pub const SUBCLASS: u8 = 0x70;
/// `bInterfaceProtocol`: the major version of the framing.
pub const PROTOCOL: u8 = 0x02;
/// The interface string, the passive signature. Never changes.
pub const STRING: &str = "pad-proto control channel";
/// The endpoints: IN 7 and OUT 7 in every identity (none of the
/// identities uses endpoint 7).
pub const EP_IN: u8 = 0x87;
pub const EP_OUT: u8 = 0x07;
pub const PACKET_LEN: u16 = 64;
pub const INTERVAL_MS: u8 = 1;

/// The vendor interface.
pub const INTERFACE: Interface = Interface {
    class: CLASS,
    subclass: SUBCLASS,
    protocol: PROTOCOL,
    string: Some(STRING),
    class_descriptors: &[],
    endpoints: &[
        Endpoint { address: EP_IN, kind: Interrupt, max_packet_size: PACKET_LEN, interval: INTERVAL_MS },
        Endpoint { address: EP_OUT, kind: Interrupt, max_packet_size: PACKET_LEN, interval: INTERVAL_MS },
    ],
};

/// `bRequest` of the MS OS 2.0 descriptor request (`wIndex` 7). Not the
/// channel's `0x70` (pad-proto's `MS_OS_20_VENDOR_CODE`).
pub const MS_OS_20_VENDOR_CODE: u8 = 0x71;
/// `wIndex` of the MS OS 2.0 descriptor request.
pub const MS_OS_20_DESCRIPTOR_INDEX: u16 = 7;

/// The device interface GUID that the MS OS 2.0 set registers for the
/// vendor interface: a Windows host finds the pad's channel by it.
pub const DEVICE_INTERFACE_GUID: &str = "{322E3D9D-9982-41F8-9303-AB4256016C2F}";

/// Windows 8.1 (`NTDDI_WINBLUE`): the first version that reads MS OS 2.0
/// descriptors.
pub const WINDOWS_VERSION: u32 = 0x0603_0000;

/// The MS OS 2.0 platform capability UUID,
/// `{D8DD60DF-4589-4CC7-9CD2-659D9E648A9F}`, in its byte order on the wire.
pub const MS_OS_20_PLATFORM_UUID: [u8; 16] =
    [0xDF, 0x60, 0xDD, 0xD8, 0x89, 0x45, 0xC7, 0x4C, 0x9C, 0xD2, 0x65, 0x9D, 0x9E, 0x64, 0x8A, 0x9F];

const NAME: &str = "DeviceInterfaceGUIDs";
/// UTF-16, with its NUL.
const NAME_LEN: usize = 2 * (NAME.len() + 1);
/// UTF-16, REG_MULTI_SZ: the GUID, its NUL, and the list's NUL.
const DATA_LEN: usize = 2 * (DEVICE_INTERFACE_GUID.len() + 2);
const REGISTRY_LEN: usize = 10 + NAME_LEN + DATA_LEN;
const COMPATIBLE_LEN: usize = 20;
const FUNCTION_LEN: usize = 8 + COMPATIBLE_LEN + REGISTRY_LEN;
const CONFIGURATION_LEN: usize = 8 + FUNCTION_LEN;
const CCGP_LEN: usize = 4;

/// The set's length without and with the CCGP feature.
pub const SET_LEN: usize = 10 + CONFIGURATION_LEN;
pub const SET_LEN_CCGP: usize = SET_LEN + CCGP_LEN;

/// The MS OS 2.0 descriptor set (Microsoft OS 2.0 Descriptors
/// Specification, July 2018): the set header; with `ccgp`, the CCGP
/// device feature; one configuration subset (configuration index 0) with
/// one function subset for `first_interface` (the vendor interface): the
/// `WINUSB` compatible ID and the `DeviceInterfaceGUIDs` registry
/// property. `N` is [`SET_LEN`] or [`SET_LEN_CCGP`].
pub const fn ms_os_20_set<const N: usize>(first_interface: u8, ccgp: bool) -> [u8; N] {
    assert!(N == if ccgp { SET_LEN_CCGP } else { SET_LEN });
    let mut b = [0u8; N];
    let mut at = 0;
    // Set header: wLength 10, MS_OS_20_SET_HEADER_DESCRIPTOR (0).
    at = put16(&mut b, at, 10);
    at = put16(&mut b, at, 0x00);
    at = put32(&mut b, at, WINDOWS_VERSION);
    at = put16(&mut b, at, N as u16);
    if ccgp {
        // MS_OS_20_FEATURE_CCGP_DEVICE (6).
        at = put16(&mut b, at, CCGP_LEN as u16);
        at = put16(&mut b, at, 0x06);
    }
    // Configuration subset header (1): configuration 0.
    at = put16(&mut b, at, 8);
    at = put16(&mut b, at, 0x01);
    b[at] = 0;
    b[at + 1] = 0;
    at += 2;
    at = put16(&mut b, at, CONFIGURATION_LEN as u16);
    // Function subset header (2).
    at = put16(&mut b, at, 8);
    at = put16(&mut b, at, 0x02);
    b[at] = first_interface;
    b[at + 1] = 0;
    at += 2;
    at = put16(&mut b, at, FUNCTION_LEN as u16);
    // Compatible ID (3): "WINUSB", no sub-compatible ID.
    at = put16(&mut b, at, COMPATIBLE_LEN as u16);
    at = put16(&mut b, at, 0x03);
    let id = b"WINUSB";
    let mut i = 0;
    while i < 16 {
        b[at + i] = if i < id.len() { id[i] } else { 0 };
        i += 1;
    }
    at += 16;
    // Registry property (4): REG_MULTI_SZ (7) DeviceInterfaceGUIDs.
    at = put16(&mut b, at, REGISTRY_LEN as u16);
    at = put16(&mut b, at, 0x04);
    at = put16(&mut b, at, 0x07);
    at = put16(&mut b, at, NAME_LEN as u16);
    at = put_utf16(&mut b, at, NAME.as_bytes(), 1);
    at = put16(&mut b, at, DATA_LEN as u16);
    at = put_utf16(&mut b, at, DEVICE_INTERFACE_GUID.as_bytes(), 2);
    assert!(at == N);
    b
}

const fn put16(b: &mut [u8], at: usize, v: u16) -> usize {
    let [lo, hi] = v.to_le_bytes();
    b[at] = lo;
    b[at + 1] = hi;
    at + 2
}

const fn put32(b: &mut [u8], at: usize, v: u32) -> usize {
    let x = v.to_le_bytes();
    b[at] = x[0];
    b[at + 1] = x[1];
    b[at + 2] = x[2];
    b[at + 3] = x[3];
    at + 4
}

/// ASCII as UTF-16LE, then `nuls` NUL characters.
const fn put_utf16(b: &mut [u8], mut at: usize, ascii: &[u8], nuls: usize) -> usize {
    let mut i = 0;
    while i < ascii.len() {
        b[at] = ascii[i];
        b[at + 1] = 0;
        at += 2;
        i += 1;
    }
    let mut n = 0;
    while n < nuls {
        b[at] = 0;
        b[at + 1] = 0;
        at += 2;
        n += 1;
    }
    at
}

/// The body of the BOS platform capability that points at a set of
/// `set_len` bytes: the bytes after `bLength`, `bDescriptorType` (0x10)
/// and `bDevCapabilityType` (5, platform), as a USB stack takes them.
pub const fn bos_platform_capability(set_len: usize) -> [u8; 25] {
    let mut b = [0u8; 25];
    // bReserved, then the UUID.
    let mut i = 0;
    while i < 16 {
        b[1 + i] = MS_OS_20_PLATFORM_UUID[i];
        i += 1;
    }
    put32(&mut b, 17, WINDOWS_VERSION);
    put16(&mut b, 21, set_len as u16);
    b[23] = MS_OS_20_VENDOR_CODE;
    // bAltEnumCode: no alternate enumeration.
    b[24] = 0;
    b
}

/// `bDevCapabilityType` of a platform capability.
pub const CAPABILITY_PLATFORM: u8 = 0x05;
