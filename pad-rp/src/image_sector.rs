//! The image region's sector format and its write steps. The region
//! keeps the game screen's images of each profile slot, in 64 KB of
//! flash below the settings storage (configuration §7.2.1, decisions
//! 2026-11-06, "The game screen is approved: option F").
//!
//! Each of the 16 profile slots has one 4 KB sector with three opaque
//! parts: the labels, the screen part (the icons and the zen logo) and
//! the splash. This module does not read the parts: step 3 (the wire
//! sections) and step 4 (the game screen) give them their meaning.
//!
//! The sector, little-endian. Each part has a fixed place, so a read is
//! a slice of the memory-mapped flash at a known offset:
//!
//! | Bytes | Field |
//! |---|---|
//! | 0–3 | magic `"PIMG"` |
//! | 4 | version (1) |
//! | 5 | 0 |
//! | 6–7 | the labels' length, at most [`MAX_LABELS`] |
//! | 8–9 | the screen part's length, at most [`MAX_SCREEN`] |
//! | 10–11 | the splash's length: 0 (none) or [`SPLASH_LEN`] |
//! | 12–15 | CRC-32 of bytes 0–11 and the three parts at their lengths |
//! | 16– | the labels ([`LABELS_AT`]), the screen part ([`SCREEN_AT`]), the splash ([`SPLASH_AT`]) |
//!
//! A sector with a bad magic, version, length or CRC has no images: the
//! erased flash (0xFF), the GP2040-CE leftovers in this area, and a write
//! that a power cut stopped. A clear (and an empty write) only erases.
//!
//! **The write** ([`write_slot`]): one sector erase, then one program for
//! each 256-byte flash page that holds data, page 0 (the header) last.
//! A power cut before the last program leaves the magic erased; a cut in
//! it leaves a header that fails its CRC. No generation counter: one slot
//! has one sector, and the old images are gone at the erase.
//!
//! **The factory reset** ([`erase_all`]): 16 sector erases.
//!
//! Pure: no hardware types. The flash is any `embedded-storage-async`
//! NOR flash; the firmware gives its one-step-per-call flash
//! (`storage::StepFlash`), so the input loop runs between two steps. The
//! host tests include this file. `images.rs` is the firmware's side: the
//! requests, the reads from the memory-mapped flash, the valid bits.

use core::ops::Range;

use embedded_storage_async::nor_flash::NorFlash;
use padii_config::crc::Crc32;

/// The profile slots: one sector each.
pub const SLOTS: usize = padii_config::MAX_PROFILES;
/// The erase unit, as the settings storage's.
pub const SECTOR: u32 = padii_store::SECTOR;
/// The region: one sector for each slot, 64 KB.
#[allow(clippy::cast_possible_truncation, reason = "SLOTS is 16")]
pub const REGION_LEN: u32 = SLOTS as u32 * SECTOR;

/// The region of a flash of `flash_size` bytes, as offsets from the
/// flash start: the 64 KB right below the settings storage.
pub const fn region(flash_size: u32) -> Range<u32> {
    let end = padii_store::region(flash_size).start;
    end - REGION_LEN..end
}

/// The region on the RP2040 boards: `0x1E0000..0x1F0000`, at XIP
/// `0x101E0000..0x101F0000`.
pub const RP2040_REGION: Range<u32> = region(padii_store::RP2040_FLASH_SIZE);
const _: () = assert!(RP2040_REGION.start == 0x1E_0000 && RP2040_REGION.end == 0x1F_0000);
const _: () = assert!(SLOTS == 16 && REGION_LEN == 0x1_0000);

/// The header.
pub const HEADER_LEN: usize = 16;
/// The labels: at most 28 actions, each a short label (4 characters)
/// and a long one (16), with their lengths and a count. The labels'
/// format is step 3's (the wire sections).
pub const MAX_LABELS: usize = 1024;
/// The screen part: the 10 × 10 icon (20 bytes: 10 columns of 2 pages),
/// the 8 × 8 icon (8 bytes) and the 64 × 32 zen logo (256 bytes: 64
/// columns of 4 pages), in the SSD1306 page layout. 284 bytes; 320 keeps
/// 36 bytes for a format byte and flags of step 3.
pub const MAX_SCREEN: usize = 320;
/// The splash: 128 × 64, one bit a pixel, raw. All or nothing.
pub const SPLASH_LEN: usize = 1024;

// The wire sections (step 3) fill the parts: their limits are these.
const _: () = assert!(MAX_LABELS == padii_config::images::MAX_LABELS_LEN);
const _: () = assert!(MAX_SCREEN == padii_config::images::MAX_SCREEN_LEN);
const _: () = assert!(SPLASH_LEN == padii_config::images::SPLASH_LEN);

