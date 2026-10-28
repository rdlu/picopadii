//! The small OLED menu (M2 part G, configuration §7.4): Start in the
//! Fn key opens it.
//!
//! The keys (owner, 2026-10-26; round 9): Start (S2) and A (B1) confirm,
//! Back (S1), B (B2), L3 and R3 (both L3 keys of the S16) go back one
//! level, Home (A1) exits the layer ([`confirms`], [`goes_back`]). The
//! directions move; both Up keys are Up (the big thumb Up is never a
//! confirm key: some models, e.g. the S12 Pro, have no other Up). Only
//! the menu's pages read them so: in a layer every key is its function.
//!
//! - **The list** (round 9, owner: the menu has everything the quick
//!   settings layer has, for people who prefer menus): Profiles, Input
//!   mode, SOCD, D-pad, Turbo (round 13), LEDs, Theme, Default mode,
//!   Save, BOOTSEL; on a
//!   model with no Fn key (only the fallback combo, which opens the menu)
//!   first the Quick settings and User layer, which open those layers
//!   ([`entries`]). Up/Down move (around the ends; the list scrolls past
//!   [`VISIBLE`] lines), confirm or Right opens an entry (Save saves at
//!   once, the menu stays), back goes back to the layer the menu came
//!   from (or exits, when the menu was the entry point), Home exits.
//! - **Inside an entry** (owner, round 8: classic full-screen lists in the
//!   list's style): Start keeps the choice and goes back to the list,
//!   Back goes back to the list without it, Home exits without it. The
//!   choice is a preview until Start: nothing in the RAM config changes
//!   before, so a back or an exit leaves it as it was.
//!   - *Profiles*: P1–P16, each with its name (`P1 Default`), the empty
//!     ones tagged `empty`, the active one checked. Confirm switches (a
//!     go key: the layer closes, unless "keep open"), with the
//!     unsaved-changes prompt when the active profile has changes; on an
//!     empty slot a banner says so.
//!   - *Input mode*: XInput, HID, Keyboard, Switch, the running one
//!     tagged `now`. Confirm on another one restarts the pad in it (and
//!     makes it the default in RAM), as the quick settings' picker; on
//!     the running one it becomes the default mode.
//!   - *SOCD*, *D-pad*: the modes of the active profile, the current one
//!     checked; confirm sets it (RAM).
//!   - *Turbo* (round 13; round 15: two rows, [`TurboRow`], as the
//!     LEDs entry): the turbo rate, `Rate ◀ 10/s ▶`, and the menu hold,
//!     `Hold ◀ 3.0 s ▶` (how long the Fn key held alone opens this
//!     menu, the global `fn_hold_ms`). Up/Down select the row (no
//!     repeat), Left/Right change its value: the rate by 1 within
//!     [`TURBO_RATES`], the hold by [`HOLD_STEP_MS`] within
//!     [`HOLD_RANGE_MS`] (no wrap around: the ends are ends, not
//!     neighbours). Confirm keeps both (global, RAM: the input loop gets
//!     them with the next runtime, at once), back drops both.
//!   - *Theme*, three rows ([`ThemeRow`], round 11, owner: in the style
//!     of the LEDs entry): the theme, the bar (normal or inverted) and
//!     the sidebar (text or icons). Up/Down select the row, Left/Right
//!     change its value (the theme through the build's themes, around
//!     the ends). The bar and the sidebar have a first value "Auto":
//!     the setting not set, the theme's own choice ([`BAR_CHOICES`],
//!     [`SIDEBAR_CHOICES`]); a setting left there stays not set. The
//!     screen draws the whole page in the chosen theme with the chosen
//!     bar and sidebar ([`preview_look`]). Confirm keeps all three, back
//!     drops all three.
//!   - *Default mode*: a list of XInput, HID, keyboard, Switch (not learn
//!     mode). Start makes it the global default mode, used at the next
//!     plug-in; no restart here (the layer's input mode picker does that).
//!   - *LEDs*, two rows ([`LedRow`]): Up/Down select the row, Left/Right
//!     change its value: the LED setting, or the brightness by the
//!     layer's brightness steps ([`crate::layer::BRIGHTNESS_STEPS`]:
//!     finer at the low end). The lights show the chosen
//!     setting and brightness at once ([`Layer::preview_leds`],
//!     [`Layer::preview_brightness`]; M3 part C). The settings are "From
//!     profile" and the built-in effects that this firmware runs
//!     ([`LedEffect::implemented`]: every effect since M3): an effect
//!     that the lights cannot show is not offered, as its preview would
//!     be a lie; a new effect joins the list by itself. A setting that is
//!     not on the list (a custom preset, which gamepadii sets) is kept as
//!     the first choice after "From profile", so Back and Start on it
//!     change nothing.
//!   - *BOOTSEL*: a confirmation. Start held for [`BOOTSEL_HOLD_MS`]
//!     restarts into the ROM's USB bootloader (the BOOTSEL hotkey's
//!     path); a release before that does nothing.
//!
//! **Auto-repeat** (round 14, owner: like a keyboard): a held Up/Down in
//! the list and the list pages, and a held Left/Right on a value row
//! (Turbo's rate and hold, the LEDs' effect and brightness, the Theme page's
//! three values), step at the press, again after [`REPEAT_DELAY_MS`],
//! then each [`REPEAT_EVERY_MS`]. Core 0 sends presses only: the config
//! service ticks [`Layer::repeat_tick`] each 20 ms with the held keys
//! from the snapshot, as for the BOOTSEL hold. The repeat ends at the
//! release, at another key, on another page, and at an end of the value
//! (a repeat never wraps; a new press does where the row wraps). Not in
//! the layers: their keys are functions.
//!
//! Every change is RAM only, as the layer's quick functions: the unsaved
//! icon shows it, and the save key (Capture, on the layer's keys page)
//! saves.
//!
//! Pure: no hardware types. The host tests include this file.

