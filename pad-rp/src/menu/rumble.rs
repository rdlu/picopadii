//! The menu's Rumble page (owner, 2026-10-29; configuration §7.4): the
//! active profile's `rumble_leds` and `rumble_speed`, next to the LEDs
//! page (L1/R1 go from one to the other).
//!
//! Three rows ([`RumbleRow`]), in the LEDs page's style:
//!
//! - **Style** `◀ Blink off ▶`: what the lights do under rumble. Left
//!   and Right step it, A (B1) opens its value list. The list
//!   ([`rumble_styles`]): Off, Dim, Colour, Blink off, Blink dim, Blink
//!   colour, a blink to each colour set (`Blink Lavender`), and the
//!   three fast effects (`Fast Ripple`).
//! - **Blink by** `◀ Both ▶`: what the rumble strength changes in a
//!   blink: the rate, the depth or both (`BlinkBy`). Only the blink
//!   styles use it; for another style the row shows `-` and Up/Down
//!   skip it.
//! - **Speed** `50` over ten cells: the rumble speed, 0–100, in steps of
//!   [`RUMBLE_SPEED_STEP`] (a value from the PC goes to the next step).
//!
//! The colour of `Colour` and `Blink colour` is an RGB value that the
//! menu cannot pick well: the page keeps the profile's colour, or the
//! default teal when the profile has none (`DEFAULT_RUMBLE_COLOUR`).
//! padctl and gamepadii set another colour.
//!
//! Start keeps all three in the active profile with one edit (the
//! unsaved mark is right); a back key drops them. While the page is
//! open the lights show the chosen style and speed as if a rumble of
//! [`crate::lights_input::RUMBLE_PREVIEW_LEVEL`] were on
//! ([`Layer::preview_rumble`]).
//!
//! Only XInput has rumble; in another mode the page still edits the
//! profile, and its bottom line says "XInput only".

use super::{Menu, MenuPage, around, index_of, step};
use crate::config::Config;
use crate::layer::{Layer, Outcome, Page};
use crate::lights_input::RumblePreview;
use core::fmt::Write as _;
use heapless::{String, Vec};
use pad_config::{BlinkBy, ColourSet, DEFAULT_RUMBLE_COLOUR, LedEffect, MAX_RUMBLE_SPEED, Profile, Rgb, RumbleLeds};

/// The rows of the Rumble entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RumbleRow {
    Style,
    /// The blink's `BlinkBy`: only for a blink style.
    Blink,
    Speed,
}

