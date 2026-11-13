//! The index of the profile and LED preset slots (split from `mod.rs`,
//! 2026-11-10; design §8.10): built at boot, read through the overlay,
//! and refreshed by each change. The profile cycle and the check that no
//! profile names a preset slot are here too.

use super::*;

impl Service {
    /// Builds the index from the store (core 1 at boot: 48 reads on core
    /// 0, one at a time: the meta and the content of each profile slot,
    /// each LED preset).
    ///
    /// A key that the store does not have costs a scan of the whole map
    /// (padii-store's cache only knows where the stored keys are), and on
    /// core 0 each read of the scan waits for an input pass (`storage.rs`):
    /// on a well-used store, a few hundred ms per empty slot (round 16b).
    /// Only the boot builds the whole index; every change refreshes the
    /// slots it touched.
    pub async fn boot<S: Storage>(&mut self, storage: &mut S, env: &Env) {
        let mut buf = [0u8; MAX_SECTION_LEN];
        for slot in 0..MAX_PROFILES as u8 {
            self.refresh_profile(storage, env, slot).await;
            self.refresh_images(storage, slot);
            self.refresh_macros(storage, slot).await;
        }
        for slot in 0..MAX_LED_PRESETS as u8 {
            self.refresh_preset(storage, slot, &mut buf).await;
        }
        self.storage_use = storage.usage();
        self.variant_use = variants::variant_use(storage);
    }

    /// A section's bytes: the overlay's, else the store's.
    pub(super) async fn fetch<S: Storage>(
        &self,
        storage: &mut S,
        id: SectionId,
        buf: &mut [u8; MAX_SECTION_LEN],
    ) -> Fetched {
        if let Some(c) = self.overlay.iter().find(|c| c.id == id) {
            return Ok(c.bytes.as_ref().map(|b| {
                buf[..b.len()].copy_from_slice(b);
                b.len()
            }));
        }
        let Some(key) = config::key(id) else { return Ok(None) };
        storage.load(key, buf).await
    }

