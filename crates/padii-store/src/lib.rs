//! The settings storage: a key-value map over the last 64 KB of flash
//! (configuration §7.2, rust-stack §10.5).
//!
//! A key is a section of the config (`u16`; the schema in `padii-config`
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
//! The store knows which keys have a value ([`KeySet`], built by one scan
//! of the map at [`Store::open`]): a load of a key without a value reads
//! no flash. The open then loads each stored key once, so the map's own
//! cache knows where its newest record is ([`CACHED_KEYS`]): a later load
//! of a stored key reads that record only.
//!
//! **The storage use** ([`Store::usage`], 2026-11-10) comes from the key
//! set and the length of each value: no flash read. See [`Usage`].
//!
//! **Two areas** (2026-11-11): the same map serves the variants area
//! (configuration §7.1.2), 128 KB with its own header ([`Area`]) and up
//! to 256 keys (one for each variant ID). [`Store`] takes the count of
//! pages and of keys as const parameters; the defaults are the settings
//! storage's. [`VariantStore`] is the variants area's.
//!
//! The crate is generic over an `embedded-storage-async` NOR flash with
//! multiwrite (a written bit may be cleared again, which a record's
//! removal needs). The firmware passes the embassy-rp flash; the tests
//! pass a mock that fails at a chosen step.

#![no_std]
#![warn(clippy::unwrap_used)]

mod keys;

use core::ops::Range;

use embedded_storage_async::nor_flash::MultiwriteNorFlash;
use sequential_storage::cache::Cache;
use sequential_storage::cache::key_pointers::ArrayKeyPointers;
use sequential_storage::cache::page_pointers::ArrayPagePointers;
use sequential_storage::cache::page_states::ArrayPageStates;
use sequential_storage::map::{MapConfig, MapStorage};

pub use keys::KNOWN_KEYS;
use keys::KeySet;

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

/// What the header of an area says: its magic and its layout version.
/// Two areas have two magics, so one area's header never passes as the
/// other's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Area {
    pub magic: [u8; 8],
    pub version: u32,
}

/// The settings storage.
pub const SETTINGS: Area = Area { magic: MAGIC, version: LAYOUT_VERSION };
/// The variants area (2026-11-11).
pub const VARIANTS: Area = Area { magic: *b"picovar\x00", version: 1 };

fn header(area: Area, version: u32) -> [u8; HEADER_LEN] {
    let mut h = [0u8; HEADER_LEN];
    h[..8].copy_from_slice(&area.magic);
    h[8..12].copy_from_slice(&version.to_le_bytes());
    h[12..].copy_from_slice(&(!version).to_le_bytes());
    h
}

/// The variants area's map pages: 128 KB less the header sector
/// (configuration §7.1.2).
pub const VARIANT_PAGES: usize = 31;
/// The variants area's keys: one for each variant ID (0–255).
pub const VARIANT_KEYS: usize = 256;
/// The variants area: 128 KB.
pub const VARIANT_REGION_LEN: u32 = region_len(VARIANT_PAGES);
/// The live bytes that the variants map can hold.
pub const VARIANT_CAPACITY: usize = capacity(VARIANT_PAGES);

/// The region of a map of `pages` pages: the pages and the header sector.
pub const fn region_len(pages: usize) -> u32 {
    // At most a few dozen pages.
    #[allow(clippy::cast_possible_truncation, reason = "a few dozen pages")]
    let n = (pages as u32 + 1) * SECTOR;
    n
}

/// The live bytes that a map of `pages` pages can hold: every page but
/// the one that it keeps empty for the collection.
pub const fn capacity(pages: usize) -> usize {
    (pages - 1) * PAGE_ROOM
}

/// The key that the open loads to repair the map before it scans the
/// keys ([`Store::open`]). A key no caller stores, so its load scans the
/// whole map. Storing it is not an error, only slower at the open.
pub const PROBE: Key = Key::MAX;

/// The keys that the settings cache remembers the place of: every key of
/// the config schema (66 since the macros, 2026-11-10), the storage
/// test's and the secrets'. More keys work, they are only found by a
/// scan. 8 bytes each. A store's cache holds as many keys as its key
/// set (`K`).
pub const CACHED_KEYS: usize = 80;
// The open warms the cache with every key of the set: all must fit.
const _: () = assert!(KNOWN_KEYS <= CACHED_KEYS);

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

