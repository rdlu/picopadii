//! The settings storage: a key-value map over the last 64 KB of flash
//! (configuration §7.2, rust-stack §10.5).
//!
//! A key is a section of the config (`u16`; the schema in `pad-config`
//! names them), a value is the bytes of that section, at most
//! [`MAX_VALUE`]. The map is `sequential-storage`: each save appends a
//! record with a CRC, and a full page is collected (its live records are
//! copied forward, then it is erased). A power cut at any step leaves the
//! old value or the new one (the host tests cut at every write and erase).
//!
//! The region is one header sector and a map of 15 sectors:
//!
//! ```text
//! region.start          + 4 KB                                region.end
//! | header (16 bytes)    | map: 15 pages of 4 KB (sequential-storage) |
//! ```
//!
//! The header says "this region is our map, layout version N". It is
//! written only by [`Store::format`], last, after the map is erased; the
//! format erases it first. So a region with a good header is a map that
//! this crate formatted, and anything else (blank flash, the GP2040-CE
//! config, an older layout, a format that a power cut stopped) is
//! formatted at [`Store::open`]. After a format every [`Store::load`]
//! answers `None`, which means "use the factory default". The header
//! sector is erased only by a format, so it does not wear.
//!
//! The crate is generic over an `embedded-storage-async` NOR flash with
//! multiwrite (a written bit may be cleared again, which a record's
//! removal needs). The firmware passes the embassy-rp flash; the tests
//! pass a mock that fails at a chosen step.

#![no_std]
#![warn(clippy::unwrap_used)]

use core::ops::Range;

use embedded_storage_async::nor_flash::MultiwriteNorFlash;
use sequential_storage::cache::Cache;
use sequential_storage::cache::key_pointers::ArrayKeyPointers;
use sequential_storage::cache::page_pointers::ArrayPagePointers;
use sequential_storage::cache::page_states::ArrayPageStates;
use sequential_storage::map::{MapConfig, MapStorage};

/// A config section.
pub type Key = u16;

/// The erase unit of the RP2040 and RP2350 flash: one page of the map.
pub const SECTOR: u32 = 4096;
/// The region: the last 64 KB of the flash.
pub const REGION_LEN: u32 = 16 * SECTOR;
/// The map's pages: the region without the header sector.
pub const PAGES: usize = (REGION_LEN / SECTOR) as usize - 1;

/// The largest value of one key.
pub const MAX_VALUE: usize = 1024;

/// The header: a magic and the layout version. A new `sequential-storage`
/// major (a new flash layout) or a new meaning of the keys bumps the
/// version, and the region is formatted at the next boot.
const MAGIC: [u8; 8] = *b"picopad\x00";
/// The layout version of the header.
pub const LAYOUT_VERSION: u32 = 1;
const HEADER_LEN: usize = 16;

fn header(version: u32) -> [u8; HEADER_LEN] {
    let mut h = [0u8; HEADER_LEN];
    h[..8].copy_from_slice(&MAGIC);
    h[8..12].copy_from_slice(&version.to_le_bytes());
    h[12..].copy_from_slice(&(!version).to_le_bytes());
    h
}

/// The keys that the cache remembers the place of. More keys work, they
/// are only found by a scan.
pub const CACHED_KEYS: usize = 24;

/// The map's work buffer: the key and the largest value, with room for
/// the word alignment of any flash (`sequential-storage` pads to its
/// word, at most 32 bytes).
const BUF_LEN: usize = MAX_VALUE + core::mem::size_of::<Key>() + 32;

/// The region of a flash of `flash_size` bytes, as offsets from the
/// flash start (what the flash driver takes).
pub const fn region(flash_size: u32) -> Range<u32> {
    flash_size - REGION_LEN..flash_size
}

/// The RP2040 boards: 2 MB of flash.
pub const RP2040_FLASH_SIZE: u32 = 2 * 1024 * 1024;
/// The region on the RP2040 boards: `0x1F0000..0x200000`, at XIP
/// `0x101F0000..0x10200000`.
pub const RP2040_REGION: Range<u32> = region(RP2040_FLASH_SIZE);
/// Where GP2040-CE keeps its config on a 2 MB board (the last 32 KB,
/// `0x101F8000`). The region covers it, so an old config is formatted,
/// never read as ours (configuration §7.3).
pub const GP2040_CONFIG: Range<u32> = 0x1F_8000..0x20_0000;

const _: () = assert!(RP2040_REGION.start == 0x1F_0000 && RP2040_REGION.end == 0x20_0000);
const _: () = assert!(RP2040_REGION.start <= GP2040_CONFIG.start && GP2040_CONFIG.end <= RP2040_REGION.end);

type StoreCache = Cache<ArrayPageStates<PAGES>, ArrayPagePointers<PAGES>, ArrayKeyPointers<Key, CACHED_KEYS>, Key>;
type Map<F> = MapStorage<Key, F, StoreCache>;

fn new_cache() -> StoreCache {
    Cache::new(ArrayPageStates::new(), ArrayPagePointers::new(), ArrayKeyPointers::new())
}

/// What went wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Error {
    /// The flash driver failed (or, in the tests, the power went).
    Flash,
    /// The live records do not fit in the map, even after collection.
    /// Nothing was written.
    Full,
    /// The map is broken in a way that its repair could not fix.
    /// [`Store::format`] recovers (and loses every value).
    Corrupted,
    /// A value longer than [`MAX_VALUE`].
    TooBig,
    /// The caller's buffer is shorter than the stored value (its length).
    BufferTooSmall(usize),
    /// The region is not [`REGION_LEN`] long, or the flash does not erase
    /// in [`SECTOR`]s.
    Region,
    /// `sequential-storage` reported a bug in itself.
    Bug,
}

