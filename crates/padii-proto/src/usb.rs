//! The USB side of the channel: the setup packet of EP0, the vendor
//! interface of the HID gamepad, the keyboard and XInput++, and the serial number
//! mark of XInput and the Switch Pro (design §8.11). Plain numbers; no USB
//! stack types.
//!
//! **Why these values.** Each must differ from what a host or a driver
//! already uses on our IDs (`1209:0001`–`0005`, `045E:028E`, `0F0D:0092`,
//! `057E:2009`):
//!
//! - The fork's channel is `bRequest 0x47`, `wIndex 0x50nn`. Ours is
//!   `0x70` and `0x70nn`, so neither firmware mistakes the other's probe;
//!   an unknown vendor request stalls at once (§8.11).
//! - The MS OS 2.0 vendor code is the `bRequest` that Windows sends to read
//!   the MS OS 2.0 descriptor set. It must not be the channel's (§8.11), so
//!   it is `0x71`. `0x72` is kept for the WebUSB landing page of the config
//!   identity (M4).
//! - The interface: class `0xFF`, subclass `0x70`, protocol `0x02`. Linux
//!   binds a driver to a vendor-class interface only through an entry with
//!   that class in its match table. In Linux 7.3 (`modules.alias`, checked
//!   2026-10-26), no driver matches class `0xFF` for any vendor; on our
//!   vendor IDs only xpad matches it, with subclass `0x5D` (protocols
//!   `0x01` and `0x81`; vendors `045E`, `0F0D` and `1209`, the last for the
//!   Ardwiino pads) and subclass `0x47` protocol `0xD0` (the Xbox One path,
//!   `045E` and `0F0D`). No entry anywhere has subclass `0x70`, so no
//!   driver binds the vendor interface. usbhid matches class `0x03` only.
//!   On Windows, xusb22 matches `Class_FF&SubClass_5D&Prot_01` and the
//!   `XUSB10` compatible ID (community notes; XInput++ relies on it, to
//!   check in a Windows round); xboxgip matches subclass `0x47`. WinUSB binds
//!   our interface through its MS OS 2.0 compatible ID.
//! - The protocol byte is the major version of the framing (§8.2), so a
//!   host knows from sysfs alone whether it can speak to the interface.

/// `bRequest` of every channel request on EP0.
pub const REQUEST: u8 = 0x70;

/// The high byte of `wIndex` in every channel request: `wIndex` is
/// `0x70nn`, `nn` is the [`Ep0Op`](crate::ep0::Ep0Op).
pub const WINDEX_TAG: u8 = 0x70;

/// `bRequest` of the MS OS 2.0 descriptor request (the vendor code in
/// the BOS platform capability).
pub const MS_OS_20_VENDOR_CODE: u8 = 0x71;

/// The WebUSB platform capability's vendor code, in the config identity
/// (M4; `padii_identity::config`, host side only for now).
pub const WEBUSB_VENDOR_CODE: u8 = 0x72;

/// `bmRequestType` of an IN request: device to host, vendor, device.
pub const REQUEST_TYPE_IN: u8 = 0xC0;

/// `bmRequestType` of an OUT request: host to device, vendor, device.
pub const REQUEST_TYPE_OUT: u8 = 0x40;

/// The vendor interface: `bInterfaceClass`.
pub const INTERFACE_CLASS: u8 = 0xFF;

/// The vendor interface: `bInterfaceSubClass`. No driver matches it.
pub const INTERFACE_SUBCLASS: u8 = 0x70;

/// The vendor interface: `bInterfaceProtocol`, the framing's major.
#[allow(clippy::cast_possible_truncation, reason = "MAJOR is 2")]
pub const INTERFACE_PROTOCOL: u8 = crate::MAJOR as u8;

