//! The control channel on the virtual pad (M2 part C): the firmware's own
//! channel code (`pad-rp/src/front.rs` and `channel.rs`, through
//! `pad-rp-host-tests`), with a thread in place of core 1 and a RAM flash
//! in place of the settings storage.
//!
//! The gadget hands it the vendor requests on EP0 and the frames of the
//! vendor interface's OUT endpoint, and sends what [`Channel::next_in`]
//! gives on the IN endpoint. The settings start as a new pad's (an empty
//! store) and go when `vpad` exits. A request that restarts the pad
//! (`SetMode`, `Restart`, `FactoryReset`) is answered and logged; the
//! virtual pad does not restart.

use embedded_storage_async::nor_flash::{ErrorType, MultiwriteNorFlash, NorFlash, NorFlashErrorKind, ReadNorFlash};
use pad_rp_host_tests::board::{BOARD, MODEL};
use pad_rp_host_tests::channel::{self, After, Env, FrontLock, HelloInfo, HelloName, OUT_LEN, Service, Storage};
use pad_rp_host_tests::config;
use pad_rp_host_tests::front::{Front, Now};
use pad_rp_host_tests::mode::Mode;
use pad_store::{REGION_LEN, RP2040_REGION, SECTOR, Store};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

pub use pad_proto::ep0::Setup;
pub use pad_proto::frame::MAX_FRAME_LEN;

/// The channel's USB side, shared by the gadget's threads.
#[derive(Clone)]
pub struct Channel {
    front: Arc<Mutex<Front>>,
    wake: Sender<()>,
    start: Instant,
}

struct Lock(Arc<Mutex<Front>>);

impl FrontLock for Lock {
    fn with<R>(&self, f: impl FnOnce(&mut Front) -> R) -> R {
        f(&mut self.0.lock().unwrap())
    }
}

impl Channel {
    /// Boots the channel for `mode` (a new pad's settings) and starts its
    /// worker thread. `board_uid` goes into `Hello`.
    pub fn start(mode: Mode, vendor: bool, board_uid: [u8; 8]) -> Self {
        let front = Arc::new(Mutex::new(Front::new()));
        let (wake, rx) = mpsc::channel();
        let start = Instant::now();
        let env = Env { board: &BOARD, model: &MODEL, running: mode, vendor };
        let lock = Lock(front.clone());
        let (ready_tx, ready_rx) = mpsc::channel();
        thread::spawn(move || worker(lock, env, start, rx, ready_tx, board_uid));
        ready_rx.recv().expect("the channel's worker started");
        Self { front, wake, start }
    }

    fn now(&self) -> Now {
        Now { uptime_ms: self.start.elapsed().as_millis() as u64, pins: 0, buttons: 0, dpad: 0 }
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

fn random() -> u32 {
    let t = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    let x = t.as_nanos() as u64 ^ u64::from(std::process::id()).rotate_left(32);
    (x ^ (x >> 29)).wrapping_mul(0x9E37_79B9_7F4A_7C15) as u32 | 1
}

/// Core 1's part: serves the requests that wait, then publishes what the
/// direct reads answer from.
fn worker(lock: Lock, env: Env, start: Instant, wake: Receiver<()>, ready: Sender<()>, board_uid: [u8; 8]) {
    let (store, _) = block_on(Store::open(RamFlash::new(), RP2040_REGION)).expect("open the RAM store");
    let mut flash = RamStore(store);
    let mut cfg = block_on(config::boot(&mut flash.0, &MODEL, None)).config;
    let mut svc = Service::new(random());
    block_on(svc.boot(&mut flash, &env));
    let info = HelloInfo { build_id: "vpad", board_uid };
    // Published again after a rename (2026-11-02), as on the pad.
    let mut hello = HelloName::new();
    assert!(hello.publish(&lock, &env, &info, &cfg), "the Hello reply fits");
    lock.with(|f| f.set_keys(MODEL.keys.iter().map(|k| (k.gpio, k.id.0))));
    channel::publish(&lock, &mut svc, &cfg, &env, false);
    let _ = ready.send(());
    let mut out = [0u8; OUT_LEN];
    loop {
        if let Err(mpsc::RecvTimeoutError::Disconnected) = wake.recv_timeout(Duration::from_millis(100)) {
            return;
        }
        let now = Now { uptime_ms: start.elapsed().as_millis() as u64, pins: 0, buttons: 0, dpad: 0 };
        while let Some(s) =
            block_on(channel::serve(&lock, &mut svc, &mut cfg, &env, &mut flash, &now, random, &mut out))
        {
            match s.handled.after {
                After::Nothing => {}
                After::Restart(m) => eprintln!("vpad: channel: restart in {} asked (not done)", m.name()),
                After::Bootsel => eprintln!("vpad: channel: BOOTSEL asked (not done)"),
                After::Reboot => eprintln!("vpad: channel: reboot asked (not done)"),
            }
            hello.publish(&lock, &env, &info, &cfg);
        }
        channel::publish(&lock, &mut svc, &cfg, &env, false);
    }
}

fn block_on<T>(f: impl Future<Output = T>) -> T {
    embassy_futures::block_on(f)
}

struct RamStore(Store<RamFlash>);

impl Storage for RamStore {
    async fn load(&mut self, key: pad_store::Key, out: &mut [u8]) -> Result<Option<usize>, pad_store::Error> {
        self.0.load(key, out).await
    }
    async fn save(&mut self, key: pad_store::Key, bytes: &[u8]) -> Result<(), pad_store::Error> {
        self.0.store(key, bytes).await
    }
    async fn remove(&mut self, key: pad_store::Key) -> Result<(), pad_store::Error> {
        self.0.remove(key).await
    }
    async fn format(&mut self) -> Result<(), pad_store::Error> {
        self.0.format().await
    }
}

/// The settings region of an RP2040's flash, in RAM: erased, NOR writes.
struct RamFlash(Vec<u8>);

impl RamFlash {
    fn new() -> Self {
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
