//! The image region on the flash (configuration §7.2.1): the game
//! screen's images of each profile slot. `image_sector.rs` has the
//! sector format and the write steps; this module has the firmware's
//! side of them.
//!
//! The API for the wire sections (step 3: `link.rs`, the channel's
//! storage) and the game screen (step 4):
//!
//! - [`read`]`(slot)`: the slot's images, as slices of the memory-mapped
//!   flash (XIP), with no copy. Any core, no await. `None`: no images.
//! - [`write`]`(slot, parts).await` and [`clear`]`(slot).await`: core 1
//!   (the config service). The parts go to a static buffer, then core 0's
//!   storage task erases the slot's sector and programs it, one flash
//!   step at a time (`storage.rs`). The parts may be slices that
//!   [`read`] gave, of this slot too: they are copied before the erase.
//! - [`generation`]: goes up before and after each change of a sector.
//!   The screen redraws when it moves.
//!
//! **The valid bits.** The CRC of each slot is checked once: at boot
//! ([`scan`], before the input task runs) and by core 0 after each write
//! ([`run_write`]). [`read`] only reads a bit. Core 0 clears a slot's bit
//! and moves [`generation`] before the erase; so the flash under a
//! [`SlotImages`] stays the same while [`SlotImages::is_current`] is true.
//! Core 1 stops during each flash step (`storage.rs`), but a draw can see
//! a sector change between two steps: check `is_current` after the draw,
//! and draw again when it is false. Do not keep a [`SlotImages`] across
//! an await.
//!
//! **The factory reset** (`storage::format`) also erases the region:
//! [`run_erase_all`], 16 sector erases, one step each.

use core::cell::RefCell;
use core::ops::Range;
use core::sync::atomic::Ordering;
use defmt::{info, warn};
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use portable_atomic::{AtomicBool, AtomicU16, AtomicU32};

use crate::image_sector::{self, PAGE, PAGES, Parts, SLOTS, TooLong, USED_LEN};
use crate::storage::{self, StepFlash};

/// The region, as offsets from the flash start.
pub const REGION: Range<u32> = image_sector::region(storage::FLASH_SIZE as u32);

const XIP_BASE: u32 = 0x1000_0000;

// The IMAGES region of the memory layout (build.rs reads it).
include!(concat!(env!("OUT_DIR"), "/images_region.rs"));

const _: () = assert!(
    LINKER_IMAGES.0 == XIP_BASE + REGION.start && LINKER_IMAGES.1 == REGION.end - REGION.start,
    "memory-*.x IMAGES is not image_sector::region of FLASH_SIZE"
);
#[cfg(not(feature = "rp235x"))]
const _: () = assert!(REGION.start == image_sector::RP2040_REGION.start);
const _: () = assert!(REGION.end == storage::REGION.start);

/// Bit `n`: slot `n` has good images (magic, version, lengths, CRC).
static VALID: AtomicU16 = AtomicU16::new(0);
static GENERATION: AtomicU32 = AtomicU32::new(0);
/// One writer at a time fills [`BUF`]: taken by [`write`] until its
/// result is back.
static WRITER: AtomicBool = AtomicBool::new(false);
/// The sector's first [`PAGES`] pages, as [`write`] fills them for core
/// 0. Core 1 fills it and core 0 reads it one page at a time, each in a
/// short lock (a copy of 256 bytes), never in one long lock.
static BUF: Mutex<CriticalSectionRawMutex, RefCell<[u8; PAGES * PAGE]>> = Mutex::new(RefCell::new([0; PAGES * PAGE]));

/// Why a write or a clear failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The slot is not below [`SLOTS`].
    Slot,
    /// A part is longer than its room (nothing written).
    TooLong(TooLong),
    /// Another write is running (nothing written).
    Busy,
    /// The flash driver failed. The slot has no images now.
    Flash,
}

/// One slot's images, in the memory-mapped flash.
#[derive(Clone, Copy)]
pub struct SlotImages {
    parts: Parts<'static>,
    generation: u32,
}

impl SlotImages {
    /// The labels (at most `image_sector::MAX_LABELS` bytes; may be empty).
    pub fn labels(&self) -> &'static [u8] {
        self.parts.labels
    }
    /// The icons and the zen logo (at most `image_sector::MAX_SCREEN`
    /// bytes; may be empty).
    pub fn screen(&self) -> &'static [u8] {
        self.parts.screen
    }
    /// The splash: `image_sector::SPLASH_LEN` bytes, or none.
    pub fn splash(&self) -> Option<&'static [u8]> {
        self.parts.splash
    }
    /// All three parts.
    pub fn parts(&self) -> Parts<'static> {
        self.parts
    }
    /// No sector changed since [`read`]: the slices hold what they held.
    pub fn is_current(&self) -> bool {
        GENERATION.load(Ordering::Acquire) == self.generation
    }
}

/// The count of sector changes: one up before an erase, one up after the
/// write (see the module docs).
pub fn generation() -> u32 {
    GENERATION.load(Ordering::Acquire)
}

/// The first [`USED_LEN`] bytes of `slot`'s sector, memory-mapped.
fn sector(slot: usize) -> &'static [u8] {
    let at = XIP_BASE + image_sector::sector_of(REGION.start, slot);
    // SAFETY: the address is inside the IMAGES region of the memory
    // layout (the checks above), which the XIP maps read-only for the
    // whole run. Nothing links there. Core 0's flash steps change the
    // bytes: the valid bits and the generation tell a reader (module
    // docs), and no reader holds the slice across a step.
    unsafe { core::slice::from_raw_parts(at as *const u8, USED_LEN) }
}

