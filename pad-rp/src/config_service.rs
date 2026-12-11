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
//! Both are for the Fn key's layers (part E) and the control channel (part
//! C), and any core may call them.
//!
//! **The Fn key's layers** (configuration §7.4, [`crate::layer`]: the
//! menu, the quick settings, the variant layer, the profiles): core 0's
//! `SystemKeys` opens one and sends the neutral report; each pass that
//! opens it or presses a key in it calls [`layer_pass`] (an atomic and
//! the wake signal, only on those passes). The service runs
//! [`Layer::press`] on the RAM config and carries out the outcome: a
//! save, a profile switch, a restart in another mode ([`crate::restart`]),
//! the close (core 0 reads [`layer_close`] while the layer is open), a
//! variant pick (2026-11-11). It
//! drops a press that is the BOOTSEL hotkey on its way
//! ([`Layer::key_down`]), and closes the layer [`layer::IDLE_CLOSE_MS`]
//! after the last key. The screen reads the layer's page, labels and
//! message from [`layer_view`].
//!
//! **The menu** (part G, [`crate::menu`]): its keys come the same way.
//! Two things are the service's own: the LEDs entry's brightness preview
//! goes into the snapshot in place of the setting (the lights show it),
//! and while Start is held on the BOOTSEL or the factory reset
//! confirmation the service wakes each [`HOLD_TICK_MS`] and reads Start
//! from the snapshot (core 0 sends no releases); the hold ends in
//! [`restart::bootsel`], or in the channel's factory reset path and
//! [`restart::reboot`]. A held direction
//! key repeats the same way (round 14, [`Layer::repeat_tick`]): the
//! service polls the snapshot each [`HOLD_TICK_MS`] while it repeats.
//!
//! **The control channel** (part C, [`crate::channel`]): the USB side
//! copies a request into an inbox and calls [`wake`]; the service does
//! it here, after the layer's keys, on the same config, and the reply
//! goes back through the reply cache. Writes to other slots and to the
//! LED presets wait in the channel's overlay until a save; the save key
//! saves them too. Before each reply, [`channel::serve`] publishes what
//! the direct reads answer from (2026-11-10): a `Status` read after the
//! reply shows the change. After each wake the service publishes them
//! again, and the config events. A request that changed
//! something shows a banner (`PC / applied`, `PC / saved`, ...; owner,
//! 2026-10-27, [`channel::pc_change`]) the same way as a key's message,
//! in the zen states too; the zen state is core 0's and stays as it is.
//!
//! **The shift layer's system actions** (part C): core 0 hands a press
//! of a shift key whose action is a system action to [`shift_pass`];
//! the service runs it on the RAM config ([`layer::shift_press`]).
//! A press of Fn + a key with no shift entry (or `turbo`) comes the same
//! way and toggles the key's turbo (round 12, [`layer::toggle_turbo`]).
//!
//! **The macros** (M7, design §6.4): after each wake the service
//! compares the running profile's macros ([`channel::RunningMacros`])
//! with the ones core 0 has, and hands new ones over ([`post_macros`],
//! [`take_macros`]). The macro keys go with the runtime. A runtime whose
//! macros differ from core 0's first posts no macros, so that the new
//! profile's keys never play the old profile's macros while the new ones
//! load (a flash read on core 0).

use crate::channel::{self, After, Env, FrontLock, RunningMacros, Service, Watch};
use crate::config::{self, Config, Issue, Runtime};
use crate::front::Now;
use crate::handoff::Handoff;
use crate::layer::{self, Banner, Ctx, Labels, Layer, Message, Open, Outcome, Page};
use crate::lights::{self, LightsConfig};
use crate::link::{self, CoreZero, Shared};
use crate::menu::{self, Menu, MenuPage};
use crate::mode::Mode;
use crate::snapshot::{self, ConfigView, Name, ScreenStyle, Text};
use crate::stall::{CONFIG, config as at};
use crate::{board, build_info, lights_input, relay, restart, screen, storage, zen};
use core::cell::{Cell, RefCell};
use core::sync::atomic::Ordering;
use defmt::{Display2Format, info, warn};
use embassy_rp::clocks::RoscRng;
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant, Timer, with_timeout};
use padii_config::{Added, KeyColours, LedChoice, Profile, Rumble, Sidebar};
use padii_core::{KeyPass, MacroPlayer, MacroSet, PinMap};
use padii_screen::themes;
// `swap` and `fetch_or` on the M0+: portable-atomic, over the critical
// section.
use portable_atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64};
use static_cell::{ConstStaticCell, StaticCell};

const NO_SLOT: u8 = u8::MAX;
const SAVE: u8 = 1;
const SAVE_FORCED: u8 = 2;

/// A channel request that takes this long is logged (defmt, the probe).
const SLOW_REQUEST_MS: u64 = 100;

/// While Start is held on the menu's BOOTSEL confirmation, or a menu key
/// repeats (round 14, [`crate::menu::REPEAT_EVERY_MS`]), the service
/// looks at the keys this often.
const HOLD_TICK_MS: u64 = 20;

static WAKE: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static SWITCH_TO: AtomicU8 = AtomicU8::new(NO_SLOT);
static SAVE_REQUEST: AtomicU8 = AtomicU8::new(0);

/// The runtime of a new active profile, for the input loop.
static RUNTIME: Mutex<CriticalSectionRawMutex, RefCell<Option<Runtime>>> = Mutex::new(RefCell::new(None));
static FRESH: AtomicBool = AtomicBool::new(false);

/// Makes `slot` (0-based) the active profile, as soon as core 1 has read
/// it. A later request before that wins.
#[allow(dead_code, reason = "the Fn key's layers (part E) and the channel (part C)")]
pub fn request_profile(slot: u8) {
    SWITCH_TO.store(slot, Ordering::Relaxed);
    WAKE.signal(());
}

/// Saves every section that differs from the flash. `force` writes over
/// a record from a newer firmware too (§8.7, rule 5).
#[allow(dead_code, reason = "the save key (part E) and the channel (part C)")]
pub fn request_save(force: bool) {
    SAVE_REQUEST.fetch_max(if force { SAVE_FORCED } else { SAVE }, Ordering::Relaxed);
    WAKE.signal(());
}

