//! Core 1's config service (design §6.5, §9.4): it owns the config in
//! RAM ([`Config`]) after boot, switches the active profile, and encodes
//! the sections for a save. The flash work runs on core 0
//! ([`crate::storage`]); the input loop gets the new profile through
//! [`take_runtime`], between two passes.
//!
//! - [`request_profile`]: switch to a slot. The service reads the slot's
//!   name and content (core 0 reads the flash, core 1 decodes and
//!   resolves them, the factory default for a missing or broken one),
//!   makes it the active profile, and hands its `PinMap` and `Settings`
//!   to the input loop. No USB restart: a profile whose mode is not the
//!   running one makes the mode pending (the snapshot's flag).
//! - [`request_save`]: encode each section that differs from the flash,
//!   here on core 1, and hand it to core 0 (`storage::save`), one at a
//!   time. Nothing saves without a request.
//!
//! Both are for the system layer (part E) and the control channel (part
//! C), and any core may call them.

use crate::config::{self, Config, Issue, Part, Runtime};
use crate::mode::Mode;
use crate::snapshot::{self, ConfigView, Name};
use crate::{board, storage};
use core::cell::RefCell;
use core::sync::atomic::{AtomicBool, Ordering};
use defmt::{Display2Format, info, warn};
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use embassy_sync::signal::Signal;
use pad_config::{MAX_PROFILES, MAX_SECTION_LEN, SectionId};
// `swap` on the M0+: portable-atomic, over the critical section.
use portable_atomic::AtomicU8;

const NO_SLOT: u8 = u8::MAX;
const SAVE: u8 = 1;
const SAVE_FORCED: u8 = 2;

static WAKE: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static SWITCH_TO: AtomicU8 = AtomicU8::new(NO_SLOT);
static SAVE_REQUEST: AtomicU8 = AtomicU8::new(0);

/// The runtime of a new active profile, for the input loop.
static RUNTIME: Mutex<CriticalSectionRawMutex, RefCell<Option<Runtime>>> = Mutex::new(RefCell::new(None));
static FRESH: AtomicBool = AtomicBool::new(false);

/// Makes `slot` (0-based) the active profile, as soon as core 1 has read
/// it. A later request before that wins.
#[allow(dead_code)] // The system layer (part E) and the channel (part C).
pub fn request_profile(slot: u8) {
    SWITCH_TO.store(slot, Ordering::Relaxed);
    WAKE.signal(());
}

/// Saves every section that differs from the flash. `force` writes over
/// a record from a newer firmware too (§8.7, rule 5).
#[allow(dead_code)] // The save key (part E) and the channel (part C).
pub fn request_save(force: bool) {
    SAVE_REQUEST.fetch_max(if force { SAVE_FORCED } else { SAVE }, Ordering::Relaxed);
    WAKE.signal(());
}

/// The input loop, each pass: the runtime of a new active profile, once.
/// One atomic load when there is none.
#[inline(always)]
pub fn take_runtime() -> Option<Runtime> {
    if !FRESH.load(Ordering::Acquire) {
        return None;
    }
    RUNTIME.lock(|r| {
        FRESH.store(false, Ordering::Relaxed);
        r.borrow_mut().take()
    })
}

fn post_runtime(runtime: Runtime) {
    RUNTIME.lock(|r| {
        *r.borrow_mut() = Some(runtime);
        FRESH.store(true, Ordering::Release);
    });
}

/// Logs a section that fell back to the factory default.
pub fn log_issue(issue: &Issue) {
    let at = Display2Format(&issue.section.path());
    match issue.fault {
        config::Fault::Read(e) => warn!("config: {}: read failed ({}), factory default", at, e),
        config::Fault::Decode => warn!("config: {}: does not decode, factory default", at),
        config::Fault::Invalid(e) => {
            warn!("config: {}, factory default", Display2Format(&e.named(&board::BOARD)))
        }
    }
}

/// Publishes the config part of the snapshot.
fn publish(cfg: &Config, settings: pad_core::Settings, running: Mode) {
    let view = ConfigView {
        slot: cfg.slot,
        name: Name::new(cfg.meta.name.as_str()),
        settings,
        generation: cfg.generation(),
        unsaved: cfg.unsaved(),
        pending_mode: config::pending_mode(&cfg.profile, running),
    };
    snapshot::publish(|s| s.config = view);
}

/// A section's bytes, read on core 0.
async fn fetch(section: SectionId, buf: &mut [u8; MAX_SECTION_LEN]) -> config::Fetched<'_> {
    let Some(key) = config::key(section) else { return Ok(None) };
    match storage::load(key, buf).await {
        Ok(Some(n)) => Ok(Some(&buf[..n])),
        Ok(None) => Ok(None),
        Err(e) => Err(e),
    }
}

async fn switch(cfg: &mut Config, slot: u8, running: Mode, buf: &mut [u8; MAX_SECTION_LEN]) {
    if slot as usize >= MAX_PROFILES {
        warn!("config: no profile slot {}", slot);
        return;
    }
    let meta = config::meta_from(fetch(SectionId::ProfileMeta(slot), buf).await, slot);
    let profile = config::profile_from(fetch(SectionId::Profile(slot), buf).await, slot, &board::MODEL);
    for issue in [meta.issue, profile.issue].iter().flatten() {
        log_issue(issue);
    }
    cfg.switch(slot, meta, profile);
    post_runtime(cfg.runtime(&board::MODEL, running));
    info!("config: profile {} ({})", slot + 1, cfg.meta.name.as_str());
}

async fn save(cfg: &mut Config, force: bool, buf: &mut [u8; MAX_SECTION_LEN]) {
    let parts: heapless::Vec<Part, 3> = cfg.unsaved_parts().collect();
    for part in parts {
        match cfg.encode(part, buf, force) {
            Ok((key, n, generation)) => match storage::save(key, &buf[..n]).await {
                Ok(()) => cfg.saved(part, generation),
                Err(e) => warn!("config: save of key {:#x}: {}", key, e),
            },
            Err(config::SaveError::NewerConfig) => {
                warn!("config: {} is from a newer firmware: not saved", Display2Format(&cfg.section(part).path()))
            }
            Err(config::SaveError::Codec) => warn!("config: {} does not encode", Display2Format(&cfg.section(part).path())),
        }
    }
}

/// Core 1: owns the config after boot. `running` is the mode of this
/// plug-in.
#[embassy_executor::task]
pub async fn run(mut cfg: Config, running: Mode) {
    let mut buf = [0u8; MAX_SECTION_LEN];
    let mut settings = cfg.runtime(&board::MODEL, running).settings;
    publish(&cfg, settings, running);
    loop {
        WAKE.wait().await;
        let slot = SWITCH_TO.swap(NO_SLOT, Ordering::Relaxed);
        if slot != NO_SLOT {
            switch(&mut cfg, slot, running, &mut buf).await;
            settings = cfg.runtime(&board::MODEL, running).settings;
        }
        match SAVE_REQUEST.swap(0, Ordering::Relaxed) {
            0 => {}
            r => save(&mut cfg, r == SAVE_FORCED, &mut buf).await,
        }
        publish(&cfg, settings, running);
    }
}
