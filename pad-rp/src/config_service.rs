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
//!
//! **The system layer** (configuration §7.4, [`crate::layer`]): core 0's
//! `SystemKeys` opens it and sends the neutral report; each pass that
//! opens it or presses a key in it calls [`layer_pass`] (an atomic and
//! the wake signal, only on those passes). The service runs
//! [`Layer::press`] on the RAM config and carries out the outcome: a
//! save, a profile switch, a restart in another mode ([`crate::restart`]),
//! the close (core 0 reads [`layer_close`] while the layer is open). The
//! screen reads the layer's page, labels and message from
//! [`layer_view`].
//!
//! **The menu** (part G, [`crate::menu`]): its keys come the same way.
//! Two things are the service's own: the LEDs entry's brightness preview
//! goes into the snapshot in place of the setting (the lights show it),
//! and while A1 is held on the BOOTSEL confirmation the service wakes
//! each [`HOLD_TICK_MS`] and reads A1 from the snapshot (core 0 sends no
//! releases); the hold ends in [`restart::bootsel`].

use crate::config::{self, Config, Issue, Part, Runtime};
use crate::handoff::Handoff;
use crate::layer::{self, Ctx, Labels, Layer, Message, Outcome, Page};
use crate::menu::Menu;
use crate::mode::Mode;
use crate::snapshot::{self, ConfigView, Name, ScreenStyle};
use crate::{board, restart, storage};
use core::cell::{Cell, RefCell};
use core::sync::atomic::Ordering;
use defmt::{Display2Format, info, warn};
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant, Timer, with_timeout};
use pad_config::{MAX_PROFILES, MAX_SECTION_LEN, SectionId, Sidebar};
use pad_core::KeyPass;
use pad_screen::themes;
// `swap` and `fetch_or` on the M0+: portable-atomic, over the critical
// section.
use portable_atomic::{AtomicBool, AtomicU8, AtomicU32};

const NO_SLOT: u8 = u8::MAX;
const SAVE: u8 = 1;
const SAVE_FORCED: u8 = 2;

/// While A1 is held on the menu's BOOTSEL confirmation, the service
/// looks at it this often.
const HOLD_TICK_MS: u64 = 20;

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

// --- the system layer ---------------------------------------------------

static LAYER_OPENED: AtomicBool = AtomicBool::new(false);
/// The pins pressed in the layer since the service last looked.
static LAYER_PRESSES: AtomicU32 = AtomicU32::new(0);
static LAYER_CLOSE: AtomicBool = AtomicBool::new(false);

/// Core 0, each pass: hands an opening of the layer and the keys pressed
/// in it to the service. Two compares on a pass with neither.
#[inline(always)]
pub fn layer_pass(pass: &KeyPass) {
    if pass.opened.is_some() {
        LAYER_CLOSE.store(false, Ordering::Relaxed);
        LAYER_OPENED.store(true, Ordering::Release);
        WAKE.signal(());
    }
    if pass.presses.0 != 0 {
        LAYER_PRESSES.fetch_or(pass.presses.0 as u32, Ordering::Release);
        WAKE.signal(());
    }
}

/// Core 0, each pass while the layer is open: the service closed it.
#[inline(always)]
pub fn layer_close() -> bool {
    LAYER_CLOSE.load(Ordering::Acquire) && LAYER_CLOSE.swap(false, Ordering::Relaxed)
}

/// What the screen shows of the layer.
#[derive(Clone, Copy)]
pub struct LayerView {
    /// `None`: closed (the main screen).
    pub page: Option<Page>,
    pub labels: Labels,
    /// A message, until `until_ms` (`Instant` ms).
    pub message: Option<Message>,
    pub until_ms: u64,
    /// The menu's page and cursor, and the default mode (its list shows
    /// it; the snapshot has not).
    pub menu: Menu,
    pub default_mode: Mode,
}

static LAYER_VIEW: Mutex<CriticalSectionRawMutex, Cell<LayerView>> = Mutex::new(Cell::new(LayerView {
    page: None,
    labels: Labels::NONE,
    message: None,
    until_ms: 0,
    menu: Menu::new(),
    default_mode: Mode::XInput,
}));

/// The screen's read, each frame.
pub fn layer_view() -> LayerView {
    LAYER_VIEW.lock(Cell::get)
}

/// The theme IDs of this build, in order (the theme key cycles them).
fn theme_ids() -> heapless::Vec<&'static str, 16> {
    themes::THEMES.iter().map(|t| t.id).take(16).collect()
}

