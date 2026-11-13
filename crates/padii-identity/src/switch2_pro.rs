//! Switch 2 Pro: the Nintendo Switch 2 Pro Controller on USB, `057E:2069`
//! (M4 part B; the IDs are borrowed like the Switch Pro's).
//!
//! **Every value is unverified until a Switch 2 takes the pad** (design
//! §5.2). There was no controller to capture: the sources are public.
//!
//! The controller has two interfaces: HID (the input report `0x09` on IN
//! 1, the rumble report `0x02` on OUT 1) and a vendor interface with two
//! bulk endpoints for the commands. The console also sends three vendor
//! requests on EP0. This module is that conversation as a pure state
//! machine: [`Switch2Pro::command`] takes a bulk command and gives its
//! reply, [`Switch2Pro::control_in`] answers EP0, [`Switch2Pro::output`]
//! takes a rumble report, and [`Switch2Pro::next_report`] gives the next
//! input report. It has no timers and no USB stack.
//!
//! # Sources (design §5.2 has the links and dates)
//!
//! - **S1**: ndeadly, `switch2_controller_research`: `descriptors.md` (the
//!   descriptors, the report descriptor below), `commands.md` (the
//!   command header, the commands), `hid_reports.md` (report `0x09`),
//!   `bluetooth_interface.md` (the pairing), `memory_layout.md` (the
//!   flash).
//! - **S2**: the same repository's USB capture of a console with a Pro
//!   Controller 2 (`captures/usb/rumble-procon-gccon.pcapng.gz`): the
//!   enumeration, the EP0 requests, each command and its reply, the
//!   reports. The tests take their expected bytes from it.
//! - **S3**: SDL's `SDL_hidapi_switch2.c`: the stick calibration format,
//!   the rumble encoding, the stick Y sign.
//! - **S7**: Linux 7.4's `hid-nintendo.c` (the Switch 2 part): the
//!   firmware information layout of `10 01`, and the C, GL and GR bits
//!   of report `0x09` (`NS2_BTN_PRO_C`, `_GL`, `_GR`).
//! - **S8**: public emulators of the Pro Controller 2 (design §5.2): the
//!   highest firmware version in a public source, 2.1.4.
//!
//! No code comes from another project.
//!
//! # The gaps
//!
//! The pad sends no motion data. It refuses a firmware update (command
//! `0D`). C, GL and GR have no factory key: a profile map gives them
//! (padii-core's [`Buttons::C`], [`Buttons::GRIPL`], [`Buttons::GRIPR`]).

mod flash;
mod pairing;

pub use flash::{COLOURS, SERIAL as FACTORY_SERIAL, calibration, factory_data, read as flash_read};
pub use pairing::{DEVICE_KEY, confirm, ltk};

use crate::Feedback;
use crate::descriptors::{
    Descriptors, Device, Endpoint,
    EndpointKind::{Bulk, Interrupt},
    Interface,
};
use crate::hid::{CLASS_HID, DT_HID};
use crate::switch_pro::stick;
use padii_core::{Buttons, Dpad, Frame};

pub const VENDOR_ID: u16 = 0x057E;
pub const PRODUCT_ID: u16 = 0x2069;

/// Every report, in and out, is 64 bytes with its ID.
pub const REPORT_LEN: usize = 64;
/// The input report that the console selects (`03 0A 09`, S2).
pub const INPUT_REPORT: u8 = 0x09;
/// The rumble output report (S1, S3).
pub const RUMBLE_REPORT: u8 = 0x02;

