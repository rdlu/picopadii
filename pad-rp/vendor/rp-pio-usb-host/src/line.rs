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
#[allow(dead_code, reason = "the host tests use it; the driver's SE0 is `tx_driver.rs`'s constant")]
pub(crate) const SE0: u8 = 0b00;

/// picopadii patch (2026-11-09, the carried session's reset): `jmp addr side
/// levels`. JMP is bits 15:13 `000`; the condition "always" is bits 7:5
/// `000`; the address is bits 4:0 (RP2040 datasheet §3.4.2).
pub(crate) const fn jmp(addr: u8, levels: u8) -> u16 {
    let v = (levels & 0b11) as u16;
    (v << 11) | (addr & 0x1f) as u16
}

/// The TX program's EOP slot (`tx_pio.rs`): address 0, `irq 0 side 0b00
/// [7]`. It drives SE0 for [`EOP_CYCLES`] cycles of the state machine; then
/// address 1 (`out pc, 2 side J`) drives J and waits for a FIFO word.
pub(crate) const EOP_ADDR: u8 = 0;

/// The address after the EOP slot: `out pc, 2` with the side-set of J.
pub(crate) const IDLE_ADDR: u8 = 1;

/// The cycles of the EOP slot: the instruction and its delay of 7.
#[allow(dead_code, reason = "the host tests use it")]
pub(crate) const EOP_CYCLES: u32 = 8;

/// The state machine's clock for the resume's EOP: the low-speed clock.
/// Then the [`EOP_CYCLES`] are 2 low-speed bit times (1.33 µs), the
/// low-speed EOP that ends a resume (USB 2.0 §7.1.7.7; table 7-8, T_LEOPT
/// 1.25 to 1.5 µs). The PIO times it, not the CPU.
pub(crate) const EOP_CLOCK_HZ: u32 = 6_000_000;

/// The limit of the wait for the end of the EOP, in µs: the EOP is about
/// 1.5 µs. It bounds a fault only.
pub(crate) const EOP_WAIT_US: u32 = 20;

/// A PIO clock divider in 16.8 fixed point (the layout of `SMx_CLKDIV`
/// bits 31:8), rounded to the nearest step. `clock.rs` uses it.
pub(crate) const fn clkdiv_bits(clk_sys_hz: u32, target_hz: u32) -> u64 {
    (((clk_sys_hz as u64) << 8) + (target_hz as u64 / 2)) / target_hz as u64
}

/// The SE0 of the resume's EOP, in ns: [`EOP_CYCLES`] at the divider
/// `div_bits` (16.8) of `clk_sys_hz`. A fractional divider changes each
/// cycle by one system clock; this is the mean.
#[allow(dead_code, reason = "the host tests use it")]
pub(crate) const fn eop_ns(clk_sys_hz: u32, div_bits: u64) -> u64 {
    EOP_CYCLES as u64 * div_bits * 1_000_000_000 / (256 * clk_sys_hz as u64)
}

/// One step of the resume's end ([`resume_end`]), in the order that the
/// driver runs them (`TxDriver::end_resume`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndStep {
    /// Stop the TX state machine. Its pins keep their levels and
    /// directions: K, driven.
    Stop,
    /// Empty its FIFOs and restart it: the output shift register is empty,
    /// so the `out` at [`IDLE_ADDR`] waits for a word.
    Restart,
    /// The clock divider of [`EOP_CLOCK_HZ`].
    EopClock,
    /// Run one instruction now (`SMx_INSTR`).
    Exec(u16),
    /// Start the state machine. From here the PIO drives the line: SE0 for
    /// [`EOP_CYCLES`], then J.
    Run,
    /// Wait until the state machine is at [`IDLE_ADDR`]: the EOP is over
    /// and J is driven. At most [`EOP_WAIT_US`].
    WaitEop,
    /// The clock divider of the bus's speed again.
    BusClock,
}

/// The resume's end, from K driven to J driven (USB 2.0 §7.1.7.7).
///
/// The PIO times the SE0: a `jmp` to the EOP slot that keeps K, then the
/// start. No CPU step comes between the first cycle of SE0 and J. The
/// patch before (2026-11-09) drove SE0 with one `exec` and J with another,
/// in code from the flash: an XIP cache miss between them (about 1.5 µs with
/// boot2 03h at 66 MHz) made the SE0 longer than 2.5 µs, which a device
/// may take as a reset (USB 2.0 §7.1.7.5).
pub(crate) const fn resume_end(k: u8) -> [EndStep; 7] {
    [
        EndStep::Stop,
        EndStep::Restart,
        EndStep::EopClock,
        EndStep::Exec(jmp(EOP_ADDR, k)),
        EndStep::Run,
        EndStep::WaitEop,
        EndStep::BusClock,
    ]
}
