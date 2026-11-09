//! The restart in another input mode (configuration §7.4, M2 part E):
//! the hand-off record ([`crate::handoff`]) in the `.handoff` section,
//! right after the crash record in SRAM4 (`memory-rp2040.x`), and the
//! watchdog reset. Like the crash record, the section is NOLOAD: the
//! startup code does not clear it, and the reset keeps SRAM.
//!
//! Why a reset: embassy-usb 0.6 builds the USB device once, from
//! `'static` buffers, for one identity; its endpoints belong to tasks
//! that never end, and embassy-rp's `Bus::disable` does nothing, so the
//! device cannot be taken down and built again for another mode. The
//! reset goes through the boot of a plug-in instead: the host sees the
//! pad leave and a new device arrive, as at a re-plug.

use crate::config::Config;
use crate::handoff::{self, Handoff, LEN};
use core::mem::MaybeUninit;
use core::sync::atomic::{Ordering, compiler_fence};
use pad_config::Profile;

#[unsafe(link_section = ".handoff")]
static mut RECORD: MaybeUninit<[u8; LEN]> = MaybeUninit::uninit();

/// The record, as bytes. After a power-up, any bytes (the CRC tells).
fn record() -> &'static [u8; LEN] {
    // SAFETY: any bytes are a byte array; the record is written only by
    // `restart`, which does not return, and cleared by `clear` at boot
    // after the last use of this reference.
    unsafe { &*(&raw const RECORD).cast::<[u8; LEN]>() }
}

/// The note of the session end (2026-11-09, `session_end.rs`): in the
/// same region, after the record. The host task (core 1) writes it before
/// the relay's restart and reads it once at its start.
#[cfg(feature = "host-port")]
#[unsafe(link_section = ".handoff")]
static mut END_NOTE: MaybeUninit<[u8; crate::session_end::NOTE_LEN]> = MaybeUninit::uninit();
#[cfg(feature = "host-port")]
const _: () = assert!(LEN + crate::session_end::NOTE_LEN <= handoff::REGION_LEN, "the end note does not fit");

/// Writes the session end's note for the next boot.
#[cfg(feature = "host-port")]
pub fn put_end_note(steps: &crate::session_end::EndSteps) {
    // SAFETY: only the host task (core 1) uses the note: here, and once
    // in `take_end_note` at its start. No reference lives after the call.
    let rec = unsafe { &mut *(&raw mut END_NOTE).cast::<[u8; crate::session_end::NOTE_LEN]>() };
    crate::session_end::write_note(steps, rec);
    compiler_fence(Ordering::SeqCst);
}

/// The session end's note of the boot before, if any; it is cleared, so
/// that a later reset (a crash) does not show it again.
#[cfg(feature = "host-port")]
pub fn take_end_note() -> Option<crate::session_end::EndSteps> {
    // SAFETY: as in `put_end_note`. After a power-up the bytes are any
    // bytes; the note's CRC tells.
    let rec = unsafe { &mut *(&raw mut END_NOTE).cast::<[u8; crate::session_end::NOTE_LEN]>() };
    let steps = crate::session_end::read_note(rec);
    rec.fill(0);
    steps
}

/// The hand-off of the restart that led to this boot, if any. Call
/// [`clear`] once it is used.
pub fn pending() -> Option<handoff::Read<'static>> {
    handoff::read(record())
}

/// Clears the record: the next reset (a crash, the BOOTSEL hotkey) is
/// not a restart.
pub fn clear() {
    // SAFETY: boot only, before core 1 starts; no reference from
    // `pending` is used after this.
    unsafe { core::ptr::write_volatile((&raw mut RECORD).cast::<[u8; 4]>(), [0; 4]) }
}

/// Restarts into the ROM's USB bootloader (BOOTSEL), both interfaces on:
/// the BOOTSEL keys at plug-in, the BOOTSEL hotkey (core 0), and the
/// menu's BOOTSEL entry (core 1, after any flash step).
pub fn bootsel() -> ! {
    #[allow(unused_unsafe, reason = "unsafe on the RP2040, safe on the RP2350")]
    unsafe {
        embassy_rp::rom_data::reset_to_usb_boot(0, 0);
    }
    // The ROM call does not return.
    cortex_m::asm::udf()
}

/// Resets the chip with no hand-off: the next boot is a plug-in's (the
/// channel's factory reset, after the storage was erased).
pub fn reboot() -> ! {
    clear();
    cortex_m::asm::dsb();
    // SAFETY: as in `restart`.
    let wdt = unsafe { embassy_rp::peripherals::WATCHDOG::steal() };
    embassy_rp::watchdog::Watchdog::new(wdt).trigger_reset();
    loop {
        cortex_m::asm::nop();
    }
}

/// Writes the hand-off for `h` from `cfg` and the game slot `game`, and
/// resets the chip into the firmware. The caller makes sure no flash
/// work runs (`storage::busy`).
pub fn restart(cfg: &Config, game: Option<&Profile>, h: Handoff) -> ! {
    // In place: the record is 2612 B, too large for a copy on core 1's
    // stack (`tools/stack-frames.py`).
    // SAFETY: nothing else writes the record at run time, no reference
    // from `pending` lives after the boot's `clear`, and nothing runs
    // after this but the reset.
    let rec = unsafe { &mut *(&raw mut RECORD).cast::<[u8; LEN]>() };
    handoff::write(cfg, game, h, rec);
    // The writes reach the RAM before the reset.
    compiler_fence(Ordering::SeqCst);
    cortex_m::asm::dsb();
    // SAFETY: the firmware never uses the watchdog otherwise (the crash
    // handler does, and does not return).
    let wdt = unsafe { embassy_rp::peripherals::WATCHDOG::steal() };
    embassy_rp::watchdog::Watchdog::new(wdt).trigger_reset();
    loop {
        cortex_m::asm::nop();
    }
}
