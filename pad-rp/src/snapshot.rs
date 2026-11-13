//! The snapshot that core 0 publishes and core 1 reads (design §6.5).
//!
//! M0 uses a critical-section mutex around a `Copy` value; the RP2040
//! implementation takes a hardware spinlock, so it is safe across cores.
//! The writers change the fields in place, so a pass of the input loop
//! costs the lock and a few word writes.
//!
//! The config part ([`ConfigView`]) is written by core 1's config
//! service when the config changes, not each pass.

use crate::mode::Mode;
use core::cell::RefCell;
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use padii_core::{Buttons, Dpad, PinSample, Settings};
use padii_screen::{MacroInputs, MacroSteps, Presses};

/// A profile name, `Copy` for the snapshot: at most 96 bytes of UTF-8
/// (24 characters, 2026-11-11).
pub type Name = Text<{ padii_config::PROFILE_NAME_LEN }>;

/// A short text, `Copy` for the snapshot and the layer's view: at most
/// `N` bytes of UTF-8.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Text<const N: usize> {
    len: u8,
    bytes: [u8; N],
}

impl<const N: usize> Text<N> {
    pub const EMPTY: Self = Self { len: 0, bytes: [0; N] };

    pub fn new(s: &str) -> Self {
        let mut n = Self::EMPTY;
        // A resolved profile name is at most PROFILE_NAME_LEN bytes (`resolve`
        // refuses longer ones), and an effective pad name at most
        // EFFECTIVE_NAME_LEN, so nothing is cut. Else the cut is on a
        // character's boundary.
        let mut len = s.len().min(N);
        while !s.is_char_boundary(len) {
            len -= 1;
        }
        n.bytes[..len].copy_from_slice(&s.as_bytes()[..len]);
        // N is at most 255 (the names are 96 and 40 bytes).
        n.len = len as u8;
        n
    }

    #[cfg_attr(
        feature = "storage-test",
        allow(dead_code, reason = "the storage-test build shows its counter in place of the name")
    )]
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or("")
    }
}

/// The screen's theme and options, from the global settings.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ScreenStyle {
    /// The index in `padii_screen::themes::THEMES` (the setting's theme,
    /// or the default one when this build does not have it).
    pub theme: u8,
    /// `None`: the theme's own choice.
    pub inverted_bar: Option<bool>,
    /// The icon sidebar; `None`: the theme's own choice.
    pub icons: Option<bool>,
}

/// The active config as the screen and the later parts see it.
#[derive(Clone, Copy)]
#[allow(dead_code, reason = "`generation` is for the channel (part C)")]
pub struct ConfigView {
    /// The active slot, 0-based.
    pub slot: u8,
    pub name: Name,
    /// The direction settings that run (SOCD adapted to the host).
    pub settings: Settings,
    /// `config_gen`: goes up on every change of the RAM config.
    pub generation: u32,
    /// The RAM config differs from the flash.
    pub unsaved: bool,
    /// The active profile's mode, when it is not the running one: it
    /// applies at the next plug-in (configuration §7.4). The screen's
    /// pending mark shows it.
    pub pending_mode: Option<Mode>,
    /// The LED brightness, in percent (0: off).
    pub led_brightness: u8,
    pub style: ScreenStyle,
}

#[derive(Clone, Copy)]
pub struct Snapshot {
    /// The debounced pins of the last pass (the screen's key map).
    pub pins: PinSample,
    /// The buttons of the last pass, after the map: what the identity
    /// encodes, with turbo's off half put back, so a held turbo key is
    /// held (the screen's history). Empty in learn mode (no map).
    pub buttons: Buttons,
    /// The D-pad of the last pass, after SOCD and the D-pad mode, as the
    /// host sees it (empty when the D-pad mode sends a stick), turbo's
    /// off half put back.
    pub dpad: Dpad,
    /// What the host got at the last pass (turbo's off half taken out):
    /// for [`Snapshot::presses`].
    pub out_buttons: Buttons,
    pub out_dpad: Dpad,
    /// Each input's re-presses while held (round 13): a turbo key's
    /// pulses, for the history's count. Wrapping counts; the screen
    /// takes the difference each frame.
    pub presses: Presses,
    /// Sticky: every pin pressed at some pass since the screen last
    /// [`take`]s the snapshot, so a press shorter than a screen frame
    /// still shows. The inputs are below GPIO 32 (`board` checks).
    pub pins_seen: u32,
    /// Sticky, the same way: every button of [`Snapshot::buttons`].
    pub buttons_seen: Buttons,
    /// Sticky, the same way: every direction of [`Snapshot::dpad`].
    pub dpad_seen: Dpad,
    /// Sticky, the same way: the inputs that only the macro gave
    /// (`Pipeline::macro_only`): the history's macro mark (design
    /// §6.8.1).
    pub macro_seen: (Buttons, Dpad),
    /// The step events since the screen's last [`take`]: when each macro
    /// step started, so that steps shorter than a frame each show (round
    /// K4, design §6.8.1).
    pub macro_steps: MacroSteps,
    /// Rumble from the host, left and right (XInput, the Switch Pro).
    pub rumble: (u8, u8),
    /// The player lights from the host (the Switch Pro, subcommand
    /// `0x30`): bits 0–3 on, bits 4–7 flashing
    /// (`padii_identity::switch_pro::PlayerLights`).
    #[allow(dead_code, reason = "the OLED shows it later (M4 part A)")]
    pub player_lights: u8,
    /// The keyboard LEDs from the host (keyboard mode): bit 0 Num Lock,
    /// 1 Caps Lock, 2 Scroll Lock.
    pub host_leds: u8,
    /// The GPIOs with turbo on, as the input loop runs them (written
    /// when a runtime is taken): the screen's turbo rings.
    pub turbo: u64,
    /// The active config.
    pub config: ConfigView,
    /// The host port (core 1's host task writes it when it changes,
    /// 2026-11-08; the screen's mark, banners, relay screen and
    /// Controller pages read it). The default build keeps
    /// [`HostView::NONE`].
    pub host: HostView,
}

