//! The menu's Rumble page (owner, 2026-10-29; configuration §7.4,
//! screen §6.8.3): the active profile's rumble (field 16) and
//! `rumble_speed`, next to the LEDs page (L1/R1 go from one to the
//! other).
//!
//! Three rows ([`RumbleRow`]), in the LEDs page's style:
//!
//! - **Effect** `◀ Blink ▶`: what the lights do under rumble. Left and
//!   Right step it, A (B1) opens its value list ([`effect_picks`]): Off,
//!   Dim, Colour, Blink, Blink rate, Blink depth, Blink dim, Fast
//!   rainbow, Fast chase, Earthquake, Lightning, Fire, Glacier melt. The
//!   blink's `BlinkBy` is in the effect's entry (Blink is both, Blink
//!   rate and Blink depth the others), so the page has no own row for
//!   it. Blink dim keeps the profile's `BlinkBy`. An effect code that
//!   this build does not know shows as `Unknown` at the end, and Start
//!   on it keeps the code.
//! - **Colour** `◀ Teal ▶`: the solid colour ([`colour_picks`]):
//!   `Default` (the effect's own colour: teal for Colour, white for
//!   Lightning) or `None` for an effect with no own colour (the blink
//!   goes dark), then the eleven solid colours. An exact colour from
//!   the PC shows as `Custom` after the first entry, and Start on it
//!   keeps it. An effect that does not use the colour (Fire, Glacier
//!   melt, the fast effects) shows `-`, and Up/Down skip the row.
//! - **Speed** `50` over ten cells: the rumble speed, 0–100, in steps of
//!   [`RUMBLE_SPEED_STEP`] (a value from the PC goes to the next step).
//!
//! Start keeps all three in the active profile with one edit (the
//! unsaved mark is right); a back key drops them. A pick in a value list
//! keeps that row at once (`pick.rs`). While the page is open the
//! lights show the chosen rumble and speed as if a rumble of
//! [`crate::lights_input::RUMBLE_PREVIEW_LEVEL`] were on
//! ([`Layer::preview_rumble`]).
//!
//! XInput, XInput++ and the Switch Pro have rumble; in another mode the page still edits the
//! profile, and its bottom line says "Mode has no rumble".

use super::{Menu, MenuPage, index_of, step};
use crate::config::Config;
use crate::layer::{Layer, Outcome, Page};
use crate::lights_input::RumblePreview;
use core::fmt::Write as _;
use heapless::{String, Vec};
use padii_config::{BlinkBy, MAX_RUMBLE_SPEED, Profile, Rumble, RumbleColour, RumbleEffect, SolidColour};

/// The rows of the Rumble entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RumbleRow {
    Effect,
    /// The solid colour: only for an effect that uses a colour.
    Colour,
    Speed,
}

impl RumbleRow {
    /// The row's index on the page, from the top.
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The next row up or down, around; the Colour row only when the
    /// effect uses a colour.
    pub const fn step(self, forward: bool, coloured: bool) -> Self {
        let next = match (self, forward) {
            (RumbleRow::Effect, true) | (RumbleRow::Speed, false) => RumbleRow::Colour,
            (RumbleRow::Colour, true) | (RumbleRow::Effect, false) => RumbleRow::Speed,
            (RumbleRow::Speed, true) | (RumbleRow::Colour, false) => RumbleRow::Effect,
        };
        match next {
            RumbleRow::Colour if !coloured => next.step(forward, coloured),
            RumbleRow::Effect | RumbleRow::Colour | RumbleRow::Speed => next,
        }
    }
}

/// The Speed row's step (owner, 2026-10-29: steps of 10).
pub const RUMBLE_SPEED_STEP: u8 = 10;

// The steps land on both ends.
const _: () = assert!(MAX_RUMBLE_SPEED.is_multiple_of(RUMBLE_SPEED_STEP));

/// The rumble speed one step forward or back, on the steps (a value from
/// the PC between two goes to the next one that way), within 0–100.
pub fn step_speed(speed: u8, forward: bool) -> u8 {
    let s = speed.min(MAX_RUMBLE_SPEED);
    let at = s / RUMBLE_SPEED_STEP;
    let s = if forward {
        (at + 1).saturating_mul(RUMBLE_SPEED_STEP)
    } else if !s.is_multiple_of(RUMBLE_SPEED_STEP) {
        at * RUMBLE_SPEED_STEP
    } else {
        at.saturating_sub(1) * RUMBLE_SPEED_STEP
    };
    s.min(MAX_RUMBLE_SPEED)
}

