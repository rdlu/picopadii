//! The controller flash that the console reads (command `02 04` and the
//! EP0 request `C0 03`): a small read-only image of the areas of S1's
//! `memory_layout.md` that the console reads in S2. Every other address
//! reads `0xFF`, as erased flash.
//!
//! # The stick calibration (the choice)
//!
//! As in the Switch Pro identity (`switch_pro::spi`): the centre `0x800`
//! and a range of `0x600` in all four directions, so that the encoder's
//! ends ([`crate::switch_pro::axis12`]) are a full deflection. The
//! format is S3's (`ParseStickCalibration`): three pairs of 12-bit values,
//! packed as the stick bytes: the centre, the range above it, the range
//! below it. A real controller in S2 has about `0x620` (left X).
//!
//! Unverified (design §5.2): the serial format, the motion values, and
//! whether the console checks any of these bytes.

use crate::switch_pro::{STICK_CENTER_RAW, STICK_RANGE_RAW};

/// The factory data block (`0x13000`, 64 bytes).
pub const FACTORY_DATA: u32 = 0x13000;
/// The serial number in the factory data: ours, not a real controller's.
/// 14 characters and two NULs, as in S2. Provisional.
pub const SERIAL: [u8; 16] = *b"PADP0000000001\0\0";
/// The colours that the console shows for the pad: body, buttons,
/// highlight, grip. S2's controller (dark grey and light grey).
/// Provisional.
pub const COLOURS: [[u8; 3]; 4] = [[0x23, 0x23, 0x23], [0xA0, 0xA0, 0xA0], [0xE6, 0xE6, 0xE6], [0x32, 0x32, 0x32]];

/// The left and right stick blocks; the calibration is at `+0x28`.
const LEFT_STICK: u32 = 0x13080;
const RIGHT_STICK: u32 = 0x130C0;
const CALIBRATION_AT: u32 = 0x28;
/// The first `0x28` bytes of both stick blocks in S2 (the same bytes in
/// both blocks, and in S1's sample of another controller): a constant
/// table of unknown meaning.
const STICK_TABLE: [u8; 0x28] = [
    0x01, 0xAD, 0xD9, 0x9A, 0x55, 0x56, 0x65, 0xA0, 0x00, 0x0A, 0xA0, 0x00, 0x0A, 0xE2, 0x20, 0x0E, 0xE2, 0x20, 0x0E,
    0x9A, 0xAD, 0xD9, 0x9A, 0xAD, 0xD9, 0x0A, 0xA5, 0x50, 0x0A, 0xA5, 0x50, 0x2F, 0xF6, 0x62, 0x2F, 0xF6, 0x62, 0x0A,
    0xFF, 0xFF,
];

/// `0x13040`, 16 bytes: S3 reads the gyro bias as three `f32` at +4, +8,
/// +12. +0 is near 25.0 in S1 and S2 (a temperature?). Ours: 25.0 and
/// no bias.
const MOTION_A: u32 = 0x13040;
const MOTION_A_DATA: [u8; 16] = [0x00, 0x00, 0xC8, 0x41, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
/// `0x13100`, 24 bytes: S3 reads three `f32` at +12, +16, +20 (S2: about
/// 0.05, -0.09, 9.84). Ours: 0, 0, 9.80665 (1 g on the third axis).
const MOTION_B: u32 = 0x13100;
const MOTION_B_DATA: [u8; 24] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x0A, 0xE8, 0x1C, 0x41];

/// Two 12-bit values packed as the stick bytes (S1, S3).
const fn pair(a: u16, b: u16) -> [u8; 3] {
    [a as u8, ((a >> 8) as u8 & 0x0F) | ((b as u8 & 0x0F) << 4), (b >> 4) as u8]
}

/// The calibration: the centre, the range above, the range below.
pub const fn calibration() -> [u8; 9] {
    let [c0, c1, c2] = pair(STICK_CENTER_RAW, STICK_CENTER_RAW);
    let [r0, r1, r2] = pair(STICK_RANGE_RAW, STICK_RANGE_RAW);
    [c0, c1, c2, r0, r1, r2, r0, r1, r2]
}

/// The 64 bytes of the factory data: a version (`01 00`, S2), the
/// serial, the VID and the PID (little endian), `01 06 01` (S2, unknown),
/// the four colours, then `0xFF`.
pub fn factory_data() -> [u8; 64] {
    let mut d = [0xFF; 64];
    d[..2].copy_from_slice(&[0x01, 0x00]);
    d[2..18].copy_from_slice(&SERIAL);
    d[18..20].copy_from_slice(&super::VENDOR_ID.to_le_bytes());
    d[20..22].copy_from_slice(&super::PRODUCT_ID.to_le_bytes());
    d[22..25].copy_from_slice(&[0x01, 0x06, 0x01]);
    for (i, c) in COLOURS.iter().enumerate() {
        d[25 + 3 * i..28 + 3 * i].copy_from_slice(c);
    }
    d
}

/// The byte at `addr`.
fn byte(addr: u32) -> u8 {
    let at = |base: u32, data: &[u8]| addr.checked_sub(base).and_then(|o| data.get(o as usize).copied());
    let stick = |base: u32| {
        let o = addr.checked_sub(base)?;
        if o < CALIBRATION_AT {
            STICK_TABLE.get(o as usize).copied()
        } else {
            calibration().get((o - CALIBRATION_AT) as usize).copied()
        }
    };
    at(FACTORY_DATA, &factory_data())
        .or_else(|| at(MOTION_A, &MOTION_A_DATA))
        .or_else(|| at(MOTION_B, &MOTION_B_DATA))
        .or_else(|| if (LEFT_STICK..LEFT_STICK + 0x40).contains(&addr) { stick(LEFT_STICK) } else { None })
        .or_else(|| if (RIGHT_STICK..RIGHT_STICK + 0x40).contains(&addr) { stick(RIGHT_STICK) } else { None })
        .unwrap_or(0xFF)
}

/// Fills `out` with the image from `addr`.
pub fn read(addr: u32, out: &mut [u8]) {
    for (i, o) in out.iter_mut().enumerate() {
        // At most 64 bytes: `i` fits in u32.
        *o = byte(addr.wrapping_add(i as u32));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calibration_packing() {
        // Centre 0x800 twice, then 0x600 twice, twice: S3's parser reads
        // x = b0 | (b1 & 0xF) << 8, y = b1 >> 4 | b2 << 4.
        assert_eq!(calibration(), [0x00, 0x08, 0x80, 0x00, 0x06, 0x60, 0x00, 0x06, 0x60]);
    }

    #[test]
    fn stick_block_and_erased_flash() {
        let mut b = [0u8; 0x40];
        read(LEFT_STICK, &mut b);
        assert_eq!(b[..0x28], STICK_TABLE);
        assert_eq!(b[0x28..0x31], calibration());
        assert!(b[0x31..].iter().all(|&x| x == 0xFF));
        let mut e = [0u8; 4];
        read(0x1FC040, &mut e);
        assert_eq!(e, [0xFF; 4]);
    }

    #[test]
    fn motion_floats() {
        assert_eq!(f32::from_le_bytes([0x00, 0x00, 0xC8, 0x41]), 25.0);
        assert_eq!(f32::from_le_bytes([0x0A, 0xE8, 0x1C, 0x41]), 9.80665);
    }
}
