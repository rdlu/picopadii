//! The colour sets (M3 plan, "Console colour sets"): the built-in
//! effects from code 16 up. A set colours a key by the logical button it
//! gives in the active profile (owner, 2026-10-28), not by its place;
//! the other keys get the body colour. A pressed key shows a lighter
//! tint of its own colour.
//!
//! Two kinds: a **shell** has a body colour only (one colour on every
//! key, as a console's case); a **full set** has a body colour and
//! colours for some buttons.
//!
//! The colours are a first guess, from photos. They are checked on the
//! S16's LEDs in a hardware round, so all of them are in [`colour_set`]
//! and nowhere else. The inspiration is in the comments only; the names
//! (`LedEffect::name`) are neutral.

use pad_config::{LedEffect, Rgb};
use pad_core::{Action, Buttons};

/// One colour set: a body colour, and the colour of some logical
/// buttons (none for a shell).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ColourSet {
    pub body: Rgb,
    /// Each entry is one button; the first entry that a key's buttons
    /// have gives its colour.
    pub buttons: &'static [(Buttons, Rgb)],
}

impl ColourSet {
    /// One colour on every key.
    pub const fn is_shell(&self) -> bool {
        self.buttons.is_empty()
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

const fn shell(body: u32) -> ColourSet {
    ColourSet { body: Rgb(body), buttons: &[] }
}

/// The set of a colour-set effect; `None` for an animation (codes 0–15).
pub const fn colour_set(effect: LedEffect) -> Option<ColourSet> {
    let set = match effect {
        LedEffect::Pressed | LedEffect::Static | LedEffect::Rainbow | LedEffect::Chase | LedEffect::Ripple => {
            return None;
        }
        // The Super Famicom and the PAL SNES: A (east) red, B (south)
        // yellow, X (north) blue, Y (west) green.
        LedEffect::FourColours => ColourSet {
            body: Rgb(0x606060),
            buttons: &[(EAST, Rgb(0xFF0000)), (SOUTH, Rgb(0xFFC000)), (NORTH, Rgb(0x0000FF)), (WEST, Rgb(0x00C000))],
        },
        // The PlayStation: triangle (north) green, circle (east) red,
        // cross (south) blue, square (west) pink.
        LedEffect::Symbols => ColourSet {
            body: Rgb(0x404040),
            buttons: &[(NORTH, Rgb(0x00FF60)), (EAST, Rgb(0xFF2020)), (SOUTH, Rgb(0x4060FF)), (WEST, Rgb(0xFF60C0))],
        },
        // The North American SNES: B (south) and A (east) concave, dark
        // purple; X (north) and Y (west) convex, lavender.
        LedEffect::Lavender => ColourSet {
            body: Rgb(0x606060),
            buttons: &[(SOUTH, Rgb(0x501490)), (EAST, Rgb(0x501490)), (NORTH, Rgb(0xB48CFF)), (WEST, Rgb(0xB48CFF))],
        },
        // The North American SNES's purple.
        LedEffect::Grape => shell(0x6A0DAD),
        // The translucent purple GBA.
        LedEffect::ClearPurple => shell(0x7020C0),
        // The translucent light blue GBA.
        LedEffect::Glacier => shell(0x60C0FF),
        // The translucent pink GBA.
        LedEffect::ClearPink => shell(0xFF4080),
        // The first Game Boy's screen: the darkest green, and the
        // lightest green for the buttons.
        LedEffect::DotMatrix => ColourSet {
            body: Rgb(0x0F380F),
            buttons: &[
                (SOUTH, Rgb(0x9BBC0F)),
                (EAST, Rgb(0x9BBC0F)),
                (WEST, Rgb(0x9BBC0F)),
                (NORTH, Rgb(0x9BBC0F)),
                (START, Rgb(0x9BBC0F)),
            ],
        },
        // The NES: grey, red A and B, black Start and Select.
        LedEffect::Brick => ColourSet {
            body: Rgb(0x505050),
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
        LedEffect::Primary => ColourSet {
            body: Rgb(0x505050),
            buttons: &[(SOUTH, Rgb(0x0030FF)), (WEST, Rgb(0x00B000)), (START, Rgb(0xFF0000))],
        },
        // The GameCube: an indigo case, the big green A (south), red B
        // (west), light grey X (east) and Y (north).
        LedEffect::BigGreen => ColourSet {
            body: Rgb(0x2A1B6E),
            buttons: &[(SOUTH, Rgb(0x00D040)), (WEST, Rgb(0xFF2020)), (NORTH, Rgb(0xA0A0A0)), (EAST, Rgb(0xA0A0A0))],
        },
        // The GameCube's indigo case.
        LedEffect::Indigo => shell(0x4030A0),
        // The Xbox 360: a white body, A (south) green, B (east) red, X
        // (west) blue, Y (north) yellow.
        LedEffect::Jewels => ColourSet {
            body: Rgb(0x808080),
            buttons: &[(SOUTH, Rgb(0x00FF00)), (EAST, Rgb(0xFF0000)), (WEST, Rgb(0x0040FF)), (NORTH, Rgb(0xFFC000))],
        },
    };
    Some(set)
}
