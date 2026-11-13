//! `GetSection` (split from `mod.rs`, 2026-11-10; design §8.10): a
//! section's bytes from the RAM config, the overlay or the store, and
//! the part that the host asked for.

use super::*;

/// A stored profile or meta record of a slot, resolved and encoded as
/// the full record into `buf` (`GetSection` of a slot that is not the
/// active one). `None` for another section, a record that does not
/// decode or resolve, or one from a newer firmware: those go out as
/// stored.
fn full_record(id: SectionId, bytes: &[u8], model: &padii_boards::Model, buf: &mut [u8]) -> Option<usize> {
    let newer = |v: Option<u16>| v.is_some_and(|v| v > SCHEMA_VERSION);
    match id {
        SectionId::Profile(s) => {
            let r = decode_section::<ProfileRecord>(bytes).ok().filter(|r| !newer(r.schema))?;
            encode_section(&r.resolve(Slot::Stored(s), model).ok()?.to_record(), buf).ok()
        }
        SectionId::ProfileMeta(s) => {
            let r = decode_section::<ProfileMetaRecord>(bytes).ok().filter(|r| !newer(r.schema))?;
            encode_section(&r.resolve(s).ok()?.to_record(), buf).ok()
        }
        _ => None,
    }
}

impl Service {
    /// A `GetSection`: the section's bytes go into `out` after the room
    /// of a frame ([`OUT_LEN`]), and the reply has the part asked for.
    pub(super) async fn get_section<S: Storage>(
        &mut self,
        cfg: &Config,
        env: &Env,
        storage: &mut S,
        g: GetSection,
        out: &mut [u8],
    ) -> Result<Reply2, Error> {
        // The section's bytes go into `out` after the frame's room.
        const AT: usize = padii_proto::MAX_FRAME_LEN;
        let room = out.len().saturating_sub(AT);
        let buf = &mut out[AT..];
        let n = match g.section {
            SectionRef::Model => {
                let mut c = Cursor::new(&mut buf[..room.min(MODEL_DATA_LEN)]);
                minicbor::encode(ModelView::new(env.board, env.model), &mut c)
                    .map_err(|_| Error::with_text(Code::TooLarge))?;
                c.position()
            }
            SectionRef::Global => self.encode(&cfg.global.to_record(), buf)?,
            SectionRef::ProfileMeta(s) if s == cfg.slot => self.encode(&cfg.meta.to_record(), buf)?,
            SectionRef::Profile(s) if s == cfg.slot => self.encode(&cfg.profile.to_record(), buf)?,
            SectionRef::GameSlot => match &self.game {
                Some(p) => self.encode(&p.to_record(), buf)?,
                None => 0,
            },
            SectionRef::GameMacros => self.get_game_macros(buf)?,
            SectionRef::Variant(id) => self.get_variant(storage, id, buf).await?,
            sec if sec.image().is_some() => {
                let Some((part, slot)) = sec.image() else { return Err(Error::with_text(Code::BadSection)) };
                self.get_image(storage, part, slot, buf).await?
            }
            sec => {
                let id = sec.section_id().ok_or_else(|| Error::with_text(Code::BadSection))?;
                match id {
                    SectionId::Profile(s) | SectionId::ProfileMeta(s) | SectionId::Macros(s) => {
                        slot_ok(s, MAX_PROFILES)?
                    }
                    SectionId::LedPreset(s) => slot_ok(s, MAX_LED_PRESETS)?,
                    _ => {}
                }
                let mut b = [0u8; MAX_SECTION_LEN];
                match self.fetch(storage, id, &mut b).await.map_err(|e| Error::with_text(storage_code(e)))? {
                    // A slot's stored record is sparse (round 9: only what
                    // differs from the defaults); the host reads it full,
                    // as the active slot's. A newer firmware's record or
                    // one that does not resolve goes out as stored.
                    Some(n) => match full_record(id, &b[..n], env.model, buf) {
                        Some(len) => len,
                        None => {
                            buf.get_mut(..n).ok_or_else(|| Error::with_text(Code::TooLarge))?.copy_from_slice(&b[..n]);
                            n
                        }
                    },
                    // An empty slot with a profile (slot 0's factory
                    // profile): its resolved defaults.
                    None => match id {
                        SectionId::Profile(s) if self.present(cfg, s) => {
                            let (_, p) = self.load_slot(storage, env, s).await;
                            self.encode(&p.value.to_record(), buf)?
                        }
                        SectionId::ProfileMeta(s) if self.present(cfg, s) => {
                            let (m, _) = self.load_slot(storage, env, s).await;
                            self.encode(&m.value.to_record(), buf)?
                        }
                        SectionId::Model => {
                            let rec =
                                ModelRecord { schema: Some(SCHEMA_VERSION), model_id: WireText::new(env.model.id) };
                            self.encode(&rec, buf)?
                        }
                        _ => 0,
                    },
                }
            }
        };
        let off = g.offset as usize;
        if off > n {
            return Err(Error::with_text(Code::BadOffset));
        }
        let part = (n - off).min(CHUNK_LEN);
        let crc = crc32(&out[AT..AT + n]);
        Ok(Reply2::Section(g.section, g.offset, n as u16, crc, AT + off, part))
    }
}
