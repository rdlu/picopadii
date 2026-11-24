//! The variants on the channel (2026-11-11, configuration §7.1.2): the
//! section `[0x72, id]`, `ListVariants` and `SelectVariant`.
//!
//! - **The storage**: a variant is not a config section. Its bytes live in
//!   the variants' flash area (core 0's storage task, `storage.rs`): pass 2
//!   of `Apply` saves or deletes it at once, after the images and before
//!   the config sections. `Save` and `Revert` do not touch it.
//! - **The check** (pass 1 of `Apply`): the bytes decode as padii-config's
//!   `VariantRecord` and pass its `check`, and the canonical encoding fits
//!   1024 bytes. An empty section deletes the variant. The record (about
//!   1.8 KB) is the service's, in its static: never on core 1's stack
//!   (design §10.9.1).
//! - **The hashes**: the CRC-32 of each variant's bytes, as the pad keeps
//!   them. Core 1 learns one when it writes, reads or lists the variant;
//!   the boot reads none ([`Hashes`]).
//! - **The active variant** of the running profile: the pick of
//!   `SelectVariant` while it is in the profile's `variants` list, else
//!   the profile's default (the first of the list). A switch, a new or
//!   cleared game slot and `Revert` drop the pick. Core 1 holds it (the
//!   config service, decision 2026-11-11); the macros of the variant go
//!   to core 0 through the macros hand-off (stage D: `RunningMacros`
//!   names the variant, `config_service::post_macros` posts it). A
//!   restart in another mode keeps the pick (the hand-off record).
//! - **The recent variants** (stage D, the variant layer's R2 and L2):
//!   the last two variants that were active before the active one, in
//!   RAM since the plug-in. A change of the running profile clears them.

use super::*;
use crate::channel::macros::macro_error_at;
use padii_config::{MAX_VARIANT_LEN, OverlayErrorKind, VariantError, decode_variant_into, encode_variant};
use padii_proto::variant::LIST_ENTRIES;
use padii_proto::{VariantEntry, VariantList, VariantUse};

/// The variant IDs: 0–255.
const IDS: usize = 256;

/// The CRC-32 of each variant that core 1 knows, by ID: a write, a read
/// or a list learns it. 1 KB, in the service's static.
pub(super) struct Hashes {
    crcs: [u32; IDS],
    /// Bit `id`: `crcs[id]` holds the variant's CRC-32.
    known: [u32; IDS / 32],
}

impl Hashes {
    pub(super) const fn new() -> Self {
        Self { crcs: [0; IDS], known: [0; IDS / 32] }
    }

    pub(super) fn get(&self, id: u8) -> Option<u32> {
        let i = usize::from(id);
        (self.known[i / 32] & (1 << (i % 32)) != 0).then_some(self.crcs[i])
    }

    /// `None`: not known (a deleted variant too).
    pub(super) fn set(&mut self, id: u8, crc: Option<u32>) {
        let i = usize::from(id);
        match crc {
            Some(c) => {
                self.crcs[i] = c;
                self.known[i / 32] |= 1 << (i % 32);
            }
            None => self.known[i / 32] &= !(1 << (i % 32)),
        }
    }
}

/// The names that the screen shows (stage D3): at most [`NAMES`]
/// variants, by ID, read from the variants area when a page needs them.
/// About 1.5 KB. The config service keeps the table in its own static,
/// not in the [`Service`]: the service's value is partly built on core
/// 1's stack, and the table there cost 1.5 KB of it. A write or a delete
/// of any variant clears the table ([`Service::variant_writes`]).
pub struct Names {
    entries: [Name; NAMES],
    /// The last entry that a name took when no entry was free.
    next: usize,
    /// The service's count of variant writes when the table learned its
    /// names.
    writes: u32,
}

/// The names that the service keeps: the active variant, the variant
/// layer's eight keys and the Variant page's five lines fit.
pub const NAMES: usize = 16;

struct Name {
    id: Option<u8>,
    name: heapless::String<{ padii_config::VARIANT_NAME_LEN }>,
    label: heapless::String<{ padii_config::VARIANT_SHORT_LEN }>,
}

impl Default for Names {
    fn default() -> Self {
        Self::new()
    }
}

impl Names {
    pub const fn new() -> Self {
        const EMPTY: Name = Name { id: None, name: heapless::String::new(), label: heapless::String::new() };
        Self { entries: [EMPTY; NAMES], next: 0, writes: 0 }
    }

    /// The name and the short label of the variant `id`, when the table
    /// has them.
    pub fn get(&self, id: u8) -> Option<(&str, &str)> {
        let e = self.entries.iter().find(|e| e.id == Some(id))?;
        Some((e.name.as_str(), e.label.as_str()))
    }