/// The place of each part in the sector.
pub const LABELS_AT: usize = HEADER_LEN;
pub const SCREEN_AT: usize = LABELS_AT + MAX_LABELS;
pub const SPLASH_AT: usize = SCREEN_AT + MAX_SCREEN;
/// The bytes of the sector in use, at the largest parts: 2384.
pub const USED_LEN: usize = SPLASH_AT + SPLASH_LEN;

/// The flash program unit: one program step writes one page.
pub const PAGE: usize = 256;
/// The pages that can hold data: 10.
pub const PAGES: usize = USED_LEN.div_ceil(PAGE);

const _: () = assert!(USED_LEN <= SECTOR as usize);
const _: () = assert!(LABELS_AT.is_multiple_of(4) && SCREEN_AT.is_multiple_of(4) && SPLASH_AT.is_multiple_of(4));

const MAGIC: [u8; 4] = *b"PIMG";
/// The sector layout's version. A new layout bumps it, and the old
/// sectors read as "no images".
pub const VERSION: u8 = 1;
const CRC_AT: usize = 12;

/// The parts of one slot's images.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Parts<'a> {
    pub labels: &'a [u8],
    pub screen: &'a [u8],
    /// Exactly [`SPLASH_LEN`] bytes, or none.
    pub splash: Option<&'a [u8]>,
}

/// A part longer than its room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TooLong {
    Labels,
    Screen,
    /// The splash is not [`SPLASH_LEN`] bytes.
    Splash,
}

impl<'a> Parts<'a> {
    /// No part has bytes: the write is a clear.
    pub fn is_empty(&self) -> bool {
        self.labels.is_empty() && self.screen.is_empty() && self.splash.is_none()
    }

    fn splash_bytes(&self) -> &'a [u8] {
        self.splash.unwrap_or(&[])
    }

    /// The sector's header for these parts, with its CRC.
    pub fn header(&self) -> Result<[u8; HEADER_LEN], TooLong> {
        let labels =
            u16::try_from(self.labels.len()).ok().filter(|&n| n as usize <= MAX_LABELS).ok_or(TooLong::Labels)?;
        let screen =
            u16::try_from(self.screen.len()).ok().filter(|&n| n as usize <= MAX_SCREEN).ok_or(TooLong::Screen)?;
        let splash = match self.splash {
            None => 0,
            Some(s) if s.len() == SPLASH_LEN => SPLASH_LEN as u16,
            Some(_) => return Err(TooLong::Splash),
        };
        let mut h = [0u8; HEADER_LEN];
        h[0..4].copy_from_slice(&MAGIC);
        h[4] = VERSION;
        h[6..8].copy_from_slice(&labels.to_le_bytes());
        h[8..10].copy_from_slice(&screen.to_le_bytes());
        h[10..12].copy_from_slice(&splash.to_le_bytes());
        let crc = crc(&h, self.labels, self.screen, self.splash_bytes());
        h[CRC_AT..].copy_from_slice(&crc.to_le_bytes());
        Ok(h)
    }

    /// Bytes `at..at + out.len()` of the sector: `header` and the parts at
    /// their places, 0xFF (erased) in the room after each part.
    pub fn fill(&self, header: &[u8; HEADER_LEN], at: usize, out: &mut [u8]) {
        out.fill(0xFF);
        let places: [(usize, &[u8]); 4] =
            [(0, header), (LABELS_AT, self.labels), (SCREEN_AT, self.screen), (SPLASH_AT, self.splash_bytes())];
        let end = at + out.len();
        for (start, bytes) in places {
            let from = start.max(at);
            let to = (start + bytes.len()).min(end);
            if from < to {
                out[from - at..to - at].copy_from_slice(&bytes[from - start..to - start]);
            }
        }
    }
}

fn crc(header: &[u8; HEADER_LEN], labels: &[u8], screen: &[u8], splash: &[u8]) -> u32 {
    let mut c = Crc32::new();
    c.update(&header[..CRC_AT]);
    c.update(labels);
    c.update(screen);
    c.update(splash);
    c.finish()
}

/// The lengths of a header with a good magic, version and lengths (its
/// CRC not checked yet).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub labels: usize,
    pub screen: usize,
    pub splash: bool,
    pub crc: u32,
}