type StoreCache<const P: usize, const K: usize> =
    Cache<ArrayPageStates<P>, ArrayPagePointers<P>, ArrayKeyPointers<Key, K>, Key>;
type Map<F, const P: usize, const K: usize> = MapStorage<Key, F, StoreCache<P, K>>;

fn new_cache<const P: usize, const K: usize>() -> StoreCache<P, K> {
    Cache::new(ArrayPageStates::new(), ArrayPagePointers::new(), ArrayKeyPointers::new())
}

/// The bytes of one record in the map besides its value:
/// `sequential-storage`'s item header (8 bytes) and the key (2 bytes),
/// on a flash that writes single bytes (the RP2040's, the RP2350's and
/// the tests' mock).
pub const RECORD_OVERHEAD: usize = 8 + core::mem::size_of::<Key>();

/// The bytes of a page that records can use: the page less its two
/// state bytes (`sequential-storage` puts one word at each end).
pub const PAGE_ROOM: usize = SECTOR as usize - 2;

/// The live bytes that the map can hold: every page but the one that
/// it keeps empty for the collection.
pub const CAPACITY: usize = capacity(PAGES);

/// The use of the settings map (configuration §7.2.2): the records of the
/// newest values, against [`CAPACITY`].
///
/// **The rule** (from `sequential-storage` 8's save): a save that does
/// not fit the open page goes on to the next page. Each next page gets
/// the newest records of the page after it (the oldest), then the save
/// tries again; after all 14 pages it fails with `Full`. So the save of
/// a record of `r` bytes fails only when every page has less than `r`
/// bytes free after its live records. The page with the fewest live
/// records has at most the average, `used / 14`. So a record fits when
/// `r <= PAGE_ROOM - ceil(used / 14)`: that is [`Usage::largest`]. It
/// can fit also above that, when the pages are not equal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Usage {
    /// The bytes of the newest record of each key: its value and
    /// [`RECORD_OVERHEAD`].
    pub used: u32,
    /// [`CAPACITY`].
    pub capacity: u32,
    /// The longest value (at most [`MAX_VALUE`]) that a save surely
    /// stores now. 0: a save may fail with `Full`.
    pub largest: u16,
}

impl Usage {
    /// The use of the settings map whose newest values have these
    /// lengths.
    pub fn of(lens: impl IntoIterator<Item = usize>) -> Self {
        Self::of_pages(PAGES, lens)
    }

    /// The use of a map of `pages` pages (the variants area's too).
    pub fn of_pages(pages: usize, lens: impl IntoIterator<Item = usize>) -> Self {
        let used: usize = lens.into_iter().map(|n| n + RECORD_OVERHEAD).sum();
        let busiest = used.div_ceil(pages - 1);
        let largest = PAGE_ROOM.saturating_sub(busiest).saturating_sub(RECORD_OVERHEAD).min(MAX_VALUE);
        Self {
            // At most 256 keys of 1034 bytes: it fits.
            used: u32::try_from(used).unwrap_or(u32::MAX),
            capacity: u32::try_from(capacity(pages)).unwrap_or(u32::MAX),
            // At most MAX_VALUE (1024).
            largest: u16::try_from(largest).unwrap_or(0),
        }
    }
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

/// The map over the region: `P` pages and at most `K` keys known (the
/// defaults: the settings storage's).
pub struct Store<F: MultiwriteNorFlash, const P: usize = PAGES, const K: usize = KNOWN_KEYS> {
    // Always `Some`: `format` takes the map apart to give it a new cache.
    map: Option<Map<F, P, K>>,
    region: Range<u32>,
    area: Area,
    buf: [u8; BUF_LEN],
    keys: KeySet<K>,
}

/// The variants area's store (2026-11-11): the key is the variant ID.
pub type VariantStore<F> = Store<F, VARIANT_PAGES, VARIANT_KEYS>;

impl<F: MultiwriteNorFlash> Store<F> {
    /// Opens the map in `region` (offsets in `flash`), and formats the
    /// region when its header is not ours. A flash error (the power
    /// going) is an error, never a format.
    ///
    /// On our map it then finds the stored keys (one pass over the map)
    /// and loads each once (see [`Store::keys`]). After a power cut that
    /// may repair the map first, so the open may write. A failure there
    /// is not an error of the open: the store then scans the map at each
    /// load of a key, as it did without the set.
    pub async fn open(flash: F, region: Range<u32>) -> Result<(Self, Opened), Error> {
        Self::open_area(flash, region, SETTINGS).await
    }
}

impl<F: MultiwriteNorFlash, const P: usize, const K: usize> Store<F, P, K> {
    /// [`Store::open`] for an area with its own header ([`VARIANTS`]).
    pub async fn open_area(flash: F, region: Range<u32>, area: Area) -> Result<(Self, Opened), Error> {
        let mut store = Self::new_area(flash, region, area)?;
        let opened = store.mount().await?;
        Ok((store, opened))
    }

