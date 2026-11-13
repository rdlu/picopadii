//! The analog sticks (design §6.4 step 2, the external inputs): from the
//! raw 12-bit ADC values of a stick to a position on the frame's `u16`
//! scale, and how an analog stick and the D-pad mode share a stick of
//! the report.
//!
//! The steps for each stick, each pass:
//!
//! 1. **Hysteresis**, per axis: the kept value takes the ADC value only
//!    when that is more than [`Tuning::hysteresis`] counts away, so the
//!    ADC noise does not move the stick (and send a report each pass).
//!    A slow move goes in steps of `hysteresis + 1` counts.
//! 2. **Centre**: found at boot, as the mean of the first
//!    [`CENTRE_SAMPLES`] values of each axis. A mean further than
//!    [`Tuning::centre_limit`] from [`ADC_MID`] (the stick was held at
//!    boot) gives `ADC_MID`. The stick sends the centre while it finds
//!    its centre. [`AnalogStick::with_centre`] takes a fixed centre.
//! 3. **Inversion**, per axis, from the board file: the offset from the
//!    centre changes sign.
//! 4. **Radial dead zone and scale**: the distance from the centre is
//!    `r = √(dx² + dy²)`. At [`Tuning::dead_zone`] or less, the stick is
//!    at the centre. From there to [`Tuning::full`], the length grows
//!    linearly from 0 to a full deflection; at `full` and past it, the
//!    stick is at full deflection. The direction stays that of `(dx,
//!    dy)`, so a diagonal at full deflection is on the circle, not in
//!    the corner (as on a real pad's stick).
//!
//! The frame's scale: `0` is left or up, [`STICK_CENTER`] the centre,
//! [`STICK_MAX`] right or down. A full deflection to the left or up is
//! exactly `0`, to the right or down exactly `0xFFFF`, so each identity
//! sends its own ends (XInput ±32767 and −32768, HID `0x00` and `0xFF`,
//! the Switch Pro's calibrated range).
//!
//! **The D-pad mode** ([`combine`]): in the digital mode, the analog
//! sticks go out as they are. In a stick mode, the D-pad's stick takes
//! the digital directions per axis: an axis with a held direction is at
//! full deflection, and an axis with none takes the analog stick of
//! that side. The other stick is analog.
//!
//! Cost: a few integer steps per stick: one square root and three
//! divisions, all `u32`. No floating point.

use crate::frame::{STICK_CENTER, STICK_MAX};
use crate::{DpadMode, Frame};

/// The largest ADC value (12 bits).
pub const ADC_MAX: u16 = 0x0FFF;
/// The middle of the ADC range: the centre of a stick that has no
/// centre of its own.
pub const ADC_MID: u16 = 0x0800;
/// The values of each axis that the boot centre averages: a power of
/// two. 16 ms at one value per 1 ms pass.
pub const CENTRE_SAMPLES: u16 = 16;

/// The tuning of a stick, in ADC counts. A profile setting later
/// (a wire change); the defaults until then.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tuning {
    /// The radius of the dead zone around the centre.
    pub dead_zone: u16,
    /// The distance from the centre that is a full deflection. More
    /// than `dead_zone`.
    pub full: u16,
    /// How far an axis must move before its value changes.
    pub hysteresis: u16,
    /// The largest distance of a boot centre from [`ADC_MID`].
    pub centre_limit: u16,
}

impl Tuning {
    /// The defaults (a builder's choice, waiting for the owner): a dead
    /// zone of 160 counts (7.8 % of the half range), full deflection at
    /// 1840 counts (90 %), a hysteresis of 4 counts, and a boot centre
    /// at most 128 counts from the middle. With a centre at that limit,
    /// each side still has 1919 counts: more than `full`.
    pub const DEFAULT: Tuning = Tuning { dead_zone: 160, full: 1840, hysteresis: 4, centre_limit: 128 };
}

impl Default for Tuning {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// One analog stick: its inversion, its tuning and its state (the
/// centre and the hysteresis).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AnalogStick {
    invert: (bool, bool),
    tuning: Tuning,
    /// The centre of each axis; `None` while the boot centre is found.
    centre: Option<(u16, u16)>,
    /// The sums of the boot centre, and how many values they have.
    sums: (u32, u32),
    count: u16,
    /// The kept value of each axis; `None` before the first value.
    held: Option<(u16, u16)>,
}

