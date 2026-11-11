//! The slots (split from `mod.rs`, 2026-11-06): `SetProfileMeta`,
//! `SetProfile`, a switch from the channel or the pad's own keys, and
//! the game slot's clear.

use super::*;

impl Service {
    /// `SetProfileMeta`: a RAM edit or an overlay write, no flash read.
    /// Not inlined: its encode buffer stays out of the frame of `run` on
    /// core 1's stack (2026-11-11, the stack-frames check).
    #[inline(never)]
    pub(super) fn set_meta(&mut self, cfg: &mut Config, m: SetProfileMeta) -> Result<(), Error> {
        slot_ok(m.slot, MAX_PROFILES)?;
        let mut rec = ProfileMetaRecord { schema: Some(SCHEMA_VERSION), name: m.name, enabled: m.enabled };
        // A name that came in too long is refused, never cut.
        let resolved = rec.resolve(m.slot).map_err(|e| Error::from_config(&e))?;
        if m.slot == cfg.slot {
            cfg.edit_meta(|x| {
                if rec.name.is_some() {
                    x.name = resolved.name.clone();
                }
                if let Some(e) = rec.enabled {
                    x.enabled = e;
                }
            });
            return Ok(());
        }
        let i = &self.profiles[m.slot as usize];
        if rec.name.is_none() {
            rec.name = Some(WireText::Ok(i.name.clone()));
        }
        if rec.enabled.is_none() {
            rec.enabled = Some(i.enabled);
        }
        let mut buf = [0u8; MAX_SECTION_LEN];
        let n = self.encode(&rec, &mut buf)?;
        self.change(SectionId::ProfileMeta(m.slot), Some(&buf[..n]))?;
        let i = &mut self.profiles[m.slot as usize];
        if let Some(WireText::Ok(name)) = rec.name {
            i.name = name;
        }
        i.enabled = rec.enabled.unwrap_or(true);
        cfg.touch();
        Ok(())
    }

    pub(super) async fn set_profile<S: Storage>(
        &mut self,
        cfg: &mut Config,
        env: &Env,
        storage: &mut S,
        s: SetProfile,
        h: &mut Handled,
    ) -> Result<(), Error> {
        slot_ok(s.slot, MAX_PROFILES)?;
        if !self.present(cfg, s.slot) {
            return Err(err_text(Code::BadSlot, "empty slot"));
        }
        let confirmed = s.confirm.is_some() && s.confirm == self.tokens.unsaved;
        if s.slot != cfg.slot && cfg.switch_loses_changes() && !confirmed {
            let t = self.token();
            self.tokens.unsaved = Some(t);
            return Err(with_token(Code::UnsavedChanges, t));
        }
        self.tokens.unsaved = None;
        if s.slot != cfg.slot || self.game.is_some() {
            self.switch(cfg, env, storage, s.slot).await;
            h.runtime = true;
        }
        if s.persist {
            cfg.edit_global(|g| g.default_profile = s.slot);
        }
        Ok(())
    }

    /// Makes `slot` the active profile, as the flash has it, with its
    /// overlay laid over it as RAM edits (unsaved while they differ from
    /// the flash); clears the game slot. The unsaved changes of the
    /// profile that was active are dropped (the caller asked).
    pub async fn switch<S: Storage>(&mut self, cfg: &mut Config, env: &Env, storage: &mut S, slot: u8) {
        let old = cfg.slot;
        let mut buf = [0u8; MAX_SECTION_LEN];
        let meta = config::meta_from(flash_fetched(storage, SectionId::ProfileMeta(slot), &mut buf).await, slot);
        let profile = flash_fetched(storage, SectionId::Profile(slot), &mut buf).await;
        self.switch_to(cfg, env, slot, meta, profile);
        // The slot left keeps its index entry from the flash (its unsaved
        // changes are gone).
        self.refresh_profile(storage, env, old).await;
    }

    /// The sync part of [`Self::switch`]: the slot's content resolves and
    /// goes live, with its overlay. Not inlined: the resolved profile
    /// stays out of the async callers' frames on core 1's stack
    /// (2026-11-11, the stack-frames check).
    #[inline(never)]
    fn switch_to(
        &mut self,
        cfg: &mut Config,
        env: &Env,
        slot: u8,
        meta: Loaded<ProfileMeta>,
        fetched: config::Fetched<'_>,
    ) {
        let profile = config::profile_from(fetched, slot, env.model);
        cfg.switch(slot, meta, profile);
        if let Some(i) = self.overlay.iter().position(|c| c.id == SectionId::ProfileMeta(slot)) {
            let c = self.overlay.remove(i);
            let m = config::meta_from(Ok(c.bytes.as_deref()), slot).value;
            cfg.edit_meta(|x| *x = m);
        }
        if let Some(i) = self.overlay.iter().position(|c| c.id == SectionId::Profile(slot)) {
            let c = self.overlay.remove(i);
            let p = config::profile_from(Ok(c.bytes.as_deref()), slot, env.model).value;
            cfg.edit_profile(|x| *x = p);
        }
        self.game = None;
        self.game_images.clear();
        self.game_macros.clear();
        self.drop_variant_pick();
    }

    /// A system layer or shift-layer change took control: the game slot
    /// stops.
    pub fn clear_game(&mut self) -> bool {
        self.game_images.clear();
        self.game_macros.clear();
        let cleared = self.game.take().is_some();
        if cleared {
            self.drop_variant_pick();
        }
        cleared
    }
}
