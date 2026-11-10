//! The firmware's two cores on the host: the input pass of core 0
//! (`pad-rp/src/main.rs`, `input_task`) and the config service of core 1
//! (`pad-rp/src/config_service.rs`, `run`), on the firmware's own pure
//! modules (`pad-rp-host-tests`: `config`, `layer`, `menu`, `channel`,
//! `zen`) and pad-core's `Pipeline` and `SystemKeys`.
//!
//! [`Pad::step`] is one pass of each: core 0 debounces the held pins,
//! runs the Fn key's gesture engine and the pin map (the frame for the
//! report), and hands the layer's keys, the shift presses and the key
//! edges over; core 1 then does what its loop does after a wake, in the
//! same order: the layer's keys ([`Layer::key_down`]), the menu's repeat
//! and hold, the idle close, the shift presses ([`layer::shift_press`]),
//! the channel's requests, then the config events. The glue between those
//! calls is the firmware's, written again here because `main.rs` and
//! `config_service.rs` need embassy; the logic is in the shared modules.
//!
//! What is not the same as the pad:
//!
//! - One thread does both cores, one pass each millisecond (the pad scans
//!   each 50 µs). The times (the debounce, the Fn hold, the tap, the idle
//!   close, the menu's hold and repeat) are the firmware's.
//! - The key edges become input events in the pass that saw them (the
//!   pad's events task takes them a moment later): they come before the
//!   config events of the same pass, as `link::take_edges` makes them on
//!   the pad.
//! - No OLED and no LEDs: a banner is a log line, the screen's and the
//!   lights' inputs are not made. A restart, BOOTSEL and the BOOTSEL hotkey
//!   are logged, not done. A factory reset boots the config again from
//!   the empty store, with no re-enumeration ([`Pad::reboot`]).

use crate::channel::{Lock, RamFlash, RamStore, random};
use pad_config::MAX_PROFILES;
use pad_core::{Frame, PinMap, PinSample, Pipeline, SystemKeys};
use pad_proto::msg::EventKind;
use pad_rp_host_tests::board::{self, MODEL};
use pad_rp_host_tests::channel::{
    self, Actions, After, DownActions, Env, FrontLock, HelloInfo, HelloName, OUT_LEN, RawEdge, Service, Watch,
};
use pad_rp_host_tests::config::{self, Config, Runtime};
use pad_rp_host_tests::front::Now;
use pad_rp_host_tests::layer::{self, Ctx, Layer, Message, Open, Outcome};
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::{profile, zen};
use pad_store::{RP2040_REGION, Store};
use std::sync::LazyLock;

/// While Start is held on the menu's BOOTSEL confirmation or a menu key
/// repeats, core 1 looks at the keys this often (`config_service.rs`).
const HOLD_TICK_MS: u64 = 20;

/// The theme IDs of the firmware's build, in order (the theme key cycles
/// them).
static THEMES: LazyLock<Vec<&'static str>> =
    LazyLock::new(|| pad_screen::themes::THEMES.iter().map(|t| t.id).take(16).collect());

/// The pad: core 0's input state, the hand-offs between the cores, and
/// core 1's config.
pub struct Pad {
    // Core 0 (`input_task`).
    pipeline: Pipeline,
    pin_map: PinMap,
    shift_map: PinMap,
    keys: SystemKeys,
    /// The shift keys with a system action or a turbo toggle.
    shift_system: u64,
    zen_tap: bool,
    layer_open: bool,
    /// The last pass's sample, and its pins that took the pin map and the
    /// shift layer.
    last: (PinSample, PinSample, PinSample),
    frame: Frame,
    /// Since when the BOOTSEL hotkey is held, and whether it was logged.
    bootsel_since: Option<(u64, bool)>,
    // The hand-offs (atomics on the pad).
    fresh: Option<Runtime>,
    opened: Option<Open>,
    presses: u32,
    close: bool,
    shift_presses: u64,
    wake: bool,
    // The events task.
    actions: Actions,
    down: DownActions,
    // Core 1 (`config_service::run`).
    lock: Lock,
    env: Env,
    cfg: Config,
    svc: Box<Service>,
    flash: RamStore,
    layer: Layer,
    hello: HelloName,
    info: HelloInfo<'static>,
    watch: Watch,
    /// When core 1 runs again with no wake (the menu's hold and repeat,
    /// the idle close).
    due_ms: Option<u64>,
    out: Box<[u8; OUT_LEN]>,
    /// The banners of the keys and of the host's changes, in order (the
    /// pad shows them on the OLED).
    pub banners: Vec<Message>,
    /// The factory resets' reboots (the channel's and the menu's).
    pub reboots: u32,
}

