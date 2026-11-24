//! What the USB side, the screen and the input loop read from the
//! service (split from `mod.rs`, 2026-11-10; design §8.10): the running
//! profile, the game slot, the `Status` numbers and the encoded entries
//! of `ListProfiles` and `ListLedPresets`.

use super::*;

impl Service {
    /// The RAM config differs from the flash (the unsaved icon).
    pub fn unsaved(&self, cfg: &Config) -> bool {
        cfg.unsaved() || !self.overlay.is_empty()
    }

    /// The profile that runs: the game slot's, else the active one.
    pub fn profile<'a>(&'a self, cfg: &'a Config) -> &'a Profile {
        self.game.as_ref().unwrap_or(&cfg.profile)
    }

    pub fn game_active(&self) -> bool {
        self.game.is_some()
    }

    /// The game slot, for the restart hand-off.
    pub fn game(&self) -> Option<&Profile> {
        self.game.as_ref()
    }

    /// The boot after a restart: the game slot that the hand-off carried
    /// runs again. Call [`Service::check_game_presets`] once the index
    /// is built.
    pub fn restore_game(&mut self, game: Option<Profile>) {
        self.game = game;
    }

    /// After [`Service::boot`]: checks the game slot's LED presets
    /// against the slot index, as `Apply` checks them. A preset that is
    /// gone drops the game slot, because `Apply` refuses such a game
    /// slot (`216`). This occurs when the preset was only in the overlay:
    /// a restart loses the overlay. The error names the field, for the
    /// log; `Ok` when the slot stays or none is set.
    pub fn check_game_presets(&mut self) -> Result<(), padii_config::ConfigError> {
        let Some(g) = &self.game else { return Ok(()) };
        let r = g.check_presets(SectionId::GameSlot, |n| self.has_preset(n));
        if r.is_err() {
            self.clear_game();
        }
        r
    }

    pub fn restart_pending(&self) -> bool {
        self.restart_pending
    }

    /// What the input loop runs: the game slot when it is set, with the
    /// running variant's key map overlay ([`Self::running_profile`]).
    #[inline(never)]
    pub fn runtime(&mut self, cfg: &Config, env: &Env) -> Runtime {
        Runtime::of(&cfg.global, self.running_profile(cfg, env.model), env.model, env.running)
    }

    /// The profile as the input loop runs it (2026-11-24, configuration
    /// §7.1.2): [`Self::profile`] with the key map overlay of its running
    /// variant laid over it, when that variant's bytes are decoded
    /// ([`Self::running_record`]). The section reads keep the stored
    /// records.
    ///
    /// Not inlined, and the copy goes into the static in place: a
    /// profile is about 1.5 KB, and core 1's stack is small.
    #[inline(never)]
    pub fn running_profile<'a>(&'a mut self, cfg: &'a Config, model: &Model) -> &'a Profile {
        let laid = self.layout_of.is_some_and(|of| of == self.running_macros(cfg));
        let base = self.game.as_ref().unwrap_or(&cfg.profile);
        if !laid {
            return base;
        }
        let merged = match &mut self.merged {
            Some(m) => {
                m.clone_from(base);
                m
            }
            empty => empty.insert(base.clone()),
        };
        merged.lay_overlay(&self.layout.map, &self.layout.shift, model);
        merged
    }

    /// The status numbers; `layer`: the system layer is open.
    pub fn status(&self, cfg: &Config, env: &Env, layer: bool, last_result: u16) -> StatusFields {
        use status_flags::*;
        let mut flags = 0;
        let newer = cfg.newer() || self.profiles.iter().any(|p| p.newer) || self.presets.iter().any(|p| p.newer);
        let u = self.unsaved_sections(cfg);
        for (on, bit) in [
            (self.unsaved(cfg), UNSAVED),
            (layer, SYSTEM_LAYER),
            (newer, NEWER_CONFIG),
            (self.game.is_some(), GAME_SLOT),
            (self.restart_pending, RESTART_PENDING),
            (self.txn.is_some(), TRANSACTION),
            (u.global, UNSAVED_GLOBAL),
            (u.model, UNSAVED_MODEL),
            (self.one_boot.is_some(), ONE_BOOT),
        ] {
            if on {
                flags |= bit;
            }
        }
        StatusFields {
            mode: config::input_mode_of(env.running) as u8,
            profile: cfg.slot,
            flags,
            config_gen: cfg.generation(),
            profiles_gen: self.profiles_gen,
            last_result,
            unsaved_profiles: u.profiles,
            unsaved_presets: u.presets,
            next_mode: config::input_mode_of(self.next_mode(cfg)) as u8,
            default_mode: cfg.global.default_mode as u8,
            presets_gen: self.presets_gen,
            channel_gen: self.channel_gen,
            game_hashes: self.game_hashes(),
            storage: self.storage_use(),
            variant: self.active_variant(cfg),
            variant_hash: self.active_variant_hash(cfg),
            variants: self.variant_use,
        }
    }

