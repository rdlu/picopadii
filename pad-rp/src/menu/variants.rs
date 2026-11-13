//! The menu's Variant page (2026-11-11, configuration §7.1.2): the
//! running profile's variants by name, in the list's order, in a list
//! that scrolls with the navigation of the main menu. It is the main way
//! to pick from a full cast. The variant layer's Up key
//! ([`crate::layer::LIST_KEY`]) and the menu's Variants entry open it.
//!
//! - Up/Down move (around the ends, with the auto-repeat), L2/R2 a page.
//! - Confirm (Start or A) picks the variant under the cursor: RAM only,
//!   as `SelectVariant` (a go key: the layer closes, unless "keep
//!   open").
//! - [`FAVOURITE_KEY`] (Y, B4) adds the variant to the profile's
//!   favourites or takes it out (a profile setting: unsaved until a
//!   save). Not while the game slot runs: its favourites are the host's.
//! - A back key goes back to the variant layer when its Up key opened
//!   the page, else to the list (2026-11-11).
//!
//! The page opens with the cursor on the active variant. The screen
//! shows the names: core 1 reads them from the variants area
//! (`config_service`).

use super::{Dir, MenuPage, dir, goes_back, page, page_key, scroll, step};
use crate::board::keys;
use crate::config::Config;
use crate::layer::{Layer, Message, Outcome, VariantKeys};
use padii_boards::KeyId;

/// The key that adds the variant under the cursor to the favourites or
/// takes it out: Y (B4), as ES-DE's favourite key.
pub const FAVOURITE_KEY: KeyId = keys::B4;

/// The Variant page as it opens: the cursor on the active variant (the
/// first one when none is active).
pub fn variant_page(v: &VariantKeys) -> MenuPage {
    let list = v.list();
    let at = v.active.and_then(|a| list.iter().position(|id| *id == a)).unwrap_or(0);
    // At most 128: the list's limit.
    let at = u8::try_from(at).unwrap_or(0);
    MenuPage::Variants { at, top: scroll(0, at, list.len()) }
}

impl Layer {
    /// A key on the Variant page at `at` (the first line shown: `top`).
    pub(crate) fn on_variants(&mut self, key: KeyId, at: u8, top: u8, cfg: &mut Config) -> Outcome {
        let n = self.variants.list().len();
        let d = dir(key);
        let forward = matches!(d, Some(Dir::Down));
        if goes_back(key) {
            self.page_back();
            return Outcome::default();
        }
        if n == 0 {
            return Outcome::default();
        }
        if matches!(d, Some(Dir::Up | Dir::Down)) {
            let at = step(at, n, forward);
            self.menu.page = MenuPage::Variants { at, top: scroll(top, at, n) };
            return Outcome::default();
        }
        if let Some(forward) = page_key(key) {
            let (at, top) = page(at, top, n, forward);
            self.menu.page = MenuPage::Variants { at, top };
            return Outcome::default();
        }
        let Some(&id) = self.variants.list().get(usize::from(at)) else { return Outcome::default() };
        if super::confirms(key) {
            return self.pick_variant(id, cfg);
        }
        if key == FAVOURITE_KEY && !self.variants.game {
            let mut on = None;
            cfg.edit_profile(|p| on = p.toggle_favourite(id));
            if on.is_some() {
                self.variants.favourites = core::array::from_fn(|i| cfg.profile.favourites.get(i).copied());
            }
            return Outcome { changed: on.is_some(), message: Some(Message::Favourite(on)), ..Outcome::default() };
        }
        Outcome::default()
    }
}