    /// A section as `config::*_from` takes it.
    pub(super) async fn fetched<'b, S: Storage>(
        &self,
        storage: &mut S,
        id: SectionId,
        buf: &'b mut [u8; MAX_SECTION_LEN],
    ) -> config::Fetched<'b> {
        match self.fetch(storage, id, buf).await {
            Ok(Some(n)) => Ok(Some(&buf[..n])),
            Ok(None) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// A slot's name and content as a switch loads them (the overlay
    /// first; the factory default for a missing or broken one).
    pub async fn load_slot<S: Storage>(
        &self,
        storage: &mut S,
        env: &Env,
        slot: u8,
    ) -> (Loaded<ProfileMeta>, Loaded<Profile>) {
        let (meta, profile, _) = self.read_slot(storage, env, slot).await;
        (meta, profile)
    }

    /// [`Self::load_slot`], and whether the slot has a content record:
    /// two reads.
    pub(super) async fn read_slot<S: Storage>(
        &self,
        storage: &mut S,
        env: &Env,
        slot: u8,
    ) -> (Loaded<ProfileMeta>, Loaded<Profile>, bool) {
        let mut buf = [0u8; MAX_SECTION_LEN];
        let meta = config::meta_from(self.fetched(storage, SectionId::ProfileMeta(slot), &mut buf).await, slot);
        let fetched = self.fetched(storage, SectionId::Profile(slot), &mut buf).await;
        let has_content = matches!(fetched, Ok(Some(_)));
        let profile = config::profile_from(fetched, slot, env.model);
        (meta, profile, has_content)
    }

    /// A slot's index entry from its loaded meta and content.
    pub(super) fn slot_info(
        slot: u8,
        meta: &Loaded<ProfileMeta>,
        profile: &Loaded<Profile>,
        has_content: bool,
    ) -> SlotInfo {
        SlotInfo {
            present: slot == 0 || has_content,
            name: meta.value.name.clone(),
            enabled: meta.value.enabled,
            hash: profile.value.content_hash(),
            newer: meta.newer || profile.newer,
        }
    }

    /// A slot's index entry from its meta and its fetched content. Not
    /// inlined: the resolved profile stays out of the async callers'
    /// frames on core 1's stack (2026-11-11, the stack-frames check).
    #[inline(never)]
    pub(super) fn slot_info_of(
        slot: u8,
        meta: &Loaded<ProfileMeta>,
        fetched: config::Fetched<'_>,
        model: &Model,
    ) -> SlotInfo {
        let has_content = matches!(fetched, Ok(Some(_)));
        let profile = config::profile_from(fetched, slot, model);
        Self::slot_info(slot, meta, &profile, has_content)
    }

    pub(super) async fn refresh_profile<S: Storage>(&mut self, storage: &mut S, env: &Env, slot: u8) {
        let mut buf = [0u8; MAX_SECTION_LEN];
        let meta = config::meta_from(self.fetched(storage, SectionId::ProfileMeta(slot), &mut buf).await, slot);
        let fetched = self.fetched(storage, SectionId::Profile(slot), &mut buf).await;
        self.profiles[slot as usize] = Self::slot_info_of(slot, &meta, fetched, env.model);
    }

    pub(super) async fn refresh_preset<S: Storage>(
        &mut self,
        storage: &mut S,
        slot: u8,
        buf: &mut [u8; MAX_SECTION_LEN],
    ) {
        let info = match self.fetch(storage, SectionId::LedPreset(slot), buf).await {
            Ok(Some(n)) => {
                let rec = decode_section::<LedPresetRecord>(&buf[..n]).ok();
                let name = match rec.as_ref().and_then(|r| r.name.clone()) {
                    Some(WireText::Ok(s)) => s,
                    _ => heapless::String::new(),
                };
                let newer = rec.as_ref().and_then(|r| r.schema).is_some_and(|v| v > SCHEMA_VERSION);
                PresetInfo { present: true, name, hash: crc32(&buf[..n]), newer }
            }
            _ => PresetInfo::default(),
        };
        self.presets[slot as usize] = info;
    }

    /// A slot holds a profile (the active one always does).
    pub(super) fn present(&self, cfg: &Config, slot: u8) -> bool {
        slot == cfg.slot || self.profiles.get(slot as usize).is_some_and(|p| p.present)
    }

    /// The slots that hold a profile, bit *n* for slot *n* (the profiles
    /// layer and the menu's list).
    pub fn present_mask(&self, cfg: &Config) -> u16 {
        (0..MAX_PROFILES as u8).filter(|s| self.present(cfg, *s)).fold(0, |m, s| m | 1 << s)
    }

    /// A slot's name as the index has it (the active slot's is the RAM
    /// one: `cfg.meta`).
    pub fn slot_name<'a>(&'a self, cfg: &'a Config, slot: u8) -> &'a str {
        if slot == cfg.slot {
            return cfg.meta.name.as_str();
        }
        self.profiles.get(slot as usize).map_or("", |p| p.name.as_str())
    }

    pub(super) fn has_preset(&self, slot: u8) -> bool {
        self.presets.get(slot as usize).is_some_and(|p| p.present)
    }

    /// The CRC-32 of a preset slot's bytes (the overlay's, else the
    /// store's), or `None` when the slot holds no preset. The lights
    /// resolve the LED choice with it, and see a preset write by it.
    pub fn preset_hash(&self, slot: u8) -> Option<u32> {
        self.presets.get(slot as usize).filter(|p| p.present).map(|p| p.hash)
    }

    /// A preset slot, resolved for the lights (the overlay first). `None`
    /// for an empty slot, or one that does not read, decode or resolve.
    pub async fn load_preset<S: Storage>(&self, storage: &mut S, env: &Env, slot: u8) -> Option<LedPreset> {
        let mut buf = [0u8; MAX_SECTION_LEN];
        let n = self.fetch(storage, SectionId::LedPreset(slot), &mut buf).await.ok()??;
        let rec = decode_section::<LedPresetRecord>(&buf[..n]).ok()?;
        rec.resolve(slot, env.model).ok()
    }

    /// The slot that profile next (`up`) or prev goes to: the next slot
    /// in that direction that holds a profile in the cycle.
    pub fn cycle(&self, cfg: &Config, up: bool) -> Option<u8> {
        let n = MAX_PROFILES as u8;
        (1..n)
            .map(|i| if up { (cfg.slot + i) % n } else { (cfg.slot + n - i) % n })
            .find(|&s| self.present(cfg, s) && self.profiles[s as usize].enabled)
    }

    /// `216` when a profile or the globals name the preset slot.
    pub(super) async fn preset_in_use<S: Storage>(
        &self,
        cfg: &Config,
        storage: &mut S,
        env: &Env,
        slot: u8,
    ) -> Result<(), Error> {
        let none = |n: u8| n != slot;
        cfg.global.check_presets(none).map_err(|e| Error::from_config(&e))?;
        for s in 0..MAX_PROFILES as u8 {
            if !self.present(cfg, s) {
                continue;
            }
            let p = if s == cfg.slot { cfg.profile.clone() } else { self.load_slot(storage, env, s).await.1.value };
            p.check_presets(SectionId::Profile(s), none).map_err(|e| Error::from_config(&e))?;
        }
        if let Some(g) = &self.game {
            g.check_presets(SectionId::GameSlot, none).map_err(|e| Error::from_config(&e))?;
        }
        Ok(())
    }
}
