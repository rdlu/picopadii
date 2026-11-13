//! Switch Pro: the Nintendo Switch Pro Controller on USB, `057E:2009`
//! (M4; the IDs are borrowed like the Xbox ones, owner 2026-10-27).
//!
//! The Switch takes this pad only after a handshake: USB commands
//! (output report `0x80`), then subcommands (output report `0x01`) that
//! ask for the device info, reads of the controller's SPI flash (the
//! stick calibration, the colours), the report mode, the player lights
//! and the rumble. This module is that conversation as a pure state
//! machine: [`SwitchPro::output`] takes the bytes the host sent, and
//! [`SwitchPro::next_report`] gives the bytes to send next. It has no
//! timers and no USB stack; the firmware calls it from its USB tasks.
//!
//! # Sources
//!
//! - **The capture** (the oracle for the descriptors): tmk, "Nintendo
//!   Switch Pro Controller USB descriptor" (gist `tmk/9725596c…`,
//!   `ProCon.desc`): `lsusb -v` and a raw descriptor dump of a real Pro
//!   Controller. The device, configuration and report descriptors below
//!   are its bytes; `tests/fixtures/switch-pro-tmk.bin` keeps them.
//! - **RE notes**: dekuNukem et al., `Nintendo_Switch_Reverse_Engineering`
//!   (GitHub): `USB-HID-Notes.md` (the `0x80` commands),
//!   `bluetooth_hid_notes.md` (the report layouts, the rumble bytes),
//!   `bluetooth_hid_subcommands_notes.md` (the subcommands),
//!   `spi_flash_notes.md` (the SPI map and the calibration format),
//!   `rumble_data_table.md` (the amplitude table).
//! - **The Linux kernel**, `drivers/hid/hid-nintendo.c`: an independent
//!   host. Its USB init (`joycon_init`: `80 02`, `80 03`, `80 02`, `80 04`
//!   with no reply expected, then subcommands `02`, `10`, `40`, `03`,
//!   `48`), its reply matching (`joycon_ctlr_handle_event`: `0x81` with
//!   the command; `0x21` with the subcommand ID at byte 14), the
//!   calibration parser (`joycon_read_stick_calibration`), the stick Y
//!   sign (`joycon_parse_report`: up is a larger raw value) and its copy
//!   of the amplitude table (`joycon_rumble_amplitudes`).
//!
//! No code comes from another firmware. Values marked **"spec: RE notes,
//! to check against a capture"** have no source other than the RE notes;
//! the owner's 8BitDo pads in Switch mode give the captures later
//! (`docs/m4-plan.md`, part A).
//!
//! # The reports (64 bytes on the interrupt endpoints, the ID first)
//!
//! The report descriptor declares 63-byte vendor reports; their content
//! is the RE notes' "standard input report":
//!
//! | Byte | Field |
//! |---|---|
//! | 0 | report ID: `0x30` full mode, `0x21` subcommand reply, `0x81` USB reply |
//! | 1 | timer, +1 for each report |
//! | 2 | battery (high nibble) and connection (low nibble) |
//! | 3 | right: Y, X, B, A, SR, SL, R, ZR (bit 0 first) |
//! | 4 | shared: Minus, Plus, R-stick, L-stick, Home, Capture, –, grip |
//! | 5 | left: Down, Up, Right, Left, SR, SL, L, ZL |
//! | 6–8, 9–11 | left and right stick, two 12-bit values (X, Y) each |
//! | 12 | vibrator report byte |
//! | 13–48 | `0x30`: the IMU, 3 samples (zeros, but the added controller's in the merge); `0x21`: ACK, subcommand ID, up to 35 bytes of data |
//!
//! The logical buttons go by position, as in the HORI identity: South is
//! B, East is A, West is Y, North is X.

pub mod decode;
pub mod host;
mod rumble;
mod spi;

pub use rumble::{NEUTRAL as NEUTRAL_RUMBLE, amplitude_level, rumble_bytes, rumble_level};
pub use spi::{Calibration, STICK_CENTER_RAW, STICK_RANGE_RAW, read as spi_read, read_with as spi_read_with, unpack};

use crate::Feedback;
use crate::descriptors::{Descriptors, Device, Endpoint, EndpointKind::Interrupt, Interface};
use crate::hid::{CLASS_HID, DT_HID};
use padii_core::{Buttons, Dpad, Frame};

/// Every report, in and out, is 64 bytes with its ID.
pub const REPORT_LEN: usize = 64;

/// The input report IDs.
pub mod input {
    /// Standard full mode: the state and the IMU (RE notes).
    pub const FULL: u8 = 0x30;
    /// A subcommand reply with the state.
    pub const SUBCMD_REPLY: u8 = 0x21;
    /// A reply to a `0x80` USB command (`USB-HID-Notes.md`).
    pub const USB_REPLY: u8 = 0x81;
}

