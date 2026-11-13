//! The control channel on the virtual pad (M2 part C): the firmware's own
//! channel code (`pad-rp/src/front.rs` and `channel.rs`, through
//! `pad-rp-host-tests`), with a thread in place of the two cores
//! ([`crate::pad`]: the input pass, the Fn key's layers, the config
//! service) and a RAM flash in place of the settings storage.
//!
//! The gadget hands it the vendor requests on EP0 and the frames of the
//! vendor interface's OUT endpoint, and sends what [`Channel::next_in`]
//! gives on the IN endpoint. The settings start as a new pad's (an empty
//! store) and go when `vpad` exits. A request that restarts the pad
//! (`SetMode`, `Restart`) is answered and logged; the virtual pad does
//! not restart. A `FactoryReset` boots the config again from the empty
//! store, with no re-enumeration.

use crate::gadget::Shared;
use crate::pad::Pad;
use embedded_storage_async::nor_flash::{ErrorType, MultiwriteNorFlash, NorFlash, NorFlashErrorKind, ReadNorFlash};
use pad_rp_host_tests::channel::{FrontLock, RamImages, Storage};
use pad_rp_host_tests::front::{Front, Now};
use pad_rp_host_tests::mode::Mode;
use padii_core::Frame;
use padii_proto::{Code, ImagePart};
use padii_store::{REGION_LEN, RP2040_REGION, SECTOR, Store};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

pub use padii_proto::ep0::Setup;
pub use padii_proto::frame::MAX_FRAME_LEN;

/// The channel's USB side, shared by the gadget's threads.
#[derive(Clone)]
pub struct Channel {
    front: Arc<Mutex<Front>>,
    wake: Sender<()>,
    start: Instant,
    /// What the last pass saw, for `InputState`: the debounced pins, and
    /// the frame that the host gets.
    seen: Arc<Mutex<(u32, Frame)>>,
}

/// The firmware's [`FrontLock`] on a mutex.
#[derive(Clone)]
pub struct Lock(pub Arc<Mutex<Front>>);

impl FrontLock for Lock {
    fn with<R>(&self, f: impl FnOnce(&mut Front) -> R) -> R {
        f(&mut self.0.lock().unwrap())
    }
}

impl Channel {
    /// Boots the pad for `mode` (a new pad's settings) and starts its
    /// worker thread, which reads the held pins and the USB buttons from
    /// `shared` and writes the frame from the pins there. `board_uid` goes
    /// into `Hello`.
    pub fn start(mode: Mode, vendor: bool, board_uid: [u8; 8], shared: Shared) -> Self {
        let front = Arc::new(Mutex::new(Front::new()));
        let (wake, rx) = mpsc::channel();
        let start = Instant::now();
        let seen = Arc::new(Mutex::new((0, Frame::default())));
        let pad = Pad::boot(Lock(front.clone()), mode, vendor, board_uid);
        let out = seen.clone();
        thread::spawn(move || worker(pad, start, rx, shared, out));
        Self { front, wake, start, seen }
    }

    fn now(&self) -> Now {
        let (pins, f) = *self.seen.lock().unwrap();
        Now { uptime_ms: self.start.elapsed().as_millis() as u64, pins, buttons: f.buttons.0, dpad: f.dpad.0 }
    }

    /// A vendor IN request to the device: the reply, or `None` when it is
    /// not the channel's.
    pub fn control_in(&self, s: &Setup) -> Option<Vec<u8>> {
        let mut buf = [0u8; 512];
        let now = self.now();
        let n = self.front.lock().unwrap().control_in(s, &now, random, &mut buf)?;
        Some(buf[..n].to_vec())
    }

    /// A vendor OUT request to the device with its data: `Some(true)`
    /// taken, `Some(false)` refused (the firmware stalls it), `None` not
    /// the channel's.
    pub fn control_out(&self, s: &Setup, data: &[u8]) -> Option<bool> {
        let taken = self.front.lock().unwrap().control_out(s, data)?;
        if taken {
            let _ = self.wake.send(());
        }
        Some(taken)
    }

    /// A bus reset: the sessions and the inboxes go, as on the pad.
    pub fn reset(&self) {
        self.front.lock().unwrap().reset();
    }

    /// A whole frame from the OUT endpoint; waits while the inbox is full.
    pub fn vendor_frame(&self, frame: &[u8]) {
        while !self.front.lock().unwrap().vendor_frame(frame) {
            thread::sleep(Duration::from_micros(500));
        }
        let _ = self.wake.send(());
    }

    /// The next frame for the IN endpoint, if one waits.
    pub fn next_in(&self) -> Option<Vec<u8>> {
        let mut buf = [0u8; MAX_FRAME_LEN];
        let n = self.front.lock().unwrap().next_in(&mut buf)?;
        Some(buf[..n].to_vec())
    }
}

pub(crate) fn random() -> u32 {
    let t = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    let x = t.as_nanos() as u64 ^ u64::from(std::process::id()).rotate_left(32);
    (x ^ (x >> 29)).wrapping_mul(0x9E37_79B9_7F4A_7C15) as u32 | 1
}

