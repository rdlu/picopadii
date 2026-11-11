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
//! after it. The requests run in [`run`], a core 0 task: it holds the CPU
//! only between two awaits, so the input loop runs a pass between two
//! steps, and a save stops the input for one step at a time, never for
//! the whole save (a save can be several erases, configuration §7.2).
//!
//! The hand-off (design §9.4): [`request_save`] puts a key and its bytes
//! into a static slot and wakes [`run`]. Any core may call it. Core 1's
//! config service (`config_service`) encodes and decodes the sections,
//! and uses the awaited forms, [`save`] and [`load`]. Core 0's executor
//! runs the task when the input task waits for its next tick: at the end
//! of a pipeline pass. Every build spawns it; nothing saves unless asked.
//!
//! Each flash step counts in [`steps`]: the input task resets its ticker
//! when the count moves, so after an erase (about 45 ms) it does not run
//! the missed passes back to back.
//!
//! The image region (`images.rs`, configuration §7.2.1) is on the same
//! flash, so its writes go through the same slot and task: a write is
//! one erase and up to 10 page programs, each one flash step. A
//! [`format`] (the factory reset) erases it too.
//!
//! The capture log (`capture/mod.rs`, 2026-11-11) is on the same flash
//! too: its save is up to 128 page programs, its clear 8 sector erases,
//! each one flash step, through the same slot and task.
//!
//! The variants area (2026-11-11, configuration §7.1.2) is a second
//! `pad-store` map, 128 KB right below the capture log, with its own
//! header and a key for each variant ID. Its requests go through the
//! same slot and task. Both maps use one flash driver: [`StepFlash`] is
//! a handle to it (see [`Driver`]). The task opens the variants map at
//! its start (the first boot formats it: 32 erases, each one flash
//! step), and publishes the size of each variant ([`variant_len`]) and
//! the area's use ([`variant_usage`]) after each request.
//!
//! Key `0xFFFE` ([`TEST_KEY`]) is the `storage-test` build's counter,
//! never a schema key: the schema's keys are `u8` (`config::key`). The
//! secrets are from `0x0100` (`channel::secret::store_key`, the `xsm3`
//! build), out of the schema's keys too.

use crate::{capture, images};
use core::cell::RefCell;
use core::ops::Range;
use core::sync::atomic::{AtomicBool, Ordering};
use defmt::{info, warn};
use embassy_rp::Peri;
use embassy_rp::flash::{Blocking, Error, Flash};
use embassy_rp::peripherals::FLASH;
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use embassy_sync::signal::Signal;
use embassy_time::{Instant, Timer};
use embedded_storage_async::nor_flash::{ErrorType, MultiwriteNorFlash, NorFlash, ReadNorFlash};
use pad_store::{Key, MAX_VALUE, Store, VariantStore};
// `fetch_max` and `fetch_add` on the M0+: portable-atomic, over the
// critical section.
use portable_atomic::AtomicU32;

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

/// The `storage-test` record: a counter. Reserved in every build; not a
/// schema key (those are `u8`), so the config never touches it.
#[cfg_attr(not(feature = "storage-test"), allow(dead_code, reason = "only the storage test uses it"))]
pub const TEST_KEY: Key = 0xFFFE;
const _: () = assert!(TEST_KEY > u8::MAX as Key);
/// Every section fits one value of the storage (a profile is 1024 bytes
/// since field 17, 2026-10-29).
const _: () = assert!(pad_config::MAX_SECTION_LEN <= MAX_VALUE);

/// The variants area, as offsets from the flash start: 128 KB right
/// below the capture log.
pub const VARIANT_REGION: Range<u32> = {
    let end = capture::REGION.start;
    end - pad_store::VARIANT_REGION_LEN..end
};

// The VARIANTS region of the memory layout (build.rs reads it).
include!(concat!(env!("OUT_DIR"), "/variants_region.rs"));

const _: () = assert!(
    LINKER_VARIANTS.0 == XIP_BASE + VARIANT_REGION.start
        && LINKER_VARIANTS.1 == VARIANT_REGION.end - VARIANT_REGION.start,
    "memory-*.x VARIANTS is not storage::VARIANT_REGION"
);
#[cfg(not(feature = "rp235x"))]
const _: () = assert!(VARIANT_REGION.start == 0x1B_8000);
/// A variant is one value of the variants map.
const _: () = assert!(pad_config::MAX_VARIANT_LEN <= MAX_VALUE);

