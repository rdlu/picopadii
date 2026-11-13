//! The brightness stage: the brightness setting is a perceived level,
//! and a curve gives the LED output for it (owner, round 18).
//!
//! The WS2812 LEDs are linear: a channel value of 25 gives a tenth of
//! the light of 255. The eye is not linear: a tenth of the light looks
//! like more than a third of full (L* 38). The curve is the CIE 1976
//! lightness L*: the setting is L* (0 to 100) and the output is the
//! relative luminance Y for it. So 10 % looks like a tenth of full: it
//! gives about 1.1 % of the light.
//!
//! The colour channels get no curve of their own: a colour is the value
//! that the LED gets at 100 %. Only the brightness is perceived.

use crate::colour::Rgb8;
use padii_config::leds::keys::MAX_STEP;
use padii_config::{MAX_LED_BRIGHTNESS, Rgb};

/// The brightness ladder, in percent (perceived): the steps of the
/// brightness keys and the menu's brightness row (owner, round 18: finer
/// at the low end), and of a key colour's brightness step (field 17).
/// Each step changes a full white key on the LEDs: with the CIE L* curve
/// and 8-bit channels, 2 %, 3 % and 5 % show the same as 1 % (white 1),
/// so they are not steps. 1 % is the faintest glow, 7 % white 2, 10 %
/// white 3, 15 % white 5.
pub const LADDER: [u8; 14] = [0, 1, 7, 10, 15, 20, 30, 40, 50, 60, 70, 80, 90, 100];

/// The level `step` ladder steps from `level` (field 17, owner
/// 2026-10-29). Up from the highest ladder step at or below `level`,
/// down from the lowest at or above it, so a level between two steps
/// goes to the next step each way (67 + 1 is 70, 67 - 1 is 60). It
/// stops at the lowest step above 0 and at 100. A level of 0 (off)
/// stays 0, and a step of 0 keeps the level.
pub const fn stepped(level: u8, step: i8) -> u8 {
    if level == 0 || step == 0 {
        return level;
    }
    let level = if level > MAX_LED_BRIGHTNESS { MAX_LED_BRIGHTNESS } else { level };
    let top = LADDER.len() - 1;
    let mut i = 1;
    if step > 0 {
        // The highest step at or below: LADDER[1] is 1, so one exists.
        while i < top && LADDER[i + 1] <= level {
            i += 1;
        }
        let up = step.unsigned_abs() as usize;
        LADDER[if i + up > top { top } else { i + up }]
    } else {
        // The lowest step at or above: LADDER[top] is 100.
        while LADDER[i] < level {
            i += 1;
        }
        let down = step.unsigned_abs() as usize;
        LADDER[if i > down { i - down } else { 1 }]
    }
}

/// The levels of the steps -3 to 3 at `level`, by `step + 3`: once per
/// frame, so a key's level is a table read. `steps` false (zen): every
/// entry is `level`.
pub(crate) fn step_levels(level: u8, steps: bool) -> [u8; STEPS] {
    let mut out = [level; STEPS];
    if steps {
        for (i, o) in out.iter_mut().enumerate() {
            // i is 0 to 6.
            *o = stepped(level, i8::try_from(i).unwrap_or(0) - MAX_STEP);
        }
    }
    out
}

/// The number of steps, -3 to 3.
pub(crate) const STEPS: usize = 2 * MAX_STEP as usize + 1;

/// The index of `step` in [`step_levels`]; a step out of range (that
/// validation refuses) counts as its end.
pub(crate) fn step_index(step: i8) -> usize {
    usize::try_from(i16::from(step.clamp(-MAX_STEP, MAX_STEP)) + i16::from(MAX_STEP)).unwrap_or(0)
}

/// The full scale of [`CURVE`]: the output at 100 %.
const FULL: u32 = 65_535;

/// The output for each brightness percent, 0 to 100, as a part of
/// [`FULL`]. CIE L* to Y: `Y = L / 903.3` to `L = 8`, then
/// `Y = ((L + 16) / 116)³`; then `round(Y × 65535)`.
const CURVE: [u16; 101] = [
    0, 73, 145, 218, 290, 363, 435, 508, 580, 656, // 0–9
    738, 826, 922, 1024, 1134, 1251, 1376, 1509, 1650, 1800, // 10–19
    1959, 2127, 2304, 2491, 2687, 2894, 3111, 3338, 3576, 3826, // 20–29
    4087, 4359, 4643, 4940, 5248, 5569, 5903, 6251, 6611, 6985, // 30–39
    7373, 7775, 8192, 8623, 9069, 9530, 10006, 10498, 11006, 11530, // 40–49
    12071, 12628, 13202, 13793, 14401, 15027, 15671, 16333, 17014, 17713, // 50–59
    18431, 19168, 19924, 20700, 21497, 22313, 23149, 24007, 24885, 25784, // 60–69
    26705, 27648, 28612, 29598, 30607, 31639, 32694, 33771, 34872, 35997, // 70–79
    37146, 38319, 39516, 40738, 41986, 43258, 44555, 45879, 47228, 48603, // 80–89
    50005, 51434, 52890, 54372, 55883, 57421, 58987, 60581, 62203, 63855, // 90–99
    65535, // 100
];