/// Wakes the service: the USB side queued a channel request.
pub fn wake() {
    WAKE.signal(());
}

/// `stall-test`: the service stops at its next wake, and the core 1
/// stall watch fires at the next channel request (design §6.5.1).
#[cfg(feature = "stall-test")]
static STOP_FOR_TEST: AtomicBool = AtomicBool::new(false);

#[cfg(feature = "stall-test")]
pub fn stop_for_test() {
    STOP_FOR_TEST.store(true, Ordering::Relaxed);
    WAKE.signal(());
}

/// The shift keys pressed (GPIO bits) whose action is a system action
/// or a turbo toggle.
static SHIFT_PRESSES: AtomicU64 = AtomicU64::new(0);

/// Core 0, on a pass where a shift key with a system action or a turbo
/// toggle went down (`Runtime::shift_system`, `Runtime::shift_turbo`):
/// the service runs it.
#[inline]
pub fn shift_pass(pins: u64) {
    SHIFT_PRESSES.fetch_or(pins, Ordering::Release);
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

// --- the macros ---------------------------------------------------------

/// The running profile's macros for the input loop (about 1.1 KB, in
/// `.bss`). Core 1 writes them in the lock; core 0 copies them into its
/// player when [`MACROS_FRESH`] is set.
static MACROS: Mutex<CriticalSectionRawMutex, RefCell<MacroSet>> = Mutex::new(RefCell::new(MacroSet::new()));
static MACROS_FRESH: AtomicBool = AtomicBool::new(false);

/// Hands the macros `rec` (`None`: none) to the input loop. The caller
/// decodes the record outside the lock, into the channel service's
/// record ([`channel::Service::running_record`]: never on this stack,
/// design §10.9.1); the lock holds the copy into the set only (128 steps
/// at most).
fn post_macros(rec: Option<&padii_config::MacrosRecord>) {
    MACROS.lock(|m| {
        let mut set = m.borrow_mut();
        match rec {
            Some(r) => r.to_set(&mut set),
            None => set.clear(),
        }
        MACROS_FRESH.store(true, Ordering::Release);
    });
}

/// The input loop, each pass: new macros go into `player` (which stops
/// the macro that plays). One atomic load when there are none.
#[inline(always)]
pub fn take_macros(player: &mut MacroPlayer) {
    if !MACROS_FRESH.load(Ordering::Acquire) {
        return;
    }
    MACROS.lock(|m| {
        MACROS_FRESH.store(false, Ordering::Relaxed);
        player.load(&m.borrow());
    });
}

// --- the Fn key's layers -------------------------------------------------

/// How the layer opened ([`Open::code`]; 0: it did not).
static LAYER_OPENED: AtomicU8 = AtomicU8::new(0);
/// The pins pressed in the layer since the service last looked.
static LAYER_PRESSES: AtomicU32 = AtomicU32::new(0);
static LAYER_CLOSE: AtomicBool = AtomicBool::new(false);

/// Core 0, each pass: hands an opening of the layer and the keys pressed
/// in it to the service. Two compares on a pass with neither.
#[inline(always)]
pub fn layer_pass(pass: &KeyPass) {
    if let Some(how) = pass.opened {
        LAYER_CLOSE.store(false, Ordering::Relaxed);
        LAYER_OPENED.store(Open::of(how).code(), Ordering::Release);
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
    /// A message (a key's, or a host's change) while it lasts.
    pub banner: Banner,
    /// The menu's page and cursor, and the default mode (its list shows
    /// it; the snapshot has not).
    pub menu: Menu,
    pub default_mode: Mode,
    /// The global turbo rate (the menu list's Turbo value).
    pub turbo_rate: u8,
    /// The menu's Profiles page: the active slot, the slots that hold a
    /// profile, their names; its SOCD and D-pad pages: the active
    /// profile's settings as chosen (the snapshot's are for the host).
    pub slot: u8,
    pub present: u16,
    pub names: [Name; padii_config::MAX_PROFILES],
    pub settings: padii_core::Settings,
    /// The active profile's rumble (the menu list's Rumble value: the effect).
    pub rumble: Rumble,
    /// The active profile's merge settings (2026-11-13): the Controller
    /// submenu's values.
    pub added: padii_config::AddedSettings,
    /// The pad's effective name now (the Stats page; Hello's `name`).
    pub pad_name: Text<{ padii_config::EFFECTIVE_NAME_LEN }>,
    /// The running profile's variants (2026-11-11): the variant layer
    /// and the Variant page.
    pub variants: layer::VariantKeys,
}

/// The variants' names that the screen shows (2026-11-11, configuration
/// §7.1.2): "" for a name the service has not read (or no variant). Not
/// in [`LayerView`]: the service fills them in place in their own static
/// ([`variant_names`]), so no 500 B copy is on core 1's stack.
#[derive(Clone, Copy)]
pub struct VariantNames {
    /// The active variant's name: the main screen's bar and the pick's
    /// banner.
    pub active: Text<{ padii_config::VARIANT_NAME_LEN }>,
    /// The short labels of the variant layer's keys: the favourites,
    /// then the recent ones (`layer::FAVOURITE_KEYS`, `RECENT_KEYS`).
    pub keys: [Text<{ padii_config::VARIANT_SHORT_LEN }>; KEY_NAMES],
    /// The Variant page's lines, from its first one shown.
    pub rows: [Text<{ padii_config::VARIANT_NAME_LEN }>; menu::VISIBLE as usize],
}

/// The variant layer's keys with a name: six favourites, two recent.
pub const KEY_NAMES: usize = padii_config::MAX_FAVOURITES + 2;

impl VariantNames {
    pub const NONE: Self =
        Self { active: Text::EMPTY, keys: [Text::EMPTY; KEY_NAMES], rows: [Text::EMPTY; menu::VISIBLE as usize] };
}

/// The IDs whose names the screen needs now: the active variant, the
/// layer's keys, the Variant page's lines from `top` (`None`: the page
/// is closed).
fn wanted_names(v: &layer::VariantKeys, top: Option<u8>) -> heapless::Vec<u8, { channel::NAMES }> {
    let mut ids = heapless::Vec::new();
    let keys = v.favourites.iter().chain(v.recent.iter()).flatten();
    let rows = top.map(|t| v.list().iter().skip(usize::from(t)).take(usize::from(menu::VISIBLE)));
    for &id in v.active.iter().chain(keys).chain(rows.into_iter().flatten()) {
        if !ids.contains(&id) {
            // 1 + 8 + 5 IDs at most: they fit.
            let _ = ids.push(id);
        }
    }
    ids
}

/// The last first row of the Stats or the Credits page
/// (`Ctx::about_last`): the screen counts the rows each time it draws
/// the page; `u8::MAX` before that.
pub static ABOUT_LAST: AtomicU8 = AtomicU8::new(u8::MAX);

static LAYER_VIEW: Mutex<CriticalSectionRawMutex, Cell<LayerView>> = Mutex::new(Cell::new(LayerView {
    page: None,
    labels: Labels::NONE,
    banner: Banner::NONE,
    menu: Menu::new(),
    default_mode: Mode::XInput,
    turbo_rate: padii_config::DEFAULT_TURBO_RATE,
    slot: 0,
    present: 1,
    names: [Name::EMPTY; padii_config::MAX_PROFILES],
    settings: padii_core::Settings::new(),
    rumble: Rumble::DEFAULT,
    added: padii_config::AddedSettings::DEFAULT,
    pad_name: Text::EMPTY,
    variants: layer::VariantKeys::NONE,
}));

static VARIANT_NAMES: Mutex<CriticalSectionRawMutex, RefCell<VariantNames>> =
    Mutex::new(RefCell::new(VariantNames::NONE));

/// The screen's read of the variants' names, each frame.
pub fn variant_names() -> VariantNames {
    VARIANT_NAMES.lock(|n| *n.borrow())
}

/// The screen's read, each frame.
pub fn layer_view() -> LayerView {
    LAYER_VIEW.lock(|v| v.get())
}

/// The theme IDs of this build, in order (the theme key cycles them).
fn theme_ids() -> heapless::Vec<&'static str, 16> {
    themes::THEMES.iter().map(|t| t.id).take(16).collect()
}

/// The model key wired to GPIO `gpio`.
fn key_at(gpio: u32) -> Option<padii_boards::KeyId> {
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
#[inline(never)]
fn publish(cfg: &Config, unsaved: bool, settings: padii_core::Settings, running: Mode, brightness: Option<u8>) {
    let view = ConfigView {
        slot: cfg.slot,
        name: Name::new(cfg.meta.name.as_str()),
        settings,
        generation: cfg.generation(),
        unsaved,
        pending_mode: config::pending_mode(&cfg.profile, running),
        led_brightness: brightness.unwrap_or(cfg.global.led_brightness),
        style: screen_style(cfg),
    };
    snapshot::publish(|s| s.config = view);
}

/// The control channel's state and its reply buffer, about 17.6 KB
/// (the overlay, the staging buffer, the slot index, the game slot).
///
/// A static, not a local of [`run`] (round 11): a task's locals are its
/// future, and embassy builds the future on the spawning stack before it
/// moves it into the task's storage. With these in it, that frame on
/// core 1's stack was 16 292 B, 92 B under `tools/stack-frames.py`'s
/// limit (half of the 32 KB stack).
///
/// One owner: [`StaticCell::init_with`] hands out the only `&mut`, once
/// (a second init panics), and only [`run`] calls it; the config service
/// task is spawned once (its pool has one slot). No `unsafe`. The cell
/// is in `.bss` (a `ConstStaticCell` would be in `.data`: the value has
/// non-zero bytes, the `None` of some options, so 17 KB more flash and
/// a copy at boot), and `init_with` builds the value in place: the
/// task's frame shows no 17 KB temporary (`tools/stack-frames.py`).
struct Channel {
    svc: Service,
    out: [u8; channel::OUT_LEN],
}

static CHANNEL: StaticCell<Channel> = StaticCell::new();

/// The variants' names (about 1.5 KB): a const value, taken once by
/// [`run`], with no copy on the stack.
static NAMES: ConstStaticCell<channel::Names> = ConstStaticCell::new(channel::Names::new());

/// What the lights' theme comes from (M3 part C): a change of one of
/// these makes a new [`LightsConfig`].
#[derive(Clone, PartialEq, Eq)]
struct LightsKey {
    choice: LedChoice,
    /// The hashes of the presets the choice reads (the colours' preset,
    /// and the preset whose old effect runs): a write to one changes the
    /// theme.
    presets: (Option<u32>, Option<u32>),
    pin_map: PinMap,
    rumble: Rumble,
    rumble_speed: u8,
    /// The menu's Rumble page previews (owner, 2026-10-29).
    rumble_preview: bool,
    /// The profile's own key colours that show (field 17).
    key_colours: Option<KeyColours>,
}

/// The service's state besides the config.
struct State {
    running: Mode,
    settings: padii_core::Settings,
    /// The running profile's pin map (the game slot's when it is set).
    pin_map: PinMap,
    /// What the lights run now.
    lights: Option<LightsKey>,
    layer: Layer,
    banner: Banner,
    svc: &'static mut Service,
    /// The variants' names that the screen needs (stage D3).
    names: &'static mut channel::Names,
    /// The channel's reply buffer.
    out: &'static mut [u8; channel::OUT_LEN],
    env: Env,
    storage: CoreZero,
    /// The Hello reply's pad name (2026-11-02): published again after a
    /// rename.
    hello: channel::HelloName,
    hello_info: channel::HelloInfo<'static>,
    /// A relay boot: the mode to go back to when the relay goes off
    /// (`relay.rs`, 2026-11-08).
    relay_back: Option<Mode>,
    /// The global `added` that this boot last acted on.
    added_seen: Added,
    /// The relay's restart that waits for a quiet channel, and when the
    /// change came (ms; 2026-11-09, `relay::restart_wait`).
    relay_restart: Option<(Handoff, u64)>,
    /// The host port's carried session before that restart (2026-11-09,
    /// `relay::restart_step`).
    relay_carry: relay::CarryState,
    /// When the channel served its last request (ms).
    last_request_ms: u64,
    /// The macros that core 0 has (`None`: none posted yet, or a post of
    /// no macros that waits for the real ones).
    macros: Option<RunningMacros>,
}

impl State {
    /// The hand-off of a restart in `mode` for another reason (the menu,
    /// the channel): a relay boot keeps its mode to go back to while the
    /// relay goes on.
    fn handoff(&self, cfg: &Config, mode: Mode, picked: bool) -> Handoff {
        let back = relay::carry_back(cfg.global.added, self.running, self.relay_back, mode);
        Handoff { mode, slot: cfg.slot, picked, back, variant_pick: self.svc.variant_pick() }
    }

    /// After a change (the channel, the menu): hands `added` to the other
    /// cores, and notes the restart that a changed `added` needs
    /// (`relay::restart_for`). Only a change acts: a boot key's mode with
    /// relay saved stays. A change back before the restart drops it.
    fn relay_change(&mut self, cfg: &Config, now_ms: u64) {
        let added = cfg.global.added;
        relay::set_added(added);
        if added == self.added_seen {
            return;
        }
        self.added_seen = added;
        // Core 0 reads `added` when it takes a runtime: the relay turns
        // the macros off (2026-11-10).
        self.post(cfg);
        // Once the carry is asked, the host task has stopped: a change
        // back still restarts (2026-11-09).
        let next = relay::restart_for(added, self.running, self.relay_back, port_on());
        self.relay_restart = relay::restart_after_change(next, self.relay_carry, self.running, self.relay_back)
            .map(|(mode, back)| (Handoff { picked: false, back, ..self.handoff(cfg, mode, false) }, now_ms));
        // Off to merge or relay with no restart: the host port starts now
        // (gate 4, 2026-11-12). With a restart, the next boot starts it.
        if self.relay_restart.is_none() && relay::port_runs(added) {
            start_port();
        }
    }

    /// What the relay's restart does now, if one waits: the quiet channel,
    /// then the carry, then the restart (`relay::restart_step`).
    fn relay_step(&mut self, now_ms: u64) -> Option<relay::RestartStep> {
        let (_, since) = self.relay_restart?;
        if let relay::CarryState::Asked(_) = self.relay_carry
            && carry_done()
        {
            self.relay_carry = relay::CarryState::Done;
        }
        // No carry into a boot with the port off (2026-11-12).
        let session = relay::carries(relay::added(), can_carry());
        let step = relay::restart_step(since, self.last_request_ms, session, self.relay_carry, now_ms);
        Some(step)
    }

    /// The carry before a restart into the firmware for another reason
    /// (the menu, the channel; 2026-11-13, finding M10a of the merge
    /// round): the host port's session goes over the restart as over the
    /// relay's (design §10.3.4). After a reset in a Switch session the
    /// Pro 3 receiver NAKs each data stage at address 0, so a restart with
    /// no carry lost it until a replug. No session (no streaming Switch Pro
    /// device, or the port is off): no wait. The wait is at most
    /// `relay::CARRY_MAX_MS`; the host task runs on this core in the waits.
    async fn carry_first(&mut self) {
        loop {
            let now_ms = Instant::now().as_millis();
            if let relay::CarryState::Asked(_) = self.relay_carry
                && carry_done()
            {
                self.relay_carry = relay::CarryState::Done;
            }
            let session = relay::carries(relay::added(), can_carry());
            match relay::carry_step(session, self.relay_carry, now_ms) {
                relay::RestartStep::Restart => return,
                relay::RestartStep::Carry => {
                    info!("config: the host port's session is carried over the restart");
                    ask_carry();
                    self.relay_carry = relay::CarryState::Asked(now_ms);
                }
                // The host task stops at its next poll: one poll interval.
                relay::RestartStep::Wait(_) => Timer::after_millis(1).await,
            }
        }
    }

    /// The wait in ms before the relay's restart looks again, if one waits.
    fn relay_wait(&mut self, now_ms: u64) -> Option<u64> {
        match self.relay_step(now_ms)? {
            relay::RestartStep::Wait(ms) => Some(ms),
            relay::RestartStep::Carry | relay::RestartStep::Restart => Some(0),
        }
    }

    /// Publishes the Hello reply again if the pad's name changed (only
    /// in a mode with the channel).
    fn publish_hello(&mut self, cfg: &Config) {
        if self.running.has_channel() {
            self.hello.publish(&Shared, &self.env, &self.hello_info, cfg);
        }
    }

    fn show(&mut self, m: Message) {
        self.banner.show(m, Instant::now().as_millis());
    }

    /// A new runtime for the input loop (the game slot's when it is
    /// set), and the actions the events name.
    /// Not inlined: its runtime stays out of the frames of the async
    /// callers on core 1's stack (2026-11-24, the overlay's second call).
    #[inline(never)]
    fn post(&mut self, cfg: &Config) {
        let rt = self.svc.runtime(cfg, &self.env);
        self.settings = rt.settings;
        self.pin_map = rt.pin_map;
        // Other macros: none until [`Self::macros`] loads them, posted
        // before the runtime, so core 0 never runs the new keys with the
        // old macros.
        if self.macros.is_some_and(|m| m != self.svc.running_macros(cfg)) {
            post_macros(None);
            self.macros = None;
        }
        post_runtime(rt);
        link::set_actions(channel::Actions::of(
            self.svc.running_profile(cfg, &board::MODEL),
            &board::MODEL,
            self.running,
        ));
    }

    /// Hands the lights a new [`LightsConfig`] when the effect, the
    /// colours, a preset they read, the pin map, the rumble effect,
    /// `rumble_speed` or the Rumble page's preview changed
    /// (M3 part C; round 18: the effect and the colours are two
    /// choices): after each wake, so every path that changes one (a
    /// switch, an `Apply`, a preset write, the menu and its preview, a
    /// quick function) is seen. A preset is read (the overlay first) only
    /// then.
    async fn lights(&mut self, cfg: &Config) {
        let svc = &*self.svc;
        let profile = svc.profile(cfg);
        let preview = self.layer.preview_leds();
        let choice = lights_input::led_choice(&cfg.global, preview, profile, |n| svc.preset_hash(n).is_some());
        let (colours_slot, effect_slot) = (choice.colours.preset(), choice.effect.preset());
        let presets = (colours_slot.and_then(|n| svc.preset_hash(n)), effect_slot.and_then(|n| svc.preset_hash(n)));
        let (rumble, rumble_speed, rumble_preview) = lights_input::rumble_choice(profile, self.layer.preview_rumble());
        let key_colours = lights_input::key_colours(&cfg.global, preview, profile).cloned();
        let key =
            LightsKey { choice, presets, pin_map: self.pin_map, rumble, rumble_speed, rumble_preview, key_colours };
        if self.lights.as_ref() == Some(&key) {
            return;
        }
        let preset = match colours_slot {
            Some(n) => self.svc.load_preset(&mut self.storage, &self.env, n).await,
            None => None,
        };
        if let (Some(n), None) = (colours_slot, &preset) {
            warn!("lights: preset {} does not resolve, the default colours", n + 1);
        }
        // A preset's old effect (a value from before round 18).
        let old_effect = match effect_slot {
            Some(n) if Some(n) == colours_slot => preset.as_ref().and_then(|p| p.old_effect),
            Some(n) => self.svc.load_preset(&mut self.storage, &self.env, n).await.and_then(|p| p.old_effect),
            None => None,
        };
        let effect = choice.effect.with_preset(old_effect);
        lights::set_config(LightsConfig {
            effect,
            colours: choice.colours,
            preset,
            key_colours: key.key_colours.clone(),
            pin_map: key.pin_map,
            rumble: key.rumble,
            rumble_speed: key.rumble_speed,
            rumble_preview: key.rumble_preview,
        });
        self.lights = Some(key);
    }

    /// Hands core 0 the running profile's macros when they are not the
    /// ones it has: after each wake, as [`Self::lights`]. A stored slot's
    /// are a flash read (on core 0) when the overlay does not hold them.
    ///
    /// A profile with a `variants` list (2026-11-11, configuration
    /// §7.1.2): the active variant's macros, read from the variants area.
    /// A pick, a write or a delete of the variant, a switch and a restart
    /// change [`RunningMacros`], so they post again. Call
    /// [`Service::refresh_variants`] first: it learns the variant's hash.
    async fn macros(&mut self, cfg: &Config) {
        let want = self.svc.running_macros(cfg);
        if self.macros == Some(want) {
            return;
        }
        let mut buf = [0u8; padii_config::MAX_SECTION_LEN];
        let n = self.svc.running_macros_bytes(cfg, want, &mut self.storage, &mut buf).await;
        let laid = self.svc.layout_of();
        post_macros(self.svc.running_record(want, &buf[..n]));
        self.macros = Some(want);
        // The variant's key map overlay (2026-11-24): the same bytes give
        // it, so core 0 gets the runtime again when it changed.
        if self.svc.layout_of() != laid {
            self.post(cfg);
        }
    }

    async fn switch(&mut self, cfg: &mut Config, slot: u8) {
        if slot as usize >= padii_config::MAX_PROFILES {
            warn!("config: no profile slot {}", slot);
            return;
        }
        self.svc.switch(cfg, &self.env, &mut self.storage, slot).await;
        self.post(cfg);
        info!("config: profile {} ({})", slot + 1, cfg.meta.name.as_str());
    }

    /// Saves the RAM config (the channel's overlay too); false if a part
    /// was not saved.
    async fn save(&mut self, cfg: &mut Config, force: bool) -> bool {
        match self.svc.save_local(cfg, &self.env, &mut self.storage, force).await {
            Ok(()) => true,
            Err(e) => {
                warn!("config: save: {}", Display2Format(&e));
                false
            }
        }
    }

    /// Carries out a key's outcome: save, switch, restart, close. A change
    /// from the pad's keys stops the game slot.
    async fn carry_out(&mut self, cfg: &mut Config, out: Outcome) {
        if out.changed {
            self.svc.clear_game();
            self.post(cfg);
        }
        if let Some(z) = out.zen {
            zen::request(z);
        }
        // The Controller Test page's buzz (2026-11-08): the host task's
        // state, on this core. A build with no host port has no such page.
        #[cfg(feature = "host-port")]
        if out.buzz {
            crate::host_port::buzz();
        }
        if let Some(m) = out.message {
            self.show(m);
        }
        // The variant layer and the Variant page (2026-11-11): a pick in
        // RAM, as `SelectVariant`. The macros follow after this wake.
        if let Some(id) = out.variant
            && !self.svc.pick_variant(cfg, id)
        {
            warn!("config: variant {} is not in the running profile's list", id);
        }
        // The menu's Capture page (2026-11-11): the arm marker, through
        // core 0's storage task. The page shows the result
        // (`capture::armed_next`).
        if out.arm_capture {
            match storage::arm_capture().await {
                Ok(()) => info!("config: capture armed for the next plug-in"),
                Err(e) => warn!("config: capture arm: {}", e),
            }
        }
        if out.save {
            let ok = self.save(cfg, false).await;
            self.show(if ok { Message::Saved } else { Message::NotSaved });
        }
        if let Some(slot) = out.switch {
            self.switch(cfg, slot).await;
        }
        if let Some(r) = out.restart {
            self.carry_first().await;
            idle().await;
            info!("config: restart in {}", r.mode.name());
            restart::restart(cfg, self.svc.game(), self.handoff(cfg, r.mode, r.picked));
        }
        if out.bootsel {
            idle().await;
            info!("config: BOOTSEL from the menu");
            restart::bootsel();
        }
        if out.factory_reset {
            self.factory_reset().await;
        }
        if out.close {
            LAYER_CLOSE.store(true, Ordering::Release);
        }
    }

    /// The menu's factory reset (owner, 2026-11-05): the channel's
    /// `FactoryReset` path ([`Service::factory_reset`]), then the reset
    /// with no hand-off, as `After::Reboot`. Core 0 keeps the layer open
    /// meanwhile (the neutral report). A format that fails shows a
    /// banner, and the pad runs on with its RAM config; the caller then
    /// closes the layer.
    async fn factory_reset(&mut self) {
        self.show(Message::FactoryReset { failed: false });
        info!("config: factory reset from the menu");
        if let Err(e) = self.svc.factory_reset(&mut self.storage).await {
            warn!("config: factory reset: {}", e);
            self.show(Message::FactoryReset { failed: true });
            return;
        }
        idle().await;
        restart::reboot();
    }

    /// Not inlined: the view (about 2 KB) stays out of the task's frame on
    /// core 1's stack, under the channel's calls (2026-11-11).
    #[inline(never)]
    fn publish_layer(&self, cfg: &Config, ctx: &Ctx) {
        let view = LayerView {
            page: self.layer.page,
            labels: self.layer.labels(cfg, ctx),
            banner: self.banner,
            menu: self.layer.menu,
            default_mode: config::mode_of(cfg.global.default_mode),
            turbo_rate: cfg.global.turbo_rate,
            slot: cfg.slot,
            present: ctx.present,
            names: core::array::from_fn(|s| Name::new(self.svc.slot_name(cfg, s as u8))),
            settings: cfg.profile.settings,
            rumble: cfg.profile.rumble,
            added: cfg.profile.added,
            pad_name: Text::new(&padii_config::effective_name(&cfg.global.name, &board::MODEL, &storage::unique_id())),
            variants: self.layer.variants,
        };
        LAYER_VIEW.lock(|v| v.set(view));
    }

    /// The Variant page's first line shown, while it shows.
    fn variant_page_top(&self) -> Option<u8> {
        match (self.layer.page, self.layer.menu.page) {
            (Some(Page::Menu), MenuPage::Variants { top, .. }) => Some(top),
            _ => None,
        }
    }

    /// Reads the names that the screen needs now (stage D3).
    async fn learn_names(&mut self) {
        let ids = wanted_names(&self.layer.variants, self.variant_page_top());
        self.svc.learn_variant_names(&mut self.storage, &ids, self.names).await;
    }

    /// Publishes the names that the screen shows, written in place in
    /// their static. Not inlined: its frame is not under the task's.
    #[inline(never)]
    fn publish_names(&self) {
        VARIANT_NAMES.lock(|n| self.fill_names(&mut n.borrow_mut()));
    }

    /// The names of [`VariantNames`] from the service's names.
    fn fill_names(&self, out: &mut VariantNames) {
        let v = &self.layer.variants;
        let name = |id: Option<u8>| id.and_then(|i| self.names.get(i)).map_or("", |n| n.0);
        let label = |id: Option<u8>| id.and_then(|i| self.names.get(i)).map_or("", |n| n.1);
        let keys = v.favourites.iter().chain(v.recent.iter());
        *out = VariantNames::NONE;
        out.active = Text::new(name(v.active));
        for (t, id) in out.keys.iter_mut().zip(keys) {
            *t = Text::new(label(*id));
        }
        if let Some(top) = self.variant_page_top() {
            let rows = v.list().iter().skip(usize::from(top));
            for (t, id) in out.rows.iter_mut().zip(rows) {
                *t = Text::new(name(Some(*id)));
            }
        }
    }

    /// The channel's requests that wait, one at a time; then what a
    /// request asked for after its reply (a restart).
    async fn serve(&mut self, cfg: &mut Config) {
        let mut after = After::Nothing;
        loop {
            let snap = snapshot::read();
            let now = Now {
                uptime_ms: Instant::now().as_millis(),
                pins: snap.pins.0 as u32,
                buttons: snap.buttons.0,
                dpad: snap.dpad.0,
            };
            let random = || RoscRng.next_u32();
            let start = Instant::now();
            // `serve` publishes what the direct reads answer from before
            // the reply (2026-11-10): a `Status` read after the reply
            // shows the change.
            let publish = channel::Publish {
                layer: self.layer.is_open(),
                hello: self.running.has_channel().then_some((&mut self.hello, &self.hello_info)),
            };
            let served =
                channel::serve(&Shared, self.svc, cfg, &self.env, &mut self.storage, &now, random, self.out, publish)
                    .await;
            let Some(s) = served else { break };
            self.last_request_ms = Instant::now().as_millis();
            // A request that kept the host waiting (round 16b: a Revert
            // that read the whole slot index); the probe log shows it.
            let ms = start.elapsed().as_millis();
            if ms >= SLOW_REQUEST_MS {
                info!("channel: seq {} took {} ms (result {})", s.header.seq, ms, s.handled.code);
            }
            link::IN_WAKE.signal(());
            if s.handled.runtime {
                self.post(cfg);
            }
            // A host's change shows on the OLED (2026-10-27), in the zen
            // states too: the screen wakes the panel for the banner.
            if let Some(pc) = s.handled.pc {
                self.show(Message::Pc(pc));
            }
            if s.handled.after != After::Nothing {
                after = s.handled.after;
            }
        }
        // The relay on or off (2026-11-08): a restart once the channel
        // is quiet (2026-11-09): the client's write ends first (its
        // `Save`, its read back), as `relay::restart_wait` says.
        // Since 2026-11-09 the host port's session is carried first
        // (`relay::restart_step`, design §10.3.4).
        let now_ms = Instant::now().as_millis();
        self.relay_change(cfg, now_ms);
        if after == After::Nothing {
            match (self.relay_step(now_ms), self.relay_restart) {
                (Some(relay::RestartStep::Carry), _) => {
                    info!("config: the host port's session is carried over the restart");
                    ask_carry();
                    self.relay_carry = relay::CarryState::Asked(now_ms);
                }
                (Some(relay::RestartStep::Restart), Some((h, _))) => {
                    idle().await;
                    info!("config: restart in {} (relay)", h.mode.name());
                    restart::restart(cfg, self.svc.game(), h);
                }
                (Some(relay::RestartStep::Wait(_) | relay::RestartStep::Restart) | None, _) => {}
            }
            return;
        }
        CONFIG.at(at::AFTER, 0);
        // The reply reaches the host first (it collects it, or the IN
        // endpoint sends it), or 100 ms pass.
        let start = Instant::now();
        while !Shared.with(|f| f.delivered()) && start.elapsed().as_millis() < 100 {
            Timer::after_millis(1).await;
        }
        Timer::after_millis(2).await;
        idle().await;
        match after {
            After::Restart(mode) => {
                self.carry_first().await;
                idle().await;
                info!("config: restart in {} (channel)", mode.name());
                restart::restart(cfg, self.svc.game(), self.handoff(cfg, mode, false));
            }
            After::Bootsel => restart::bootsel(),
            After::Reboot => restart::reboot(),
            After::Nothing => {}
        }
    }
}

/// The host port has a session to carry over the relay's restart
/// (2026-11-09).
#[cfg(feature = "host-port")]
fn can_carry() -> bool {
    crate::host_port::can_carry()
}

/// A build with no host port has no session to carry.
#[cfg(not(feature = "host-port"))]
fn can_carry() -> bool {
    false
}

/// The host port runs in this boot (gate 4, 2026-11-12).
#[cfg(feature = "host-port")]
fn port_on() -> bool {
    crate::host_port::power::on()
}

/// A build with no host port: no port.
#[cfg(not(feature = "host-port"))]
fn port_on() -> bool {
    false
}

/// Starts the host port of this boot, if it does not run.
#[cfg(feature = "host-port")]
fn start_port() {
    crate::host_port::power::start();
}

#[cfg(not(feature = "host-port"))]
fn start_port() {}

#[cfg(feature = "host-port")]
fn ask_carry() {
    crate::host_port::ask_carry();
}

#[cfg(not(feature = "host-port"))]
fn ask_carry() {}

#[cfg(feature = "host-port")]
fn carry_done() -> bool {
    crate::host_port::carry_done()
}

#[cfg(not(feature = "host-port"))]
fn carry_done() -> bool {
    true
}

/// No flash step may run into a reset.
async fn idle() {
    while storage::busy() {
        Timer::after_millis(1).await;
    }
}

/// What the config service starts with: the config of the boot and a
/// restart's game slot. `main` keeps it in a static and gives core 1 a
/// reference. In core 1's closure, it was on core 1's stack three times
/// while core 1 runs (round M, design §10.9.1).
pub struct Boot {
    pub cfg: Config,
    pub game: Option<Profile>,
    /// The restart's variant pick (2026-11-11; `None`: the default).
    pub variant_pick: Option<Option<u8>>,
}

/// Core 1: owns the config after boot. `running` is the mode of this
/// plug-in; `relay_back`, a relay boot's mode to go back to.
#[embassy_executor::task]
pub async fn run(boot: &'static mut Boot, running: Mode, relay_back: Option<Mode>) {
    let cfg = &mut boot.cfg;
    let game = boot.game.take();
    CONFIG.at(at::BOOT, 0);
    let themes = theme_ids();
    // `present` follows the slot index: set again before each use.
    let mut ctx =
        Ctx { model: &board::MODEL, running, themes: &themes, present: 1, zen: zen::wanted(), about_last: u8::MAX };
    let env = Env {
        board: &board::BOARD,
        model: &board::MODEL,
        running,
        vendor: running.descriptors().channel_interface().is_some(),
    };
    let seed = RoscRng.next_u32();
    let Channel { svc, out } = CHANNEL.init_with(|| Channel { svc: Service::new(seed), out: [0; channel::OUT_LEN] });
    // A restart's game slot runs again (decision 2026-10-29); core 0
    // already runs it (`main`).
    svc.restore_game(game);
    svc.restore_variant_pick(boot.variant_pick);
    let runtime = svc.runtime(cfg, &env);
    let mut st = State {
        running,
        settings: runtime.settings,
        pin_map: runtime.pin_map,
        lights: None,
        layer: Layer::new(),
        banner: Banner::NONE,
        svc,
        names: NAMES.take(),
        out,
        env,
        storage: CoreZero,
        hello: channel::HelloName::new(),
        hello_info: channel::HelloInfo { build_id: build_info::BUILD_ID, board_uid: storage::unique_id() },
        relay_back,
        added_seen: cfg.global.added,
        relay_restart: None,
        relay_carry: relay::CarryState::NotAsked,
        last_request_ms: 0,
        macros: None,
    };
    // The lights at once, before the index: a custom preset is not known
    // yet, so its profile shows the fallback until the index is built.
    st.lights(cfg).await;
    // The channel: the slot index (32 reads on core 0), the Hello reply,
    // the model's keys for InputState.
    let start = Instant::now();
    st.svc.boot(&mut st.storage, &env).await;
    // The host task's side of `HostSend` (M6, 2026-11-07).
    #[cfg(feature = "host-port")]
    st.svc.set_host_link(&crate::host_port::LINK);
    info!("channel: slot index in {} ms", start.elapsed().as_millis());
    // The restart's game slot, against the presets in the flash: as
    // `Apply`, a preset that is gone refuses it, so it stops.
    if let Err(e) = st.svc.check_game_presets() {
        warn!("config: game slot dropped after the restart: {}", Display2Format(&e.named(&board::BOARD)));
        st.post(cfg);
    }
    st.lights(cfg).await;
    // The active variant's hash before its macros. The variants area
    // can still be in its open (core 0): the storage task wakes the
    // service after the open, and the next wake posts them.
    st.svc.refresh_variants(cfg, &mut st.storage).await;
    st.macros(cfg).await;
    st.svc.note_active_variant(cfg);
    // The Hello reply (again after a rename: `State::publish_hello`).
    st.publish_hello(cfg);
    if running.has_channel() {
        Shared.with(|f| f.set_keys(board::MODEL.keys.iter().map(|k| (k.gpio, k.id.0))));
    }
    link::set_actions(channel::Actions::of(st.svc.running_profile(cfg, &board::MODEL), &board::MODEL, running));
    channel::publish(&Shared, st.svc, cfg, &env, false);
    screen::game::publish(st.svc.game_active(), st.svc.game_images());
    publish(cfg, st.svc.unsaved(cfg), st.settings, running, None);
    let mut watch = Watch::of(st.svc, cfg, false);
    loop {
        // Each 20 ms while Start is held on BOOTSEL or a menu key repeats;
        // until the idle close while a layer is open; else until a wake.
        let now_ms = Instant::now().as_millis();
        let wait = match (st.layer.holding() || st.layer.repeating(), st.layer.deadline()) {
            (true, _) => Some(HOLD_TICK_MS),
            (false, Some(t)) => Some(t.saturating_sub(now_ms).max(1)),
            (false, None) => None,
        };
        // The relay's restart that waits for a quiet channel.
        let wait = match (wait, st.relay_wait(now_ms).map(|w| w.max(1))) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        CONFIG.at(at::WAIT, 0);
        match wait {
            Some(ms) => {
                let _ = with_timeout(Duration::from_millis(ms), WAKE.wait()).await;
            }
            None => WAKE.wait().await,
        }
        CONFIG.next(at::LAYER);
        #[cfg(feature = "stall-test")]
        if STOP_FOR_TEST.load(Ordering::Relaxed) {
            core::future::pending::<()>().await;
        }
        ctx.present = st.svc.present_mask(cfg);
        ctx.zen = zen::wanted();
        ctx.about_last = ABOUT_LAST.load(Ordering::Relaxed);
        // The running profile's variants for the variant layer's keys.
        st.layer.variants = st.svc.variant_keys(cfg);
        if let Some(to) = Open::from_code(LAYER_OPENED.swap(0, Ordering::Acquire)) {
            st.layer.open(to, Instant::now().as_millis());
        }
        let mut presses = LAYER_PRESSES.swap(0, Ordering::Acquire);
        if !st.layer.is_open() {
            presses = 0;
        }
        if presses != 0 {
            let held = snapshot::read().pins;
            let is_held = |k| board::MODEL.key(k).is_some_and(|k| held.is_pressed(usize::from(k.gpio)));
            while presses != 0 {
                let gpio = presses.trailing_zeros();
                presses &= presses - 1;
                let Some(key) = key_at(gpio) else { continue };
                let out = st.layer.key_down(key, Instant::now().as_millis(), is_held, cfg, &ctx);
                st.carry_out(cfg, out).await;
            }
        }
        if st.layer.repeating() {
            CONFIG.at(at::REPEAT, 0);
            // The held key from the snapshot, as the BOOTSEL hold reads
            // Start: core 0 sends presses only.
            let held = snapshot::read().pins;
            let is_held = |k| board::MODEL.key(k).is_some_and(|k| held.is_pressed(usize::from(k.gpio)));
            let out = st.layer.repeat_tick(Instant::now().as_millis(), is_held, cfg, &ctx);
            st.carry_out(cfg, out).await;
        }
        if st.layer.holding() {
            CONFIG.at(at::HOLD, 0);
            let start = snapshot::read().pins.is_pressed(usize::from(board::gpio(layer::OK)));
            let out = st.layer.menu_tick(Instant::now().as_millis(), start);
            st.carry_out(cfg, out).await;
        }
        CONFIG.at(at::IDLE, 0);
        let out = st.layer.idle(Instant::now().as_millis());
        st.carry_out(cfg, out).await;
        CONFIG.at(at::SHIFT, 0);
        let mut shifted = SHIFT_PRESSES.swap(0, Ordering::Acquire);
        while shifted != 0 {
            let gpio = shifted.trailing_zeros();
            shifted &= shifted - 1;
            let Some(key) = key_at(gpio) else { continue };
            let svc = &*st.svc;
            let Some(out) = layer::shift_press(key, cfg, &board::MODEL, |c, up| svc.cycle(c, up)) else {
                continue;
            };
            st.carry_out(cfg, out).await;
        }
        let slot = SWITCH_TO.swap(NO_SLOT, Ordering::Relaxed);
        if slot != NO_SLOT {
            CONFIG.at(at::SWITCH, 0);
            st.switch(cfg, slot).await;
        }
        if let r @ 1.. = SAVE_REQUEST.swap(0, Ordering::Relaxed) {
            CONFIG.at(at::SAVE, 0);
            st.save(cfg, r == SAVE_FORCED).await;
        }
        CONFIG.at(at::SERVE, 0);
        // The signer's counts for `SecretStatus` (M6).
        #[cfg(feature = "xsm3")]
        st.svc.set_signer(crate::xsm3::stats());
        // The host port's record for `HostPort` (M6).
        #[cfg(feature = "host-port")]
        st.svc.set_host_port(&crate::host_port::reply());
        st.serve(cfg).await;
        CONFIG.at(at::LIGHTS, 0);
        st.lights(cfg).await;
        // The variants area's use and the active variant's hash
        // (2026-11-11), then the running macros: the hash names them.
        st.svc.refresh_variants(cfg, &mut st.storage).await;
        st.macros(cfg).await;
        st.svc.note_active_variant(cfg);
        st.layer.variants = st.svc.variant_keys(cfg);
        st.learn_names().await;
        CONFIG.at(at::PUBLISH, 0);
        ctx.present = st.svc.present_mask(cfg);
        st.publish_layer(cfg, &ctx);
        st.publish_names();
        // The game slot's images for the game screen, before the snapshot
        // names the slot: the screen sees both in the same frame.
        screen::game::publish(st.svc.game_active(), st.svc.game_images());
        publish(cfg, st.svc.unsaved(cfg), st.settings, running, st.layer.preview_brightness());
        st.publish_hello(cfg);
        channel::publish(&Shared, st.svc, cfg, &env, st.layer.is_open());
        let now = Watch::of(st.svc, cfg, st.layer.is_open());
        // The queued key edges first: the Fn press comes before the
        // `SystemLayer` it opened, and this time is after theirs.
        if now != watch {
            link::take_edges();
        }
        let time_us = Instant::now().as_micros() as u32;
        for kind in watch.events(&now) {
            channel::push_event(&Shared, time_us, kind);
        }
        if now != watch {
            link::IN_WAKE.signal(());
        }
        watch = now;
    }
}