use crate::board::keys;
use crate::config::{self, Config};
use crate::layer::{BACK, Ctx, EXIT, Layer, Message, OK, Outcome, Page, Restart, Which, step_brightness};
use crate::mode::Mode;
use crate::zen::Calm;
use core::fmt::Write as _;
use heapless::{String, Vec};
use pad_boards::{KeyId, Model};
use pad_config::{
    DEFAULT_THEME, LedEffect, LedSetting, MAX_FN_HOLD_MS, MAX_PROFILES, MAX_TURBO_RATE, MIN_FN_HOLD_MS, MIN_TURBO_RATE,
    Sidebar,
};
use pad_core::{DpadMode, SocdMode};

/// A confirm key of the menu: Start, or A (B1).
pub fn confirms(key: KeyId) -> bool {
    key == OK || key == keys::B1
}

/// A back key of the menu: Back, B (B2), L3 or R3 (and the S16's second
/// L3).
pub fn goes_back(key: KeyId) -> bool {
    matches!(key, BACK | keys::B2 | keys::L3 | keys::R3 | keys::L3B)
}

/// How long Start is held to confirm BOOTSEL.
pub const BOOTSEL_HOLD_MS: u64 = 2000;

/// Auto-repeat (round 14, owner: like a keyboard): a held direction key
/// steps once at the press, again after [`REPEAT_DELAY_MS`], then each
/// [`REPEAT_EVERY_MS`] until the release. Up/Down in the lists, Left/Right
/// on the value rows (`◀ ▶`); not in the layers (their keys are
/// functions), not Up/Down between the rows of the LEDs and Theme pages.
pub const REPEAT_DELAY_MS: u64 = 400;
/// The repeat's period (12.5 steps a second): from 2/s to 30/s on the
/// Turbo page in about 2.6 s, P1 to P16 in about 1.6 s.
pub const REPEAT_EVERY_MS: u64 = 80;

/// The lines of a list that show at once (a longer one scrolls): five
/// since round 14, as pad-screen draws (`pad_screen::menu::VISIBLE`).
pub const VISIBLE: u8 = 5;

/// The entries of the list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Entry {
    /// A layer (on a model with no Fn key: the menu is its only way in).
    Layer(Which),
    Profiles,
    InputMode,
    Socd,
    Dpad,
    Turbo,
    Leds,
    Zen,
    Theme,
    DefaultMode,
    Save,
    Bootsel,
}

impl Entry {
    pub const fn label(self) -> &'static str {
        match self {
            Entry::Layer(w) => w.title(),
            Entry::Profiles => "Profiles",
            Entry::InputMode => "Input mode",
            Entry::Socd => "SOCD",
            Entry::Dpad => "D-pad",
            Entry::Turbo => "Turbo",
            Entry::Leds => "LEDs",
            Entry::Zen => "Zen",
            Entry::Theme => "Theme",
            Entry::DefaultMode => "Default mode",
            Entry::Save => "Save",
            Entry::Bootsel => "BOOTSEL",
        }
    }
}

