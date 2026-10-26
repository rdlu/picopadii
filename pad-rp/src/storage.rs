//! The settings storage on the flash (configuration §7.2, design §9.4):
//! `pad-store` over the last 64 KB of the flash.
//!
//! The region is reserved in the memory layout (`memory-*.x`, the
//! `STORAGE` region): the image ends below it, and the linker checks
//! that. The check below ties the layout to `pad_store::region`, so the
//! two cannot drift apart.
//!
//! The embassy-rp 0.10 flash (`Flash::new_blocking`): each erase and
//! program runs from RAM inside a critical section (interrupts off on
//! core 0), after it has paused core 1 through the SIO FIFO (core 1 spins
//! in its FIFO interrupt with interrupts off, so it runs no flash code),
//! and it returns `InvalidCore` when called from core 1. So the storage
//! runs on core 0, and one flash step stops both cores: about 45 ms for
//! a sector erase (W25Q16JV: 45 ms typical, 400 ms at most), under 1 ms
//! for a 256-byte page program. Reads are plain XIP reads.
//!
//! [`StepFlash`] makes each step one call (an erase of one sector, a
//! program of at most one 256-byte flash page) and yields to the executor
//! after it. The save runs in [`run`], a core 0 task: it holds the CPU
//! only between two awaits, so the input loop runs a pass between two
//! steps, and a save stops the input for one step at a time, never for
//! the whole save (a save can be several erases, configuration §7.2).
//!
//! The hand-off (design §9.4): [`request_save`] puts a key and its bytes
//! into a static slot and wakes [`run`]. Any core may call it (core 1's
//! storage service will, M2 wave 2). Core 0's executor runs the task
//! when the input task waits for its next tick: at the end of a pipeline
//! pass. Only the `storage-test` build spawns it so far; nothing else
//! saves yet.

use core::ops::Range;

/// The flash size that the build assumes (the memory layout's).
#[cfg(not(feature = "rp235x"))]
pub const FLASH_SIZE: usize = 2 * 1024 * 1024;
#[cfg(feature = "rp235x")]
pub const FLASH_SIZE: usize = 4 * 1024 * 1024;

/// The region, as offsets from the flash start.
pub const REGION: Range<u32> = pad_store::region(FLASH_SIZE as u32);

const XIP_BASE: u32 = 0x1000_0000;

// The STORAGE region of the memory layout (build.rs reads it).
include!(concat!(env!("OUT_DIR"), "/storage_region.rs"));

const _: () = assert!(
    LINKER_STORAGE.0 == XIP_BASE + REGION.start && LINKER_STORAGE.1 == REGION.end - REGION.start,
    "memory-*.x STORAGE is not pad_store::region of FLASH_SIZE"
);
#[cfg(not(feature = "rp235x"))]
const _: () = assert!(REGION.start == pad_store::RP2040_REGION.start && REGION.end == pad_store::RP2040_REGION.end);

#[cfg(feature = "storage-test")]
pub use service::*;

#[cfg(feature = "storage-test")]
mod service {
    use super::{FLASH_SIZE, REGION};
    use core::cell::RefCell;
    use core::sync::atomic::{AtomicBool, Ordering};
    use defmt::{info, warn};
    use embassy_rp::Peri;
    use embassy_rp::flash::{Blocking, Error, Flash};
    use embassy_rp::peripherals::FLASH;
    use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
    use embassy_sync::signal::Signal;
    use embassy_time::Instant;
    use embedded_storage_async::nor_flash::{ErrorType, MultiwriteNorFlash, NorFlash, ReadNorFlash};
    use pad_store::{Key, MAX_VALUE, Store};
    // `fetch_max` on the M0+: portable-atomic, over the critical section.
    use portable_atomic::AtomicU32;

    /// The flash program unit: one step programs at most this, inside
    /// one flash page.
    const PROGRAM_PAGE: usize = 256;

