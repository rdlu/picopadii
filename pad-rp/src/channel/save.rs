//! The overlay and its end (split from `mod.rs`, 2026-11-10; design
//! §8.7, §8.10): a write into the overlay, `Save` and `Revert`.

use super::*;

impl Service {
    /// Writes a section into the overlay (`None`: removed). The bytes go
    /// into the overlay's entry in place: a `Change` (1 KB) by value cost
    /// 4 KB of core 1's stack (design §10.9.1).
    pub(super) fn change(&mut self, id: SectionId, bytes: Option<&[u8]>) -> Result<(), Error> {
        if bytes.is_some_and(|b| b.len() > MAX_SECTION_LEN) {
            return Err(Error::with_text(Code::BadLength));
        }
        let c = match self.overlay.iter().position(|c| c.id == id) {
            Some(i) => &mut self.overlay[i],
            None => {
                self.overlay
                    .push(Change { id, bytes: None })
                    .map_err(|_| err_text(Code::StagingFull, "too many unsaved sections: save first"))?;
                let last = self.overlay.len() - 1;
                &mut self.overlay[last]
            }
        };
        match bytes {
            Some(b) => {
                let v = c.bytes.get_or_insert_with(Vec::new);
                v.clear();
                // At most MAX_SECTION_LEN: checked above.
                let _ = v.extend_from_slice(b);
            }
            None => c.bytes = None,
        }
        Ok(())
    }

    /// A save would write over a newer firmware's record. Not inlined:
    /// its encode buffer stays out of the async callers' frames on core
    /// 1's stack (2026-11-11, the stack-frames check).
    #[inline(never)]
    fn over_newer(&self, cfg: &Config, env: &Env) -> bool {
        cfg.unsaved_parts().any(|p| cfg.encode(env.model, p, &mut [0; MAX_SECTION_LEN], false).is_err())
            || self.overlay.iter().any(|c| match c.id {
                SectionId::Profile(s) | SectionId::ProfileMeta(s) => self.profiles[s as usize].newer,
                SectionId::LedPreset(s) => self.presets[s as usize].newer,
                _ => false,
            })
    }

    /// Writes the RAM config: the [`Config`]'s unsaved parts and the
    /// overlay. Over a newer firmware's record, `302` with a token,
    /// unless `force` is that token; then nothing is written.
    pub async fn save<S: Storage>(
        &mut self,
        cfg: &mut Config,
        env: &Env,
        storage: &mut S,
        force: Option<u32>,
    ) -> Result<(), Error> {
        let forced = force.is_some() && force == self.tokens.newer;
        if self.over_newer(cfg, env) && !forced {
            let t = self.token();
            self.tokens.newer = Some(t);
            return Err(with_token(Code::NewerConfig, t));
        }
        self.tokens.newer = None;
        let mut buf = [0u8; MAX_SECTION_LEN];
        let parts: Vec<Part, 3> = cfg.unsaved_parts().collect();
        for part in parts {
            let (key, n, generation) =
                cfg.encode(env.model, part, &mut buf, true).map_err(|_| Error::with_text(Code::Invalid))?;
            storage.save(key, &buf[..n]).await.map_err(|e| Error::with_text(storage_code(e)))?;
            cfg.saved(part, generation);
        }
        while let Some(c) = self.overlay.first() {
            let Some(key) = config::key(c.id) else {
                self.overlay.remove(0);
                continue;
            };
            let r = match &c.bytes {
                Some(b) => storage.save(key, b).await,
                None => storage.remove(key).await,
            };
            r.map_err(|e| Error::with_text(storage_code(e)))?;
            let (id, removed) = (c.id, c.bytes.is_none());
            self.overlay.remove(0);
            match id {
                SectionId::Profile(s) | SectionId::ProfileMeta(s) => self.refresh_profile(storage, env, s).await,
                SectionId::LedPreset(s) => self.refresh_preset(storage, s, &mut buf).await,
                _ => {}
            }
            // A cleared slot's images go with it (2026-11-06).
            if let (SectionId::Profile(s), true) = (id, removed) {
                self.clear_images(storage, s).await?;
            }
        }
        let slot = cfg.slot as usize;
        self.profiles[slot].newer = false;
        Ok(())
    }