impl AnalogStick {
    /// A stick that finds its centre at boot. `invert_x` and `invert_y`
    /// are the board file's: true when the ADC value goes down as the
    /// stick moves right or down.
    pub const fn new(invert_x: bool, invert_y: bool, tuning: Tuning) -> Self {
        Self { invert: (invert_x, invert_y), tuning, centre: None, sums: (0, 0), count: 0, held: None }
    }

    /// A stick with a fixed centre, in ADC counts (a stored calibration
    /// later).
    pub const fn with_centre(invert_x: bool, invert_y: bool, tuning: Tuning, centre: (u16, u16)) -> Self {
        Self { invert: (invert_x, invert_y), tuning, centre: Some(centre), sums: (0, 0), count: 0, held: None }
    }

    /// The centre in ADC counts, once it is known.
    pub const fn centre(&self) -> Option<(u16, u16)> {
        self.centre
    }

    /// Takes one pair of ADC values (X, Y; 12 bits, larger values are
    /// cut to [`ADC_MAX`]) and gives the stick's position on the frame's
    /// scale.
    pub fn update(&mut self, raw: (u16, u16)) -> (u16, u16) {
        let raw = (raw.0.min(ADC_MAX), raw.1.min(ADC_MAX));
        let h = self.tuning.hysteresis;
        let held = match self.held {
            None => raw,
            Some((x, y)) => (keep(x, raw.0, h), keep(y, raw.1, h)),
        };
        self.held = Some(held);
        let Some((cx, cy)) = self.centre else {
            self.find_centre(raw);
            return (STICK_CENTER, STICK_CENTER);
        };
        let dx = offset(held.0, cx, self.invert.0);
        let dy = offset(held.1, cy, self.invert.1);
        position(dx, dy, &self.tuning)
    }

    /// Adds `raw` to the boot centre's sums; the last value sets the
    /// centre.
    fn find_centre(&mut self, raw: (u16, u16)) {
        self.sums.0 += u32::from(raw.0);
        self.sums.1 += u32::from(raw.1);
        self.count += 1;
        if self.count < CENTRE_SAMPLES {
            return;
        }
        let n = u32::from(CENTRE_SAMPLES);
        let limit = self.tuning.centre_limit;
        let mean = |sum: u32| {
            // A mean of 12-bit values fits in u16.
            let m = u16::try_from((sum + n / 2) / n).unwrap_or(ADC_MID);
            if m.abs_diff(ADC_MID) > limit { ADC_MID } else { m }
        };
        self.centre = Some((mean(self.sums.0), mean(self.sums.1)));
    }
}

/// The kept value: `raw` when it is more than `h` away from `held`,
/// else `held`.
const fn keep(held: u16, raw: u16, h: u16) -> u16 {
    if raw.abs_diff(held) > h { raw } else { held }
}

/// The signed offset of `value` from `centre`, negated for an inverted
/// axis.
fn offset(value: u16, centre: u16, invert: bool) -> i32 {
    let d = i32::from(value) - i32::from(centre);
    if invert { -d } else { d }
}

/// The position on the frame's scale of an offset `(dx, dy)` from the
/// centre, in ADC counts (right and down positive), with the radial dead
/// zone and scale of `tuning`.
pub fn position(dx: i32, dy: i32, tuning: &Tuning) -> (u16, u16) {
    let (ax, ay) = (dx.unsigned_abs(), dy.unsigned_abs());
    // At most 2 × 4095² from 12-bit values; saturate for any other input.
    let r = ax.saturating_mul(ax).saturating_add(ay.saturating_mul(ay)).isqrt();
    let dead = u32::from(tuning.dead_zone);
    let full = u32::from(tuning.full).max(dead + 1);
    if r <= dead {
        return (STICK_CENTER, STICK_CENTER);
    }
    // The length from 0 to 1 in Q16: at most 65536.
    let k = ((r.min(full) - dead) << 16) / (full - dead);
    (axis(dx, ax, k, r), axis(dy, ay, k, r))
}