/// The output report IDs (`bluetooth_hid_notes.md`, `USB-HID-Notes.md`).
pub mod output {
    /// Rumble and a subcommand.
    pub const RUMBLE_AND_SUBCMD: u8 = 0x01;
    /// Rumble only.
    pub const RUMBLE: u8 = 0x10;
    /// A USB command (`80 xx`).
    pub const USB_CMD: u8 = 0x80;
}

/// The `0x80` USB commands (`USB-HID-Notes.md`).
pub mod usb_cmd {
    pub const STATUS: u8 = 0x01;
    pub const HANDSHAKE: u8 = 0x02;
    pub const BAUD_3M: u8 = 0x03;
    pub const NO_TIMEOUT: u8 = 0x04;
    pub const TIMEOUT: u8 = 0x05;
}

/// The subcommands this identity knows (`bluetooth_hid_subcommands_notes.md`).
pub mod subcmd {
    pub const STATE: u8 = 0x00;
    pub const PAIRING: u8 = 0x01;
    pub const DEVICE_INFO: u8 = 0x02;
    pub const REPORT_MODE: u8 = 0x03;
    pub const TRIGGER_TIME: u8 = 0x04;
    pub const LOW_POWER: u8 = 0x08;
    pub const SPI_READ: u8 = 0x10;
    pub const SPI_WRITE: u8 = 0x11;
    pub const SPI_ERASE: u8 = 0x12;
    pub const MCU_CONFIG: u8 = 0x21;
    pub const MCU_STATE: u8 = 0x22;
    pub const PLAYER_LIGHTS: u8 = 0x30;
    pub const GET_PLAYER_LIGHTS: u8 = 0x31;
    pub const HOME_LIGHT: u8 = 0x38;
    pub const IMU: u8 = 0x40;
    pub const IMU_SENSITIVITY: u8 = 0x41;
    pub const VIBRATION: u8 = 0x48;
    pub const VOLTAGE: u8 = 0x50;
}

/// The report descriptor of a real Pro Controller, 203 bytes (the
/// capture, `ProCon.desc`). The items are as the capture's parse gives
/// them: report `0x30` declares buttons, four 16-bit axes and a hat, but
/// the console and Linux read the RE notes' layout (module comment), not
/// these fields.
#[rustfmt::skip]
pub const REPORT_DESCRIPTOR: &[u8] = &[
    0x05, 0x01,                   // Usage Page (Generic Desktop)
    0x15, 0x00,                   // Logical Minimum (0)
    0x09, 0x04,                   // Usage (Joystick)
    0xA1, 0x01,                   // Collection (Application)
    0x85, 0x30,                   //   Report ID (0x30)
    0x05, 0x01,                   //   Usage Page (Generic Desktop)
    0x05, 0x09,                   //   Usage Page (Button)
    0x19, 0x01,                   //   Usage Minimum (1)
    0x29, 0x0A,                   //   Usage Maximum (10)
    0x15, 0x00,                   //   Logical Minimum (0)
    0x25, 0x01,                   //   Logical Maximum (1)
    0x75, 0x01,                   //   Report Size (1)
    0x95, 0x0A,                   //   Report Count (10)
    0x55, 0x00,                   //   Unit Exponent (0)
    0x65, 0x00,                   //   Unit (None)
    0x81, 0x02,                   //   Input (Data, Variable, Absolute)
    0x05, 0x09,                   //   Usage Page (Button)
    0x19, 0x0B,                   //   Usage Minimum (11)
    0x29, 0x0E,                   //   Usage Maximum (14)
    0x15, 0x00,                   //   Logical Minimum (0)
    0x25, 0x01,                   //   Logical Maximum (1)
    0x75, 0x01,                   //   Report Size (1)
    0x95, 0x04,                   //   Report Count (4)
    0x81, 0x02,                   //   Input (Data, Variable, Absolute)
    0x75, 0x01,                   //   Report Size (1)
    0x95, 0x02,                   //   Report Count (2)
    0x81, 0x03,                   //   Input (Constant, Variable)
    0x0B, 0x01, 0x00, 0x01, 0x00, //   Usage (Generic Desktop: Pointer)
    0xA1, 0x00,                   //   Collection (Physical)
    0x0B, 0x30, 0x00, 0x01, 0x00, //     Usage (X)
    0x0B, 0x31, 0x00, 0x01, 0x00, //     Usage (Y)
    0x0B, 0x32, 0x00, 0x01, 0x00, //     Usage (Z)
    0x0B, 0x35, 0x00, 0x01, 0x00, //     Usage (Rz)
    0x15, 0x00,                   //     Logical Minimum (0)
    0x27, 0xFF, 0xFF, 0x00, 0x00, //     Logical Maximum (65535)
    0x75, 0x10,                   //     Report Size (16)
    0x95, 0x04,                   //     Report Count (4)
    0x81, 0x02,                   //     Input (Data, Variable, Absolute)
    0xC0,                         //   End Collection
    0x0B, 0x39, 0x00, 0x01, 0x00, //   Usage (Hat Switch)
    0x15, 0x00,                   //   Logical Minimum (0)
    0x25, 0x07,                   //   Logical Maximum (7)
    0x35, 0x00,                   //   Physical Minimum (0)
    0x46, 0x3B, 0x01,             //   Physical Maximum (315)
    0x65, 0x14,                   //   Unit (English Rotation: degrees)
    0x75, 0x04,                   //   Report Size (4)
    0x95, 0x01,                   //   Report Count (1)
    0x81, 0x02,                   //   Input (Data, Variable, Absolute)
    0x05, 0x09,                   //   Usage Page (Button)
    0x19, 0x0F,                   //   Usage Minimum (15)
    0x29, 0x12,                   //   Usage Maximum (18)
    0x15, 0x00,                   //   Logical Minimum (0)
    0x25, 0x01,                   //   Logical Maximum (1)
    0x75, 0x01,                   //   Report Size (1)
    0x95, 0x04,                   //   Report Count (4)
    0x81, 0x02,                   //   Input (Data, Variable, Absolute)
    0x75, 0x08,                   //   Report Size (8)
    0x95, 0x34,                   //   Report Count (52)
    0x81, 0x03,                   //   Input (Constant, Variable)
    0x06, 0x00, 0xFF,             //   Usage Page (Vendor Defined 0xFF00)
    0x85, 0x21,                   //   Report ID (0x21)
    0x09, 0x01,                   //   Usage (1)
    0x75, 0x08,                   //   Report Size (8)
    0x95, 0x3F,                   //   Report Count (63)
    0x81, 0x03,                   //   Input (Constant, Variable)
    0x85, 0x81,                   //   Report ID (0x81)
    0x09, 0x02,                   //   Usage (2)
    0x75, 0x08,                   //   Report Size (8)
    0x95, 0x3F,                   //   Report Count (63)
    0x81, 0x03,                   //   Input (Constant, Variable)
    0x85, 0x01,                   //   Report ID (0x01)
    0x09, 0x03,                   //   Usage (3)
    0x75, 0x08,                   //   Report Size (8)
    0x95, 0x3F,                   //   Report Count (63)
    0x91, 0x83,                   //   Output (Constant, Variable, Volatile)
    0x85, 0x10,                   //   Report ID (0x10)
    0x09, 0x04,                   //   Usage (4)
    0x75, 0x08,                   //   Report Size (8)
    0x95, 0x3F,                   //   Report Count (63)
    0x91, 0x83,                   //   Output (Constant, Variable, Volatile)
    0x85, 0x80,                   //   Report ID (0x80)
    0x09, 0x05,                   //   Usage (5)
    0x75, 0x08,                   //   Report Size (8)
    0x95, 0x3F,                   //   Report Count (63)
    0x91, 0x83,                   //   Output (Constant, Variable, Volatile)
    0x85, 0x82,                   //   Report ID (0x82)
    0x09, 0x06,                   //   Usage (6)
    0x75, 0x08,                   //   Report Size (8)
    0x95, 0x3F,                   //   Report Count (63)
    0x91, 0x83,                   //   Output (Constant, Variable, Volatile)
    0xC0,                         // End Collection
];

