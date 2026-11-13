//! PS3: a wired DualShock 3 (SIXAXIS), `054C:0268`, for the PlayStation 3
//! (M6 part 1, unverified: design §5.4).
//!
//! # Where each byte comes from
//!
//! No capture of our own exists yet. The values come from these sources,
//! and each value names its source in its comment:
//!
//! - **S1, Linux `drivers/hid/hid-sony.c`** (torvalds/linux, read
//!   2026-11-06): the input report of 49 bytes with ID 1
//!   (`sixaxis_raw_event`), the button usages (`sixaxis_keymap`), L2 and
//!   R2 pressure as elements 8 and 9 of the 39-byte Pointer field
//!   (`sixaxis_mapping`), the battery byte 30, the motion bytes from 41
//!   (`SIXAXIS_INPUT_REPORT_ACC_X_OFFSET`, big endian), the feature
//!   reports 0xF2 (17 bytes, the pad's Bluetooth address at byte 4) and
//!   0xF5 (8 bytes) that make the pad "operational", and the output
//!   report 0x01 (`sixaxis_output_report`). Tag v3.10 gives the size of a
//!   real pad's report descriptor (148 bytes) and its byte 83 (`0x75`);
//!   the current tag checks bytes 23–24 and 37–38 (the 19 buttons).
//! - **S2, GIMX** (matlo, GPLv3; `GIMX-firmwares/EMUPS3/Descriptors.c`,
//!   `emu.c`; `GIMX/shared/gimxcontroller/src/ds3.c`): an adapter that
//!   shows a PC's input to a PS3 as a DualShock 3, in use on the console
//!   since 2014. Its descriptors, its strings, its feature report replies
//!   (marked "Dualshock 3" in `emu.c`, from a real pad) and its default
//!   input report (bytes 29–48). We take the values, not the code.
//! - **S3, vivid** (isage, MIT; `module/src/main.c`, `vivid-private.h`):
//!   a PS Vita plugin that is a DualShock 3 for a PS TV. An independent
//!   second set of the same feature replies and the same report layout.
//! - **S4, `lsusb -v` of a real DualShock 3** (bbs.archlinux.org, topic
//!   150236): the device and configuration descriptors.
//! - GP2040-CE (`src/drivers/ps3`) was read only for the list of
//!   requests a console sends (0x01, 0xEF, 0xF2, 0xF4, 0xF5, 0xF7, 0xF8).
//!   Each value here comes from S1 to S4.
//!
//! S2 and S3 agree byte for byte on the report descriptor (with
//! GP2040-CE), on the input report layout and on the start of each feature
//! reply. Where they differ (byte 4 of 0x01 and 0xEF, the calibration
//! bytes of 0xEF, the status bytes 29–40, all of 0xF7 and 0xF8), the
//! values are S2's, because S2 is the one tested on a PS3. Design §5.4
//! lists each unverified value. The console decides.
//!
//! # The device
//!
//! One HID interface, as a real pad (S4): no vendor interface. The
//! control channel answers on EP0 (vendor requests to the device), as in
//! the Switch (HORI) identity. A second interface is a risk on the PS3,
//! and a real pad has none. No serial string (S4: `iSerialNumber` 0), so
//! a host finds the pad by `Hello` only.
//!
//! # The input report (49 bytes, report ID 1)
//!
//! | Byte | Field |
//! |---|---|
//! | 0 | report ID 1 |
//! | 1 | 0 (S1 drops a report whose byte 1 is 0xFF) |
//! | 2 | Select, L3, R3, Start, Up, Right, Down, Left (bit 0 first) |
//! | 3 | L2, R2, L1, R1, Triangle, Circle, Cross, Square |
//! | 4 | PS (bit 0); bits 1–2 buttons 18–19, not used |
//! | 5 | 0 |
//! | 6–9 | left X, left Y, right X, right Y: 0 left/up, 0x80 centre |
//! | 10–13 | 0 |
//! | 14–25 | pressure: Up, Right, Down, Left, L2, R2, L1, R1, Triangle, Circle, Cross, Square |
//! | 26–28 | 0 |
//! | 29–40 | status: plug, battery, connection, and constants (S2) |
//! | 41–48 | accelerometer X, Y, Z, gyro: 10-bit, big endian (S1) |
//!
//! The S16 is digital: a pressure byte is 0xFF when its button is
//! pressed and 0 when not. L2 and R2 take the frame's analog trigger when
//! the button is not pressed, as the HID gamepad does. Motion is a pad
//! at rest (S2's values).

