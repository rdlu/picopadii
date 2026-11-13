//! The host side of the Switch Pro reports (M6 part 3, 2026-11-07): the
//! pad reads a real controller on its USB host port. This module decodes
//! what the controller sends: the full report `0x30` into a [`Full`]
//! record, the replies `0x81` and `0x21`, the device info, and the SPI
//! calibration. The layout is the module comment's table in
//! `switch_pro.rs`; the device side encodes the same layout.
//!
//! The golden tests use the bytes of the 8BitDo Pro 3 receiver
//! (`crates/padii-identity/tests/switch_host.rs`).

use super::{BUTTONS, STICK_CENTER_RAW, STICK_RANGE_RAW, button, input, spi};
use padii_core::{Buttons, Dpad};

/// The IMU block of a full report starts at this byte.
pub const IMU_AT: usize = 13;
/// One IMU sample: accel X, Y, Z, then gyro X, Y, Z, each an i16 LE.
pub const IMU_SAMPLE_LEN: usize = 12;
/// A full report has three IMU samples, the oldest first.
pub const IMU_SAMPLES: usize = 3;
/// The bytes that a full report needs: the ID to the end of the IMU block.
pub const FULL_LEN: usize = IMU_AT + IMU_SAMPLES * IMU_SAMPLE_LEN;

/// One IMU sample as the controller sends it (raw, no calibration).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct ImuSample {
    pub accel: [i16; 3],
    pub gyro: [i16; 3],
}

/// A full report (`0x30`) as plain values: the neutral record of the
/// controller's input. No calibration is in it: [`StickCal::apply`] gives
/// the stick positions.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Full {
    /// Byte 1: it counts up with each report.
    pub timer: u8,
    /// Byte 2: the battery (high nibble) and the connection (low nibble).
    pub battery: u8,
    /// Bytes 3 to 5 as one little-endian value: the `button` bits.
    pub buttons: u32,
    /// The left stick, raw 12-bit X and Y (up is a larger Y).
    pub left: [u16; 2],
    /// The right stick, raw 12-bit X and Y.
    pub right: [u16; 2],
    /// Byte 12: the vibrator report.
    pub vibrator: u8,
    /// The three IMU samples, the oldest first.
    pub imu: [ImuSample; IMU_SAMPLES],
}

impl Full {
    /// The latest IMU sample.
    pub const fn latest(&self) -> ImuSample {
        self.imu[IMU_SAMPLES - 1]
    }
}

fn i16_at(b: &[u8], at: usize) -> i16 {
    match b.get(at..at + 2) {
        Some(&[lo, hi]) => i16::from_le_bytes([lo, hi]),
        _ => 0,
    }
}

fn three(b: &[u8], at: usize) -> [u8; 3] {
    match b.get(at..at + 3) {
        Some(&[x, y, z]) => [x, y, z],
        _ => [0; 3],
    }
}

/// One stick of a report: two 12-bit values in 3 bytes, X then Y.
pub fn stick(b: [u8; 3]) -> [u16; 2] {
    let (x, y) = spi::unpack(b);
    [x, y]
}

/// The full report in `report` (the ID first). `None`: not a `0x30`
/// report, or shorter than [`FULL_LEN`].
pub fn full(report: &[u8]) -> Option<Full> {
    let r = report.get(..FULL_LEN)?;
    if r[0] != input::FULL {
        return None;
    }
    let mut imu = [ImuSample::default(); IMU_SAMPLES];
    for (i, s) in imu.iter_mut().enumerate() {
        let at = IMU_AT + i * IMU_SAMPLE_LEN;
        s.accel = [i16_at(r, at), i16_at(r, at + 2), i16_at(r, at + 4)];
        s.gyro = [i16_at(r, at + 6), i16_at(r, at + 8), i16_at(r, at + 10)];
    }
    Some(Full {
        timer: r[1],
        battery: r[2],
        buttons: u32::from_le_bytes([r[3], r[4], r[5], 0]),
        left: stick(three(r, 6)),
        right: stick(three(r, 9)),
        vibrator: r[12],
        imu,
    })
}

