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
//! **Groups, pages and value lists** (owner, 2026-10-28, in the style of
//! ES-DE):
//!
//! - *A value list* ([`Pick`]): on a row whose value comes from a long
//!   list (the LEDs' effect and colours, the Theme page's theme,
//!   [`MenuPage::pick_list`]), A (B1) opens a full-screen vertical list
//!   of the values. The row's value is checked and selected. Up/Down
//!   move (around the ends, with the auto-repeat), and the preview
//!   follows the cursor. A or Start picks, keeps that row's value at
//!   once (owner, 2026-10-29: one edit, unsaved until a save) and goes
//!   back to the row; a later back key on the page does not drop it.
//!   Only the picked row is kept: the other rows' Left/Right changes stay
//!   a preview until Start ([`pick`]). Each back key in the list (Back,
//!   B, L3, R3) goes back with the value from before and changes
//!   nothing. On a row with no list, A confirms the page, as before.
//! - *Groups* ([`group_key`]): on an entry's page, L1 and R1 go to the
//!   page of the previous and next entry in the list's order, around the
//!   ends. Save and the layers' entries have no page and are skipped,
//!   and so is Maintenance (a submenu: on its pages L1 and R1 do
//!   nothing, [`maintenance`]). A
//!   choice not kept is dropped, as with Back. In an open value list,
//!   L1 and R1 close it with the value from before, then go. On the list
//!   itself they do nothing.
//! - *Pages* ([`page_key`], [`page`]): in a vertical list (the list, a
//!   list page, a value list), L2 and R2 move up and down by
//!   [`VISIBLE`] lines. They stop at the ends and never wrap, as ES-DE's
//!   jump keys do. They do not repeat.
//!
//! - **The list** (round 9, owner: the menu has everything the quick
//!   settings layer has, for people who prefer menus): Profiles, Input
//!   mode, SOCD, D-pad, Turbo (round 13), LEDs, Rumble (2026-10-29),
//!   Zen, Theme, Default mode,
//!   Save, Maintenance (owner, 2026-11-05: the submenu of the rare
//!   entries, at the end; owner, 2026-11-10: with Stats and Credits,
//!   which were the About entry); on a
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
//!   before, so a back or an exit leaves it as it was. The exception is
//!   a pick in a value list (2026-10-29): it keeps its row at once.
//!   - *Profiles*: P1–P16, each with its name (`P1 Default`), the empty
//!     ones tagged `empty`, the active one checked. Confirm switches (a
//!     go key: the layer closes, unless "keep open"), with the
//!     unsaved-changes prompt when the active profile has changes; on an
//!     empty slot a banner says so. The profiles layer's Up key opens
//!     it too (2026-11-11); then Back goes back to that layer.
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
//!   - *LEDs*, three rows ([`LedRow`], round 18): the effect, the
//!     colours and the brightness. Up/Down select the row, Left/Right
//!     change its value; the brightness goes by the layer's brightness
//!     steps ([`crate::layer::BRIGHTNESS_STEPS`]: finer at the low end).
//!     The lights show the chosen settings at once
//!     ([`Layer::preview_leds`], [`Layer::preview_brightness`]; M3 part
//!     C). The effects are "From profile" and the effects that this
//!     firmware runs ([`LedEffect::implemented`]: every effect since M3),
//!     each at the setting's speed: the page has no room for a speed row,
//!     so padctl and gamepadii set the speed. The colours are "From
//!     profile", the default colours and each colour set. A setting that
//!     is not on its list (a preset, which gamepadii sets) is kept as the
//!     first choice after "From profile", so Back and Start on it change
//!     nothing.
//!   - *Rumble* (owner, 2026-10-29; [`rumble`]): the active profile's
//!     rumble effect, its colour and the rumble speed, three rows in the
//!     LEDs page's style. Start keeps them in the profile (one edit),
//!     back drops them. The lights preview them as if a rumble were on
//!     ([`Layer::preview_rumble`]).
//!   - *Maintenance* (owner, 2026-11-05; [`maintenance`]): a submenu
//!     of the rare entries, Stats, Credits, BOOTSEL and Factory reset. A
//!     back key on an entry's page goes back to the submenu, on the
//!     submenu to the list.
//!   - *BOOTSEL* (in Maintenance): a confirmation. Start held for
//!     [`BOOTSEL_HOLD_MS`] restarts into the ROM's USB bootloader (the
//!     BOOTSEL hotkey's path); a release before that does nothing.
//!   - *Factory reset* (in Maintenance; owner, 2026-11-05: "Yes, with a
//!     hold to confirm"): the BOOTSEL page's pattern with a longer hold.
//!     The page says what the reset erases. Start held for
//!     [`FACTORY_RESET_HOLD_MS`] asks the config service for the reset
//!     ([`Outcome::factory_reset`]): the channel's `FactoryReset` path
//!     (the storage formatted through core 0's storage task, then a reset
//!     with no hand-off). A release before that does nothing.
//!   - *Stats* and *Credits* (in Maintenance; owner, 2026-11-03 as one
//!     About page, split 2026-11-10): the firmware, the device and the
//!     state now; the fonts, the libraries and the thanks. Read-only
//!     (`padii_screen::menu::about`). Up/Down
//!     scroll a row (with the auto-repeat), L2/R2 [`VISIBLE`] rows; both
//!     stop at the ends ([`Ctx::about_last`]). Back goes back to the
//!     submenu.
//!     No key changes a setting.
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
use crate::lights_input::LedsPreview;
use crate::mode::Mode;
use crate::zen::Calm;
use core::fmt::Write as _;
use heapless::{String, Vec};
use padii_boards::{KeyId, Model};
use padii_config::{
    ColourSet, DEFAULT_LED_SPEED, DEFAULT_THEME, EffectChoice, EffectSpeed, InputMode, LedColours, LedEffect,
    MAX_FN_HOLD_MS, MAX_PROFILES, MAX_TURBO_RATE, MIN_FN_HOLD_MS, MIN_TURBO_RATE, Sidebar,
};
use padii_core::{DpadMode, SocdMode};

