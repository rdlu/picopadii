//! Core 1: the WS2812 chain, composed by `pad-lights` (design §6.5, M3
//! parts C to E) from the newest snapshot each frame.
//!
//! - **The parts.** The `Layout` (about 2.4 KB) is made once, for the
//!   model of this build. The `Theme` (about 0.6 KB) is made again when
//!   the config service hands over a new [`LightsConfig`] ([`set_config`]):
//!   a profile switch, an `Apply`, a preset write or clear, the menu's
//!   LEDs entry (its preview too), the `LedEffectCycle` quick function.
//!   Both are in a static ([`STATE`]): core 1's stack is 32 KB.
//! - **The brightness**: the global setting (or the menu's preview), a
//!   perceived level (`pad_lights` puts it through a CIE L* curve); the
//!   zen mode shows a fixed 1 %, its off state none ([`crate::zen`]).
//!   The factory 67 % gives the M1 colours.
//! - **The Caps Lock mark** (keyboard mode, while the host has Caps Lock
//!   on): only the keys that send Caps Lock in the keyboard keymap
//!   (M3 proposal 6). The default keymap has no Caps Lock key, so no key
//!   shows it until a keymap can have one.
//! - **The turbo blink** (part D): a held turbo key is dark while the
//!   report has its off half ([`KeyActions::turbo_off`]). While a turbo
//!   key is held, a frame comes each [`TURBO_FRAME_MS`] in place of
//!   [`FRAME_MS`], so each half of a turbo period at the highest rate
//!   (30/s: 16.7 ms) shows in at least two frames.
//! - **Rumble** (part E): the stronger motor, as the active profile's
//!   `rumble_leds` asks (`pad_lights::Input::rumble_leds`).
//! - **The frame time** ([`frame_time`]): the time to build the input and
//!   compose one frame, in µs, the most in the last second and since
//!   boot. The `lights-time` build shows both on the OLED's profile bar.

use crate::board::{self, LED_COUNT};
use crate::lights_input::{KeyActions, rumble_level};
use crate::mode::Mode;
use crate::{snapshot, zen};
use core::cell::RefCell;
use core::sync::atomic::Ordering;
use embassy_rp::peripherals::PIO1;
use embassy_rp::pio_programs::ws2812::{Grb, PioWs2812};
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use embassy_time::{Duration, Instant, Timer};
use pad_config::{LedEffect, LedPreset, LedRef, MAX_LED_BRIGHTNESS, RumbleLeds};
use pad_core::PinMap;
use pad_identity::keyboard::{DEFAULT_KEYMAP, key};
use pad_lights::{Choice, Input, KeySet, Layout, Rgb8, Ripples, Theme, compose};
use smart_leds::RGB8;
use static_cell::StaticCell;
// `swap` on the M0+: portable-atomic, over the critical section.
use portable_atomic::{AtomicBool, AtomicU32};

/// One frame each 25 ms, as in design §6.5.
pub const FRAME_MS: u64 = 25;
/// The frame interval while a turbo key is held (part D).
pub const TURBO_FRAME_MS: u64 = 8;
/// The keyboard LED bit of Caps Lock (`Snapshot::host_leds`).
const CAPS_LOCK: u8 = 1 << 1;

/// What the lights take from the config: the config service makes it
/// when one of its parts changes.
#[derive(Clone, Debug)]
pub struct LightsConfig {
    /// The resolved LED choice (with the menu's preview).
    pub led: LedRef,
    /// The preset of a custom choice; `None` for a built-in one, or a
    /// preset that does not resolve (the lights then run `Pressed`).
    pub preset: Option<LedPreset>,
    /// The running profile's pin map: the colour sets, the turbo blink
    /// and the Caps Lock key read it.
    pub pin_map: PinMap,
    pub rumble_leds: RumbleLeds,
}

static CONFIG: Mutex<CriticalSectionRawMutex, RefCell<Option<LightsConfig>>> = Mutex::new(RefCell::new(None));
static FRESH: AtomicBool = AtomicBool::new(false);

/// The config service (core 1): a new LED choice. The lights take it at
/// their next frame.
pub fn set_config(c: LightsConfig) {
    CONFIG.lock(|x| *x.borrow_mut() = Some(c));
    FRESH.store(true, Ordering::Release);
}

fn take_config() -> Option<LightsConfig> {
    if !FRESH.swap(false, Ordering::Acquire) {
        return None;
    }
    CONFIG.lock(|x| x.borrow_mut().take())
}

