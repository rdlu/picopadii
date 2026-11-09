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

use pad_rp_host_tests::pio_usb::{
    EOP_ADDR, EOP_CLOCK_HZ, EOP_CYCLES, EOP_WAIT_US, EndStep, IDLE_ADDR, SE0, clkdiv_bits, drive, eop_ns, jmp,
    k_levels, resume_end, set_pins,
};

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

/// The TX program's first two slots, from its source (`tx_pio.rs`) as the
/// datasheet runs them (§3.4.9 `irq`, §3.4.5 `out` with autopull, §3.5.1
/// side-set): slot 0 `irq 0 side 0b00 [7]` holds SE0 for 8 cycles, then
/// slot 1 `out pc, 2 side J [3]` drives J and waits, as the FIFO is empty
/// after the restart. Gives the levels of each state-machine cycle after
/// the start, from the slot `pc`.
fn run_from(pc: u8, j: u8, cycles: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut pc = pc;
    let mut left = 8u32;
    for _ in 0..cycles {
        match pc {
            // The side-set from the instruction's first cycle, through its
            // delay of 7; then the next slot.
            0 => {
                out.push(0b00);
                left -= 1;
                if left == 0 {
                    pc = 1;
                }
            }
            // A stall: the side-set holds.
            1 => out.push(j),
            _ => unreachable!("the end runs slots 0 and 1 only"),
        }
    }
    out
}

/// The resume's end (2026-11-09, the carried session's reset): every CPU
/// step before the start keeps K; the PIO alone drives SE0 for the EOP
/// slot's 8 cycles, then J. No CPU step comes between SE0 and J, so a
/// flash fetch or an interrupt cannot make the SE0 longer.
#[test]
fn the_pio_times_the_resume_end() {
    for j_high_on_lower in [true, false] {
        let k = k_levels(j_high_on_lower);
        let j = if j_high_on_lower { 0b01 } else { 0b10 };
        // K driven, the state machine stopped: the resume's K.
        let (mut levels, outputs) = (k, 0b11u8);
        let mut pc = IDLE_ADDR;
        let steps = resume_end(k);
        let run = steps.iter().position(|s| *s == EndStep::Run).expect("a start");
        for step in &steps[..run] {
            match *step {
                EndStep::Exec(instr) => {
                    // JMP: bits 15:13 `000`, condition `000` (always).
                    assert_eq!(instr >> 13, 0, "a JMP");
                    assert_eq!((instr >> 5) & 0b111, 0, "always");
                    levels = ((instr >> 11) & 0b11) as u8;
                    pc = (instr & 0x1f) as u8;
                }
                EndStep::Stop | EndStep::Restart | EndStep::EopClock => {}
                EndStep::Run | EndStep::WaitEop | EndStep::BusClock => unreachable!("before the start"),
            }
            assert_eq!(line((levels, outputs), j_high_on_lower), Line::K, "{step:?} keeps K");
        }
        assert_eq!(pc, EOP_ADDR, "the start is at the EOP slot");
        assert!(
            steps[run + 1..].iter().all(|s| !matches!(s, EndStep::Exec(_))),
            "no CPU write to the pins after the start"
        );
        // The line after the start, one entry for each cycle.
        let cycles = run_from(pc, j, 12);
        let se0 = cycles.iter().take_while(|l| **l == 0b00).count();
        assert_eq!(se0 as u32, EOP_CYCLES, "SE0 for the EOP slot's cycles");
        assert!(cycles[se0..].iter().all(|l| *l == j), "then J");
        assert_eq!(line((cycles[se0], outputs), j_high_on_lower), Line::J);
        // The clock goes back to the bus's speed after the EOP.
        let wait = steps.iter().position(|s| *s == EndStep::WaitEop).expect("a wait");
        let back = steps.iter().position(|s| *s == EndStep::BusClock).expect("the bus clock");
        assert!(run < wait && wait < back);
    }
}

/// The EOP's SE0 at the system clocks of the builds (USB 2.0 §7.1.7.7, the
/// low-speed EOP that ends a resume; table 7-8: a source drives T_LEOPT,
/// 1.25 to 1.5 µs; a receiver takes 670 ns, T_LEOPR; §7.1.7.5: more than
/// 2.5 µs of SE0 may be a reset). 125 MHz: the HAL's default; 132 MHz: the
/// RP2040 host-port build; 150 MHz: the RP2350's.
#[test]
fn the_eop_is_two_low_speed_bit_times() {
    for clk in [125_000_000u32, 132_000_000, 150_000_000] {
        let div = clkdiv_bits(clk, EOP_CLOCK_HZ);
        let ns = eop_ns(clk, div);
        // A fractional divider changes each cycle by one system clock: the
        // 8 cycles stay inside the band also then.
        let jitter = 8 * 1_000_000_000 / u64::from(clk);
        assert!(ns + jitter <= 1500 && ns - jitter >= 1250, "{clk} Hz: {ns} ns ± {jitter}");
        // The wait for the end bounds a fault only.
        assert!(u64::from(EOP_WAIT_US) * 1000 > 2 * ns);
    }
    // The dividers by hand (16.8 fixed point): 132 / 6 = 22, 150 / 6 = 25,
    // 125 / 6 = 20.833, the nearest step 20 + 213/256.
    assert_eq!(clkdiv_bits(132_000_000, 6_000_000), 22 << 8);
    assert_eq!(clkdiv_bits(150_000_000, 6_000_000), 25 << 8);
    assert_eq!(clkdiv_bits(125_000_000, 6_000_000), (20 << 8) + 213);
}

/// The JMP encoding, from the datasheet's bit layout by hand (§3.4.2).
#[test]
#[allow(clippy::unusual_byte_groupings, reason = "the groups are the instruction's fields")]
fn the_jmp_encoding() {
    // jmp 0 side 0b10: 000 10 000 000 00000.
    assert_eq!(jmp(0, 0b10), 0b000_10_000_000_00000);
    // jmp 4 side 0b01: the driver's start of a packet (`tx_pio.rs`,
    // 0x0804).
    assert_eq!(jmp(4, 0b01), 0x0804);
}
