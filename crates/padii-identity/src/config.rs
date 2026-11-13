//! The config identity (design §8.1, §8.6; M4 part C): `1209:0004`, one
//! vendor interface with two bulk endpoints, the WebUSB and the MS OS 2.0
//! platform capabilities. No gamepad: the pad is only a device to
//! configure in this identity.
//!
//! **Host side only.** The firmware does not use this identity yet. When
//! the pad uses it (a boot mode, a menu entry, or `Restart { into:
//! ConfigIdentity }`) is an open owner decision (`docs/m4-plan.md`, part
//! C). Until then these are the descriptors, with their tests.
//!
//! - **The device** has one interface, so it is not a composite device.
//!   The MS OS 2.0 set has the `WINUSB` compatible ID and the channel's
//!   device interface GUID at the device level
//!   ([`channel::ms_os_20_set_device`]), so Windows binds WinUSB with no
//!   driver install.
//! - **The interface:** class `0xFF`, subclass [`SUBCLASS`] (`0x71`, not
//!   the vendor interface's `0x70`: its endpoints are bulk, design
//!   §8.11), protocol `0x02` (the framing's major), the string
//!   [`STRING`]. No driver in Linux 7.3 matches class `0xFF` with
//!   subclass `0x71` (`modules.alias`, checked 2026-10-30). The frames
//!   are those of design §8.2, in 64-byte packets, as on the vendor
//!   interface.
//! - **The endpoints:** bulk IN 1 and bulk OUT 1, 64 bytes (the largest
//!   bulk packet at full speed, USB 2.0 §5.8.3).
//! - **WebUSB:** the WebUSB platform capability (the WebUSB API spec,
//!   "WebUSB Platform Capability Descriptor"), with the vendor code
//!   [`WEBUSB_VENDOR_CODE`] and no landing page (`iLandingPage` 0). With
//!   no landing page, the browser sends no GET_URL request. The page
//!   is on gamepadii.dlu.one (decision of M6).
//!
//! Provisional: the subclass, the string, the endpoints and the product
//! string (`docs/m4-plan.md`, part C).

use crate::channel;
use crate::descriptors::{Descriptors, Device, Endpoint, EndpointKind::Bulk, Interface};

/// The pid.codes test PID of the config identity (design §8.6).
pub const PRODUCT_ID: u16 = 0x0004;

/// `bInterfaceSubClass` of the bulk interface: not the vendor interface's
/// `0x70`, so a host does not take it for that interface.
pub const SUBCLASS: u8 = 0x71;

/// The interface string: the passive signature of the bulk interface.
/// Never changes: it keeps the old crate name `pad-proto`.
pub const STRING: &str = "pad-proto config channel";

/// The bulk endpoints.
pub const EP_IN: u8 = 0x81;
pub const EP_OUT: u8 = 0x01;
pub const PACKET_LEN: u16 = 64;

/// `bVendorCode` of the WebUSB platform capability: padii-proto's
/// `usb::WEBUSB_VENDOR_CODE`.
pub const WEBUSB_VENDOR_CODE: u8 = 0x72;

/// The WebUSB platform capability UUID,
/// `{3408B638-09A9-47A0-8BFD-A0768815B665}`, in its byte order on the
/// wire (the first three fields little endian, as the MS OS 2.0 UUID).
pub const WEBUSB_PLATFORM_UUID: [u8; 16] =
    [0x38, 0xB6, 0x08, 0x34, 0xA9, 0x09, 0xA0, 0x47, 0x8B, 0xFD, 0xA0, 0x76, 0x88, 0x15, 0xB6, 0x65];

/// The body of the WebUSB platform capability: the bytes after `bLength`,
/// `bDescriptorType` (0x10) and `bDevCapabilityType` (5, platform), as a
/// USB stack takes them. `bReserved`, the UUID, `bcdVersion` 1.00,
/// `bVendorCode`, `iLandingPage` 0 (none).
pub const fn webusb_platform_capability() -> [u8; 21] {
    let mut b = [0u8; 21];
    let mut i = 0;
    while i < 16 {
        b[1 + i] = WEBUSB_PLATFORM_UUID[i];
        i += 1;
    }
    channel::put16(&mut b, 17, 0x0100);
    b[19] = WEBUSB_VENDOR_CODE;
    b[20] = 0;
    b
}

const DEVICE: Device = Device {
    // 2.10: the BOS with the platform capabilities.
    usb_version: 0x0210,
    // The class is at the interface (USB 2.0 §9.6.1).
    class: 0x00,
    subclass: 0x00,
    protocol: 0x00,
    max_packet_size_0: 64,
    vendor_id: 0x1209,
    product_id: PRODUCT_ID,
    release: 0x0100,
    manufacturer: "picopadii",
    product: "picopadii Config",
    // No serial: the interface is the passive signature.
    serial: "",
    max_power_ma: 500,
    self_powered: false,
    remote_wakeup: false,
};

/// The bulk interface.
pub const INTERFACE: Interface = Interface {
    class: channel::CLASS,
    subclass: SUBCLASS,
    protocol: channel::PROTOCOL,
    string: Some(STRING),
    class_descriptors: &[],
    endpoints: &[
        Endpoint { address: EP_IN, kind: Bulk, max_packet_size: PACKET_LEN, interval: 0 },
        Endpoint { address: EP_OUT, kind: Bulk, max_packet_size: PACKET_LEN, interval: 0 },
    ],
};

/// The MS OS 2.0 set: WinUSB for the device.
pub const MS_OS_20: [u8; channel::DEVICE_SET_LEN] = channel::ms_os_20_set_device();

/// The config identity's device and interface.
pub const DESCRIPTORS: Descriptors =
    Descriptors { device: DEVICE, interfaces: &[INTERFACE], ms_os_20: Some(&MS_OS_20), webusb: true, iads: false };
