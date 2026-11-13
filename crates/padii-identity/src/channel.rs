//! The control channel's vendor interface (design §8.11), as data: the
//! second interface of the HID gamepad and the keyboard, and the
//! Microsoft OS 2.0 descriptors that bind WinUSB to it, and to it only.
//!
//! - **The interface:** class `0xFF`, subclass `0x70`, protocol `0x02`
//!   (the framing's major), the string `pad-proto control channel` (the
//!   passive signature a host reads in sysfs), one interrupt IN and one
//!   interrupt OUT endpoint of 64 bytes, polled each 1 ms. The values are
//!   padii-proto's (`padii_proto::usb`; its tests check that they agree). No
//!   driver matches the class codes, so xpad and usbhid keep their own
//!   interfaces and leave this one free.
//! - **Windows:** the device announces a Microsoft OS 2.0 descriptor set
//!   in its BOS (a platform capability, [`bos_platform_capability`]), so
//!   it needs `bcdUSB` 2.10. The set has a function subset for the
//!   vendor interface with the `WINUSB` compatible ID and the device
//!   interface GUID [`DEVICE_INTERFACE_GUID`]: Windows binds WinUSB to
//!   this interface and nothing else. The host reads the set with the
//!   vendor request [`MS_OS_20_VENDOR_CODE`], `wIndex` 7.
//! - **Not in XInput:** the XInput identity (045e:028e, device class
//!   `0xFF`) had the vendor interface as a fifth one, with the set's
//!   device-level CCGP feature to ask Windows for its composite driver.
//!   Windows refused it (2026-10-27): xusb22 matches 045e:028e itself,
//!   took the whole device despite CCGP, and failed with Code 10. So the
//!   XInput identity has the four interfaces of a real 360 pad only, and
//!   the channel answers there on EP0, as in the console identity. The
//!   CCGP feature is gone.
//! - **XInput++** (`crate::xinput_plus`, M4) is a composite device (class
//!   0) with its own IDs: the gamepad interface, then the vendor
//!   interface. Its set has two function subsets: the `XUSB10`
//!   compatible ID for the gamepad ([`ms_os_20_set_xusb`]), and the
//!   vendor interface's.

use crate::descriptors::{Endpoint, EndpointKind::Interrupt, Interface};

/// `bInterfaceClass` of the vendor interface.
pub const CLASS: u8 = 0xFF;
/// `bInterfaceSubClass`: no driver matches it.
pub const SUBCLASS: u8 = 0x70;
/// `bInterfaceProtocol`: the major version of the framing.
pub const PROTOCOL: u8 = 0x02;
/// The interface string, the passive signature. Never changes: it keeps
/// the old crate name `pad-proto` (the crates are `padii-*` since
/// 2026-11-13).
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
/// channel's `0x70` (padii-proto's `MS_OS_20_VENDOR_CODE`).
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

/// The set's length.
pub const SET_LEN: usize = 10 + CONFIGURATION_LEN;

/// The MS OS 2.0 descriptor set (Microsoft OS 2.0 Descriptors
/// Specification, July 2018): the set header; one configuration subset
/// (configuration index 0) with one function subset for
/// `first_interface` (the vendor interface): the `WINUSB` compatible ID
/// and the `DeviceInterfaceGUIDs` registry property.
pub const fn ms_os_20_set(first_interface: u8) -> [u8; SET_LEN] {
    let mut b = [0u8; SET_LEN];
    let at = put_headers(&mut b, SET_LEN, CONFIGURATION_LEN);
    let at = put_winusb_function(&mut b, at, first_interface);
    assert!(at == SET_LEN);
    b
}

/// The compatible ID of the Xbox 360 pad's function, `XUSB10`, for the
/// gamepad interface of XInput++ (`crate::xinput_plus`).
///
/// **From community notes only, not from a Microsoft spec:** a wired Xbox
/// 360 pad gives this compatible ID in its MS OS 1.0 descriptor, and the
/// INF of xusb22 matches `USB\MS_COMP_XUSB10`. The `USB\MS_COMP_` form of
/// a compatible ID is Microsoft's (the Extended Compat ID OS Feature
/// Descriptor Specification). Only a Windows round confirms that xusb22
/// binds the function by it.
pub const XUSB_COMPATIBLE_ID: &[u8] = b"XUSB10";

/// A function subset with a compatible ID and no registry property.
const XUSB_FUNCTION_LEN: usize = 8 + COMPATIBLE_LEN;
const XUSB_CONFIGURATION_LEN: usize = CONFIGURATION_LEN + XUSB_FUNCTION_LEN;

/// The length of the XInput++ set ([`ms_os_20_set_xusb`]).
pub const XUSB_SET_LEN: usize = 10 + XUSB_CONFIGURATION_LEN;