const HID_DESCRIPTOR: [u8; 7] = crate::hid::class_descriptor(REPORT_DESCRIPTOR.len());

/// The serial number string of the capture. The alternative to
/// [`SERIAL`], if the console wants it (`docs/m4-plan.md`, part A).
pub const CAPTURE_SERIAL: &str = "000000000001";

/// The serial number string: the channel's passive mark (padii-proto
/// `usb::SERIAL_MARK`), as in the Xbox identity, so that padctl and
/// gamepadii find the pad before a request. Provisional (owner decision
/// 3 of `docs/m4-plan.md`): [`CAPTURE_SERIAL`] is the alternative. Only
/// the string differs; iSerialNumber stays 3.
pub const SERIAL: &str = "PADP";

/// The capture's device: `bcdDevice` 2.10, remote wakeup, 500 mA.
const DEVICE: Device = Device {
    usb_version: 0x0200,
    class: 0x00,
    subclass: 0x00,
    protocol: 0x00,
    max_packet_size_0: 64,
    vendor_id: 0x057E,
    product_id: 0x2009,
    release: 0x0210,
    manufacturer: "Nintendo Co., Ltd.",
    product: "Pro Controller",
    serial: SERIAL,
    max_power_ma: 500,
    self_powered: false,
    remote_wakeup: true,
};

/// One HID interface, interrupt IN 1 and OUT 1, 64 bytes, 8 ms (the
/// capture). There is no room for the channel's vendor interface: a real
/// Pro Controller has one interface only, so the channel stays on EP0, as
/// in the Xbox mode.
const PAD: Interface = Interface {
    class: CLASS_HID,
    subclass: 0,
    protocol: 0,
    string: None,
    class_descriptors: &[(DT_HID, &HID_DESCRIPTOR)],
    endpoints: &[
        Endpoint { address: 0x81, kind: Interrupt, max_packet_size: 64, interval: 8 },
        Endpoint { address: 0x01, kind: Interrupt, max_packet_size: 64, interval: 8 },
    ],
};

