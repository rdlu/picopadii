//! The colour sets (M3 plan, "Console colour sets"): the built-in
//! colours, codes 16 up (`padii_config::ColourSet`). A set colours a key by
//! the logical button it gives in the active profile (owner, 2026-10-28),
//! not by its place; the other keys get the body colour. Any effect runs
//! over a set's colours (the theme module says how).
//!
//! Three kinds: a **shell** has a body colour only (one colour on every
//! key, as a console's case); a **clear shell** has a faint body colour
//! and a bright glow under a pressed key (light through a translucent
//! case, owner 2026-10-28); a **full set** has a body colour and colours
//! for some buttons.
//!
//! The colours are a first guess, from photos. They are checked on the
//! S16's LEDs in a hardware round, so all of them are in [`colour_set`]
//! and nowhere else. The inspiration is in the comments only; the names
//! (`ColourSet::name`) are neutral.

use padii_config::{ColourSet, Rgb};
use padii_core::{Action, Buttons};

/// One colour set: a body colour, and the colour of some logical
/// buttons (none for a shell).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SetColours {
    pub body: Rgb,
    /// Each entry is one button; the first entry that a key's buttons
    /// have gives its colour.
    pub buttons: &'static [(Buttons, Rgb)],
    /// The pressed colour of every key (a clear shell's glow). `None`:
    /// a lighter tint of the key's colour.
    pub glow: Option<Rgb>,
}

impl SetColours {
    /// One colour on every key, and a tint of it under a press.
    pub const fn is_shell(&self) -> bool {
        self.buttons.is_empty() && self.glow.is_none()
    }

    /// A faint colour on every key, and a bright glow under a press.
    pub const fn is_clear(&self) -> bool {
        self.buttons.is_empty() && self.glow.is_some()
    }

    /// The colour of a key that does `action` in the profile. A
    /// direction or no action gets the body colour.
    pub fn colour(&self, action: Action) -> Rgb {
        match action {
            Action::Button(b) => self.buttons.iter().find(|(m, _)| b.0 & m.0 != 0).map_or(self.body, |(_, c)| *c),
            Action::Dpad(_) | Action::None => self.body,
        }
    }
}

const SOUTH: Buttons = Buttons::SOUTH;
const EAST: Buttons = Buttons::EAST;
const WEST: Buttons = Buttons::WEST;
const NORTH: Buttons = Buttons::NORTH;
const START: Buttons = Buttons::START;
const SELECT: Buttons = Buttons::SELECT;
const L1: Buttons = Buttons::TL;
const R1: Buttons = Buttons::TR;
const L2: Buttons = Buttons::TL2;
const R2: Buttons = Buttons::TR2;

const fn shell(body: u32) -> SetColours {
    SetColours { body: Rgb(body), buttons: &[], glow: None }
}

/// A clear shell: `tint` is dim and of low saturation (the colour of the
/// case); `glow` is bright and near white (the light through it).
const fn clear(tint: u32, glow: u32) -> SetColours {
    SetColours { body: Rgb(tint), buttons: &[], glow: Some(Rgb(glow)) }
}

