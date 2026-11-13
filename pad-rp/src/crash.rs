//! Panics and HardFaults with no debug probe (`docs/spike-m0.md`, "Crash
//! record").
//!
//! Without the `probe` feature, a panic or a HardFault writes a
//! [`Record`] to the `.crash` section, the first 256 bytes of SRAM4
//! (`memory-rp2040.x`), and resets with the watchdog. SRAM keeps its
//! content across that reset, and neither the bootrom nor the startup
//! code writes SRAM4, so the next boot finds the record. The host reads it
//! with the crash record request ([`CrashRequest`], in every build), which
//! clears it.
//!
//! A crash loop never gets to the request, so after [`BOOTSEL_AFTER`]
//! crashes with no read in between, the handler resets into BOOTSEL
//! instead. The USB bootloader keeps its data in the USB RAM, and its
//! PICOBOOT READ reads SRAM, so `picotool save -r` reads the record there.
//!
//! At boot, a record shows on the OLED as the crash page for
//! `screen::CRASH_MS` ([`peek`] reads it and does not clear it), so it can
//! be read at a console, where no host reads it (design §6.8.7).
//!
//! With `probe`, panic-probe and the default HardFault handler stay, and
//! defmt shows the panic; nothing writes the record.

use core::mem::MaybeUninit;
use embassy_usb::control::{InResponse, Recipient, Request as Setup, RequestType};
use padii_core::crash::{RECORD_LEN, Record};

/// `bRequest` of the crash record request: the one of the measure stats
/// request, with its own page.
pub const REQUEST: u8 = 0x4D;

/// `wIndex` of the crash record request ('C').
pub const PAGE: u16 = 0x43;

/// The crashes, with no read of the record in between, after which the
/// handler resets into BOOTSEL instead of into the firmware.
#[cfg_attr(feature = "probe", allow(dead_code, reason = "with a probe, panic-probe halts: no crash record"))]
pub const BOOTSEL_AFTER: u8 = 3;

/// The record. Not initialised: the startup code does not touch the
/// section (NOLOAD), so it keeps what the last crash wrote.
#[unsafe(link_section = ".crash")]
static mut RECORD: MaybeUninit<Record> = MaybeUninit::uninit();

/// The record in RAM; after a power-up, any bytes ([`Record::is_valid`]
/// tells).
fn read() -> Record {
    // SAFETY: any bytes are a `Record` (integers only); volatile, so the
    // read is not assumed from the uninitialised static.
    unsafe { core::ptr::read_volatile((&raw const RECORD).cast::<Record>()) }
}

fn write(r: &Record) {
    // SAFETY: only the crash handlers and the USB task write it, and a
    // crash handler never returns to the USB task.
    unsafe { core::ptr::write_volatile((&raw mut RECORD).cast::<Record>(), *r) }
}

/// A crash record waits to be read: the last reset was a crash.
pub fn pending() -> bool {
    read().is_valid()
}

/// The record of the last crashes, if there is one, and keeps it: the
/// crash page at boot shows it (`screen.rs`), and the host still reads
/// it with the request.
pub fn peek() -> Option<Record> {
    let r = read();
    r.is_valid().then_some(r)
}

/// The record of the last crashes, and clears it.
pub fn take() -> Record {
    let r = read();
    if r.is_valid() {
        write(&Record::EMPTY);
    }
    r
}

/// Answers the crash record request: `bmRequestType` 0xC0, `bRequest`
/// [`REQUEST`], `wValue` 0, `wIndex` [`PAGE`]. The reply is the record,
/// [`RECORD_LEN`] bytes, all zero with no record. Reading clears it.
pub struct CrashRequest;

impl embassy_usb::Handler for CrashRequest {
    fn control_in<'a>(&'a mut self, req: Setup, buf: &'a mut [u8]) -> Option<InResponse<'a>> {
        if req.request_type != RequestType::Vendor
            || req.recipient != Recipient::Device
            || req.request != REQUEST
            || req.value != 0
            || req.index != PAGE
        {
            return None;
        }
        let out = buf.get_mut(..RECORD_LEN)?;
        out.copy_from_slice(&take().to_bytes());
        Some(InResponse::Accepted(out))
    }
}

#[cfg(not(feature = "probe"))]
mod handlers {
    use super::{BOOTSEL_AFTER, read, write};
    use core::fmt::Write as _;
    use core::sync::atomic::{AtomicBool, Ordering};
    use cortex_m_rt::{ExceptionFrame, exception};
    use padii_core::crash::{Kind, Record, short_path};

    /// Set by the first crash: a panic inside the handler skips to the
    /// reset.
    static CRASHING: AtomicBool = AtomicBool::new(false);

    #[panic_handler]
    fn panic(info: &core::panic::PanicInfo) -> ! {
        cortex_m::interrupt::disable();
        if CRASHING.load(Ordering::Relaxed) {
            reset(false);
        }
        CRASHING.store(true, Ordering::Relaxed);
        let mut r = start(Kind::Panic, 0, 0);
        if let Some(at) = info.location() {
            let _ = write!(r, "{}:{}: ", short_path(at.file()), at.line());
        }
        let _ = write!(r, "{}", info.message());
        finish(r)
    }

    #[exception]
    unsafe fn HardFault(frame: &ExceptionFrame) -> ! {
        CRASHING.store(true, Ordering::Relaxed);
        let mut r = start(Kind::HardFault, frame.pc(), frame.lr());
        let _ = r.write_str("HardFault");
        finish(r)
    }

    /// A record for this crash, counting the ones not read yet.
    fn start(kind: Kind, pc: u32, lr: u32) -> Record {
        let count = read().crashes().saturating_add(1);
        // The timer read takes no lock.
        let uptime_ms = embassy_time::Instant::now().as_millis() as u32;
        Record::new(kind, count, pc, lr, uptime_ms)
    }

    fn finish(r: Record) -> ! {
        write(&r);
        reset(r.count >= BOOTSEL_AFTER)
    }

    /// Resets the whole chip, both cores, into the firmware or into
    /// BOOTSEL. Neither way clears SRAM.
    fn reset(bootsel: bool) -> ! {
        if bootsel {
            crate::bootsel();
        }
        // SAFETY: the firmware never uses the watchdog; this is the end.
        let wdt = unsafe { embassy_rp::peripherals::WATCHDOG::steal() };
        embassy_rp::watchdog::Watchdog::new(wdt).trigger_reset();
        loop {
            cortex_m::asm::nop();
        }
    }
}