    /// The storage's use for `Status` field 18 (2026-11-10).
    pub(super) fn storage_use(&self) -> Option<StorageUse> {
        let u = self.storage_use?;
        let images = self.image_hashes.iter().filter(|h| h.iter().any(Option::is_some)).count();
        // At most MAX_PROFILES (16).
        let image_slots = u8::try_from(images).unwrap_or(u8::MAX);
        Some(StorageUse { used: u.used, capacity: u.capacity, largest: u.largest, image_slots })
    }

    /// Which sections differ from the flash (`Status`, owner decision B
    /// of 2026-10-28): the active slot's from the [`Config`], the other
    /// slots', the presets' and the model's from the overlay.
    pub fn unsaved_sections(&self, cfg: &Config) -> Unsaved {
        let mut u = Unsaved { global: cfg.part_unsaved(Part::Global), model: false, profiles: 0, presets: 0 };
        if cfg.part_unsaved(Part::Meta) || cfg.part_unsaved(Part::Profile) {
            u.profiles |= 1 << cfg.slot;
        }
        for c in &self.overlay {
            match c.id {
                SectionId::Profile(n) | SectionId::ProfileMeta(n) | SectionId::Macros(n) => u.profiles |= 1 << n,
                SectionId::LedPreset(n) => u.presets |= 1 << n,
                SectionId::Model => u.model = true,
                SectionId::Global => u.global = true,
                // RAM only: never saved.
                SectionId::GameSlot | SectionId::GameMacros => {}
            }
        }
        u
    }

    /// The `ProfileEntry` of each slot, encoded (empty: no profile).
    /// Bumps `profiles_gen` when they changed since the last call.
    pub fn profile_entries(&mut self, cfg: &Config) -> [Entry; MAX_PROFILES] {
        let mut out = [Entry::EMPTY; MAX_PROFILES];
        let mut crc = Crc32::new();
        for slot in 0..MAX_PROFILES as u8 {
            if !self.present(cfg, slot) {
                continue;
            }
            let i = &self.profiles[slot as usize];
            let [labels_hash, screen_hash, splash_hash] = self.image_hashes(slot);
            let (name, enabled, hash) = if slot == cfg.slot {
                (cfg.meta.name.clone(), cfg.meta.enabled, cfg.profile.content_hash())
            } else {
                (i.name.clone(), i.enabled, i.hash)
            };
            let name = WireText::Ok(name);
            let macros_hash = self.macros_hash(slot);
            let e = ProfileEntry { slot, name, enabled, hash, labels_hash, screen_hash, splash_hash, macros_hash };
            let mut b = [0u8; ENTRY_BYTES];
            if let Some(n) = encode_into(&e, &mut b) {
                crc.update(&b[..n]);
                out[slot as usize] = Entry::new(&b[..n]).unwrap_or(Entry::EMPTY);
            }
        }
        let crc = crc.finish();
        if crc != self.entries_crc {
            if self.entries_crc != 0 {
                self.profiles_gen = self.profiles_gen.wrapping_add(1);
            }
            self.entries_crc = crc;
        }
        out
    }

    /// The `LedPresetEntry` of each slot, encoded. Bumps `presets_gen`
    /// when they changed since the last call.
    pub fn preset_entries(&mut self) -> [Entry; MAX_LED_PRESETS] {
        let mut out = [Entry::EMPTY; MAX_LED_PRESETS];
        let mut crc = Crc32::new();
        for (slot, p) in self.presets.iter().enumerate().filter(|(_, p)| p.present) {
            let e = LedPresetEntry { slot: slot as u8, name: WireText::Ok(p.name.clone()), hash: p.hash };
            let mut b = [0u8; ENTRY_BYTES];
            if let Some(n) = encode_into(&e, &mut b) {
                crc.update(&b[..n]);
                out[slot] = Entry::new(&b[..n]).unwrap_or(Entry::EMPTY);
            }
        }
        let crc = Some(crc.finish());
        if crc != self.presets_crc {
            if self.presets_crc.is_some() {
                self.presets_gen = self.presets_gen.wrapping_add(1);
            }
            self.presets_crc = crc;
        }
        out
    }
}