    /// The first half of [`Store::open_area`], with no flash access: the
    /// store over `region`, with no keys known. [`Store::mount`] must
    /// follow before any other call. The firmware puts the store in a
    /// static between the two, so the async part does not move it (the
    /// variants store is about 4 KB).
    pub fn new_area(flash: F, region: Range<u32>, area: Area) -> Result<Self, Error> {
        if region.end.wrapping_sub(region.start) != region_len(P)
            || !region.start.is_multiple_of(SECTOR)
            || F::ERASE_SIZE as u32 != SECTOR
        {
            return Err(Error::Region);
        }
        let map = MapStorage::new(flash, map_config(&region)?, new_cache());
        Ok(Store { map: Some(map), region, area, buf: [0; BUF_LEN], keys: KeySet::unknown() })
    }

    /// The second half of [`Store::open_area`]: reads the header, then
    /// finds the keys, or formats the region.
    pub async fn mount(&mut self) -> Result<Opened, Error> {
        let mut h = [0u8; HEADER_LEN];
        let start = self.region.start;
        self.flash().read(start, &mut h).await.map_err(|_| Error::Flash)?;
        let area = self.area;
        let found = if h == header(area, area.version) {
            self.scan_keys().await;
            self.warm_cache().await;
            return Ok(Opened::Valid);
        } else {
            let version = u32::from_le_bytes([h[8], h[9], h[10], h[11]]);
            if h == header(area, version) { Opened::FormattedOtherVersion(version) } else { Opened::FormattedForeign }
        };
        self.format().await?;
        Ok(found)
    }

    /// The keys that have a value: one pass over every record of the map
    /// (the cost of one load of a missing key).
    ///
    /// After a power cut the map may need a repair first. A load repairs
    /// the map when it meets the damage, but the record iterator of
    /// `sequential-storage` 8.0.2 does not (its start returns the
    /// `Corrupted` of a half-erased page before its repair runs). So when
    /// the pass fails, a load of [`PROBE`] (a full scan, as no caller
    /// stores that key) repairs the map, and the pass runs once more. A
    /// second failure gives the unknown set: every load then scans the
    /// map and meets the failure itself. The set is built in place
    /// (`self.keys`), never moved: a set of 256 keys is 1 KB.
    async fn scan_keys(&mut self) {
        if self.try_scan_keys().await {
            return;
        }
        let (map, buf) = self.parts();
        let probed = map.fetch_item::<&[u8]>(buf, &PROBE).await.is_ok();
        if !probed || !self.try_scan_keys().await {
            self.keys = KeySet::unknown();
        }
    }

    /// Fills `self.keys`; false when the pass fails.
    async fn try_scan_keys(&mut self) -> bool {
        self.keys = KeySet::empty();
        let Some(map) = self.map.as_mut() else { return false };
        let buf = &mut self.buf[..];
        let Ok(mut items) = map.fetch_all_items(buf).await else { return false };
        loop {
            match items.next::<&[u8]>(buf).await {
                Ok(Some((key, _))) => self.keys.insert(key),
                Ok(None) => return true,
                Err(_) => return false,
            }
        }
    }

    /// Loads each stored key once, so the map's cache knows where its
    /// newest record is: a later load reads that record only. Each load
    /// scans back from the newest page to the key's record. The firmware
    /// opens the store before the input runs, so these reads are plain
    /// XIP reads with nothing to yield to. An error here is left for the
    /// later load of that key to meet.
    async fn warm_cache(&mut self) {
        let Some(stored) = self.keys.keys() else { return };
        let mut keys = [0; K];
        let n = stored.len();
        keys[..n].copy_from_slice(stored);
        for key in &keys[..n] {
            let (map, buf) = self.parts();
            match map.fetch_item::<&[u8]>(buf, key).await {
                Ok(Some(v)) => {
                    let len = v.len();
                    self.keys.set_len(*key, len, false);
                }
                Ok(None) => self.keys.remove(*key),
                Err(_) => return,
            }
        }
    }