/// The report descriptor, 97 bytes (S1, `descriptors.md`, "Pro Controller
/// 2"; S2's HID descriptor gives the same length). The console does not
/// read it (S2).
#[rustfmt::skip]
pub const REPORT_DESCRIPTOR: &[u8] = &[
    0x05, 0x01,       // Usage Page (Generic Desktop)
    0x09, 0x05,       // Usage (Game Pad)
    0xA1, 0x01,       // Collection (Application)
    0x85, 0x05,       //   Report ID (5)
    0x05, 0xFF,       //   Usage Page (0xFF)
    0x09, 0x01,       //   Usage (1)
    0x15, 0x00,       //   Logical Minimum (0)
    0x26, 0xFF, 0x00, //   Logical Maximum (255)
    0x95, 0x3F,       //   Report Count (63)
    0x75, 0x08,       //   Report Size (8)
    0x81, 0x02,       //   Input (Data, Variable, Absolute)
    0x85, 0x09,       //   Report ID (9)
    0x09, 0x01,       //   Usage (1)
    0x95, 0x02,       //   Report Count (2)
    0x81, 0x02,       //   Input (Data, Variable, Absolute)
    0x05, 0x09,       //   Usage Page (Button)
    0x19, 0x01,       //   Usage Minimum (1)
    0x29, 0x15,       //   Usage Maximum (21)
    0x25, 0x01,       //   Logical Maximum (1)
    0x95, 0x15,       //   Report Count (21)
    0x75, 0x01,       //   Report Size (1)
    0x81, 0x02,       //   Input (Data, Variable, Absolute)
    0x95, 0x01,       //   Report Count (1)
    0x75, 0x03,       //   Report Size (3)
    0x81, 0x03,       //   Input (Constant, Variable)
    0x05, 0x01,       //   Usage Page (Generic Desktop)
    0x09, 0x01,       //   Usage (Pointer)
    0xA1, 0x00,       //   Collection (Physical)
    0x09, 0x30,       //     Usage (X)
    0x09, 0x31,       //     Usage (Y)
    0x09, 0x33,       //     Usage (Rx)
    0x09, 0x35,       //     Usage (Rz)
    0x26, 0xFF, 0x0F, //     Logical Maximum (4095)
    0x95, 0x04,       //     Report Count (4)
    0x75, 0x0C,       //     Report Size (12)
    0x81, 0x02,       //     Input (Data, Variable, Absolute)
    0xC0,             //   End Collection
    0x05, 0xFF,       //   Usage Page (0xFF)
    0x09, 0x02,       //   Usage (2)
    0x26, 0xFF, 0x00, //   Logical Maximum (255)
    0x95, 0x34,       //   Report Count (52)
    0x75, 0x08,       //   Report Size (8)
    0x81, 0x02,       //   Input (Data, Variable, Absolute)
    0x85, 0x02,       //   Report ID (2)
    0x09, 0x01,       //   Usage (1)
    0x95, 0x3F,       //   Report Count (63)
    0x91, 0x02,       //   Output (Data, Variable, Absolute)
    0xC0,             // End Collection
];

const HID_DESCRIPTOR: [u8; 7] = crate::hid::class_descriptor(REPORT_DESCRIPTOR.len());

/// S2's device: class `EF/02/01` (IADs), `bcdDevice` 1.01. The serial is
/// the channel's mark (padii-proto `usb::SERIAL_MARK`), as in the Switch
/// Pro: S1's controller says `00`, and the console reads no string (S2).
/// Provisional.
const DEVICE: Device = Device {
    usb_version: 0x0200,
    class: 0xEF,
    subclass: 0x02,
    protocol: 0x01,
    max_packet_size_0: 64,
    vendor_id: VENDOR_ID,
    product_id: PRODUCT_ID,
    release: 0x0101,
    manufacturer: "Nintendo",
    product: "Switch 2 Pro Controller",
    serial: "PADP",
    max_power_ma: 500,
    self_powered: true,
    remote_wakeup: false,
};

/// Interface 0: HID, interrupt IN 1 and OUT 1, 64 bytes, 4 ms (S2).
const PAD: Interface = Interface {
    class: CLASS_HID,
    subclass: 0,
    protocol: 0,
    string: None,
    class_descriptors: &[(DT_HID, &HID_DESCRIPTOR)],
    endpoints: &[
        Endpoint { address: 0x81, kind: Interrupt, max_packet_size: 64, interval: 4 },
        Endpoint { address: 0x01, kind: Interrupt, max_packet_size: 64, interval: 4 },
    ],
};

/// Interface 1: the commands, bulk OUT 2 and IN 2, 64 bytes (S2, in this
/// order). The channel stays on EP0, as in the Switch Pro.
pub const COMMANDS: Interface = Interface {
    class: 0xFF,
    subclass: 0,
    protocol: 0,
    string: None,
    class_descriptors: &[],
    endpoints: &[
        Endpoint { address: 0x02, kind: Bulk, max_packet_size: 64, interval: 0 },
        Endpoint { address: 0x82, kind: Bulk, max_packet_size: 64, interval: 0 },
    ],
};