/// An entry of the Effect row's list: an effect code and, for the blink,
/// its `BlinkBy`; `None`: the profile's `BlinkBy` stays.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EffectPick {
    pub effect: u8,
    pub by: Option<BlinkBy>,
}

/// The longest Effect list: every effect, the blink two more times (by
/// rate, by depth) and an unknown code.
pub const RUMBLE_EFFECTS: usize = RumbleEffect::ALL.len() + 3;
/// The longest Colour list: `Default` or `None`, `Custom`, the solid
/// colours and an unknown code.
pub const RUMBLE_COLOURS: usize = SolidColour::ALL.len() + 3;

/// The Effect row's list for `from` (the profile's rumble when the page
/// opened), in the menu's order.
pub fn effect_picks(from: Rumble) -> Vec<EffectPick, RUMBLE_EFFECTS> {
    let mut v = Vec::new();
    for e in RumbleEffect::ALL {
        let code = e.code();
        let pick = |by| EffectPick { effect: code, by };
        let _ = match e {
            // Blink, Blink rate, Blink depth: before Blink dim.
            RumbleEffect::Blink => {
                let _ = v.push(pick(Some(BlinkBy::Both)));
                let _ = v.push(pick(Some(BlinkBy::Rate)));
                v.push(pick(Some(BlinkBy::Depth)))
            }
            RumbleEffect::Off
            | RumbleEffect::Dim
            | RumbleEffect::Colour
            | RumbleEffect::BlinkDim
            | RumbleEffect::FastRainbow
            | RumbleEffect::FastChase
            | RumbleEffect::Earthquake
            | RumbleEffect::Lightning
            | RumbleEffect::Fire
            | RumbleEffect::GlacierMelt => v.push(pick(None)),
        };
    }
    if from.known().is_none() {
        let _ = v.push(EffectPick { effect: from.effect, by: None });
    }
    v
}

/// The name of an Effect entry: `Blink rate`, `Glacier melt`, `Unknown`.
pub fn effect_pick_name(p: EffectPick) -> &'static str {
    match (RumbleEffect::from_code(p.effect), p.by) {
        (Some(RumbleEffect::Blink), Some(BlinkBy::Rate)) => "Blink rate",
        (Some(RumbleEffect::Blink), Some(BlinkBy::Depth)) => "Blink depth",
        (Some(e), _) => e.name(),
        (None, _) => UNKNOWN,
    }
}

/// The name of a code that this build does not know.
pub const UNKNOWN: &str = "Unknown";

/// The Colour row's list for `from`: the effect's own colour, the
/// profile's exact colour, the solid colours, an unknown code.
pub fn colour_picks(from: Rumble) -> Vec<RumbleColour, RUMBLE_COLOURS> {
    let mut v = Vec::new();
    let _ = v.push(RumbleColour::Own);
    if let RumbleColour::Exact(_) = from.colour {
        let _ = v.push(from.colour);
    }
    for c in SolidColour::ALL {
        let _ = v.push(RumbleColour::Solid(c.code()));
    }
    if let RumbleColour::Solid(code) = from.colour
        && SolidColour::from_code(code).is_none()
    {
        let _ = v.push(from.colour);
    }
    v
}

/// The name of a Colour entry for `effect`: `Default` (its own colour)
/// or `None` (no own colour), `Custom`, `Teal`, `Unknown`.
pub fn colour_pick_name(c: RumbleColour, effect: RumbleEffect) -> &'static str {
    match c {
        RumbleColour::Own if effect.own_colour().is_some() => OWN_COLOUR,
        RumbleColour::Own => NO_COLOUR,
        RumbleColour::Exact(_) => CUSTOM,
        RumbleColour::Solid(code) => match SolidColour::from_code(code) {
            Some(s) => s.name(),
            None => UNKNOWN,
        },
    }
}

pub const OWN_COLOUR: &str = "Default";
pub const NO_COLOUR: &str = "None";
pub const CUSTOM: &str = "Custom";
/// The Colour row's value for an effect that does not use a colour.
pub const NOT_USED: &str = "-";

/// The rumble at `effect` and `colour` (indexes in the lists of `from`).
pub fn rumble_at(from: Rumble, effect: u8, colour: u8) -> Rumble {
    let e = effect_picks(from).get(usize::from(effect)).copied();
    let c = colour_picks(from).get(usize::from(colour)).copied();
    Rumble {
        effect: e.map_or(from.effect, |e| e.effect),
        colour: c.unwrap_or(from.colour),
        blink_by: e.and_then(|e| e.by).unwrap_or(from.blink_by),
    }
}