    /// The keys that have a value, in ascending order. `None` when the
    /// store does not know them all (more than [`KNOWN_KEYS`], or a scan
    /// that failed at the open): then a load of any other key scans the
    /// map. After a failed save the key may be here with no value.
    pub fn keys(&self) -> Option<&[Key]> {
        self.keys.keys()
    }

    /// The newest value's length of each key, in the order of
    /// [`Store::keys`] (`None` as there). No flash read.
    pub fn lens(&self) -> Option<&[u16]> {
        self.keys.lens()
    }

    /// The use of the map ([`Usage`]), from the key set: no flash read.
    /// `None` when the store does not know every key (see
    /// [`Store::keys`]).
    pub fn usage(&self) -> Option<Usage> {
        self.keys.lens().map(|l| Usage::of_pages(P, l.iter().map(|&n| usize::from(n))))
    }

    /// Erases the region and writes the header: every key is gone. The
    /// header goes first and comes back last, so a power cut leaves a
    /// region without a header, which the next open formats again.
    pub async fn format(&mut self) -> Result<(), Error> {
        let region = self.region.clone();
        let head = header(self.area, self.area.version);
        let (map, _) = self.parts();
        let flash = map.flash();
        // One sector per call: the firmware's flash lets the input loop
        // run between the steps.
        let mut sector = region.start;
        while sector < region.end {
            flash.erase(sector, sector + SECTOR).await.map_err(|_| Error::Flash)?;
            sector += SECTOR;
        }
        flash.write(region.start, &head).await.map_err(|_| Error::Flash)?;
        // A new cache: the old one describes the erased map.
        let (flash, _) = self.map.take().expect("only format takes the map, and it puts it back").destroy();
        self.map = Some(MapStorage::new(flash, map_config(&region)?, new_cache()));
        self.keys = KeySet::empty();
        Ok(())
    }

    /// Reads the value of `key` into `out`. `Ok(None)`: no value, the
    /// caller uses the factory default. A key without a value reads no
    /// flash. After a power cut it may repair the map first, so it may
    /// write.
    pub async fn load(&mut self, key: Key, out: &mut [u8]) -> Result<Option<usize>, Error> {
        if !self.keys.may_have(key) {
            return Ok(None);
        }
        let map = self.map.as_mut().expect("only format takes the map, and it puts it back");
        let Some(v) = map.fetch_item::<&[u8]>(&mut self.buf, &key).await? else {
            self.keys.remove(key);
            return Ok(None);
        };
        let dst = out.get_mut(..v.len()).ok_or(Error::BufferTooSmall(v.len()))?;
        dst.copy_from_slice(v);
        let len = v.len();
        self.keys.set_len(key, len, false);
        Ok(Some(len))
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
        // In the set first: a save that fails may still leave the value.
        self.keys.insert(key);
        let (map, buf) = self.parts();
        let r = map.store_item(buf, &key, &bytes).await;
        // A save that failed may have left the old value or the new one.
        self.keys.set_len(key, bytes.len(), r.is_err());
        r?;
        Ok(())
    }

    /// Removes `key`: the next load answers `None`. It marks every record
    /// of the key in place (no erase), so it scans the whole map.
    pub async fn remove(&mut self, key: Key) -> Result<(), Error> {
        let (map, buf) = self.parts();
        map.remove_item(buf, &key).await?;
        // Out of the set only now: a removal that fails may leave a value.
        self.keys.remove(key);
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

    fn parts(&mut self) -> (&mut Map<F, P, K>, &mut [u8]) {
        (self.map.as_mut().expect("only format takes the map, and it puts it back"), &mut self.buf)
    }
}

/// The map: the region after the header sector.
fn map_config<F: MultiwriteNorFlash>(region: &Range<u32>) -> Result<MapConfig<F>, Error> {
    MapConfig::try_new(region.start + SECTOR..region.end).map_err(|_| Error::Region)
}