pub const DESCRIPTORS: Descriptors =
    Descriptors { device: DEVICE, interfaces: &[PAD, COMMANDS], ms_os_20: None, webusb: false, iads: true };

/// The vendor requests to the device on EP0 (S2, after
/// SET_CONFIGURATION).
pub mod vendor {
    /// `C0 03`, 64 bytes: the factory data.
    pub const FACTORY_DATA: u8 = 0x03;
    /// `C0 02`, 16 bytes: an unknown block and the Bluetooth address.
    pub const DEVICE_INFO: u8 = 0x02;
    /// `40 04`, `wValue` `0x0276`, no data: unknown.
    pub const SET: u8 = 0x04;
}

/// The commands (S1, `commands.md`).
pub mod cmd {
    pub const NFC: u8 = 0x01;
    pub const FLASH: u8 = 0x02;
    pub const INIT: u8 = 0x03;
    pub const UNKNOWN_07: u8 = 0x07;
    pub const LIGHTS: u8 = 0x09;
    pub const VIBRATION: u8 = 0x0A;
    pub const FEATURES: u8 = 0x0C;
    pub const FIRMWARE_UPDATE: u8 = 0x0D;
    pub const FIRMWARE_INFO: u8 = 0x10;
    pub const UNKNOWN_11: u8 = 0x11;
    pub const PAIRING: u8 = 0x15;
    pub const UNKNOWN_16: u8 = 0x16;
    /// The request mark in header byte 1.
    pub const REQUEST: u8 = 0x91;
    /// Header byte 1 of a reply: done.
    pub const DONE: u8 = 0x01;
    /// Header byte 1 of a reply to a command that the controller does not
    /// do (S2: `18 01` gets `18 00 …`).
    pub const NOT_DONE: u8 = 0x00;
    /// Header byte 5 of a reply on USB (S2).
    pub const ACK_USB: u8 = 0xF8;
}

/// The longest command: one bulk packet.
pub const COMMAND_MAX: usize = 64;
/// The longest reply: the header, then a flash read's 8 bytes and 64
/// bytes of data (S2: 64 and 16 bytes on the wire).
pub const REPLY_MAX: usize = 80;
const HEADER: usize = 8;

/// The button bits of report bytes 3, 4 and 5 as one little-endian value
/// (S1, `hid_reports.md`, "Input Report 0x09"; S2 shows every bit of
/// bytes 3 and 4, and Home and GR of byte 5; S7 has the same bits for
/// byte 5: Home 0, Capture 1, GR 2, GL 3, C 4).
pub mod button {
    pub const B: u32 = 1 << 0;
    pub const A: u32 = 1 << 1;
    pub const Y: u32 = 1 << 2;
    pub const X: u32 = 1 << 3;
    pub const R: u32 = 1 << 4;
    pub const ZR: u32 = 1 << 5;
    pub const PLUS: u32 = 1 << 6;
    pub const RSTICK: u32 = 1 << 7;
    pub const DOWN: u32 = 1 << 8;
    pub const RIGHT: u32 = 1 << 9;
    pub const LEFT: u32 = 1 << 10;
    pub const UP: u32 = 1 << 11;
    pub const L: u32 = 1 << 12;
    pub const ZL: u32 = 1 << 13;
    pub const MINUS: u32 = 1 << 14;
    pub const LSTICK: u32 = 1 << 15;
    pub const HOME: u32 = 1 << 16;
    pub const CAPTURE: u32 = 1 << 17;
    /// S1 and S7 (S2 shows GR only).
    pub const GR: u32 = 1 << 18;
    pub const GL: u32 = 1 << 19;
    pub const C: u32 = 1 << 20;
}