/// The colours of a colour set.
pub const fn colour_set(set: ColourSet) -> SetColours {
    match set {
        // The Super Famicom and the PAL SNES: A (east) red, B (south)
        // yellow, X (north) blue, Y (west) green.
        ColourSet::FourColours => SetColours {
            body: Rgb(0x606060),
            glow: None,
            buttons: &[(EAST, Rgb(0xFF0000)), (SOUTH, Rgb(0xFFC000)), (NORTH, Rgb(0x0000FF)), (WEST, Rgb(0x00C000))],
        },
        // The PlayStation: triangle (north) green, circle (east) red,
        // cross (south) blue, square (west) pink.
        ColourSet::Symbols => SetColours {
            body: Rgb(0x404040),
            glow: None,
            buttons: &[(NORTH, Rgb(0x00FF60)), (EAST, Rgb(0xFF2020)), (SOUTH, Rgb(0x4060FF)), (WEST, Rgb(0xFF60C0))],
        },
        // The North American SNES: B (south) and A (east) concave, dark
        // purple; X (north) and Y (west) convex, lavender.
        ColourSet::Lavender => SetColours {
            body: Rgb(0x606060),
            glow: None,
            buttons: &[(SOUTH, Rgb(0x501490)), (EAST, Rgb(0x501490)), (NORTH, Rgb(0xB48CFF)), (WEST, Rgb(0xB48CFF))],
        },
        // The North American SNES's purple.
        ColourSet::Grape => shell(0x6A0DAD),
        // The translucent purple GBA: a faint grey-violet, a white-violet
        // glow. Grape is the solid, deep purple; as a plain shell the two
        // looked the same on the LEDs (owner, 2026-10-28).
        ColourSet::ClearPurple => clear(0x584078, 0xE0C8FF),
        // The translucent light blue GBA: a faint grey-blue, a white-blue
        // glow.
        ColourSet::Glacier => clear(0x386078, 0xC8F0FF),
        // The translucent pink GBA: a faint grey-pink, a white-pink glow.
        ColourSet::ClearPink => clear(0x784058, 0xFFC8E0),
        // The first Game Boy's screen: the darkest green, and the
        // lightest green for the buttons.
        ColourSet::DotMatrix => SetColours {
            body: Rgb(0x0F380F),
            glow: None,
            buttons: &[
                (SOUTH, Rgb(0x9BBC0F)),
                (EAST, Rgb(0x9BBC0F)),
                (WEST, Rgb(0x9BBC0F)),
                (NORTH, Rgb(0x9BBC0F)),
                (START, Rgb(0x9BBC0F)),
            ],
        },
        // The NES: grey, red A and B, black Start and Select.
        ColourSet::Brick => SetColours {
            body: Rgb(0x505050),
            glow: None,
            buttons: &[
                (SOUTH, Rgb(0xE00000)),
                (EAST, Rgb(0xE00000)),
                (WEST, Rgb(0xE00000)),
                (NORTH, Rgb(0xE00000)),
                (START, Rgb(0x000000)),
                (SELECT, Rgb(0x000000)),
            ],
        },
        // The N64: blue A (south), green B (west), red Start. Its yellow
        // C buttons are the right stick's keys: the profile map has no
        // stick actions yet, so they get the body colour.
        ColourSet::Primary => SetColours {
            body: Rgb(0x505050),
            glow: None,
            buttons: &[(SOUTH, Rgb(0x0030FF)), (WEST, Rgb(0x00B000)), (START, Rgb(0xFF0000))],
        },
        // The GameCube: an indigo case, the big green A (south), red B
        // (west), light grey X (east) and Y (north).
        ColourSet::BigGreen => SetColours {
            body: Rgb(0x2A1B6E),
            glow: None,
            buttons: &[(SOUTH, Rgb(0x00D040)), (WEST, Rgb(0xFF2020)), (NORTH, Rgb(0xA0A0A0)), (EAST, Rgb(0xA0A0A0))],
        },
        // The GameCube's indigo case.
        ColourSet::Indigo => shell(0x4030A0),
        // The Xbox 360: a white body, A (south) green, B (east) red, X
        // (west) blue, Y (north) yellow.
        ColourSet::Jewels => SetColours {
            body: Rgb(0x808080),
            glow: None,
            buttons: &[(SOUTH, Rgb(0x00FF00)), (EAST, Rgb(0xFF0000)), (WEST, Rgb(0x0040FF)), (NORTH, Rgb(0xFFC000))],
        },
        // The Neo Geo (AES pad, MVS panel): A red, B yellow, C green, D
        // blue. A to D as the NEOGEO mini's pad and its USB mode: A west,
        // B south, C north, D east. On the factory map: B3 A, B4 C on top;
        // B1 B, B2 D below. The black body is a dim grey: black reads as
        // off.
        ColourSet::ArcadeFour => SetColours {
            body: Rgb(0x303030),
            glow: None,
            buttons: &[(WEST, Rgb(0xFF0000)), (SOUTH, Rgb(0xFFC000)), (NORTH, Rgb(0x00C000)), (EAST, Rgb(0x0030FF))],
        },
        // The first Japanese Mega Drive pad: a black body, A B C with red
        // letters, a blue Start. A B C as the Mega Drive Mini's USB mode
        // and the all-button pads: south, east, R2 (B1 B2 R2, one row).
        ColourSet::RedTrio => SetColours {
            body: Rgb(0x303030),
            glow: None,
            buttons: &[(SOUTH, Rgb(0xE00000)), (EAST, Rgb(0xE00000)), (R2, Rgb(0xE00000)), (START, Rgb(0x0030FF))],
        },
        // The first grey Japanese Saturn pad: a grey body, the six main
        // buttons and Start blue-violet. A B C as the pad's lower row
        // (south, east, R2), X Y Z as its upper row (west, north, R1):
        // B1 B2 R2 under B3 B4 R1.
        ColourSet::VioletSix => SetColours {
            body: Rgb(0x505050),
            glow: None,
            buttons: &[
                (SOUTH, Rgb(0x5028E0)),
                (EAST, Rgb(0x5028E0)),
                (R2, Rgb(0x5028E0)),
                (WEST, Rgb(0x5028E0)),
                (NORTH, Rgb(0x5028E0)),
                (R1, Rgb(0x5028E0)),
                (START, Rgb(0x5028E0)),
            ],
        },
        // The white Japanese Saturn pad: A green, B yellow, C blue, X Y Z
        // light grey, L, R and Start pink. A B C X Y Z as in `VioletSix`;
        // L and R on the two keys left over, L1 and L2.
        ColourSet::Pastels => SetColours {
            body: Rgb(0x707070),
            glow: None,
            buttons: &[
                (SOUTH, Rgb(0x00C040)),
                (EAST, Rgb(0xFFC000)),
                (R2, Rgb(0x0060FF)),
                (WEST, Rgb(0xB0B0B0)),
                (NORTH, Rgb(0xB0B0B0)),
                (R1, Rgb(0xB0B0B0)),
                (L1, Rgb(0xFF60A0)),
                (L2, Rgb(0xFF60A0)),
                (START, Rgb(0xFF60A0)),
            ],
        },
    }
}