    /// The embassy-rp flash, one step per call, with a yield after each
    /// (see the module docs). It also times the longest step: the
    /// longest input pause.
    pub struct StepFlash(Flash<'static, FLASH, Blocking, FLASH_SIZE>);

    /// The longest flash step so far, in µs.
    pub static LONGEST_STEP_US: AtomicU32 = AtomicU32::new(0);

    impl StepFlash {
        fn timed<T>(f: impl FnOnce() -> T) -> T {
            let start = Instant::now();
            let r = f();
            LONGEST_STEP_US.fetch_max(start.elapsed().as_micros() as u32, Ordering::Relaxed);
            r
        }
    }

    impl ErrorType for StepFlash {
        type Error = Error;
    }

    impl ReadNorFlash for StepFlash {
        const READ_SIZE: usize = 1;

        async fn read(&mut self, offset: u32, bytes: &mut [u8]) -> Result<(), Error> {
            self.0.blocking_read(offset, bytes)
        }

        fn capacity(&self) -> usize {
            FLASH_SIZE
        }
    }

    impl NorFlash for StepFlash {
        const WRITE_SIZE: usize = 1;
        const ERASE_SIZE: usize = pad_store::SECTOR as usize;

        async fn erase(&mut self, from: u32, to: u32) -> Result<(), Error> {
            let mut sector = from;
            while sector < to {
                let end = sector + pad_store::SECTOR;
                Self::timed(|| self.0.blocking_erase(sector, end))?;
                embassy_futures::yield_now().await;
                sector = end;
            }
            Ok(())
        }

        async fn write(&mut self, offset: u32, bytes: &[u8]) -> Result<(), Error> {
            let mut at = offset as usize;
            let mut rest = bytes;
            while !rest.is_empty() {
                let n = rest.len().min(PROGRAM_PAGE - at % PROGRAM_PAGE);
                Self::timed(|| self.0.blocking_write(at as u32, &rest[..n]))?;
                embassy_futures::yield_now().await;
                at += n;
                rest = &rest[n..];
            }
            Ok(())
        }
    }

    // NOR: a program only clears bits, so a written byte may be written
    // again (a record's removal clears its CRC).
    impl MultiwriteNorFlash for StepFlash {}

    struct Slot {
        pending: bool,
        key: Key,
        len: usize,
        bytes: [u8; MAX_VALUE],
    }

    static SLOT: Mutex<CriticalSectionRawMutex, RefCell<Slot>> =
        Mutex::new(RefCell::new(Slot { pending: false, key: 0, len: 0, bytes: [0; MAX_VALUE] }));
    static WAKE: Signal<CriticalSectionRawMutex, ()> = Signal::new();
    static BUSY: AtomicBool = AtomicBool::new(false);

    /// The slot holds a save that has not been done yet.
    #[derive(Debug, defmt::Format)]
    pub struct Busy;

    /// Hands a save to core 0: `bytes` become the value of `key` at the
    /// end of a pass. One save at a time: `Busy` while the slot is full.
    pub fn request_save(key: Key, bytes: &[u8]) -> Result<(), Busy> {
        assert!(bytes.len() <= MAX_VALUE);
        SLOT.lock(|s| {
            let mut s = s.borrow_mut();
            if s.pending {
                return Err(Busy);
            }
            s.key = key;
            s.len = bytes.len();
            s.bytes[..bytes.len()].copy_from_slice(bytes);
            s.pending = true;
            BUSY.store(true, Ordering::Relaxed);
            Ok(())
        })?;
        WAKE.signal(());
        Ok(())
    }

    /// A save is waiting or running.
    pub fn busy() -> bool {
        BUSY.load(Ordering::Relaxed)
    }

    /// The `storage-test` record: a counter.
    pub const TEST_KEY: Key = 0xFFFE;
    /// The counter as read back from the flash after the last save (or at
    /// boot); `u32::MAX`: none yet, or an error.
    pub static TEST_READBACK: AtomicU32 = AtomicU32::new(u32::MAX);
    /// The last save, start to read-back, in ms.
    pub static LAST_SAVE_MS: AtomicU32 = AtomicU32::new(0);

    /// Opens the store. The first boot over another firmware formats the
    /// region: 16 sector erases, under a second.
    pub async fn open(flash: Peri<'static, FLASH>) -> Store<StepFlash> {
        let flash = StepFlash(Flash::new_blocking(flash));
        let start = Instant::now();
        let (mut store, opened) = match Store::open(flash, REGION).await {
            Ok(s) => s,
            // Only a driver error can fail an open (a call from core 1,
            // a range outside the flash): a bug.
            Err(e) => defmt::panic!("storage open: {}", e),
        };
        info!("storage: {} in {} ms", opened, start.elapsed().as_millis());
        read_back(&mut store).await;
        store
    }

    async fn read_back(store: &mut Store<StepFlash>) {
        let mut buf = [0u8; 4];
        let v = match store.load(TEST_KEY, &mut buf).await {
            Ok(Some(4)) => u32::from_le_bytes(buf),
            Ok(Some(n)) => {
                warn!("storage: test record of {} bytes", n);
                u32::MAX
            }
            Ok(None) => 0,
            Err(e) => {
                warn!("storage: load: {}", e);
                u32::MAX
            }
        };
        TEST_READBACK.store(v, Ordering::Relaxed);
    }

    /// Core 0: performs the saves that [`request_save`] hands over.
    #[embassy_executor::task]
    pub async fn run(mut store: Store<StepFlash>) {
        let mut bytes = [0u8; MAX_VALUE];
        loop {
            WAKE.wait().await;
            let Some((key, len)) = SLOT.lock(|s| {
                let s = s.borrow();
                s.pending.then(|| {
                    bytes[..s.len].copy_from_slice(&s.bytes[..s.len]);
                    (s.key, s.len)
                })
            }) else {
                continue;
            };
            let start = Instant::now();
            let r = store.store(key, &bytes[..len]).await;
            if key == TEST_KEY {
                read_back(&mut store).await;
            }
            let ms = start.elapsed().as_millis() as u32;
            LAST_SAVE_MS.store(ms, Ordering::Relaxed);
            match r {
                Ok(()) => info!(
                    "storage: saved key {:#x} ({} bytes) in {} ms, longest step {} us",
                    key,
                    len,
                    ms,
                    LONGEST_STEP_US.load(Ordering::Relaxed)
                ),
                Err(e) => warn!("storage: save of key {:#x}: {}", key, e),
            }
            SLOT.lock(|s| s.borrow_mut().pending = false);
            BUSY.store(false, Ordering::Relaxed);
        }
    }
}