/// The vendor interface's string (`iInterface`): the passive signature
/// that gamepadii reads in sysfs before it sends any request (§8.11).
/// Fixed: it never changes with the version. It keeps the old crate
/// name `pad-proto` (the crates are `padii-*` since 2026-11-13).
pub const INTERFACE_STRING: &str = "pad-proto control channel";

/// The interrupt endpoints of the vendor interface: packet size and
/// interval (ms).
pub const PACKET_LEN: usize = 64;
pub const INTERVAL_MS: u8 = 1;

/// The vendor interface's endpoints in every PC identity: IN 7, OUT 7.
/// A host takes them from the interface descriptor; these are for a test
/// or a quick tool.
pub const EP_IN: u8 = 0x87;
pub const EP_OUT: u8 = 0x07;

/// The device interface GUID that the MS OS 2.0 descriptors register for
/// the vendor interface: a Windows host finds the channel by it (WinUSB,
/// `SetupDiGetClassDevs` with `DIGCF_DEVICEINTERFACE`).
pub const DEVICE_INTERFACE_GUID: &str = "{322E3D9D-9982-41F8-9303-AB4256016C2F}";

/// The serial number string (`iSerialNumber`) of the `xinput` identity
/// (`045E:028E`) and the `switch-pro` and `switch2-pro` identities
/// (`057E:2009`, `057E:2069`): `PADP`, the
/// [`Hello`](crate::msg::Hello) magic, where a real Xbox 360 pad or Pro
/// Controller has its own serial. A passive mark, read in sysfs
/// (`serial`) or from the device descriptor's string before any request:
/// a host may treat a device of those IDs whose serial starts with it as
/// likely a pad of this protocol, and send the EP0 `Hello`; only `Hello`
/// proves it. Fixed: it never changes with the version.
pub const SERIAL_MARK: &str = "PADP";

/// The USB identities of this firmware, for a host to find a pad:
/// `(vendor ID, product ID, name, has the vendor interface)`. The values
/// are padii-identity's (a test checks them); the name is the input mode's
/// CDDL name, and `config` the config identity (§8.6, M4).
///
/// The vendor interface (class [`INTERFACE_CLASS`], subclass
/// [`INTERFACE_SUBCLASS`], string [`INTERFACE_STRING`]) is in the HID
/// gamepad, the keyboard and `xinput-plus` only (§8.11). `xinput-plus`
/// (M4) is the Xbox 360 gamepad interface under our own ID, a composite
/// device with the vendor interface as interface 1, for Windows. The
/// others answer on EP0 only:
/// `xinput` (with the vendor interface as a fifth one, Windows gave the
/// whole device to its Xbox 360 driver, which failed: Code 10,
/// 2026-10-27), the console identities (`switch`, `switch-pro`: a real
/// Pro Controller has one interface; `switch2-pro`, M4, unverified: a
/// real Pro Controller 2 has a HID and a bulk command interface, and no
/// room for ours; `ps3`, M6, unverified: a real DualShock 3 has one HID
/// interface and no serial) and the learn identity.
/// `045E:028E`, `0F0D:0092`, `057E:2009`, `057E:2069` and `054C:0268` are
/// borrowed IDs of real products: only `Hello` proves the pad (on `045E:028E`,
/// `057E:2009` and `057E:2069`, [`SERIAL_MARK`] hints at it first). The config
/// identity's own bulk interface is M4 and is not counted here.
pub const IDENTITIES: [(u16, u16, &str, bool); 10] = [
    (0x045E, 0x028E, "xinput", false),
    (0x1209, 0x0001, "hid", true),
    (0x1209, 0x0002, "keyboard", true),
    (0x0F0D, 0x0092, "switch", false),
    (0x1209, 0x0003, "learn", false),
    (0x1209, 0x0004, "config", false),
    (0x057E, 0x2009, "switch-pro", false),
    (0x1209, 0x0005, "xinput-plus", true),
    (0x057E, 0x2069, "switch2-pro", false),
    (0x054C, 0x0268, "ps3", false),
];
