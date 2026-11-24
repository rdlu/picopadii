//! The macros on the channel (decision 2026-11-10, configuration
//! §7.1.1): `macros[n]` of the 16 slots (`[0x70, n]`) and of the game
//! slot (`[0x71]`). Phase 1 of M7: the pad stores, reads, writes, hashes
//! and reverts them. Phase 2: the running profile's macros go to core 0,
//! which plays them (design §6.4).
//!
//! - **A stored slot's** are a config section: an `Apply` puts them into
//!   the overlay, `Save` writes them (key `0x40 + n`), `Revert` drops
//!   them. The active slot's stay in the overlay too: the [`Config`] has
//!   no macros part, so a switch does not drop them (they are kept, not
//!   lost). A slot must hold a profile after the `Apply`.
//!   `ClearProfile` removes them with the slot.
//! - **The game slot's** stay in RAM ([`Service`]'s static, 512 bytes).
//!   Every clear of the game slot clears them, a write of the game
//!   slot's profile too (unless the same transaction writes them), and
//!   the restart hand-off does not carry them (as the game slot's
//!   images).
//! - **The check** (pass 1 of `Apply`): the bytes decode as padii-config's
//!   `MacrosRecord` and pass its `check`. An empty section, or one with
//!   no macro, removes the macros.
//! - The pad keeps the canonical encoding of the decoded record, and the
//!   hash is the CRC-32 of those bytes (`ProfileEntry`, `StatusReply`).
//! - **The player's macros** ([`Service::running_macros`]): the game
//!   slot's when it is set, else the active slot's (the overlay's, else
//!   the storage's). A running profile with a `variants` list takes them
//!   from its active variant only (2026-11-11, configuration §7.1.2;
//!   none for a missing variant). The config service compares their
//!   [`RunningMacros`] after each wake and hands new ones to core 0
//!   (`config_service::post_macros`): a switch, an `Apply` or a `Revert`
//!   that changes them stops the macro that plays.

use super::*;
use crate::channel::images::hash_of;
use padii_config::{
    MAX_MACROS_LEN, MacroError, MacroErrorKind, MacrosRecord, StepError, decode_macros_into, decode_variant_into,
    encode_macros,
};

/// The game slot's macros, in RAM: the canonical bytes (empty: none).
pub type GameMacros = Vec<u8, MAX_MACROS_LEN>;

/// Which macros the input loop plays: the slot they come from (`None`:
/// the game slot), the active variant when the running profile has a
/// `variants` list, and the CRC-32 of their bytes (`None`: no macros).
/// Two slots or two variants with the same macros differ, so a switch
/// between them stops the macro.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RunningMacros {
    pub slot: Option<u8>,
    /// The variant ID (2026-11-11). `None`: the profile's own macros, or
    /// a profile with a list and no active variant (no macros).
    pub variant: Option<u8>,
    pub hash: Option<u32>,
}

/// Decodes the macros of `bytes` (a section as the pad keeps it) for the
/// player into `rec`; false for no macros, or bytes that do not decode
/// (the pad stored them checked: a newer firmware's record can do
/// that). The record is about 1.6 KB: decode it outside a lock, then
/// [`MacrosRecord::to_set`] in it. `rec` lives in a static, never on
/// core 1's stack (design §10.9.1).
pub fn decode_running(bytes: &[u8], rec: &mut MacrosRecord) -> bool {
    !bytes.is_empty() && decode_macros_into(bytes, rec).is_ok() && !rec.is_empty()
}

/// The error of a record that fails its check, with the path of the
/// macro or the step: `macros[3][2].steps[5]`, `game.macros[0]`.
fn macro_error(slot: Option<u8>, e: &MacroError) -> Error {
    match slot {
        Some(n) => macro_error_at(format_args!("macros[{n}]"), e),
        None => macro_error_at(format_args!("game.macros"), e),
    }
}

