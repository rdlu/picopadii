//! What the history calls its inputs (design §6.8.1): the action the
//! host receives, named for the active platform, or in learn mode, where
//! the frame carries no actions, the keys themselves.
//!
//! The tables are indexed by the bit of [`padii_core::Buttons`]. The fonts
//! are ASCII (and the arrows), so the PlayStation shapes and the Switch's
//! − and + are spelled in ASCII; `+` alone would read as the joiner of a
//! combined entry (`↓+LB`), so the Switch's are `(-)` and `(+)`.

use padii_boards::Platform;
use padii_core::Buttons;

/// The buttons that have a name: bits 0 to 16 of [`Buttons`]. Bits 14
/// to 16 are the Switch 2 Pro Controller's C, GL and GR; each table
/// calls them so, because only that controller has them.
pub const NAMED: usize = 17;

/// Whose names the history uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Names {
    /// The actions, named for a platform; the history takes [`Buttons`].
    Platform(Platform),
    /// The actions, by their logical names (`B1`, `L1`, `S1`, `A1`); the
    /// history takes [`Buttons`].
    Neutral,
    /// The keys, by the board's input names (`B1`, `L3B`); the history
    /// takes a mask over the model's keys. Learn mode: no map, so no
    /// action to name.
    Keys,
}

/// Xbox (XInput, and the PC modes). MISC1 has no Xbox 360 button: XInput
/// drops it and the HID gamepad sends it as a plain button, so it keeps
/// its logical name, `A2`.
pub const XBOX: [&str; NAMED] =
    ["A", "B", "X", "Y", "LB", "RB", "LT", "RT", "Back", "Start", "LS", "RS", "Guide", "A2", "C", "GL", "GR"];

/// Switch (the HORI identity), by position: south is B, east is A, west
/// is Y, north is X.
pub const SWITCH: [&str; NAMED] =
    ["B", "A", "Y", "X", "L", "R", "ZL", "ZR", "(-)", "(+)", "LS", "RS", "Home", "Capture", "C", "GL", "GR"];

/// PlayStation (for a later identity): the face buttons as ASCII shapes,
/// cross `X`, circle `O`, square `[]`, triangle `/\`; Share and Options
/// as on the PS4. MISC1 (the touchpad on a later identity) stays `A2`
/// until that identity decides.
pub const PS: [&str; NAMED] =
    ["X", "O", "[]", "/\\", "L1", "R1", "L2", "R2", "Share", "Options", "L3", "R3", "PS", "A2", "C", "GL", "GR"];

/// The DualShock 3 (the PS3 identity): as [`PS`], but Select and Start.
/// MISC1 has no DualShock 3 button (the identity sends nothing for it),
/// so it keeps its logical name, `A2`, as on the Xbox.
pub const PS3: [&str; NAMED] =
    ["X", "O", "[]", "/\\", "L1", "R1", "L2", "R2", "Select", "Start", "L3", "R3", "PS", "A2", "C", "GL", "GR"];

/// The logical names (the GP2040-CE-compatible bit names of
/// [`Buttons`]), when no platform is known.
pub const NEUTRAL: [&str; NAMED] =
    ["B1", "B2", "B3", "B4", "L1", "R1", "L2", "R2", "S1", "S2", "L3", "R3", "A1", "A2", "C", "GL", "GR"];

impl Names {
    /// The action names, by [`Buttons`] bit; `None` for [`Names::Keys`].
    pub const fn table(self) -> Option<&'static [&'static str; NAMED]> {
        match self {
            Names::Platform(Platform::Xbox) => Some(&XBOX),
            Names::Platform(Platform::Switch) => Some(&SWITCH),
            Names::Platform(Platform::Ps) => Some(&PS),
            Names::Platform(Platform::Ps3) => Some(&PS3),
            Names::Neutral => Some(&NEUTRAL),
            Names::Keys => None,
        }
    }
}

impl From<Option<Platform>> for Names {
    /// A platform's action names, or the neutral ones.
    fn from(p: Option<Platform>) -> Self {
        p.map_or(Names::Neutral, Names::Platform)
    }
}

const _: () = assert!(Buttons::GRIPR.0 == 1 << (NAMED - 1));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_follow_the_buttons() {
        let at = |t: &[&'static str; NAMED], b: Buttons| t[b.0.trailing_zeros() as usize];
        assert_eq!(at(&XBOX, Buttons::SOUTH), "A");
        assert_eq!(at(&XBOX, Buttons::MODE), "Guide");
        assert_eq!(at(&SWITCH, Buttons::SOUTH), "B");
        assert_eq!(at(&SWITCH, Buttons::NORTH), "X");
        assert_eq!(at(&SWITCH, Buttons::MISC1), "Capture");
        assert_eq!(at(&PS, Buttons::NORTH), "/\\");
        assert_eq!(at(&PS, Buttons::SELECT), "Share");
        assert_eq!(at(&PS3, Buttons::SELECT), "Select");
        assert_eq!(at(&PS3, Buttons::START), "Start");
        assert_eq!(at(&PS3, Buttons::MODE), "PS");
        assert_eq!(at(&PS3, Buttons::MISC1), "A2");
        // The PS3 names differ from the PS4 names in S1 and S2 only.
        let differ: std::vec::Vec<usize> = (0..NAMED).filter(|&i| PS[i] != PS3[i]).collect();
        assert_eq!(differ, [8, 9]);
        assert_eq!(at(&NEUTRAL, Buttons::THUMBL), "L3");
        assert_eq!(at(&SWITCH, Buttons::C), "C");
        assert_eq!(at(&SWITCH, Buttons::GRIPL), "GL");
        assert_eq!(at(&SWITCH, Buttons::GRIPR), "GR");
        // No name is the joiner alone, and every name is ASCII.
        for t in [&XBOX, &SWITCH, &PS, &PS3, &NEUTRAL] {
            assert!(t.iter().all(|n| !n.is_empty() && *n != "+" && n.is_ascii()));
        }
    }
}
