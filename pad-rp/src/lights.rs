//! Core 1: the WS2812 chain, composed by `padii-lights` (design §6.5, M3
//! parts C to E) from the newest snapshot each frame.
//!
//! - **The parts.** The `Layout` (about 2.4 KB) is made once, for the
//!   model of this build. The `Theme` is made again when the config
//!   service hands over a new [`LightsConfig`] ([`set_config`]): a
//!   profile switch, an `Apply`, a preset write or clear, the menu's
//!   LEDs entry (its preview too), the `LedEffectCycle` and colour quick
//!   functions. The `Motion` (the ripple rings, the rumble blink) is
//!   updated each frame. All are in a static ([`STATE`]): core 1's stack
//!   is 32 KB.
//! - **The brightness**: the global setting (or the menu's preview), a
//!   perceived level (`padii_lights` puts it through a CIE L* curve); the
//!   zen mode shows a fixed 10 %, its off state none ([`crate::zen`]).
//!   The factory 67 % gives the M1 colours. A profile's key colours
//!   (field 17) move a key's level by its brightness step, but not in
//!   zen.
//! - **The Caps Lock mark** (keyboard mode, while the host has Caps Lock
//!   on): only the keys that send Caps Lock in the keyboard keymap
//!   (M3 proposal 6). The default keymap has no Caps Lock key, so no key
//!   shows it until a keymap can have one.
//! - **The turbo blink** (part D): a held turbo key is dark while the
//!   report has its off half ([`KeyActions::turbo_off`]). While a turbo
//!   key is held, a frame comes each [`TURBO_FRAME_MS`] in place of
//!   [`FRAME_MS`], so each half of a turbo period at the highest rate
//!   (30/s: 16.7 ms) shows in at least two frames.
//! - **Rumble** (part E; the blinks of round 18): the stronger motor, as
//!   the active profile's the rumble effect asks (`padii_lights::Look::rumble`).
//!   The menu's Rumble page previews its choice as if a rumble were on
//!   (`LightsConfig::rumble_preview`, owner 2026-10-29).
//!   While a blink or a fast effect runs, a frame comes each
//!   [`TURBO_FRAME_MS`] too. The profile's `rumble_speed` (round 20)
//!   sets the blink rates, at most 30/s: a half blink is 16.7 ms, two
//!   frames or more, so every blink shows. A shorter frame time is not
//!   needed (and the WS2812 write of 16 LEDs takes about 0.5 ms each
//!   frame). The fast effect at its top speed (250) moves the chase a key
//!   each 40 ms and the ripple ring 16 mm a frame, below its width.
//! - **The frame time** ([`frame_time`]): the time to build the input and
//!   compose one frame, in µs, the most in the last second and since
//!   boot. The `lights-time` build shows both on the OLED's profile bar,
//!   with the frames of the last second (2026-11-12).
//! - **A bus suspend** (`suspend.rs`, 2026-11-04): dark after the grace
//!   time, one dark frame and then no writes; the wake sign's white
//!   blinks of the Home keys over everything ([`wake_sign`]).

use crate::board::{self, LED_COUNT};
use crate::lights_input::{KeyActions, rumble_level, wake_sign};
use crate::mode::Mode;
use crate::suspend::{Shown, SuspendView};
use crate::{snapshot, stall, wake, zen};
use core::cell::RefCell;
use core::sync::atomic::Ordering;
use embassy_rp::peripherals::PIO1;
use embassy_rp::pio_programs::ws2812::{Grb, PioWs2812};
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use embassy_time::{Duration, Instant, Timer};
use padii_config::{DEFAULT_RUMBLE_SPEED, EffectSpeed, KeyColours, LedColours, LedPreset, MAX_LED_BRIGHTNESS, Rumble};
use padii_core::{Buttons, PinMap};
use padii_identity::keyboard::{DEFAULT_KEYMAP, key};
use padii_lights::{Colours, Input, KeySet, Layout, Look, Motion, Rgb8, Theme, compose};
use smart_leds::RGB8;
use static_cell::StaticCell;
// `swap` on the M0+: portable-atomic, over the critical section.
use portable_atomic::{AtomicBool, AtomicU32};

/// One frame each 25 ms, as in design §6.5.
pub const FRAME_MS: u64 = 25;
/// The frame interval while a turbo key is held (part D), or while a
/// rumble blinks or runs a fast effect (round 18).
pub const TURBO_FRAME_MS: u64 = 8;
/// The keyboard LED bit of Caps Lock (`Snapshot::host_leds`).
const CAPS_LOCK: u8 = 1 << 1;