/// The controller's buttons (bytes 3 to 5 as [`Full::buttons`]) as the
/// logical buttons and the D-pad, for the merge (owner, 2026-11-13). By
/// position, as the device side maps them back: B is South, A East, Y
/// West, X North; L and R are TL and TR, ZL and ZR TL2 and TR2; minus and
/// plus Select and Start; the stick clicks THUMBL and THUMBR; Home is
/// MODE, Capture MISC1. SL, SR and the grip bit have no logical button.
pub fn logical(buttons: u32) -> (Buttons, Dpad) {
    let b = BUTTONS.iter().filter(|(_, bit)| buttons & bit != 0).fold(Buttons::NONE, |acc, (l, _)| acc | *l);
    let dirs =
        [(button::UP, Dpad::UP), (button::DOWN, Dpad::DOWN), (button::LEFT, Dpad::LEFT), (button::RIGHT, Dpad::RIGHT)];
    let d = dirs.iter().filter(|(bit, _)| buttons & bit != 0).fold(0u8, |acc, (_, d)| acc | d.0);
    (b, Dpad(d))
}

/// The command of a USB reply `81 xx`; `None` for another report.
pub fn usb_reply(report: &[u8]) -> Option<u8> {
    match report {
        [id, cmd, ..] if *id == input::USB_REPLY => Some(*cmd),
        _ => None,
    }
}

/// The MAC address in the status reply `81 01 00 <type> <6 bytes>`, in the
/// order of the bytes. The 8BitDo receivers send it in display order
/// (`e4 17 d8 …`, 8BitDo's OUI first); the RE notes say a Pro Controller
/// sends it reversed. `None`: not a status reply.
pub fn status_mac(report: &[u8]) -> Option<[u8; 6]> {
    if usb_reply(report)? != super::usb_cmd::STATUS {
        return None;
    }
    report.get(4..10)?.try_into().ok()
}

/// A subcommand reply (`0x21`): its ACK byte, the subcommand ID and the
/// data from byte 15.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SubcmdReply<'a> {
    /// Byte 13: bit 7 set is an ACK; bits 0 to 6 give the data's type.
    pub ack: u8,
    /// Byte 14: the subcommand that this reply answers.
    pub id: u8,
    /// Bytes 15 and on.
    pub data: &'a [u8],
}

/// The subcommand reply in `report`; `None` for another report.
pub fn subcmd_reply(report: &[u8]) -> Option<SubcmdReply<'_>> {
    if *report.first()? != input::SUBCMD_REPLY {
        return None;
    }
    Some(SubcmdReply { ack: *report.get(13)?, id: *report.get(14)?, data: report.get(15..)? })
}

/// The device info (the data of subcommand `0x02`'s reply).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DeviceInfo {
    /// The firmware version, major then minor.
    pub firmware: [u8; 2],
    /// The controller type: 3 is a Pro Controller.
    pub kind: u8,
    /// The MAC address in the order of the bytes. The 8BitDo receivers
    /// send it reversed here (`d3 95 a5 d8 17 e4`).
    pub mac: [u8; 6],
}

/// The device info in a subcommand reply's data.
pub fn device_info(data: &[u8]) -> Option<DeviceInfo> {
    let d = data.get(..10)?;
    Some(DeviceInfo { firmware: [d[0], d[1]], kind: d[2], mac: d[4..10].try_into().ok()? })
}

/// The data of an SPI read's reply (subcommand `0x10`): the address and
/// the bytes read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SpiData<'a> {
    pub addr: u32,
    pub bytes: &'a [u8],
}