/// Logical button to Switch bit, by position as in the Switch Pro: South
/// is B, East is A, West is Y, North is X. Only this identity sends C, GL
/// and GR.
const BUTTONS: [(Buttons, u32); 17] = [
    (Buttons::SOUTH, button::B),
    (Buttons::EAST, button::A),
    (Buttons::WEST, button::Y),
    (Buttons::NORTH, button::X),
    (Buttons::TL, button::L),
    (Buttons::TR, button::R),
    (Buttons::TL2, button::ZL),
    (Buttons::TR2, button::ZR),
    (Buttons::SELECT, button::MINUS),
    (Buttons::START, button::PLUS),
    (Buttons::THUMBL, button::LSTICK),
    (Buttons::THUMBR, button::RSTICK),
    (Buttons::MODE, button::HOME),
    (Buttons::MISC1, button::CAPTURE),
    (Buttons::C, button::C),
    (Buttons::GRIPL, button::GL),
    (Buttons::GRIPR, button::GR),
];

/// Report byte 2: external power, charging, battery level 8 (S2's value,
/// `0x23`).
pub const POWER: u8 = 0x23;

/// Feature bit 5 changes report byte 12 from `0x30` to `0x38` (S1).
const FEATURE_BIT_5: u8 = 0x20;

/// The firmware version that the pad reports: major, minor, patch, one
/// byte each (S1 `commands.md`, "Firmware Info"; S7
/// `struct switch2_version_info`). 3.0.0 is one major version above the
/// highest public value, 2.1.4 (2026-04). The real current version is not
/// public. S2's controller had 1.1.5, and with it the console offered an
/// update (M4 Switch 2 round, 2026-10-30). Design §5.2 has the choice
/// and its risk.
pub const FIRMWARE_VERSION: [u8; 3] = [0x03, 0x00, 0x00];
/// The reply of `C0 02` before the address: S2's bytes with our firmware
/// version in bytes 0–2 (S2: `01 01 05`). The other bytes have an unknown
/// meaning.
const DEVICE_INFO_HEAD: [u8; 10] = {
    let [major, minor, patch] = FIRMWARE_VERSION;
    [major, minor, patch, 0x00, 0x00, 0x00, 0x0C, 0x00, 0x00, 0x00]
};
/// The reply data of `10 01`, the firmware information (S1, S7): the
/// firmware version, the type (`02` Pro Controller), the Bluetooth patch
/// version (`0C 00 00`, 12.0.0), one pad byte, and the DSP version (`FF`:
/// none). S2's bytes but the version. The pad refuses an update
/// (command `0D`).
pub const FIRMWARE_INFO: [u8; 12] = {
    let [major, minor, patch] = FIRMWARE_VERSION;
    [major, minor, patch, 0x02, 0x0C, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF]
};
/// The reply data of `11 03` (S2). Unknown meaning.
const UNKNOWN_11_03: [u8; 29] = [
    0x01, 0xC0, 0x03, 0x00, 0x00, 0xE7, 0xD0, 0x1C, 0x3B, 0x79, 0x22, 0xA0, 0x3A, 0x0A, 0xE8, 0x9C, 0x42, 0x58, 0xA0,
    0x0B, 0x42, 0x0A, 0xE8, 0x9C, 0x41, 0x58, 0xA0, 0x0B, 0x41,
];

/// A Bluetooth address as a locally administered unicast address (bit 1
/// of the first byte on, bit 0 off), in display order. The firmware gives
/// it random bytes at each boot (provisional; design §5.2).
pub const fn local_address(bytes: [u8; 6]) -> [u8; 6] {
    let [a, b, c, d, e, f] = bytes;
    [(a | 0x02) & !0x01, b, c, d, e, f]
}

/// The Switch 2 Pro identity's state. One from power-on: a bus suspend,
/// a resume, a bus reset and a lost configuration change none of it
/// (design §5, "The Switch identities across a sleep"). The init, the report
/// features, the player lights and the pairing key stay, and the pad
/// streams as soon as the console polls again. A console that starts over
/// sends its init again (`03 0D` first), and the state machine takes it at
/// any time.
#[derive(Clone, Debug)]
pub struct Switch2Pro {
    /// The pad's Bluetooth address, in display order.
    address: [u8; 6],
    counter: u8,
    /// The pad sends input reports: after `03 0D` (S1: "required before
    /// the controller will send input reports over USB"; S2: the reports
    /// start right after it).
    streaming: bool,
    /// The features that `0C 04` enabled.
    features: u8,
    /// The pairing key, after `15 04` or `03 07`.
    ltk: Option<[u8; 16]>,
    /// The player lights that `09 07` set.
    lights: u8,
}