use crate::Feedback;
use crate::descriptors::{Descriptors, Device, Endpoint, EndpointKind::Interrupt, Interface};
use crate::hid::{self, CLASS_HID, DT_HID};
use padii_core::{Buttons, Dpad, Frame};

/// The input report length, with its ID (S1: `size != 49`).
pub const REPORT_LEN: usize = 49;
/// The input report ID (S1: `rd[0] != 0x01`).
pub const REPORT_ID: u8 = 0x01;
/// The longest feature reply: one 64-byte control packet. A reply is
/// cut to the host's `wLength` (S2 writes `wLength` bytes).
pub const FEATURE_MAX: usize = 64;

/// The feature reports that the pad answers or takes (HID 1.11 §7.2.1,
/// report type 3). Names from S1 and S2; the purpose is known only for
/// 0xF2, 0xF4 and 0xF5.
pub mod feature {
    /// A block of pad constants (S2, S3: `report_01`).
    pub const CONSTANTS: u8 = 0x01;
    /// Calibration; the console writes a selector into byte 6 (S2, S3).
    pub const CALIBRATION: u8 = 0xEF;
    /// The pad's Bluetooth address (S1).
    pub const PAD_ADDRESS: u8 = 0xF2;
    /// Start or stop the reports (S1, Bluetooth: `F4 42 03 00 00`).
    pub const ENABLE: u8 = 0xF4;
    /// The host's Bluetooth address, read and written (S1; sixpair).
    pub const HOST_ADDRESS: u8 = 0xF5;
    /// Unknown, read by the console (S2, S3).
    pub const F7: u8 = 0xF7;
    /// Unknown, read by the console (S2, S3).
    pub const F8: u8 = 0xF8;
}

/// The button bits of bytes 2–4, little endian: usage *n* is bit *n* − 1
/// (S1 `sixaxis_keymap`; S2 `ds3.c`).
pub mod button {
    pub const SELECT: u32 = 1 << 0;
    pub const L3: u32 = 1 << 1;
    pub const R3: u32 = 1 << 2;
    pub const START: u32 = 1 << 3;
    pub const UP: u32 = 1 << 4;
    pub const RIGHT: u32 = 1 << 5;
    pub const DOWN: u32 = 1 << 6;
    pub const LEFT: u32 = 1 << 7;
    pub const L2: u32 = 1 << 8;
    pub const R2: u32 = 1 << 9;
    pub const L1: u32 = 1 << 10;
    pub const R1: u32 = 1 << 11;
    pub const TRIANGLE: u32 = 1 << 12;
    pub const CIRCLE: u32 = 1 << 13;
    pub const CROSS: u32 = 1 << 14;
    pub const SQUARE: u32 = 1 << 15;
    pub const PS: u32 = 1 << 16;
}