    fn forget(&mut self, id: u8) {
        for e in self.entries.iter_mut().filter(|e| e.id == Some(id)) {
            e.id = None;
        }
    }

    /// Clears the table when a variant changed after it learned its
    /// names: `writes` is the service's count now.
    fn sync(&mut self, writes: u32) {
        if self.writes != writes {
            for e in self.entries.iter_mut() {
                e.id = None;
            }
            self.writes = writes;
        }
    }

    /// Keeps the name and the label of `rec` for `id`: in a free entry,
    /// else over one that `keep` does not name, else over the next one in
    /// turn.
    fn put(&mut self, id: u8, rec: &padii_config::VariantRecord, keep: &[u8]) {
        self.forget(id);
        let free = self.entries.iter().position(|e| e.id.is_none_or(|i| !keep.contains(&i)));
        let at = free.unwrap_or_else(|| {
            self.next = (self.next + 1) % NAMES;
            self.next
        });
        let Some(e) = self.entries.get_mut(at) else { return };
        e.id = Some(id);
        e.name.clear();
        // Both fit: the record's name and label have these limits.
        let _ = e.name.push_str(rec.name());
        e.label.clear();
        let _ = e.label.push_str(rec.label());
    }
}

/// The bytes that the encoder writes, with no buffer.
struct Count(usize);

impl minicbor::encode::Write for Count {
    type Error = core::convert::Infallible;

    fn write_all(&mut self, buf: &[u8]) -> Result<(), Self::Error> {
        self.0 += buf.len();
        Ok(())
    }
}

/// The error of a variant that fails its check, with its path:
/// `variant[7].name`, `variant[7][2].steps[5]`.
fn variant_error(id: u8, e: &VariantError) -> Error {
    use core::fmt::Write as _;
    let (code, field) = match e {
        VariantError::Macro(m) => return macro_error_at(format_args!("variant[{id}]"), m),
        VariantError::NoName => (Code::Invalid, "name"),
        VariantError::NameTooLong => (Code::TooLong, "name"),
        VariantError::ShortTooLong => (Code::TooLong, "short"),
        VariantError::Overlay(o) => {
            let code = match o.kind {
                OverlayErrorKind::Twice => Code::KeySetTwice,
                OverlayErrorKind::MacroIndex => Code::OutOfRange,
                OverlayErrorKind::NotOnModel => Code::KeyNotOnModel,
                OverlayErrorKind::FnKey => Code::Invalid,
            };
            (code, o.field.name())
        }
    };
    let mut path = heapless::String::<{ padii_proto::error::PATH_LEN }>::new();
    let _ = write!(path, "variant[{id}].{field}");
    let mut text = heapless::String::<{ padii_proto::error::TEXT_LEN }>::new();
    let _ = write!(text, "{e}");
    Error { text: Some(WireText::Ok(text)), path: Some(WireText::Ok(path)), ..Error::new(code) }
}

/// The variants area's use for `Status` and `ListVariants`.
pub(super) fn variant_use<S: Storage>(storage: &mut S) -> Option<VariantUse> {
    let (u, count) = storage.variant_usage()?;
    Some(VariantUse { used: u.used, capacity: u.capacity, largest: u.largest, count })
}

impl Service {
    /// Pass 1 of `Apply` for the variant sections: each one that is not
    /// empty decodes, checks (its key map overlay against `model` too,
    /// 2026-11-24), and fits 1024 bytes in its canonical encoding.
    pub(super) fn check_variants(&mut self, sections: &[Staged], model: &Model) -> Result<(), Error> {
        for s in sections {
            let Some(id) = s.section.variant() else { continue };
            let bytes = &self.staging[s.start as usize..(s.start + s.len) as usize];
            if bytes.is_empty() {
                continue;
            }
            decode_variant_into(bytes, &mut self.variant_record).map_err(|e| Error::from_codec(&e))?;
            self.variant_record.check().map_err(|e| variant_error(id, &e))?;
            self.variant_record.check_model(model).map_err(|e| variant_error(id, &e))?;
            let mut n = Count(0);
            if minicbor::encode(&self.variant_record, &mut n).is_err() || n.0 > MAX_VARIANT_LEN {
                return Err(Error::with_text(Code::BadLength));
            }
        }
        Ok(())
    }

    /// The canonical bytes of the staged variant at `range` into `buf`
    /// (pass 1 checked it). Not inlined: its decode stays out of the
    /// frame of `run` on core 1's stack.
    #[inline(never)]
    fn variant_bytes(&mut self, range: core::ops::Range<usize>, buf: &mut [u8]) -> Result<usize, Error> {
        decode_variant_into(&self.staging[range], &mut self.variant_record).map_err(|e| Error::from_codec(&e))?;
        encode_variant(&self.variant_record, buf).map_err(|e| Error::from_codec(&e))
    }