pub use crate::host_view::HostView;

impl Snapshot {
    /// The input loop's part, each pass: `held` the buttons and the D-pad
    /// with turbo's off half put back, `out` what the host gets,
    /// `from_macro` what only the macro gave, `now_us` the pass's time.
    #[inline(always)]
    pub fn input(
        &mut self,
        pins: PinSample,
        held: (Buttons, Dpad),
        out: (Buttons, Dpad),
        from_macro: (Buttons, Dpad),
        now_us: u64,
    ) {
        let (buttons, dpad) = held;
        // The history's clock: the screen's `as_millis() as u32`, which
        // wraps the same way. The division runs only for an event.
        let m = MacroInputs { buttons: from_macro.0, dpad: from_macro.1 };
        self.macro_steps.pass(|| (now_us / 1000) as u32, (self.buttons, self.dpad), dpad, m);
        // With no turbo key held, `out` is `held` and nothing counts.
        if out != held || (self.out_buttons, self.out_dpad) != (self.buttons, self.dpad) {
            self.presses.count((self.buttons, self.dpad, self.out_buttons, self.out_dpad), held, out);
        }
        (self.out_buttons, self.out_dpad) = out;
        self.pins = pins;
        self.buttons = buttons;
        self.dpad = dpad;
        self.pins_seen |= pins.0 as u32;
        self.buttons_seen |= buttons;
        self.dpad_seen |= dpad;
        self.macro_seen.0 |= from_macro.0;
        self.macro_seen.1 |= from_macro.1;
    }
}

static SNAPSHOT: Mutex<CriticalSectionRawMutex, RefCell<Snapshot>> = Mutex::new(RefCell::new(Snapshot {
    pins: PinSample(0),
    buttons: Buttons::NONE,
    dpad: Dpad::NONE,
    out_buttons: Buttons::NONE,
    out_dpad: Dpad::NONE,
    presses: Presses::NONE,
    pins_seen: 0,
    buttons_seen: Buttons::NONE,
    dpad_seen: Dpad::NONE,
    macro_seen: (Buttons::NONE, Dpad::NONE),
    macro_steps: MacroSteps::NONE,
    rumble: (0, 0),
    player_lights: 0,
    host_leds: 0,
    turbo: 0,
    config: ConfigView {
        slot: 0,
        name: Name::EMPTY,
        settings: Settings::new(),
        generation: 0,
        unsaved: false,
        pending_mode: None,
        led_brightness: padii_config::DEFAULT_LED_BRIGHTNESS,
        style: ScreenStyle { theme: 0, inverted_bar: None, icons: None },
    },
    host: HostView::NONE,
}));

pub fn publish(f: impl FnOnce(&mut Snapshot)) {
    SNAPSHOT.lock(|s| f(&mut s.borrow_mut()));
}

pub fn read() -> Snapshot {
    SNAPSHOT.lock(|s| *s.borrow())
}

/// Reads the snapshot and restarts the sticky fields: the screen's read.
/// One reader only (the screen).
pub fn take() -> Snapshot {
    SNAPSHOT.lock(|s| {
        let mut s = s.borrow_mut();
        let v = *s;
        s.pins_seen = 0;
        s.buttons_seen = Buttons::NONE;
        s.dpad_seen = Dpad::NONE;
        s.macro_seen = (Buttons::NONE, Dpad::NONE);
        s.macro_steps.clear();
        v
    })
}