/// The colour at the perceived brightness `level` (percent; more than
/// 100 counts as 100): each channel `v × CURVE[level] / 65535`, rounded
/// to the nearest value.
///
/// A lit key stays lit: when every channel rounds to 0 but the colour
/// is not black and the level is not 0, the strongest channel (or
/// channels) shows 1. The hue can change at such a low level; the key
/// does not go dark. The other channels are not raised, so a key does
/// not go white.
pub(crate) fn scale(c: Rgb, level: u8) -> Rgb8 {
    let f = u32::from(CURVE[usize::from(level.min(MAX_LED_BRIGHTNESS))]);
    // 255 × 65535 + 32767 is below u32::MAX; the result is 255 or less.
    let s = |v: u8| u8::try_from((u32::from(v) * f + FULL / 2) / FULL).unwrap_or(u8::MAX);
    let out = Rgb8::new(s(c.r()), s(c.g()), s(c.b()));
    let top = c.r().max(c.g()).max(c.b());
    if out != Rgb8::OFF || f == 0 || top == 0 {
        return out;
    }
    let one = |v: u8| u8::from(v == top);
    Rgb8::new(one(c.r()), one(c.g()), one(c.b()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_rises() {
        assert!(CURVE.windows(2).all(|w| w[0] < w[1]));
        assert_eq!((CURVE[0], CURVE[100]), (0, 65_535));
    }

    /// Expected values by hand from CIE L*: `Y(L) = ((L + 16) / 116)³`.
    #[test]
    fn levels() {
        // Y(67) = (83 / 116)³ = 0.3663: 255 → 93.4, 65 → 23.8.
        assert_eq!(scale(Rgb(0xFFFFFF), 67), Rgb8::new(93, 93, 93));
        assert_eq!(scale(Rgb(0x000041), 67), Rgb8::new(0, 0, 24));
        // Y(10) = (26 / 116)³ = 0.01126: 255 → 2.87.
        assert_eq!(scale(Rgb(0xFFFFFF), 10), Rgb8::new(3, 3, 3));
        // Y(50) = (66 / 116)³ = 0.1842: 255 → 46.97, 128 → 23.6.
        assert_eq!(scale(Rgb(0xFF8000), 50), Rgb8::new(47, 24, 0));
        assert_eq!(scale(Rgb(0xFFFFFF), 0), Rgb8::OFF);
        assert_eq!(scale(Rgb(0x123456), 100), Rgb8::new(0x12, 0x34, 0x56));
        assert_eq!(scale(Rgb(0x123456), 200), Rgb8::new(0x12, 0x34, 0x56));
    }

    #[test]
    fn steps_on_the_ladder() {
        // On the ladder: one step each way.
        assert_eq!(stepped(50, 1), 60);
        assert_eq!(stepped(50, -1), 40);
        assert_eq!(stepped(50, 3), 80);
        assert_eq!(stepped(50, -3), 20);
        // Between two steps: the next step each way.
        assert_eq!(stepped(67, 1), 70);
        assert_eq!(stepped(67, -1), 60);
        assert_eq!(stepped(67, 0), 67);
        // The ends: never below 1, never above 100.
        assert_eq!(stepped(7, -3), 1);
        assert_eq!(stepped(1, -1), 1);
        assert_eq!(stepped(2, -1), 1);
        assert_eq!(stepped(90, 3), 100);
        assert_eq!(stepped(100, 1), 100);
        assert_eq!(stepped(10, 3), 30);
        // Off stays off.
        assert_eq!(stepped(0, 3), 0);
        assert_eq!(stepped(0, -3), 0);
        // The frame table.
        assert_eq!(step_levels(50, true), [20, 30, 40, 50, 60, 70, 80]);
        assert_eq!(step_levels(10, false), [10; 7]);
        assert_eq!((step_index(-3), step_index(0), step_index(3), step_index(9)), (0, 3, 6, 6));
    }

    #[test]
    fn a_lit_key_stays_lit() {
        // Y(1) = 1 / 903.3: 65 → 0.07, rounds to 0; the blue stays 1.
        assert_eq!(scale(Rgb(0x000041), 1), Rgb8::new(0, 0, 1));
        // 255 → 0.28: all three are the strongest.
        assert_eq!(scale(Rgb(0xFFFFFF), 1), Rgb8::new(1, 1, 1));
        // Only the strongest channel: the red does not go to 1 too.
        assert_eq!(scale(Rgb(0x2000FF), 1), Rgb8::new(0, 0, 1));
        // A channel that rounds to 1 itself: the others stay 0.
        // Y(5) = 5 / 903.3: 255 → 1.41, 16 → 0.09.
        assert_eq!(scale(Rgb(0xFF0010), 5), Rgb8::new(1, 0, 0));
        // Black stays black; level 0 is off.
        assert_eq!(scale(Rgb(0), 1), Rgb8::OFF);
        assert_eq!(scale(Rgb(0x000041), 0), Rgb8::OFF);
    }
}