/// The report descriptor of a real DualShock 3: 148 bytes (S1 v3.10: the
/// size and `rdesc[83] == 0x75`). The bytes are S2's (`Descriptors.c`);
/// GP2040-CE has the same 148. One input report (ID 1, 48 bytes), one
/// output report (ID 1, 48 bytes) and feature reports 1, 2, 0xEE and
/// 0xEF (48 bytes each). Items: HID 1.11 §6.2.2.
#[rustfmt::skip]
pub const REPORT_DESCRIPTOR: &[u8] = &[
    0x05, 0x01,       // Usage Page (Generic Desktop)
    0x09, 0x04,       // Usage (Joystick)
    0xA1, 0x01,       // Collection (Application)
    0xA1, 0x02,       //   Collection (Logical)
    0x85, 0x01,       //     Report ID (1)
    // Byte 1: a constant byte.
    0x75, 0x08,       //     Report Size (8)
    0x95, 0x01,       //     Report Count (1)
    0x15, 0x00,       //     Logical Minimum (0)
    0x26, 0xFF, 0x00, //     Logical Maximum (255)
    0x81, 0x03,       //     Input (Constant, Variable)
    // Bytes 2-4: 19 buttons, then 13 constant bits.
    0x75, 0x01,       //     Report Size (1)
    0x95, 0x13,       //     Report Count (19)
    0x15, 0x00,       //     Logical Minimum (0)
    0x25, 0x01,       //     Logical Maximum (1)
    0x35, 0x00,       //     Physical Minimum (0)
    0x45, 0x01,       //     Physical Maximum (1)
    0x05, 0x09,       //     Usage Page (Button)
    0x19, 0x01,       //     Usage Minimum (1)
    0x29, 0x13,       //     Usage Maximum (19)
    0x81, 0x02,       //     Input (Data, Variable, Absolute)
    0x75, 0x01,       //     Report Size (1)
    0x95, 0x0D,       //     Report Count (13)
    0x06, 0x00, 0xFF, //     Usage Page (Vendor Defined 0xFF00)
    0x81, 0x03,       //     Input (Constant, Variable)
    // Bytes 6-9: the sticks.
    0x15, 0x00,       //     Logical Minimum (0)
    0x26, 0xFF, 0x00, //     Logical Maximum (255)
    0x05, 0x01,       //     Usage Page (Generic Desktop)
    0x09, 0x01,       //     Usage (Pointer)
    0xA1, 0x00,       //     Collection (Physical)
    0x75, 0x08,       //       Report Size (8)
    0x95, 0x04,       //       Report Count (4)
    0x35, 0x00,       //       Physical Minimum (0)
    0x46, 0xFF, 0x00, //       Physical Maximum (255)
    0x09, 0x30,       //       Usage (X)
    0x09, 0x31,       //       Usage (Y)
    0x09, 0x32,       //       Usage (Z)
    0x09, 0x35,       //       Usage (Rz)
    0x81, 0x02,       //       Input (Data, Variable, Absolute)
    0xC0,             //     End Collection
    // Bytes 10-48: 39 bytes (pressure, status, motion).
    0x05, 0x01,       //     Usage Page (Generic Desktop)
    0x75, 0x08,       //     Report Size (8)  <- byte 83 (S1 v3.10)
    0x95, 0x27,       //     Report Count (39)
    0x09, 0x01,       //     Usage (Pointer)
    0x81, 0x02,       //     Input (Data, Variable, Absolute)
    // Output report 1: 48 bytes (rumble, LEDs).
    0x75, 0x08,       //     Report Size (8)
    0x95, 0x30,       //     Report Count (48)
    0x09, 0x01,       //     Usage (Pointer)
    0x91, 0x02,       //     Output (Data, Variable, Absolute)
    // Feature report 1: 48 bytes.
    0x75, 0x08,       //     Report Size (8)
    0x95, 0x30,       //     Report Count (48)
    0x09, 0x01,       //     Usage (Pointer)
    0xB1, 0x02,       //     Feature (Data, Variable, Absolute)
    0xC0,             //   End Collection
    0xA1, 0x02,       //   Collection (Logical)
    0x85, 0x02,       //     Report ID (2)
    0x75, 0x08,       //     Report Size (8)
    0x95, 0x30,       //     Report Count (48)
    0x09, 0x01,       //     Usage (Pointer)
    0xB1, 0x02,       //     Feature (Data, Variable, Absolute)
    0xC0,             //   End Collection
    0xA1, 0x02,       //   Collection (Logical)
    0x85, 0xEE,       //     Report ID (238)
    0x75, 0x08,       //     Report Size (8)
    0x95, 0x30,       //     Report Count (48)
    0x09, 0x01,       //     Usage (Pointer)
    0xB1, 0x02,       //     Feature (Data, Variable, Absolute)
    0xC0,             //   End Collection
    0xA1, 0x02,       //   Collection (Logical)
    0x85, 0xEF,       //     Report ID (239)
    0x75, 0x08,       //     Report Size (8)
    0x95, 0x30,       //     Report Count (48)
    0x09, 0x01,       //     Usage (Pointer)
    0xB1, 0x02,       //     Feature (Data, Variable, Absolute)
    0xC0,             //   End Collection
    0xC0,             // End Collection
];

