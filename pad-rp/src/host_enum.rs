//! The root port's enumeration in the order of a Switch 1 (2026-11-11;
//! design §10.3.1, "The enumeration of a Switch 1"). Pure: the host task
//! (`host_port.rs`) runs [`ENUMERATION`] step by step on EP0, and the host
//! tests check each SETUP packet against the capture round, stage 1.
//!
//! What the Switch 1 did to the S16 in Switch Pro mode (the capture): a
//! bus reset, the device descriptor (18 bytes) on address 0, a suspend
//! and a second reset ([`FIRST_READ_LEN`]: the host task's first read and
//! its reset). Then the device descriptor (8 bytes, then 18) on address
//! 0, `SET_ADDRESS`, the configuration (9 bytes, then all), string 0
//! (`wLength` 0x82), `SET_CONFIGURATION`, the configuration again, the
//! HID report descriptor, string 0 again (`wLength` 0xFF). Strings 1 to 3
//! follow as the first steps of the Switch handshake
//! (`padii_identity::switch_pro::host`). No `SET_IDLE`, no `SET_REPORT`
//! and no `GET_STATUS`.
//!
//! Until 2026-11-11 embassy-usb-host's `enumerate` did this part: the
//! device descriptor (8 bytes) on address 0, `SET_ADDRESS`, the 18 bytes
//! on the new address, the configuration (9, then all) and
//! `SET_CONFIGURATION`. The 8BitDo USB Adapter 2 left at that
//! `SET_CONFIGURATION` (`docs/m6-rounds.md`, 2026-11-09).

/// The `wLength` of the root port's first read of the device descriptor
/// on address 0, before the second reset: 18, as the Switch (until
/// 2026-11-11: 64, as Linux). A device sends its 18 bytes, or one packet
/// of 8 to 64 bytes (a short packet ends the data stage).
pub const FIRST_READ_LEN: usize = 18;

/// The address that the root port gives its device: one device, no hub.
pub const ADDRESS: u8 = 1;

/// One request of the enumeration.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EnumStep {
    /// The device descriptor, 8 bytes, on address 0: `bMaxPacketSize0`.
    Device8,
    /// The device descriptor, 18 bytes, on address 0.
    Device18,
    /// `SET_ADDRESS` [`ADDRESS`]. The driver waits 10 ms after it
    /// (`SET_ADDRESS_SETTLE_MS`, as Linux); the Switch waited 10.8 ms.
    SetAddress,
    /// The configuration descriptor, 9 bytes: `wTotalLength`.
    Config9,
    /// The configuration descriptor, `wTotalLength` bytes.
    Config,
    /// String 0 (the languages) with this `wLength`. Optional.
    Languages(u16),
    /// `SET_CONFIGURATION` with the configuration's value.
    SetConfiguration,
    /// The configuration descriptor again, after `SET_CONFIGURATION`.
    /// Optional.
    ConfigAgain,
    /// The HID report descriptor of the first HID interface, as long as
    /// its HID descriptor says. Optional; none with no HID interface.
    HidReport,
}

/// The enumeration of a Switch 1, in order (module comment).
pub const ENUMERATION: [EnumStep; 10] = [
    EnumStep::Device8,
    EnumStep::Device18,
    EnumStep::SetAddress,
    EnumStep::Config9,
    EnumStep::Config,
    EnumStep::Languages(0x82),
    EnumStep::SetConfiguration,
    EnumStep::ConfigAgain,
    EnumStep::HidReport,
    EnumStep::Languages(0xFF),
];

impl EnumStep {
    /// A failure of this step ends the try; a failure of an optional step
    /// does not (a device with no strings stalls string 0).
    pub const fn needed(self) -> bool {
        match self {
            Self::Device8
            | Self::Device18
            | Self::SetAddress
            | Self::Config9
            | Self::Config
            | Self::SetConfiguration => true,
            Self::Languages(_) | Self::ConfigAgain | Self::HidReport => false,
        }
    }