/// The SPI read in a subcommand reply's data: the address (4 bytes LE),
/// the length, then the bytes.
pub fn spi_data(data: &[u8]) -> Option<SpiData<'_>> {
    let &[a0, a1, a2, a3, len, ..] = data else { return None };
    let bytes = data.get(5..5 + usize::from(len))?;
    Some(SpiData { addr: u32::from_le_bytes([a0, a1, a2, a3]), bytes })
}

/// The smallest distance from the centre to an end that a valid stick
/// calibration has. Lower is a broken or erased calibration.
pub const MIN_STICK_RANGE: u16 = 0x100;

/// A stick's calibration: the centre and the distance to each end, raw
/// 12-bit, X then Y (`spi_flash_notes.md`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StickCal {
    pub centre: [u16; 2],
    /// The distance from the centre to the low end.
    pub below: [u16; 2],
    /// The distance from the centre to the high end.
    pub above: [u16; 2],
}

/// The calibration when the controller gives none that is valid: the
/// device side's own (`spi.rs`), centre `0x800`, `0x600` to each end.
pub const DEFAULT_STICK_CAL: StickCal =
    StickCal { centre: [STICK_CENTER_RAW; 2], below: [STICK_RANGE_RAW; 2], above: [STICK_RANGE_RAW; 2] };

fn pairs(b: &[u8; 9]) -> [[u16; 2]; 3] {
    let p = |i: usize| stick([b[i], b[i + 1], b[i + 2]]);
    [p(0), p(3), p(6)]
}

impl StickCal {
    /// The left stick's 9 bytes at `0x603D`: above, centre, below.
    pub fn left(b: &[u8; 9]) -> Self {
        let [above, centre, below] = pairs(b);
        Self { centre, below, above }
    }

    /// The right stick's 9 bytes at `0x6046`: centre, below, above.
    pub fn right(b: &[u8; 9]) -> Self {
        let [centre, below, above] = pairs(b);
        Self { centre, below, above }
    }

    /// Both ends inside 12 bits, and each distance at least
    /// [`MIN_STICK_RANGE`]. Erased flash (`0xFF`) fails.
    pub fn valid(&self) -> bool {
        (0..2).all(|i| {
            let (c, lo, hi) = (self.centre[i], self.below[i], self.above[i]);
            lo >= MIN_STICK_RANGE && hi >= MIN_STICK_RANGE && lo <= c && u32::from(c) + u32::from(hi) <= 0xFFF
        })
    }

    /// A raw position as -32767 to 32767 on each axis: 0 at the centre,
    /// the ends at the calibration's ends, cut beyond them. Up and right
    /// are positive.
    pub fn apply(&self, raw: [u16; 2]) -> [i16; 2] {
        let axis = |i: usize| {
            let d = i32::from(raw[i]) - i32::from(self.centre[i]);
            let range = i32::from(if d >= 0 { self.above[i] } else { self.below[i] }).max(1);
            // Cut to ±32767 before the cast.
            (d * 32767 / range).clamp(-32767, 32767) as i16
        };
        [axis(0), axis(1)]
    }
}

/// The IMU's factory calibration at `0x6020`, 12 i16 LE: the accel origin,
/// its sensitivity, the gyro origin, its sensitivity. The pad keeps it for
/// the record; it does not apply it (the 8BitDo receivers send a template
/// with a gyro bias: `docs/m6-rounds.md`).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct ImuCal {
    pub accel_origin: [i16; 3],
    pub accel_sensitivity: [i16; 3],
    pub gyro_origin: [i16; 3],
    pub gyro_sensitivity: [i16; 3],
}

impl ImuCal {
    /// The calibration of 24 bytes.
    pub fn parse(b: &[u8; 24]) -> Self {
        let v = |i: usize| [i16_at(b, i), i16_at(b, i + 2), i16_at(b, i + 4)];
        Self { accel_origin: v(0), accel_sensitivity: v(6), gyro_origin: v(12), gyro_sensitivity: v(18) }
    }
}