const HID_DESCRIPTOR: [u8; 7] = hid::class_descriptor(REPORT_DESCRIPTOR.len());

/// S4: `bcdUSB` 2.00, class at the interface, EP0 64 bytes, release
/// 1.00, strings 1 and 2, no serial; bus powered, 500 mA. The strings
/// are S2's.
const DEVICE: Device = Device {
    usb_version: 0x0200,
    class: 0x00,
    subclass: 0x00,
    protocol: 0x00,
    max_packet_size_0: 64,
    vendor_id: 0x054C,
    product_id: 0x0268,
    release: 0x0100,
    manufacturer: "Sony",
    product: "PLAYSTATION(R)3 Controller",
    serial: "",
    max_power_ma: 500,
    self_powered: false,
    remote_wakeup: false,
};

/// One HID interface (not boot), interrupt OUT 2 then IN 1, 64 bytes,
/// `bInterval` 1, in S4's order.
const PAD: Interface = Interface {
    class: CLASS_HID,
    subclass: 0,
    protocol: 0,
    string: None,
    class_descriptors: &[(DT_HID, &HID_DESCRIPTOR)],
    endpoints: &[
        Endpoint { address: 0x02, kind: Interrupt, max_packet_size: 64, interval: 1 },
        Endpoint { address: 0x81, kind: Interrupt, max_packet_size: 64, interval: 1 },
    ],
};

pub const DESCRIPTORS: Descriptors =
    Descriptors { device: DEVICE, interfaces: &[PAD], ms_os_20: None, webusb: false, iads: false };

/// Logical button to PS3 bit. Misc1 (Capture) has no DualShock 3
/// button: it stays released.
const BUTTONS: [(Buttons, u32); 13] = [
    (Buttons::SOUTH, button::CROSS),
    (Buttons::EAST, button::CIRCLE),
    (Buttons::WEST, button::SQUARE),
    (Buttons::NORTH, button::TRIANGLE),
    (Buttons::TL, button::L1),
    (Buttons::TR, button::R1),
    (Buttons::TL2, button::L2),
    (Buttons::TR2, button::R2),
    (Buttons::SELECT, button::SELECT),
    (Buttons::START, button::START),
    (Buttons::THUMBL, button::L3),
    (Buttons::THUMBR, button::R3),
    (Buttons::MODE, button::PS),
];

/// Bytes 29–48 of a report: the status and motion of a wired pad at
/// rest. S2's default report (`ds3.c`): byte 29 `0x03` ("not
/// charging"), 30 `0x05` ("fully charged"; S1 reads 5 as 100 %), 31
/// `0x10` ("cable plugged in, no rumble"), 36–40 `02 FF 77 01 80`
/// (unknown; S3 has `77 01` at 38–39 too), then accelerometer X, Y at
/// 512, Z at 400, and the gyro at 512 (10-bit, big endian).
const STATUS_AND_MOTION: [u8; 20] = [
    0x03, 0x05, 0x10, 0x00, 0x00, 0x00, 0x00, 0x02, 0xFF, 0x77, 0x01, 0x80, // 29-40
    0x02, 0x00, 0x02, 0x00, 0x01, 0x90, 0x02, 0x00, // 41-48
];