impl Switch2Pro {
    pub const fn new(address: [u8; 6]) -> Self {
        Self { address, counter: 0, streaming: false, features: 0, ltk: None, lights: 0 }
    }

    /// The pad sends input reports.
    pub const fn streaming(&self) -> bool {
        self.streaming
    }

    /// The player lights the console set last (a bit pattern).
    pub const fn lights(&self) -> u8 {
        self.lights
    }

    /// The pairing key, if the console gave one.
    pub const fn ltk(&self) -> Option<[u8; 16]> {
        self.ltk
    }

    /// The address in wire order (reversed), as the replies carry it.
    fn address_wire(&self) -> [u8; 6] {
        let mut a = self.address;
        a.reverse();
        a
    }

    /// The reply to a vendor IN request to the device on EP0, in `out`;
    /// its length, or `None` for a request this identity does not know.
    pub fn control_in(&self, request: u8, out: &mut [u8]) -> Option<usize> {
        match request {
            vendor::FACTORY_DATA => {
                let d = factory_data();
                out.get_mut(..d.len())?.copy_from_slice(&d);
                Some(d.len())
            }
            vendor::DEVICE_INFO => {
                let o = out.get_mut(..16)?;
                o[..10].copy_from_slice(&DEVICE_INFO_HEAD);
                o[10..].copy_from_slice(&self.address_wire());
                Some(16)
            }
            _ => None,
        }
    }

    /// A vendor OUT request to the device on EP0: `true` if this identity
    /// takes it (S2's `40 04`; the meaning is unknown).
    pub const fn control_out(&self, request: u8) -> bool {
        request == vendor::SET
    }