impl RumbleRow {
    /// The row's index on the page, from the top.
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The next row up or down, around; the Blink row only when the
    /// style blinks.
    pub const fn step(self, forward: bool, blinks: bool) -> Self {
        let next = match (self, forward) {
            (RumbleRow::Style, true) | (RumbleRow::Speed, false) => RumbleRow::Blink,
            (RumbleRow::Blink, true) | (RumbleRow::Style, false) => RumbleRow::Speed,
            (RumbleRow::Speed, true) | (RumbleRow::Blink, false) => RumbleRow::Style,
        };
        match next {
            RumbleRow::Blink if !blinks => next.step(forward, blinks),
            RumbleRow::Style | RumbleRow::Blink | RumbleRow::Speed => next,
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

/// The fast effects (the others are refused in `rumble_leds`).
pub const FAST_EFFECTS: [LedEffect; 3] = [LedEffect::Rainbow, LedEffect::Chase, LedEffect::Ripple];

/// The number of styles on the list: six, a blink to each colour set,
/// and the fast effects.
pub const RUMBLE_STYLES: usize = 6 + ColourSet::ALL.len() + FAST_EFFECTS.len();

/// The styles the page offers, in the list's order; the blinks with
/// `BlinkBy::Both` (the Blink row sets it, [`with_blink_by`]), the
/// colours with `rgb`.
pub fn rumble_styles(rgb: Rgb) -> Vec<RumbleLeds, RUMBLE_STYLES> {
    let both = BlinkBy::Both;
    let mut v: Vec<RumbleLeds, RUMBLE_STYLES> = Vec::new();
    for r in [
        RumbleLeds::Off,
        RumbleLeds::Dim,
        RumbleLeds::Colour(rgb),
        RumbleLeds::BlinkOff(both),
        RumbleLeds::BlinkDim(both),
        RumbleLeds::BlinkColour(both, rgb),
    ] {
        let _ = v.push(r);
    }
    for s in ColourSet::ALL {
        let _ = v.push(RumbleLeds::BlinkSet(both, s));
    }
    for e in FAST_EFFECTS {
        let _ = v.push(RumbleLeds::Fast(e));
    }
    v
}

/// `r` with `by` in place of its `BlinkBy`; the same for a style that
/// does not blink.
pub const fn with_blink_by(r: RumbleLeds, by: BlinkBy) -> RumbleLeds {
    match r {
        RumbleLeds::BlinkOff(_) => RumbleLeds::BlinkOff(by),
        RumbleLeds::BlinkDim(_) => RumbleLeds::BlinkDim(by),
        RumbleLeds::BlinkColour(_, c) => RumbleLeds::BlinkColour(by, c),
        RumbleLeds::BlinkSet(_, s) => RumbleLeds::BlinkSet(by, s),
        RumbleLeds::Off | RumbleLeds::Dim | RumbleLeds::Colour(_) | RumbleLeds::Fast(_) => r,
    }
}

/// The colour of `Colour` and `Blink colour` on the page: the profile's,
/// else the default teal.
pub const fn rumble_rgb(r: RumbleLeds) -> Rgb {
    match r {
        RumbleLeds::Colour(c) | RumbleLeds::BlinkColour(_, c) => c,
        RumbleLeds::Off
        | RumbleLeds::Dim
        | RumbleLeds::BlinkOff(_)
        | RumbleLeds::BlinkDim(_)
        | RumbleLeds::BlinkSet(..)
        | RumbleLeds::Fast(_) => DEFAULT_RUMBLE_COLOUR,
    }
}

/// The style's index in the list of `from` ([`rumble_styles`]).
pub fn style_index(from: RumbleLeds) -> u8 {
    let list = rumble_styles(rumble_rgb(from));
    index_of(&list, &with_blink_by(from, BlinkBy::Both))
}

/// The style at `style` on the list of `from`, with `by`.
pub fn rumble_at(from: RumbleLeds, style: u8, by: BlinkBy) -> RumbleLeds {
    let list = rumble_styles(rumble_rgb(from));
    with_blink_by(list.get(usize::from(style)).copied().unwrap_or(from), by)
}

/// The name of a style on the page and in its list: `Blink off`,
/// `Blink Lavender`, `Fast Ripple`.
pub fn style_name(r: RumbleLeds) -> String<20> {
    let mut t = String::new();
    let _ = match r {
        RumbleLeds::BlinkSet(_, s) => write!(t, "Blink {}", s.name()),
        RumbleLeds::Fast(e) => write!(t, "Fast {}", e.name()),
        RumbleLeds::Off
        | RumbleLeds::Dim
        | RumbleLeds::Colour(_)
        | RumbleLeds::BlinkOff(_)
        | RumbleLeds::BlinkDim(_)
        | RumbleLeds::BlinkColour(..) => t.write_str(r.name()),
    };
    t
}

/// The names in the Style row's value list.
pub fn style_names(from: RumbleLeds) -> Vec<String<20>, RUMBLE_STYLES> {
    rumble_styles(rumble_rgb(from)).iter().map(|r| style_name(*r)).collect()
}

/// The Blink by row's values, in the order Left/Right cycle them.
pub const BLINK_BYS: [BlinkBy; 3] = BlinkBy::ALL;

/// The Blink by row's value: `Both`, `Rate`, `Depth`; `-` for a style
/// that does not blink.
pub const fn blink_by_text(r: RumbleLeds, by: BlinkBy) -> &'static str {
    match r.blink() {
        Some(_) => by.name(),
        None => NO_BLINK,
    }
}

/// The Blink by row's value for a style that does not blink.
pub const NO_BLINK: &str = "-";

/// Every text of the Blink by row, for the page's font.
pub const BLINK_BY_TEXTS: [&str; 4] = ["Both", "Rate", "Depth", NO_BLINK];

/// A rumble speed on the page: `50`.
pub fn speed_text(s: u8) -> String<4> {
    let mut t = String::new();
    let _ = write!(t, "{s}");
    t
}

/// The Rumble page from the active profile.
pub fn rumble_page(profile: &Profile) -> MenuPage {
    let from = profile.rumble_leds;
    MenuPage::Rumble {
        row: RumbleRow::Style,
        from,
        style: style_index(from),
        by: from.blink().unwrap_or_default(),
        speed: profile.rumble_speed,
    }
}

impl Layer {
    /// A key on the Rumble page: Up/Down the rows, Left/Right the value,
    /// confirm keeps (one profile edit).
    pub(super) fn on_rumble(&mut self, page: MenuPage, d: Option<super::Dir>, ok: bool, cfg: &mut Config) -> Outcome {
        use super::Dir;
        let MenuPage::Rumble { row, from, style, by, speed } = page else { return Outcome::default() };
        let forward = matches!(d, Some(Dir::Down | Dir::Right));
        let blinks = rumble_at(from, style, by).blink().is_some();
        let m: &mut Menu = &mut self.menu;
        match d {
            Some(Dir::Up | Dir::Down) => {
                m.page = MenuPage::Rumble { row: row.step(forward, blinks), from, style, by, speed };
            }
            Some(Dir::Left | Dir::Right) => {
                let (mut style, mut by, mut speed) = (style, by, speed);
                match row {
                    RumbleRow::Style => style = step(style, RUMBLE_STYLES, forward),
                    RumbleRow::Blink => by = around(&BLINK_BYS, by, forward),
                    RumbleRow::Speed => speed = step_speed(speed, forward),
                }
                m.page = MenuPage::Rumble { row, from, style, by, speed };
            }
            None if ok => {
                m.back_to_list();
                let leds = rumble_at(from, style, by);
                let p = &cfg.profile;
                if (p.rumble_leds, p.rumble_speed) == (leds, speed) {
                    return Outcome::default();
                }
                // One edit: two in a row leave a wrong "unsaved" mark.
                cfg.edit_profile(|p| {
                    p.rumble_leds = leds;
                    p.rumble_speed = speed;
                });
                return Outcome { changed: true, ..Outcome::default() };
            }
            None => {}
        }
        Outcome::default()
    }

    /// The rumble style and speed the lights show now, as if a rumble
    /// were on: the Rumble page's preview (owner, 2026-10-29), while the
    /// page or its value list is open.
    pub fn preview_rumble(&self) -> Option<RumblePreview> {
        match (self.page, self.menu.page) {
            (Some(Page::Menu), MenuPage::Rumble { from, style, by, speed, .. }) => {
                Some(RumblePreview { leds: rumble_at(from, style, by), speed })
            }
            _ => None,
        }
    }
}