// A path, so that the host tests (which include this file by its path)
// find it too.
#[path = "menu/rumble.rs"]
mod rumble;
pub use rumble::*;
#[path = "menu/pick.rs"]
mod pick;
pub use pick::*;
#[path = "menu/maintenance.rs"]
pub mod maintenance;
pub use maintenance::*;
#[path = "menu/controller.rs"]
pub mod controller;
pub use controller::*;
#[path = "menu/variants.rs"]
mod variants;
pub use variants::*;

/// A confirm key of the menu: Start, or A (B1).
pub fn confirms(key: KeyId) -> bool {
    key == OK || key == keys::B1
}

/// A back key of the menu: Back, B (B2), L3 or R3 (and the S16's second
/// L3).
pub fn goes_back(key: KeyId) -> bool {
    matches!(key, BACK | keys::B2 | keys::L3 | keys::R3 | keys::L3B)
}

/// A (B1) opens a value list on a row that has one (owner, 2026-10-28);
/// on another row it confirms ([`confirms`]).
pub const OPEN_LIST: KeyId = keys::B1;

/// The group keys (owner, 2026-10-28): L1 goes to the previous entry's
/// page, R1 to the next one. `Some(true)`: forward. No back key is a
/// group or page key.
pub fn group_key(key: KeyId) -> Option<bool> {
    match key {
        keys::L1 => Some(false),
        keys::R1 => Some(true),
        _ => None,
    }
}

/// The page keys of a vertical list (owner, 2026-10-28): L2 a page up,
/// R2 a page down. `Some(true)`: down.
pub fn page_key(key: KeyId) -> Option<bool> {
    match key {
        keys::L2 => Some(false),
        keys::R2 => Some(true),
        _ => None,
    }
}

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
/// since round 14, as padii-screen draws (`padii_screen::menu::VISIBLE`).
pub const VISIBLE: u8 = 5;

/// The lines of the theme list that show at once: each theme's name is
/// in its bar font (owner, 2026-10-28), so four lines fit, as padii-screen
/// draws (`padii_screen::menu::PREVIEW_VISIBLE`).
pub const THEME_LIST_VISIBLE: u8 = 4;

/// The entries of the list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Entry {
    /// A layer (on a model with no Fn key: the menu is its only way in).
    Layer(Which),
    Profiles,
    /// The running profile's variants (2026-11-11): the Variant page.
    Variants,
    InputMode,
    Socd,
    Dpad,
    Turbo,
    Leds,
    /// The active profile's rumble lights (owner, 2026-10-29).
    Rumble,
    /// The added controller on the host port (owner, 2026-11-08): the
    /// submenu [`CONTROLLER`]. Only in a build with the host port.
    Controller,
    Zen,
    Theme,
    DefaultMode,
    Save,
    /// The factory reset (owner, 2026-11-05), confirmed by a hold: in
    /// [`MAINTENANCE`].
    FactoryReset,
    /// In [`MAINTENANCE`].
    Bootsel,
    /// A capture of the next plug-in (2026-11-11): the arm marker. In
    /// [`MAINTENANCE`].
    Capture,
    /// The Stats page (owner, 2026-11-10; was the About page's top): in
    /// [`MAINTENANCE`], read-only.
    Stats,
    /// The Credits page (owner, 2026-11-10; was the About page's end): in
    /// [`MAINTENANCE`], read-only.
    Credits,
    /// The submenu of the rare entries (owner, 2026-11-05):
    /// [`MAINTENANCE`].
    Maintenance,
}

