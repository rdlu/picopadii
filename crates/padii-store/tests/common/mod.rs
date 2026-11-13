//! A NOR flash in RAM that can lose power at a chosen step.
//!
//! It models the RP2040's flash as the embassy-rp driver shows it: read
//! and write in bytes (`WRITE_SIZE` 1), erase in 4 KB sectors. A write
//! only clears bits (NOR: programming 1 over 0 leaves the 0), which is
//! what lets `sequential-storage` mark a record removed. It covers only
//! the region, at the region's real offsets: an access outside it panics,
//! so the tests also check that the store stays inside its range.
//!
//! A step is one write call or one sector of an erase. With a cut at step
//! `n`, step `n` does part of its work ([`Cut`]) and fails, and every
//! later step fails without effect: the power is gone.

#![allow(dead_code, reason = "each test file uses only part of it")]

use core::ops::Range;

use embedded_storage_async::nor_flash::{
    ErrorType, MultiwriteNorFlash, NorFlash, NorFlashError, NorFlashErrorKind, ReadNorFlash,
};
use padii_store::{Opened, REGION_LEN, RP2040_REGION, SECTOR, Store};

pub const BASE: u32 = RP2040_REGION.start;

/// What an interrupted step leaves behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cut {
    /// Nothing of the step.
    Before,
    /// A write: its first half. An erase: the first half of the sector.
    Half,
    /// An erase stopped in the middle of the cells: the sector reads as
    /// noise (a write: its first half, the last of those bytes with only
    /// some bits cleared).
    Noise,
    /// All of the step, but the power went before it reported success.
    After,
}

pub const CUTS: [Cut; 4] = [Cut::Before, Cut::Half, Cut::Noise, Cut::After];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Off;

impl NorFlashError for Off {
    fn kind(&self) -> NorFlashErrorKind {
        NorFlashErrorKind::Other
    }
}

#[derive(Clone)]
pub struct MockFlash {
    pub data: Vec<u8>,
    /// The region's length: [`REGION_LEN`], or the variants area's.
    pub len: u32,
    /// Steps done so far (the next step's index).
    pub steps: usize,
    pub cut_at: Option<(usize, Cut)>,
    pub dead: bool,
    /// Sector erases per sector, over the flash's life.
    pub erases: Vec<u64>,
    pub bytes_written: u64,
    /// Read calls, and the bytes they read: on the pad each read call is
    /// an XIP read and a yield to the input loop (`StepFlash`).
    pub reads: u64,
    pub bytes_read: u64,
    seed: u64,
}

impl Default for MockFlash {
    fn default() -> Self {
        Self::new()
    }
}

impl MockFlash {
    pub fn new() -> Self {
        Self::with_len(REGION_LEN)
    }

    /// A blank region of `len` bytes at [`BASE`] (the variants area's
    /// 128 KB, 2026-11-11).
    pub fn with_len(len: u32) -> Self {
        Self {
            data: vec![0xFF; len as usize],
            len,
            steps: 0,
            cut_at: None,
            dead: false,
            erases: vec![0; len as usize / SECTOR as usize],
            bytes_written: 0,
            reads: 0,
            bytes_read: 0,
            seed: 0x9E37_79B9_7F4A_7C15,
        }
    }

    /// The same contents, powered again: no cut, the counters kept.
    pub fn power_on(&self) -> Self {
        Self { cut_at: None, dead: false, ..self.clone() }
    }

    pub fn total_erases(&self) -> u64 {
        self.erases.iter().sum()
    }

    fn index(&self, offset: u32, len: usize) -> Range<usize> {
        assert!(
            offset >= BASE && offset as usize + len <= (BASE + self.len) as usize,
            "access outside the region: {offset:#x} + {len}"
        );
        let start = (offset - BASE) as usize;
        start..start + len
    }

    fn noise(&mut self) -> u8 {
        // xorshift64
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.seed as u8
    }

    /// Starts a step: `Ok(None)` runs it whole, `Ok(Some(cut))` runs part
    /// of it and fails.
    fn step(&mut self) -> Result<Option<Cut>, Off> {
        if self.dead {
            return Err(Off);
        }
        let n = self.steps;
        self.steps += 1;
        match self.cut_at {
            Some((at, cut)) if at == n => {
                self.dead = true;
                Ok(Some(cut))
            }
            _ => Ok(None),
        }
    }

    fn program(&mut self, at: usize, bytes: &[u8]) {
        for (i, b) in bytes.iter().enumerate() {
            self.data[at + i] &= b;
        }
        self.bytes_written += bytes.len() as u64;
    }

