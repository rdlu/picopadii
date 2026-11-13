//! The Stats page's memory rows (owner, 2026-11-13; design §6.8.3): the
//! program's size, the static RAM, and each core's stack high-water mark.
//!
//! - The program and the RAM come from the linker's symbols: they do not
//!   change while the firmware runs.
//! - The stacks: the boot paints the free part of each stack with
//!   [`STACK_PAINT`]. Core 0: [`paint_core0`], the first step of `main`
//!   after the copy of the code in RAM, from the end of `.uninit` up to
//!   the stack pointer; nothing runs on core 0 below `main`'s frame yet.
//!   Core 1: [`paint_core1`], before `spawn_core1`. The Stats page's draw
//!   (core 1, the screen task) calls [`step`] once a frame: it reads at
//!   most [`stack_mark::STEP_WORDS`] words of each stack. Nothing of this
//!   runs on core 0 after the boot, and nothing takes a lock.
//!
//! **Core 1's stack guard.** embassy-rp's `spawn_core1` guards core 1's
//! stack bottom: on the RP2040 an MPU region of core 1 with no access
//! over the lowest 32 bytes, on the RP2350 the MSPLIM register. A read
//! of the RP2040's guard from core 1 faults, so the scan of core 1's
//! stack starts [`GUARD`] bytes above its bottom, on both chips. Core 0
//! has no guard: `main` does not install one, and the build has no
//! flip-link.

use core::sync::atomic::{AtomicUsize, Ordering};

use crate::stack_mark::{self, STACK_PAINT, Scan};

/// The RP2040's MPU guard of core 1's stack: its lowest 32 bytes.
const GUARD: usize = 32;
/// The bytes under core 0's stack pointer that [`paint_core0`] leaves:
/// room for its own pushes.
const PAINT_MARGIN: usize = 256;
/// The XIP base: the flash's first byte, on both chips.
const XIP_BASE: usize = 0x1000_0000;

unsafe extern "C" {
    /// The end of the image in the flash (`memory-*.x`).
    static __flash_binary_end: u8;
    /// The RAM's first byte (`memory-*.x`).
    static __ram_origin: u8;
    /// cortex-m-rt: the end of `.uninit`, the last section in the RAM:
    /// core 0's stack starts here. Not `_stack_end`: in the RP2350's
    /// layout `.end_block` (in the flash) comes after `.uninit`, so
    /// cortex-m-rt's `_stack_end` there is an address in the flash.
    static __euninit: u32;
    /// cortex-m-rt: the top of core 0's stack (the RAM's end).
    static _stack_start: u32;
}

fn addr<T>(p: *const T) -> usize {
    p as usize
}

/// The program in the flash (boot2 and the image) and the flash below
/// the variants area, in bytes.
pub fn program() -> (u32, u32) {
    let end = addr(&raw const __flash_binary_end);
    let used = u32::try_from(end.saturating_sub(XIP_BASE)).unwrap_or(u32::MAX);
    (used, crate::storage::VARIANT_REGION.start)
}

/// The static RAM (the code in RAM, `.data`, `.bss` with core 1's stack,
/// `.uninit`) and the RAM, in bytes. The rest of the RAM is core 0's
/// stack.
pub fn ram() -> (u32, u32) {
    let origin = addr(&raw const __ram_origin);
    let used = core0_stack().0.saturating_sub(origin);
    let all = addr(&raw const _stack_start).saturating_sub(origin);
    (u32::try_from(used).unwrap_or(u32::MAX), u32::try_from(all).unwrap_or(u32::MAX))
}

/// Core 0's stack: its lowest word and its words. None (0 words) if the
/// layout does not put it in the RAM.
fn core0_stack() -> (usize, usize) {
    let bottom = addr(&raw const __euninit);
    let top = addr(&raw const _stack_start);
    if bottom < addr(&raw const __ram_origin) || bottom >= top {
        return (top, 0);
    }
    (bottom, (top - bottom) / 4)
}

/// Core 1's stack, as [`paint_core1`] gave it: its lowest word and its
/// words (0: not painted).
static CORE1_AT: AtomicUsize = AtomicUsize::new(0);
static CORE1_WORDS: AtomicUsize = AtomicUsize::new(0);