/// The flash program unit: one step programs at most this, inside one
/// flash page.
const PROGRAM_PAGE: usize = 256;

type Driver = Flash<'static, FLASH, Blocking, FLASH_SIZE>;

/// The one flash driver of both maps (the settings and the variants).
///
/// Not a mutex: a critical section around a flash step would deadlock.
/// The step pauses core 1 through its FIFO interrupt, and core 1 can
/// wait for the same critical section with its interrupts off. The
/// driver needs no lock: only core 0's storage task ([`run`]) and the
/// boot ([`open`]) on core 0 use it, and each use ends before the next
/// await, so two uses never overlap.
struct Shared(core::cell::UnsafeCell<Option<Driver>>);

// SAFETY: core 0 only, one use at a time (see `Shared`).
unsafe impl Sync for Shared {}

static DRIVER: Shared = Shared(core::cell::UnsafeCell::new(None));

/// The embassy-rp flash, one step per call, with a yield after each (see
/// the module docs). It also times the longest step: the longest input
/// pause. A handle to the shared driver ([`Shared`]): only [`open`] makes
/// one, for each map.
pub struct StepFlash(());

/// Runs `f` on the driver. No await inside, so no other use overlaps.
fn with_driver<T>(f: impl FnOnce(&mut Driver) -> T) -> T {
    // SAFETY: see `Shared`: core 0 only, and this borrow ends before the
    // caller's next await.
    let d = unsafe { &mut *DRIVER.0.get() };
    match d {
        Some(d) => f(d),
        // `open` sets the driver before it makes the first handle.
        None => defmt::panic!("storage: no flash driver"),
    }
}

/// The longest flash step so far, in µs.
pub static LONGEST_STEP_US: AtomicU32 = AtomicU32::new(0);
static STEPS: AtomicU32 = AtomicU32::new(0);

/// Flash steps (erases and programs) so far. The input task resets its
/// ticker when this moves.
#[inline(always)]
pub fn steps() -> u32 {
    STEPS.load(Ordering::Relaxed)
}

impl StepFlash {
    fn timed<T>(f: impl FnOnce() -> T) -> T {
        let start = Instant::now();
        let r = f();
        LONGEST_STEP_US.fetch_max(start.elapsed().as_micros() as u32, Ordering::Relaxed);
        STEPS.fetch_add(1, Ordering::Relaxed);
        r
    }
}

impl ErrorType for StepFlash {
    type Error = Error;
}

impl ReadNorFlash for StepFlash {
    const READ_SIZE: usize = 1;

    async fn read(&mut self, offset: u32, bytes: &mut [u8]) -> Result<(), Error> {
        let r = with_driver(|d| d.blocking_read(offset, bytes));
        // A scan of the map is many small XIP reads: the open's pass over
        // the keys (before the input runs), or a load when the store does
        // not know all its keys (`pad_store::Store::keys`). A yield after
        // each lets the input loop run between them, so such a load does
        // not delay a pass by the whole scan.
        embassy_futures::yield_now().await;
        r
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
            Self::timed(|| with_driver(|d| d.blocking_erase(sector, end)))?;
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
            Self::timed(|| with_driver(|d| d.blocking_write(at as u32, &rest[..n])))?;
            embassy_futures::yield_now().await;
            at += n;
            rest = &rest[n..];
        }
        Ok(())
    }
}

// NOR: a program only clears bits, so a written byte may be written again
// (a record's removal clears its CRC).
impl MultiwriteNorFlash for StepFlash {}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Op {
    Save,
    Load,
    /// Removes the key's value (the channel's `ClearProfile`, saved).
    Remove,
    /// Erases every value and the image region (the channel's
    /// `FactoryReset`).
    Format,
    /// Writes the image buffer to the slot `key`'s images
    /// (`images::write`).
    ImageWrite,
    /// Erases the slot `key`'s images (`images::clear`).
    ImageClear,
    /// Programs the first `key` bytes of the sealed capture log
    /// (`capture::run`).
    CaptureWrite,
    /// Erases the capture log (the channel's `ClearCapture`).
    CaptureErase,
    /// Writes the capture's arm marker (`ArmCapture`, the menu).
    CaptureArm,
    /// Reads the variant `key` (configuration §7.1.2).
    #[expect(dead_code, reason = "the channel uses it from the next change on")]
    VariantLoad,
    /// Saves the variant `key`.
    #[expect(dead_code, reason = "the channel uses it from the next change on")]
    VariantSave,
    /// Removes the variant `key`.
    #[expect(dead_code, reason = "the channel uses it from the next change on")]
    VariantRemove,
}