impl Pad {
    /// Boots a new pad in `mode` on an empty RAM store: the config, the
    /// channel's slot index, the Hello reply, the model's keys for
    /// `InputState`.
    pub fn boot(lock: Lock, mode: Mode, vendor: bool, board_uid: [u8; 8]) -> Self {
        let (store, _) = block_on(Store::open(RamFlash::new(), RP2040_REGION)).expect("open the RAM store");
        let mut flash = RamStore(store, Box::default());
        let cfg = block_on(config::boot(&mut flash.0, &MODEL, None)).config;
        let env = Env { board: &board::BOARD, model: &MODEL, running: mode, vendor };
        let mut svc = Box::new(Service::new(random()));
        block_on(svc.boot(&mut flash, &env));
        let info = HelloInfo { build_id: "vpad", board_uid };
        let mut hello = HelloName::new();
        assert!(hello.publish(&lock, &env, &info, &cfg), "the Hello reply fits");
        lock.with(|f| f.set_keys(MODEL.keys.iter().map(|k| (k.gpio, k.id.0))));
        channel::publish(&lock, &mut svc, &cfg, &env, false);
        let rt = svc.runtime(&cfg, &env);
        let mut pipeline = Pipeline::new(rt.settings, profile::DEBOUNCE_US);
        pipeline.turbo.set(rt.turbo_pins, rt.turbo_rate);
        let watch = Watch::of(&svc, &cfg, false);
        Self {
            pipeline,
            pin_map: rt.pin_map,
            shift_map: rt.shift_map,
            keys: SystemKeys::new(rt.fn_setup),
            shift_system: rt.shift_system | rt.shift_turbo,
            zen_tap: rt.zen_tap,
            layer_open: false,
            last: (PinSample(0), PinSample(0), PinSample(0)),
            frame: Frame::default(),
            bootsel_since: None,
            fresh: None,
            opened: None,
            presses: 0,
            close: false,
            shift_presses: 0,
            wake: false,
            actions: Actions::of(svc.profile(&cfg), &MODEL, mode),
            down: DownActions::NONE,
            lock,
            env,
            cfg,
            svc,
            flash,
            layer: Layer::new(),
            hello,
            info,
            watch,
            due_ms: None,
            out: Box::new([0; OUT_LEN]),
            banners: Vec::new(),
            reboots: 0,
        }
    }

    /// The RAM config (core 1's).
    pub fn config(&self) -> &Config {
        &self.cfg
    }

    /// The last pass's debounced pins.
    pub fn pins(&self) -> PinSample {
        self.last.0
    }

    /// The last pass's frame from the pins.
    pub fn frame(&self) -> Frame {
        self.frame
    }

    /// A channel request waits: core 1 serves it at its next run.
    pub fn wake(&mut self) {
        self.wake = true;
    }

    /// One pass of core 0 with `raw` held at `now_us`, then core 1's work
    /// if it has some. Returns the frame from the pins. `direct`: the USB
    /// buttons held by name, for `InputState` (the pad's snapshot).
    pub fn step(&mut self, now_us: u64, raw: PinSample, direct: Frame) -> Frame {
        let frame = self.pass(now_us, raw);
        self.service(now_us, crate::gadget::merge(direct, frame));
        frame
    }

