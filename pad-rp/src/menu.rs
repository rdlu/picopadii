//! The small OLED menu (M2 part G, configuration §7.4): A1 in the system
//! layer opens it.
//!
//! - **The list**: Theme, Default mode, LEDs, BOOTSEL. Up/Down move
//!   (both Up keys of the S16), A1 or Right opens an entry, S1 goes back
//!   to the layer's keys page, S2 closes the layer.
//! - **Inside an entry** (the picker line, owner 2026-10-26): Left/Right
//!   change the choice, A1 keeps it and goes back to the list, S1 goes
//!   back to the list without it, S2 closes the layer without it. The
//!   choice is a preview until A1: nothing in the RAM config changes
//!   before, so a close or a back leaves it as it was.
//!   - *Theme*: the screen shows the main screen in the chosen theme.
//!   - *Default mode*: XInput, HID, keyboard, Switch (not learn mode).
//!     A1 makes it the global default mode, used at the next plug-in; no
//!     restart here (the layer's input mode picker does that).
//!   - *LEDs*, two axes: Left/Right the LED setting, Up/Down the
//!     brightness in steps of 10 % (the layer's brightness keys). The
//!     lights show the chosen brightness at once
//!     ([`Layer::preview_brightness`]). The settings are "From profile"
//!     and the built-in effects that this firmware runs
//!     ([`LedEffect::implemented`]: `Pressed` in M2): an effect that the
//!     lights cannot show is not offered, as its preview would be a lie;
//!     M3's effects join the list by themselves. A setting that is not
//!     on the list (one that gamepadii set: an effect of M3, a custom
//!     preset) is kept as the first choice after "From profile", marked
//!     `M3`, so S1 and A1 on it change nothing.
//!   - *BOOTSEL*: a confirmation. A1 held for [`BOOTSEL_HOLD_MS`] restarts
//!     into the ROM's USB bootloader (the BOOTSEL hotkey's path); a
//!     release before that does nothing.
//!
//! Every change is RAM only, as the layer's quick functions: the unsaved
//! icon shows it, and the save key (A2, on the layer's keys page) saves.
//!
//! Pure: no hardware types. The host tests include this file.

use crate::board::keys;
use crate::config::{self, Config};
use crate::layer::{BACK, CLOSE, Ctx, Layer, MENU, Outcome, Page, step_brightness};
use crate::mode::Mode;
use core::fmt::Write as _;
use heapless::{String, Vec};
use pad_boards::KeyId;
use pad_config::{DEFAULT_THEME, LedEffect, LedSetting};

/// How long A1 is held to confirm BOOTSEL.
pub const BOOTSEL_HOLD_MS: u64 = 2000;

/// The entries, in list order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Entry {
    Theme,
    DefaultMode,
    Leds,
    Bootsel,
}

impl Entry {
    pub const ALL: [Entry; 4] = [Entry::Theme, Entry::DefaultMode, Entry::Leds, Entry::Bootsel];

    pub const fn label(self) -> &'static str {
        match self {
            Entry::Theme => "Theme",
            Entry::DefaultMode => "Default mode",
            Entry::Leds => "LEDs",
            Entry::Bootsel => "BOOTSEL",
        }
    }
}

/// The modes the default can be: the boot keys' modes, not learn mode
/// (a tool mode).
pub const MODES: [Mode; 4] = [Mode::XInput, Mode::Hid, Mode::Keyboard, Mode::Switch];

/// The hold of A1 on the BOOTSEL confirmation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hold {
    Idle,
    /// A1 went down; the next tick starts the time.
    Pressed,
    /// Held since this time (ms).
    Since(u64),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuPage {
    List,
    /// `at`: the index in the build's themes (`Ctx::themes`).
    Theme {
        at: u8,
    },
    /// `at`: the index in [`MODES`].
    DefaultMode {
        at: u8,
    },
    /// `from`: the setting when the entry opened (the choices come from
    /// it, [`led_choices`]); `at`: the index in them.
    Leds {
        from: LedSetting,
        at: u8,
        brightness: u8,
    },
    Bootsel {
        hold: Hold,
    },
}

/// The menu's state, in the layer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Menu {
    /// The selected entry of the list (kept while the pad runs).
    pub cursor: u8,
    pub page: MenuPage,
}

impl Default for Menu {
    fn default() -> Self {
        Self::new()
    }
}

impl Menu {
    pub const fn new() -> Self {
        Self { cursor: 0, page: MenuPage::List }
    }

