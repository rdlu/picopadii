//! The transaction (split from `mod.rs`, 2026-11-10; design §8.10):
//! `Put` stages the bytes, `Apply` checks every staged section and then
//! makes them live, all or nothing.

use super::*;

/// What pass 2 of `Apply` did, for its reply and the index.
struct Applied {
    hashes: List<SlotHash, MAX_PROFILES>,
    game_hash: Option<u32>,
    refresh: Vec<u8, MAX_PROFILES>,
    refresh_presets: Vec<u8, MAX_LED_PRESETS>,
}

impl Service {
    pub(super) fn put(&mut self, p: Put<'_>) -> Result<u16, Error> {
        let txn = self.txn.as_mut().ok_or_else(|| Error::with_text(Code::NoTransaction))?;
        if !p.section.writable() {
            return Err(Error::with_text(Code::BadSection));
        }
        match p.section {
            SectionRef::Profile(s)
            | SectionRef::ProfileMeta(s)
            | SectionRef::Labels(s)
            | SectionRef::Screen(s)
            | SectionRef::Splash(s)
            | SectionRef::Macros(s) => slot_ok(s, MAX_PROFILES)?,
            SectionRef::LedPreset(s) => slot_ok(s, MAX_LED_PRESETS)?,
            _ => {}
        }
        let max = p.section.max_len();
        let last = txn.sections.last().copied();
        let continues = last.is_some_and(|s| s.section == p.section) && p.offset > 0;
        let staged_len = if continues { last.map_or(0, |s| s.len as usize) } else { 0 };
        if p.offset as usize != staged_len || (p.offset == 0 && txn.sections.iter().any(|s| s.section == p.section)) {
            return Err(Error::with_text(Code::BadOffset));
        }
        if staged_len + p.bytes.len() > max {
            return Err(Error::with_text(Code::BadLength));
        }
        if txn.len + p.bytes.len() > STAGING_LEN {
            return Err(Error::with_text(Code::StagingFull));
        }
        if continues {
            if let Some(s) = txn.sections.last_mut() {
                s.len += p.bytes.len() as u16;
            }
        } else {
            let s = Staged { section: p.section, start: txn.len as u16, len: p.bytes.len() as u16 };
            txn.sections.push(s).map_err(|_| Error::with_text(Code::StagingFull))?;
        }
        self.staging[txn.len..txn.len + p.bytes.len()].copy_from_slice(p.bytes);
        txn.len += p.bytes.len();
        txn.crc.update(p.bytes);
        Ok(txn.len as u16)
    }

    pub(super) async fn apply<S: Storage>(
        &mut self,
        cfg: &mut Config,
        env: &Env,
        storage: &mut S,
        a: Apply,
        h: &mut Handled,
    ) -> Result<Done, Error> {
        let txn = self.txn.as_ref().ok_or_else(|| Error::with_text(Code::NoTransaction))?;
        if a.len as usize != txn.len {
            return Err(Error::with_text(Code::BadLength));
        }
        if a.crc != txn.crc.finish() {
            return Err(Error::with_text(Code::BadCrc));
        }
        if txn.generation != cfg.generation() {
            return Err(Error::with_text(Code::ConfigChanged));
        }
        let sections: Vec<Staged, STAGED_SECTIONS> = txn.sections.clone();
        // Pass 1: everything decodes, resolves and names presets that
        // will be there. Nothing changes yet.
        let ignored = self.apply_check(cfg, env, &sections)?;
        // Pass 2: the images and the variants go to the flash first
        // (outside Save and Revert), then the config sections go live.
        self.apply_images(storage, &sections).await?;
        let mut buf = [0u8; MAX_SECTION_LEN];
        self.apply_variants(storage, &sections, &mut buf).await?;
        let Applied { hashes, game_hash, refresh, refresh_presets } =
            self.apply_sections(cfg, env, &sections, h, &mut buf)?;
        for n in refresh {
            self.refresh_profile(storage, env, n).await;
        }
        for n in refresh_presets {
            self.refresh_preset(storage, n, &mut buf).await;
        }
        cfg.touch();
        let mut done = Done {
            effect: Some(Effect::Live),
            hashes: (!hashes.is_empty()).then_some(hashes),
            game_hash,
            ..Done::default()
        };
        done.set_ignored(ignored);
        Ok(self.gens(cfg, done))
    }

    /// Pass 1 of `Apply`: every staged section decodes, resolves and
    /// names presets that will be there. Nothing changes. Not inlined:
    /// its decodes stay out of the frame of `run` on core 1's stack
    /// (2026-11-11, the stack-frames check).
    #[inline(never)]
    fn apply_check(&mut self, cfg: &Config, env: &Env, sections: &[Staged]) -> Result<Ignored, Error> {
        // The presets after the Apply.
        let mut presets = 0u32;
        for i in 0..MAX_LED_PRESETS as u8 {
            if self.has_preset(i) {
                presets |= 1 << i;
            }
        }
        for s in sections {
            if let SectionRef::LedPreset(n) = s.section {
                presets |= 1 << n;
            }
        }
        let has = |n: u8| presets & (1 << n) != 0;
        self.check_images(cfg, sections)?;
        self.check_macros(cfg, sections)?;
        self.check_variants(sections, env.model)?;
        let mut ignored = Ignored::default();
        for s in sections {
            let bytes = &self.staging[s.start as usize..(s.start + s.len) as usize];
            check(s.section, bytes, env, &has)?;
            if let Ok(i) = ignored_fields(s.section, bytes) {
                for p in i.paths.iter() {
                    if ignored.paths.push(p.clone()).is_err() {
                        ignored.more = true;
                    }
                }
                ignored.more |= i.more;
            }
        }
        Ok(ignored)
    }