    /// Pass 2 of `Apply` for the variant sections, after the images: each
    /// one goes to the flash at once (an empty one deletes the variant).
    /// A flash failure stops here: the variants before it are written.
    pub(super) async fn apply_variants<S: Storage>(
        &mut self,
        storage: &mut S,
        sections: &[Staged],
        buf: &mut [u8; MAX_SECTION_LEN],
    ) -> Result<(), Error> {
        for s in sections {
            let Some(id) = s.section.variant() else { continue };
            if s.len == 0 {
                storage.remove_variant(id).await.map_err(Error::with_text)?;
                self.variant_hashes.set(id, None);
                self.variant_writes = self.variant_writes.wrapping_add(1);
                continue;
            }
            let n = self.variant_bytes(s.start as usize..(s.start + s.len) as usize, buf)?;
            let bytes = &buf[..n];
            // A failed save leaves the old bytes or none: learn them again.
            self.variant_hashes.set(id, None);
            self.variant_writes = self.variant_writes.wrapping_add(1);
            storage.save_variant(id, bytes).await.map_err(Error::with_text)?;
            self.variant_hashes.set(id, Some(crc32(bytes)));
        }
        Ok(())
    }

    /// `GetSection` of a variant: its bytes into `buf`; 0 for none.
    pub(super) async fn get_variant<S: Storage>(
        &mut self,
        storage: &mut S,
        id: u8,
        buf: &mut [u8],
    ) -> Result<usize, Error> {
        let n = storage.load_variant(id, buf).await.map_err(Error::with_text)?.unwrap_or(0);
        if let Some(b) = buf.get(..n).filter(|b| !b.is_empty()) {
            self.variant_hashes.set(id, Some(crc32(b)));
        }
        Ok(n)
    }

    /// The CRC-32 of the variant `id`, read from the flash if core 1 does
    /// not know it yet. `None`: no such variant, or a read that failed.
    pub(super) async fn learn_hash<S: Storage>(
        &mut self,
        storage: &mut S,
        id: u8,
        buf: &mut [u8; MAX_SECTION_LEN],
    ) -> Option<u32> {
        if let Some(h) = self.variant_hashes.get(id) {
            return Some(h);
        }
        let n = storage.load_variant(id, buf).await.ok()??;
        let h = crc32(buf.get(..n)?);
        self.variant_hashes.set(id, Some(h));
        Some(h)
    }

    /// `ListVariants { first }`: at most [`LIST_ENTRIES`] variants from
    /// `first` on. A variant that core 1 has no hash for is read once.
    pub(super) async fn list_variants<S: Storage>(&mut self, storage: &mut S, first: u8) -> Result<VariantList, Error> {
        let mut list = VariantList { entries: padii_proto::List::new(), next: None, storage: variant_use(storage) };
        let mut buf = [0u8; MAX_SECTION_LEN];
        for id in first..=u8::MAX {
            let Some(len) = storage.variant_len(id) else {
                return Err(err_text(Code::Busy, "the variants area is not open"));
            };
            if len == 0 {
                continue;
            }
            if list.entries.len() == LIST_ENTRIES {
                list.next = Some(id);
                break;
            }
            let hash =
                self.learn_hash(storage, id, &mut buf).await.ok_or_else(|| Error::with_text(Code::ReadFailed))?;
            let _ = list.entries.push(VariantEntry { id, len, hash });
        }
        self.variant_use = list.storage;
        Ok(list)
    }

    /// The active variant of the running profile (the game slot's when
    /// it is set): the pick while it is in the profile's list, else the
    /// default. `None`: a profile with no `variants` list, or the pick
    /// "no variant".
    pub fn active_variant(&self, cfg: &Config) -> Option<u8> {
        let p = self.profile(cfg);
        if !p.uses_variants() {
            return None;
        }
        match self.variant_pick {
            Some(Some(id)) if p.variants.contains(&id) => Some(id),
            Some(None) => None,
            Some(Some(_)) | None => p.default_variant(),
        }
    }

    /// The CRC-32 of the active variant, when core 1 knows it.
    pub fn active_variant_hash(&self, cfg: &Config) -> Option<u32> {
        self.active_variant(cfg).and_then(|id| self.variant_hashes.get(id))
    }

    /// `SelectVariant`: the pick of the running profile, in RAM. `id`
    /// must be in its `variants` list; `None`: no variant.
    pub(super) fn select_variant(&mut self, cfg: &Config, id: Option<u8>) -> Result<(), Error> {
        if let Some(id) = id
            && !self.profile(cfg).variants.contains(&id)
        {
            return Err(err_text(Code::Invalid, "not in the profile's variants"));
        }
        self.variant_pick = Some(id);
        Ok(())
    }

    /// The running profile changed (a switch, the game slot, `Revert`):
    /// its default variant is active again.
    pub(super) fn drop_variant_pick(&mut self) {
        self.variant_pick = None;
    }