/// Both cores: a pass each millisecond ([`Pad::step`]), and core 1's
/// work at once when a request comes.
fn worker(mut pad: Pad, start: Instant, wake: Receiver<()>, shared: Shared, seen: Arc<Mutex<(u32, Frame)>>) {
    loop {
        match wake.recv_timeout(Duration::from_millis(1)) {
            Ok(()) => pad.wake(),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        let pins = *shared.pins.lock().unwrap();
        let direct = *shared.frame.lock().unwrap();
        let keys = pad.step(start.elapsed().as_micros() as u64, pins, direct);
        *shared.keys.lock().unwrap() = keys;
        *seen.lock().unwrap() = (pad.pins().0 as u32, crate::gadget::merge(direct, keys));
    }
}

/// The settings storage on a [`RamFlash`], and the image region in RAM
/// (2026-11-06).
pub(crate) struct RamStore(pub(crate) Store<RamFlash>, pub(crate) Box<RamImages>);

impl Storage for RamStore {
    async fn load(&mut self, key: padii_store::Key, out: &mut [u8]) -> Result<Option<usize>, padii_store::Error> {
        self.0.load(key, out).await
    }
    async fn save(&mut self, key: padii_store::Key, bytes: &[u8]) -> Result<(), padii_store::Error> {
        self.0.store(key, bytes).await
    }
    async fn remove(&mut self, key: padii_store::Key) -> Result<(), padii_store::Error> {
        self.0.remove(key).await
    }
    async fn format(&mut self) -> Result<(), padii_store::Error> {
        self.1.erase_all();
        self.0.format().await
    }
    async fn image(&mut self, slot: u8, part: ImagePart, out: &mut [u8]) -> Option<usize> {
        self.1.image(slot, part, out)
    }
    fn image_hash(&mut self, slot: u8, part: ImagePart) -> Option<u32> {
        self.1.hash(slot, part)
    }
    async fn write_images(&mut self, slot: u8, parts: [Option<&[u8]>; 3]) -> Result<(), Code> {
        self.1.write(slot, parts)
    }
    fn usage(&mut self) -> Option<padii_store::Usage> {
        self.0.usage()
    }
    // The variants area (2026-11-11), in RAM.
    async fn load_variant(&mut self, id: u8, out: &mut [u8]) -> Result<Option<usize>, Code> {
        self.1.variants.load(id, out)
    }
    async fn save_variant(&mut self, id: u8, bytes: &[u8]) -> Result<(), Code> {
        self.1.variants.save(id, bytes)
    }
    async fn remove_variant(&mut self, id: u8) -> Result<(), Code> {
        self.1.variants.remove(id);
        Ok(())
    }
    fn variant_len(&mut self, id: u8) -> Option<u16> {
        Some(self.1.variants.len(id))
    }
    fn variant_usage(&mut self) -> Option<(padii_store::Usage, u16)> {
        Some(self.1.variants.usage())
    }
}

/// The settings region of an RP2040's flash, in RAM: erased, NOR writes.
pub(crate) struct RamFlash(Vec<u8>);

impl RamFlash {
    pub(crate) fn new() -> Self {
        Self(vec![0xFF; REGION_LEN as usize])
    }

    fn range(&self, offset: u32, len: usize) -> Result<std::ops::Range<usize>, NorFlashErrorKind> {
        let start = offset.checked_sub(RP2040_REGION.start).ok_or(NorFlashErrorKind::OutOfBounds)? as usize;
        let end = start.checked_add(len).filter(|&e| e <= self.0.len()).ok_or(NorFlashErrorKind::OutOfBounds)?;
        Ok(start..end)
    }
}

impl ErrorType for RamFlash {
    type Error = NorFlashErrorKind;
}

impl ReadNorFlash for RamFlash {
    const READ_SIZE: usize = 1;

    async fn read(&mut self, offset: u32, bytes: &mut [u8]) -> Result<(), Self::Error> {
        let r = self.range(offset, bytes.len())?;
        bytes.copy_from_slice(&self.0[r]);
        Ok(())
    }

    fn capacity(&self) -> usize {
        RP2040_REGION.end as usize
    }
}

impl NorFlash for RamFlash {
    const WRITE_SIZE: usize = 1;
    const ERASE_SIZE: usize = SECTOR as usize;

    async fn erase(&mut self, from: u32, to: u32) -> Result<(), Self::Error> {
        if !from.is_multiple_of(SECTOR) || !to.is_multiple_of(SECTOR) || to < from {
            return Err(NorFlashErrorKind::NotAligned);
        }
        let r = self.range(from, (to - from) as usize)?;
        self.0[r].fill(0xFF);
        Ok(())
    }

    async fn write(&mut self, offset: u32, bytes: &[u8]) -> Result<(), Self::Error> {
        let r = self.range(offset, bytes.len())?;
        for (cell, b) in self.0[r].iter_mut().zip(bytes) {
            *cell &= b;
        }
        Ok(())
    }
}

impl MultiwriteNorFlash for RamFlash {}