/// Core 1's whole stack: its lowest word and its words (0: not painted).
/// The stall watch reads it from core 0, guard and all.
#[cfg_attr(not(feature = "core1-watch"), allow(dead_code, reason = "only the stall watch reads it"))]
pub fn core1_stack() -> (usize, usize) {
    (CORE1_AT.load(Ordering::Relaxed), CORE1_WORDS.load(Ordering::Relaxed))
}

/// Core 0, the first step of `main` after the copy of the code in RAM:
/// paints core 0's stack from its end up to [`PAINT_MARGIN`] below the
/// stack pointer. The compiler can push this function's own registers
/// after the read of the stack pointer (the RP2350 build does): the
/// margin keeps them. No interrupt is on yet. Volatile writes: the
/// compiler makes no `memset` call of them. The margin's words are never
/// painted, so they count as used: they are under `main`'s frame, which
/// the executor uses at once.
#[inline(never)]
pub fn paint_core0() {
    let sp: usize;
    // SAFETY: reads the stack pointer; no memory access.
    unsafe { core::arch::asm!("mov {}, sp", out(reg) sp, options(nomem, nostack, preserves_flags)) };
    let (bottom, words) = core0_stack();
    let mut at = bottom as *mut u32;
    // Never past the margin, never past the stack.
    let end = (sp & !3).saturating_sub(PAINT_MARGIN).min(bottom + words * 4) as *mut u32;
    while at < end {
        // SAFETY: the words from the end of `.uninit` up to the margin
        // under the stack pointer are core 0's free stack: no frame is
        // there yet, and no static (the linker puts every RAM section
        // below it).
        unsafe {
            at.write_volatile(STACK_PAINT);
            at = at.add(1);
        }
    }
}

/// Paints core 1's stack, before core 1 starts.
pub fn paint_core1(stack: &mut [u8]) {
    for b in stack.as_chunks_mut::<4>().0 {
        *b = STACK_PAINT.to_ne_bytes();
    }
    CORE1_AT.store(stack.as_ptr() as usize, Ordering::Relaxed);
    CORE1_WORDS.store(stack.len() / 4, Ordering::Relaxed);
}

/// The scans of the two stacks: the cursor and the mark of each, kept
/// in atomics (one writer: the screen task on core 1). `usize::MAX`: no
/// mark yet.
struct Kept {
    cursor: AtomicUsize,
    mark: AtomicUsize,
}

static SCANS: [Kept; 2] = [
    Kept { cursor: AtomicUsize::new(0), mark: AtomicUsize::new(usize::MAX) },
    Kept { cursor: AtomicUsize::new(0), mark: AtomicUsize::new(usize::MAX) },
];

/// The part of each stack that the scan reads: its lowest word and its
/// words. Core 1's starts above the guard.
fn scanned(core: usize) -> (usize, usize) {
    if core == 0 {
        return core0_stack();
    }
    let (at, words) = core1_stack();
    if words == 0 {
        return (0, 0);
    }
    (at + GUARD, words.saturating_sub(GUARD / 4))
}

/// Core 1, the Stats page's draw: one step of each stack's scan. The
/// most that each core used since the boot, and its stack, in bytes:
/// `(None, size)` before the first pass ends.
pub fn step() -> [(Option<u32>, u32); 2] {
    core::array::from_fn(|core| {
        let (at, words) = scanned(core);
        let kept = &SCANS[core];
        let mark = kept.mark.load(Ordering::Relaxed);
        let mut scan = Scan::new(words);
        scan.cursor = kept.cursor.load(Ordering::Relaxed);
        scan.mark = (mark != usize::MAX).then_some(mark);
        if words > 0 {
            scan.step(stack_mark::STEP_WORDS, |i| {
                // SAFETY: `scanned` gives a painted stack of `words`
                // aligned words, outside core 1's guard. The other core
                // may write it meanwhile: a volatile read of a word, used
                // as a number only.
                unsafe { core::ptr::read_volatile((at as *const u32).add(i)) }
            });
        }
        kept.cursor.store(scan.cursor, Ordering::Relaxed);
        kept.mark.store(scan.mark.unwrap_or(usize::MAX), Ordering::Relaxed);
        let size = u32::try_from(words * 4).unwrap_or(u32::MAX);
        (scan.used_bytes().map(|b| u32::try_from(b).unwrap_or(u32::MAX)), size)
    })
}