/// The one-request slot. Free when `pending` is false.
struct Slot {
    pending: bool,
    /// An awaited request ([`save`], [`load`]): the slot stays taken
    /// after the work until the waiter has the result.
    awaited: bool,
    op: Op,
    key: Key,
    len: usize,
    bytes: [u8; MAX_VALUE],
    result: Result<Option<usize>, pad_store::Error>,
}

static SLOT: Mutex<CriticalSectionRawMutex, RefCell<Slot>> = Mutex::new(RefCell::new(Slot {
    pending: false,
    awaited: false,
    op: Op::Save,
    key: 0,
    len: 0,
    bytes: [0; MAX_VALUE],
    result: Ok(None),
}));
static WAKE: Signal<CriticalSectionRawMutex, ()> = Signal::new();
/// The awaited request is done. Reset when one is queued, in the slot's
/// lock, so a waiter never sees an older request's signal.
static DONE: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static BUSY: AtomicBool = AtomicBool::new(false);

/// The slot holds a request that has not been done yet.
#[derive(Debug, defmt::Format)]
pub struct Busy;

fn queue(op: Op, key: Key, bytes: &[u8], awaited: bool) -> Result<(), Busy> {
    assert!(bytes.len() <= MAX_VALUE);
    SLOT.lock(|s| {
        let mut s = s.borrow_mut();
        if s.pending {
            return Err(Busy);
        }
        s.op = op;
        s.key = key;
        s.len = bytes.len();
        s.bytes[..bytes.len()].copy_from_slice(bytes);
        s.pending = true;
        s.awaited = awaited;
        if awaited {
            DONE.reset();
        }
        if op != Op::Load {
            BUSY.store(true, Ordering::Relaxed);
        }
        Ok(())
    })?;
    WAKE.signal(());
    Ok(())
}

/// Hands a save to core 0: `bytes` become the value of `key` at the end
/// of a pass. One request at a time: `Busy` while the slot is full.
/// Nobody hears the result (the `storage-test` save); [`save`] waits for
/// it.
#[cfg_attr(not(feature = "storage-test"), allow(dead_code, reason = "only the storage test uses it"))]
pub fn request_save(key: Key, bytes: &[u8]) -> Result<(), Busy> {
    queue(Op::Save, key, bytes, false)
}

/// Queues an awaited request, waiting while the slot is full, and waits
/// for its result. One awaited client at a time: core 1's config
/// service.
async fn awaited(op: Op, key: Key, bytes: &[u8], out: &mut [u8]) -> Result<Option<usize>, pad_store::Error> {
    while queue(op, key, bytes, true).is_err() {
        Timer::after_millis(1).await;
    }
    DONE.wait().await;
    SLOT.lock(|s| {
        let mut s = s.borrow_mut();
        s.pending = false;
        let r = s.result;
        if let Ok(Some(n)) = r {
            let dst = out.get_mut(..n).ok_or(pad_store::Error::BufferTooSmall(n))?;
            dst.copy_from_slice(&s.bytes[..n]);
        }
        r
    })
}

/// Saves `bytes` as the value of `key` (on core 0, at the end of a pass)
/// and waits for the result.
pub async fn save(key: Key, bytes: &[u8]) -> Result<(), pad_store::Error> {
    awaited(Op::Save, key, bytes, &mut []).await.map(|_| ())
}

/// Reads the value of `key` into `out` (on core 0, at the end of a
/// pass). `Ok(None)`: no value.
pub async fn load(key: Key, out: &mut [u8]) -> Result<Option<usize>, pad_store::Error> {
    awaited(Op::Load, key, &[], out).await
}

/// Removes the value of `key` (on core 0, at the end of a pass) and
/// waits for the result.
pub async fn remove(key: Key) -> Result<(), pad_store::Error> {
    awaited(Op::Remove, key, &[], &mut []).await.map(|_| ())
}

