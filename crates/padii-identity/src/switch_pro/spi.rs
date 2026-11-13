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

/// A real controller's calibration, for the relay (2026-11-08, M6 part 3
/// step 2a): the bytes that the pad's Switch host read from the
/// controller on its host port. A read of these addresses gives the
/// controller's bytes in place of the image's, so that the console reads
/// the calibration that fits the relayed sticks and IMU.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Calibration {
    /// `0x6020`–`0x6037`: the IMU factory calibration.
    pub imu: Option<[u8; 24]>,
    /// `0x603D`–`0x604E`: the stick factory calibration, left then right.
    pub sticks: Option<[u8; 18]>,
}

/// The address of [`Calibration::imu`].
pub const IMU_CAL_AT: u32 = 0x6020;
/// The address of [`Calibration::sticks`].
pub const STICK_CAL_AT: u32 = 0x603D;

impl Calibration {
    /// The controller's byte at `addr`, if the calibration has it.
    fn byte(&self, addr: u32) -> Option<u8> {
        let at = |start: u32, bytes: Option<&[u8]>| {
            let i = addr.checked_sub(start)?;
            bytes?.get(usize::try_from(i).ok()?).copied()
        };
        at(IMU_CAL_AT, self.imu.as_ref().map(|b| &b[..]))
            .or_else(|| at(STICK_CAL_AT, self.sticks.as_ref().map(|b| &b[..])))
    }

    /// A read of `len` bytes from `addr` covers a part of the calibration
    /// (set or not): the relay holds such a reply until the calibration
    /// comes.
    pub fn covers(addr: u32, len: u8) -> bool {
        let end = addr.saturating_add(u32::from(len));
        let hits = |start: u32, n: u32| addr < start + n && end > start;
        hits(IMU_CAL_AT, 24) || hits(STICK_CAL_AT, 18)
    }

    /// Both parts are known.
    pub const fn complete(&self) -> bool {
        self.imu.is_some() && self.sticks.is_some()
    }

    /// The packed centre of the left and the right stick (the report's
    /// stick bytes at rest), if the calibration has them and they are not
    /// erased flash.
    pub fn centres(&self) -> Option<([u8; 3], [u8; 3])> {
        let s = self.sticks?;
        let l = [s[3], s[4], s[5]];
        let r = [s[9], s[10], s[11]];
        (l != [0xFF; 3] && r != [0xFF; 3]).then_some((l, r))
    }
}

/// The packed centre that the image's calibration declares.
pub const CENTRE: [u8; 3] = pack(STICK_CENTER_RAW, STICK_CENTER_RAW);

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
    read_with(addr, out, &Calibration::default());
}

/// Fills `out` from `addr` on: the controller's calibration where `cal`
/// has it, else the image.
pub fn read_with(addr: u32, out: &mut [u8], cal: &Calibration) {
    for (i, o) in out.iter_mut().enumerate() {
        // A read is at most 0x1D bytes: `i` fits in u32.
        let a = addr.wrapping_add(i as u32);
        *o = cal.byte(a).unwrap_or_else(|| byte(a));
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
    fn the_controllers_calibration_over_the_image() {
        let cal = Calibration { imu: Some([0x11; 24]), sticks: Some([0x22; 18]) };
        // The host's reads of step 1: 0x6020 (24 bytes), 0x603D (25 bytes).
        let mut b = [0u8; 24];
        read_with(0x6020, &mut b, &cal);
        assert_eq!(b, [0x11; 24]);
        let mut b = [0u8; 25];
        read_with(0x603D, &mut b, &cal);
        assert_eq!(&b[..18], &[0x22; 18]);
        // 0x604F stays erased, 0x6050 is the image's colours.
        assert_eq!(b[18], 0xFF);
        assert_eq!(&b[19..22], &COLOURS[..3]);
        // Only a part known: the rest is the image.
        let half = Calibration { imu: None, sticks: Some([0x22; 18]) };
        let mut b = [0u8; 24];
        read_with(0x6020, &mut b, &half);
        assert_eq!(b, IMU_CAL);
        assert!(Calibration::covers(0x6020, 24) && Calibration::covers(0x603D, 0x19));
        assert!(Calibration::covers(0x6030, 0x10) && Calibration::covers(0x6040, 1));
        assert!(!Calibration::covers(0x6050, 12) && !Calibration::covers(0x6012, 2));
        assert!(!Calibration::covers(0x8010, 0x16), "the user calibration: the image's (none)");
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