    fn erase_sector(&mut self, sector: Range<usize>, cut: Option<Cut>) -> Result<(), Off> {
        let half = sector.start + sector.len() / 2;
        match cut {
            None | Some(Cut::After) => {
                self.data[sector.clone()].fill(0xFF);
                self.erases[sector.start / SECTOR as usize] += 1;
            }
            Some(Cut::Before) => {}
            Some(Cut::Half) => self.data[sector.start..half].fill(0xFF),
            Some(Cut::Noise) => {
                for i in sector {
                    self.data[i] = self.noise();
                }
            }
        }
        if cut.is_some() { Err(Off) } else { Ok(()) }
    }
}

impl ErrorType for MockFlash {
    type Error = Off;
}

impl ReadNorFlash for MockFlash {
    const READ_SIZE: usize = 1;

    async fn read(&mut self, offset: u32, bytes: &mut [u8]) -> Result<(), Off> {
        if self.dead {
            return Err(Off);
        }
        let r = self.index(offset, bytes.len());
        bytes.copy_from_slice(&self.data[r]);
        self.reads += 1;
        self.bytes_read += bytes.len() as u64;
        Ok(())
    }

    fn capacity(&self) -> usize {
        (BASE + self.len) as usize
    }
}

impl NorFlash for MockFlash {
    const WRITE_SIZE: usize = 1;
    const ERASE_SIZE: usize = SECTOR as usize;

    async fn erase(&mut self, from: u32, to: u32) -> Result<(), Off> {
        assert!(from.is_multiple_of(SECTOR) && to.is_multiple_of(SECTOR) && from <= to, "erase not sector aligned");
        let r = self.index(from, (to - from) as usize);
        let mut s = r.start;
        while s < r.end {
            let cut = self.step()?;
            self.erase_sector(s..s + SECTOR as usize, cut)?;
            s += SECTOR as usize;
        }
        Ok(())
    }

    async fn write(&mut self, offset: u32, bytes: &[u8]) -> Result<(), Off> {
        let r = self.index(offset, bytes.len());
        match self.step()? {
            None => {
                self.program(r.start, bytes);
                Ok(())
            }
            Some(cut) => {
                let half = bytes.len() / 2;
                match cut {
                    Cut::Before => {}
                    Cut::Half => self.program(r.start, &bytes[..half]),
                    Cut::Noise => {
                        self.program(r.start, &bytes[..half]);
                        if let Some(&b) = bytes.get(half) {
                            let partial = b | (self.noise() & !b);
                            self.program(r.start + half, &[partial]);
                        }
                    }
                    Cut::After => self.program(r.start, bytes),
                }
                Err(Off)
            }
        }
    }
}

impl MultiwriteNorFlash for MockFlash {}

pub fn block_on<T>(f: impl core::future::Future<Output = T>) -> T {
    embassy_futures::block_on(f)
}

/// A store over a borrowed mock: the mock keeps what the store did, even
/// when the store's call fails.
pub type Mock<'a> = Store<&'a mut MockFlash>;

pub fn open(flash: &mut MockFlash) -> (Mock<'_>, Opened) {
    block_on(Store::open(flash, RP2040_REGION)).expect("open")
}

/// The value of `key` at generation `gen`: its length and its bytes both
/// depend on both, so a mix of two generations does not pass as either.
pub fn value(key: u16, generation: u32) -> Vec<u8> {
    sized(key, generation, 40 + (key as usize * 97 + generation as usize * 131) % 985)
}

/// The value of `key` at generation `gen`, `len` bytes long.
pub fn sized(key: u16, generation: u32, len: usize) -> Vec<u8> {
    let mut v = Vec::with_capacity(len);
    let mut x = (key as u32) << 16 ^ generation ^ 0xA5A5_0000;
    for _ in 0..len {
        x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        v.push((x >> 16) as u8);
    }
    v
}

pub fn load(store: &mut Mock<'_>, key: u16) -> Option<Vec<u8>> {
    let mut buf = [0u8; padii_store::MAX_VALUE];
    let n = block_on(store.load(key, &mut buf)).expect("load")?;
    Some(buf[..n].to_vec())
}

/// Which of `candidates` (a value, or none) `got` is.
pub fn which(got: &Option<Vec<u8>>, candidates: &[Option<Vec<u8>>]) -> Option<usize> {
    candidates.iter().position(|c| c == got)
}
