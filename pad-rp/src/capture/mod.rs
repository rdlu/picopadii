//! The capture proxy, stage 1 (2026-11-11; docs/m6-plan.md, "The capture
//! proxy"): the pad records what a USB host does to its device side, so
//! the owner can plug it into a Switch, then into the PC, and read the
//! log (`padctl capture get`). In every device mode since the second
//! step (2026-11-11, configuration §7.2.3).
//!
//! **Arming** ([`crate::profile::capture_armed`]), at a plug-in only and
//! never in learn mode: L3 (the key above X) held, with a boot key or
//! alone; or the arm marker on the flash ([`run_arm`]: `ArmCapture`, the
//! menu's Maintenance → Capture). `main` erases the capture log's flash
//! before the USB starts ([`erase_at_boot`]), so a new capture overwrites
//! the last one, the marker goes, and the save later needs no erase. Then
//! [`arm`] gives the recorder the mode's stream reports.
//!
//! **Recording** (core 0, in the USB path): [`driver`] wraps the
//! embassy-rp USB driver. Each SETUP packet, each EP0 data stage, each
//! packet on the other endpoints and each bus event goes into the RAM log
//! ([`LOG`], padii-proto's `capture::Recorder`): an atomic load when no
//! capture is armed; else a short lock and a copy of at most 72 bytes.
//! No flash, no wait, no allocation. The clock is µs since the boot.
//!
//! **The stop and the save** ([`run`], core 1): the recording stops when
//! the log is full, [`STOP_AFTER_CONFIGURED_MS`] after the host's first
//! `SET_CONFIGURATION` (in a proxy boot: its last one), or [`STOP_UNCONFIGURED_MS`] after the boot with
//! no configuration. Core 1 then computes the CRC in steps and asks core
//! 0's storage task to program the log ([`run_write`], one flash page a
//! step, page 0 with the header last), as every settings save does: the
//! input loop runs between two steps. The OLED shows the state
//! ([`line`]).
//!
//! **The proxy** (stage 2, 2026-11-11; `crate::proxy`): in a proxy boot
//! core 1's host task also records the host port ([`host_event`],
//! [`host_setup`], [`host_out`], [`host_input`]), on the same clock. The
//! log has `FLAG_PROXY`.
//!
//! **Reading** ([`saved`]): the channel's `GetCapture` reads the log from
//! the memory-mapped flash; `ClearCapture` erases it ([`run_erase`]).
//! While the capture of this boot is not saved yet, the flash has no
//! log, and `CaptureData.recording` gives its entries
//! ([`unsaved_entries`]).
//!
//! **The arm marker** ([`MARKER_AT`]): the last flash page of the area.
//! The log never reaches it, so the marker and the last log stay side by
//! side until the next plug-in.

pub mod driver;

use crate::storage::{self, StepFlash};
use core::cell::RefCell;
use core::ops::Range;
use core::sync::atomic::Ordering;
use defmt::{info, warn};
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use embassy_time::{Instant, Timer};
use embedded_storage_async::nor_flash::NorFlash;
use padii_proto::capture::{self as log, Event, HEADER_LEN, MARKER_PAGE_LEN, Recorder, Side, Stop, Stream};
use portable_atomic::{AtomicBool, AtomicU8, AtomicU64};

/// The RAM log and its flash area: 32 KB. The enumeration and the Switch
/// Pro handshake take about 4 KB; each later OUT report (a rumble) about
/// 30 bytes with the count of the stream reports before it. The RP2040's
/// RAM has room (bss about 119 KB of 256 KB before it).
pub const LOG_LEN: usize = 32 * 1024;

/// The recording stops this long after the host's first
/// `SET_CONFIGURATION` (owner's round: connect, then play about 30 s).
pub const STOP_AFTER_CONFIGURED_MS: u64 = 30_000;
/// The recording stops this long after the boot when the host never
/// configures the pad.
pub const STOP_UNCONFIGURED_MS: u64 = 60_000;

/// The flash page: one program step.
const PAGE: usize = 256;
const XIP_BASE: u32 = 0x1000_0000;
const _: () = assert!(PAGE == MARKER_PAGE_LEN);