/// What the lights take from the config: the config service makes it
/// when one of its parts changes.
#[derive(Clone, Debug)]
pub struct LightsConfig {
    /// The resolved effect (with the menu's preview; a preset's old
    /// effect is read).
    pub effect: EffectSpeed,
    /// The resolved colours.
    pub colours: LedColours,
    /// The preset of custom colours; `None` for others, or a preset that
    /// does not resolve (the lights then show the default colours).
    pub preset: Option<LedPreset>,
    /// The running profile's own key colours (field 17), over the
    /// colours; `None` when it has none, or when the global setting
    /// names colours for every profile (`padii_config::key_colours`).
    pub key_colours: Option<KeyColours>,
    /// The running profile's pin map: the colour sets, the turbo blink
    /// and the Caps Lock key read it.
    pub pin_map: PinMap,
    pub rumble: Rumble,
    /// The profile's rumble speed, percent (round 20).
    pub rumble_speed: u8,
    /// The menu's Rumble page is open (owner, 2026-10-29): the rumble effect
    /// and `rumble_speed` are its choices, and the lights show them as
    /// if a rumble were on (`lights_input::RUMBLE_PREVIEW_LEVEL`).
    pub rumble_preview: bool,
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
/// The frames in the last whole second (2026-11-12, host-port gate 2).
static WINDOW_FRAMES: AtomicU32 = AtomicU32::new(0);

/// The frame time, in µs: (the most in the last whole second, the most
/// since boot).
#[cfg_attr(not(feature = "lights-time"), allow(dead_code, reason = "the lights-time build shows it"))]
pub fn frame_time() -> (u32, u32) {
    (WINDOW_MAX_US.load(Ordering::Relaxed), BOOT_MAX_US.load(Ordering::Relaxed))
}

/// The frames composed in the last whole second: the lights' rate
/// (2026-11-12, host-port gate 2). 40 at the normal 25 ms, more with the
/// fast frames (turbo, a fast effect).
#[cfg_attr(not(feature = "lights-time"), allow(dead_code, reason = "the lights-time build shows it"))]
pub fn frame_rate() -> u32 {
    WINDOW_FRAMES.load(Ordering::Relaxed)
}

/// The lights' own state. A static: the layout and the theme are about
/// 3 KB together.
struct State {
    layout: Layout,
    theme: Theme,
    motion: Motion,
    keys: KeyActions,
    /// The keys that send Caps Lock (keyboard mode).
    caps: KeySet,
    /// The Rumble page's preview is on.
    rumble_preview: bool,
}

static STATE: StaticCell<State> = StaticCell::new();

impl State {
    /// Makes the theme and the key actions for `c`.
    fn apply(&mut self, c: &LightsConfig, mode: Mode) {
        let colours = match (c.colours, &c.preset) {
            (LedColours::Default, _) | (LedColours::Custom(_), None) => Colours::Default,
            (LedColours::Set(s), _) => Colours::Set(s),
            (LedColours::Custom(_), Some(p)) => Colours::Custom(p),
        };
        let look = Look { effect: c.effect, colours, rumble: c.rumble, rumble_speed: c.rumble_speed };
        self.theme = Theme::with_keys(&self.layout, look, &c.pin_map, c.key_colours.as_ref());
        self.keys = KeyActions::new(&board::MODEL, &c.pin_map);
        self.rumble_preview = c.rumble_preview;
        self.caps = match mode {
            Mode::Keyboard => self.keys.sending(&DEFAULT_KEYMAP, key::CAPS_LOCK),
            Mode::XInput
            | Mode::Hid
            | Mode::Switch
            | Mode::Learn
            | Mode::SwitchPro
            | Mode::XInputPlus
            | Mode::Switch2Pro
            | Mode::Ps3 => KeySet::EMPTY,
        };
    }
}

impl State {
    /// One frame at `now_ms`: the input from the newest snapshot, the
    /// motion and the composer. Also: the next frame comes fast (a held
    /// turbo key, a blink or a fast effect).
    ///
    /// Its own function, never inlined, so that the linker can put it in
    /// RAM with the composer (`memory-rp2040.x`; 2026-11-12, host-port gate
    /// 2 and design §10.3.5): with a device streaming, the host task's code
    /// evicted the composer's lines from the XIP cache between two frames.
    /// The task's poll (the config apply, the suspend, the waits) stays in
    /// the flash.
    #[inline(never)]
    fn frame(&mut self, now_ms: u32, suspended: bool, shown: Shown) -> ([Rgb8; LED_COUNT], bool) {
        let s = snapshot::read();
        let calm = zen::shown();
        let setting = s.config.led_brightness.min(MAX_LED_BRIGHTNESS);
        let level = calm.led_level(setting);
        let quiet = suspended || calm != zen::Calm::Normal;
        let (sign, sign_off, level) = wake_sign(
            KeySet(self.keys.with_button(Buttons::MODE).0 & self.layout.lit().0),
            self.keys.all(),
            shown,
            quiet,
            setting,
            level,
        );
        let pressed = self.layout.keys_from_pins(s.pins.0);
        let mut input = Input::new(now_ms, pressed, level);
        // Zen keeps its fixed level: no key brightness steps (field 17).
        input.key_steps = match calm {
            zen::Calm::Normal => true,
            zen::Calm::Zen | zen::Calm::Off => false,
        };
        if s.host_leds & CAPS_LOCK != 0 {
            input.caps = self.caps;
        }
        input.off = self.keys.turbo_off(s.pins.0, s.turbo, (s.buttons, s.dpad), (s.out_buttons, s.out_dpad));
        input.off = KeySet(input.off.0 | sign_off.0);
        input.sign = sign;
        input.rumble = rumble_level(s.rumble, self.rumble_preview);
        self.motion.update(&self.layout, &self.theme, &input);
        let frame = compose(&self.layout, &self.theme, &self.motion, &input);
        let fast = s.pins.0 & s.turbo != 0 || self.theme.fast_frames(input.rumble);
        (frame, fast)
    }
}

#[embassy_executor::task]
pub async fn run(mut ws: PioWs2812<'static, PIO1, 0, Grb>, mode: Mode) {
    let st = STATE.init_with(|| {
        let layout = Layout::new(&board::MODEL);
        let look = Look {
            effect: EffectSpeed::DEFAULT,
            colours: Colours::Default,
            rumble: Rumble::DEFAULT,
            rumble_speed: DEFAULT_RUMBLE_SPEED,
        };
        let theme = Theme::new(&layout, look, &PinMap::default());
        State {
            layout,
            theme,
            motion: Motion::new(),
            keys: KeyActions::EMPTY,
            caps: KeySet::EMPTY,
            rumble_preview: false,
        }
    });
    let mut out = [RGB8::default(); LED_COUNT];
    let mut next = Instant::now();
    let mut window = (Instant::now(), 0u32, 0u32);
    let mut suspended = SuspendView::new();
    // The LEDs got the dark frame of a suspend.
    let mut dark = false;
    loop {
        stall::LIGHTS.next(stall::lights::APPLY);
        if let Some(c) = take_config() {
            st.apply(&c, mode);
        }
        stall::LIGHTS.at(stall::lights::COMPOSE, 0);
        let start = Instant::now();
        // A bus suspend: dark after the grace time, and no writes while
        // dark; the wake sign over it (`suspend.rs`).
        let bus = wake::bus();
        let shown = suspended.update(start.as_millis(), bus.suspended, wake::marks());
        if shown.dark {
            if !dark {
                stall::LIGHTS.at(stall::lights::WRITE, 1);
                ws.write_slice(&[RGB8::default(); LED_COUNT]).await;
                dark = true;
            }
            stall::LIGHTS.at(stall::lights::WAIT, 1);
            next = Instant::now() + Duration::from_millis(FRAME_MS);
            Timer::at(next).await;
            continue;
        }
        dark = false;
        // The animations wrap after 49 days (`u32` ms).
        let (frame, fast) = st.frame(start.as_millis() as u32, bus.suspended, shown);
        let us = start.elapsed().as_micros() as u32;
        record(&mut window, us);
        for (o, c) in out.iter_mut().zip(frame) {
            *o = RGB8::new(c.r, c.g, c.b);
        }
        stall::LIGHTS.at(stall::lights::WRITE, 0);
        // One DMA transfer for the chain (`write_slice`; the smart-leds
        // trait's `write` pushes each LED alone).
        ws.write_slice(&out).await;
        let every = if fast { TURBO_FRAME_MS } else { FRAME_MS };
        next += Duration::from_millis(every);
        let now = Instant::now();
        if next < now {
            next = now;
        }
        stall::LIGHTS.at(stall::lights::WAIT, 0);
        Timer::at(next).await;
    }
}

/// Keeps the frame time: `window` is the start of the second, its most
/// so far and its frames.
fn record(window: &mut (Instant, u32, u32), us: u32) {
    window.1 = window.1.max(us);
    window.2 += 1;
    if us > BOOT_MAX_US.load(Ordering::Relaxed) {
        BOOT_MAX_US.store(us, Ordering::Relaxed);
    }
    if window.0.elapsed() >= Duration::from_secs(1) {
        WINDOW_MAX_US.store(window.1, Ordering::Relaxed);
        WINDOW_FRAMES.store(window.2, Ordering::Relaxed);
        *window = (Instant::now(), 0, 0);
    }
}