    /// Core 0's input pass (`input_task`).
    fn pass(&mut self, now_us: u64, raw: PinSample) -> Frame {
        // A new runtime, between two passes.
        if let Some(rt) = self.fresh.take() {
            rt.apply(&mut self.pipeline, &mut self.pin_map, &mut self.shift_map, &mut self.keys);
            self.shift_system = rt.shift_system | rt.shift_turbo;
            self.zen_tap = rt.zen_tap;
        }
        let sample = self.pipeline.debounce(PinSample(raw.0 & board::INPUT_MASK), now_us);
        let close = self.keys.is_open() && std::mem::take(&mut self.close);
        let pass = self.keys.update(sample, now_us, close);
        self.pipeline.map_keys(&pass, now_us, &self.pin_map, &self.shift_map, &mut self.frame);
        // `config_service::layer_pass`.
        if let Some(how) = pass.opened {
            self.close = false;
            self.opened = Some(Open::of(how));
            self.wake = true;
        }
        if pass.presses.0 != 0 {
            // The pad's inputs are GPIO 0–31 (`board.rs`).
            self.presses |= pass.presses.0 as u32;
            self.wake = true;
        }
        if pass.tapped && self.zen_tap {
            zen::tap();
        }
        zen::take_request();
        if self.keys.is_open() != self.layer_open {
            self.layer_open = self.keys.is_open();
            zen::set_layer_open(self.layer_open);
        }
        let (before, game_before, shifted_before) = self.last;
        if sample != before {
            let (down, up) = (sample.0 & !before.0, before.0 & !sample.0);
            let system = pass.shifted.0 & down & self.shift_system;
            if system != 0 {
                self.shift_presses |= system;
                self.wake = true;
            }
            // The pad's inputs are GPIO 0–31, and its µs clock is 32 bits.
            self.take_edge(RawEdge {
                time_us: now_us as u32,
                before: before.0 as u32,
                after: sample.0 as u32,
                game: ((pass.game.0 & down) | (game_before.0 & up)) as u32,
                shifted: ((pass.shifted.0 & down) | (shifted_before.0 & up)) as u32,
            });
        }
        self.last = (sample, pass.game, pass.shifted);
        if sample.0 & board::BOOTSEL_HOTKEY == board::BOOTSEL_HOTKEY {
            let (since, logged) = self.bootsel_since.get_or_insert((now_us, false));
            if !*logged && now_us - *since >= board::BOOTSEL_HOLD_MS * 1000 {
                *logged = true;
                eprintln!("vpad: BOOTSEL hotkey (not done)");
            }
        } else {
            self.bootsel_since = None;
        }
        self.frame
    }

    /// The events task's work on an edge (`link::take_edges`): its input
    /// events, at once.
    fn take_edge(&mut self, e: RawEdge) {
        for edge in self.actions.edges(&e, &mut self.down, e.time_us) {
            channel::push_event(&self.lock, e.time_us, EventKind::Input(edge));
        }
    }

    /// Core 1's loop body (`config_service::run`), when a wake came or a
    /// timer is due. `seen`: what the host gets, for `InputState`.
    fn service(&mut self, now_us: u64, seen: Frame) {
        let now_ms = now_us / 1000;
        if !self.wake && self.due_ms.is_none_or(|t| now_ms < t) {
            return;
        }
        self.wake = false;
        let ctx = Ctx {
            model: &MODEL,
            running: self.env.running,
            themes: &THEMES,
            present: self.svc.present_mask(&self.cfg),
            zen: zen::wanted(),
            // No screen counts the Stats or Credits page's rows: no limit, as the
            // firmware before its first draw.
            about_last: u8::MAX,
        };
        if let Some(to) = self.opened.take() {
            self.layer.open(to, now_ms);
        }
        let mut presses = std::mem::take(&mut self.presses);
        if !self.layer.is_open() {
            presses = 0;
        }
        let held = self.last.0;
        let is_held = |k| MODEL.key(k).is_some_and(|k| held.is_pressed(usize::from(k.gpio)));
        while presses != 0 {
            let gpio = presses.trailing_zeros();
            presses &= presses - 1;
            let Some(key) = key_at(gpio) else { continue };
            let out = self.layer.key_down(key, now_ms, is_held, &mut self.cfg, &ctx);
            self.carry_out(out);
        }
        if self.layer.repeating() {
            let out = self.layer.repeat_tick(now_ms, is_held, &mut self.cfg, &ctx);
            self.carry_out(out);
        }
        if self.layer.holding() {
            let start = held.is_pressed(usize::from(board::gpio(layer::OK)));
            let out = self.layer.menu_tick(now_ms, start);
            self.carry_out(out);
        }
        let out = self.layer.idle(now_ms);
        self.carry_out(out);
        let mut shifted = std::mem::take(&mut self.shift_presses);
        while shifted != 0 {
            let gpio = shifted.trailing_zeros();
            shifted &= shifted - 1;
            let Some(key) = key_at(gpio) else { continue };
            let svc = &self.svc;
            let Some(out) = layer::shift_press(key, &mut self.cfg, &MODEL, |c, up| svc.cycle(c, up)) else {
                continue;
            };
            self.carry_out(out);
        }
        self.serve(now_ms, seen);
        let open = self.layer.is_open();
        self.hello.publish(&self.lock, &self.env, &self.info, &self.cfg);
        channel::publish(&self.lock, &mut self.svc, &self.cfg, &self.env, open);
        // The edges went out in their pass: they come before these.
        let now = Watch::of(&self.svc, &self.cfg, open);
        for kind in self.watch.events(&now) {
            // The pad's µs clock is 32 bits.
            channel::push_event(&self.lock, now_us as u32, kind);
        }
        self.watch = now;
        self.due_ms = if self.layer.holding() || self.layer.repeating() {
            Some(now_ms + HOLD_TICK_MS)
        } else {
            self.layer.deadline()
        };
    }

