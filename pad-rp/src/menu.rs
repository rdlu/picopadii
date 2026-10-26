//! The small OLED menu (M2 part G, configuration §7.4): Start in the
//! Fn key opens it.
//!
//! The fixed keys (owner, 2026-10-26): Start (S2) confirms, Back (S1)
//! goes back one level, Home (A1) exits the layer.
//!
//! - **The list**: Theme, Default mode, LEDs, BOOTSEL; on a model with no
//!   Fn key (only the fallback combo, which opens the menu) first the
//!   Quick settings, User layer and Profiles, which open those layers
//!   ([`entries`]). Up/Down move (both Up keys of the S16; around the
//!   ends; the list scrolls past [`VISIBLE`] lines), Start or Right
//!   opens an entry, Back goes back to the layer the menu came from (or
//!   exits, when the menu was the entry point), Home exits.
//! - **Inside an entry** (owner, round 8: classic full-screen lists in the
//!   list's style): Start keeps the choice and goes back to the list,
//!   Back goes back to the list without it, Home exits without it. The
//!   choice is a preview until Start: nothing in the RAM config changes
//!   before, so a back or an exit leaves it as it was.
//!   - *Theme*: a list of the build's themes, [`VISIBLE`] lines at a
//!     time (it scrolls). Up/Down move; the screen draws the page in the
//!     theme under the cursor.
//!   - *Default mode*: a list of XInput, HID, keyboard, Switch (not learn
//!     mode). Start makes it the global default mode, used at the next
//!     plug-in; no restart here (the layer's input mode picker does that).
//!   - *LEDs*, two rows ([`LedRow`]): Up/Down select the row, Left/Right
//!     change its value: the LED setting, or the brightness in steps of
//!     10 % (the layer's brightness keys). The lights show the chosen
//!     brightness at once ([`Layer::preview_brightness`]). The settings
//!     are "From profile" and the built-in effects that this firmware
//!     runs ([`LedEffect::implemented`]: `Pressed` in M2): an effect that
//!     the lights cannot show is not offered, as its preview would be a
//!     lie; M3's effects join the list by themselves. A setting that is
//!     not on the list (one that gamepadii set: an effect of M3, a custom
//!     preset) is kept as the first choice after "From profile", marked
//!     `M3`, so Back and Start on it change nothing.
//!   - *BOOTSEL*: a confirmation. Start held for [`BOOTSEL_HOLD_MS`]
//!     restarts into the ROM's USB bootloader (the BOOTSEL hotkey's
//!     path); a release before that does nothing.
//!
//! Every change is RAM only, as the layer's quick functions: the unsaved
//! icon shows it, and the save key (Capture, on the layer's keys page)
//! saves.
//!
//! Pure: no hardware types. The host tests include this file.

use crate::board::keys;
use crate::config::{self, Config};
use crate::layer::{BACK, Ctx, EXIT, Layer, OK, Outcome, Page, Which, step_brightness};
use crate::mode::Mode;
use core::fmt::Write as _;
use heapless::{String, Vec};
use pad_boards::{KeyId, Model};
use pad_config::{DEFAULT_THEME, LedEffect, LedSetting};

/// How long Start is held to confirm BOOTSEL.
pub const BOOTSEL_HOLD_MS: u64 = 2000;

/// The lines of a list that show at once (the theme list scrolls).
pub const VISIBLE: u8 = 4;

/// The entries of the list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Entry {
    /// A layer (on a model with no Fn key: the menu is its only way in).
    Layer(Which),
    Theme,
    DefaultMode,
    Leds,
    Bootsel,
}

impl Entry {
    pub const fn label(self) -> &'static str {
        match self {
            Entry::Layer(w) => w.title(),
            Entry::Theme => "Theme",
            Entry::DefaultMode => "Default mode",
            Entry::Leds => "LEDs",
            Entry::Bootsel => "BOOTSEL",
        }
    }
}

const SETTINGS: [Entry; 4] = [Entry::Theme, Entry::DefaultMode, Entry::Leds, Entry::Bootsel];
const WITH_LAYERS: [Entry; 7] = [
    Entry::Layer(Which::Quick),
    Entry::Layer(Which::User),
    Entry::Layer(Which::Profiles),
    Entry::Theme,
    Entry::DefaultMode,
    Entry::Leds,
    Entry::Bootsel,
];