static WINDOW_MAX_US: AtomicU32 = AtomicU32::new(0);
static BOOT_MAX_US: AtomicU32 = AtomicU32::new(0);

/// The frame time, in µs: (the most in the last whole second, the most
/// since boot).
#[cfg_attr(not(feature = "lights-time"), allow(dead_code, reason = "the lights-time build shows it"))]
pub fn frame_time() -> (u32, u32) {
    (WINDOW_MAX_US.load(Ordering::Relaxed), BOOT_MAX_US.load(Ordering::Relaxed))
}

/// The lights' own state. A static: the layout and the theme are about
/// 3 KB together.
struct State {
    layout: Layout,
    theme: Theme,
    ripples: Ripples,
    keys: KeyActions,
    /// The keys that send Caps Lock (keyboard mode).
    caps: KeySet,
    rumble_leds: RumbleLeds,
}

static STATE: StaticCell<State> = StaticCell::new();

impl State {
    /// Makes the theme and the key actions for `c`.
    fn apply(&mut self, c: &LightsConfig, mode: Mode) {
        let choice = match (c.led, &c.preset) {
            (LedRef::Builtin(e), _) => Choice::Builtin(e),
            (LedRef::Custom(_), Some(p)) => Choice::Custom(p),
            (LedRef::Custom(_), None) => Choice::Builtin(LedEffect::Pressed),
        };
        self.theme = Theme::new(&self.layout, choice, &c.pin_map);
        self.keys = KeyActions::new(&board::MODEL, &c.pin_map);
        self.caps = match mode {
            Mode::Keyboard => self.keys.sending(&DEFAULT_KEYMAP, key::CAPS_LOCK),
            Mode::XInput | Mode::Hid | Mode::Switch | Mode::Learn => KeySet::EMPTY,
        };
        self.rumble_leds = c.rumble_leds;
    }
}

#[embassy_executor::task]
pub async fn run(mut ws: PioWs2812<'static, PIO1, 0, LED_COUNT, Grb>, mode: Mode) {
    let st = STATE.init_with(|| {
        let layout = Layout::new(&board::MODEL);
        let theme = Theme::new(&layout, Choice::Builtin(LedEffect::Pressed), &PinMap::default());
        State {
            layout,
            theme,
            ripples: Ripples::new(),
            keys: KeyActions::EMPTY,
            caps: KeySet::EMPTY,
            rumble_leds: RumbleLeds::Dim,
        }
    });
    let mut out = [RGB8::default(); LED_COUNT];
    let mut next = Instant::now();
    let mut window = (Instant::now(), 0u32);
    loop {
        if let Some(c) = take_config() {
            st.apply(&c, mode);
        }
        let start = Instant::now();
        let s = snapshot::read();
        let level = zen::shown().led_level(s.config.led_brightness.min(MAX_LED_BRIGHTNESS));
        // The animations wrap after 49 days (`u32` ms).
        let now_ms = start.as_millis() as u32;
        let pressed = st.layout.keys_from_pins(s.pins.0);
        st.ripples.update(pressed, now_ms);
        let mut input = Input::new(now_ms, pressed, level);
        if s.host_leds & CAPS_LOCK != 0 {
            input.caps = st.caps;
        }
        input.off = st.keys.turbo_off(s.pins.0, s.turbo, (s.buttons, s.dpad), (s.out_buttons, s.out_dpad));
        input.rumble = rumble_level(s.rumble);
        input.rumble_leds = st.rumble_leds;
        let frame: [Rgb8; LED_COUNT] = compose(&st.layout, &st.theme, &st.ripples, &input);
        let us = start.elapsed().as_micros() as u32;
        record(&mut window, us);
        for (o, c) in out.iter_mut().zip(frame) {
            *o = RGB8::new(c.r, c.g, c.b);
        }
        ws.write(&out).await;
        let every = if s.pins.0 & s.turbo != 0 { TURBO_FRAME_MS } else { FRAME_MS };
        next += Duration::from_millis(every);
        let now = Instant::now();
        if next < now {
            next = now;
        }
        Timer::at(next).await;
    }
}

/// Keeps the frame time: `window` is the start of the second and its
/// most so far.
fn record(window: &mut (Instant, u32), us: u32) {
    window.1 = window.1.max(us);
    if us > BOOT_MAX_US.load(Ordering::Relaxed) {
        BOOT_MAX_US.store(us, Ordering::Relaxed);
    }
    if window.0.elapsed() >= Duration::from_secs(1) {
        WINDOW_MAX_US.store(window.1, Ordering::Relaxed);
        *window = (Instant::now(), 0);
    }
}
