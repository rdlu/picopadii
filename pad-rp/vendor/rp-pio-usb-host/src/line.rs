//! picopadii patch (2026-11-09, the warm attach): the `exec` instructions
//! that drive the line by hand (a reset, a resume). Pure: the host tests
//! include this file.
//!
//! The TX program has `.side_set 2` with no enable bit, so every
//! instruction, also one written to `SMx_INSTR`, carries a side-set in
//! bits 12:11 (bit 11 is the lower GPIO). The side-set pins are the SET
//! pins. RP2040 datasheet §3.5.1: "If side-set and an OUT or SET write to
//! the same pin simultaneously, the side-set data is used." So an `exec`
//! of `set pins, v` must carry the side-set `v` too; with side-set 0 it
//! drives SE0, whatever `v` is.
//!
//! The first resume patch (c2d166f) sent `set pins, 0b01` and `0b10` with
//! side-set 0: the line showed SE0, a reset of 25 ms, not a K.

/// `set pins, levels side levels`: both pins at `levels` (bit 0 the lower
/// GPIO), with a side-set that agrees.
pub(crate) const fn set_pins(levels: u8) -> u16 {
    let v = (levels & 0b11) as u16;
    0xE000 | (v << 11) | v
}

/// `set pindirs, 0b11 side levels`: both pins outputs, at `levels`.
pub(crate) const fn drive(levels: u8) -> u16 {
    let v = (levels & 0b11) as u16;
    0xE080 | (v << 11) | 0b11
}

/// The pin levels of K (bit 0 the lower GPIO): the pin that is low in J
/// is high. `j_high_on_lower`: J has the lower GPIO high (full speed with
/// D+ on the lower GPIO, as the S16).
pub(crate) const fn k_levels(j_high_on_lower: bool) -> u8 {
    if j_high_on_lower { 0b10 } else { 0b01 }
}

/// The levels of SE0: both pins low.
pub(crate) const SE0: u8 = 0b00;