/// The RAM log: the area less the marker's page (32 512 bytes).
const RAM_LEN: usize = LOG_LEN - MARKER_PAGE_LEN;

/// The capture log's flash, as offsets from the flash start: the
/// [`LOG_LEN`] bytes right below the image region.
pub const REGION: Range<u32> = {
    let end = crate::images::REGION.start;
    end - LOG_LEN as u32..end
};

// The CAPTURE region of the memory layout (build.rs reads it).
include!(concat!(env!("OUT_DIR"), "/capture_region.rs"));

const _: () = assert!(
    LINKER_CAPTURE.0 == XIP_BASE + REGION.start && LINKER_CAPTURE.1 == REGION.end - REGION.start,
    "memory-*.x CAPTURE is not capture::REGION"
);
#[cfg(not(feature = "rp235x"))]
const _: () = assert!(REGION.start == 0x1D_8000);

/// The arm marker's page, the area's last.
pub const MARKER_AT: u32 = REGION.end - PAGE as u32;
const _: () = assert!(REGION.start.is_multiple_of(padii_store::SECTOR) && LOG_LEN.is_multiple_of(PAGE));

/// The RAM log. Core 0 writes it in the USB path; core 1 reads its
/// counts for the OLED and seals it; core 0's storage task programs it.
/// Each lock is short: one entry, or one page's copy.
static LOG: Mutex<CriticalSectionRawMutex, RefCell<Recorder<RAM_LEN>>> = Mutex::new(RefCell::new(Recorder::new()));

/// What the capture does now.
#[derive(Clone, Copy, PartialEq, Eq, Debug, defmt::Format)]
#[repr(u8)]
pub enum State {
    /// No capture in this boot.
    Off,
    Recording,
    /// Stopped: the save runs.
    Saving,
    Saved,
    /// The save failed.
    Failed,
}

static STATE: AtomicU8 = AtomicU8::new(State::Off as u8);
/// When the host first configured the pad (in a proxy boot: last
/// configured it): ms since the boot, plus 1. 0: not yet.
static CONFIGURED_AT: AtomicU64 = AtomicU64::new(0);
/// The capture area is erased (at the arming, or by a clear). The
/// marker's page may hold the marker.
static ERASED: AtomicBool = AtomicBool::new(false);
/// The arm marker is on the flash: the next plug-in records.
static ARMED_NEXT: AtomicBool = AtomicBool::new(false);
/// The capture proxy runs (stage 2): the host port's entries go into the
/// log too.
static HOST_SIDE: AtomicBool = AtomicBool::new(false);

/// The arm marker is on the flash (the channel's `CaptureData.armed`,
/// the menu, the OLED).
pub fn armed_next() -> bool {
    ARMED_NEXT.load(Ordering::Relaxed)
}

/// The marker page's bytes, from the memory-mapped flash.
fn marker_page() -> &'static [u8] {
    // SAFETY: the address is the last page of the CAPTURE region of the
    // memory layout (the checks above), which the XIP maps read-only for
    // the whole run. Nothing links there.
    unsafe { core::slice::from_raw_parts((XIP_BASE + MARKER_AT) as *const u8, PAGE) }
}

/// Core 0, at boot before the USB and core 1 start: the arm marker is on
/// the flash. Notes it for [`armed_next`]; the arming erases it.
pub fn marker_at_boot() -> bool {
    let on = log::is_arm_marker(marker_page());
    ARMED_NEXT.store(on, Ordering::Relaxed);
    on
}

pub fn state() -> State {
    match STATE.load(Ordering::Relaxed) {
        1 => State::Recording,
        2 => State::Saving,
        3 => State::Saved,
        4 => State::Failed,
        _ => State::Off,
    }
}

fn set_state(s: State) {
    STATE.store(s as u8, Ordering::Relaxed);
}

/// A capture is recording: the one check in the USB path.
#[inline(always)]
fn recording() -> bool {
    STATE.load(Ordering::Relaxed) == State::Recording as u8
}