/// [`macro_error`] with the path's start: `macros[3]`, `variant[7]`
/// (2026-11-11).
pub(super) fn macro_error_at(at: core::fmt::Arguments<'_>, e: &MacroError) -> Error {
    use core::fmt::Write as _;
    let mut path = heapless::String::<{ padii_proto::error::PATH_LEN }>::new();
    let _ = path.write_fmt(at);
    let _ = write!(path, "[{}]", e.index);
    if let Some(s) = e.step {
        let _ = write!(path, ".steps[{s}]");
    }
    let mut text = heapless::String::<{ padii_proto::error::TEXT_LEN }>::new();
    let _ = write!(text, "{e}");
    let code = match e.kind {
        MacroErrorKind::NoSteps => Code::Invalid,
        MacroErrorKind::UnknownAgain(_)
        | MacroErrorKind::Step(StepError::UnknownButton | StepError::UnknownDirection) => Code::UnknownCode,
        MacroErrorKind::Step(StepError::ZeroHold) => Code::OutOfRange,
    };
    Error { text: Some(WireText::Ok(text)), path: Some(WireText::Ok(path)), ..Error::new(code) }
}

/// Decodes a staged macros section of `slot` (`None`: the game slot)
/// into `rec` and checks it; false for one with no macro (an empty
/// section too).
fn checked(slot: Option<u8>, bytes: &[u8], rec: &mut MacrosRecord) -> Result<bool, Error> {
    if bytes.is_empty() {
        return Ok(false);
    }
    decode_macros_into(bytes, rec).map_err(|e| Error::from_codec(&e))?;
    rec.check().map_err(|e| macro_error(slot, &e))?;
    Ok(!rec.is_empty())
}

impl Service {
    /// The hash of a slot's macros, the overlay's or the storage's: at
    /// boot and after a `Revert`.
    pub(super) async fn refresh_macros<S: Storage>(&mut self, storage: &mut S, slot: u8) {
        let mut buf = [0u8; MAX_SECTION_LEN];
        let hash = match self.fetch(storage, SectionId::Macros(slot), &mut buf).await {
            Ok(Some(n)) => hash_of(&buf[..n]),
            _ => None,
        };
        if let Some(h) = self.macros_hashes.get_mut(usize::from(slot)) {
            *h = hash;
        }
    }

    /// The macros that the input loop plays now ([`RunningMacros`]):
    /// no flash read. A profile with a `variants` list: the active
    /// variant's, with the hash that core 1 knows
    /// ([`Service::refresh_variants`] learns it first).
    pub fn running_macros(&self, cfg: &Config) -> RunningMacros {
        let slot = match self.game {
            Some(_) => None,
            None => Some(cfg.slot),
        };
        if self.profile(cfg).uses_variants() {
            let variant = self.active_variant(cfg);
            return RunningMacros { slot, variant, hash: self.active_variant_hash(cfg) };
        }
        let hash = match slot {
            None => hash_of(&self.game_macros),
            Some(s) => self.macros_hash(s),
        };
        RunningMacros { slot, variant: None, hash }
    }

    /// The bytes of `want` ([`Self::running_macros`]) into `buf`: their
    /// length (0: none, or a read that failed). A variant's bytes come
    /// from the variants area.
    pub async fn running_macros_bytes<S: Storage>(
        &self,
        cfg: &Config,
        want: RunningMacros,
        storage: &mut S,
        buf: &mut [u8; MAX_SECTION_LEN],
    ) -> usize {
        if self.profile(cfg).uses_variants() {
            let (Some(id), Some(_)) = (want.variant, want.hash) else { return 0 };
            return storage.load_variant(id, buf).await.ok().flatten().unwrap_or(0);
        }
        if self.game.is_some() {
            let b = &self.game_macros;
            buf[..b.len()].copy_from_slice(b);
            return b.len();
        }
        self.fetch(storage, SectionId::Macros(cfg.slot), buf).await.ok().flatten().unwrap_or(0)
    }

    /// The macros of `bytes` for the player ([`decode_running`]), decoded
    /// into the service's record; `None` for no macros. `want` tells a
    /// variant's bytes (a `VariantRecord`) from a macros section.
    ///
    /// A variant's key map overlay (2026-11-24) is kept for `want`
    /// ([`Self::running_profile`]); other bytes clear it.
    pub fn running_record(&mut self, want: RunningMacros, bytes: &[u8]) -> Option<&MacrosRecord> {
        self.layout_of = None;
        if want.variant.is_some() {
            let rec = &mut self.variant_record;
            let decoded = !bytes.is_empty() && decode_variant_into(bytes, rec).is_ok();
            if decoded && rec.has_overlay() {
                self.layout.map.clone_from(&rec.map);
                self.layout.shift.clone_from(&rec.shift);
                self.layout_of = Some(want);
            }
            let ok = decoded && !self.variant_record.macros.is_empty();
            return ok.then_some(&self.variant_record.macros);
        }
        decode_running(bytes, &mut self.macros_record).then_some(&self.macros_record)
    }

