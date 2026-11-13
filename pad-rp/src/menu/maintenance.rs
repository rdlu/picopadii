//! The menu's Maintenance submenu (owner, 2026-11-05: "factory reset
//! should not be so easy to access. Can we put bootsel and factory
//! reset under another menu?"; configuration §7.4, screen §6.8.3).
//!
//! The list's last entry, Maintenance, opens a submenu of the rare
//! entries ([`MAINTENANCE`]): the two read-only pages Stats and Credits
//! (owner, 2026-11-10: "can we move this about to the maintenance
//! submenu and split into the stats and the credits?"), Capture (the
//! arm marker for the next plug-in, 2026-11-11), then the entries that
//! restart or erase the pad, BOOTSEL and Factory reset. The
//! submenu opens on Stats, so the factory reset is never one key press
//! from the list. Up on Stats goes around to Factory reset: its 5 s hold
//! still protects it.
//!
//! - **The submenu** ([`MenuPage::Maintenance`]): Up/Down move (around
//!   the ends), L2/R2 go to an end, confirm or Right opens the entry, a
//!   back key goes back to the list (its cursor stays on Maintenance).
//! - **An entry's page**: a back key goes back to the submenu, its
//!   cursor on that entry.
//!   - Stats, Credits (`padii_screen::menu::about`): Up/Down scroll a row
//!     (with the auto-repeat), L2/R2 [`super::VISIBLE`] rows; both stop
//!     at the ends ([`Ctx::about_last`]). No key changes a setting.
//!   - Capture: Start arms a capture of the next plug-in (the arm
//!     marker on the flash, `capture::run_arm`). The page shows whether
//!     the marker is there. No hold: the marker changes no setting, and
//!     `padctl capture clear` removes it.
//!   - BOOTSEL, Factory reset: each keeps its own hold of Start
//!     ([`super::BOOTSEL_HOLD_MS`], [`super::FACTORY_RESET_HOLD_MS`]).
//! - L1/R1 (the group keys) do nothing here, and the list's groups skip
//!   Maintenance: they go between the settings' pages only.
//! - Home exits from every level, as everywhere in the menu.
//!
//! The holds ([`Hold`], [`Layer::menu_tick`]) are here too: only these
//! two pages have one.

use super::{Dir, Entry, MenuPage, Opens, VISIBLE, confirms, dir, goes_back, index_of, opens, page, page_key, step};
use crate::config::Config;
use crate::layer::{Ctx, Layer, OK, Outcome, Page};
use padii_boards::KeyId;

/// How long Start is held to confirm BOOTSEL.
pub const BOOTSEL_HOLD_MS: u64 = 2000;

/// How long Start is held to confirm the factory reset (owner,
/// 2026-11-05: a hold to confirm): longer than BOOTSEL's, because the
/// reset erases the settings. A press by mistake is never 5 s long.
pub const FACTORY_RESET_HOLD_MS: u64 = 5000;
/// The factory reset page's footer text, before `· Back`.
pub const FACTORY_RESET_HOLD_TEXT: &str = "Hold Start 5 s ";
const _: () = assert!(FACTORY_RESET_HOLD_MS == 5000, "the page's text says 5 s");

/// The hold of Start on the BOOTSEL and the factory reset confirmations.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hold {
    Idle,
    /// Start went down; the next tick starts the time.
    Pressed,
    /// Held since this time (ms).
    Since(u64),
}

/// How far a hold of `hold_ms` (BOOTSEL's, the factory reset's) is, in
/// percent, at `now_ms`.
pub fn hold_progress(hold: Hold, hold_ms: u64, now_ms: u64) -> Option<u8> {
    let hold_ms = hold_ms.max(1);
    match hold {
        Hold::Idle => None,
        Hold::Pressed => Some(0),
        // At most 100: the cast cannot cut.
        Hold::Since(t) => Some((now_ms.saturating_sub(t).min(hold_ms) * 100 / hold_ms) as u8),
    }
}

/// The entries of the Maintenance submenu, in order (owner,
/// 2026-11-10): Stats first, so that the submenu opens on it, then
/// Credits, Capture (2026-11-11), BOOTSEL, and the factory reset last.
/// Five lines: [`super::VISIBLE`], no scroll.
pub const MAINTENANCE: [Entry; 5] = [Entry::Stats, Entry::Credits, Entry::Capture, Entry::Bootsel, Entry::FactoryReset];
const _: () = assert!(MAINTENANCE.len() <= VISIBLE as usize);

