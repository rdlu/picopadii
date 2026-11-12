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
//!   second confirmation. Merge is stored and does nothing yet: its line
//!   is tagged "later". Off is "Stop the relay". Off also stops the host
//!   port (2026-11-12, `host_port/power.rs`): from merge it restarts the
//!   pad in the same mode; merge or relay starts the port again.
//! - **Device** ([`MenuPage::ControllerDevice`]): the product, the state,
//!   the battery, the firmware and the report rate, read-only.
//! - **Test** ([`MenuPage::ControllerTest`]): the live view of the sticks,
//!   the buttons and the gyro. A or Start buzzes the controller for
//!   `host_switch::BUZZ_MS` ([`Outcome::buzz`]).
//!
//! The merge's per-profile rows (Buttons, Sticks, Gyro, Rumble) are not
//! here: those settings do not exist yet (builder, 2026-11-08). A back
//! key on a page goes back to the submenu, its cursor on that line; on
//! the submenu to the list. L1/R1 do nothing on these pages, and the
//! list's groups skip the entry, as for Maintenance. The Device and Test
//! pages stay open with no key (the user holds the controller, not the
//! pad), as the Stats and Credits pages.

use super::{Dir, MenuPage, confirms, dir, goes_back, index_of, page, page_key, step};
use crate::config::Config;
use crate::host_view::MODES;
use crate::layer::{Layer, Outcome, Page};
use pad_boards::KeyId;

/// The lines of the Controller submenu, in order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ControllerLine {
    Mode,
    Device,
    Test,
}

/// The submenu's lines.
pub const CONTROLLER: [ControllerLine; 3] = [ControllerLine::Mode, ControllerLine::Device, ControllerLine::Test];

/// The Mode page's bottom line.
pub const MODE_NOTE: &str = "Relay on or off restarts";

impl ControllerLine {
    pub const fn label(self) -> &'static str {
        match self {
            ControllerLine::Mode => pad_screen::menu::controller::MODE,
            ControllerLine::Device => pad_screen::menu::controller::DEVICE,
            ControllerLine::Test => pad_screen::menu::controller::TEST,
        }
    }

    /// The line's page, opened on the settings now.
    fn page(self, cfg: &Config) -> MenuPage {
        match self {
            ControllerLine::Mode => MenuPage::ControllerMode { at: index_of(&MODES, &cfg.global.added) },
            ControllerLine::Device => MenuPage::ControllerDevice,
            ControllerLine::Test => MenuPage::ControllerTest,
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
                } else if confirms(key) || d == Some(Dir::Right) {
                    m.page = CONTROLLER[usize::from(at) % n].page(cfg);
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