impl Header {
    /// `None` for a sector with no images: a bad magic (the erased flash
    /// too), version or length.
    pub fn decode(h: &[u8]) -> Option<Self> {
        let h: &[u8; HEADER_LEN] = h.get(..HEADER_LEN)?.try_into().ok()?;
        if h[0..4] != MAGIC || h[4] != VERSION || h[5] != 0 {
            return None;
        }
        let len = |i: usize| u16::from_le_bytes([h[i], h[i + 1]]) as usize;
        let (labels, screen, splash) = (len(6), len(8), len(10));
        if labels > MAX_LABELS || screen > MAX_SCREEN || (splash != 0 && splash != SPLASH_LEN) {
            return None;
        }
        let crc = u32::from_le_bytes([h[CRC_AT], h[CRC_AT + 1], h[CRC_AT + 2], h[CRC_AT + 3]]);
        Some(Self { labels, screen, splash: splash != 0, crc })
    }

    /// The parts of `sector` (one slot's sector, or at least its first
    /// [`USED_LEN`] bytes) that this header names.
    pub fn parts<'a>(&self, sector: &'a [u8]) -> Option<Parts<'a>> {
        Some(Parts {
            labels: sector.get(LABELS_AT..LABELS_AT + self.labels)?,
            screen: sector.get(SCREEN_AT..SCREEN_AT + self.screen)?,
            splash: if self.splash { Some(sector.get(SPLASH_AT..SPLASH_AT + SPLASH_LEN)?) } else { None },
        })
    }

    /// The ranges of the sector that the CRC covers, after the header's
    /// first 12 bytes. A caller can hash them in steps
    /// ([`Header::crc_start`], then each range).
    pub fn ranges(&self) -> [Range<usize>; 3] {
        [
            LABELS_AT..LABELS_AT + self.labels,
            SCREEN_AT..SCREEN_AT + self.screen,
            SPLASH_AT..SPLASH_AT + if self.splash { SPLASH_LEN } else { 0 },
        ]
    }

    /// The CRC after the header's own bytes: go on with [`Header::ranges`].
    pub fn crc_start(sector: &[u8]) -> Crc32 {
        let mut c = Crc32::new();
        c.update(&sector[..CRC_AT]);
        c
    }
}

/// The parts of a sector with good images: magic, version, lengths and
/// CRC. `None`: the slot has no images. `sector` holds at least the
/// first [`USED_LEN`] bytes of the slot's sector.
pub fn check(sector: &[u8]) -> Option<Parts<'_>> {
    let h = Header::decode(sector)?;
    let parts = h.parts(sector)?;
    let mut c = Header::crc_start(sector);
    for r in h.ranges() {
        c.update(&sector[r]);
    }
    (c.finish() == h.crc).then_some(parts)
}

/// The offset of `slot`'s sector in a region that starts at `region`.
pub const fn sector_of(region: u32, slot: usize) -> u32 {
    // `slot` is below SLOTS (16): it fits.
    #[allow(clippy::cast_possible_truncation, reason = "slot < SLOTS = 16")]
    let slot = slot as u32;
    region + slot * SECTOR
}

/// Writes one slot's sector at `sector` (its flash offset): one erase,
/// then a program of each page that holds data (`page(i, out)` gives page
/// `i` of the sector), page 0 last. A page of 0xFF only is not
/// programmed. A power cut at any step leaves a sector that [`check`]
/// refuses, or the new images.
pub async fn write_slot<F: NorFlash>(
    flash: &mut F,
    sector: u32,
    mut page: impl FnMut(usize, &mut [u8; PAGE]),
) -> Result<(), F::Error> {
    flash.erase(sector, sector + SECTOR).await?;
    let mut buf = [0u8; PAGE];
    for i in (1..PAGES).chain(core::iter::once(0)) {
        page(i, &mut buf);
        if buf.iter().all(|&b| b == 0xFF) {
            continue;
        }
        // `i` < PAGES (10): it fits.
        #[allow(clippy::cast_possible_truncation, reason = "i < PAGES = 10")]
        let at = sector + (i * PAGE) as u32;
        flash.write(at, &buf).await?;
    }
    Ok(())
}

/// Clears one slot: one sector erase.
pub async fn clear_slot<F: NorFlash>(flash: &mut F, sector: u32) -> Result<(), F::Error> {
    flash.erase(sector, sector + SECTOR).await
}

/// Erases the whole region (the factory reset): one sector at a time.
pub async fn erase_all<F: NorFlash>(flash: &mut F, region: Range<u32>) -> Result<(), F::Error> {
    let mut at = region.start;
    while at < region.end {
        flash.erase(at, at + SECTOR).await?;
        at += SECTOR;
    }
    Ok(())
}