pub const DESCRIPTORS: Descriptors =
    Descriptors { device: DEVICE, interfaces: &[PAD], ms_os_20: None, webusb: false, iads: false };

/// The Switch button bits of bytes 3, 4 and 5 as one little-endian value
/// (`bluetooth_hid_notes.md`, "Standard input report - buttons"; the
/// kernel's `JC_BTN_*` agree).
pub mod button {
    pub const Y: u32 = 1 << 0;
    pub const X: u32 = 1 << 1;
    pub const B: u32 = 1 << 2;
    pub const A: u32 = 1 << 3;
    pub const R: u32 = 1 << 6;
    pub const ZR: u32 = 1 << 7;
    pub const MINUS: u32 = 1 << 8;
    pub const PLUS: u32 = 1 << 9;
    pub const RSTICK: u32 = 1 << 10;
    pub const LSTICK: u32 = 1 << 11;
    pub const HOME: u32 = 1 << 12;
    pub const CAPTURE: u32 = 1 << 13;
    pub const DOWN: u32 = 1 << 16;
    pub const UP: u32 = 1 << 17;
    pub const RIGHT: u32 = 1 << 18;
    pub const LEFT: u32 = 1 << 19;
    pub const L: u32 = 1 << 22;
    pub const ZL: u32 = 1 << 23;
}

/// Logical button to Switch bit.
const BUTTONS: [(Buttons, u32); 14] = [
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
];

/// Byte 2: battery full (8) and not charging in the high nibble; in the
/// low nibble, a Pro Controller (bits 1–2: 0) on USB power (bit 0).
/// Spec: RE notes, to check against a capture.
pub const BATTERY_CONNECTION: u8 = 0x81;

/// Byte 12, the vibrator report: the first sample value of the RE notes.
/// Spec: RE notes, to check against a capture.
pub const VIBRATOR_REPORT: u8 = 0x70;

/// The firmware version in the device info: the RE notes' sample, 3.72.
/// Spec: RE notes, to check against a capture.
pub const FIRMWARE_VERSION: [u8; 2] = [0x03, 0x48];

/// The controller type in the device info, the `81 01` reply and SPI
/// `0x6012`: 3 is the Pro Controller (RE notes; the kernel's
/// `JOYCON_CTLR_TYPE_PRO`).
pub const CONTROLLER_TYPE: u8 = 0x03;

/// The battery voltage of subcommand `0x50`: 1680, the top of the RE
/// notes' "full" range. Spec: RE notes, to check against a capture.
pub const VOLTAGE: u16 = 0x0690;

/// The player lights of subcommand `0x30`: bits 0–3 on, bits 4–7
/// flashing (`bluetooth_hid_subcommands_notes.md`; "On overrides
/// flashing"; on USB a flashing light shows as on).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct PlayerLights(pub u8);

impl PlayerLights {
    /// The lights that are on, bits 0–3.
    pub const fn on(self) -> u8 {
        self.0 & 0x0F
    }

    /// The lights that flash and are not on, bits 0–3.
    pub const fn flashing(self) -> u8 {
        (self.0 >> 4) & !self.0 & 0x0F
    }

    /// The lights that show, as on USB: on or flashing.
    pub const fn shown(self) -> u8 {
        (self.0 | self.0 >> 4) & 0x0F
    }
}

/// The pad's Bluetooth address from a board's 8-byte unique ID (the
/// flash's): its last six bytes, the first two folded in by XOR, as a
/// locally administered unicast address (bit 1 of the first byte on, bit
/// 0 off). Two pads then differ, and the address is no vendor's.
/// Provisional (owner decision 6 of `docs/m4-plan.md`).
pub const fn address_from_uid(uid: [u8; 8]) -> [u8; 6] {
    let [u0, u1, u2, u3, u4, u5, u6, u7] = uid;
    [((u2 ^ u0) | 0x02) & !0x01, u3 ^ u1, u4, u5, u6, u7]
}

/// The reply that waits for the IN endpoint.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pending {
    /// `81 cmd`, and for the status command the type and the MAC.
    Usb(u8),
    /// A `0x21` report: ACK byte, subcommand ID, data.
    Subcmd { ack: u8, id: u8, data: [u8; SUBCMD_DATA_LEN], len: u8 },
    /// An SPI read (subcommand `0x10`): its bytes are read when the reply
    /// goes, so that the relay's calibration can still come (2026-11-08).
    Spi { addr: u32, len: u8 },
}

/// What the input reports carry (2026-11-08, M6 part 3 step 2a).
#[derive(Clone, Copy, Debug)]
pub enum Source<'a> {
    /// The pad's own keys.
    Keys(&'a Frame),
    /// The relay: a controller's full report (`0x30`, 64 bytes) as it
    /// came, or `None` for a neutral report; and its calibration for the
    /// SPI reads.
    Relay { report: Option<&'a [u8; REPORT_LEN]>, cal: &'a Calibration },
    /// The merge (owner, 2026-11-13): the pad's frame, with the added
    /// controller's buttons and sticks in it, and the controller's three
    /// IMU samples (bytes 13 to 48 of its full report) as they came.
    /// `None`: no IMU (zeros). The IMU goes only while the host has it on
    /// (subcommand `40 01`).
    Merge { frame: &'a Frame, imu: Option<&'a [u8; IMU_LEN]> },
}