/// Erases the whole region, the image region and the variants area (64
/// sector erases, each one flash step) and waits for the result.
pub async fn format() -> Result<(), pad_store::Error> {
    awaited(Op::Format, 0, &[], &mut []).await.map(|_| ())
}

/// Writes the image buffer that `images::write` filled to `slot`'s
/// sector of the image region, and waits for the result.
pub async fn write_images(slot: usize) -> Result<(), pad_store::Error> {
    awaited(Op::ImageWrite, image_key(slot), &[], &mut []).await.map(|_| ())
}

/// Erases `slot`'s sector of the image region and waits for the result.
pub async fn clear_images(slot: usize) -> Result<(), pad_store::Error> {
    awaited(Op::ImageClear, image_key(slot), &[], &mut []).await.map(|_| ())
}

/// Programs the first `used` bytes of the sealed capture log to its
/// flash area and waits for the result (core 1, `capture::run`).
pub async fn write_capture(used: usize) -> Result<(), pad_store::Error> {
    // The log is at most capture::LOG_LEN (32 KB): it fits.
    let key = Key::try_from(used).unwrap_or(Key::MAX);
    awaited(Op::CaptureWrite, key, &[], &mut []).await.map(|_| ())
}

/// Erases the capture log's flash area and waits for the result.
pub async fn clear_capture() -> Result<(), pad_store::Error> {
    awaited(Op::CaptureErase, 0, &[], &mut []).await.map(|_| ())
}

/// Writes the capture's arm marker and waits for the result.
pub async fn arm_capture() -> Result<(), pad_store::Error> {
    awaited(Op::CaptureArm, 0, &[], &mut []).await.map(|_| ())
}

/// Reads the variant `id` into `out` (on core 0, at the end of a pass).
/// `Ok(None)`: no such variant.
#[expect(dead_code, reason = "the channel uses it from the next change on")]
pub async fn load_variant(id: u8, out: &mut [u8]) -> Result<Option<usize>, pad_store::Error> {
    awaited(Op::VariantLoad, Key::from(id), &[], out).await
}

/// Saves `bytes` as the variant `id` and waits for the result.
#[expect(dead_code, reason = "the channel uses it from the next change on")]
pub async fn save_variant(id: u8, bytes: &[u8]) -> Result<(), pad_store::Error> {
    awaited(Op::VariantSave, Key::from(id), bytes, &mut []).await.map(|_| ())
}

/// Removes the variant `id` and waits for the result.
#[expect(dead_code, reason = "the channel uses it from the next change on")]
pub async fn remove_variant(id: u8) -> Result<(), pad_store::Error> {
    awaited(Op::VariantRemove, Key::from(id), &[], &mut []).await.map(|_| ())
}

/// The variants that the area holds: the length of each ID's bytes (0:
/// none). Core 0 writes it after each request; any core reads it.
struct VariantIndex {
    /// The area is open and its store knows every key.
    known: bool,
    lens: [u16; 256],
    usage: Option<pad_store::Usage>,
}

static VARIANTS: Mutex<CriticalSectionRawMutex, RefCell<VariantIndex>> =
    Mutex::new(RefCell::new(VariantIndex { known: false, lens: [0; 256], usage: None }));

/// The length of the variant `id` (`Some(0)`: none). `None` before the
/// area is open, or when its store does not know every key. No flash
/// read.
#[expect(dead_code, reason = "the channel uses it from the next change on")]
pub fn variant_len(id: u8) -> Option<u16> {
    VARIANTS.lock(|v| {
        let v = v.borrow();
        v.known.then(|| v.lens[usize::from(id)])
    })
}

/// The variants area's use (`pad_store::Store::usage`). No flash read.
#[expect(dead_code, reason = "the channel uses it from the next change on")]
pub fn variant_usage() -> Option<pad_store::Usage> {
    VARIANTS.lock(|v| v.borrow().usage)
}

/// Publishes the variants store's keys and use.
fn publish_variants(store: Option<&VariantStore<StepFlash>>) {
    let keys = store.and_then(|s| s.keys().zip(s.lens()));
    let usage = store.and_then(VariantStore::usage);
    VARIANTS.lock(|v| {
        let mut v = v.borrow_mut();
        v.lens = [0; 256];
        v.known = keys.is_some();
        v.usage = usage;
        for (&k, &n) in keys.into_iter().flat_map(|(k, n)| k.iter().zip(n)) {
            if let Some(l) = v.lens.get_mut(usize::from(k)) {
                *l = n;
            }
        }
    });
}