/// The order (round 9): what a player changes most first, then the
/// look, then the rare ones. Turbo (round 13) with the other game
/// settings, after the D-pad. Zen (round 15) with the look, after the
/// LEDs.
const SETTINGS: [Entry; 11] = [
    Entry::Profiles,
    Entry::InputMode,
    Entry::Socd,
    Entry::Dpad,
    Entry::Turbo,
    Entry::Leds,
    Entry::Zen,
    Entry::Theme,
    Entry::DefaultMode,
    Entry::Save,
    Entry::Bootsel,
];
/// The menu's Profiles page does what the profiles layer does, so only
/// the other two layers come first.
const WITH_LAYERS: [Entry; 13] = [
    Entry::Layer(Which::Quick),
    Entry::Layer(Which::User),
    Entry::Profiles,
    Entry::InputMode,
    Entry::Socd,
    Entry::Dpad,
    Entry::Turbo,
    Entry::Leds,
    Entry::Zen,
    Entry::Theme,
    Entry::DefaultMode,
    Entry::Save,
    Entry::Bootsel,
];

/// The zen states of the Zen page's Now row, in the tap's order.
pub const ZEN_STATES: [Calm; 3] = [Calm::Normal, Calm::Zen, Calm::Off];

/// A zen state on the Zen page and in the list.
pub const fn zen_label(c: Calm) -> &'static str {
    match c {
        Calm::Normal => "Normal",
        Calm::Zen => "Zen",
        Calm::Off => "Off",
    }
}

/// The Tap row's value.
pub const fn on_off(on: bool) -> &'static str {
    if on { "On" } else { "Off" }
}

/// The SOCD modes of the SOCD page, in the cycle's order.
pub const SOCD_MODES: [SocdMode; 5] =
    [SocdMode::Neutral, SocdMode::LastWins, SocdMode::UpPriority, SocdMode::FirstWins, SocdMode::Off];
/// The D-pad modes of the D-pad page.
pub const DPAD_MODES: [DpadMode; 3] = [DpadMode::Digital, DpadMode::LeftStick, DpadMode::RightStick];

/// A SOCD mode on the SOCD page.
pub const fn socd_label(m: SocdMode) -> &'static str {
    match m {
        SocdMode::Neutral => "Neutral",
        SocdMode::LastWins => "Last wins",
        SocdMode::UpPriority => "Up priority",
        SocdMode::FirstWins => "First wins",
        SocdMode::Off => "Off",
    }
}

/// A D-pad mode on the D-pad page.
pub const fn dpad_label(m: DpadMode) -> &'static str {
    match m {
        DpadMode::Digital => "D-pad",
        DpadMode::LeftStick => "Left stick",
        DpadMode::RightStick => "Right stick",
    }
}

fn index_of<T: PartialEq>(list: &[T], v: &T) -> u8 {
    list.iter().position(|x| x == v).unwrap_or(0) as u8
}

/// The list of `model`: the settings; first the layers on a model with
/// no Fn key (Fn + Start, Select, Capture open them elsewhere).
pub fn entries(model: &Model) -> &'static [Entry] {
    if model.fn_key.is_some() { &SETTINGS } else { &WITH_LAYERS }
}

/// The turbo rates of the Turbo page, presses per second.
pub const TURBO_RATES: core::ops::RangeInclusive<u8> = MIN_TURBO_RATE..=MAX_TURBO_RATE;

/// A turbo rate on the Turbo page and in the list: `10/s`.
pub fn rate_text(rate: u8) -> String<5> {
    let mut t = String::new();
    write!(t, "{rate}/s").unwrap_or_default();
    t
}

/// The menu hold's step on the Turbo page (round 15): half a second.
pub const HOLD_STEP_MS: u16 = 500;
/// The menu holds of the Turbo page: the global setting's range, 0.5 s
/// to 10 s, so 20 steps.
pub const HOLD_RANGE_MS: core::ops::RangeInclusive<u16> = MIN_FN_HOLD_MS..=MAX_FN_HOLD_MS;

// The steps land on both ends.
const _: () = assert!(MIN_FN_HOLD_MS.is_multiple_of(HOLD_STEP_MS) && MAX_FN_HOLD_MS.is_multiple_of(HOLD_STEP_MS));
// A hold to open the menu is never as short as a tap (round 12, 300 ms):
// a quick press must stay a tap, and the range keeps it so.
const _: () = assert!(MIN_FN_HOLD_MS as u64 * 1000 > pad_core::fnkey::TAP_MAX_US);

/// A menu hold on the Turbo page: `3.0 s` (tenths; the page's values are
/// half seconds, one set from the PC may be finer).
pub fn hold_text(ms: u16) -> String<7> {
    let mut t = String::new();
    write!(t, "{}.{} s", ms / 1000, ms % 1000 / 100).unwrap_or_default();
    t
}

