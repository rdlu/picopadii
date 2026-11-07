//! The SPI flash that the console reads with subcommand `0x10`: a small
//! read-only image, made of the areas that the RE notes describe
//! (`spi_flash_notes.md`). Every other address reads `0xFF`, as erased
//! flash.
//!
//! # The stick calibration (the choice)
//!
//! The S16 has no stick; the D-pad modes left-stick and right-stick send
//! the directions on a stick, so the console must read a still stick at
//! its centre and a direction at full deflection. The factory
//! calibration (`0x603D` left, `0x6046` right) declares:
//!
//! - the centre: `0x800` on both axes, the middle of the 12-bit range;
//! - the distance to each end: `0x600` (1536) in all four directions.
//!
//! The encoder ([`super::axis12`]) sends exactly centre ± `0x600` at the
//! ends, so a direction is 100 % on the console. `0x600` is above the
//! console's sanity minimums that the RE notes give for a Pro Controller
//! (`0x542` for Y max, X min and Y min, `0x4D5` for X max): below them,
//! the console uses its own default calibration. The kernel's check
//! (min < centre < max) passes too. The user calibration (`0x8010`) has
//! no magic (`B2 A1`), so the console and the kernel use the factory one.
//!
//! Spec: RE notes, to check against a capture: the sanity minimums, the
//! stick parameters (`0x6086`, `0x6098`), the IMU values, and the bytes
//! that the RE notes call constant (`0x6013`).

/// The longest read that subcommand `0x10` allows (`0x1D`).
pub const MAX_READ: usize = 0x1D;

/// The raw 12-bit centre that the calibration declares.
pub const STICK_CENTER_RAW: u16 = 0x800;
/// The raw distance from the centre to each end.
pub const STICK_RANGE_RAW: u16 = 0x600;

// The calibration passes the console's sanity minimums
// (`spi_flash_notes.md`: Y max, X min, Y min at least 0x542; X max at
// least 0x4D5) and the kernel's check (min < centre < max), inside 12
// bits.
const _: () = assert!(STICK_RANGE_RAW >= 0x542);
const _: () = assert!(STICK_CENTER_RAW > STICK_RANGE_RAW && STICK_CENTER_RAW + STICK_RANGE_RAW <= 0xFFF);

/// Two 12-bit values in 3 bytes, the RE notes' packing ("Analog stick
/// factory and user calibration": `a = b0 | (b1 & 0xF) << 8`,
/// `b = b1 >> 4 | b2 << 4`).
const fn pack(a: u16, b: u16) -> [u8; 3] {
    [(a & 0xFF) as u8, ((a >> 8) & 0x0F) as u8 | ((b & 0x0F) << 4) as u8, (b >> 4) as u8]
}

/// The two 12-bit values of 3 bytes in the same packing: the inverse of
/// [`pack`]. The host side reads the sticks of a full report and the
/// calibration of a real controller with it (M6 part 3, 2026-11-07).
pub const fn unpack(b: [u8; 3]) -> (u16, u16) {
    let a = b[0] as u16 | ((b[1] as u16 & 0x0F) << 8);
    let c = (b[1] as u16 >> 4) | ((b[2] as u16) << 4);
    (a, c)
}

const fn join(p: [[u8; 3]; 3]) -> [u8; 9] {
    [p[0][0], p[0][1], p[0][2], p[1][0], p[1][1], p[1][2], p[2][0], p[2][1], p[2][2]]
}

const C: u16 = STICK_CENTER_RAW;
const R: u16 = STICK_RANGE_RAW;

/// `0x603D`: the left stick. Order: X max above, Y max above, X centre,
/// Y centre, X min below, Y min below.
pub const LEFT_STICK_CAL: [u8; 9] = join([pack(R, R), pack(C, C), pack(R, R)]);
/// `0x6046`: the right stick. Order: X centre, Y centre, X min below,
/// Y min below, X max above, Y max above.
pub const RIGHT_STICK_CAL: [u8; 9] = join([pack(C, C), pack(R, R), pack(R, R)]);

/// `0x6020`: the IMU factory calibration, 12 i16 LE: the accelerometer
/// origin (0, 0, 0), its sensitivity (`0x4000` ×3, the RE notes'
/// coefficient for ±8 G), the gyro origin (0, 0, 0), its sensitivity
/// (`0x343B` ×3, for ±2000 dps). The IMU data is zeros anyway.
/// Spec: RE notes, to check against a capture.
#[rustfmt::skip]
pub const IMU_CAL: [u8; 24] = [
    0, 0, 0, 0, 0, 0,
    0x00, 0x40, 0x00, 0x40, 0x00, 0x40,
    0, 0, 0, 0, 0, 0,
    0x3B, 0x34, 0x3B, 0x34, 0x3B, 0x34,
];

/// `0x6050`: the colours, RGB: the body, the buttons, the left grip, the
/// right grip. A dark grey body and white buttons, the grips as the body.
/// The owner may choose others (`docs/m4-plan.md`).
#[rustfmt::skip]
pub const COLOURS: [u8; 12] = [
    0x32, 0x32, 0x32,
    0xFF, 0xFF, 0xFF,
    0x32, 0x32, 0x32,
    0x32, 0x32, 0x32,
];