/// The IMU block of a full report: bytes 13 to 48, three samples of
/// accel X, Y, Z and gyro X, Y, Z (i16 LE each).
pub const IMU_LEN: usize = decode::IMU_SAMPLES * decode::IMU_SAMPLE_LEN;

/// The reply data to subcommand `21` (the MCU configuration), bytes
/// 15–48 of the `0x21` report: the MCU's state `01 00 FF 00 08 00 1B
/// 01`, zeros, and at byte 48 the CRC-8 (polynomial `0x07`) of bytes
/// 15–47.
///
/// **Provisional, to check with the stage 2 capture** (2026-11-11,
/// `docs/m6-plan.md`, "Stage 2"). No capture of a genuine Pro
/// Controller has these bytes yet. Source: the joycontrol project
/// (`protocol.py`, `_command_set_nfc_ir_mcu_config`), a Switch
/// controller emulator that a Switch accepts. The RE notes give the
/// ACK `0xA0`, the length 34 and the CRC-8 of the MCU data. Before
/// 2026-11-11 the pad sent 34 zero bytes, and a Switch 1 sent `21 21`
/// again each 16 ms (the capture round, stage 1).
pub const MCU_CONFIG_REPLY: [u8; 34] = [
    0x01, 0x00, 0xFF, 0x00, 0x08, 0x00, 0x1B, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0xC8,
];

/// The subcommand reply data, bytes 15–49 of a `0x21` report.
pub const SUBCMD_DATA_LEN: usize = 35;
const SUBCMD_DATA_AT: usize = 15;

/// The Switch Pro identity's state: what the host asked for, and the
/// reply that waits. One from power-on; [`Self::bus_reset`] at a bus
/// reset keeps it.
#[derive(Clone, Debug)]
pub struct SwitchPro {
    /// The Bluetooth address that the pad reports, in display order.
    mac: [u8; 6],
    timer: u8,
    /// The pad sends full reports without a request: after `80 04` or
    /// after subcommand `03 30`.
    streaming: bool,
    mode: u8,
    imu: bool,
    vibration: bool,
    lights: PlayerLights,
    pending: Option<Pending>,
}

impl SwitchPro {
    /// A new connection. `mac` is the pad's Bluetooth address in display
    /// order (the device info's big-endian order). The firmware gives each
    /// pad its own address (from the flash's unique ID, with the locally
    /// administered bit), so that a console can tell two pads apart.
    pub const fn new(mac: [u8; 6]) -> Self {
        Self {
            mac,
            timer: 0,
            streaming: false,
            mode: input::FULL,
            imu: false,
            vibration: false,
            lights: PlayerLights(0),
            pending: None,
        }
    }

    /// A bus reset or a lost configuration: the reply that waits goes,
    /// because the host's request went with the bus. The rest stays: the
    /// handshake, the report mode, the player lights, the IMU and the
    /// vibration. The pad streams again as soon as the host polls (design §5,
    /// "The Switch identities across a sleep"). A host that starts over sends
    /// `80 02` or `80 01` again, and the state machine takes it at any time.
    /// Only a power-on ([`Self::new`]) clears the state.
    pub fn bus_reset(&mut self) {
        self.pending = None;
    }

    /// The player lights the host set last.
    pub const fn lights(&self) -> PlayerLights {
        self.lights
    }

    /// The pad sends full reports without a request.
    pub const fn streaming(&self) -> bool {
        self.streaming
    }

    /// The host enabled the IMU (subcommand `0x40`). The IMU data is
    /// zeros, but the added controller's in the merge ([`Source::Merge`]).
    pub const fn imu_enabled(&self) -> bool {
        self.imu
    }

    /// The host enabled the vibration (subcommand `0x48`).
    pub const fn vibration_enabled(&self) -> bool {
        self.vibration
    }

    /// A reply waits for the IN endpoint.
    pub const fn has_reply(&self) -> bool {
        self.pending.is_some()
    }

    /// Takes one output report from the host (the ID first) and gives
    /// what it changes for the rest of the pad: the rumble levels (left,
    /// right actuator, 0–255) for the rumble-as-light, and the player
    /// lights. A reply, if the report asks for one, waits for
    /// [`Self::next_report`]. A new request replaces a reply that has not
    /// gone yet: the host waits for each reply before it sends the next
    /// request (the kernel's `joycon_hid_send_sync`).
    pub fn output(&mut self, report: &[u8]) -> Feedback {
        let mut fb = Feedback::default();
        let Some(&id) = report.first() else { return fb };
        match id {
            output::USB_CMD => {
                if let Some(&cmd) = report.get(1) {
                    self.usb_command(cmd);
                }
            }
            output::RUMBLE | output::RUMBLE_AND_SUBCMD => {
                if let Some(data) = report.get(2..10).and_then(|d| <&[u8; 8]>::try_from(d).ok()) {
                    let (left, right) = rumble_level(data);
                    fb.rumble = Some(if self.vibration { (left, right) } else { (0, 0) });
                }
                if id == output::RUMBLE_AND_SUBCMD
                    && let Some(&cmd) = report.get(10)
                {
                    let args = report.get(11..).unwrap_or(&[]);
                    self.subcommand(cmd, args);
                    if cmd == subcmd::PLAYER_LIGHTS {
                        fb.led = Some(self.lights.0);
                    }
                }
            }
            _ => {}
        }
        fb
    }