impl<E> From<sequential_storage::Error<E>> for Error {
    fn from(e: sequential_storage::Error<E>) -> Self {
        use sequential_storage::Error as S;
        match e {
            S::Storage { .. } => Error::Flash,
            S::FullStorage => Error::Full,
            S::Corrupted { .. } => Error::Corrupted,
            S::ItemTooBig => Error::TooBig,
            S::BufferTooSmall(n) => Error::BufferTooSmall(n),
            // BufferTooBig, SerializationError, LogicBug, and any later
            // (the error is non-exhaustive): none can happen with our
            // buffer and our byte values.
            _ => Error::Bug,
        }
    }
}

/// What [`Store::open`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Opened {
    /// Our header: the stored values are ours.
    Valid,
    /// The region was formatted: no header (blank flash, foreign data such
    /// as the GP2040-CE config, or a format that a power cut stopped).
    FormattedForeign,
    /// The region was formatted: the header of another layout version.
    FormattedOtherVersion(u32),
}

/// The map over the region.
pub struct Store<F: MultiwriteNorFlash> {
    // Always `Some`: `format` takes the map apart to give it a new cache.
    map: Option<Map<F>>,
    region: Range<u32>,
    buf: [u8; BUF_LEN],
}

impl<F: MultiwriteNorFlash> Store<F> {
    /// Opens the map in `region` (offsets in `flash`), and formats the
    /// region when its header is not ours. A flash error (the power
    /// going) is an error, never a format.
    pub async fn open(mut flash: F, region: Range<u32>) -> Result<(Self, Opened), Error> {
        if region.end.wrapping_sub(region.start) != REGION_LEN
            || !region.start.is_multiple_of(SECTOR)
            || F::ERASE_SIZE as u32 != SECTOR
        {
            return Err(Error::Region);
        }
        let mut h = [0u8; HEADER_LEN];
        flash.read(region.start, &mut h).await.map_err(|_| Error::Flash)?;
        let map = MapStorage::new(flash, map_config(&region)?, new_cache());
        let mut store = Store { map: Some(map), region, buf: [0; BUF_LEN] };
        let found = if h == header(LAYOUT_VERSION) {
            return Ok((store, Opened::Valid));
        } else {
            let version = u32::from_le_bytes([h[8], h[9], h[10], h[11]]);
            if h == header(version) { Opened::FormattedOtherVersion(version) } else { Opened::FormattedForeign }
        };
        store.format().await?;
        Ok((store, found))
    }

    /// Erases the region and writes the header: every key is gone. The
    /// header goes first and comes back last, so a power cut leaves a
    /// region without a header, which the next open formats again.
    pub async fn format(&mut self) -> Result<(), Error> {
        let region = self.region.clone();
        let (map, _) = self.parts();
        let flash = map.flash();
        // One sector per call: the firmware's flash lets the input loop
        // run between the steps.
        let mut sector = region.start;
        while sector < region.end {
            flash.erase(sector, sector + SECTOR).await.map_err(|_| Error::Flash)?;
            sector += SECTOR;
        }
        flash.write(region.start, &header(LAYOUT_VERSION)).await.map_err(|_| Error::Flash)?;
        // A new cache: the old one describes the erased map.
        let (flash, _) = self.map.take().expect("only format takes the map, and it puts it back").destroy();
        self.map = Some(MapStorage::new(flash, map_config(&region)?, new_cache()));
        Ok(())
    }

    /// Reads the value of `key` into `out`. `Ok(None)`: no value, the
    /// caller uses the factory default. After a power cut it may repair
    /// the map first, so it may write.
    pub async fn load(&mut self, key: Key, out: &mut [u8]) -> Result<Option<usize>, Error> {
        let (map, buf) = self.parts();
        let Some(v) = map.fetch_item::<&[u8]>(buf, &key).await? else {
            return Ok(None);
        };
        let dst = out.get_mut(..v.len()).ok_or(Error::BufferTooSmall(v.len()))?;
        dst.copy_from_slice(v);
        Ok(Some(v.len()))
    }

    /// Stores `bytes` as the value of `key`. A power cut leaves the old
    /// value or this one. When the open page is full, the save first
    /// collects the oldest page: its live records are copied forward and
    /// it is erased, and that may cascade over a few pages (the tests
    /// count the worst case; configuration §7.2).
    pub async fn store(&mut self, key: Key, bytes: &[u8]) -> Result<(), Error> {
        if bytes.len() > MAX_VALUE {
            return Err(Error::TooBig);
        }
        let (map, buf) = self.parts();
        map.store_item(buf, &key, &bytes).await?;
        Ok(())
    }

    /// Removes `key`: the next load answers `None`. It marks every record
    /// of the key in place (no erase), so it scans the whole map.
    pub async fn remove(&mut self, key: Key) -> Result<(), Error> {
        let (map, buf) = self.parts();
        map.remove_item(buf, &key).await?;
        Ok(())
    }

    /// The flash (the tests reach their mock's counters through it).
    pub fn flash(&mut self) -> &mut F {
        self.parts().0.flash()
    }

    /// Gives the flash back.
    pub fn into_flash(self) -> F {
        self.map.expect("only format takes the map, and it puts it back").destroy().0
    }

    fn parts(&mut self) -> (&mut Map<F>, &mut [u8]) {
        (self.map.as_mut().expect("only format takes the map, and it puts it back"), &mut self.buf)
    }
}

/// The map: the region after the header sector.
fn map_config<F: MultiwriteNorFlash>(region: &Range<u32>) -> Result<MapConfig<F>, Error> {
    MapConfig::try_new(region.start + SECTOR..region.end).map_err(|_| Error::Region)
}