    pub fn entry(&self) -> Entry {
        Entry::ALL[self.cursor as usize % Entry::ALL.len()]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Dir {
    Up,
    Down,
    Left,
    Right,
}

fn dir(key: KeyId) -> Option<Dir> {
    match key {
        keys::UP | keys::UP2 => Some(Dir::Up),
        keys::DOWN => Some(Dir::Down),
        keys::LEFT => Some(Dir::Left),
        keys::RIGHT => Some(Dir::Right),
        _ => None,
    }
}

/// `at` moved one step left or right, around `n` choices.
fn step(at: u8, n: usize, right: bool) -> u8 {
    let n = n.max(1) as u8;
    if right { (at + 1) % n } else { (at + n - 1) % n }
}

/// The index of the configured theme in the build's themes: the default
/// theme for one the build does not have (as the screen does).
pub fn theme_at(cfg: &Config, ctx: &Ctx) -> u8 {
    let at = |id: &str| ctx.themes.iter().position(|t| *t == id);
    at(cfg.global.theme.as_str()).or_else(|| at(DEFAULT_THEME)).unwrap_or(0) as u8
}

/// The LED settings that the entry offers, starting from `from`: "From
/// profile", the built-in effects that this firmware runs, and `from`
/// itself when it is none of those.
pub fn led_choices(from: LedSetting) -> Vec<LedSetting, 10> {
    let mut v = Vec::new();
    let _ = v.push(LedSetting::FromProfile);
    if from != LedSetting::FromProfile && !runs(from) {
        let _ = v.push(from);
    }
    for e in LedEffect::ALL.into_iter().filter(|e| e.implemented()) {
        let _ = v.push(LedSetting::Builtin(e));
    }
    v
}

/// The lights run this setting as it is (M2: `Pressed`, and "From
/// profile", which resolves to the profile's choice).
fn runs(s: LedSetting) -> bool {
    match s {
        LedSetting::FromProfile => true,
        LedSetting::Builtin(e) => e.implemented(),
        LedSetting::Custom(_) => false,
    }
}

/// The name of an LED setting on the picker line and in the list:
/// `From profile`, `Pressed`, `Rainbow M3`, `Preset 3 M3` (`M3`: the
/// lights run `Pressed` until M3 builds it).
pub fn led_name(s: LedSetting) -> String<16> {
    let mut t = String::new();
    match s {
        LedSetting::FromProfile => t.push_str("From profile").unwrap_or_default(),
        LedSetting::Builtin(e) => t.push_str(e.name()).unwrap_or_default(),
        LedSetting::Custom(n) => write!(t, "Preset {}", u16::from(n) + 1).unwrap_or_default(),
    }
    if !runs(s) {
        let _ = t.push_str(" M3");
    }
    t
}

/// A brightness on the picker line and in the list: `60%`, `off`.
pub fn brightness_text(p: u8) -> String<4> {
    let mut t = String::new();
    if p == 0 {
        t.push_str("off").unwrap_or_default();
    } else {
        write!(t, "{p}%").unwrap_or_default();
    }
    t
}

/// How far the BOOTSEL hold is, in percent, at `now_ms`.
pub fn hold_progress(hold: Hold, now_ms: u64) -> Option<u8> {
    match hold {
        Hold::Idle => None,
        Hold::Pressed => Some(0),
        Hold::Since(t) => Some((now_ms.saturating_sub(t).min(BOOTSEL_HOLD_MS) * 100 / BOOTSEL_HOLD_MS) as u8),
    }
}

// The menu is a page of the layer: its keys come through `Layer::press`.
impl Layer {
    /// A key on the menu page.
    pub(crate) fn on_menu(&mut self, key: KeyId, cfg: &mut Config, ctx: &Ctx) -> Outcome {
        if key == CLOSE {
            self.menu.page = MenuPage::List;
            return Outcome { close: true, ..Outcome::default() };
        }
        let d = dir(key);
        let m = &mut self.menu;
        match m.page {
            MenuPage::List => match (key, d) {
                (BACK, _) => self.page = Some(Page::Keys),
                (_, Some(Dir::Up)) => m.cursor = step(m.cursor, Entry::ALL.len(), false),
                (_, Some(Dir::Down)) => m.cursor = step(m.cursor, Entry::ALL.len(), true),
                (MENU, _) | (_, Some(Dir::Right)) => {
                    m.page = match m.entry() {
                        Entry::Theme => MenuPage::Theme { at: theme_at(cfg, ctx) },
                        Entry::DefaultMode => {
                            let now = config::mode_of(cfg.global.default_mode);
                            MenuPage::DefaultMode { at: MODES.iter().position(|x| *x == now).unwrap_or(0) as u8 }
                        }
                        Entry::Leds => {
                            let from = cfg.global.leds;
                            let at = led_choices(from).iter().position(|s| *s == from).unwrap_or(0) as u8;
                            MenuPage::Leds { from, at, brightness: cfg.global.led_brightness }
                        }
                        Entry::Bootsel => MenuPage::Bootsel { hold: Hold::Idle },
                    }
                }
                _ => {}
            },
            _ if key == BACK => m.page = MenuPage::List,
            MenuPage::Theme { at } => match (key, d) {
                (_, Some(Dir::Left | Dir::Right)) => {
                    m.page = MenuPage::Theme { at: step(at, ctx.themes.len(), d == Some(Dir::Right)) };
                }
                (MENU, _) => {
                    m.page = MenuPage::List;
                    let Some(id) = ctx.themes.get(at as usize) else { return Outcome::default() };
                    cfg.edit_global(|g| g.theme = String::try_from(*id).unwrap_or_default());
                    return Outcome { changed: true, ..Outcome::default() };
                }
                _ => {}
            },
            MenuPage::DefaultMode { at } => match (key, d) {
                (_, Some(Dir::Left | Dir::Right)) => {
                    m.page = MenuPage::DefaultMode { at: step(at, MODES.len(), d == Some(Dir::Right)) };
                }
                (MENU, _) => {
                    m.page = MenuPage::List;
                    let mode = MODES[at as usize % MODES.len()];
                    cfg.edit_global(|g| g.default_mode = config::input_mode_of(mode));
                    return Outcome { changed: true, ..Outcome::default() };
                }
                _ => {}
            },
            MenuPage::Leds { from, at, brightness } => match (key, d) {
                (_, Some(Dir::Left | Dir::Right)) => {
                    let at = step(at, led_choices(from).len(), d == Some(Dir::Right));
                    m.page = MenuPage::Leds { from, at, brightness };
                }
                (_, Some(Dir::Up | Dir::Down)) => {
                    let brightness = step_brightness(brightness, d == Some(Dir::Up));
                    m.page = MenuPage::Leds { from, at, brightness };
                }
                (MENU, _) => {
                    m.page = MenuPage::List;
                    let leds = led_choices(from).get(at as usize).copied().unwrap_or(from);
                    cfg.edit_global(|g| {
                        g.leds = leds;
                        g.led_brightness = brightness;
                    });
                    return Outcome { changed: true, ..Outcome::default() };
                }
                _ => {}
            },
            MenuPage::Bootsel { .. } => {
                if key == MENU {
                    m.page = MenuPage::Bootsel { hold: Hold::Pressed };
                }
            }
        }
        Outcome::default()
    }

    /// The menu is open on the BOOTSEL confirmation and A1 went down:
    /// the config service calls [`Layer::menu_tick`] each 20 ms or so.
    pub fn holding(&self) -> bool {
        self.page == Some(Page::Menu)
            && matches!(self.menu.page, MenuPage::Bootsel { hold: Hold::Pressed | Hold::Since(_) })
    }

    /// The time, and whether A1 is still down: a release ends the hold, a
    /// hold of [`BOOTSEL_HOLD_MS`] asks for BOOTSEL.
    pub fn menu_tick(&mut self, now_ms: u64, a1_held: bool) -> Outcome {
        if !self.holding() {
            return Outcome::default();
        }
        let MenuPage::Bootsel { hold } = self.menu.page else { return Outcome::default() };
        let hold = match (hold, a1_held) {
            (_, false) => Hold::Idle,
            (Hold::Since(t), true) if now_ms.saturating_sub(t) >= BOOTSEL_HOLD_MS => {
                self.menu.page = MenuPage::List;
                self.page = None;
                return Outcome { bootsel: true, ..Outcome::default() };
            }
            (Hold::Since(t), true) => Hold::Since(t),
            (_, true) => Hold::Since(now_ms),
        };
        self.menu.page = MenuPage::Bootsel { hold };
        Outcome::default()
    }

    /// The brightness the lights show now: the LEDs entry's preview.
    pub fn preview_brightness(&self) -> Option<u8> {
        match (self.page, self.menu.page) {
            (Some(Page::Menu), MenuPage::Leds { brightness, .. }) => Some(brightness),
            _ => None,
        }
    }
}
