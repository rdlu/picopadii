//! The menu's Controller entry (owner, 2026-11-08; M6 part 3 step 2b,
//! configuration §7.4, screen §6.8.9): the added controller on the host
//! port. After Rumble in the list, in a build with the host port only
//! (the default build has no port: the entry is not on its list).
//!
//! A submenu in the Maintenance entry's style ([`CONTROLLER`]):
//!
//! - **Mode** ([`MenuPage::ControllerMode`]): Off, Merge, Relay, the global
//!   `added`, the current one checked. Up/Down move (around the ends),
//!   confirm keeps the line with one global edit (the unsaved mark shows
//!   it; Save keeps it over a power cycle) and goes back to the submenu.
//!   Relay on restarts the pad as a Switch Pro for this boot, off goes
//!   back to the mode before (`relay::restart_for`, after the config
//!   service's next pass): the same restart as a change from the PC. The
//!   page's bottom line says so; as on the Input mode page, there is no
//!   second confirmation. Merge needs no restart of its own: core 0 reads
//!   `added` at each pass (`merge.rs`). Off is "Stop the relay". Off
//!   also stops the host
//!   port (2026-11-12, `host_port/power.rs`): from merge it restarts the
//!   pad in the same mode; merge or relay starts the port again.
//! - **Device** ([`MenuPage::ControllerDevice`]): the product, the state,
//!   the battery, the firmware and the report rate, read-only.
//! - **Test** ([`MenuPage::ControllerTest`]): the live view of the sticks,
//!   the buttons and the gyro. A or Start buzzes the controller for
//!   `host_switch::BUZZ_MS` ([`Outcome::buzz`]).
//!
//! - **The merge's lines** (2026-11-13, owner's decisions 3): Buttons,
//!   Sticks, Dead zone, Gyro and Rumble, the active profile's `added_*`
//!   settings. They have no page: Left/Right (and confirm, forward)
//!   change the value in the line, with one profile edit each (the unsaved
//!   mark shows it). Buttons, Gyro and Rumble go on and off; Sticks goes
//!   Off, On, Swap, around; Dead zone goes by [`DEAD_ZONE_STEP`] % in 0 to
//!   50, and stops at the ends. The change counts at once.
//!
//! A back key on a page goes back to the submenu, its cursor on that line; on
//! the submenu to the list. L1/R1 do nothing on these pages, and the
//! list's groups skip the entry, as for Maintenance. The Device and Test
//! pages stay open with no key (the user holds the controller, not the
//! pad), as the Stats and Credits pages.

use super::{Dir, MenuPage, confirms, dir, goes_back, index_of, page, page_key, step};
use crate::config::Config;
use crate::host_view::MODES;
use crate::layer::{Layer, Outcome, Page};
use padii_boards::KeyId;
use padii_config::{AddedSettings, AddedSticks, MAX_ADDED_DEAD_ZONE};

/// The lines of the Controller submenu, in order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ControllerLine {
    Mode,
    Device,
    Test,
    Buttons,
    Sticks,
    DeadZone,
    Gyro,
    Rumble,
}

/// The submenu's lines.
pub const CONTROLLER: [ControllerLine; 8] = [
    ControllerLine::Mode,
    ControllerLine::Device,
    ControllerLine::Test,
    ControllerLine::Buttons,
    ControllerLine::Sticks,
    ControllerLine::DeadZone,
    ControllerLine::Gyro,
    ControllerLine::Rumble,
];

/// The Dead zone line's step, in %.
pub const DEAD_ZONE_STEP: u8 = 5;

/// The submenu's first line shown for the cursor at `at`: the cursor on
/// the last line shown, or the first lines.
pub const fn controller_top(at: u8) -> u8 {
    at.saturating_sub(super::VISIBLE - 1)
}

/// The Sticks line's next value (around the ends).
const fn next_sticks(s: AddedSticks, forward: bool) -> AddedSticks {
    match (s, forward) {
        (AddedSticks::Off, true) | (AddedSticks::Swap, false) => AddedSticks::On,
        (AddedSticks::On, true) | (AddedSticks::Off, false) => AddedSticks::Swap,
        (AddedSticks::Swap, true) | (AddedSticks::On, false) => AddedSticks::Off,
    }
}

/// The merge's settings after a change of `line` (`forward`: Right or
/// confirm); `None` for a line that has a page.
pub fn changed(line: ControllerLine, a: AddedSettings, forward: bool) -> Option<AddedSettings> {
    let mut a = a;
    match line {
        ControllerLine::Mode | ControllerLine::Device | ControllerLine::Test => return None,
        ControllerLine::Buttons => a.buttons = !a.buttons,
        ControllerLine::Sticks => a.sticks = next_sticks(a.sticks, forward),
        ControllerLine::DeadZone => {
            a.dead_zone = if forward {
                a.dead_zone.saturating_add(DEAD_ZONE_STEP).min(MAX_ADDED_DEAD_ZONE)
            } else {
                a.dead_zone.saturating_sub(DEAD_ZONE_STEP)
            };
        }
        ControllerLine::Gyro => a.gyro = !a.gyro,
        ControllerLine::Rumble => a.rumble = !a.rumble,
    }
    Some(a)
}

/// The Mode page's bottom line.
pub const MODE_NOTE: &str = "Relay on or off restarts";