/// `0x6080`: the IMU horizontal offsets of a Pro Controller, 3 i16 LE:
/// X -688, Y 0, Z 4038 (the RE notes' default table).
/// Spec: RE notes, to check against a capture.
pub const IMU_HORIZONTAL: [u8; 6] = [0x50, 0xFD, 0x00, 0x00, 0xC6, 0x0F];

/// `0x6086` and `0x6098`: the stick parameters, 12 values in the stick
/// packing: the RE notes' sample (`019 4CD`, dead zone `0AE`, range
/// ratio `E14`, `2EE` ×4, `AB4` ×2, `496` ×2).
/// Spec: RE notes, to check against a capture.
pub const STICK_PARAMS: [u8; 18] = {
    let p = [
        pack(0x019, 0x4CD),
        pack(0x0AE, 0xE14),
        pack(0x2EE, 0x2EE),
        pack(0x2EE, 0x2EE),
        pack(0xAB4, 0xAB4),
        pack(0x496, 0x496),
    ];
    let mut out = [0u8; 18];
    let mut i = 0;
    while i < 18 {
        out[i] = p[i / 3][i % 3];
        i += 1;
    }
    out
};

/// The areas of the image: the start address and the bytes.
const AREAS: [(u32, &[u8]); 9] = [
    // `0x6000`–`0x600F`, the serial number, stays 0xFF: "no S/N".
    // `0x6012`: the device type; `0x6013`: "seems to always be xA0".
    (0x6012, &[super::CONTROLLER_TYPE, 0xA0]),
    // `0x601B`: 1, the colours exist.
    (0x601B, &[0x01]),
    (0x6020, &IMU_CAL),
    (0x603D, &LEFT_STICK_CAL),
    (0x6046, &RIGHT_STICK_CAL),
    // `0x604F`: not described; 0xFF.
    (0x6050, &COLOURS),
    (0x6080, &IMU_HORIZONTAL),
    (0x6086, &STICK_PARAMS),
    (0x6098, &STICK_PARAMS),
    // `0x8000`–: the user calibration, no magic: 0xFF.
];

/// One byte of the image.
fn byte(addr: u32) -> u8 {
    for (start, bytes) in AREAS {
        if let Some(b) = addr.checked_sub(start).and_then(|i| bytes.get(i as usize)) {
            return *b;
        }
    }
    0xFF
}

/// Fills `out` with the image from `addr` on.
pub fn read(addr: u32, out: &mut [u8]) {
    for (i, o) in out.iter_mut().enumerate() {
        // A read is at most 0x1D bytes: `i` fits in u32.
        *o = byte(addr.wrapping_add(i as u32));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The RE notes' decode, written again from `spi_flash_notes.md`.
    fn decode(c: &[u8]) -> [u16; 6] {
        let mut v = [0u16; 6];
        for g in 0..3 {
            let b = &c[g * 3..g * 3 + 3];
            v[g * 2] = (u16::from(b[1]) << 8) & 0xF00 | u16::from(b[0]);
            v[g * 2 + 1] = (u16::from(b[2]) << 4) | (u16::from(b[1]) >> 4);
        }
        v
    }

    #[test]
    fn stick_calibration_reads_back() {
        let mut l = [0u8; 9];
        read(0x603D, &mut l);
        // X max above, Y max above, X centre, Y centre, X min below, Y min below.
        assert_eq!(decode(&l), [0x600, 0x600, 0x800, 0x800, 0x600, 0x600]);
        let mut r = [0u8; 9];
        read(0x6046, &mut r);
        assert_eq!(decode(&r), [0x800, 0x800, 0x600, 0x600, 0x600, 0x600]);
    }

    #[test]
    fn unpack_is_the_inverse_of_pack() {
        for (a, b) in [(0, 0), (0x800, 0x800), (0xFFF, 0), (0x123, 0xABC)] {
            assert_eq!(unpack(pack(a, b)), (a, b));
        }
        // The RE notes' decode agrees.
        let [x, y, ..] = decode(&LEFT_STICK_CAL);
        assert_eq!(unpack([LEFT_STICK_CAL[0], LEFT_STICK_CAL[1], LEFT_STICK_CAL[2]]), (x, y));
    }

    #[test]
    fn stick_params_decode() {
        assert_eq!(decode(&STICK_PARAMS[..9]), [0x019, 0x4CD, 0x0AE, 0xE14, 0x2EE, 0x2EE]);
        assert_eq!(decode(&STICK_PARAMS[9..]), [0x2EE, 0x2EE, 0xAB4, 0xAB4, 0x496, 0x496]);
    }

    #[test]
    fn erased_elsewhere() {
        let mut b = [0u8; 2];
        read(0x8010, &mut b);
        assert_eq!(b, [0xFF, 0xFF], "no user calibration magic");
        read(0x6000, &mut b);
        assert_eq!(b, [0xFF, 0xFF], "no serial number");
        read(0xFFFF_FFFF, &mut b);
        assert_eq!(b, [0xFF, 0xFF], "the address wraps without a panic");
    }
}