    /// Takes one command from the bulk OUT endpoint and writes its reply
    /// into `out`. Gives the reply's length (0: no reply, for a packet
    /// that is not a request) and what the command changes for the rest
    /// of the pad (the player lights).
    pub fn command(&mut self, req: &[u8], out: &mut [u8; REPLY_MAX]) -> (usize, Feedback) {
        let mut fb = Feedback::default();
        *out = [0; REPLY_MAX];
        let Some(head) = req.get(..HEADER) else { return (0, fb) };
        if head[1] != cmd::REQUEST {
            return (0, fb);
        }
        let (command, transport, sub) = (head[0], head[2], head[3]);
        let data = req.get(HEADER..HEADER + usize::from(head[5])).unwrap_or(req.get(HEADER..).unwrap_or(&[]));
        let arg = data.first().copied().unwrap_or(0);
        let body = &mut out[HEADER..];
        // `None`: the pad does not do this command.
        let len: Option<usize> = match (command, sub) {
            (cmd::INIT, 0x0D) => {
                self.streaming = true;
                body[0] = 0x01;
                Some(4)
            }
            // Enable USB HID reports (S1's sample reply `01 00 00 00`).
            (cmd::INIT, 0x03) => {
                self.streaming = arg != 0;
                body[0] = 0x01;
                Some(4)
            }
            // Send pairing info: the console's address and the LTK (S1).
            (cmd::INIT, 0x07) => {
                if let Some(k) = data.get(6..22).and_then(|k| <[u8; 16]>::try_from(k).ok()) {
                    self.ltk = Some(k);
                }
                Some(0)
            }
            // S1's sample reply to `03 0F`.
            (cmd::INIT, 0x0F) => {
                body[0] = 0x05;
                Some(4)
            }
            // Wake, cancel, clear and store pairing, select the report
            // (only `0x09` is built), `03 0C`: no data (S1, S2).
            (cmd::INIT, 0x01 | 0x02 | 0x08 | 0x09 | 0x0A | 0x0C) => Some(0),
            (cmd::UNKNOWN_07, 0x01) => Some(1),
            (cmd::UNKNOWN_16, 0x01) => Some(24),
            (cmd::PAIRING, 0x01) => {
                body[..3].copy_from_slice(&[0x01, 0x04, 0x01]);
                body[3..9].copy_from_slice(&self.address_wire());
                Some(9)
            }
            (cmd::PAIRING, 0x04) => match data.get(1..17).and_then(|k| <[u8; 16]>::try_from(k).ok()) {
                Some(a1) => {
                    self.ltk = Some(ltk(&a1));
                    body[0] = 0x01;
                    body[1..17].copy_from_slice(&DEVICE_KEY);
                    Some(17)
                }
                None => None,
            },
            (cmd::PAIRING, 0x02) => {
                let a2 = data.get(1..17).and_then(|k| <[u8; 16]>::try_from(k).ok());
                match (self.ltk, a2) {
                    (Some(k), Some(a2)) => {
                        body[0] = 0x01;
                        body[1..17].copy_from_slice(&confirm(&k, &a2));
                        Some(17)
                    }
                    // No key: the console paired another pad on this
                    // address before. Unverified what the console does.
                    _ => None,
                }
            }
            (cmd::PAIRING, 0x03) => {
                body[0] = 0x01;
                Some(1)
            }
            (cmd::LIGHTS, 0x07) => {
                self.lights = arg;
                fb.led = Some(arg);
                Some(0)
            }
            (cmd::LIGHTS, 0x01..=0x06 | 0x08) => Some(0),
            (cmd::VIBRATION, _) => Some(0),
            (cmd::FEATURES, 0x02 | 0x03) => Some(4),
            (cmd::FEATURES, 0x04) => {
                self.features |= arg;
                Some(4)
            }
            (cmd::FEATURES, 0x05) => {
                self.features &= !arg;
                Some(4)
            }
            // Configure features: S2's replies are 40 bytes, zeros but
            // byte 4, which repeats the request's byte 4.
            (cmd::FEATURES, 0x06) => {
                body[4] = data.get(4).copied().unwrap_or(0);
                Some(40)
            }
            (cmd::FLASH, 0x01 | 0x04) => {
                // Request: the length, `7E 00 00` (S2), the address (u32
                // LE). Reply: the length, three zeros, the address, the
                // bytes.
                let n = usize::from(arg).min(REPLY_MAX - 2 * HEADER);
                let addr = data.get(4..8).map_or(0, |a| u32::from_le_bytes([a[0], a[1], a[2], a[3]]));
                // `n` is at most 64: it fits.
                body[0] = n as u8;
                body[4..8].copy_from_slice(&addr.to_le_bytes());
                flash_read(addr, &mut body[8..8 + n]);
                Some(8 + n)
            }
            (cmd::FIRMWARE_INFO, 0x01) => {
                body[..FIRMWARE_INFO.len()].copy_from_slice(&FIRMWARE_INFO);
                Some(FIRMWARE_INFO.len())
            }
            (cmd::UNKNOWN_11, 0x01) => {
                body[0] = 0x03;
                Some(4)
            }
            (cmd::UNKNOWN_11, 0x03) => {
                body[..UNKNOWN_11_03.len()].copy_from_slice(&UNKNOWN_11_03);
                Some(UNKNOWN_11_03.len())
            }
            (cmd::NFC, 0x0C) => {
                body[..4].copy_from_slice(&[0x61, 0x12, 0x50, 0x10]);
                Some(4)
            }
            // The flash writes (the pad keeps no flash), the firmware
            // update (so the console stops it), and every other command:
            // not done, as S2's `18 01`.
            _ => None,
        };
        let done = if len.is_some() { cmd::DONE } else { cmd::NOT_DONE };
        out[..HEADER].copy_from_slice(&[command, done, transport, sub, 0x00, cmd::ACK_USB, 0x00, 0x00]);
        (HEADER + len.unwrap_or(0), fb)
    }

    /// Takes one report from the OUT endpoint: the rumble levels (left,
    /// right actuator, 0–255) for the rumble as light. Other reports and
    /// empty packets change nothing.
    pub fn output(&mut self, report: &[u8]) -> Feedback {
        let mut fb = Feedback::default();
        if report.first() != Some(&RUMBLE_REPORT) {
            return fb;
        }
        let side = |at: usize| report.get(at..at + 5).and_then(|s| <&[u8; 5]>::try_from(s).ok()).map(rumble_level);
        if let (Some(l), Some(r)) = (side(0x02), side(0x12)) {
            fb.rumble = Some((l, r));
        }
        fb
    }

