//! HD rumble to a light level: the rumble bytes of output reports `0x01`
//! and `0x10` as one 0–255 level per actuator, for the M3 rumble as
//! light (`padii-lights`' rumble input).
//!
//! # The bytes (`bluetooth_hid_notes.md`, "Rumble data"; `rumble_data_table.md`)
//!
//! Eight bytes: four for the left actuator, four for the right. In each
//! four:
//!
//! - byte 0, and bit 0 of byte 1: the high band's frequency;
//! - byte 1, bits 1–7: the high band's amplitude, `2n` for step `n`;
//! - byte 2, bits 0–6: the low band's frequency; bit 7: half a step of
//!   the low band's amplitude;
//! - byte 3: the low band's amplitude, `0x40 + n / 2` for step `n`.
//!
//! `00 01 40 40` is neutral (no amplitude). The step `n` is 0 to 100
//! (`0xC8` and `72` are the safe maximum); 101–127 exist and are "not
//! safe" for the actuators.
//!
//! # The level
//!
//! The amplitude is on a log scale: step 50 is only 0.25. The level
//! follows the amplitude, not the step, so a light shows what a hand
//! would feel: `level = amplitude × 255 / 1.003`, with the amplitude
//! from the table below, and 255 from step 100 up. An actuator's level
//! is the stronger of its two bands.

/// The amplitude of each step, in thousandths: the "Amplitude Rounded"
/// column of `rumble_data_table.md`, steps 0–100. The kernel's
/// `joycon_rumble_amplitudes` has the same values.
#[rustfmt::skip]
const AMPLITUDE: [u16; 101] = [
    0,
    10, 12, 14, 17, 20, 24, 28, 33, 40, 47,
    56, 67, 80, 95, 112, 117, 123, 128, 134, 140,
    146, 152, 159, 166, 173, 181, 189, 198, 206, 215,
    225, 230, 235, 240, 245, 251, 256, 262, 268, 273,
    279, 286, 292, 298, 305, 311, 318, 325, 332, 340,
    347, 355, 362, 370, 378, 387, 395, 404, 413, 422,
    431, 440, 450, 460, 470, 480, 491, 501, 512, 524,
    535, 547, 559, 571, 584, 596, 609, 623, 636, 650,
    665, 679, 694, 709, 725, 741, 757, 773, 790, 808,
    825, 843, 862, 881, 900, 920, 940, 960, 981, 1003,
];

/// The level of one amplitude step (0–127), 0–255.
pub fn amplitude_level(step: u8) -> u8 {
    let Some(&a) = AMPLITUDE.get(usize::from(step)) else { return 255 };
    let max = u32::from(AMPLITUDE[100]);
    // At most 255: `a` is at most `max`.
    ((u32::from(a) * 255 + max / 2) / max) as u8
}

/// The level of one actuator's four bytes: the stronger band.
fn actuator_level(b: &[u8]) -> u8 {
    let high = b[1] >> 1;
    // Below 0x40 is not a valid low amplitude: none.
    let low = match b[3].checked_sub(0x40) {
        // At most 0x3F: the step is at most 127.
        Some(n) => (n * 2) | (b[2] >> 7),
        None => 0,
    };
    amplitude_level(high).max(amplitude_level(low))
}

/// The rumble levels of the eight rumble bytes: (left, right) actuator,
/// 0–255 each.
pub fn rumble_level(data: &[u8; 8]) -> (u8, u8) {
    (actuator_level(&data[..4]), actuator_level(&data[4..]))
}

/// The neutral rumble bytes: no amplitude on either actuator
/// (`bluetooth_hid_notes.md`).
pub const NEUTRAL: [u8; 8] = [0x00, 0x01, 0x40, 0x40, 0x00, 0x01, 0x40, 0x40];