/// The menu hold one step forward or back, on the half seconds (one set
/// from the PC between two goes to the next one that way), within
/// [`HOLD_RANGE_MS`].
pub fn step_hold(ms: u16, forward: bool) -> u16 {
    let at = ms / HOLD_STEP_MS;
    let ms = if forward {
        (at + 1).saturating_mul(HOLD_STEP_MS)
    } else if !ms.is_multiple_of(HOLD_STEP_MS) {
        at * HOLD_STEP_MS
    } else {
        at.saturating_sub(1) * HOLD_STEP_MS
    };
    ms.clamp(*HOLD_RANGE_MS.start(), *HOLD_RANGE_MS.end())
}

/// Every rate's text ([`rate_text`]), for the page's font: it fits them
/// all, so it does not change with Left/Right (N15).
pub const RATE_TEXTS: [&str; 29] = [
    "2/s", "3/s", "4/s", "5/s", "6/s", "7/s", "8/s", "9/s", "10/s", "11/s", "12/s", "13/s", "14/s", "15/s", "16/s",
    "17/s", "18/s", "19/s", "20/s", "21/s", "22/s", "23/s", "24/s", "25/s", "26/s", "27/s", "28/s", "29/s", "30/s",
];
/// Every menu hold's text on the half seconds ([`hold_text`]), the same
/// way.
pub const HOLD_TEXTS: [&str; 20] = [
    "0.5 s", "1.0 s", "1.5 s", "2.0 s", "2.5 s", "3.0 s", "3.5 s", "4.0 s", "4.5 s", "5.0 s", "5.5 s", "6.0 s",
    "6.5 s", "7.0 s", "7.5 s", "8.0 s", "8.5 s", "9.0 s", "9.5 s", "10.0 s",
];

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

/// The rows of the Theme entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeRow {
    Theme,
    Bar,
    Sidebar,
}

impl ThemeRow {
    /// The row's index on the page, from the top.
    pub const fn index(self) -> usize {
        self as usize
    }

    const fn step(self, forward: bool) -> Self {
        match (self, forward) {
            (ThemeRow::Theme, true) | (ThemeRow::Sidebar, false) => ThemeRow::Bar,
            (ThemeRow::Bar, true) | (ThemeRow::Theme, false) => ThemeRow::Sidebar,
            (ThemeRow::Sidebar, true) | (ThemeRow::Bar, false) => ThemeRow::Theme,
        }
    }
}

/// The Bar row's values, in the order Left/Right cycle them: not set
/// (the theme's own choice, shown "Auto"), normal, inverted. The same
/// order as pad-screen's `menu::BAR_VALUES`.
pub const BAR_CHOICES: [Option<bool>; 3] = [None, Some(false), Some(true)];
/// The Sidebar row's values: not set, text, icons (pad-screen's
/// `menu::SIDEBAR_VALUES`).
pub const SIDEBAR_CHOICES: [Option<Sidebar>; 3] = [None, Some(Sidebar::Text), Some(Sidebar::Icons)];

/// The look a page draws in: the theme (its index in the build's
/// themes) and the bar and sidebar settings over its own choices.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Look {
    pub theme: u8,
    pub inverted_bar: Option<bool>,
    pub sidebar: Option<Sidebar>,
}

/// The rows of the Turbo entry (round 15).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TurboRow {
    Rate,
    Hold,
}

impl TurboRow {
    /// The row's index on the page, from the top.
    pub const fn index(self) -> usize {
        self as usize
    }
}

/// The rows of the Zen entry (round 15).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ZenRow {
    /// The zen state now (not saved).
    Now,
    /// The global `zen_tap`: a Fn tap cycles zen.
    Tap,
}

