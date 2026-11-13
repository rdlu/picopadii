//! A profile's settings of the merge (owner, 2026-11-13): what the input
//! of a controller on the host port does when the global `added` is
//! merge. Five fields of the profile record, 20 to 24, each not written
//! at its default ([`AddedSettings::DEFAULT`]).

use crate::codes::AddedSticks;
use padii_core::merge::{DEFAULT_DEAD_ZONE, MAX_DEAD_ZONE, Setup};

/// The largest `added_dead_zone`, in percent.
pub const MAX_ADDED_DEAD_ZONE: u8 = MAX_DEAD_ZONE;
/// The `added_dead_zone` when the profile sets none.
pub const DEFAULT_ADDED_DEAD_ZONE: u8 = DEFAULT_DEAD_ZONE;

/// The merge settings of a profile, resolved.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AddedSettings {
    /// `added_buttons` (field 20): the controller's buttons and D-pad
    /// join the pad's keys.
    pub buttons: bool,
    /// `added_sticks` (field 21): the controller's sticks on, off, or
    /// swapped.
    pub sticks: AddedSticks,
    /// `added_dead_zone` (field 22): the radius in percent of a full
    /// deflection, 0 to [`MAX_ADDED_DEAD_ZONE`]. In it, the pad's own
    /// stick stays.
    pub dead_zone: u8,
    /// `added_gyro` (field 23): the controller's motion goes to the host,
    /// in a mode that carries motion.
    pub gyro: bool,
    /// `added_rumble` (field 24): the host's rumble goes to the
    /// controller.
    pub rumble: bool,
}

impl AddedSettings {
    /// All on, a dead zone of 10 % (owner, 2026-11-13).
    pub const DEFAULT: AddedSettings = AddedSettings {
        buttons: true,
        sticks: AddedSticks::On,
        dead_zone: DEFAULT_ADDED_DEAD_ZONE,
        gyro: true,
        rumble: true,
    };

    /// The part that padii-core's merge stage runs.
    pub const fn to_core(&self) -> Setup {
        Setup { buttons: self.buttons, sticks: self.sticks.to_core(), dead_zone: self.dead_zone }
    }
}

impl Default for AddedSettings {
    fn default() -> Self {
        Self::DEFAULT
    }
}
