//! The menu's value lists (owner, 2026-10-28; configuration §7.4,
//! screen §6.8.3): on a row whose value comes from a long list, A (B1)
//! opens a full-screen vertical list of the values.
//!
//! **A pick keeps** (owner, 2026-10-29): A or Start in the list keeps the
//! picked value at once, with one edit ([`keep_pick`]). The global
//! settings (the LEDs' effect and colours, the theme) change with one
//! `edit_global`, the rumble style with one `edit_profile` on the active
//! profile. The value is unsaved until a save. A back key on the page
//! after that does not drop it. A pick of the value that the setting
//! has already makes no edit.
//!
//! **Only the picked row** is kept. The page's other rows keep their
//! Left/Right changes as a preview: Start on the page keeps them, a back
//! key drops them. So a pick never keeps a value that the owner did not
//! look at in the list. The rumble style keeps the profile's `BlinkBy`
//! (the Blink by row), not the page's: a style that does not blink in
//! the profile gives `Both`.
//!
//! A back key in the list (Back, B, L3, R3) closes it with the value
//! from before and changes nothing. L1/R1 do that, then go to the next
//! group.

use super::{
    Dir, LedRow, MenuPage, RUMBLE_STYLES, RumbleRow, THEME_LIST_VISIBLE, ThemeRow, VISIBLE, colour_choices, confirms,
    dir, effect_choices, goes_back, group_key, page_in, page_key, rumble_at, scroll_in, step, theme_at,
};
use crate::config::Config;
use crate::layer::{Ctx, Layer, Outcome};
use heapless::String;
use pad_boards::KeyId;

/// The values that a row's value list shows ([`MenuPage::pick_list`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ListOf {
    /// [`effect_choices`] of the LEDs page's `effect_from`.
    Effects,
    /// [`colour_choices`] of the LEDs page's `colours_from`.
    Colours,
    /// The build's themes (`Ctx::themes`).
    Themes,
    /// [`rumble_styles`] of the Rumble page's `from`.
    RumbleStyles,
}

impl ListOf {
    /// The lines that show at once: the scroll window and an L2/R2 page.
    pub const fn visible(self) -> u8 {
        match self {
            ListOf::Effects | ListOf::Colours | ListOf::RumbleStyles => VISIBLE,
            ListOf::Themes => THEME_LIST_VISIBLE,
        }
    }
}

/// An open value list (owner, 2026-10-28): the cursor is the row's value
/// on the page, so the preview follows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pick {
    /// The first line shown.
    pub top: u8,
    /// The row's value when the list opened: checked, and back to it at
    /// a back key.
    pub before: u8,
}

impl MenuPage {
    /// The value list of the selected row, if it has one: what it lists,
    /// the row's value (an index in the list) and the list's length.
    /// `themes`: the number of the build's themes.
    pub fn pick_list(self, themes: usize) -> Option<(ListOf, u8, usize)> {
        match self {
            MenuPage::Leds { row, effect_from, effect, colours_from, colours, .. } => match row {
                LedRow::Effect => Some((ListOf::Effects, effect, effect_choices(effect_from).len())),
                LedRow::Colours => Some((ListOf::Colours, colours, colour_choices(colours_from).len())),
                LedRow::Brightness => None,
            },
            MenuPage::Theme { row, at, .. } => match row {
                ThemeRow::Theme => Some((ListOf::Themes, at, themes)),
                ThemeRow::Bar | ThemeRow::Sidebar => None,
            },
            MenuPage::Rumble { row, style, .. } => match row {
                RumbleRow::Style => Some((ListOf::RumbleStyles, style, RUMBLE_STYLES)),
                RumbleRow::Blink | RumbleRow::Speed => None,
            },
            MenuPage::List
            | MenuPage::Profiles { .. }
            | MenuPage::InputMode { .. }
            | MenuPage::Socd { .. }
            | MenuPage::Dpad { .. }
            | MenuPage::Turbo { .. }
            | MenuPage::Zen { .. }
            | MenuPage::DefaultMode { .. }
            | MenuPage::Bootsel { .. } => None,
        }
    }

    /// The page with `v` as the selected row's value (the row of
    /// [`MenuPage::pick_list`]); the same page for a row with no list.
    pub(super) const fn with_pick(self, v: u8) -> Self {
        match self {
            MenuPage::Leds { row: LedRow::Effect, effect_from, colours_from, colours, brightness, .. } => {
                MenuPage::Leds { row: LedRow::Effect, effect_from, effect: v, colours_from, colours, brightness }
            }
            MenuPage::Leds { row: LedRow::Colours, effect_from, effect, colours_from, brightness, .. } => {
                MenuPage::Leds { row: LedRow::Colours, effect_from, effect, colours_from, colours: v, brightness }
            }
            MenuPage::Theme { row: ThemeRow::Theme, bar, sidebar, .. } => {
                MenuPage::Theme { row: ThemeRow::Theme, at: v, bar, sidebar }
            }
            MenuPage::Rumble { row: RumbleRow::Style, from, by, speed, .. } => {
                MenuPage::Rumble { row: RumbleRow::Style, from, style: v, by, speed }
            }
            page => page,
        }
    }
}