    /// The [`RunningMacros`] whose key map overlay is laid now; `None`:
    /// none. A change after [`Self::running_record`] means that core 0
    /// needs the runtime again.
    pub fn layout_of(&self) -> Option<RunningMacros> {
        self.layout_of
    }

    /// The hash of a slot's macros in RAM (`None`: none).
    pub(super) fn macros_hash(&self, slot: u8) -> Option<u32> {
        self.macros_hashes.get(usize::from(slot)).copied().flatten()
    }

    /// The game slot's four hashes for `Status`: the images', then the
    /// macros'.
    pub(super) fn game_hashes(&self) -> [Option<u32>; 4] {
        let [l, s, p] = self.game_images.hashes();
        [l, s, p, hash_of(&self.game_macros)]
    }

    /// `GetSection` of the game slot's macros.
    pub(super) fn get_game_macros(&self, buf: &mut [u8]) -> Result<usize, Error> {
        let b = &self.game_macros;
        buf.get_mut(..b.len()).ok_or_else(|| Error::with_text(Code::TooLarge))?.copy_from_slice(b);
        Ok(b.len())
    }

    /// Pass 1 of `Apply` for the macros sections: each one checks, and its
    /// slot holds a profile after the `Apply` (the game slot is set).
    pub(super) fn check_macros(&mut self, cfg: &Config, sections: &[Staged]) -> Result<(), Error> {
        for s in sections {
            let Some(slot) = s.section.macros() else { continue };
            let bytes = &self.staging[s.start as usize..(s.start + s.len) as usize];
            checked(slot, bytes, &mut self.macros_record)?;
            let staged = |want: SectionRef| sections.iter().any(|t| t.section == want);
            let present = match slot {
                Some(n) => self.present(cfg, n) || staged(SectionRef::Profile(n)),
                None => self.game.is_some() || staged(SectionRef::GameSlot),
            };
            if !present {
                let text = if slot.is_some() { "empty slot: write its profile first" } else { "no game slot" };
                return Err(err_text(Code::BadSlot, text));
            }
        }
        Ok(())
    }

    /// Pass 2 of `Apply` for the macros section of `slot` (`None`: the
    /// game slot; pass 1 checked it), staged at `range`: a slot's into the
    /// overlay, the game slot's into RAM.
    pub(super) fn apply_macros(&mut self, slot: Option<u8>, range: core::ops::Range<usize>) -> Result<(), Error> {
        let mut buf = [0u8; MAX_MACROS_LEN];
        let n = if checked(slot, &self.staging[range], &mut self.macros_record)? {
            encode_macros(&self.macros_record, &mut buf).map_err(|e| Error::from_codec(&e))?
        } else {
            0
        };
        let bytes = &buf[..n];
        match slot {
            Some(slot) => {
                self.change(SectionId::Macros(slot), (n > 0).then_some(bytes))?;
                if let Some(h) = self.macros_hashes.get_mut(usize::from(slot)) {
                    *h = hash_of(bytes);
                }
            }
            None => {
                self.game_macros.clear();
                // At most MAX_MACROS_LEN: the encoder refuses more.
                let _ = self.game_macros.extend_from_slice(bytes);
            }
        }
        Ok(())
    }

    /// `ClearProfile`: the slot's macros go too (an overlay entry only
    /// when it has some).
    pub(super) fn clear_macros(&mut self, slot: u8) -> Result<(), Error> {
        if self.macros_hash(slot).is_none() {
            return Ok(());
        }
        self.change(SectionId::Macros(slot), None)?;
        if let Some(h) = self.macros_hashes.get_mut(usize::from(slot)) {
            *h = None;
        }
        Ok(())
    }
}