/// The index of `from`'s effect in its list.
pub fn effect_index(from: Rumble) -> u8 {
    let list = effect_picks(from);
    let at = list.iter().position(|p| p.effect == from.effect && p.by.is_none_or(|by| by == from.blink_by));
    at.map_or(0, |i| i as u8)
}

/// The index of `from`'s colour in its list.
pub fn colour_index(from: Rumble) -> u8 {
    index_of(&colour_picks(from), &from.colour)
}

/// The names of the Effect list of `from`.
pub fn effect_names(from: Rumble) -> Vec<&'static str, RUMBLE_EFFECTS> {
    effect_picks(from).iter().map(|p| effect_pick_name(*p)).collect()
}

/// The names of the Colour list of `from`, for the effect that plays
/// at `effect` (its own colour is `Default` or `None`).
pub fn colour_names(from: Rumble, effect: RumbleEffect) -> Vec<&'static str, RUMBLE_COLOURS> {
    colour_picks(from).iter().map(|c| colour_pick_name(*c, effect)).collect()
}

/// Every text that the Colour row can show, for the page's font: the
/// names of each list, `-`.
pub const COLOUR_TEXTS: [&str; 5] = [OWN_COLOUR, NO_COLOUR, CUSTOM, UNKNOWN, NOT_USED];

/// The Rumble entry's value in the menu list: the effect's name, as
/// the Effect row shows it (`Blink rate`, `Unknown`).
pub fn rumble_value(r: Rumble) -> &'static str {
    let by = (r.known() == Some(RumbleEffect::Blink)).then_some(r.blink_by);
    effect_pick_name(EffectPick { effect: r.effect, by })
}

/// A rumble speed on the page: `50`.
pub fn speed_text(s: u8) -> String<4> {
    let mut t = String::new();
    let _ = write!(t, "{s}");
    t
}

/// The Rumble page from the active profile.
pub fn rumble_page(profile: &Profile) -> MenuPage {
    let from = profile.rumble;
    MenuPage::Rumble {
        row: RumbleRow::Effect,
        from,
        effect: effect_index(from),
        colour: colour_index(from),
        speed: profile.rumble_speed,
    }
}

impl Layer {
    /// A key on the Rumble page: Up/Down the rows, Left/Right the value,
    /// confirm keeps (one profile edit).
    pub(super) fn on_rumble(&mut self, page: MenuPage, d: Option<super::Dir>, ok: bool, cfg: &mut Config) -> Outcome {
        use super::Dir;
        let MenuPage::Rumble { row, from, effect, colour, speed } = page else { return Outcome::default() };
        let forward = matches!(d, Some(Dir::Down | Dir::Right));
        let coloured = rumble_at(from, effect, colour).plays().uses_colour();
        let m: &mut Menu = &mut self.menu;
        match d {
            Some(Dir::Up | Dir::Down) => {
                m.page = MenuPage::Rumble { row: row.step(forward, coloured), from, effect, colour, speed };
            }
            Some(Dir::Left | Dir::Right) => {
                let (mut effect, mut colour, mut speed) = (effect, colour, speed);
                match row {
                    RumbleRow::Effect => effect = step(effect, effect_picks(from).len(), forward),
                    RumbleRow::Colour => colour = step(colour, colour_picks(from).len(), forward),
                    RumbleRow::Speed => speed = step_speed(speed, forward),
                }
                m.page = MenuPage::Rumble { row, from, effect, colour, speed };
            }
            None if ok => {
                m.back_to_list();
                let rumble = rumble_at(from, effect, colour);
                let p = &cfg.profile;
                if (p.rumble, p.rumble_speed) == (rumble, speed) {
                    return Outcome::default();
                }
                // One edit: two in a row leave a wrong "unsaved" mark.
                cfg.edit_profile(|p| {
                    p.rumble = rumble;
                    p.rumble_speed = speed;
                });
                return Outcome { changed: true, ..Outcome::default() };
            }
            None => {}
        }
        Outcome::default()
    }

    /// The rumble and speed the lights show now, as if a rumble were on:
    /// the Rumble page's preview (owner, 2026-10-29), while the page or
    /// its value list is open.
    pub fn preview_rumble(&self) -> Option<RumblePreview> {
        match (self.page, self.menu.page) {
            (Some(Page::Menu), MenuPage::Rumble { from, effect, colour, speed, .. }) => {
                Some(RumblePreview { rumble: rumble_at(from, effect, colour), speed })
            }
            _ => None,
        }
    }
}