/// One axis: `a` = |d| of `r`, scaled by the length `k` (Q16).
fn axis(d: i32, a: u32, k: u32, r: u32) -> u16 {
    // |d| ≤ r, so t ≤ k ≤ 65536; |d| × k < 2³² for 12-bit offsets.
    let t = (a.min(r) * k / r).min(1 << 16);
    // t × 32768 ≤ 2³¹: fits. The results are at most 0x8000 and 0x7FFF.
    let low = u16::try_from((t * 0x8000) >> 16).unwrap_or(0x8000);
    let high = u16::try_from((t * 0x7FFF) >> 16).unwrap_or(0x7FFF);
    if d < 0 { STICK_CENTER - low } else { STICK_CENTER + high }
}

/// Puts the analog sticks into a frame that the pipeline made (after the
/// D-pad mode). `left` and `right` are the analog positions, `None` for
/// a side with no analog stick (the frame keeps what it has). In the
/// digital mode both sticks are analog. In a stick mode, an axis of the
/// D-pad's stick with a digital deflection keeps it; an axis at the
/// centre takes the analog value. A neutral pass (the system layer is
/// open) keeps its centred sticks.
pub fn combine(frame: &mut Frame, mode: DpadMode, left: Option<(u16, u16)>, right: Option<(u16, u16)>, neutral: bool) {
    if neutral {
        return;
    }
    let (left_digital, right_digital) = match mode {
        DpadMode::Digital => (false, false),
        DpadMode::LeftStick => (true, false),
        DpadMode::RightStick => (false, true),
    };
    if let Some(a) = left {
        frame.left = merge(frame.left, a, left_digital);
    }
    if let Some(a) = right {
        frame.right = merge(frame.right, a, right_digital);
    }
}

/// The stick `digital` from the D-pad mode (when `on`) over the analog
/// stick `analog`, per axis.
const fn merge(digital: (u16, u16), analog: (u16, u16), on: bool) -> (u16, u16) {
    if !on {
        return analog;
    }
    let x = if digital.0 == STICK_CENTER { analog.0 } else { digital.0 };
    let y = if digital.1 == STICK_CENTER { analog.1 } else { digital.1 };
    (x, y)
}

