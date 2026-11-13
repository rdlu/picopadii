//! The XSM3 responder (M6, 2026-11-04; console authentication §4.4):
//! the pad answers the Xbox 360's controller check itself, in XInput,
//! with the xsm3 crate and the key material that the user loaded
//! (`padctl xsm3 load`, the channel's `PutSecret`). The `xsm3` feature
//! only: the default build has none of this.
//!
//! - **At boot, on core 0** ([`boot`]), before core 1 starts, as the
//!   config: in XInput only, the stored secret (`channel::secret`) becomes
//!   the `KeyMaterial` in a static, and the identification packet gets
//!   the pad's serial ([`exchange::serial_of`]). With no secret, the
//!   pad logs it once and the console's requests stall, as before. A
//!   secret put or erased later takes effect at the next plug-in.
//! - **Core 0, EP0** ([`control_in`], [`control_out`], [`bus_reset`]):
//!   `usb.rs` hands the security interface's vendor requests here. They
//!   only copy ([`exchange`]).
//! - **Core 1** ([`run`]): a task that owns the `Session`. For an init it
//!   takes 16 bytes from the ROSC; then the step, then the answer. A
//!   step does not yield: about 5 to 7 ms for an init and 2 to 3 ms for a
//!   verify on the RP2040 (the xsm3 crate's estimate, `docs/picopadii.md`
//!   there). The lights' frame (25 ms), the screen and the config service
//!   wait that long once; the stall watch's beat allows 2 s
//!   (`watch.rs`). The input pass is on core 0 and does not wait.
//!
//! The key material is in RAM for the boot (the session borrows it) and
//! is never logged: `KeyMaterial` has no `Debug`.

pub mod exchange;
pub mod material;

use crate::channel::secret::{self, MAX_SECRET_LEN, SignerStats};
use crate::mode::Mode;
use crate::storage::StepFlash;
use core::cell::RefCell;
use defmt::{info, warn};
use embassy_rp::clocks::RoscRng;
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use embassy_sync::signal::Signal;
use embassy_time::Instant;
use exchange::{Answer, Exchange, Out, Step};
use padii_proto::secret::{SecretKind, XSM3_LEN};
use padii_store::Store;
use static_cell::StaticCell;
use xsm3::{Identity, KeyMaterial, Session};

/// The exchange, shared by core 0's EP0 handler and core 1's signer.
static EXCHANGE: Mutex<CriticalSectionRawMutex, RefCell<Exchange>> = Mutex::new(RefCell::new(Exchange::new()));
/// Core 0 → core 1: a challenge waits.
static WORK: Signal<CriticalSectionRawMutex, ()> = Signal::new();
/// The key material of this boot.
static KEYS: StaticCell<KeyMaterial> = StaticCell::new();

/// The VID and PID of the identification packet: a wired Xbox 360
/// controller's, as in the XInput identity.
const VID: u16 = 0x045E;
const PID: u16 = 0x028E;

/// What the signer needs on core 1.
pub struct Signer {
    keys: &'static KeyMaterial,
    identity: Identity,
}

/// Core 0 at boot, before core 1 starts: the signer of this boot, when
/// the mode is XInput and the pad has the key material. Logs why not.
pub async fn boot(store: &mut Store<StepFlash>, mode: Mode, uid: [u8; 8]) -> Option<Signer> {
    match mode {
        Mode::XInput => {}
        Mode::Hid
        | Mode::Keyboard
        | Mode::Switch
        | Mode::Learn
        | Mode::SwitchPro
        | Mode::XInputPlus
        | Mode::Switch2Pro
        | Mode::Ps3 => return None,
    }
    let mut buf = [0u8; MAX_SECRET_LEN];
    let n = match store.load(secret::store_key(SecretKind::Xsm3), &mut buf).await {
        Ok(Some(n)) => n,
        Ok(None) => {
            info!("xsm3: no key material on the pad: the console's check stalls (padctl xsm3 load)");
            return None;
        }
        Err(e) => {
            warn!("xsm3: the key material does not read ({}): the console's check stalls", e);
            return None;
        }
    };
    let Some(bytes) = buf.get(..n).and_then(|b| <&[u8; XSM3_LEN]>::try_from(b).ok()) else {
        warn!("xsm3: the stored key material has {} bytes, not {}: not used", n, XSM3_LEN);
        return None;
    };
    let keys: &'static KeyMaterial = KEYS.init_with(|| material::key_material(bytes));
    let identity = Identity::new(exchange::serial_of(uid), VID, PID);
    EXCHANGE.lock(|e| e.borrow_mut().start(*identity.packet()));
    info!("xsm3: the responder runs (CRC-32 of the key material {=u32:08x})", padii_config::crc::crc32(bytes));
    Some(Signer { keys, identity })
}

/// Core 0, EP0: an IN request of the console. `None`: stall.
pub fn control_in(request: u8, buf: &mut [u8]) -> Option<usize> {
    EXCHANGE.lock(|e| e.borrow().control_in(request, buf))
}

/// Core 0, EP0: an OUT request of the console with its data; `false`:
/// stall. A challenge wakes core 1.
pub fn control_out(request: u8, data: &[u8]) -> bool {
    match EXCHANGE.lock(|e| e.borrow_mut().control_out(request, data)) {
        Out::Work => {
            WORK.signal(());
            true
        }
        Out::Refused => false,
    }
}

/// Core 0: a bus reset ends the connection.
pub fn bus_reset() {
    EXCHANGE.lock(|e| e.borrow_mut().reset());
}

/// The signer's counts, for the channel's `SecretStatus`.
pub fn stats() -> SignerStats {
    EXCHANGE.lock(|e| {
        let e = e.borrow();
        let c = e.counts();
        SignerStats {
            in_use: e.running(),
            answered: c.answered,
            refused: c.refused,
            last_refusal: c.last_refusal,
            longest_us: c.longest_us,
        }
    })
}

fn random() -> [u8; 16] {
    let mut r = [0u8; 16];
    for chunk in r.as_chunks_mut::<4>().0 {
        chunk.copy_from_slice(&RoscRng.next_u32().to_le_bytes());
    }
    r
}

/// Core 1: the signer. One session per connection (a bus reset starts a
/// new one); one step at a time, outside the lock.
#[embassy_executor::task]
pub async fn run(signer: Signer) {
    let Signer { keys, identity } = signer;
    let mut session = Session::new(keys, identity.clone());
    let mut connection = 0;
    loop {
        WORK.wait().await;
        while let Some(work) = EXCHANGE.lock(|e| e.borrow_mut().take()) {
            if work.connection != connection {
                session = Session::new(keys, identity.clone());
                connection = work.connection;
            }
            let start = Instant::now();
            let (name, result) = match work.step {
                Step::Init(c) => ("init", session.init(&c, random()).map(Answer::Init)),
                Step::Verify(c) => ("verify", session.verify(&c).map(Answer::Verify)),
            };
            let took_us = start.elapsed().as_micros().try_into().unwrap_or(u32::MAX);
            let result = match result {
                Ok(a) => {
                    info!("xsm3: {} answered in {} us", name, took_us);
                    Ok(a)
                }
                Err(e) => {
                    warn!("xsm3: {} refused: {}", name, defmt::Display2Format(&e));
                    Err(material::refusal(e))
                }
            };
            EXCHANGE.lock(|e| e.borrow_mut().finish(work.ticket, result, took_us));
        }
    }
}