impl Entry {
    pub const fn label(self) -> &'static str {
        match self {
            Entry::Layer(w) => w.title(),
            Entry::Profiles => "Profiles",
            Entry::Variants => "Variants",
            Entry::InputMode => "Input mode",
            Entry::Socd => "SOCD",
            Entry::Dpad => "D-pad",
            Entry::Turbo => "Turbo",
            Entry::Leds => "LEDs",
            Entry::Rumble => "Rumble",
            Entry::Controller => "Controller",
            Entry::Zen => "Zen",
            Entry::Theme => "Theme",
            Entry::DefaultMode => "Default mode",
            Entry::Save => "Save",
            Entry::FactoryReset => "Factory reset",
            Entry::Bootsel => "BOOTSEL",
            Entry::Capture => "Capture",
            Entry::Stats => "Stats",
            Entry::Credits => "Credits",
            Entry::Maintenance => "Maintenance",
        }
    }
}

/// The order (round 9): what a player changes most first, then the
/// look, then the rare ones. Turbo (round 13) with the other game
/// settings, after the D-pad. Zen (round 15) with the look, after the
/// LEDs. Rumble (2026-10-29) after the LEDs: L1/R1 go between them.
/// Maintenance (owner, 2026-11-05) at the end: Stats, Credits (owner,
/// 2026-11-10: the About entry before), BOOTSEL and the factory reset
/// are in its submenu, never on the list itself. Controller (owner, 2026-11-08)
/// after Rumble, in a build with the host port. Variants (2026-11-11)
/// after Profiles: a profile's variants are its characters.
const SETTINGS: [Entry; 14] = [
    Entry::Profiles,
    Entry::Variants,
    Entry::InputMode,
    Entry::Socd,
    Entry::Dpad,
    Entry::Turbo,
    Entry::Leds,
    Entry::Rumble,
    Entry::Controller,
    Entry::Zen,
    Entry::Theme,
    Entry::DefaultMode,
    Entry::Save,
    Entry::Maintenance,
];
/// The menu's Profiles page does what the profiles layer does, and its
/// Variant page what the variant layer does (2026-11-11: the variant
/// layer replaced the user layer), so only the quick settings layer
/// comes first.
const WITH_LAYERS: [Entry; 15] = [
    Entry::Layer(Which::Quick),
    Entry::Profiles,
    Entry::Variants,
    Entry::InputMode,
    Entry::Socd,
    Entry::Dpad,
    Entry::Turbo,
    Entry::Leds,
    Entry::Rumble,
    Entry::Controller,
    Entry::Zen,
    Entry::Theme,
    Entry::DefaultMode,
    Entry::Save,
    Entry::Maintenance,
];
/// The lists of a build with no host port (the default build, builder
/// 2026-11-08): no Controller entry. Its port does not exist, so the
/// entry could only say so.
const SETTINGS_NO_PORT: [Entry; 13] = without_controller(SETTINGS);
const WITH_LAYERS_NO_PORT: [Entry; 14] = without_controller(WITH_LAYERS);

/// `list` without its Controller entry (`M` is one less than `N`).
const fn without_controller<const N: usize, const M: usize>(list: [Entry; N]) -> [Entry; M] {
    let mut out = [Entry::Profiles; M];
    let (mut i, mut j) = (0, 0);
    while i < N {
        if !matches!(list[i], Entry::Controller) {
            out[j] = list[i];
            j += 1;
        }
        i += 1;
    }
    assert!(j == M, "one Controller entry");
    out
}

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
/// no Fn key (Fn + Start, Select, Capture open them elsewhere). The
/// Controller entry only in a build with the host port.
pub fn entries(model: &Model) -> &'static [Entry] {
    match (model.fn_key.is_some(), cfg!(feature = "host-port")) {
        (true, true) => &SETTINGS,
        (false, true) => &WITH_LAYERS,
        (true, false) => &SETTINGS_NO_PORT,
        (false, false) => &WITH_LAYERS_NO_PORT,
    }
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
const _: () = assert!(MIN_FN_HOLD_MS as u64 * 1000 > padii_core::fnkey::TAP_MAX_US);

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

/// The modes of the Input mode and Default mode lists: every mode but
/// learn mode (a tool mode), in [`InputMode::MENU_ORDER`] (the best
/// supported first; owner, 2026-10-30). Seven: the list pages scroll
/// ([`VISIBLE`] lines).
pub const MODES: [Mode; InputMode::MENU_ORDER.len()] = {
    let mut out = [Mode::XInput; InputMode::MENU_ORDER.len()];
    let mut i = 0;
    while i < out.len() {
        out[i] = config::mode_of(InputMode::MENU_ORDER[i]);
        i += 1;
    }
    out
};