/// The high band's frequency byte of [`rumble_bytes`]: `0x28` (with bit 0
/// of byte 1 clear), the value that buzzed the 8BitDo Pro 3 on the S16
/// (`docs/m6-rounds.md`, "The new 8BitDo dongles at the desk").
const HIGH_FREQ: u8 = 0x28;
/// The low band's frequency byte: `0x60`, from the same round.
const LOW_FREQ: u8 = 0x60;

/// One actuator's four bytes for amplitude step `step` (0–100; more is
/// cut to 100, the safe maximum) on both bands. Step 0 is neutral.
const fn actuator_bytes(step: u8) -> [u8; 4] {
    let n = if step > 100 { 100 } else { step };
    if n == 0 {
        return [0x00, 0x01, 0x40, 0x40];
    }
    // `2n` is at most 200; `0x40 + n / 2` at most 0x72.
    [HIGH_FREQ, n * 2, LOW_FREQ | ((n & 1) << 7), 0x40 + n / 2]
}

/// The eight rumble bytes of output report `0x10` for the amplitude steps
/// (0–100) of the left and the right actuator (M6 part 3, 2026-11-07:
/// `padctl host rumble`). The inverse of [`rumble_level`] on the step.
pub const fn rumble_bytes(left: u8, right: u8) -> [u8; 8] {
    let [a, b, c, d] = actuator_bytes(left);
    let [e, f, g, h] = actuator_bytes(right);
    [a, b, c, d, e, f, g, h]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral_is_zero() {
        // `[00 01 40 40 00 01 40 40]` is neutral (`bluetooth_hid_notes.md`).
        assert_eq!(rumble_level(&[0x00, 0x01, 0x40, 0x40, 0x00, 0x01, 0x40, 0x40]), (0, 0));
        // All zeros (the kernel's first subcommands) is none too.
        assert_eq!(rumble_level(&[0; 8]), (0, 0));
    }

    #[test]
    fn the_steps_from_the_table() {
        assert_eq!(amplitude_level(0), 0);
        assert_eq!(amplitude_level(100), 255);
        assert_eq!(amplitude_level(127), 255);
        // Step 0x44 (HA `0x88`, LA `00 62`): 0.501 -> 127.
        assert_eq!(amplitude_level(0x44), 127);
    }

    #[test]
    fn each_band_and_side() {
        // The table's example: HF 0x01A8, HA 0x88; LF 0x63, LA 0x804D
        // (`rumble_data_table.md`): byte 0 0xA8, byte 1 0x88 + 0x01,
        // byte 2 0x63 + 0x80, byte 3 0x4D. HA 0x88 is step 0x44 (0.501);
        // LA `80 4D` is step 27 (0.189). The stronger: 0.501.
        let left = [0xA8, 0x89, 0xE3, 0x4D];
        assert_eq!(actuator_level(&left), 127);
        // The low band alone, LA `00 72` (step 100, 1.003): full.
        assert_eq!(actuator_level(&[0x00, 0x01, 0x40, 0x72]), 255);
        // The low band alone, LA `80 40` (step 1, 0.010): 3.
        assert_eq!(actuator_level(&[0x00, 0x01, 0xC0, 0x40]), 3);
        let data = [0x00, 0x01, 0x40, 0x40, 0xA8, 0x89, 0xE3, 0x4D];
        assert_eq!(rumble_level(&data), (0, 127));
    }

    #[test]
    fn the_bytes_of_a_step() {
        assert_eq!(rumble_bytes(0, 0), NEUTRAL);
        // Step 0x44: HA `0x88` (the round's bytes `28 88 60 61` have LA
        // step 66; here both bands have step 68).
        assert_eq!(rumble_bytes(0x44, 0), [0x28, 0x88, 0x60, 0x62, 0x00, 0x01, 0x40, 0x40]);
        assert_eq!(rumble_level(&rumble_bytes(0x44, 100)), (127, 255));
        assert_eq!(rumble_bytes(200, 1), [0x28, 200, 0x60, 0x72, 0x28, 2, 0xE0, 0x40]);
    }
}
