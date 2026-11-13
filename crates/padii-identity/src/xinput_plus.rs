//! XInput++: the Xbox 360 pad's gamepad interface under our own ID, with
//! the control channel's vendor interface, for Windows (M4 part C;
//! decisions 2026-10-27 and 2026-10-30).
//!
//! The XInput identity ([`crate::xinput`]) borrows `045E:028E`, so
//! Windows' xusb22 takes the whole device and a fifth interface fails it
//! (Code 10). XInput++ has its own ID, the pid.codes test PID
//! `1209:0005`, so no driver matches the device itself:
//!
//! - **The device** is a composite device: `bDeviceClass` 0, two
//!   interfaces, one configuration. Windows then gives it the compatible
//!   ID `USB\COMPOSITE` and loads the USB generic parent driver
//!   (usbccgp). usbccgp makes one child device for each interface, with
//!   the hardware ID `USB\VID_1209&PID_0005&MI_nn` (Microsoft Learn,
//!   "Enumeration of USB composite devices" and "Standard USB
//!   Identifiers", read 2026-10-30).
//! - **Interface 0** is the gamepad interface of the capture, byte for
//!   byte (class `FF`, subclass `5D`, protocol `01`, the `0x21`
//!   descriptor, IN 1 and OUT 2). The reports, the rumble and the
//!   capabilities requests are XInput's ([`xinput::encode`],
//!   [`xinput::feedback`], [`xinput::capabilities`]). The MS OS 2.0 set
//!   gives its function the compatible ID `XUSB10`, so that xusb22 binds
//!   it ([`channel::XUSB_COMPATIBLE_ID`]; that xusb22 matches this ID
//!   comes from community notes only).
//! - **Interface 1** is the control channel's vendor interface, with
//!   WinUSB and the channel's device interface GUID, as in HID mode.
//! - **No headset, module or security interface.** Under usbccgp each
//!   would be a child device with no driver (a warning in Device
//!   Manager). xusb22 needs only the gamepad interface. Provisional: a
//!   Windows round decides.
//! - **The MS OS 2.0 descriptors** need `bcdUSB` 2.10 and the BOS
//!   platform capability (Microsoft OS 2.0 Descriptors Specification).
//!
//! On Linux, xpad matches vendor `1209` with class `FF`, subclass `5D`,
//! protocol `01` (its entry for the Ardwiino pads; `modules.alias` of
//! Linux 7.3). So xpad binds interface 0 here too, and the vendor
//! interface stays free. The vpad test `channel_xinput_plus` checks it.
//!
//! Only a Windows round can confirm that xusb22 binds interface 0 with
//! no Code 10, and that a game sees an Xbox pad (`docs/m4-rounds.md`).
//!
//! [`xinput::encode`]: crate::xinput::encode
//! [`xinput::feedback`]: crate::xinput::feedback
//! [`xinput::capabilities`]: crate::xinput::capabilities

use crate::channel;
use crate::descriptors::{Descriptors, Device};

/// The pid.codes test PID of XInput++ (owner, 2026-10-30: test PIDs
/// until a public release).
pub const PRODUCT_ID: u16 = 0x0005;

/// The device: a composite device of our own, with the power and the
/// remote wakeup of the XInput capture.
const DEVICE: Device = Device {
    // 2.10: the BOS with the MS OS 2.0 platform capability.
    usb_version: 0x0210,
    // The class is at the interface: usbccgp (USB 2.0 §9.6.1).
    class: 0x00,
    subclass: 0x00,
    protocol: 0x00,
    max_packet_size_0: 64,
    vendor_id: 0x1209,
    product_id: PRODUCT_ID,
    release: 0x0100,
    manufacturer: "picopadii",
    product: "picopadii XInput",
    // No serial: the vendor interface is the passive signature, as in
    // HID mode.
    serial: "",
    max_power_ma: 500,
    self_powered: false,
    remote_wakeup: true,
};

/// The interface number of the gamepad.
pub const GAMEPAD_INTERFACE: u8 = 0;
/// The interface number of the control channel's vendor interface.
pub const CHANNEL_INTERFACE: u8 = 1;

/// The MS OS 2.0 set: `XUSB10` on interface 0, WinUSB on interface 1.
pub const MS_OS_20: [u8; channel::XUSB_SET_LEN] = channel::ms_os_20_set_xusb(GAMEPAD_INTERFACE, CHANNEL_INTERFACE);

/// The firmware's set: the gamepad, then the vendor interface.
pub const DESCRIPTORS: Descriptors = Descriptors {
    device: DEVICE,
    interfaces: &[crate::xinput::GAMEPAD, channel::INTERFACE],
    ms_os_20: Some(&MS_OS_20),
    webusb: false,
    iads: false,
};