impl ZenRow {
    /// The row's index on the page, from the top.
    pub const fn index(self) -> usize {
        self as usize
    }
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
    /// `at`: the slot; `top`: the first one shown.
    Profiles {
        at: u8,
        top: u8,
    },
    /// `at`: the index in [`MODES`].
    InputMode {
        at: u8,
    },
    /// `at`: the index in [`SOCD_MODES`].
    Socd {
        at: u8,
    },
    /// `at`: the index in [`DPAD_MODES`].
    Dpad {
        at: u8,
    },
    /// `rate`: the rate as chosen, in [`TURBO_RATES`]; `hold`: the menu
    /// hold as chosen (ms), in [`HOLD_RANGE_MS`].
    Turbo {
        row: TurboRow,
        rate: u8,
        hold: u16,
    },
    /// `at`: the index in the build's themes (`Ctx::themes`); `bar`,
    /// `sidebar`: the settings as chosen (`None`: the theme's own).
    Theme {
        row: ThemeRow,
        at: u8,
        bar: Option<bool>,
        sidebar: Option<Sidebar>,
    },
    /// `now`: the zen state as chosen; `tap`: the `zen_tap` setting as
    /// chosen (round 15).
    Zen {
        row: ZenRow,
        now: Calm,
        tap: bool,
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

/// The most LED settings the entry offers: "From profile", `from`, and
/// every built-in effect.
pub const LED_CHOICES: usize = LedEffect::ALL.len() + 2;

/// The LED settings that the entry offers, starting from `from`: "From
/// profile", `from` itself when it is not on the list (a custom preset:
/// gamepadii sets those), and the built-in effects that this firmware
/// runs (every effect since M3).
pub fn led_choices(from: LedSetting) -> Vec<LedSetting, LED_CHOICES> {
    let mut v = Vec::new();
    let _ = v.push(LedSetting::FromProfile);
    if !listed(from) {
        let _ = v.push(from);
    }
    for e in LedEffect::ALL.into_iter().filter(|e| e.implemented()) {
        let _ = v.push(LedSetting::Builtin(e));
    }
    v
}

/// The setting after `from` on the entry's list, around: the
/// `LedEffectCycle` quick function (M3 part C).
pub fn next_led(from: LedSetting) -> LedSetting {
    let c = led_choices(from);
    let at = c.iter().position(|s| *s == from).unwrap_or(0);
    c.get((at + 1) % c.len()).copied().unwrap_or(from)
}

/// The list has this setting without `from`.
fn listed(s: LedSetting) -> bool {
    match s {
        LedSetting::FromProfile => true,
        LedSetting::Builtin(e) => e.implemented(),
        LedSetting::Custom(_) => false,
    }
}

/// The name of an LED setting in the LEDs entry, the list and the
/// banner: `From profile`, `Pressed`, `Preset 3`.
pub fn led_name(s: LedSetting) -> String<16> {
    let mut t = String::new();
    match s {
        LedSetting::FromProfile => t.push_str("From profile").unwrap_or_default(),
        LedSetting::Builtin(e) => t.push_str(e.name()).unwrap_or_default(),
        LedSetting::Custom(n) => write!(t, "Preset {}", u16::from(n) + 1).unwrap_or_default(),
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

/// A held menu key that repeats ([`Layer::repeat_tick`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Repeat {
    pub key: KeyId,
    /// The page it repeats on: another page ends it.
    page: core::mem::Discriminant<MenuPage>,
    /// The next step's time; `None` until the first tick after the
    /// press (the press itself has no time: the tick comes in the same
    /// pass of the config service).
    next_ms: Option<u64>,
}

// The menu is a page of the layer: its keys come through `Layer::press`.
impl Layer {
    /// A key on the menu page; a direction that repeats on this page
    /// ([`Layer::repeat_index`]) arms the repeat.
    pub(crate) fn on_menu(&mut self, key: KeyId, cfg: &mut Config, ctx: &Ctx) -> Outcome {
        let page = core::mem::discriminant(&self.menu.page);
        let out = self.on_menu_key(key, cfg, ctx);
        let same = self.page == Some(Page::Menu) && core::mem::discriminant(&self.menu.page) == page;
        if same && dir(key).is_some_and(|d| self.repeat_index(d).is_some()) {
            self.repeat = Some(Repeat { key, page, next_ms: None });
        }
        out
    }

    /// The value a held `d` steps on the current page, if it repeats
    /// there: the list's cursor, a list page's line (Up/Down), a value
    /// row's value (Left/Right: the turbo rate and the menu hold (in
    /// tenths of a second), the zen state and the tap, the LED effect and
    /// brightness, the theme, the bar, the sidebar).
    fn repeat_index(&self, d: Dir) -> Option<u8> {
        let vertical = matches!(d, Dir::Up | Dir::Down);
        match self.menu.page {
            MenuPage::List if vertical => Some(self.menu.cursor),
            MenuPage::Profiles { at, .. }
            | MenuPage::InputMode { at }
            | MenuPage::Socd { at }
            | MenuPage::Dpad { at }
            | MenuPage::DefaultMode { at }
                if vertical =>
            {
                Some(at)
            }
            MenuPage::Turbo { row, rate, hold } if !vertical => Some(match row {
                TurboRow::Rate => rate,
                TurboRow::Hold => (hold / 100) as u8,
            }),
            MenuPage::Theme { row, at, bar, sidebar } if !vertical => Some(match row {
                ThemeRow::Theme => at,
                ThemeRow::Bar => index_of(&BAR_CHOICES, &bar),
                ThemeRow::Sidebar => index_of(&SIDEBAR_CHOICES, &sidebar),
            }),
            MenuPage::Zen { row, now, tap } if !vertical => Some(match row {
                ZenRow::Now => index_of(&ZEN_STATES, &now),
                ZenRow::Tap => u8::from(tap),
            }),
            MenuPage::Leds { row, at, brightness, .. } if !vertical => Some(match row {
                LedRow::Effect => at,
                LedRow::Brightness => brightness,
            }),
            _ => None,
        }
    }

    /// A key repeats (the config service polls each 20 ms meanwhile).
    pub fn repeating(&self) -> bool {
        self.repeat.is_some()
    }

    /// The repeat at `now_ms`; `held`: whether a key is down now (the
    /// snapshot: core 0 sends presses only). The first tick after the
    /// press arms it; a step each time it is due. It ends at the release,
    /// on another page (or none), and at an end of the value: a repeat
    /// never wraps around (a new press does, where the row wraps).
    pub fn repeat_tick(&mut self, now_ms: u64, held: impl Fn(KeyId) -> bool, cfg: &mut Config, ctx: &Ctx) -> Outcome {
        let Some(r) = self.repeat else { return Outcome::default() };
        let live = self.page == Some(Page::Menu) && core::mem::discriminant(&self.menu.page) == r.page && held(r.key);
        let Some(d) = dir(r.key).filter(|_| live) else {
            self.repeat = None;
            return Outcome::default();
        };
        let Some(next) = r.next_ms else {
            self.repeat = Some(Repeat { next_ms: Some(now_ms + REPEAT_DELAY_MS), ..r });
            return Outcome::default();
        };
        if now_ms < next {
            return Outcome::default();
        }
        let forward = matches!(d, Dir::Down | Dir::Right);
        let before = self.menu;
        let from = self.repeat_index(d);
        let out = self.on_menu_key(r.key, cfg, ctx);
        let moved = match (from, self.repeat_index(d)) {
            (Some(a), Some(b)) => (forward && b > a) || (!forward && b < a),
            _ => false,
        };
        self.touch(now_ms);
        if !moved {
            // At an end (a wrap undone): the repeat stops there.
            self.menu = before;
            self.repeat = None;
            return Outcome::default();
        }
        // Late (a slow pass): no burst to catch up.
        let next = if next + REPEAT_EVERY_MS > now_ms { next + REPEAT_EVERY_MS } else { now_ms + REPEAT_EVERY_MS };
        self.repeat = Some(Repeat { next_ms: Some(next), ..r });
        out
    }

    /// A key on the menu page.
    fn on_menu_key(&mut self, key: KeyId, cfg: &mut Config, ctx: &Ctx) -> Outcome {
        if key == EXIT {
            return Outcome { close: true, ..Outcome::default() };
        }
        let d = dir(key);
        let vertical = matches!(d, Some(Dir::Up | Dir::Down));
        let forward = matches!(d, Some(Dir::Down | Dir::Right));
        let (ok, back) = (confirms(key), goes_back(key));
        let list = entries(ctx.model);
        let m = &mut self.menu;
        match m.page {
            MenuPage::List => {
                if back {
                    match self.menu_from {
                        Some(w) => self.page = Some(Page::Keys(w)),
                        None => return Outcome { close: true, ..Outcome::default() },
                    }
                } else if vertical {
                    m.cursor = step(m.cursor, list.len(), forward);
                    m.top = scroll(m.top, m.cursor, list.len());
                } else if ok || d == Some(Dir::Right) {
                    m.page = match m.entry(ctx.model) {
                        Entry::Layer(w) => {
                            self.page = Some(Page::Keys(w));
                            self.from_menu = true;
                            return Outcome::default();
                        }
                        Entry::Profiles => {
                            let at = cfg.slot;
                            MenuPage::Profiles { at, top: scroll(0, at, MAX_PROFILES) }
                        }
                        Entry::InputMode => MenuPage::InputMode { at: index_of(&MODES, &ctx.running) },
                        Entry::Socd => MenuPage::Socd { at: index_of(&SOCD_MODES, &cfg.profile.settings.socd) },
                        Entry::Dpad => MenuPage::Dpad { at: index_of(&DPAD_MODES, &cfg.profile.settings.dpad_mode) },
                        Entry::Turbo => MenuPage::Turbo {
                            row: TurboRow::Rate,
                            rate: cfg.global.turbo_rate,
                            hold: cfg.global.fn_hold_ms,
                        },
                        Entry::Zen => MenuPage::Zen { row: ZenRow::Now, now: ctx.zen, tap: cfg.global.zen_tap },
                        Entry::Theme => MenuPage::Theme {
                            row: ThemeRow::Theme,
                            at: theme_at(cfg, ctx),
                            bar: cfg.global.inverted_bar,
                            sidebar: cfg.global.sidebar,
                        },
                        Entry::DefaultMode => {
                            let now = config::mode_of(cfg.global.default_mode);
                            MenuPage::DefaultMode { at: index_of(&MODES, &now) }
                        }
                        Entry::Leds => {
                            let from = cfg.global.leds;
                            let at = led_choices(from).iter().position(|s| *s == from).unwrap_or(0) as u8;
                            MenuPage::Leds { row: LedRow::Effect, from, at, brightness: cfg.global.led_brightness }
                        }
                        // At once; the menu stays (the banner says done).
                        Entry::Save => return Outcome { save: true, ..Outcome::default() },
                        Entry::Bootsel => MenuPage::Bootsel { hold: Hold::Idle },
                    }
                }
            }
            _ if back => m.page = MenuPage::List,
            MenuPage::Profiles { at, top } => {
                if vertical {
                    let at = step(at, MAX_PROFILES, forward);
                    m.page = MenuPage::Profiles { at, top: scroll(top, at, MAX_PROFILES) };
                } else if ok {
                    return self.switch_to(at, true, cfg, ctx);
                }
            }
            MenuPage::InputMode { at } => {
                if vertical {
                    m.page = MenuPage::InputMode { at: step(at, MODES.len(), forward) };
                } else if ok {
                    m.page = MenuPage::List;
                    let mode = MODES[at as usize % MODES.len()];
                    if mode != ctx.running {
                        return Outcome { restart: Some(Restart { mode, picked: true }), ..Outcome::default() };
                    }
                    cfg.edit_global(|g| g.default_mode = config::input_mode_of(mode));
                    let out =
                        Outcome { changed: true, message: Some(Message::DefaultMode(mode)), ..Outcome::default() };
                    return self.go(cfg, out);
                }
            }
            MenuPage::Socd { at } => {
                if vertical {
                    m.page = MenuPage::Socd { at: step(at, SOCD_MODES.len(), forward) };
                } else if ok {
                    m.page = MenuPage::List;
                    let v = SOCD_MODES[at as usize % SOCD_MODES.len()];
                    if cfg.profile.settings.socd == v {
                        return Outcome::default();
                    }
                    cfg.edit_profile(|p| p.settings.socd = v);
                    return Outcome { changed: true, ..Outcome::default() };
                }
            }
            MenuPage::Dpad { at } => {
                if vertical {
                    m.page = MenuPage::Dpad { at: step(at, DPAD_MODES.len(), forward) };
                } else if ok {
                    m.page = MenuPage::List;
                    let v = DPAD_MODES[at as usize % DPAD_MODES.len()];
                    if cfg.profile.settings.dpad_mode == v {
                        return Outcome::default();
                    }
                    cfg.edit_profile(|p| p.settings.dpad_mode = v);
                    return Outcome { changed: true, ..Outcome::default() };
                }
            }
            MenuPage::Turbo { row, rate, hold } => match d {
                Some(Dir::Up | Dir::Down) => {
                    let row = match row {
                        TurboRow::Rate => TurboRow::Hold,
                        TurboRow::Hold => TurboRow::Rate,
                    };
                    m.page = MenuPage::Turbo { row, rate, hold };
                }
                Some(Dir::Left | Dir::Right) => {
                    m.page = match row {
                        TurboRow::Rate => {
                            let (lo, hi) = (*TURBO_RATES.start(), *TURBO_RATES.end());
                            let rate = if forward { rate.saturating_add(1) } else { rate.saturating_sub(1) };
                            MenuPage::Turbo { row, rate: rate.clamp(lo, hi), hold }
                        }
                        TurboRow::Hold => MenuPage::Turbo { row, rate, hold: step_hold(hold, forward) },
                    };
                }
                None if ok => {
                    m.page = MenuPage::List;
                    if (cfg.global.turbo_rate, cfg.global.fn_hold_ms) == (rate, hold) {
                        return Outcome::default();
                    }
                    cfg.edit_global(|g| {
                        g.turbo_rate = rate;
                        g.fn_hold_ms = hold;
                    });
                    return Outcome { changed: true, ..Outcome::default() };
                }
                None => {}
            },
            MenuPage::Theme { row, at, bar, sidebar } => match d {
                Some(Dir::Up | Dir::Down) => m.page = MenuPage::Theme { row: row.step(forward), at, bar, sidebar },
                Some(Dir::Left | Dir::Right) => {
                    m.page = match row {
                        ThemeRow::Theme => {
                            MenuPage::Theme { row, at: step(at, ctx.themes.len(), forward), bar, sidebar }
                        }
                        ThemeRow::Bar => {
                            let i = step(index_of(&BAR_CHOICES, &bar), BAR_CHOICES.len(), forward);
                            MenuPage::Theme { row, at, bar: BAR_CHOICES[i as usize], sidebar }
                        }
                        ThemeRow::Sidebar => {
                            let i = step(index_of(&SIDEBAR_CHOICES, &sidebar), SIDEBAR_CHOICES.len(), forward);
                            MenuPage::Theme { row, at, bar, sidebar: SIDEBAR_CHOICES[i as usize] }
                        }
                    };
                }
                None if ok => {
                    m.page = MenuPage::List;
                    // A theme this build does not have (the configured one
                    // was unknown and the cursor never moved) stays.
                    let theme = match ctx.themes.get(at as usize) {
                        Some(id) if theme_at(cfg, ctx) != at => String::try_from(*id).unwrap_or_default(),
                        _ => cfg.global.theme.clone(),
                    };
                    let g = &cfg.global;
                    if (&g.theme, g.inverted_bar, g.sidebar) == (&theme, bar, sidebar) {
                        return Outcome::default();
                    }
                    cfg.edit_global(|g| {
                        g.theme = theme;
                        g.inverted_bar = bar;
                        g.sidebar = sidebar;
                    });
                    return Outcome { changed: true, ..Outcome::default() };
                }
                None => {}
            },
            MenuPage::Zen { row, now, tap } => match d {
                Some(Dir::Up | Dir::Down) => {
                    let row = match row {
                        ZenRow::Now => ZenRow::Tap,
                        ZenRow::Tap => ZenRow::Now,
                    };
                    m.page = MenuPage::Zen { row, now, tap };
                }
                Some(Dir::Left | Dir::Right) => {
                    m.page = match row {
                        ZenRow::Now => {
                            let i = step(index_of(&ZEN_STATES, &now), ZEN_STATES.len(), forward);
                            MenuPage::Zen { row, now: ZEN_STATES[i as usize], tap }
                        }
                        ZenRow::Tap => MenuPage::Zen { row, now, tap: !tap },
                    };
                }
                None if ok => {
                    m.page = MenuPage::List;
                    // The state now: core 0 sets it; the screen and the
                    // lights show it once the menu closes.
                    let zen = (now != ctx.zen).then_some(now);
                    let changed = tap != cfg.global.zen_tap;
                    if changed {
                        cfg.edit_global(|g| g.zen_tap = tap);
                    }
                    return Outcome { zen, changed, ..Outcome::default() };
                }
                None => {}
            },
            MenuPage::DefaultMode { at } => {
                if vertical {
                    m.page = MenuPage::DefaultMode { at: step(at, MODES.len(), forward) };
                } else if ok {
                    m.page = MenuPage::List;
                    let mode = config::input_mode_of(MODES[at as usize % MODES.len()]);
                    if cfg.global.default_mode == mode {
                        return Outcome::default();
                    }
                    cfg.edit_global(|g| g.default_mode = mode);
                    return Outcome { changed: true, ..Outcome::default() };
                }
            }
            MenuPage::Leds { row, from, at, brightness } => match d {
                Some(Dir::Up | Dir::Down) => {
                    let row = match row {
                        LedRow::Effect => LedRow::Brightness,
                        LedRow::Brightness => LedRow::Effect,
                    };
                    m.page = MenuPage::Leds { row, from, at, brightness };
                }
                Some(Dir::Left | Dir::Right) => {
                    m.page = match row {
                        LedRow::Effect => {
                            MenuPage::Leds { row, from, at: step(at, led_choices(from).len(), forward), brightness }
                        }
                        LedRow::Brightness => {
                            MenuPage::Leds { row, from, at, brightness: step_brightness(brightness, forward) }
                        }
                    };
                }
                None if ok => {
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
                None => {}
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

    /// The LED setting the lights show now in place of the global one:
    /// the LEDs entry's preview (M3 part C).
    pub fn preview_leds(&self) -> Option<LedSetting> {
        match (self.page, self.menu.page) {
            (Some(Page::Menu), MenuPage::Leds { from, at, .. }) => led_choices(from).get(usize::from(at)).copied(),
            _ => None,
        }
    }
}

/// The look a menu page draws in, if not the configured one: only the
/// Theme page previews its choices (round 9, N15; round 11: the bar and
/// the sidebar too).
pub fn preview_look(page: MenuPage) -> Option<Look> {
    match page {
        MenuPage::Theme { at, bar, sidebar, .. } => Some(Look { theme: at, inverted_bar: bar, sidebar }),
        _ => None,
    }
}