    fn usb_command(&mut self, cmd: u8) {
        match cmd {
            // The kernel waits for `81 cmd` after these three.
            usb_cmd::STATUS | usb_cmd::HANDSHAKE | usb_cmd::BAUD_3M => self.pending = Some(Pending::Usb(cmd)),
            // "Only talk over USB HID without any timeouts": the
            // kernel expects no reply ("This doesn't send a response").
            // From here the pad sends its state. Spec: RE notes and the
            // kernel; when a real pad starts to stream is to check against
            // a capture.
            usb_cmd::NO_TIMEOUT => self.streaming = true,
            usb_cmd::TIMEOUT => self.streaming = false,
            _ => {}
        }
    }

    fn subcommand(&mut self, id: u8, args: &[u8]) {
        let arg = args.first().copied().unwrap_or(0);
        let mut data = [0u8; SUBCMD_DATA_LEN];
        // A plain ACK: `0x80`, no data. ACKs with data have the type of
        // their data in bits 0–6 (`bluetooth_hid_notes.md`, byte 13).
        let (ack, len) = match id {
            subcmd::DEVICE_INFO => {
                let [fw0, fw1] = FIRMWARE_VERSION;
                let [m0, m1, m2, m3, m4, m5] = self.mac;
                // Type, an unknown constant 2, the MAC (big endian), an
                // unknown constant 1, and 1 = "the colours in the SPI".
                let info = [fw0, fw1, CONTROLLER_TYPE, 0x02, m0, m1, m2, m3, m4, m5, 0x01, 0x01];
                data[..info.len()].copy_from_slice(&info);
                (0x82, info.len())
            }
            subcmd::REPORT_MODE => {
                // Only the full mode is built: a host that asks for
                // another gets full reports too (the Switch and the
                // kernel ask for 0x30).
                self.mode = arg;
                self.streaming = true;
                (0x80, 0)
            }
            subcmd::TRIGGER_TIME => {
                // Seven u16 in 10 ms units: L, R, ZL, ZR, SL, SR, Home.
                // Zeros: the pad keeps no press times. Spec: RE notes
                // (the ACK `0x83` too), to check against a capture.
                (0x83, 14)
            }
            subcmd::SPI_READ => {
                // Address (u32 LE) and length (max 0x1D); the reply
                // echoes both, then the bytes, read when it goes.
                let addr = args.get(..4).map_or(0, |a| u32::from_le_bytes([a[0], a[1], a[2], a[3]]));
                let n = usize::from(args.get(4).copied().unwrap_or(0)).min(spi::MAX_READ);
                // `n` is at most `spi::MAX_READ` (0x1D): it fits.
                self.pending = Some(Pending::Spi { addr, len: n as u8 });
                return;
            }
            subcmd::SPI_WRITE | subcmd::SPI_ERASE => {
                // The pad keeps no SPI flash: status 1, "write
                // protected". Spec: RE notes, to check against a capture.
                data[0] = 0x01;
                (0x80, 1)
            }
            subcmd::PAIRING => {
                // Bluetooth pairing over the cable. The pad has no radio;
                // it answers each step as the RE notes describe, with its
                // address and an all-zero key (sent XOR 0xAA).
                // Spec: RE notes, to check against a capture.
                data[0] = arg;
                match arg {
                    0x01 => {
                        for (d, m) in data[1..7].iter_mut().zip(self.mac.iter().rev()) {
                            *d = *m;
                        }
                        (0x81, 7)
                    }
                    0x02 => {
                        data[1..17].fill(0xAA);
                        (0x81, 17)
                    }
                    _ => (0x81, 1),
                }
            }
            subcmd::MCU_CONFIG => {
                // ACK `0xA0` and 34 bytes ([`MCU_CONFIG_REPLY`]).
                // Provisional: to check with the stage 2 capture.
                data[..MCU_CONFIG_REPLY.len()].copy_from_slice(&MCU_CONFIG_REPLY);
                (0xA0, MCU_CONFIG_REPLY.len())
            }
            subcmd::PLAYER_LIGHTS => {
                self.lights = PlayerLights(arg);
                (0x80, 0)
            }
            subcmd::GET_PLAYER_LIGHTS => {
                data[0] = self.lights.0;
                (0xB0, 1)
            }
            subcmd::IMU => {
                self.imu = arg == 0x01;
                (0x80, 0)
            }
            subcmd::VIBRATION => {
                self.vibration = arg == 0x01;
                (0x80, 0)
            }
            subcmd::VOLTAGE => {
                data[..2].copy_from_slice(&VOLTAGE.to_le_bytes());
                (0xD0, 2)
            }
            subcmd::LOW_POWER | subcmd::MCU_STATE | subcmd::HOME_LIGHT | subcmd::IMU_SENSITIVITY => (0x80, 0),
            // "All subcommands that do nothing, reply back with ACK
            // x80## and x03" (subcommand 0x00 too).
            _ => {
                data[0] = 0x03;
                (0x80, 1)
            }
        };
        // `len` is at most 34 (`SUBCMD_DATA_LEN` is 35): it fits.
        self.pending = Some(Pending::Subcmd { ack, id, data, len: len as u8 });
    }