    /// The save of the system layer's save key (`force` false) and of
    /// `config_service::request_save`: the same writes; a forced one
    /// writes over a newer firmware's record with no token.
    pub async fn save_local<S: Storage>(
        &mut self,
        cfg: &mut Config,
        env: &Env,
        storage: &mut S,
        force: bool,
    ) -> Result<(), Error> {
        let token = if force {
            let t = self.token();
            self.tokens.newer = Some(t);
            Some(t)
        } else {
            None
        };
        let r = self.save(cfg, env, storage, token).await;
        self.storage_use = storage.usage();
        r
    }

    /// Drops every RAM change: the overlay, a transaction, the game slot;
    /// the globals and the active profile from the flash again.
    ///
    /// The index is refreshed only where it can differ from the flash
    /// (round 16b): the active slot, and the slots and presets that the
    /// overlay wrote. Every other change to the index goes through the
    /// overlay or a switch (which refreshes the slot it leaves). Before,
    /// `Revert` rebuilt the whole index as the boot does: 67 reads on core
    /// 0, most of them of keys the store does not have (a scan of the
    /// whole map each): on the S16's store, longer than padctl's 10 s
    /// wait for the reply. Now 3 reads, plus 2 per profile slot and 1 per
    /// preset that the overlay held.
    /// The sync part of [`Self::revert`]: the active slot's content
    /// resolves, and the globals and the slot go live as the flash has
    /// them. Not inlined: the resolved profile stays out of the frame of
    /// `run` on core 1's stack (2026-11-11, the stack-frames check).
    #[inline(never)]
    fn revert_to(
        &mut self,
        cfg: &mut Config,
        env: &Env,
        global: Loaded<padii_config::Global>,
        meta: Loaded<ProfileMeta>,
        fetched: config::Fetched<'_>,
    ) {
        let slot = cfg.slot;
        let has_content = matches!(fetched, Ok(Some(_)));
        let profile = config::profile_from(fetched, slot, env.model);
        self.profiles[slot as usize] = Self::slot_info(slot, &meta, &profile, has_content);
        cfg.revert(global, meta, profile);
    }

    pub async fn revert<S: Storage>(&mut self, cfg: &mut Config, env: &Env, storage: &mut S) {
        let (mut slots, mut presets, mut macros) = (0u32, 0u32, 0u32);
        for c in &self.overlay {
            match c.id {
                SectionId::Profile(s) | SectionId::ProfileMeta(s) => slots |= 1 << s,
                SectionId::LedPreset(s) => presets |= 1 << s,
                SectionId::Macros(s) => macros |= 1 << s,
                _ => {}
            }
        }
        self.overlay.clear();
        self.txn = None;
        self.game = None;
        self.drop_variant_pick();
        self.game_images.clear();
        self.game_macros.clear();
        self.one_boot = None;
        let mut buf = [0u8; MAX_SECTION_LEN];
        let global = config::global_from(self.fetched(storage, SectionId::Global, &mut buf).await, env.model);
        let slot = cfg.slot;
        let meta = config::meta_from(self.fetched(storage, SectionId::ProfileMeta(slot), &mut buf).await, slot);
        let fetched = self.fetched(storage, SectionId::Profile(slot), &mut buf).await;
        self.revert_to(cfg, env, global, meta, fetched);
        slots &= !(1 << slot);
        for s in (0..MAX_PROFILES as u8).filter(|s| (slots & (1 << s)) != 0) {
            self.refresh_profile(storage, env, s).await;
            // A slot that only the overlay held: its images were written
            // at an Apply and go now (2026-11-06). A failed erase leaves
            // them; the next profile there shows them.
            if !self.profiles[s as usize].present {
                let _ = self.clear_images(storage, s).await;
            }
        }
        for s in (0..MAX_LED_PRESETS as u8).filter(|s| (presets & (1 << s)) != 0) {
            self.refresh_preset(storage, s, &mut buf).await;
        }
        for s in (0..MAX_PROFILES as u8).filter(|s| (macros & (1 << s)) != 0) {
            self.refresh_macros(storage, s).await;
        }
        self.storage_use = storage.usage();
    }
}