/// The time of an entry: µs since the boot, as the log keeps it (it
/// wraps after about 71 minutes).
fn now_us() -> u32 {
    Instant::now().as_micros() as u32
}

/// The host port's stream reports in a capture of the proxy: the full
/// reports `0x30` of a Switch Pro device on IN 1.
const HOST_STREAMS: [Stream; 1] = [Stream { ep: 0x81, id: Some(0x30) }];

/// Starts the recording (core 0, before the USB starts), with `mode`'s
/// stream reports. The log of the `xsm3` build has its flag: it can hold
/// the console's XSM3 challenges. With `proxy` (stage 2) the host port's
/// entries go in too, and the log has [`log::FLAG_PROXY`].
pub fn arm(mode: crate::mode::Mode, proxy: bool) {
    info!("capture: armed in {}, proxy {}", mode.name(), proxy);
    let mut flags = if cfg!(feature = "xsm3") { log::FLAG_XSM3 } else { 0 };
    if proxy {
        flags |= log::FLAG_PROXY;
    }
    LOG.lock(|l| {
        let mut l = l.borrow_mut();
        l.set_streams(mode.streams());
        l.set_side_streams(Side::Host, if proxy { &HOST_STREAMS } else { &[] });
        l.set_flags(flags);
    });
    HOST_SIDE.store(proxy, Ordering::Relaxed);
    set_state(State::Recording);
}

/// Core 0, at boot before the USB and core 1 start: erases the capture
/// area (8 sector erases, about 0.4 s). The save then programs only.
pub async fn erase_at_boot(flash: &mut StepFlash) {
    if let Err(e) = run_erase(flash).await {
        warn!("capture: erase at boot: {}", defmt::Debug2Format(&e));
    }
}

// --- the USB path (core 0) ----------------------------------------------------

pub fn event(e: Event) {
    if !recording() {
        return;
    }
    if e == Event::Configured {
        let now = Instant::now().as_millis() + 1;
        if HOST_SIDE.load(Ordering::Relaxed) {
            // The proxy: each new configuration (a sync on the host port
            // makes the Switch enumerate again) gets its own time.
            CONFIGURED_AT.store(now, Ordering::Relaxed);
        } else {
            let _ = CONFIGURED_AT.compare_exchange(0, now, Ordering::Relaxed, Ordering::Relaxed);
        }
    }
    let t = now_us();
    LOG.lock(|l| l.borrow_mut().event(t, e));
}

pub fn setup(packet: &[u8; 8]) {
    if recording() {
        let t = now_us();
        LOG.lock(|l| l.borrow_mut().setup(t, packet));
    }
}

pub fn out(ep: u8, data: &[u8]) {
    if recording() {
        let t = now_us();
        LOG.lock(|l| l.borrow_mut().out(t, ep, data));
    }
}

pub fn input(ep: u8, data: &[u8]) {
    if recording() {
        let t = now_us();
        LOG.lock(|l| l.borrow_mut().input(t, ep, data));
    }
}

pub fn input_len(ep: u8, len: usize) {
    if recording() {
        let t = now_us();
        LOG.lock(|l| l.borrow_mut().input_len(t, ep, len));
    }
}

// --- the host port (core 1, the proxy) -----------------------------------------

/// The host port's entries are recorded: a capture of the proxy records.
#[inline(always)]
fn host_recording() -> bool {
    HOST_SIDE.load(Ordering::Relaxed) && recording()
}

/// An event of the host port: the attach, the detach, a bus reset, a
/// failed request (`stall`, `abort`).
#[cfg_attr(not(feature = "host-port"), allow(dead_code, reason = "the host task calls it"))]
pub fn host_event(e: Event) {
    if host_recording() {
        let t = now_us();
        LOG.lock(|l| l.borrow_mut().side_event(Side::Host, t, e));
    }
}

/// A SETUP packet that the pad sent on the host port.
#[cfg_attr(not(feature = "host-port"), allow(dead_code, reason = "the host task calls it"))]
pub fn host_setup(packet: &[u8; 8]) {
    if host_recording() {
        let t = now_us();
        LOG.lock(|l| l.borrow_mut().side_setup(Side::Host, t, packet));
    }
}