    /// Pass 2 of `Apply` after the images: the config sections go live
    /// (the active slot's in `cfg`, the others' into the overlay). Not
    /// inlined, as [`Self::apply_check`]: a resolved profile is large.
    #[inline(never)]
    fn apply_sections(
        &mut self,
        cfg: &mut Config,
        env: &Env,
        sections: &[Staged],
        h: &mut Handled,
        buf: &mut [u8; MAX_SECTION_LEN],
    ) -> Result<Applied, Error> {
        // A new game slot profile drops the old game's macros; the ones
        // that come with it are set below (as the images).
        if sections.iter().any(|s| s.section == SectionRef::GameSlot) {
            self.game_macros.clear();
        }
        let mut a = Applied { hashes: List::new(), game_hash: None, refresh: Vec::new(), refresh_presets: Vec::new() };
        for s in sections {
            // Each record decodes from the staging buffer before the
            // service changes: no copy of the bytes on core 1's stack
            // (2026-11-11, the stack-frames check).
            let range = s.start as usize..(s.start + s.len) as usize;
            let bytes = &self.staging[range.clone()];
            let bad = |_| Error::with_text(Code::Invalid);
            match s.section {
                SectionRef::Global => {
                    let g = decode_section::<padii_config::GlobalRecord>(bytes).map_err(|_| bad(()))?;
                    let g = g.resolve(env.model).map_err(|e| Error::from_config(&e))?;
                    cfg.edit_global(|x| *x = g);
                    h.runtime = true;
                }
                SectionRef::ProfileMeta(n) => {
                    let m = decode_section::<ProfileMetaRecord>(bytes).map_err(|_| bad(()))?;
                    let m = m.resolve(n).map_err(|e| Error::from_config(&e))?;
                    if n == cfg.slot {
                        cfg.edit_meta(|x| *x = m);
                    } else {
                        // Sparse, as a save from the pad (round 9).
                        let len = self.encode(&m.to_sparse_record(), buf)?;
                        self.change(SectionId::ProfileMeta(n), Some(&buf[..len]))?;
                        let _ = a.refresh.push(n);
                    }
                }
                SectionRef::Profile(n) => {
                    let p = decode_section::<ProfileRecord>(bytes).map_err(|_| bad(()))?;
                    let p = p.resolve(Slot::Stored(n), env.model).map_err(|e| Error::from_config(&e))?;
                    let _ = a.hashes.push(SlotHash { slot: n, hash: p.content_hash() });
                    if n == cfg.slot {
                        cfg.edit_profile(|x| *x = p);
                        h.runtime = true;
                    } else {
                        let len = self.encode(&p.to_sparse_record(env.model), buf)?;
                        self.change(SectionId::Profile(n), Some(&buf[..len]))?;
                        let _ = a.refresh.push(n);
                    }
                }
                SectionRef::GameSlot => {
                    let p = decode_section::<ProfileRecord>(bytes).map_err(|_| bad(()))?;
                    let p = p.resolve(Slot::Game, env.model).map_err(|e| Error::from_config(&e))?;
                    a.game_hash = Some(p.content_hash());
                    self.game = Some(p);
                    self.drop_variant_pick();
                    h.runtime = true;
                }
                SectionRef::LedPreset(n) => {
                    let p = decode_section::<LedPresetRecord>(bytes).map_err(|_| bad(()))?;
                    let p = p.resolve(n, env.model).map_err(|e| Error::from_config(&e))?;
                    let len = self.encode(&p.to_record(), buf)?;
                    self.change(SectionId::LedPreset(n), Some(&buf[..len]))?;
                    let _ = a.refresh_presets.push(n);
                }
                SectionRef::ModelId => {
                    let m = decode_section::<ModelRecord>(bytes).map_err(|_| bad(()))?;
                    let model = resolve_model(&m, env.board).map_err(|e| Error::from_config(&e))?;
                    if model.id != env.model.id {
                        return Err(err_text(Code::NeedsRestart, "another model: not in this build"));
                    }
                    let len = self.encode(&m, buf)?;
                    self.change(SectionId::Model, Some(&buf[..len]))?;
                }
                SectionRef::Macros(n) => self.apply_macros(Some(n), range)?,
                SectionRef::GameMacros => self.apply_macros(None, range)?,
                SectionRef::Model => return Err(Error::with_text(Code::BadSection)),
                // Written before, by `apply_images` and `apply_variants`.
                SectionRef::Labels(_)
                | SectionRef::GameLabels
                | SectionRef::Screen(_)
                | SectionRef::GameScreen
                | SectionRef::Splash(_)
                | SectionRef::GameSplash
                | SectionRef::Variant(_) => {}
            }
        }
        Ok(a)
    }
}