impl Layer {
    /// A key in an open value list (`p`): Up/Down move, L2/R2 go a page,
    /// A or Start picks and keeps the value ([`keep_pick`]; back to the
    /// row), a back key goes back to the
    /// row with the value from before, L1/R1 do that and then go to the
    /// next group.
    pub(super) fn on_pick(&mut self, key: KeyId, p: Pick, cfg: &mut Config, ctx: &Ctx) -> Outcome {
        let m = &mut self.menu;
        let Some((of, at, n)) = m.page.pick_list(ctx.themes.len()) else {
            m.pick = None;
            return Outcome::default();
        };
        let visible = of.visible();
        if goes_back(key) {
            m.page = m.page.with_pick(p.before);
            m.pick = None;
        } else if confirms(key) {
            m.pick = None;
            if keep_pick(m.page, cfg, ctx) {
                return Outcome { changed: true, ..Outcome::default() };
            }
        } else if let Some(forward) = group_key(key) {
            m.page = m.page.with_pick(p.before);
            m.pick = None;
            self.go_to_group(forward, cfg, ctx);
        } else if let Some(forward) = page_key(key) {
            let (at, top) = page_in(at, p.top, n, forward, visible);
            m.page = m.page.with_pick(at);
            m.pick = Some(Pick { top, ..p });
        } else {
            match dir(key) {
                Some(d @ (Dir::Up | Dir::Down)) => {
                    let at = step(at, n, d == Dir::Down);
                    m.page = m.page.with_pick(at);
                    m.pick = Some(Pick { top: scroll_in(p.top, at, n, visible), ..p });
                }
                Some(Dir::Left | Dir::Right) | None => {}
            }
        }
        Outcome::default()
    }
}

/// Keeps the value of `page`'s selected row (a pick in its value list)
/// with one edit. Only that row: the page's other rows stay a preview.
/// `false`: the setting has that value already, so no edit.
pub fn keep_pick(page: MenuPage, cfg: &mut Config, ctx: &Ctx) -> bool {
    match page {
        MenuPage::Leds { row, effect_from, effect, colours_from, colours, .. } => match row {
            LedRow::Effect => {
                let v = effect_choices(effect_from).get(usize::from(effect)).copied().unwrap_or(effect_from);
                if cfg.global.led_effect == v {
                    return false;
                }
                cfg.edit_global(|g| g.led_effect = v);
            }
            LedRow::Colours => {
                let v = colour_choices(colours_from).get(usize::from(colours)).copied().unwrap_or(colours_from);
                if cfg.global.led_colours == v {
                    return false;
                }
                cfg.edit_global(|g| g.led_colours = v);
            }
            LedRow::Brightness => return false,
        },
        MenuPage::Theme { row, at, .. } => match row {
            ThemeRow::Theme => {
                // The configured theme (or, for one this build does not
                // have, the default theme that shows in its place) stays.
                let Some(id) = ctx.themes.get(usize::from(at)).filter(|_| theme_at(cfg, ctx) != at) else {
                    return false;
                };
                let theme = String::try_from(*id).unwrap_or_default();
                cfg.edit_global(|g| g.theme = theme);
            }
            ThemeRow::Bar | ThemeRow::Sidebar => return false,
        },
        MenuPage::Rumble { row, from, style, .. } => match row {
            RumbleRow::Style => {
                // The profile's blink, not the page's: only the picked row.
                let by = cfg.profile.rumble_leds.blink().unwrap_or_default();
                let v = rumble_at(from, style, by);
                if cfg.profile.rumble_leds == v {
                    return false;
                }
                cfg.edit_profile(|p| p.rumble_leds = v);
            }
            RumbleRow::Blink | RumbleRow::Speed => return false,
        },
        MenuPage::List
        | MenuPage::Profiles { .. }
        | MenuPage::InputMode { .. }
        | MenuPage::Socd { .. }
        | MenuPage::Dpad { .. }
        | MenuPage::Turbo { .. }
        | MenuPage::Zen { .. }
        | MenuPage::DefaultMode { .. }
        | MenuPage::Bootsel { .. } => return false,
    }
    true
}
