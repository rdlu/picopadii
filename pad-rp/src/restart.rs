//! The restart in another input mode (configuration §7.4, M2 part E):
//! the hand-off record ([`crate::handoff`]) in the `.handoff` section,
//! right after the crash record in SRAM4 (`memory-rp2040.x`), and the
//! watchdog reset. Like the crash record, the section is NOLOAD: the
//! startup code does not clear it, and the reset keeps SRAM.
//!
//! Why a reset: embassy-usb (0.7) builds the USB device once, from
//! `'static` buffers, for one identity; its endpoints belong to tasks
//! that never end, and embassy-rp's `Bus::disable` does nothing, so the
//! device cannot be taken down and built again for another mode. The
//! reset goes through the boot of a plug-in instead: the host sees the
//! pad leave and a new device arrive, as at a re-plug.

use crate::config::Config;
use crate::handoff::{self, Handoff, LEN};
use core::mem::MaybeUninit;
use core::sync::atomic::{Ordering, compiler_fence};
use padii_config::Profile;

#[unsafe(link_section = ".handoff")]
static mut RECORD: MaybeUninit<[u8; LEN]> = MaybeUninit::uninit();

/// The record, as bytes. After a power-up, any bytes (the CRC tells).
fn record() -> &'static [u8; LEN] {
    // SAFETY: any bytes are a byte array; the record is written only by
    // `restart`, which does not return, and cleared by `clear` at boot
    // after the last use of this reference.
    unsafe { &*(&raw const RECORD).cast::<[u8; LEN]>() }
}

/// The carry record (2026-11-09, `carry.rs`): in the same region, after
/// the hand-off record. The host task (core 1) writes it before the
/// restart into the firmware (the relay's, the menu's, the channel's) and
/// reads it once at its start.
#[cfg(feature = "host-port")]
#[unsafe(link_section = ".handoff")]
static mut CARRY: MaybeUninit<[u8; crate::carry::LEN]> = MaybeUninit::uninit();
#[cfg(feature = "host-port")]
const _: () = assert!(LEN + crate::carry::LEN <= handoff::REGION_LEN, "the carry record does not fit");

/// This boot came from a restart with a valid hand-off record (set once at
/// the boot, before core 1 starts). A carry record counts only then: not
/// after a power-up or a crash.
#[cfg(feature = "host-port")]
static FROM_RESTART: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Writes the carry record for the next boot.
#[cfg(feature = "host-port")]
pub fn put_carry(c: &crate::carry::Carry) {
    // SAFETY: only the host task (core 1) uses the record: here, and once
    // in `take_carry` at its start. No reference lives after the call.
    let rec = unsafe { &mut *(&raw mut CARRY).cast::<[u8; crate::carry::LEN]>() };
    crate::carry::write(c, rec);
    compiler_fence(Ordering::SeqCst);
}

/// The carry record of the boot before, if any and if this boot came from
/// a restart; it is cleared, so that a later reset does not use it again.
#[cfg(feature = "host-port")]
pub fn take_carry() -> Option<crate::carry::Carry> {
    // SAFETY: as in `put_carry`. After a power-up the bytes are any bytes;
    // the record's CRC tells.
    let rec = unsafe { &mut *(&raw mut CARRY).cast::<[u8; crate::carry::LEN]>() };
    let carry = crate::carry::read(rec).filter(|_| FROM_RESTART.load(Ordering::Relaxed));
    rec.fill(0);
    compiler_fence(Ordering::SeqCst);
    carry
}

/// The hand-off of the restart that led to this boot, if any. Call
/// [`clear`] once it is used. Call it once, at the boot.
pub fn pending() -> Option<handoff::Read<'static>> {
    let r = handoff::read(record());
    #[cfg(feature = "host-port")]
    FROM_RESTART.store(r.is_some(), Ordering::Relaxed);
    r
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