    /// The tries of a read, 1 ms apart: the device descriptor's reads
    /// keep the tries of embassy-usb-host's enumeration (10 and 5).
    pub const fn tries(self) -> u8 {
        match self {
            Self::Device8 => 10,
            Self::Device18 => 5,
            Self::SetAddress
            | Self::Config9
            | Self::Config
            | Self::Languages(_)
            | Self::SetConfiguration
            | Self::ConfigAgain
            | Self::HidReport => 1,
        }
    }

    /// The step's SETUP packet (USB 2.0 §9.4), or `None` when it has none
    /// for this device (no HID interface).
    pub fn setup(self, f: &EnumFacts) -> Option<[u8; 8]> {
        let [tl, th] = f.total_len.to_le_bytes();
        Some(match self {
            Self::Device8 => [0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 0x08, 0x00],
            Self::Device18 => [0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 0x12, 0x00],
            Self::SetAddress => [0x00, 0x05, f.address, 0x00, 0x00, 0x00, 0x00, 0x00],
            Self::Config9 => [0x80, 0x06, 0x00, 0x02, 0x00, 0x00, 0x09, 0x00],
            Self::Config | Self::ConfigAgain => [0x80, 0x06, 0x00, 0x02, 0x00, 0x00, tl, th],
            Self::Languages(len) => {
                let [l, h] = len.to_le_bytes();
                [0x80, 0x06, 0x00, 0x03, 0x00, 0x00, l, h]
            }
            Self::SetConfiguration => [0x00, 0x09, f.config_value, 0x00, 0x00, 0x00, 0x00, 0x00],
            Self::HidReport => {
                let (interface, len) = f.hid?;
                let [l, h] = len.to_le_bytes();
                [0x81, 0x06, 0x00, 0x22, interface, 0x00, l, h]
            }
        })
    }
}

/// What the steps after the device descriptor need: the address, and
/// from the configuration descriptor `wTotalLength`,
/// `bConfigurationValue` and the HID interface.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct EnumFacts {
    pub address: u8,
    pub total_len: u16,
    pub config_value: u8,
    /// The first HID interface at alternate setting 0 and the length of
    /// its report descriptor.
    pub hid: Option<(u8, u16)>,
}

impl EnumFacts {
    /// The facts of a configuration descriptor's first 9 bytes.
    pub fn header(&mut self, head: &[u8]) -> bool {
        let Some(&[len, kind, tl, th, _, value, ..]) = head.get(..9) else { return false };
        if usize::from(len) < 9 || kind != crate::host_record::CONFIGURATION {
            return false;
        }
        self.total_len = u16::from_le_bytes([tl, th]);
        self.config_value = value;
        true
    }
}

/// `bDescriptorType` of a HID descriptor (HID 1.11 §6.2.1).
const HID: u8 = 0x21;
/// `bDescriptorType` of a HID report descriptor (HID 1.11 §7.1).
const HID_REPORT: u8 = 0x22;

/// The first HID interface at alternate setting 0 of a whole
/// configuration descriptor, and the length of its report descriptor
/// (the HID descriptor's `wDescriptorLength` of type 0x22).
pub fn hid_report(config: &[u8]) -> Option<(u8, u16)> {
    let mut at = 0;
    // The current interface, if it is at alternate setting 0.
    let mut interface: Option<u8> = None;
    while let Some(rest) = config.get(at..).filter(|r| r.len() >= 2) {
        let len = usize::from(rest[0]);
        let d = rest.get(..len).filter(|_| len >= 2)?;
        match d[1] {
            crate::host_record::INTERFACE if len >= 9 => interface = (d[3] == 0).then_some(d[2]),
            HID if len >= 9 => {
                if let Some(i) = interface {
                    // bNumDescriptors at 5, then the type and the length.
                    for k in 0..usize::from(d[5]) {
                        let Some(&[kind, l, h]) = d.get(6 + 3 * k..9 + 3 * k) else { break };
                        if kind == HID_REPORT {
                            return Some((i, u16::from_le_bytes([l, h])));
                        }
                    }
                }
            }
            _ => {}
        }
        at += len;
    }
    None
}