impl ControllerLine {
    pub const fn label(self) -> &'static str {
        match self {
            ControllerLine::Mode => padii_screen::menu::controller::MODE,
            ControllerLine::Device => padii_screen::menu::controller::DEVICE,
            ControllerLine::Test => padii_screen::menu::controller::TEST,
            ControllerLine::Buttons => padii_screen::menu::controller::BUTTONS,
            ControllerLine::Sticks => padii_screen::menu::controller::STICKS,
            ControllerLine::DeadZone => padii_screen::menu::controller::DEAD_ZONE,
            ControllerLine::Gyro => padii_screen::menu::controller::GYRO,
            ControllerLine::Rumble => padii_screen::menu::controller::RUMBLE,
        }
    }

    /// The line's page, opened on the settings now; `None` for a line
    /// that changes in place.
    fn page(self, cfg: &Config) -> Option<MenuPage> {
        match self {
            ControllerLine::Mode => Some(MenuPage::ControllerMode { at: index_of(&MODES, &cfg.global.added) }),
            ControllerLine::Device => Some(MenuPage::ControllerDevice),
            ControllerLine::Test => Some(MenuPage::ControllerTest),
            ControllerLine::Buttons
            | ControllerLine::Sticks
            | ControllerLine::DeadZone
            | ControllerLine::Gyro
            | ControllerLine::Rumble => None,
        }
    }
}

impl MenuPage {
    /// A page of the Controller submenu: the submenu and its lines' pages.
    pub const fn in_controller(self) -> bool {
        match self {
            MenuPage::Controller { .. }
            | MenuPage::ControllerMode { .. }
            | MenuPage::ControllerDevice
            | MenuPage::ControllerTest => true,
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
            | MenuPage::Maintenance { .. }
            | MenuPage::FactoryReset { .. }
            | MenuPage::Bootsel { .. }
            | MenuPage::Capture
            | MenuPage::Stats { .. }
            | MenuPage::Credits { .. } => false,
        }
    }
}

impl Layer {
    /// A key on a page of the Controller submenu ([`MenuPage::in_controller`]).
    pub(super) fn on_controller(&mut self, key: KeyId, cfg: &mut Config) -> Outcome {
        let d = dir(key);
        let forward = matches!(d, Some(Dir::Down | Dir::Right));
        let vertical = matches!(d, Some(Dir::Up | Dir::Down));
        let m = &mut self.menu;
        let line = |l: ControllerLine| MenuPage::Controller { at: index_of(&CONTROLLER, &l) };
        match m.page {
            MenuPage::Controller { at } => {
                let n = CONTROLLER.len();
                if goes_back(key) {
                    m.back_to_list();
                } else if vertical {
                    m.page = MenuPage::Controller { at: step(at, n, forward) };
                } else if let Some(forward) = page_key(key) {
                    m.page = MenuPage::Controller { at: page(at, 0, n, forward).0 };
                } else if confirms(key) || matches!(d, Some(Dir::Left | Dir::Right)) {
                    let l = CONTROLLER[usize::from(at) % n];
                    if let Some(p) = l.page(cfg) {
                        // Left is not a way into a page.
                        if d != Some(Dir::Left) {
                            m.page = p;
                        }
                        return Outcome::default();
                    }
                    let forward = d != Some(Dir::Left);
                    let Some(a) = changed(l, cfg.profile.added, forward) else {
                        return Outcome::default();
                    };
                    if a == cfg.profile.added {
                        return Outcome::default();
                    }
                    // One edit (CLAUDE.md: one edit, one unsaved mark).
                    cfg.edit_profile(|p| p.added = a);
                    return Outcome { changed: true, ..Outcome::default() };
                }
            }
            MenuPage::ControllerMode { at } => {
                if goes_back(key) {
                    m.page = line(ControllerLine::Mode);
                } else if vertical {
                    m.page = MenuPage::ControllerMode { at: step(at, MODES.len(), forward) };
                } else if confirms(key) {
                    m.page = line(ControllerLine::Mode);
                    let added = MODES[usize::from(at) % MODES.len()];
                    if cfg.global.added == added {
                        return Outcome::default();
                    }
                    // One edit; the config service restarts the pad when
                    // the relay goes on or off (`relay::restart_for`).
                    cfg.edit_global(|g| g.added = added);
                    return Outcome { changed: true, ..Outcome::default() };
                }
            }
            MenuPage::ControllerDevice => {
                if goes_back(key) {
                    m.page = line(ControllerLine::Device);
                }
            }
            MenuPage::ControllerTest => {
                if goes_back(key) {
                    m.page = line(ControllerLine::Test);
                } else if confirms(key) {
                    return Outcome { buzz: true, ..Outcome::default() };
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
            | MenuPage::Maintenance { .. }
            | MenuPage::FactoryReset { .. }
            | MenuPage::Bootsel { .. }
            | MenuPage::Capture
            | MenuPage::Stats { .. }
            | MenuPage::Credits { .. } => {}
        }
        Outcome::default()
    }

    /// The menu is open on the Device or the Test page: a live page that
    /// stays open with no key (the idle close does not apply).
    pub fn on_live_page(&self) -> bool {
        self.page == Some(Page::Menu) && matches!(self.menu.page, MenuPage::ControllerDevice | MenuPage::ControllerTest)
    }
}