/// Encodes a frame as the 49-byte input report.
pub fn encode(f: &Frame) -> [u8; REPORT_LEN] {
    let mut bits = BUTTONS.iter().filter(|(b, _)| f.buttons.contains(*b)).fold(0u32, |acc, (_, s)| acc | s);
    for (d, bit) in
        [(Dpad::UP, button::UP), (Dpad::RIGHT, button::RIGHT), (Dpad::DOWN, button::DOWN), (Dpad::LEFT, button::LEFT)]
    {
        if f.dpad.contains(d) {
            bits |= bit;
        }
    }
    let full = |b: u32| if bits & b != 0 { 0xFF } else { 0 };
    let l2 = if bits & button::L2 != 0 { 0xFF } else { f.left_trigger };
    let r2 = if bits & button::R2 != 0 { 0xFF } else { f.right_trigger };
    let [b2, b3, b4, _] = bits.to_le_bytes();
    let mut r = [0u8; REPORT_LEN];
    r[0] = REPORT_ID;
    r[2..5].copy_from_slice(&[b2, b3, b4]);
    r[6..10].copy_from_slice(&[
        hid::axis8(f.left.0),
        hid::axis8(f.left.1),
        hid::axis8(f.right.0),
        hid::axis8(f.right.1),
    ]);
    r[14..26].copy_from_slice(&[
        full(button::UP),
        full(button::RIGHT),
        full(button::DOWN),
        full(button::LEFT),
        l2,
        r2,
        full(button::L1),
        full(button::R1),
        full(button::TRIANGLE),
        full(button::CIRCLE),
        full(button::CROSS),
        full(button::SQUARE),
    ]);
    r[29..].copy_from_slice(&STATUS_AND_MOTION);
    r
}

// The feature replies. Each is the start of S2's reply (its "Dualshock
// 3" arrays in `emu.c`); the rest of the 64 bytes is 0. S2's longer
// arrays repeat bytes of its 0x01 reply after these lengths: they are
// left out.

/// 0x01 (S2). S3 agrees except byte 4 (`0x0B`).
const CONSTANTS_REPLY: [u8; 44] = [
    0x00, 0x01, 0x04, 0x00, 0x07, 0x0C, 0x01, 0x02, 0x18, 0x18, 0x18, 0x18, 0x09, 0x0A, 0x10, 0x11, 0x12, 0x13, 0x00,
    0x00, 0x00, 0x00, 0x04, 0x00, 0x02, 0x02, 0x02, 0x02, 0x00, 0x00, 0x00, 0x04, 0x04, 0x04, 0x04, 0x00, 0x00, 0x04,
    0x00, 0x01, 0x02, 0x07, 0x00, 0x17,
];

/// 0xF2, 17 bytes (S1's length): `F2 FF FF 00`, the pad's address at
/// 4–9 (S1), then `00 03 50 81 D8 01 8A` (S2; S3 has `8B` last).
const PAD_ADDRESS_REPLY: [u8; 17] =
    [0xF2, 0xFF, 0xFF, 0x00, 0, 0, 0, 0, 0, 0, 0x00, 0x03, 0x50, 0x81, 0xD8, 0x01, 0x8A];

/// 0xEF (S2): byte 7 is the selector the console wrote last; 17–20 are
/// one pad's calibration (S3 has other numbers there).
const CALIBRATION_REPLY: [u8; 49] = [
    0x00, 0xEF, 0x04, 0x00, 0x07, 0x03, 0x01, 0xB0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x6B,
    0x02, 0x68, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x05,
];

/// 0xF7 (S2; S3 differs).
const F7_REPLY: [u8; 49] = [
    0x01, 0x04, 0xC4, 0x02, 0xD6, 0x01, 0xEE, 0xFF, 0x14, 0x13, 0x01, 0x02, 0xC4, 0x01, 0xD6, 0x00, 0x00, 0x02, 0x02,
    0x02, 0x00, 0x03, 0x00, 0x00, 0x02, 0x00, 0x00, 0x02, 0x62, 0x01, 0x02, 0x01, 0x5E, 0x00, 0x32, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x05,
];

/// 0xF8 (S2: `00 01 00 00`, then 0xEF's bytes with the selector at 7;
/// S2 asks "necessary??". S3 has `00 02 00 00`).
const F8_REPLY: [u8; 49] = [
    0x00, 0x01, 0x00, 0x00, 0x07, 0x03, 0x01, 0xB0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x6B,
    0x02, 0x68, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x05,
];

/// The selector of 0xEF before the console writes one: S2's captured
/// value.
const DEFAULT_SELECTOR: u8 = 0xB0;

/// The feature reports' state: the addresses and the 0xEF selector. On
/// core 0's EP0 handler; no flash. A power-on clears it; a bus reset
/// keeps it, as a pad that stays powered does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Features {
    pad_address: [u8; 6],
    host_address: [u8; 6],
    selector: u8,
}

