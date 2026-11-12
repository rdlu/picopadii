//! The code in RAM (2026-11-12, the host-port gates round; design
//! §10.3.5): its copy from the flash at the boot.
//!
//! The RP2040's boot2 reads the flash with command 03h, one bit at a time,
//! at clk_sys ÷ 2. One line of the XIP cache (8 bytes) then costs about 96
//! SPI clocks, about 1.5 µs, or some 190 cycles of the core. Both cores
//! run their code through the one 16 KB cache, and core 1's work (the
//! LEDs, the OLED, the config service, the host port) is many times
//! larger than it. So core 1 evicts the lines of core 0's input pass,
//! and each pass loads them again. The gates round measured it: the more
//! core 1 runs, the slower core 0's loop.
//!
//! The linker script (`memory-rp2040.x`, `.ram_text`) puts the hot paths
//! in RAM: core 0's input pass and its USB send, the executor and the
//! timers of both cores, the time driver's interrupt, the critical section,
//! the memory copies, and the host port's 1 ms paths. Their load image is
//! in the flash; [`load`] copies it before any of that code runs.
//! `tools/ram-text.py` checks at each build that the hot functions are in
//! RAM.
//!
//! The RP2350 build has no `.ram_text` yet: the S16 has an RP2040, and
//! the round measured the RP2040 only.

/// Copies the code in RAM from its load image in the flash. The first
/// call of `main`, before the executor, a critical section or an
/// interrupt runs.
///
/// A volatile loop of words: the compiler makes no `memcpy` call of it
/// (the `memcpy` of this build is in RAM).
#[cfg(feature = "rp2040")]
#[inline(always)]
pub fn load() {
    unsafe extern "C" {
        static mut __sram_text: u32;
        static __eram_text: u32;
        static __siram_text: u32;
    }
    let mut to = &raw mut __sram_text;
    let end = &raw const __eram_text;
    let mut from = &raw const __siram_text;
    while to.cast_const() < end {
        // SAFETY: the linker script places `.ram_text` in RAM, word
        // aligned, with its load image at `__siram_text`. Nothing runs
        // from it yet, and nothing else uses that RAM.
        unsafe {
            to.write_volatile(from.read_volatile());
            to = to.add(1);
            from = from.add(1);
        }
    }
    // The new code is in RAM before the first call into it.
    cortex_m::asm::dsb();
    cortex_m::asm::isb();
}

/// The RP2350 has no code in RAM.
#[cfg(feature = "rp235x")]
#[inline(always)]
pub fn load() {}