    /// The channel's requests that wait (`State::serve`).
    fn serve(&mut self, now_ms: u64, seen: Frame) {
        let now = Now { uptime_ms: now_ms, pins: self.last.0.0 as u32, buttons: seen.buttons.0, dpad: seen.dpad.0 };
        while let Some(s) = block_on(channel::serve(
            &self.lock,
            &mut self.svc,
            &mut self.cfg,
            &self.env,
            &mut self.flash,
            &now,
            random,
            &mut self.out,
        )) {
            if s.handled.runtime {
                self.post();
            }
            if let Some(pc) = s.handled.pc {
                self.show(Message::Pc(pc));
            }
            match s.handled.after {
                After::Nothing => {}
                After::Restart(m) => eprintln!("vpad: channel: restart in {} asked (not done)", m.name()),
                After::Bootsel => eprintln!("vpad: channel: BOOTSEL asked (not done)"),
                After::Reboot => self.reboot(),
            }
            self.hello.publish(&self.lock, &self.env, &self.info, &self.cfg);
            channel::publish(&self.lock, &mut self.svc, &self.cfg, &self.env, self.layer.is_open());
        }
    }

    /// The factory reset's reboot, on the store it formatted: core 1's
    /// config, the slot index and the layer again, as at a power-on. The
    /// virtual pad stays on the bus, so the host's session and the reply
    /// cache stay (the pad's re-enumeration drops them); a host sends
    /// `Hello` again as after a real reset.
    fn reboot(&mut self) {
        eprintln!("vpad: factory reset: the config boots again from the empty store (no re-enumeration)");
        self.reboots += 1;
        self.cfg = block_on(config::boot(&mut self.flash.0, &MODEL, None)).config;
        *self.svc = Service::new(random());
        block_on(self.svc.boot(&mut self.flash, &self.env));
        self.layer = Layer::new();
        // Core 0 boots again too: no layer open.
        self.close = true;
        self.watch = Watch::of(&self.svc, &self.cfg, false);
        self.post();
    }

    /// A new runtime for core 0, and the actions the events name
    /// (`State::post`).
    fn post(&mut self) {
        let rt = self.svc.runtime(&self.cfg, &self.env);
        self.fresh = Some(rt);
        self.actions = Actions::of(self.svc.profile(&self.cfg), &MODEL, self.env.running);
    }

    fn show(&mut self, m: Message) {
        let (title, value) = m.text();
        eprintln!("vpad: banner: {title} / {value}");
        self.banners.push(m);
    }

    /// Carries out a key's outcome (`State::carry_out`).
    fn carry_out(&mut self, out: Outcome) {
        if out.changed {
            self.svc.clear_game();
            self.post();
        }
        if let Some(z) = out.zen {
            zen::request(z);
        }
        if let Some(m) = out.message {
            self.show(m);
        }
        if out.save {
            let saved = block_on(self.svc.save_local(&mut self.cfg, &self.env, &mut self.flash, false));
            if let Err(e) = &saved {
                eprintln!("vpad: config: save: {e}");
            }
            self.show(if saved.is_ok() { Message::Saved } else { Message::NotSaved });
        }
        if let Some(slot) = out.switch {
            if usize::from(slot) < MAX_PROFILES {
                block_on(self.svc.switch(&mut self.cfg, &self.env, &mut self.flash, slot));
                self.post();
            } else {
                eprintln!("vpad: config: no profile slot {slot}");
            }
        }
        if let Some(r) = out.restart {
            eprintln!("vpad: restart in {} asked (not done)", r.mode.name());
        }
        if out.bootsel {
            eprintln!("vpad: BOOTSEL from the menu asked (not done)");
        }
        // The menu's factory reset: the channel's path, then the reboot
        // (`State::factory_reset`).
        if out.factory_reset {
            self.show(Message::FactoryReset { failed: false });
            match block_on(self.svc.factory_reset(&mut self.flash)) {
                Ok(()) => {
                    self.reboot();
                    return;
                }
                Err(e) => {
                    eprintln!("vpad: config: factory reset: {e:?}");
                    self.show(Message::FactoryReset { failed: true });
                }
            }
        }
        if out.close {
            self.close = true;
        }
    }
}

/// The model key wired to GPIO `gpio`.
fn key_at(gpio: u32) -> Option<pad_boards::KeyId> {
    MODEL.keys.iter().find(|k| u32::from(k.gpio) == gpio).map(|k| k.id)
}

fn block_on<T>(f: impl Future<Output = T>) -> T {
    embassy_futures::block_on(f)
}

#[cfg(test)]
mod tests;