impl Features {
    /// `pad_address` in the order it is written (the first byte is the
    /// most significant: S1 reverses it into its `mac_address`).
    pub const fn new(pad_address: [u8; 6]) -> Self {
        Self { pad_address, host_address: [0; 6], selector: DEFAULT_SELECTOR }
    }

    /// The host's address that the console wrote with 0xF5 (zeros
    /// before).
    pub const fn host_address(&self) -> [u8; 6] {
        self.host_address
    }

    /// The reply to GET_REPORT of feature report `id`, in `out`: its
    /// length, at most [`FEATURE_MAX`]; the caller cuts it to `wLength`.
    /// `None` for a report the pad does not answer (the caller stalls,
    /// as S2 does).
    pub fn get(&self, id: u8, out: &mut [u8; FEATURE_MAX]) -> Option<usize> {
        *out = [0; FEATURE_MAX];
        let put = |out: &mut [u8; FEATURE_MAX], bytes: &[u8]| out[..bytes.len()].copy_from_slice(bytes);
        match id {
            feature::CONSTANTS => put(out, &CONSTANTS_REPLY),
            feature::PAD_ADDRESS => {
                put(out, &PAD_ADDRESS_REPLY);
                out[4..10].copy_from_slice(&self.pad_address);
            }
            // S1 and sixpair: 8 bytes, `01 00` and the host's address.
            feature::HOST_ADDRESS => {
                out[0] = 0x01;
                out[2..8].copy_from_slice(&self.host_address);
            }
            feature::CALIBRATION => {
                put(out, &CALIBRATION_REPLY);
                out[7] = self.selector;
            }
            feature::F7 => put(out, &F7_REPLY),
            feature::F8 => {
                put(out, &F8_REPLY);
                out[7] = self.selector;
            }
            _ => return None,
        }
        Some(FEATURE_MAX)
    }

    /// SET_REPORT of feature report `id` with `data` (no report ID in
    /// front; S2 and S3 read the bytes at these offsets). 0xF5: the
    /// host's address at 2–7. 0xEF: the selector at byte 6. Every other
    /// report (0xF4 among them) is taken and dropped, as S2 does.
    pub fn set(&mut self, id: u8, data: &[u8]) {
        match id {
            feature::HOST_ADDRESS => {
                if let Some(a) = data.get(2..8) {
                    self.host_address.copy_from_slice(a);
                }
            }
            feature::CALIBRATION => {
                if let Some(&s) = data.get(6) {
                    self.selector = s;
                }
            }
            _ => {}
        }
    }
}

/// The output report 0x01 (SET_REPORT, report type 2) as feedback: the
/// rumble and the player LEDs. The data has no report ID in front: S1
/// sends it so (`HID_QUIRK_SKIP_OUTPUT_REPORT_ID`), and S3 reads the
/// console's LED mask at byte 9. Layout (S1 `sixaxis_output_report`,
/// less its ID): byte 1 right motor time, 2 right motor on/off, 3 left
/// motor time, 4 left motor force, 9 the LED mask (LED 1 is `0x02`). The
/// right motor is on or off: on is full. The LEDs are the four bits as 1
/// to 4. `None` for a report too short.
pub fn feedback(data: &[u8]) -> Option<Feedback> {
    let [_, _, right_on, _, left_force, _, _, _, _, leds, ..] = *data else { return None };
    let right = if right_on != 0 { 0xFF } else { 0 };
    Some(Feedback { rumble: Some((left_force, right)), led: Some((leds >> 1) & 0x0F) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_output_reports_give_nothing() {
        assert_eq!(feedback(&[0; 9]), None);
        assert_eq!(feedback(&[]), None);
    }

    #[test]
    fn unknown_features_stall() {
        let f = Features::new([1, 2, 3, 4, 5, 6]);
        let mut out = [0; FEATURE_MAX];
        for id in [0x00, 0x02, 0xEE, feature::ENABLE, 0xF0] {
            assert_eq!(f.get(id, &mut out), None, "{id:#x}");
        }
    }
}