impl MenuPage {
    /// A page of the Maintenance submenu: the submenu itself and its
    /// entries' pages.
    pub const fn in_maintenance(self) -> bool {
        match self {
            MenuPage::Maintenance { .. }
            | MenuPage::Stats { .. }
            | MenuPage::Credits { .. }
            | MenuPage::Capture
            | MenuPage::Bootsel { .. }
            | MenuPage::FactoryReset { .. } => true,
            MenuPage::List
            | MenuPage::Profiles { .. }
            | MenuPage::Variants { .. }
            | MenuPage::InputMode { .. }
            | MenuPage::Socd { .. }
            | MenuPage::Dpad { .. }
            | MenuPage::Turbo { .. }
            | MenuPage::Theme { .. }
            | MenuPage::Zen { .. }
            | MenuPage::DefaultMode { .. }
            | MenuPage::Leds { .. }
            | MenuPage::Rumble { .. }
            | MenuPage::Controller { .. }
            | MenuPage::ControllerMode { .. }
            | MenuPage::ControllerDevice
            | MenuPage::ControllerTest => false,
        }
    }

    /// A hold page's hold and the time it takes: BOOTSEL, the factory
    /// reset.
    pub const fn hold(self) -> Option<(Hold, u64)> {
        match self {
            MenuPage::Bootsel { hold } => Some((hold, BOOTSEL_HOLD_MS)),
            MenuPage::FactoryReset { hold } => Some((hold, FACTORY_RESET_HOLD_MS)),
            MenuPage::Maintenance { .. }
            | MenuPage::Capture
            | MenuPage::Stats { .. }
            | MenuPage::Credits { .. }
            | MenuPage::List
            | MenuPage::Profiles { .. }
            | MenuPage::Variants { .. }
            | MenuPage::InputMode { .. }
            | MenuPage::Socd { .. }
            | MenuPage::Dpad { .. }
            | MenuPage::Turbo { .. }
            | MenuPage::Theme { .. }
            | MenuPage::Zen { .. }
            | MenuPage::DefaultMode { .. }
            | MenuPage::Leds { .. }
            | MenuPage::Rumble { .. }
            | MenuPage::Controller { .. }
            | MenuPage::ControllerMode { .. }
            | MenuPage::ControllerDevice
            | MenuPage::ControllerTest => None,
        }
    }

    /// The same hold page with `hold`; another page as it is.
    const fn with_hold(self, hold: Hold) -> Self {
        match self {
            MenuPage::Bootsel { .. } => MenuPage::Bootsel { hold },
            MenuPage::FactoryReset { .. } => MenuPage::FactoryReset { hold },
            MenuPage::Maintenance { .. }
            | MenuPage::Capture
            | MenuPage::Stats { .. }
            | MenuPage::Credits { .. }
            | MenuPage::List
            | MenuPage::Profiles { .. }
            | MenuPage::Variants { .. }
            | MenuPage::InputMode { .. }
            | MenuPage::Socd { .. }
            | MenuPage::Dpad { .. }
            | MenuPage::Turbo { .. }
            | MenuPage::Theme { .. }
            | MenuPage::Zen { .. }
            | MenuPage::DefaultMode { .. }
            | MenuPage::Leds { .. }
            | MenuPage::Rumble { .. }
            | MenuPage::Controller { .. }
            | MenuPage::ControllerMode { .. }
            | MenuPage::ControllerDevice
            | MenuPage::ControllerTest => self,
        }
    }
}

/// A Stats or Credits page's first row after `key` (read-only: the rows
/// scroll and stop at the ends). `last`: the last first row. A `top`
/// past the end (the page was not drawn yet) comes back first.
fn scroll_rows(top: u8, key: KeyId, last: u8) -> u8 {
    let top = top.min(last);
    if let Some(d @ (Dir::Up | Dir::Down)) = dir(key) {
        if d == Dir::Down { top.saturating_add(1).min(last) } else { top.saturating_sub(1) }
    } else if let Some(forward) = page_key(key) {
        let n = VISIBLE;
        if forward { top.saturating_add(n).min(last) } else { top.saturating_sub(n) }
    } else {
        top
    }
}

/// The submenu's line of a submenu entry's page.
fn line_of(page: MenuPage) -> u8 {
    let entry = match page {
        MenuPage::Stats { .. } => Entry::Stats,
        MenuPage::Credits { .. } => Entry::Credits,
        MenuPage::FactoryReset { .. } => Entry::FactoryReset,
        MenuPage::Bootsel { .. } => Entry::Bootsel,
        MenuPage::Capture => Entry::Capture,
        MenuPage::Maintenance { .. }
        | MenuPage::List
        | MenuPage::Profiles { .. }
        | MenuPage::Variants { .. }
        | MenuPage::InputMode { .. }
        | MenuPage::Socd { .. }
        | MenuPage::Dpad { .. }
        | MenuPage::Turbo { .. }
        | MenuPage::Theme { .. }
        | MenuPage::Zen { .. }
        | MenuPage::DefaultMode { .. }
        | MenuPage::Leds { .. }
        | MenuPage::Rumble { .. }
        | MenuPage::Controller { .. }
        | MenuPage::ControllerMode { .. }
        | MenuPage::ControllerDevice
        | MenuPage::ControllerTest => Entry::Stats,
    };
    index_of(&MAINTENANCE, &entry)
}