/// The MS OS 2.0 descriptor set of XInput++: as [`ms_os_20_set`], with a
/// function subset before it for `gamepad` (the Xbox 360 gamepad
/// interface) that has the [`XUSB_COMPATIBLE_ID`] and no registry
/// property. The function subsets are in interface order.
pub const fn ms_os_20_set_xusb(gamepad: u8, channel: u8) -> [u8; XUSB_SET_LEN] {
    assert!(gamepad < channel);
    let mut b = [0u8; XUSB_SET_LEN];
    let at = put_headers(&mut b, XUSB_SET_LEN, XUSB_CONFIGURATION_LEN);
    // Function subset header (2), then the compatible ID (3).
    let at = put16(&mut b, at, 8);
    let at = put16(&mut b, at, 0x02);
    b[at] = gamepad;
    b[at + 1] = 0;
    let at = put16(&mut b, at + 2, XUSB_FUNCTION_LEN as u16);
    let at = put_compatible_id(&mut b, at, XUSB_COMPATIBLE_ID);
    let at = put_winusb_function(&mut b, at, channel);
    assert!(at == XUSB_SET_LEN);
    b
}

/// The set header (`MS_OS_20_SET_HEADER_DESCRIPTOR`, 0) and the
/// configuration subset header (1) of configuration 0.
const fn put_headers(b: &mut [u8], set_len: usize, configuration_len: usize) -> usize {
    let mut at = 0;
    at = put16(b, at, 10);
    at = put16(b, at, 0x00);
    at = put32(b, at, WINDOWS_VERSION);
    at = put16(b, at, set_len as u16);
    at = put16(b, at, 8);
    at = put16(b, at, 0x01);
    b[at] = 0;
    b[at + 1] = 0;
    at += 2;
    put16(b, at, configuration_len as u16)
}

/// The function subset of the vendor interface: the header (2), then
/// [`put_winusb_features`].
const fn put_winusb_function(b: &mut [u8], mut at: usize, first_interface: u8) -> usize {
    at = put16(b, at, 8);
    at = put16(b, at, 0x02);
    b[at] = first_interface;
    b[at + 1] = 0;
    at += 2;
    at = put16(b, at, FUNCTION_LEN as u16);
    put_winusb_features(b, at)
}

/// The length of a set with the WinUSB features at the device level
/// ([`ms_os_20_set_device`]).
pub const DEVICE_SET_LEN: usize = 10 + COMPATIBLE_LEN + REGISTRY_LEN;

/// The MS OS 2.0 descriptor set of a device with one interface (the
/// config identity, `crate::config`): the set header, then the `WINUSB`
/// compatible ID and the `DeviceInterfaceGUIDs` registry property for
/// the whole device. A function subset is for a composite device only
/// (Microsoft OS 2.0 Descriptors Specification, the function subset
/// header).
pub const fn ms_os_20_set_device() -> [u8; DEVICE_SET_LEN] {
    let mut b = [0u8; DEVICE_SET_LEN];
    let mut at = put16(&mut b, 0, 10);
    at = put16(&mut b, at, 0x00);
    at = put32(&mut b, at, WINDOWS_VERSION);
    at = put16(&mut b, at, DEVICE_SET_LEN as u16);
    at = put_winusb_features(&mut b, at);
    assert!(at == DEVICE_SET_LEN);
    b
}

/// The `WINUSB` compatible ID (3) and the `DeviceInterfaceGUIDs` registry
/// property (4).
const fn put_winusb_features(b: &mut [u8], mut at: usize) -> usize {
    at = put_compatible_id(b, at, b"WINUSB");
    // Registry property (4): REG_MULTI_SZ (7) DeviceInterfaceGUIDs.
    at = put16(b, at, REGISTRY_LEN as u16);
    at = put16(b, at, 0x04);
    at = put16(b, at, 0x07);
    at = put16(b, at, NAME_LEN as u16);
    at = put_utf16(b, at, NAME.as_bytes(), 1);
    at = put16(b, at, DATA_LEN as u16);
    put_utf16(b, at, DEVICE_INTERFACE_GUID.as_bytes(), 2)
}

/// A compatible ID descriptor (3): `id` padded with NULs to 8 bytes, no
/// sub-compatible ID.
const fn put_compatible_id(b: &mut [u8], mut at: usize, id: &[u8]) -> usize {
    assert!(id.len() <= 8);
    at = put16(b, at, COMPATIBLE_LEN as u16);
    at = put16(b, at, 0x03);
    let mut i = 0;
    while i < 16 {
        b[at + i] = if i < id.len() { id[i] } else { 0 };
        i += 1;
    }
    at + 16
}

pub(crate) const fn put16(b: &mut [u8], at: usize, v: u16) -> usize {
    let [lo, hi] = v.to_le_bytes();
    b[at] = lo;
    b[at + 1] = hi;
    at + 2
}

pub(crate) const fn put32(b: &mut [u8], at: usize, v: u32) -> usize {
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