// `STICK_MAX` is the frame's right or down end: `axis` reaches it.
const _: () = assert!(STICK_CENTER as u32 + 0x7FFF == STICK_MAX as u32);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::STICK_MIN;
    use crate::test_util::Lcg;
    use crate::{Dpad, directions::stick};

    // The expected values come from the rules of the module comment,
    // worked by hand with the default tuning: a dead zone of 160 counts
    // and full deflection at 1840, so the active band is 1680 counts.

    const T: Tuning = Tuning::DEFAULT;
    const MID: (u16, u16) = (ADC_MID, ADC_MID);

    fn at(dx: i32, dy: i32) -> (u16, u16) {
        position(dx, dy, &T)
    }

    /// A stick with its centre at the middle, no inversion.
    fn fixed() -> AnalogStick {
        AnalogStick::with_centre(false, false, T, MID)
    }

    #[test]
    fn the_centre_is_exact() {
        assert_eq!(at(0, 0), (STICK_CENTER, STICK_CENTER));
        assert_eq!(fixed().update(MID), (STICK_CENTER, STICK_CENTER));
    }

    #[test]
    fn inside_the_dead_zone_is_the_centre() {
        // r = 160 is still in; r = √(100² + 100²) = 141.
        for (dx, dy) in [(160, 0), (0, -160), (-160, 0), (100, 100), (-100, 100), (113, -113)] {
            assert_eq!(at(dx, dy), (STICK_CENTER, STICK_CENTER), "{dx} {dy}");
        }
        // One count past it: 1/1680 of 32767 is 19.5, so 19 (rounded down).
        assert_eq!(at(161, 0), (0x8000 + 19, STICK_CENTER));
    }

    #[test]
    fn half_the_band_is_half_scale() {
        // 160 + 840 = 1000 counts: half of the band, so half of 0x7FFF
        // (16383.5, rounded down) and half of 0x8000.
        assert_eq!(at(1000, 0), (0xBFFF, STICK_CENTER));
        assert_eq!(at(-1000, 0), (0x4000, STICK_CENTER));
        assert_eq!(at(0, 1000), (STICK_CENTER, 0xBFFF));
        assert_eq!(at(0, -1000), (STICK_CENTER, 0x4000));
    }

    #[test]
    fn the_extremes_are_the_ends_of_the_scale() {
        for d in [1840, 1900, 2047, 4095] {
            assert_eq!(at(d, 0), (STICK_MAX, STICK_CENTER));
            assert_eq!(at(-d, 0), (STICK_MIN, STICK_CENTER));
            assert_eq!(at(0, d), (STICK_CENTER, STICK_MAX));
            assert_eq!(at(0, -d), (STICK_CENTER, STICK_MIN));
        }
        let mut s = fixed();
        assert_eq!(s.update((ADC_MAX, ADC_MID)), (STICK_MAX, STICK_CENTER));
        assert_eq!(s.update((ADC_MID, 0)), (STICK_CENTER, STICK_MIN));
        // Above 12 bits is cut to the 12-bit end.
        assert_eq!(s.update((ADC_MID, u16::MAX)), (STICK_CENTER, STICK_MAX));
    }

    #[test]
    fn a_full_diagonal_is_on_the_circle() {
        // 45° at full deflection: each axis is 1/√2 of the end, about
        // 23170 counts of the frame scale from the centre.
        let (x, y) = at(1500, -1500);
        assert!(x.abs_diff(0x8000 + 23170) <= 8, "{x:#x}");
        assert!(y.abs_diff(0x8000 - 23170) <= 8, "{y:#x}");
        // A digital corner is in the corner: the analog stick is not.
        assert_eq!(stick(Dpad::RIGHT | Dpad::UP), (STICK_MAX, STICK_MIN));
    }

    #[test]
    fn the_board_inversion_turns_each_axis() {
        // The board file's `invert`: the ADC value goes down as the stick
        // moves right (x) or down (y).
        let mut s = AnalogStick::with_centre(true, false, T, MID);
        assert_eq!(s.update((ADC_MID + 1000, ADC_MID)), (0x4000, STICK_CENTER));
        assert_eq!(s.update((ADC_MID, ADC_MID + 1000)), (STICK_CENTER, 0xBFFF));
        let mut s = AnalogStick::with_centre(true, true, T, MID);
        assert_eq!(s.update((0, ADC_MID)), (STICK_MAX, STICK_CENTER));
        assert_eq!(s.update((ADC_MID, ADC_MAX)), (STICK_CENTER, STICK_MIN));
        let mut s = AnalogStick::with_centre(false, true, T, MID);
        assert_eq!(s.update((0, ADC_MID)), (STICK_MIN, STICK_CENTER));
        assert_eq!(s.update((ADC_MID, 0)), (STICK_CENTER, STICK_MAX));
    }

    #[test]
    fn the_centre_is_found_at_boot() {
        let mut s = AnalogStick::new(false, false, T);
        // The centre while it is found: 16 values.
        for _ in 0..CENTRE_SAMPLES {
            assert_eq!(s.update((2100, 1990)), (STICK_CENTER, STICK_CENTER));
        }
        assert_eq!(s.centre(), Some((2100, 1990)));
        assert_eq!(s.update((2100, 1990)), (STICK_CENTER, STICK_CENTER));
        // 1000 counts right of that centre: half the band.
        let mut s2 = AnalogStick::new(false, false, T);
        for _ in 0..CENTRE_SAMPLES {
            s2.update((2100, 1990));
        }
        assert_eq!(s2.update((3100, 1990)), (0xBFFF, STICK_CENTER));
    }

    #[test]
    fn a_stick_held_at_boot_takes_the_middle() {
        // 2177 is 129 counts from the middle: past the limit of 128.
        let mut s = AnalogStick::new(false, false, T);
        for _ in 0..CENTRE_SAMPLES {
            s.update((3000, 2177));
        }
        assert_eq!(s.centre(), Some(MID));
        // At the limit: kept.
        let mut s = AnalogStick::new(false, false, T);
        for _ in 0..CENTRE_SAMPLES {
            s.update((ADC_MID - 128, ADC_MID + 128));
        }
        assert_eq!(s.centre(), Some((ADC_MID - 128, ADC_MID + 128)));
    }

    #[test]
    fn the_boot_centre_averages_the_noise() {
        // The 16 values alternate 2040 and 2060: the mean is 2050.
        let mut s = AnalogStick::new(false, false, T);
        for i in 0..CENTRE_SAMPLES {
            let v = if i % 2 == 0 { 2040 } else { 2060 };
            s.update((v, v));
        }
        assert_eq!(s.centre(), Some((2050, 2050)));
    }

    #[test]
    fn noise_at_the_centre_stays_at_the_centre() {
        // ±40 counts of noise: inside the dead zone.
        let mut s = fixed();
        let mut rng = Lcg(7);
        for _ in 0..10_000 {
            let x = rng.range(u64::from(ADC_MID) - 40, u64::from(ADC_MID) + 40) as u16;
            let y = rng.range(u64::from(ADC_MID) - 40, u64::from(ADC_MID) + 40) as u16;
            assert_eq!(s.update((x, y)), (STICK_CENTER, STICK_CENTER));
        }
    }

    #[test]
    fn noise_at_full_deflection_stays_full() {
        // The stick at its stop, the ADC 0 to 60 counts below the top.
        let mut s = fixed();
        let mut rng = Lcg(11);
        for _ in 0..10_000 {
            let x = ADC_MAX - rng.range(0, 60) as u16;
            assert_eq!(s.update((x, ADC_MID)), (STICK_MAX, STICK_CENTER));
        }
    }

    #[test]
    fn noise_inside_the_hysteresis_keeps_the_value() {
        // Half way, ±4 counts of noise: the value does not move.
        let mut s = fixed();
        let first = s.update((ADC_MID + 1000, ADC_MID));
        assert_eq!(first, (0xBFFF, STICK_CENTER));
        let mut rng = Lcg(3);
        for _ in 0..10_000 {
            let x = rng.range(u64::from(ADC_MID) + 996, u64::from(ADC_MID) + 1004) as u16;
            assert_eq!(s.update((x, ADC_MID)), first);
        }
        // A real move: the new value (1100 counts; (1100 − 160) / 1680 of
        // 0x7FFF is 18334.4), within one count of the fixed-point steps.
        let (x, _) = s.update((ADC_MID + 1100, ADC_MID));
        assert!(x.abs_diff(0x8000 + 18334) <= 1, "{x:#x}");
    }

    #[test]
    fn the_digital_mode_sends_the_analog_sticks() {
        let mut f = Frame { dpad: Dpad::UP, ..Frame::default() };
        combine(&mut f, DpadMode::Digital, Some((1, 2)), Some((3, 4)), false);
        assert_eq!((f.left, f.right, f.dpad), ((1, 2), (3, 4), Dpad::UP));
    }

    #[test]
    fn a_stick_mode_takes_each_held_axis() {
        // Left stick mode, Up held: Y is digital, X is the analog stick.
        let mut f = Frame::default();
        DpadMode::LeftStick.apply(Dpad::UP, &mut f);
        combine(&mut f, DpadMode::LeftStick, Some((0x9000, 0xA000)), Some((5, 6)), false);
        assert_eq!(f.left, (0x9000, STICK_MIN));
        assert_eq!(f.right, (5, 6));
        // No direction held: the analog stick.
        let mut f = Frame::default();
        DpadMode::LeftStick.apply(Dpad::NONE, &mut f);
        combine(&mut f, DpadMode::LeftStick, Some((0x9000, 0xA000)), None, false);
        assert_eq!(f.left, (0x9000, 0xA000));
        // Right stick mode, a diagonal: both axes digital.
        let mut f = Frame::default();
        DpadMode::RightStick.apply(Dpad::DOWN | Dpad::LEFT, &mut f);
        combine(&mut f, DpadMode::RightStick, Some((7, 8)), Some((0x9000, 0xA000)), false);
        assert_eq!((f.left, f.right), ((7, 8), (STICK_MIN, STICK_MAX)));
    }

    #[test]
    fn a_side_with_no_stick_and_a_neutral_pass_keep_the_frame() {
        let mut f = Frame::default();
        DpadMode::RightStick.apply(Dpad::RIGHT, &mut f);
        combine(&mut f, DpadMode::RightStick, Some((1, 2)), None, false);
        assert_eq!((f.left, f.right), ((1, 2), (STICK_MAX, STICK_CENTER)));
        let mut f = Frame::default();
        combine(&mut f, DpadMode::Digital, Some((1, 2)), Some((3, 4)), true);
        assert_eq!(f, Frame::default());
    }
}