/// The list of `model`: the settings; first the layers on a model with
/// no Fn key (Fn + Start, Select, Capture open them elsewhere).
pub fn entries(model: &Model) -> &'static [Entry] {
    if model.fn_key.is_some() { &SETTINGS } else { &WITH_LAYERS }
}

/// The modes the default can be: the boot keys' modes, not learn mode
/// (a tool mode).
pub const MODES: [Mode; 4] = [Mode::XInput, Mode::Hid, Mode::Keyboard, Mode::Switch];

/// The name of a mode in the default mode list (the which-key labels
/// say `Kbd`; here there is room).
pub const fn mode_label(m: Mode) -> &'static str {
    match m {
        Mode::Keyboard => "Keyboard",
        m => m.name(),
    }
}

/// The hold of Start on the BOOTSEL confirmation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hold {
    Idle,
    /// Start went down; the next tick starts the time.
    Pressed,
    /// Held since this time (ms).
    Since(u64),
}

/// The rows of the LEDs entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LedRow {
    Effect,
    Brightness,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuPage {
    List,
    /// `at`: the index in the build's themes (`Ctx::themes`); `top`: the
    /// first one shown.
    Theme {
        at: u8,
        top: u8,
    },
    /// `at`: the index in [`MODES`].
    DefaultMode {
        at: u8,
    },
    /// `from`: the setting when the entry opened (the choices come from
    /// it, [`led_choices`]); `at`: the index in them.
    Leds {
        row: LedRow,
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
    /// The selected entry of the list (kept while the pad runs), and the
    /// first one shown.
    pub cursor: u8,
    pub top: u8,
    pub page: MenuPage,
}

impl Default for Menu {
    fn default() -> Self {
        Self::new()
    }
}

impl Menu {
    pub const fn new() -> Self {
        Self { cursor: 0, top: 0, page: MenuPage::List }
    }

    /// The selected entry on `model`'s list.
    pub fn entry(&self, model: &Model) -> Entry {
        let e = entries(model);
        e[self.cursor as usize % e.len()]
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

/// `at` moved one step forward (down, right) or back, around `n` choices.
fn step(at: u8, n: usize, forward: bool) -> u8 {
    let n = n.max(1) as u8;
    if forward { (at + 1) % n } else { (at + n - 1) % n }
}

/// The first line shown so that `at` shows, from the last `top`, with
/// [`VISIBLE`] lines of `n`: it moves only when the cursor leaves the
/// window (a wrap around moves it to the other end).
pub fn scroll(top: u8, at: u8, n: usize) -> u8 {
    let last = (n as u8).saturating_sub(VISIBLE);
    if at < top {
        at
    } else if at >= top + VISIBLE {
        at + 1 - VISIBLE
    } else {
        top.min(last)
    }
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

/// The name of an LED setting in the LEDs entry and the list: `From
/// profile`, `Pressed`, `Rainbow M3`, `Preset 3 M3` (`M3`: the lights
/// run `Pressed` until M3 builds it).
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

/// A brightness in the LEDs entry and the list: `60%`, `off`.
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
        if key == EXIT {
            return Outcome { close: true, ..Outcome::default() };
        }
        let d = dir(key);
        let vertical = matches!(d, Some(Dir::Up | Dir::Down));
        let forward = matches!(d, Some(Dir::Down | Dir::Right));
        let list = entries(ctx.model);
        let m = &mut self.menu;
        match m.page {
            MenuPage::List => match (key, d) {
                (BACK, _) => match self.menu_from {
                    Some(w) => self.page = Some(Page::Keys(w)),
                    None => return Outcome { close: true, ..Outcome::default() },
                },
                (_, Some(Dir::Up | Dir::Down)) => {
                    m.cursor = step(m.cursor, list.len(), forward);
                    m.top = scroll(m.top, m.cursor, list.len());
                }
                (OK, _) | (_, Some(Dir::Right)) => {
                    m.page = match m.entry(ctx.model) {
                        Entry::Layer(w) => {
                            self.page = Some(Page::Keys(w));
                            self.from_menu = true;
                            return Outcome::default();
                        }
                        Entry::Theme => {
                            let at = theme_at(cfg, ctx);
                            MenuPage::Theme { at, top: scroll(0, at, ctx.themes.len()) }
                        }
                        Entry::DefaultMode => {
                            let now = config::mode_of(cfg.global.default_mode);
                            MenuPage::DefaultMode { at: MODES.iter().position(|x| *x == now).unwrap_or(0) as u8 }
                        }
                        Entry::Leds => {
                            let from = cfg.global.leds;
                            let at = led_choices(from).iter().position(|s| *s == from).unwrap_or(0) as u8;
                            MenuPage::Leds { row: LedRow::Effect, from, at, brightness: cfg.global.led_brightness }
                        }
                        Entry::Bootsel => MenuPage::Bootsel { hold: Hold::Idle },
                    }
                }
                _ => {}
            },
            _ if key == BACK => m.page = MenuPage::List,
            MenuPage::Theme { at, top } => {
                if vertical {
                    let at = step(at, ctx.themes.len(), forward);
                    m.page = MenuPage::Theme { at, top: scroll(top, at, ctx.themes.len()) };
                } else if key == OK {
                    m.page = MenuPage::List;
                    let Some(id) = ctx.themes.get(at as usize) else { return Outcome::default() };
                    if cfg.global.theme.as_str() == *id {
                        return Outcome::default();
                    }
                    cfg.edit_global(|g| g.theme = String::try_from(*id).unwrap_or_default());
                    return Outcome { changed: true, ..Outcome::default() };
                }
            }
            MenuPage::DefaultMode { at } => {
                if vertical {
                    m.page = MenuPage::DefaultMode { at: step(at, MODES.len(), forward) };
                } else if key == OK {
                    m.page = MenuPage::List;
                    let mode = config::input_mode_of(MODES[at as usize % MODES.len()]);
                    if cfg.global.default_mode == mode {
                        return Outcome::default();
                    }
                    cfg.edit_global(|g| g.default_mode = mode);
                    return Outcome { changed: true, ..Outcome::default() };
                }
            }
            MenuPage::Leds { row, from, at, brightness } => match (key, d) {
                (_, Some(Dir::Up | Dir::Down)) => {
                    let row = match row {
                        LedRow::Effect => LedRow::Brightness,
                        LedRow::Brightness => LedRow::Effect,
                    };
                    m.page = MenuPage::Leds { row, from, at, brightness };
                }
                (_, Some(Dir::Left | Dir::Right)) => {
                    m.page = match row {
                        LedRow::Effect => {
                            MenuPage::Leds { row, from, at: step(at, led_choices(from).len(), forward), brightness }
                        }
                        LedRow::Brightness => {
                            MenuPage::Leds { row, from, at, brightness: step_brightness(brightness, forward) }
                        }
                    };
                }
                (OK, _) => {
                    m.page = MenuPage::List;
                    let leds = led_choices(from).get(at as usize).copied().unwrap_or(from);
                    if (cfg.global.leds, cfg.global.led_brightness) == (leds, brightness) {
                        return Outcome::default();
                    }
                    cfg.edit_global(|g| {
                        g.leds = leds;
                        g.led_brightness = brightness;
                    });
                    return Outcome { changed: true, ..Outcome::default() };
                }
                _ => {}
            },
            MenuPage::Bootsel { .. } => {
                if key == OK {
                    m.page = MenuPage::Bootsel { hold: Hold::Pressed };
                }
            }
        }
        Outcome::default()
    }

    /// The menu is open on the BOOTSEL confirmation and Start went down:
    /// the config service calls [`Layer::menu_tick`] each 20 ms or so.
    pub fn holding(&self) -> bool {
        self.page == Some(Page::Menu)
            && matches!(self.menu.page, MenuPage::Bootsel { hold: Hold::Pressed | Hold::Since(_) })
    }

    /// The time, and whether Start is still down: a release ends the
    /// hold (and counts as the last key for the idle close), a hold of
    /// [`BOOTSEL_HOLD_MS`] asks for BOOTSEL.
    pub fn menu_tick(&mut self, now_ms: u64, start_held: bool) -> Outcome {
        if !self.holding() {
            return Outcome::default();
        }
        let MenuPage::Bootsel { hold } = self.menu.page else { return Outcome::default() };
        let hold = match (hold, start_held) {
            (_, false) => {
                self.touch(now_ms);
                Hold::Idle
            }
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