    /// The next input report for the IN endpoint, in `out` (64 bytes):
    /// the waiting reply first, else a full report while streaming.
    /// `false`: nothing to send now. The firmware calls it when the
    /// endpoint is free; how often a full report goes is the firmware's
    /// choice (design §5: the console's rate rule).
    pub fn next_report(&mut self, f: &Frame, out: &mut [u8; REPORT_LEN]) -> bool {
        self.next_report_from(Source::Keys(f), out)
    }

    /// The SPI read whose reply waits: its address and length. The relay
    /// holds a read of the calibration until the calibration comes
    /// ([`Calibration::covers`]).
    pub const fn pending_spi(&self) -> Option<(u32, u8)> {
        match self.pending {
            Some(Pending::Spi { addr, len }) => Some((addr, len)),
            Some(Pending::Usb(_) | Pending::Subcmd { .. }) | None => None,
        }
    }

    /// [`Self::next_report`] from `src` (2026-11-08). In the relay a full
    /// report is the controller's report as it came, but the timer byte,
    /// which is this identity's own (one count for each report it sends,
    /// the `0x21` replies too). With no report, a neutral one: no button,
    /// the sticks at the centre that the calibration declares, no IMU.
    /// The replies carry the same state bytes (2 to 12).
    pub fn next_report_from(&mut self, src: Source<'_>, out: &mut [u8; REPORT_LEN]) -> bool {
        *out = [0; REPORT_LEN];
        match self.pending.take() {
            Some(Pending::Usb(cmd)) => {
                out[0] = input::USB_REPLY;
                out[1] = cmd;
                if cmd == usb_cmd::STATUS {
                    // `81 01 00 <type> <MAC, little endian>`
                    // (`USB-HID-Notes.md`; its sample is a right Joy-Con).
                    out[3] = CONTROLLER_TYPE;
                    for (o, m) in out[4..10].iter_mut().zip(self.mac.iter().rev()) {
                        *o = *m;
                    }
                }
                true
            }
            Some(Pending::Subcmd { ack, id, data, len }) => {
                self.state(input::SUBCMD_REPLY, &src, out);
                out[13] = ack;
                out[14] = id;
                let len = usize::from(len);
                out[SUBCMD_DATA_AT..SUBCMD_DATA_AT + len].copy_from_slice(&data[..len]);
                true
            }
            Some(Pending::Spi { addr, len }) => {
                self.state(input::SUBCMD_REPLY, &src, out);
                out[13] = 0x90;
                out[14] = subcmd::SPI_READ;
                let n = usize::from(len);
                out[SUBCMD_DATA_AT..SUBCMD_DATA_AT + 4].copy_from_slice(&addr.to_le_bytes());
                out[SUBCMD_DATA_AT + 4] = len;
                let bytes = &mut out[SUBCMD_DATA_AT + 5..SUBCMD_DATA_AT + 5 + n];
                match src {
                    Source::Keys(_) | Source::Merge { .. } => spi::read(addr, bytes),
                    Source::Relay { cal, .. } => spi::read_with(addr, bytes, cal),
                }
                true
            }
            None if self.streaming => {
                match src {
                    Source::Relay { report: Some(r), .. } => {
                        *out = relay_copy(r, self.timer);
                        self.timer = self.timer.wrapping_add(1);
                    }
                    // The IMU, bytes 13–48, stays zeros.
                    Source::Keys(_) | Source::Relay { report: None, .. } => self.state(input::FULL, &src, out),
                    // The added controller's IMU as it came, while the
                    // host has the IMU on.
                    Source::Merge { imu, .. } => {
                        self.state(input::FULL, &src, out);
                        if let Some(imu) = imu.filter(|_| self.imu) {
                            out[decode::IMU_AT..decode::IMU_AT + IMU_LEN].copy_from_slice(imu);
                        }
                    }
                }
                true
            }
            None => false,
        }
    }