    /// The next input report (`0x09`) in `out`, while the pad streams.
    /// `false`: nothing to send now (before `03 0D`).
    pub fn next_report(&mut self, f: &Frame, out: &mut [u8; REPORT_LEN]) -> bool {
        if !self.streaming {
            return false;
        }
        *out = [0; REPORT_LEN];
        out[0] = INPUT_REPORT;
        out[1] = self.counter;
        self.counter = self.counter.wrapping_add(1);
        out[2] = POWER;
        out[3..12].copy_from_slice(&encode_state(f));
        out[12] = if self.features & FEATURE_BIT_5 != 0 { 0x38 } else { 0x30 };
        // 13 NFC idle, 14 no headset, 15 no motion data: zeros.
        true
    }
}

/// Report bytes 3–11: the buttons, then the left and the right stick
/// (the Switch Pro's 12-bit packing, S1 and S3). ZL and ZR are digital.
/// Opposite D-pad directions cancel, as in the Switch Pro.
pub fn encode_state(f: &Frame) -> [u8; 9] {
    let mut bits = BUTTONS.iter().filter(|(b, _)| f.buttons.contains(*b)).fold(0u32, |acc, (_, s)| acc | s);
    let d = f.dpad;
    let dirs = [
        (Dpad::UP, Dpad::DOWN, button::UP),
        (Dpad::DOWN, Dpad::UP, button::DOWN),
        (Dpad::LEFT, Dpad::RIGHT, button::LEFT),
        (Dpad::RIGHT, Dpad::LEFT, button::RIGHT),
    ];
    for (this, opposite, bit) in dirs {
        if d.contains(this) && !d.contains(opposite) {
            bits |= bit;
        }
    }
    let [b0, b1, b2, _] = bits.to_le_bytes();
    let [l0, l1, l2] = stick(f.left);
    let [r0, r1, r2] = stick(f.right);
    [b0, b1, b2, l0, l1, l2, r0, r1, r2]
}

/// The rumble level (0–255) of one actuator's first sample: the larger
/// of its two 10-bit amplitudes (S3's encoding: the high amplitude in
/// bits 10–19, the low one in bits 30–39). 512 and above is 255: S3
/// limits its amplitude to about 453, and S2's game rumble reaches 275.
/// Unverified: the scale.
pub fn rumble_level(s: &[u8; 5]) -> u8 {
    let high = u16::from(s[1] >> 2) | (u16::from(s[2] & 0x0F) << 6);
    let low = u16::from(s[3] >> 6) | (u16::from(s[4]) << 2);
    // At most 511 * 255 / 511: fits in u8.
    (u32::from(high.max(low).min(511)) * 255 / 511) as u8
}

/// A command is the start of the console's init: `03 0D` (S1: required
/// before the pad sends input reports). The firmware counts these to see
/// whether the console starts over at a wake.
pub fn is_init_start(req: &[u8]) -> bool {
    matches!(req.get(..4), Some(&[cmd::INIT, cmd::REQUEST, _, 0x0D]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_init_start() {
        assert!(is_init_start(&[0x03, 0x91, 0x00, 0x0D, 0x00, 0x08, 0x00, 0x00]));
        // `03 03` (reports on or off), a reply, a short packet.
        assert!(!is_init_start(&[0x03, 0x91, 0x00, 0x03, 0x00, 0x08, 0x00, 0x00]));
        assert!(!is_init_start(&[0x03, 0x01, 0x00, 0x0D]));
        assert!(!is_init_start(&[0x03, 0x91, 0x00]));
    }

    #[test]
    fn local_address_bits() {
        assert_eq!(local_address([0xFF; 6])[0], 0xFE);
        assert_eq!(local_address([0; 6])[0], 0x02);
    }

    #[test]
    fn rumble_scale() {
        assert_eq!(rumble_level(&[0; 5]), 0);
        // High amplitude 0x1FF: s1 bits 2–7 and s2 bits 0–3.
        assert_eq!(rumble_level(&[0, 0xFC, 0x07, 0, 0]), 255);
    }
}