/// A packet that the pad sent to the device on the host port.
#[cfg_attr(not(feature = "host-port"), allow(dead_code, reason = "the host task calls it"))]
pub fn host_out(ep: u8, data: &[u8]) {
    if host_recording() {
        let t = now_us();
        LOG.lock(|l| l.borrow_mut().side_out(Side::Host, t, ep, data));
    }
}

/// A packet that the pad took from the device on the host port (EP0's
/// IN data stage: `0x80`).
#[cfg_attr(not(feature = "host-port"), allow(dead_code, reason = "the host task calls it"))]
pub fn host_input(ep: u8, data: &[u8]) {
    if host_recording() {
        let t = now_us();
        LOG.lock(|l| l.borrow_mut().side_input(Side::Host, t, ep, data));
    }
}

// --- the stop and the save (core 1) -------------------------------------------

/// Why the recording stops now, if it does.
fn stop_now(full: bool, now_ms: u64) -> Option<Stop> {
    let configured = CONFIGURED_AT.load(Ordering::Relaxed);
    if full {
        Some(Stop::Full)
    } else if configured != 0 && now_ms + 1 >= configured + STOP_AFTER_CONFIGURED_MS {
        Some(Stop::Time)
    } else if configured == 0 && now_ms >= STOP_UNCONFIGURED_MS {
        Some(Stop::NoConfiguration)
    } else {
        None
    }
}

/// Core 1: waits for the stop, seals the log and saves it. Ends at once
/// when no capture is armed.
#[embassy_executor::task]
pub async fn run() {
    if state() != State::Recording {
        return;
    }
    let stop = loop {
        Timer::after_millis(100).await;
        let full = LOG.lock(|l| l.borrow().is_full());
        if let Some(s) = stop_now(full, Instant::now().as_millis()) {
            break s;
        }
    };
    let stop_us = now_us();
    // After this lock core 0 writes nothing more: the steps below read a
    // log that stays the same.
    let (head, used) = LOG.lock(|l| {
        let mut l = l.borrow_mut();
        l.stop();
        (l.head(stop, stop_us), l.bytes().len())
    });
    set_state(State::Saving);
    info!("capture: stopped ({}), {} bytes", stop.name(), used);
    // The CRC in steps of one page, each copy in its own short lock.
    let mut crc = log::crc_start(&head);
    let mut page = [0u8; PAGE];
    let mut at = HEADER_LEN;
    while at < used {
        let n = (used - at).min(PAGE);
        LOG.lock(|l| page[..n].copy_from_slice(&l.borrow().bytes()[at..at + n]));
        crc.update(&page[..n]);
        at += n;
        embassy_futures::yield_now().await;
    }
    LOG.lock(|l| l.borrow_mut().seal(&head, crc.finish()));
    match storage::write_capture(used).await {
        Ok(()) => {
            info!("capture: saved");
            set_state(State::Saved);
        }
        Err(e) => {
            warn!("capture: save: {}", e);
            set_state(State::Failed);
        }
    }
}

/// The entries of this boot's capture while it is not on the flash yet
/// (recording, or its save runs): the channel's `CaptureData.recording`
/// (2026-11-11). `None` with no capture in this boot, or once it is
/// saved or its save failed.
pub fn unsaved_entries() -> Option<u32> {
    match state() {
        State::Recording | State::Saving => Some(LOG.lock(|l| l.borrow().entries())),
        State::Off | State::Saved | State::Failed => None,
    }
}

/// The OLED's mark when the next plug-in records.
pub const NEXT_MARK: &str = "REC next";