    /// Bytes 0–12: the ID, the timer, the state.
    fn state(&mut self, id: u8, src: &Source<'_>, out: &mut [u8; REPORT_LEN]) {
        out[0] = id;
        out[1] = self.timer;
        self.timer = self.timer.wrapping_add(1);
        match src {
            Source::Keys(f) | Source::Merge { frame: f, .. } => {
                out[2] = BATTERY_CONNECTION;
                out[3..12].copy_from_slice(&encode_state(f));
                out[12] = VIBRATOR_REPORT;
            }
            Source::Relay { report: Some(r), .. } => out[2..13].copy_from_slice(&r[2..13]),
            Source::Relay { report: None, cal } => {
                out[2] = BATTERY_CONNECTION;
                let (l, r) = cal.centres().unwrap_or((spi::CENTRE, spi::CENTRE));
                out[6..9].copy_from_slice(&l);
                out[9..12].copy_from_slice(&r);
                out[12] = VIBRATOR_REPORT;
            }
        }
    }
}

/// Bytes 3–11 of a report: the buttons, then the left and the right
/// stick. ZL and ZR are digital: only TL2 and TR2 press them. Opposite
/// D-pad directions cancel on their axis, as in the hat of the HID
/// identities (padii-core cleans the SOCD first; this is only a guard).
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

/// One stick as two 12-bit values, X then Y, packed in 3 bytes
/// (`bluetooth_hid_notes.md`, "Stick data": `x = b0 | (b1 & 0xF) << 8`,
/// `y = b1 >> 4 | b2 << 4`).
pub(crate) fn stick((x, y): (u16, u16)) -> [u8; 3] {
    let x = axis12(x);
    // padii-core's Y grows downwards; the Switch's grows upwards (the
    // kernel negates it for evdev).
    let y = axis12(u16::MAX - y);
    // The values are 12-bit (`axis12`): the shifts keep the bytes.
    [x as u8, ((x >> 8) as u8) | ((y as u8 & 0x0F) << 4), (y >> 4) as u8]
}

/// A stick axis on padii-core's scale (0, centre 0x8000, 0xFFFF) as a raw
/// 12-bit value inside the range that the SPI calibration declares:
/// [`STICK_CENTER_RAW`] ± [`STICK_RANGE_RAW`]. The ends of padii-core's
/// scale are the ends of that range, so the console reads a full
/// deflection, and the centre is the centre.
pub fn axis12(v: u16) -> u16 {
    let range = u32::from(STICK_RANGE_RAW);
    let centre = STICK_CENTER_RAW;
    if v >= 0x8000 {
        // At most `range`: fits in u16.
        centre + (u32::from(v - 0x8000) * range / 0x7FFF) as u16
    } else {
        centre - (u32::from(0x8000 - v) * range / 0x8000) as u16
    }
}

/// The relay's copy of a controller's full report: the report as it came,
/// with the ID `0x30` and this identity's `timer`. A copy that takes the
/// place of one that waits on the IN endpoint (latest wins, 2026-11-12)
/// keeps the timer of the one it replaces: the host sees no gap.
pub fn relay_copy(report: &[u8; REPORT_LEN], timer: u8) -> [u8; REPORT_LEN] {
    let mut out = *report;
    out[0] = input::FULL;
    out[1] = timer;
    out
}

/// An input report from [`SwitchPro::next_report`] has the buttons in it:
/// the full report (`30`) and the subcommand reply (`21`) do, the reply
/// to a USB command (`81`) does not.
pub fn has_state(report: &[u8]) -> bool {
    matches!(report.first(), Some(&input::FULL | &input::SUBCMD_REPLY))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_reports_have_the_state() {
        assert!(has_state(&[0x30, 0]) && has_state(&[0x21, 0]));
        assert!(!has_state(&[0x81, 0x01]) && !has_state(&[]));
    }

    #[test]
    fn axis_ends_and_centre() {
        assert_eq!(axis12(0x8000), 0x800);
        assert_eq!(axis12(0), 0x200);
        assert_eq!(axis12(0xFFFF), 0xE00);
        assert_eq!(axis12(0x4000), 0x500);
    }

    #[test]
    fn stick_packing() {
        // X 0x800, Y 0x800: 00 08 80 (RE notes' 12-bit packing).
        assert_eq!(stick((0x8000, 0x8000)), [0x00, 0x08, 0x80]);
        // Full up: X 0x800, Y 0xE00.
        assert_eq!(stick((0x8000, 0)), [0x00, 0x08, 0xE0]);
        // Full left and down: X 0x200, Y 0x200.
        assert_eq!(stick((0, 0xFFFF)), [0x00, 0x02, 0x20]);
    }

    #[test]
    fn address_is_local_unicast() {
        let a = address_from_uid([0x10, 0x20, 0x31, 0x42, 0x53, 0x64, 0x75, 0x86]);
        assert_eq!(a, [0x22, 0x62, 0x53, 0x64, 0x75, 0x86]);
        assert_eq!(address_from_uid([0; 8]), [0x02, 0, 0, 0, 0, 0]);
        assert_eq!(address_from_uid([0xFF; 8])[0], 0x02);
    }

    #[test]
    fn lights_bits() {
        let l = PlayerLights(0x31);
        assert_eq!((l.on(), l.flashing(), l.shown()), (0x01, 0x02, 0x03));
    }
}