/// Opens the variants area (at the start of [`run`]): `None` after an
/// error of the driver (a bug). Its requests then fail. The store (about
/// 4 KB) is made in a static and mounted there: an async open would move
/// it through the task's frame (the stack-frames check).
async fn open_variants() -> Option<&'static mut VariantStore<StepFlash>> {
    static STORE: static_cell::StaticCell<VariantStore<StepFlash>> = static_cell::StaticCell::new();
    let start = Instant::now();
    let store = match VariantStore::new_area(StepFlash(()), VARIANT_REGION, pad_store::VARIANTS) {
        // `run` is spawned once, so the cell is free.
        Ok(s) => STORE.try_init(s)?,
        Err(e) => {
            warn!("variants: open: {}", e);
            return None;
        }
    };
    match store.mount().await {
        Ok(opened) => {
            info!(
                "variants: {} in {} ms, {} keys",
                opened,
                start.elapsed().as_millis(),
                store.keys().map(<[Key]>::len)
            );
            Some(store)
        }
        Err(e) => {
            warn!("variants: open: {}", e);
            None
        }
    }
}

/// The slot in the request's key (not a storage key).
fn image_key(slot: usize) -> Key {
    // `images` checks the slot against image_sector::SLOTS (16) first.
    Key::try_from(slot).unwrap_or(Key::MAX)
}

/// An image flash step's error, as the store's.
fn image_result(r: Result<(), Error>) -> Result<Option<usize>, pad_store::Error> {
    r.map(|()| None).map_err(|_| pad_store::Error::Flash)
}

/// The flash's unique ID (the channel's `Hello.board_uid`), read at
/// [`open`].
pub fn unique_id() -> [u8; 8] {
    UID.lock(core::cell::Cell::get)
}

static UID: Mutex<CriticalSectionRawMutex, core::cell::Cell<[u8; 8]>> = Mutex::new(core::cell::Cell::new([0; 8]));

/// A save, a removal or a format is waiting or running.
#[cfg_attr(not(feature = "storage-test"), allow(dead_code, reason = "only the storage test uses it"))]
pub fn busy() -> bool {
    BUSY.load(Ordering::Relaxed)
}

/// Opens the store. The first boot over another firmware formats the
/// region: 16 sector erases, under a second. On our map the open reads
/// the map to find the stored keys (`pad_store::Store::open`): plain XIP
/// reads, before the input task runs.
pub async fn open(flash: Peri<'static, FLASH>) -> Store<StepFlash> {
    // SAFETY: see `Shared`: the boot, on core 0, before any handle.
    unsafe { *DRIVER.0.get() = Some(Flash::new_blocking(flash)) };
    // The RP2350's flash driver has no unique-ID read: zeros there.
    #[cfg(not(feature = "rp235x"))]
    {
        let mut uid = [0u8; 8];
        if with_driver(|d| d.blocking_unique_id(&mut uid)).is_ok() {
            UID.lock(|u| u.set(uid));
        }
    }
    let flash = StepFlash(());
    let start = Instant::now();
    let (store, opened) = match Store::open(flash, REGION).await {
        Ok(s) => s,
        // Only a driver error can fail an open (a call from core 1, a
        // range outside the flash): a bug.
        Err(e) => defmt::panic!("storage open: {}", e),
    };
    // The keys: their count, or none when the store does not know them
    // all (then each load of a missing key scans the map).
    info!("storage: {} in {} ms, {} keys", opened, start.elapsed().as_millis(), store.keys().map(<[Key]>::len));
    store
}

/// The settings map's use after the last request (2026-11-10,
/// `pad_store::Store::usage`): core 0 writes it after each request, any
/// core reads it. `None` before the open, or when the store does not
/// know every key.
static USAGE: Mutex<CriticalSectionRawMutex, core::cell::Cell<Option<pad_store::Usage>>> =
    Mutex::new(core::cell::Cell::new(None));

/// The settings map's use (see [`USAGE`]). No flash read.
pub fn usage() -> Option<pad_store::Usage> {
    USAGE.lock(core::cell::Cell::get)
}