/// `slot`'s images, or `None` (no images, a slot out of range, or a
/// write in progress). Any core, no flash step.
pub fn read(slot: usize) -> Option<SlotImages> {
    if slot >= SLOTS {
        return None;
    }
    let generation = GENERATION.load(Ordering::Acquire);
    if VALID.load(Ordering::Acquire) & (1 << slot) == 0 {
        return None;
    }
    // The bit says the CRC was good: decode only the header again.
    let s = sector(slot);
    let parts = image_sector::Header::decode(s)?.parts(s)?;
    Some(SlotImages { parts, generation })
}

/// Core 0, at boot before the input task: checks each slot's CRC and sets
/// its valid bit. Plain XIP reads; at most 16 × 2.4 KB of CRC (about
/// 5 ms on the RP2040), less with empty slots (a bad magic stops at once).
pub fn scan() {
    let mut valid = 0u16;
    for slot in 0..SLOTS {
        if image_sector::check(sector(slot)).is_some() {
            valid |= 1 << slot;
        }
    }
    VALID.store(valid, Ordering::Release);
    info!("images: valid slots {:#06x}", valid);
}

/// The region's use (the Stats page's `Images` row, 2026-11-13): the
/// bytes of each slot with good images (its header and its parts), and
/// the region's length. Any core, no flash step: a header decode of each
/// good slot (`read`).
pub fn usage() -> (u32, u32) {
    let used: usize = (0..SLOTS)
        .filter_map(read)
        .map(|s| {
            let p = s.parts();
            image_sector::HEADER_LEN + p.labels.len() + p.screen.len() + p.splash.map_or(0, <[u8]>::len)
        })
        .sum();
    // At most 16 slots of 2.4 KB.
    (used as u32, REGION.end - REGION.start)
}

/// Writes `parts` as `slot`'s images and waits until they are on the
/// flash (core 1). Empty parts clear the slot. The input loop runs
/// between the flash steps: one erase (about 45 ms) and up to 10 page
/// programs.
pub async fn write(slot: usize, parts: Parts<'_>) -> Result<(), Error> {
    if slot >= SLOTS {
        return Err(Error::Slot);
    }
    if parts.is_empty() {
        return clear(slot).await;
    }
    // The CRC over up to 2.4 KB: out of any lock.
    let header = parts.header().map_err(Error::TooLong)?;
    if WRITER.swap(true, Ordering::AcqRel) {
        return Err(Error::Busy);
    }
    for page in 0..PAGES {
        let at = page * PAGE;
        BUF.lock(|b| parts.fill(&header, at, &mut b.borrow_mut()[at..at + PAGE]));
    }
    let r = storage::write_images(slot).await;
    WRITER.store(false, Ordering::Release);
    r.map_err(|_| Error::Flash)
}

/// Clears `slot`'s images (core 1): one sector erase.
pub async fn clear(slot: usize) -> Result<(), Error> {
    if slot >= SLOTS {
        return Err(Error::Slot);
    }
    storage::clear_images(slot).await.map_err(|_| Error::Flash)
}

/// Core 0, before a sector changes: the slot reads as "no images", and
/// every [`SlotImages`] is not current.
fn invalidate(slot: usize) {
    VALID.fetch_and(!(1 << slot), Ordering::AcqRel);
    GENERATION.fetch_add(1, Ordering::AcqRel);
}

/// Core 0, after a sector changed: checks its CRC in steps of one page
/// (with a yield after each, so a pass of the input loop is not held up)
/// and sets its valid bit.
async fn verify(slot: usize) -> bool {
    let s = sector(slot);
    let good = match image_sector::Header::decode(s) {
        None => false,
        Some(h) => {
            let mut c = image_sector::Header::crc_start(s);
            for r in h.ranges() {
                for chunk in s[r].chunks(PAGE) {
                    c.update(chunk);
                    embassy_futures::yield_now().await;
                }
            }
            c.finish() == h.crc
        }
    };
    if good {
        VALID.fetch_or(1 << slot, Ordering::AcqRel);
    }
    GENERATION.fetch_add(1, Ordering::AcqRel);
    good
}

/// Core 0 (the storage task): writes [`BUF`] to `slot`'s sector.
pub async fn run_write(flash: &mut StepFlash, slot: usize) -> Result<(), embassy_rp::flash::Error> {
    invalidate(slot);
    let at = image_sector::sector_of(REGION.start, slot);
    let r = image_sector::write_slot(flash, at, |page, out| {
        BUF.lock(|b| out.copy_from_slice(&b.borrow()[page * PAGE..(page + 1) * PAGE]));
    })
    .await;
    let good = verify(slot).await;
    match r {
        Ok(()) if good => info!("images: slot {} written", slot),
        Ok(()) => warn!("images: slot {} fails its check after the write", slot),
        Err(e) => warn!("images: write of slot {}: {}", slot, defmt::Debug2Format(&e)),
    }
    r
}

/// Core 0 (the storage task): erases `slot`'s sector.
pub async fn run_clear(flash: &mut StepFlash, slot: usize) -> Result<(), embassy_rp::flash::Error> {
    invalidate(slot);
    let r = image_sector::clear_slot(flash, image_sector::sector_of(REGION.start, slot)).await;
    GENERATION.fetch_add(1, Ordering::AcqRel);
    r
}

/// Core 0 (the storage task, the factory reset): erases the region.
pub async fn run_erase_all(flash: &mut StepFlash) -> Result<(), embassy_rp::flash::Error> {
    VALID.store(0, Ordering::Release);
    GENERATION.fetch_add(1, Ordering::AcqRel);
    let r = image_sector::erase_all(flash, REGION).await;
    GENERATION.fetch_add(1, Ordering::AcqRel);
    r
}