impl Layer {
    /// A key on a page of the Maintenance submenu ([`MenuPage::in_maintenance`]).
    pub(super) fn on_maintenance(&mut self, key: KeyId, cfg: &Config, ctx: &Ctx) -> Outcome {
        let d = dir(key);
        let forward = matches!(d, Some(Dir::Down | Dir::Right));
        let n = MAINTENANCE.len();
        let m = &mut self.menu;
        match m.page {
            MenuPage::Maintenance { at } => {
                if goes_back(key) {
                    m.back_to_list();
                } else if matches!(d, Some(Dir::Up | Dir::Down)) {
                    m.page = MenuPage::Maintenance { at: step(at, n, forward) };
                } else if let Some(forward) = page_key(key) {
                    m.page = MenuPage::Maintenance { at: page(at, 0, n, forward).0 };
                } else if confirms(key) || d == Some(Dir::Right) {
                    let entry = MAINTENANCE[usize::from(at) % n];
                    if let Opens::Page(page) = opens(entry, cfg, ctx, &self.variants) {
                        m.page = page;
                    }
                }
            }
            MenuPage::Capture => {
                if goes_back(key) {
                    m.page = MenuPage::Maintenance { at: line_of(MenuPage::Capture) };
                } else if key == OK {
                    // Start (not A) arms, as on the hold pages.
                    return Outcome { arm_capture: true, ..Outcome::default() };
                }
            }
            page @ (MenuPage::Stats { .. } | MenuPage::Credits { .. }) if goes_back(key) => {
                m.page = MenuPage::Maintenance { at: line_of(page) };
            }
            MenuPage::Stats { top } => m.page = MenuPage::Stats { top: scroll_rows(top, key, ctx.about_last) },
            MenuPage::Credits { top } => m.page = MenuPage::Credits { top: scroll_rows(top, key, ctx.about_last) },
            page @ (MenuPage::Bootsel { .. } | MenuPage::FactoryReset { .. }) => {
                if goes_back(key) {
                    m.page = MenuPage::Maintenance { at: line_of(page) };
                } else if key == OK {
                    // Start (not A) starts the hold.
                    m.page = page.with_hold(Hold::Pressed);
                }
            }
            MenuPage::List
            | MenuPage::Profiles { .. }
            | MenuPage::Variants { .. }
            | MenuPage::InputMode { .. }
            | MenuPage::Socd { .. }
            | MenuPage::Dpad { .. }
            | MenuPage::Turbo { .. }
            | MenuPage::Theme { .. }
            | MenuPage::Zen { .. }
            | MenuPage::DefaultMode { .. }
            | MenuPage::Leds { .. }
            | MenuPage::Rumble { .. }
            | MenuPage::Controller { .. }
            | MenuPage::ControllerMode { .. }
            | MenuPage::ControllerDevice
            | MenuPage::ControllerTest => {}
        }
        Outcome::default()
    }

    /// The menu is open on a hold page (BOOTSEL, the factory reset) and
    /// Start went down: the config service calls [`Layer::menu_tick`]
    /// each 20 ms or so.
    pub fn holding(&self) -> bool {
        self.page == Some(Page::Menu) && matches!(self.menu.page.hold(), Some((Hold::Pressed | Hold::Since(_), _)))
    }

    /// The time, and whether Start is still down: a release ends the
    /// hold (and counts as the last key for the idle close). A hold of
    /// [`BOOTSEL_HOLD_MS`] asks for BOOTSEL, a hold of
    /// [`FACTORY_RESET_HOLD_MS`] for the factory reset, once: the page
    /// closes with it.
    pub fn menu_tick(&mut self, now_ms: u64, start_held: bool) -> Outcome {
        if !self.holding() {
            return Outcome::default();
        }
        let page = self.menu.page;
        let Some((hold, hold_ms)) = page.hold() else { return Outcome::default() };
        let hold = match (hold, start_held) {
            (_, false) => {
                self.touch(now_ms);
                Hold::Idle
            }
            (Hold::Since(t), true) if now_ms.saturating_sub(t) >= hold_ms => {
                self.menu.back_to_list();
                self.page = None;
                self.repeat = None;
                // The factory reset: core 0 keeps the layer open (the
                // neutral report) until the reset; the config service
                // closes it only after a reset that failed.
                return if matches!(page, MenuPage::FactoryReset { .. }) {
                    Outcome { factory_reset: true, close: true, ..Outcome::default() }
                } else {
                    Outcome { bootsel: true, ..Outcome::default() }
                };
            }
            (Hold::Since(t), true) => Hold::Since(t),
            (_, true) => Hold::Since(now_ms),
        };
        self.menu.page = page.with_hold(hold);
        Outcome::default()
    }
}