    /// The pick for the restart's hand-off: `None` for the profile's
    /// default, `Some(None)` for "no variant".
    pub fn variant_pick(&self) -> Option<Option<u8>> {
        self.variant_pick
    }

    /// The boot after a restart: the pick of the boot before.
    pub fn restore_variant_pick(&mut self, pick: Option<Option<u8>>) {
        self.variant_pick = pick;
    }

    /// The variant layer's pick (stage D): the same as `SelectVariant`,
    /// in RAM. False for an ID that is not in the running profile's list.
    pub fn pick_variant(&mut self, cfg: &Config, id: u8) -> bool {
        self.select_variant(cfg, Some(id)).is_ok()
    }

    /// The two recent variants of the running profile, the last one
    /// first: each one in the profile's list and not the active one.
    pub fn recent_variants(&self, cfg: &Config) -> [Option<u8>; 2] {
        let p = self.profile(cfg);
        let active = self.active_variant(cfg);
        let mut out = [None; 2];
        let shown = self.variant_recent.iter().flatten().filter(|id| p.variants.contains(id) && Some(**id) != active);
        for (o, id) in out.iter_mut().zip(shown) {
            *o = Some(*id);
        }
        out
    }

    /// The running profile's variants for the variant layer and the
    /// Variant page ([`crate::layer::VariantKeys`]). No flash read.
    pub fn variant_keys(&self, cfg: &Config) -> crate::layer::VariantKeys {
        let p = self.profile(cfg);
        let mut v = crate::layer::VariantKeys::NONE;
        for (o, id) in v.ids.iter_mut().zip(&p.variants) {
            *o = *id;
        }
        // At most 128 IDs.
        v.count = u8::try_from(p.variants.len()).unwrap_or(u8::MAX);
        for (o, id) in v.favourites.iter_mut().zip(&p.favourites) {
            *o = Some(*id);
        }
        v.recent = self.recent_variants(cfg);
        v.active = self.active_variant(cfg);
        v.game = self.game.is_some();
        v
    }

    /// Reads into `names` the names of the variants of `ids` that it
    /// does not have yet (a flash read each): the screen's pages need
    /// them. A variant that is not on the pad has no name. A variant
    /// write since the last call clears `names` first.
    pub async fn learn_variant_names<S: Storage>(&mut self, storage: &mut S, ids: &[u8], names: &mut Names) {
        names.sync(self.variant_writes);
        let mut buf = [0u8; MAX_SECTION_LEN];
        for &id in ids.iter().take(NAMES) {
            if names.get(id).is_some() || storage.variant_len(id).is_none_or(|n| n == 0) {
                continue;
            }
            let Ok(Some(n)) = storage.load_variant(id, &mut buf).await else { continue };
            self.learn_name(id, buf.get(..n).unwrap_or(&[]), ids, names);
        }
    }

    /// Decodes a variant's bytes into the service's record and keeps its
    /// name. Not inlined: the decode stays out of the async frame.
    #[inline(never)]
    fn learn_name(&mut self, id: u8, bytes: &[u8], keep: &[u8], names: &mut Names) {
        if decode_variant_into(bytes, &mut self.variant_record).is_ok() {
            names.put(id, &self.variant_record, keep);
        }
    }

    /// After each wake: a change of the active variant puts the one
    /// before it first in the recent list. A change of the running
    /// profile (the slot, the game slot) clears the list. No flash read.
    pub fn note_active_variant(&mut self, cfg: &Config) {
        let source = (self.game.is_some(), cfg.slot);
        let active = self.active_variant(cfg);
        if self.variant_source != Some(source) {
            self.variant_source = Some(source);
            self.variant_recent = [None; 2];
            self.variant_last = active;
            return;
        }
        if active == self.variant_last {
            return;
        }
        if let Some(before) = self.variant_last {
            let keep = |id: &&u8| **id != before && Some(**id) != active;
            let second = self.variant_recent.iter().flatten().find(keep).copied();
            self.variant_recent = [Some(before), second];
        }
        self.variant_last = active;
    }

    /// After each wake of the config service: the variants area's use,
    /// and the active variant's hash when core 1 does not know it (one
    /// flash read). Call it before the config service compares the
    /// running macros: the hash names the variant's macros.
    pub async fn refresh_variants<S: Storage>(&mut self, cfg: &Config, storage: &mut S) {
        self.variant_use = variant_use(storage);
        let Some(id) = self.active_variant(cfg) else { return };
        if self.variant_hashes.get(id).is_some() || storage.variant_len(id).is_none_or(|n| n == 0) {
            return;
        }
        let mut buf = [0u8; MAX_SECTION_LEN];
        let _ = self.learn_hash(storage, id, &mut buf).await;
    }
}