/// The name of a mode in the mode lists (the which-key labels and the
/// sidebar say the short name, [`Mode::name`]; here there is room). From
/// the shared table: `InputMode::name`.
pub const fn mode_label(m: Mode) -> &'static str {
    config::input_mode_of(m).name()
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
/// order as padii-screen's `menu::BAR_VALUES`.
pub const BAR_CHOICES: [Option<bool>; 3] = [None, Some(false), Some(true)];
/// The Sidebar row's values: not set, text, icons (padii-screen's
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

/// The rows of the LEDs entry (round 18: the effect and the colours are
/// two rows).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LedRow {
    Effect,
    Colours,
    Brightness,
}

impl LedRow {
    /// The row's index on the page, from the top.
    pub const fn index(self) -> usize {
        self as usize
    }

    const fn step(self, forward: bool) -> Self {
        match (self, forward) {
            (LedRow::Effect, true) | (LedRow::Brightness, false) => LedRow::Colours,
            (LedRow::Colours, true) | (LedRow::Effect, false) => LedRow::Brightness,
            (LedRow::Brightness, true) | (LedRow::Colours, false) => LedRow::Effect,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuPage {
    List,
    /// `at`: the slot; `top`: the first one shown.
    Profiles {
        at: u8,
        top: u8,
    },
    /// The Variant page (2026-11-11, [`variants`]): `at`, the index in
    /// the profile's `variants` list; `top`, the first one shown.
    Variants {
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
    /// `effect_from`, `colours_from`: the global settings when the entry
    /// opened (the choices come from them, [`effect_choices`] and
    /// [`colour_choices`]); `effect`, `colours`: the indexes in them.
    Leds {
        row: LedRow,
        effect_from: Option<EffectChoice>,
        effect: u8,
        colours_from: Option<LedColours>,
        colours: u8,
        brightness: u8,
    },
    /// `from`: the profile's rumble when the entry opened (the lists come
    /// from it, [`effect_picks`] and [`colour_picks`]); `effect`,
    /// `colour`: the indexes in them; `speed`: the rumble speed as
    /// chosen.
    Rumble {
        row: RumbleRow,
        from: padii_config::Rumble,
        effect: u8,
        colour: u8,
        speed: u8,
    },
    /// The Controller submenu (owner, 2026-11-08); `at`: the index in
    /// [`CONTROLLER`].
    Controller {
        at: u8,
    },
    /// The Controller's Mode page; `at`: the index in
    /// [`crate::host_view::MODES`].
    ControllerMode {
        at: u8,
    },
    /// The Controller's Device page (read-only).
    ControllerDevice,
    /// The Controller's Test page (the live view; A buzzes).
    ControllerTest,
    /// The Maintenance submenu (owner, 2026-11-05); `at`: the index in
    /// [`MAINTENANCE`].
    Maintenance {
        at: u8,
    },
    /// The factory reset's confirmation (owner, 2026-11-05).
    FactoryReset {
        hold: Hold,
    },
    Bootsel {
        hold: Hold,
    },
    /// The capture's page (2026-11-11): Start writes the arm marker.
    Capture,
    /// The Stats page (owner, 2026-11-10); `top`: the first row shown,
    /// at most [`Ctx::about_last`].
    Stats {
        top: u8,
    },
    /// The Credits page (owner, 2026-11-10); `top` as on the Stats page.
    Credits {
        top: u8,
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
    /// The open value list of the page's selected row (owner,
    /// 2026-10-28); `None`: the page itself shows.
    pub pick: Option<Pick>,
}

impl Default for Menu {
    fn default() -> Self {
        Self::new()
    }
}

impl Menu {
    pub const fn new() -> Self {
        Self { cursor: 0, top: 0, page: MenuPage::List, pick: None }
    }

    /// Back to the list (the cursor kept), with no value list open.
    pub fn back_to_list(&mut self) {
        self.page = MenuPage::List;
        self.pick = None;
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
    scroll_in(top, at, n, VISIBLE)
}

/// [`scroll`] with `visible` lines shown.
pub fn scroll_in(top: u8, at: u8, n: usize, visible: u8) -> u8 {
    let last = (n as u8).saturating_sub(visible);
    if at < top {
        at
    } else if at >= top + visible {
        at + 1 - visible
    } else {
        top.min(last)
    }
}

/// A page up or down (L2, R2) in a list of `n` lines: the cursor
/// [`VISIBLE`] lines on and the window a page on, both stopped at the
/// ends (ES-DE's jump keys stop there too: no wrap). Returns the cursor
/// and the first line shown.
pub fn page(at: u8, top: u8, n: usize, forward: bool) -> (u8, u8) {
    page_in(at, top, n, forward, VISIBLE)
}

/// [`page`] with `visible` lines shown: a page is `visible` lines.
pub fn page_in(at: u8, top: u8, n: usize, forward: bool, visible: u8) -> (u8, u8) {
    let n8 = u8::try_from(n).unwrap_or(u8::MAX);
    let (last, top_last) = (n8.saturating_sub(1), n8.saturating_sub(visible));
    let (at, top) = if forward {
        (at.saturating_add(visible).min(last), top.saturating_add(visible).min(top_last))
    } else {
        (at.saturating_sub(visible), top.saturating_sub(visible))
    };
    (at, scroll_in(top, at, n, visible))
}

/// What an entry of the list opens.
enum Opens {
    /// The entry's page.
    Page(MenuPage),
    /// A layer's keys page.
    Layer(Which),
    /// Nothing: Save saves at once.
    Save,
}

/// What `entry` opens on `cfg`: its page starts on the settings now
/// (the Variant page on `variants`, the running profile's).
fn opens(entry: Entry, cfg: &Config, ctx: &Ctx, variants: &crate::layer::VariantKeys) -> Opens {
    Opens::Page(match entry {
        Entry::Variants => variant_page(variants),
        Entry::Layer(w) => return Opens::Layer(w),
        Entry::Save => return Opens::Save,
        Entry::Profiles => {
            let at = cfg.slot;
            MenuPage::Profiles { at, top: scroll(0, at, MAX_PROFILES) }
        }
        Entry::InputMode => MenuPage::InputMode { at: index_of(&MODES, &ctx.running) },
        Entry::Socd => MenuPage::Socd { at: index_of(&SOCD_MODES, &cfg.profile.settings.socd) },
        Entry::Dpad => MenuPage::Dpad { at: index_of(&DPAD_MODES, &cfg.profile.settings.dpad_mode) },
        Entry::Turbo => {
            MenuPage::Turbo { row: TurboRow::Rate, rate: cfg.global.turbo_rate, hold: cfg.global.fn_hold_ms }
        }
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
            let (effect_from, colours_from) = (cfg.global.led_effect, cfg.global.led_colours);
            MenuPage::Leds {
                row: LedRow::Effect,
                effect_from,
                effect: index_of(&effect_choices(effect_from), &effect_from),
                colours_from,
                colours: index_of(&colour_choices(colours_from), &colours_from),
                brightness: cfg.global.led_brightness,
            }
        }
        Entry::Rumble => rumble_page(&cfg.profile),
        // The submenu opens on its first line, Mode.
        Entry::Controller => MenuPage::Controller { at: 0 },
        // The submenu opens on its first entry, Stats.
        Entry::Maintenance => MenuPage::Maintenance { at: 0 },
        Entry::FactoryReset => MenuPage::FactoryReset { hold: Hold::Idle },
        Entry::Bootsel => MenuPage::Bootsel { hold: Hold::Idle },
        Entry::Capture => MenuPage::Capture,
        Entry::Stats => MenuPage::Stats { top: 0 },
        Entry::Credits => MenuPage::Credits { top: 0 },
    })
}

/// The index of the configured theme in the build's themes: the default
/// theme for one the build does not have (as the screen does).
pub fn theme_at(cfg: &Config, ctx: &Ctx) -> u8 {
    let at = |id: &str| ctx.themes.iter().position(|t| *t == id);
    at(cfg.global.theme.as_str()).or_else(|| at(DEFAULT_THEME)).unwrap_or(0) as u8
}

/// The most effects the entry offers: "From profile", `from`, and every
/// effect.
pub const EFFECT_CHOICES: usize = LedEffect::ALL.len() + 2;
/// The most colours the entry offers: "From profile", `from`, the default
/// colours and every colour set.
pub const COLOUR_CHOICES: usize = ColourSet::ALL.len() + 3;

/// The global effect settings that the entry offers, starting from
/// `from`: "From profile" (`None`), `from` itself when it is not on the
/// list (a preset's old effect, [`EffectChoice::OfPreset`]: gamepadii
/// sets those), and the effects that this firmware runs
/// ([`LedEffect::implemented`]: every effect since M3). Each effect has
/// `from`'s speed, so a speed set in gamepadii stays (the menu has no
/// speed row: it does not fit the page).
pub fn effect_choices(from: Option<EffectChoice>) -> Vec<Option<EffectChoice>, EFFECT_CHOICES> {
    let mut v = Vec::new();
    let _ = v.push(None);
    let speed = match from {
        Some(EffectChoice::Effect(e)) => e.speed,
        Some(EffectChoice::OfPreset(_)) | None => DEFAULT_LED_SPEED,
    };
    if let Some(EffectChoice::OfPreset(_)) = from {
        let _ = v.push(from);
    }
    for effect in LedEffect::ALL.into_iter().filter(|e| e.implemented()) {
        let _ = v.push(Some(EffectChoice::Effect(EffectSpeed { effect, speed })));
    }
    v
}

/// The global colours settings that the entry offers, starting from
/// `from`: "From profile" (`None`), `from` itself when it is a preset
/// (gamepadii sets those), the default colours and each colour set.
pub fn colour_choices(from: Option<LedColours>) -> Vec<Option<LedColours>, COLOUR_CHOICES> {
    let mut v = Vec::new();
    let _ = v.push(None);
    if let Some(LedColours::Custom(_)) = from {
        let _ = v.push(from);
    }
    let _ = v.push(Some(LedColours::Default));
    for s in ColourSet::ALL {
        let _ = v.push(Some(LedColours::Set(s)));
    }
    v
}

/// The item after (or before) `from` in `list`, around.
fn around<T: Copy + PartialEq>(list: &[T], from: T, forward: bool) -> T {
    let at = step(index_of(list, &from), list.len(), forward);
    list.get(usize::from(at)).copied().unwrap_or(from)
}

/// The effect after `from` on the entry's list, around: the
/// `LedEffectCycle` quick function (M3 part C).
pub fn next_effect(from: Option<EffectChoice>) -> Option<EffectChoice> {
    around(&effect_choices(from), from, true)
}

/// The colours after (or before) `from` on the entry's list, around: the
/// `ColourNext` and `ColourPrev` quick functions (round 18).
pub fn step_colours(from: Option<LedColours>, forward: bool) -> Option<LedColours> {
    around(&colour_choices(from), from, forward)
}

/// The name of an effect setting in the LEDs entry, the list and the
/// banner: `From profile`, `Pressed`, `Preset 3` (a preset's old
/// effect).
pub fn effect_name(s: Option<EffectChoice>) -> String<16> {
    let mut t = String::new();
    match s {
        None => t.push_str(FROM_PROFILE).unwrap_or_default(),
        Some(EffectChoice::Effect(e)) => t.push_str(e.effect.name()).unwrap_or_default(),
        Some(EffectChoice::OfPreset(n)) => write!(t, "Preset {}", u16::from(n) + 1).unwrap_or_default(),
    }
    t
}

/// The name of a colours setting in the LEDs entry, the list and the
/// banner: `From profile`, `Default`, `Lavender`, `Preset 3`.
pub fn colours_name(s: Option<LedColours>) -> String<16> {
    let mut t = String::new();
    match s {
        None => t.push_str(FROM_PROFILE).unwrap_or_default(),
        Some(LedColours::Default) => t.push_str("Default").unwrap_or_default(),
        Some(LedColours::Set(set)) => t.push_str(set.name()).unwrap_or_default(),
        Some(LedColours::Custom(n)) => write!(t, "Preset {}", u16::from(n) + 1).unwrap_or_default(),
    }
    t
}

const FROM_PROFILE: &str = "From profile";

/// The most lines of an LED value list: the longer of the two lists.
pub const LED_LIST_MAX: usize = if EFFECT_CHOICES > COLOUR_CHOICES { EFFECT_CHOICES } else { COLOUR_CHOICES };
/// The most lines of a value list but the themes': the LEDs' lists and
/// the rumble effects and colours.
pub const LIST_MAX: usize = max(max(LED_LIST_MAX, RUMBLE_EFFECTS), RUMBLE_COLOURS);

const fn max(a: usize, b: usize) -> usize {
    if a > b { a } else { b }
}

/// The names in the LEDs page's value list of `of` (owner, 2026-10-28):
/// the effects or the colours that the page offers. Empty for the themes
/// (the screen names them) and for another page.
pub fn led_list_names(page: MenuPage, of: ListOf) -> Vec<String<16>, LED_LIST_MAX> {
    let MenuPage::Leds { effect_from, colours_from, .. } = page else { return Vec::new() };
    match of {
        ListOf::Effects => effect_choices(effect_from).iter().map(|c| effect_name(*c)).collect(),
        ListOf::Colours => colour_choices(colours_from).iter().map(|c| colours_name(*c)).collect(),
        ListOf::Themes | ListOf::RumbleEffects | ListOf::RumbleColours => Vec::new(),
    }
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
        if self.menu.pick.is_some() {
            // A value list: Up/Down step the row's value.
            let (_, at, _) = self.menu.page.pick_list(usize::from(u8::MAX))?;
            return vertical.then_some(at);
        }
        match self.menu.page {
            MenuPage::List if vertical => Some(self.menu.cursor),
            MenuPage::Profiles { at, .. }
            | MenuPage::Variants { at, .. }
            | MenuPage::InputMode { at }
            | MenuPage::Socd { at }
            | MenuPage::Dpad { at }
            | MenuPage::DefaultMode { at }
            | MenuPage::Maintenance { at }
            | MenuPage::Controller { at }
            | MenuPage::ControllerMode { at }
            | MenuPage::Stats { top: at }
            | MenuPage::Credits { top: at }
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
            MenuPage::Leds { row, effect, colours, brightness, .. } if !vertical => Some(match row {
                LedRow::Effect => effect,
                LedRow::Colours => colours,
                LedRow::Brightness => brightness,
            }),
            MenuPage::Rumble { row, effect, colour, speed, .. } if !vertical => Some(match row {
                RumbleRow::Effect => effect,
                RumbleRow::Colour => colour,
                RumbleRow::Speed => speed,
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
        if let Some(p) = self.menu.pick {
            return self.on_pick(key, p, cfg, ctx);
        }
        if self.menu.page != MenuPage::List {
            if let Some(forward) = group_key(key) {
                // Not from a submenu (Maintenance, Controller): its pages
                // are no group.
                if !self.menu.page.in_maintenance() && !self.menu.page.in_controller() {
                    self.go_to_group(forward, cfg, ctx);
                }
                return Outcome::default();
            }
            // A on a row with a value list opens it.
            if key == OPEN_LIST
                && let Some((of, at, n)) = self.menu.page.pick_list(ctx.themes.len())
            {
                self.menu.pick = Some(Pick { top: scroll_in(0, at, n, of.visible()), before: at });
                return Outcome::default();
            }
        }
        let paged = page_key(key);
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
                } else if let Some(forward) = paged {
                    (m.cursor, m.top) = page(m.cursor, m.top, list.len(), forward);
                } else if ok || d == Some(Dir::Right) {
                    match opens(m.entry(ctx.model), cfg, ctx, &self.variants) {
                        Opens::Page(page) => m.page = page,
                        Opens::Layer(w) => {
                            self.page = Some(Page::Keys(w));
                            self.from_menu = true;
                        }
                        // At once; the menu stays (the banner says done).
                        Opens::Save => return Outcome { save: true, ..Outcome::default() },
                    }
                }
            }
            // Its own back: to the submenu, then to the list.
            MenuPage::Maintenance { .. }
            | MenuPage::Stats { .. }
            | MenuPage::Credits { .. }
            | MenuPage::Bootsel { .. }
            | MenuPage::Capture
            | MenuPage::FactoryReset { .. } => {
                return self.on_maintenance(key, cfg, ctx);
            }
            MenuPage::Controller { .. }
            | MenuPage::ControllerMode { .. }
            | MenuPage::ControllerDevice
            | MenuPage::ControllerTest => return self.on_controller(key, cfg),
            MenuPage::Variants { at, top } => return self.on_variants(key, at, top, cfg),
            _ if back => self.page_back(),
            MenuPage::Profiles { at, top } => {
                if vertical {
                    let at = step(at, MAX_PROFILES, forward);
                    m.page = MenuPage::Profiles { at, top: scroll(top, at, MAX_PROFILES) };
                } else if let Some(forward) = paged {
                    let (at, top) = page(at, top, MAX_PROFILES, forward);
                    m.page = MenuPage::Profiles { at, top };
                } else if ok {
                    return self.switch_to(at, true, cfg, ctx);
                }
            }
            MenuPage::InputMode { at } => {
                if vertical {
                    m.page = MenuPage::InputMode { at: step(at, MODES.len(), forward) };
                } else if let Some(forward) = paged {
                    m.page = MenuPage::InputMode { at: page(at, 0, MODES.len(), forward).0 };
                } else if ok {
                    m.back_to_list();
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
                } else if let Some(forward) = paged {
                    m.page = MenuPage::Socd { at: page(at, 0, SOCD_MODES.len(), forward).0 };
                } else if ok {
                    m.back_to_list();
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
                } else if let Some(forward) = paged {
                    m.page = MenuPage::Dpad { at: page(at, 0, DPAD_MODES.len(), forward).0 };
                } else if ok {
                    m.back_to_list();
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
                    m.back_to_list();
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
                    m.back_to_list();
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
                    m.back_to_list();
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
                } else if let Some(forward) = paged {
                    m.page = MenuPage::DefaultMode { at: page(at, 0, MODES.len(), forward).0 };
                } else if ok {
                    m.back_to_list();
                    let mode = config::input_mode_of(MODES[at as usize % MODES.len()]);
                    if cfg.global.default_mode == mode {
                        return Outcome::default();
                    }
                    cfg.edit_global(|g| g.default_mode = mode);
                    return Outcome { changed: true, ..Outcome::default() };
                }
            }
            MenuPage::Leds { row, effect_from, effect, colours_from, colours, brightness } => match d {
                Some(Dir::Up | Dir::Down) => {
                    let row = row.step(forward);
                    m.page = MenuPage::Leds { row, effect_from, effect, colours_from, colours, brightness };
                }
                Some(Dir::Left | Dir::Right) => {
                    let (mut effect, mut colours, mut brightness) = (effect, colours, brightness);
                    match row {
                        LedRow::Effect => effect = step(effect, effect_choices(effect_from).len(), forward),
                        LedRow::Colours => colours = step(colours, colour_choices(colours_from).len(), forward),
                        LedRow::Brightness => brightness = step_brightness(brightness, forward),
                    }
                    m.page = MenuPage::Leds { row, effect_from, effect, colours_from, colours, brightness };
                }
                None if ok => {
                    m.back_to_list();
                    let led_effect =
                        effect_choices(effect_from).get(usize::from(effect)).copied().unwrap_or(effect_from);
                    let led_colours =
                        colour_choices(colours_from).get(usize::from(colours)).copied().unwrap_or(colours_from);
                    let g = &cfg.global;
                    if (g.led_effect, g.led_colours, g.led_brightness) == (led_effect, led_colours, brightness) {
                        return Outcome::default();
                    }
                    // One edit: two in a row leave a wrong "unsaved" mark.
                    cfg.edit_global(|g| {
                        g.led_effect = led_effect;
                        g.led_colours = led_colours;
                        g.led_brightness = brightness;
                    });
                    return Outcome { changed: true, ..Outcome::default() };
                }
                None => {}
            },
            page @ MenuPage::Rumble { .. } => return self.on_rumble(page, d, ok, cfg),
        }
        Outcome::default()
    }

    /// L1/R1 on an entry's page: the page of the previous or next entry
    /// with a page, around the ends (Save and the layers have none;
    /// Maintenance and Controller are submenus, not groups). The
    /// list's cursor follows, so Back goes back to that entry. A choice
    /// not kept is dropped, as with Back.
    fn go_to_group(&mut self, forward: bool, cfg: &Config, ctx: &Ctx) {
        let list = entries(ctx.model);
        // Another page: Back goes to the list again.
        self.page_from = None;
        let m = &mut self.menu;
        m.pick = None;
        let mut at = m.cursor;
        for _ in 0..list.len() {
            at = step(at, list.len(), forward);
            let Some(entry) = list.get(usize::from(at)) else { return };
            if matches!(entry, Entry::Maintenance | Entry::Controller) {
                continue;
            }
            if let Opens::Page(page) = opens(*entry, cfg, ctx, &self.variants) {
                m.cursor = at;
                m.top = scroll(m.top, at, list.len());
                m.page = page;
                return;
            }
        }
    }

    /// The list key in the layer `which` ([`crate::layer::LIST_KEY`],
    /// 2026-11-11): the menu opens on `entry`'s page, the cursor of the
    /// list on `entry`. Back on that page goes back to `which`
    /// ([`Layer::page_back`]); Back on the list after it too.
    pub(crate) fn open_from_layer(&mut self, which: Which, entry: Entry, cfg: &Config, ctx: &Ctx) {
        let Opens::Page(page) = opens(entry, cfg, ctx, &self.variants) else { return };
        let list = entries(ctx.model);
        let m = &mut self.menu;
        if let Some(at) = list.iter().position(|e| *e == entry).and_then(|i| u8::try_from(i).ok()) {
            m.cursor = at;
            m.top = scroll(m.top, at, list.len());
        }
        m.page = page;
        m.pick = None;
        self.page = Some(Page::Menu);
        self.menu_from = Some(which);
        self.from_menu = false;
        self.page_from = Some(which);
    }

    /// Back on a page of the menu: to the layer whose list key opened it
    /// (2026-11-11), else to the list.
    pub(crate) fn page_back(&mut self) {
        self.menu.back_to_list();
        if let Some(w) = self.page_from.take() {
            self.page = Some(Page::Keys(w));
        }
    }

    /// The menu is open on the Stats or the Credits page: it stays open
    /// until Back (owner, 2026-11-03), so the idle close does not apply.
    pub fn on_about(&self) -> bool {
        self.page == Some(Page::Menu) && matches!(self.menu.page, MenuPage::Stats { .. } | MenuPage::Credits { .. })
    }

    /// The brightness the lights show now: the LEDs entry's preview.
    pub fn preview_brightness(&self) -> Option<u8> {
        match (self.page, self.menu.page) {
            (Some(Page::Menu), MenuPage::Leds { brightness, .. }) => Some(brightness),
            _ => None,
        }
    }

    /// The LED settings the lights show now in place of the global ones:
    /// the LEDs entry's preview (M3 part C; round 18: the effect and the
    /// colours).
    pub fn preview_leds(&self) -> Option<LedsPreview> {
        match (self.page, self.menu.page) {
            (Some(Page::Menu), MenuPage::Leds { effect_from, effect, colours_from, colours, .. }) => {
                Some(LedsPreview {
                    effect: effect_choices(effect_from).get(usize::from(effect)).copied().unwrap_or(effect_from),
                    colours: colour_choices(colours_from).get(usize::from(colours)).copied().unwrap_or(colours_from),
                })
            }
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