/// The OLED's mark while a capture runs, in place of the profile name:
/// `REC 123` (recording, entries), `REC full 123`, `REC save 123`,
/// `REC saved 123`, `REC fail`. With no capture in this boot and the arm
/// marker on the flash: `REC next` (the next plug-in records). `None`:
/// neither.
pub fn line() -> Option<heapless::String<24>> {
    use core::fmt::Write;
    let state = state();
    if state == State::Off {
        let mut s = heapless::String::new();
        return armed_next().then(|| {
            let _ = s.push_str(NEXT_MARK);
            s
        });
    }
    let (entries, full) = LOG.lock(|l| {
        let l = l.borrow();
        (l.entries(), l.is_full())
    });
    let mut s = heapless::String::new();
    let _ = match state {
        State::Off => Ok(()),
        State::Recording if full => write!(s, "REC full {entries}"),
        State::Recording => write!(s, "REC {entries}"),
        State::Saving => write!(s, "REC save {entries}"),
        State::Saved => write!(s, "REC saved {entries}"),
        State::Failed => write!(s, "REC fail"),
    };
    Some(s)
}

// --- the flash (core 0's storage task) ----------------------------------------

/// Core 0 (the storage task): programs the first `used` bytes of the
/// sealed log, one flash page a step, page 0 (the header) last: a power
/// cut before the end leaves no magic. The area was erased at the
/// arming; else it is erased first.
pub async fn run_write(flash: &mut StepFlash, used: usize) -> Result<(), embassy_rp::flash::Error> {
    if !ERASED.load(Ordering::Relaxed) {
        run_erase(flash).await?;
    }
    ERASED.store(false, Ordering::Relaxed);
    let used = used.min(RAM_LEN);
    let mut page = [0u8; PAGE];
    for p in (1..used.div_ceil(PAGE)).chain(core::iter::once(0)) {
        let at = p * PAGE;
        let n = (used - at).min(PAGE);
        LOG.lock(|l| page[..n].copy_from_slice(&l.borrow().bytes()[at..at + n]));
        // `at` is below LOG_LEN (32 KB).
        flash.write(REGION.start + at as u32, &page[..n]).await?;
    }
    Ok(())
}

/// Core 0 (the storage task, or `main` at boot): erases the capture area,
/// the arm marker too.
pub async fn run_erase(flash: &mut StepFlash) -> Result<(), embassy_rp::flash::Error> {
    ERASED.store(false, Ordering::Relaxed);
    ARMED_NEXT.store(false, Ordering::Relaxed);
    flash.erase(REGION.start, REGION.end).await?;
    ERASED.store(true, Ordering::Relaxed);
    Ok(())
}

/// Core 0 (the storage task): writes the arm marker to the area's last
/// page. A page that is not erased (a log of the first firmware, which
/// used the whole area) is erased first, with the whole area. A marker
/// already there stays. The last log stays, and the capture of this boot
/// too: its save never reaches the page.
pub async fn run_arm(flash: &mut StepFlash) -> Result<(), embassy_rp::flash::Error> {
    if log::is_arm_marker(marker_page()) {
        ARMED_NEXT.store(true, Ordering::Relaxed);
        return Ok(());
    }
    if marker_page().iter().any(|&b| b != 0xFF) {
        run_erase(flash).await?;
    }
    flash.write(MARKER_AT, &log::ARM_MARKER).await?;
    ARMED_NEXT.store(log::is_arm_marker(marker_page()), Ordering::Relaxed);
    Ok(())
}

/// The capture log on the flash: its bytes, header too, as far as its
/// header's length says; empty when there is none (no magic, another
/// version, a length past the area). The host checks the CRC. Any core,
/// no flash step: core 0's flash steps stop core 1, and the channel
/// copies the bytes before an await.
pub fn saved() -> &'static [u8] {
    // SAFETY: the address is the CAPTURE region of the memory layout (the
    // checks above), which the XIP maps read-only for the whole run.
    // Nothing links there. Core 0's flash steps change the bytes; a reader
    // copies what it needs between two steps.
    let area: &'static [u8] = unsafe { core::slice::from_raw_parts((XIP_BASE + REGION.start) as *const u8, LOG_LEN) };
    if area[..4] != log::MAGIC || area[4] != log::VERSION {
        return &[];
    }
    let len = u32::from_le_bytes([area[8], area[9], area[10], area[11]]) as usize;
    area.get(..HEADER_LEN.saturating_add(len)).unwrap_or(&[])
}