/// Core 0: does the requests that [`request_save`], [`save`] and
/// [`load`] hand over.
#[embassy_executor::task]
pub async fn run(mut store: Store<StepFlash>) {
    #[cfg(feature = "storage-test")]
    test::read_back(&mut store).await;
    USAGE.lock(|u| u.set(store.usage()));
    let mut variants = open_variants().await;
    publish_variants(variants.as_deref());
    let mut bytes = [0u8; MAX_VALUE];
    loop {
        WAKE.wait().await;
        let Some((op, key, len)) = SLOT.lock(|s| {
            let s = s.borrow();
            s.pending.then(|| {
                bytes[..s.len].copy_from_slice(&s.bytes[..s.len]);
                (s.op, s.key, s.len)
            })
        }) else {
            continue;
        };
        let r = match op {
            Op::Load => store.load(key, &mut bytes).await,
            Op::Remove => store.remove(key).await.map(|()| None),
            Op::Format => {
                // Every region, also when one fails.
                let settings = store.format().await;
                let images = images::run_erase_all(store.flash()).await;
                let vars = match variants.as_mut() {
                    Some(v) => v.format().await,
                    None => Err(pad_store::Error::Flash),
                };
                settings.and(image_result(images).map(|_| ())).and(vars).map(|()| None)
            }
            Op::VariantLoad => match variants.as_mut() {
                Some(v) => v.load(key, &mut bytes).await,
                None => Err(pad_store::Error::Flash),
            },
            Op::VariantSave => match variants.as_mut() {
                Some(v) => v.store(key, &bytes[..len]).await.map(|()| None),
                None => Err(pad_store::Error::Flash),
            },
            Op::VariantRemove => match variants.as_mut() {
                Some(v) => v.remove(key).await.map(|()| None),
                None => Err(pad_store::Error::Flash),
            },
            Op::ImageWrite => image_result(images::run_write(store.flash(), usize::from(key)).await),
            Op::ImageClear => image_result(images::run_clear(store.flash(), usize::from(key)).await),
            Op::CaptureWrite => image_result(capture::run_write(store.flash(), usize::from(key)).await),
            Op::CaptureErase => image_result(capture::run_erase(store.flash()).await),
            Op::CaptureArm => image_result(capture::run_arm(store.flash()).await),
            Op::Save => {
                let start = Instant::now();
                let r = store.store(key, &bytes[..len]).await;
                #[cfg(feature = "storage-test")]
                if key == TEST_KEY {
                    test::read_back(&mut store).await;
                }
                let ms = start.elapsed().as_millis() as u32;
                #[cfg(feature = "storage-test")]
                test::LAST_SAVE_MS.store(ms, Ordering::Relaxed);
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
                r.map(|()| None)
            }
        };
        // Before the waiter wakes: a save's waiter reads the new use.
        USAGE.lock(|u| u.set(store.usage()));
        if matches!(op, Op::Format | Op::VariantSave | Op::VariantRemove) {
            publish_variants(variants.as_deref());
        }
        SLOT.lock(|s| {
            let mut s = s.borrow_mut();
            s.result = r;
            if let Ok(Some(n)) = r {
                s.bytes[..n].copy_from_slice(&bytes[..n]);
            }
            if s.awaited {
                // The waiter frees the slot when it has the result.
                DONE.signal(());
            } else {
                s.pending = false;
            }
            if op != Op::Load {
                BUSY.store(false, Ordering::Relaxed);
            }
        });
    }
}

#[cfg(feature = "storage-test")]
pub use test::{LAST_SAVE_MS, TEST_READBACK};

#[cfg(feature = "storage-test")]
mod test {
    use super::{StepFlash, TEST_KEY};
    use core::sync::atomic::Ordering;
    use defmt::warn;
    use pad_store::Store;
    use portable_atomic::AtomicU32;

    /// The counter as read back from the flash after the last save (or at
    /// boot); `u32::MAX`: none yet, or an error.
    pub static TEST_READBACK: AtomicU32 = AtomicU32::new(u32::MAX);
    /// The last save, start to read-back, in ms.
    pub static LAST_SAVE_MS: AtomicU32 = AtomicU32::new(0);

    pub async fn read_back(store: &mut Store<StepFlash>) {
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
}