/// The model key wired to GPIO `gpio`.
fn key_at(gpio: u32) -> Option<pad_boards::KeyId> {
    board::MODEL.keys.iter().find(|k| u32::from(k.gpio) == gpio).map(|k| k.id)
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

/// The screen's theme and its options from the global settings: a theme
/// that this build does not have is the default one.
fn screen_style(cfg: &Config) -> ScreenStyle {
    let g = &cfg.global;
    let default = themes::default_theme().map_or("", |t| t.id);
    let at = |id: &str| themes::THEMES.iter().position(|t| t.id == id);
    let theme = at(g.theme.as_str()).or_else(|| at(default)).unwrap_or(0) as u8;
    ScreenStyle { theme, inverted_bar: g.inverted_bar, icons: g.sidebar.map(|s| s == Sidebar::Icons) }
}

/// Publishes the config part of the snapshot; `brightness`: the menu's
/// preview, shown in place of the setting.
fn publish(cfg: &Config, settings: pad_core::Settings, running: Mode, brightness: Option<u8>) {
    let view = ConfigView {
        slot: cfg.slot,
        name: Name::new(cfg.meta.name.as_str()),
        settings,
        generation: cfg.generation(),
        unsaved: cfg.unsaved(),
        pending_mode: config::pending_mode(&cfg.profile, running),
        led_brightness: brightness.unwrap_or(cfg.global.led_brightness),
        style: screen_style(cfg),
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

/// Saves the changed sections; false if one of them was not saved.
async fn save(cfg: &mut Config, force: bool, buf: &mut [u8; MAX_SECTION_LEN]) -> bool {
    let parts: heapless::Vec<Part, 3> = cfg.unsaved_parts().collect();
    let mut all = true;
    for part in parts {
        match cfg.encode(part, buf, force) {
            Ok((key, n, generation)) => match storage::save(key, &buf[..n]).await {
                Ok(()) => cfg.saved(part, generation),
                Err(e) => {
                    all = false;
                    warn!("config: save of key {:#x}: {}", key, e)
                }
            },
            Err(config::SaveError::NewerConfig) => {
                all = false;
                warn!("config: {} is from a newer firmware: not saved", Display2Format(&cfg.section(part).path()))
            }
            Err(config::SaveError::Codec) => {
                all = false;
                warn!("config: {} does not encode", Display2Format(&cfg.section(part).path()))
            }
        }
    }
    all
}

/// The service's state besides the config.
struct State {
    running: Mode,
    settings: pad_core::Settings,
    layer: Layer,
    message: Option<Message>,
    until_ms: u64,
}

impl State {
    fn show(&mut self, m: Message) {
        self.message = Some(m);
        self.until_ms = Instant::now().as_millis() + u64::from(layer::MESSAGE_MS);
    }

    /// Carries out a key's outcome: save, switch, restart, close.
    async fn carry_out(&mut self, cfg: &mut Config, out: Outcome, buf: &mut [u8; MAX_SECTION_LEN]) {
        if out.changed {
            let rt = cfg.runtime(&board::MODEL, self.running);
            self.settings = rt.settings;
            post_runtime(rt);
        }
        if let Some(m) = out.message {
            self.show(m);
        }
        if out.save {
            let ok = save(cfg, false, buf).await;
            self.show(if ok { Message::Saved } else { Message::NotSaved });
        }
        if let Some(slot) = out.switch {
            switch(cfg, slot, self.running, buf).await;
            self.settings = cfg.runtime(&board::MODEL, self.running).settings;
        }
        if let Some(r) = out.restart {
            // No flash step may run into the reset.
            while storage::busy() {
                Timer::after_millis(1).await;
            }
            info!("config: restart in {}", r.mode.name());
            restart::restart(cfg, Handoff { mode: r.mode, slot: cfg.slot, picked: r.picked });
        }
        if out.bootsel {
            while storage::busy() {
                Timer::after_millis(1).await;
            }
            info!("config: BOOTSEL from the menu");
            restart::bootsel();
        }
        if out.close {
            LAYER_CLOSE.store(true, Ordering::Release);
        }
    }

    fn publish_layer(&self, cfg: &Config, ctx: &Ctx) {
        let view = LayerView {
            page: self.layer.page,
            labels: self.layer.labels(cfg, ctx),
            message: self.message,
            until_ms: self.until_ms,
            menu: self.layer.menu,
            default_mode: config::mode_of(cfg.global.default_mode),
        };
        LAYER_VIEW.lock(|v| v.set(view));
    }
}

/// Core 1: owns the config after boot. `running` is the mode of this
/// plug-in.
#[embassy_executor::task]
pub async fn run(mut cfg: Config, running: Mode) {
    let mut buf = [0u8; MAX_SECTION_LEN];
    let themes = theme_ids();
    let ctx = Ctx { model: &board::MODEL, running, themes: &themes };
    let mut st = State {
        running,
        settings: cfg.runtime(&board::MODEL, running).settings,
        layer: Layer::new(),
        message: None,
        until_ms: 0,
    };
    publish(&cfg, st.settings, running, None);
    loop {
        if st.layer.holding() {
            let _ = with_timeout(Duration::from_millis(HOLD_TICK_MS), WAKE.wait()).await;
        } else {
            WAKE.wait().await;
        }
        if LAYER_OPENED.swap(false, Ordering::Acquire) {
            st.layer.open();
        }
        let mut presses = LAYER_PRESSES.swap(0, Ordering::Acquire);
        if !st.layer.is_open() {
            presses = 0;
        }
        while presses != 0 {
            let gpio = presses.trailing_zeros();
            presses &= presses - 1;
            let Some(key) = key_at(gpio) else { continue };
            let out = st.layer.press(key, &mut cfg, &ctx);
            st.carry_out(&mut cfg, out, &mut buf).await;
        }
        if st.layer.holding() {
            let a1 = snapshot::read().pins.is_pressed(usize::from(board::gpio(layer::MENU)));
            let out = st.layer.menu_tick(Instant::now().as_millis(), a1);
            st.carry_out(&mut cfg, out, &mut buf).await;
        }
        let slot = SWITCH_TO.swap(NO_SLOT, Ordering::Relaxed);
        if slot != NO_SLOT {
            switch(&mut cfg, slot, running, &mut buf).await;
            st.settings = cfg.runtime(&board::MODEL, running).settings;
        }
        if let r @ 1.. = SAVE_REQUEST.swap(0, Ordering::Relaxed) {
            save(&mut cfg, r == SAVE_FORCED, &mut buf).await;
        }
        st.publish_layer(&cfg, &ctx);
        publish(&cfg, st.settings, running, st.layer.preview_brightness());
    }
}
