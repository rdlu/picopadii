//! The `exec` instructions that drive the host port's line by hand (the
//! vendored driver's `line.rs`, 2026-11-09): a reset (SE0) and a resume
//! (K).
//!
//! The model of an executed instruction comes from the RP2040 datasheet,
//! not from the code under test: the SET encoding (§3.4.10: bits 15:13
//! `111`, bits 12:8 the delay/side-set field, bits 7:5 the destination,
//! `000` pins and `100` pindirs, bits 4:0 the data), the side-set in the
//! most significant bits of the delay/side-set field (§3.5.1; the TX
//! program has `.side_set 2` with no enable bit: bits 12:11), and the
//! rule "If side-set and an OUT or SET write to the same pin
//! simultaneously, the side-set data is used" (§3.5.1).

use pad_rp_host_tests::pio_usb::{SE0, drive, k_levels, set_pins};

/// The line after one executed SET: `(levels, outputs)`, bit 0 the lower
/// GPIO, from `(levels, outputs)` before.
fn exec(instr: u16, (_, outputs): (u8, u8)) -> (u8, u8) {
    assert_eq!(instr >> 13, 0b111, "a SET instruction");
    let side = ((instr >> 11) & 0b11) as u8;
    let dest = (instr >> 5) & 0b111;
    let data = (instr & 0b11) as u8;
    // The side-set writes the levels of both pins at each instruction; it
    // wins over a SET to the pins.
    let outputs = if dest == 0b100 { data } else { outputs };
    (side, outputs)
}

/// What the device sees.
#[derive(Debug, PartialEq, Eq)]
enum Line {
    J,
    K,
    Se0,
    Released,
}

fn line((levels, outputs): (u8, u8), j_high_on_lower: bool) -> Line {
    if outputs != 0b11 {
        return Line::Released;
    }
    let j = if j_high_on_lower { 0b01 } else { 0b10 };
    match levels {
        0b00 => Line::Se0,
        l if l == j => Line::J,
        _ => Line::K,
    }
}

/// The resume drives K at both pin orders (full speed on the S16: D+ is
/// the lower GPIO, J has it high), with no SE0 on the way in.
#[test]
fn the_resume_drives_k() {
    for j_high_on_lower in [true, false] {
        let k = k_levels(j_high_on_lower);
        // The pins start released (inputs).
        let mut pins = (0b11, 0b00);
        pins = exec(set_pins(k), pins);
        assert_eq!(line(pins, j_high_on_lower), Line::Released, "the levels first");
        pins = exec(drive(k), pins);
        assert_eq!(line(pins, j_high_on_lower), Line::K, "j_high_on_lower {j_high_on_lower}");
        // The EOP's SE0.
        pins = exec(set_pins(SE0), pins);
        assert_eq!(line(pins, j_high_on_lower), Line::Se0);
    }
}

/// The first resume patch (c2d166f) sent `set pins, 0b10` (or `0b01`)
/// with side-set 0, after `set pindirs, 0b11` with side-set 0: SE0, a
/// reset, not a K.
#[test]
fn the_first_patch_drove_se0() {
    for (old, j_high_on_lower) in [(0xE002u16, true), (0xE001, false)] {
        let pins = exec(0xE083, (0b11, 0b00));
        let pins = exec(old, pins);
        assert_eq!(line(pins, j_high_on_lower), Line::Se0);
    }
}

/// The encodings, from the datasheet's bit layout by hand (grouped as
/// the instruction's fields).
#[test]
#[allow(clippy::unusual_byte_groupings, reason = "the groups are the instruction's fields")]
fn the_encodings() {
    // set pins, 0b10 side 0b10: 111 10 000 000 00010.
    assert_eq!(set_pins(0b10), 0b111_10_000_000_00010);
    // set pindirs, 0b11 side 0b01: 111 01 000 100 00011.
    assert_eq!(drive(0b01), 0b111_01_000_100_00011);
    // The reset's SE0 is the driver's constant 0xE000.
    assert_eq!(set_pins(SE0), 0xE000);
}
