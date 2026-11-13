//! The config backup and restore over the channel (M4 part D, design
//! §8.12): [`Client::backup`] reads every config section into a
//! [`Backup`]; [`Client::restore`] writes one back and checks it.
//!
//! **How the restore writes** (builder's choice, waits for the owner):
//!
//! 1. The pad must have no unsaved changes (else [`RestoreError::Unsaved`]).
//! 2. A plan ([`plan`]) puts the writes and the clears in batches. A
//!    batch fits the pad's limits from `Hello`: one transaction
//!    (`staged_sections`, `staging_len`) and the sections that RAM can
//!    hold unsaved (`unsaved_sections`). The order: the LED presets, the
//!    global section, the profile slots, then the clears of the profile
//!    slots and the presets that the backup does not have.
//! 3. Each batch: one `Begin`/`Put`/`Apply` (the pad checks every
//!    section, all or nothing), the clears, a read-back, then `Save`.
//!    Before the last `Save`, the read-back is of the whole config: its
//!    config hash must be the file's.
//!
//!    **The macros** (format 3, 2026-11-10) are config sections: they go
//!    in the batches, after their slot's profile (the same transaction
//!    when it fits). Each slot of the backup whose macros hash on the pad
//!    (`ListProfiles`) is not the file's gets the file's section; a slot
//!    with no macros in the file gets an empty one, which removes the
//!    pad's. A slot that the backup does not have loses its macros with
//!    its `ClearProfile`. A file of format 1 or 2 holds no macros: the
//!    restore leaves the macros of the slots that it writes
//!    ([`Restored::macros_left`]), and the read-back leaves them out.
//! 4. A failure before a `Save` sends `Revert`: RAM is the flash's config
//!    again.
//! 5. After the last `Save`, the images (format 2, 2026-11-06): each
//!    slot of the backup gets its three image sections in one
//!    transaction, which the pad writes to its flash at once, and a
//!    read-back ([`Client::restore_images`]). The config hash check of
//!    step 3 leaves the image sections out. A failure here leaves the
//!    config saved: [`FlashState::Images`].
//!
//!    **The variants** (format 4, 2026-11-11) come before the images,
//!    also after the last `Save`. They are not config: `Apply` writes
//!    them to the flash at once, and `Revert` does not undo them. A
//!    variant plan ([`variant_plan`]) writes each variant of the file
//!    whose hash on the pad (`ListVariants`) is not the file's, and
//!    deletes each variant of the pad that the file does not hold (an
//!    empty section), in transactions that fit the pad's limits. Then
//!    the pad's variant list must be the file's. The plan is made before
//!    the first write, so a plan error writes nothing. A variant may go
//!    before or after the profiles that name it: a missing variant is no
//!    error on the pad. A file of format 1 to 3 holds no variants: the
//!    restore leaves the pad's ([`Restored::variants_left`]). A failure
//!    here leaves the config saved: [`FlashState::Variants`].
//!
//! With one batch (most configs) the restore is all or nothing: the
//! flash keeps the old config until the one `Save`, after the check.
//! With more batches the flash has the earlier batches when a later one
//! fails, so [`RestoreOptions::batches`] must allow it.

use crate::backup::{Backup, Section, config_hash, is_image, is_macros, is_variant};
use crate::client::{Client, PadInfo};
use crate::error::{ClientError, ProtocolError};
use crate::images::ImageFailure;
use crate::transport::Ep0;
use padii_proto::msg::{Cap, SectionRef, SetProfile, status_flags};
use padii_proto::session::Seq;
use padii_proto::{Code, ReadError, Request, crc32};
use std::fmt;

/// When `Hello` does not say (a pad built before 2026-10-28): the most
/// sections in one transaction and the most unsaved sections, kept low.
const OLD_PAD_SECTIONS: usize = 8;

/// How many times the whole config is read again when it changed while
/// it was read.
const READ_AGAIN: usize = 3;

/// The slot that the restore switches to when the active slot must be
/// cleared. Slot 0 always holds a profile (the factory profile).
const SAFE_SLOT: u8 = 0;

/// What the restore may do.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RestoreOptions {
    /// Restore a backup of another board or model. The pad's own checks
    /// still refuse a section that is not valid for its model.
    pub other_model: bool,
    /// Restore in more than one batch when the config is too large for
    /// one: not all or nothing.
    pub batches: bool,
    /// `Save` over a record from a newer firmware (the `302` token).
    pub force: bool,
}

/// The pad's limits for one batch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Limits {
    /// The most sections in one transaction.
    pub staged_sections: usize,
    /// The most bytes in one transaction.
    pub staging_len: usize,
    /// The most sections that RAM holds unsaved (the overlay): the
    /// writes and clears of slots that are not active, and the presets.
    pub unsaved_sections: usize,
}

impl Limits {
    pub fn of(info: &PadInfo) -> Self {
        Self {
            staged_sections: info.staged_sections.map_or(OLD_PAD_SECTIONS, usize::from),
            staging_len: usize::from(info.staging_len),
            unsaved_sections: info.unsaved_sections.map_or(OLD_PAD_SECTIONS, usize::from),
        }
    }
}

/// One batch: one transaction, the clears, then one `Save`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Batch {
    /// The sections that the transaction writes, in order.
    pub writes: Vec<SectionRef>,
    /// The profile slots to clear (`ClearProfile`).
    pub clear_profiles: Vec<u8>,
    /// The LED preset slots to clear (`ClearLedPreset`).
    pub clear_presets: Vec<u8>,
}

impl Batch {
    fn is_empty(&self) -> bool {
        self.writes.is_empty() && self.clear_profiles.is_empty() && self.clear_presets.is_empty()
    }
}

/// What the pad holds before the restore.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct PadSlots {
    /// The active profile slot (after a switch, if one is needed).
    pub active: u8,
    /// The slots that hold a profile.
    pub profiles: Vec<u8>,
    /// The slots that hold an LED preset.
    pub presets: Vec<u8>,
    /// The slots that hold macros, with the hash of their macros
    /// (`ProfileEntry::macros_hash`; 2026-11-10). Empty on a pad with no
    /// `Cap::Macros`.
    pub macros: Vec<(u8, u32)>,
}

impl PadSlots {
    /// The hash of slot `n`'s macros; `None`: no macros.
    pub fn macros_hash(&self, n: u8) -> Option<u32> {
        self.macros.iter().find(|(m, _)| *m == n).map(|(_, h)| *h)
    }
}

/// Why a plan is not possible.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PlanError {
    /// One section is larger than one transaction.
    TooLarge(SectionRef),
    /// A slot that the pad does not have.
    BadSlot(SectionRef),
}

fn holds_profile(b: &Backup, slot: u8) -> bool {
    b.holds_profile(slot)
}

fn holds_preset(b: &Backup, slot: u8) -> bool {
    b.sections.iter().any(|s| s.section == SectionRef::LedPreset(slot))
}

/// The bytes that the restore writes for `s`: the backup's. A slot's
/// macros that the backup lacks are empty (no macros): the plan writes
/// them only for a backup that holds the macros.
fn bytes_of(b: &Backup, s: SectionRef) -> Option<&[u8]> {
    match b.section(s) {
        Some(bytes) => Some(bytes),
        None if is_macros(s) => Some(&[]),
        None => None,
    }
}

/// The macros sections that the restore writes (format 3): each slot of
/// the backup whose macros on the pad are not the file's. Empty for a
/// backup that does not hold the macros.
fn macros_writes(b: &Backup, pad: &PadSlots) -> Vec<SectionRef> {
    if !b.holds_macros {
        return Vec::new();
    }
    let want = |n: u8| b.section(SectionRef::Macros(n)).and_then(crate::images::image_hash);
    b.profile_slots().into_iter().filter(|&n| want(n) != pad.macros_hash(n)).map(SectionRef::Macros).collect()
}

/// The batches that restore `b` on a pad that holds `pad`, within
/// `limits`, and with `slot_count` profile and `preset_count` preset
/// slots. Pure: the tests check it with no pad.
pub fn plan(
    b: &Backup,
    pad: &PadSlots,
    limits: Limits,
    slot_count: u8,
    preset_count: u8,
) -> Result<Vec<Batch>, PlanError> {
    // The write order: the presets first (a profile or the globals can
    // name one; `Apply` checks the names against the presets after it),
    // then the globals, then the profile slots, each with its macros
    // after its profile (the pad takes a slot's macros only when the slot
    // holds a profile, or the same transaction writes it).
    let rank = |s: SectionRef| match s {
        SectionRef::LedPreset(n) => (0, n, 0),
        SectionRef::Global => (1, 0, 0),
        SectionRef::ProfileMeta(n) => (2, n, 0),
        SectionRef::Profile(n) => (2, n, 1),
        SectionRef::Macros(n) => (2, n, 2),
        SectionRef::GameSlot | SectionRef::Model | SectionRef::ModelId => (3, 0, 0),
        SectionRef::GameMacros => (3, 0, 1),
        // Not in the plan: written after the last Save.
        SectionRef::Labels(n) | SectionRef::Screen(n) | SectionRef::Splash(n) => (4, n, 0),
        SectionRef::GameLabels | SectionRef::GameScreen | SectionRef::GameSplash => (4, 0, 0),
        // Not in the plan: written after the last Save (format 4).
        SectionRef::Variant(n) => (5, n, 0),
    };
    // A slot's macros need the slot's profile in the file.
    for s in &b.sections {
        if let SectionRef::Macros(n) = s.section
            && !holds_profile(b, n)
        {
            return Err(PlanError::BadSlot(s.section));
        }
    }
    let config = b.sections.iter().filter(|s| !is_image(s.section) && !is_macros(s.section) && !is_variant(s.section));
    let mut writes: Vec<(SectionRef, usize)> = config.map(|s| (s.section, s.bytes.len())).collect();
    for m in macros_writes(b, pad) {
        writes.push((m, bytes_of(b, m).map_or(0, <[u8]>::len)));
    }
    writes.sort_by_key(|(s, _)| rank(*s));
    // What a section costs in RAM until the save: the active slot and
    // the globals are the running config, the rest goes to the overlay.
    // A slot's macros always go to the overlay, the active slot's too.
    let cost = |s: SectionRef| match s {
        SectionRef::Global => 0,
        SectionRef::ProfileMeta(n) | SectionRef::Profile(n) => usize::from(n != pad.active),
        SectionRef::LedPreset(_) => 1,
        SectionRef::GameSlot | SectionRef::Model | SectionRef::ModelId => 1,
        SectionRef::Macros(_) => 1,
        SectionRef::GameMacros => 0,
        // Never in the overlay.
        SectionRef::Labels(_)
        | SectionRef::Screen(_)
        | SectionRef::Splash(_)
        | SectionRef::GameLabels
        | SectionRef::GameScreen
        | SectionRef::GameSplash
        | SectionRef::Variant(_) => 0,
    };
    let mut out = Vec::new();
    let mut cur = Batch::default();
    let (mut bytes, mut unsaved) = (0usize, 0usize);
    for (section, len) in writes {
        let ok = match section {
            SectionRef::ProfileMeta(n) | SectionRef::Profile(n) | SectionRef::Macros(n) => n < slot_count,
            SectionRef::LedPreset(n) => n < preset_count,
            SectionRef::Global => true,
            SectionRef::GameSlot | SectionRef::Model | SectionRef::ModelId => false,
            SectionRef::GameMacros => false,
            SectionRef::Labels(_)
            | SectionRef::Screen(_)
            | SectionRef::Splash(_)
            | SectionRef::GameLabels
            | SectionRef::GameScreen
            | SectionRef::GameSplash
            | SectionRef::Variant(_) => false,
        };
        if !ok {
            return Err(PlanError::BadSlot(section));
        }
        let c = cost(section);
        if len > limits.staging_len || c > limits.unsaved_sections {
            return Err(PlanError::TooLarge(section));
        }
        if cur.writes.len() + 1 > limits.staged_sections
            || bytes + len > limits.staging_len
            || unsaved + c > limits.unsaved_sections
        {
            out.push(std::mem::take(&mut cur));
            (bytes, unsaved) = (0, 0);
        }
        cur.writes.push(section);
        bytes += len;
        unsaved += c;
    }
    // The clears: two overlay entries for a profile slot (three when it
    // has macros: `ClearProfile` removes them too), one for a preset. The
    // active slot is never cleared (the caller switched).
    let profiles = pad.profiles.iter().copied().filter(|&n| n != pad.active && !holds_profile(b, n));
    for n in profiles {
        let c = 2 + usize::from(pad.macros_hash(n).is_some());
        if unsaved + c > limits.unsaved_sections {
            out.push(std::mem::take(&mut cur));
            unsaved = 0;
        }
        cur.clear_profiles.push(n);
        unsaved += c;
    }
    for n in pad.presets.iter().copied().filter(|&n| !holds_preset(b, n)) {
        if unsaved + 1 > limits.unsaved_sections {
            out.push(std::mem::take(&mut cur));
            unsaved = 0;
        }
        cur.clear_presets.push(n);
        unsaved += 1;
    }
    if !cur.is_empty() || out.is_empty() {
        out.push(cur);
    }
    Ok(out)
}

/// The transactions that restore the variants of `b` (format 4) on a pad
/// whose variants are `pad` (`(id, hash)`, as `ListVariants` gives them),
/// within `limits`: each one a list of IDs, by ID. An ID that the file
/// holds gets the file's bytes; an ID that it does not hold gets an
/// empty section, which deletes the pad's variant. A variant whose hash
/// on the pad is the file's is not written. Empty for a file that does
/// not hold the variants (format 1 to 3). Pure: the tests check it with
/// no pad.
pub fn variant_plan(b: &Backup, pad: &[(u8, u32)], limits: Limits) -> Result<Vec<Vec<u8>>, PlanError> {
    if !b.holds_variants {
        return Ok(Vec::new());
    }
    let on_pad = |id: u8| pad.iter().find(|(n, _)| *n == id).map(|(_, h)| *h);
    let mut ids: Vec<(u8, usize)> =
        b.variants().filter(|(id, bytes)| on_pad(*id) != Some(crc32(bytes))).map(|(id, x)| (id, x.len())).collect();
    ids.extend(pad.iter().filter(|(id, _)| !b.variants().any(|(n, _)| n == *id)).map(|(id, _)| (*id, 0)));
    ids.sort_unstable();
    ids.dedup_by_key(|(id, _)| *id);
    let mut out = Vec::new();
    let mut cur: Vec<u8> = Vec::new();
    let mut bytes = 0usize;
    for (id, len) in ids {
        if len > limits.staging_len {
            return Err(PlanError::TooLarge(SectionRef::Variant(id)));
        }
        if !cur.is_empty() && (cur.len() + 1 > limits.staged_sections || bytes + len > limits.staging_len) {
            out.push(std::mem::take(&mut cur));
            bytes = 0;
        }
        cur.push(id);
        bytes += len;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    Ok(out)
}

/// What the flash holds after a restore that failed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FlashState {
    /// Nothing was saved: the flash keeps the old config.
    Old,
    /// `saved` of `of` batches were saved: the flash holds a mix. Restore
    /// again, or restore a backup taken before.
    Partial { saved: usize, of: usize },
    /// A `Save` did not finish: the flash can hold a part of it.
    Unknown,
    /// Every batch was saved.
    New,
    /// Every batch was saved, and the images of `written` slots of `of`
    /// were written: the slot after them can have its old images, or
    /// none (2026-11-06).
    Images { written: usize, of: usize },
    /// Every batch was saved, and `written` of `of` variant writes and
    /// deletes were done (2026-11-11). The variants after them are the
    /// pad's old ones; the images are not written.
    Variants { written: usize, of: usize },
}

/// Why a restore failed. The pad's flash is in `flash`; `reverted`:
/// the restore sent `Revert` and the pad took it, so RAM is the flash's
/// config again.
#[derive(Debug)]
pub enum RestoreError {
    /// The backup is of another board or model, and
    /// [`RestoreOptions::other_model`] is not set. Nothing was sent.
    OtherModel { file: (String, String), pad: (String, String) },
    /// The pad has unsaved changes: save or revert them first. Nothing
    /// was sent.
    Unsaved,
    /// The config needs this many batches, and [`RestoreOptions::batches`]
    /// is not set. Nothing was written.
    NeedsBatches(usize),
    /// No plan: a section too large for a transaction, or a slot that the
    /// pad does not have. Nothing was written.
    Plan(PlanError),
    /// The backup holds image sections and the pad does not list
    /// `Cap::GameScreen`. Nothing was sent.
    NoGameScreen,
    /// The backup holds a macros section and the pad does not list
    /// `Cap::Macros` (2026-11-10). Nothing was sent: a restore without
    /// the macros would leave the profiles' macro keys with no macros.
    NoMacros,
    /// The backup holds a variant and the pad does not list
    /// `Cap::Variants` (2026-11-11). Nothing was sent.
    NoVariants,
    /// A request failed.
    Failed { error: ClientError, flash: FlashState, reverted: bool },
    /// What the pad holds after the write is not the file's: the section
    /// that differs (its CRC-32s), or the whole config's hashes (`None`).
    Verify { section: Option<SectionRef>, file: u32, read: u32, flash: FlashState, reverted: bool },
}

impl RestoreError {
    /// A stable name for each kind.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::OtherModel { .. } => "other_model",
            Self::Unsaved => "unsaved",
            Self::NeedsBatches(_) => "needs_batches",
            Self::Plan(_) => "plan",
            Self::NoGameScreen => "no_game_screen",
            Self::NoMacros => "no_macros",
            Self::NoVariants => "no_variants",
            Self::Failed { .. } => "failed",
            Self::Verify { .. } => "verify",
        }
    }

    /// What the flash holds now.
    pub fn flash(&self) -> FlashState {
        match self {
            Self::OtherModel { .. }
            | Self::Unsaved
            | Self::NeedsBatches(_)
            | Self::Plan(_)
            | Self::NoGameScreen
            | Self::NoMacros
            | Self::NoVariants => FlashState::Old,
            Self::Failed { flash, .. } | Self::Verify { flash, .. } => *flash,
        }
    }
}

impl fmt::Display for FlashState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Old => f.write_str("the flash keeps the old config"),
            Self::Partial { saved, of } => write!(f, "the flash holds {saved} of {of} batches: a mix"),
            Self::Unknown => f.write_str("a save did not finish: the flash can hold a part of it"),
            Self::New => f.write_str("the flash holds the restored config"),
            Self::Images { written, of } => {
                write!(f, "the config is saved; the images of {written} of {of} slots are written")
            }
            Self::Variants { written, of } => {
                write!(f, "the config is saved; {written} of {of} variant writes are done; no images are written")
            }
        }
    }
}

impl fmt::Display for RestoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ram = |reverted: &bool| if *reverted { "RAM reverted" } else { "RAM not reverted" };
        match self {
            Self::OtherModel { file, pad } => write!(
                f,
                "the backup is of {}/{}, the pad is {}/{}: refused (allow another model to try)",
                file.0, file.1, pad.0, pad.1
            ),
            Self::Unsaved => f.write_str("the pad has unsaved changes: save or revert them first"),
            Self::NeedsBatches(n) => {
                write!(f, "the config needs {n} batches, so the restore is not all or nothing: allow batches to go on")
            }
            Self::Plan(PlanError::TooLarge(s)) => write!(f, "{s:?} is larger than one transaction of the pad"),
            Self::Plan(PlanError::BadSlot(s)) => write!(f, "{s:?}: the pad does not have this slot"),
            Self::NoGameScreen => f.write_str("the backup holds images and the pad has no game screen: refused"),
            Self::NoMacros => f.write_str("the backup holds macros and the pad has no macros: refused"),
            Self::NoVariants => f.write_str("the backup holds variants and the pad has no variants: refused"),
            Self::Failed { error, flash, reverted } => write!(f, "{error} ({flash}; {})", ram(reverted)),
            Self::Verify { section: Some(s), file, read, flash, reverted } => {
                write!(f, "{s:?} reads back as {read:#010x}, the file has {file:#010x} ({flash}; {})", ram(reverted))
            }
            Self::Verify { section: None, file, read, flash, reverted } => write!(
                f,
                "the config hash reads back as {read:#010x}, the file has {file:#010x} ({flash}; {})",
                ram(reverted)
            ),
        }
    }
}

impl std::error::Error for RestoreError {}

/// What a restore did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Restored {
    /// The config hash read back: the file's.
    pub config_hash: u32,
    /// The batches (1: all or nothing).
    pub batches: usize,
    /// The active slot was not in the backup: the restore switched from
    /// it to slot 0 before it cleared it.
    pub switched_from: Option<u8>,
    pub cleared_profiles: Vec<u8>,
    pub cleared_presets: Vec<u8>,
    /// The pad's model data is not the backup's (another firmware).
    pub model_data_differs: bool,
    /// The backup is of another board or model.
    pub other_model: bool,
    /// A `Save` overwrote a newer firmware's record.
    pub forced: bool,
    /// The slots whose images the restore wrote (a slot whose images
    /// were already the file's is not written).
    pub image_slots: Vec<u8>,
    /// The slots whose macros the restore wrote or removed (format 3; a
    /// slot whose macros were already the file's is not written).
    pub macros_slots: Vec<u8>,
    /// The backup holds no macros (format 1 or 2) and the pad has
    /// `Cap::Macros`: the macros of the slots that the restore wrote are
    /// the pad's, as before the restore.
    pub macros_left: bool,
    /// The variants that the restore wrote (format 4; a variant that was
    /// already the file's is not written).
    pub variants_written: Vec<u8>,
    /// The variants of the pad that the file does not hold: deleted.
    pub variants_deleted: Vec<u8>,
    /// The backup holds no variants (format 1 to 3) and the pad has
    /// `Cap::Variants`: the pad's variants stay as they were.
    pub variants_left: bool,
}

/// A step of the restore, for a progress display.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Progress {
    /// The restore switched to slot 0 from this slot.
    Switched { from: u8 },
    /// A batch is live in RAM (its transaction and clears).
    Applied { batch: usize, of: usize },
    /// A batch is in the flash.
    Saved { batch: usize, of: usize },
    /// A slot's images are in the flash.
    Images { slot: u8 },
    /// `done` of `of` variant writes and deletes are in the flash.
    Variants { done: usize, of: usize },
}

/// The board and model that a backup and a pad name: the same pair, or
/// not. The model data's hash is information only (design §8.12).
pub fn same_model(b: &Backup, info: &PadInfo) -> bool {
    b.board == info.board && b.model_id == info.model_id
}

impl<T: Ep0> Client<T> {
    /// Every slot from 0 that holds a profile (`ListProfiles`, page by page).
    fn profile_slots(&mut self, info: &PadInfo) -> Result<Vec<u8>, ClientError> {
        let mut out = Vec::new();
        let mut first = 0;
        loop {
            let l = self.list_profiles(info, first)?;
            out.extend(l.entries.iter().map(|e| e.slot));
            match l.next {
                Some(n) if n > first => first = n,
                Some(_) | None => return Ok(out),
            }
        }
    }

    /// Every slot from 0 that holds an LED preset; none when the pad has
    /// no presets.
    fn preset_slots(&mut self, info: &PadInfo) -> Result<Vec<u8>, ClientError> {
        let mut out = Vec::new();
        if !info.has(Cap::LedPresets) {
            return Ok(out);
        }
        let mut first = 0;
        loop {
            let l = self.list_led_presets(info, first)?;
            out.extend(l.entries.iter().map(|e| e.slot));
            match l.next {
                Some(n) if n > first => first = n,
                Some(_) | None => return Ok(out),
            }
        }
    }

    /// The config sections once: the globals, each slot that holds a
    /// profile (its name and flag, its content, with `Cap::GameScreen`
    /// its images, with `Cap::Macros` its macros), each LED preset. An
    /// empty section (no part, no macros) is not in the list.
    fn read_sections(&mut self, info: &PadInfo, seq: &mut Seq) -> Result<Vec<Section>, ClientError> {
        let mut refs = vec![SectionRef::Global];
        for n in self.profile_slots(info)? {
            refs.extend([SectionRef::ProfileMeta(n), SectionRef::Profile(n)]);
            if info.has(Cap::GameScreen) {
                refs.extend(crate::images::slot_sections(n));
            }
            if info.has(Cap::Macros) {
                refs.push(SectionRef::Macros(n));
            }
        }
        refs.extend(self.preset_slots(info)?.into_iter().map(SectionRef::LedPreset));
        let mut out = Vec::new();
        for section in refs {
            let bytes = self.get_section(info, seq, section)?.bytes;
            if !bytes.is_empty() {
                out.push(Section { section, bytes });
            }
        }
        crate::backup::sort_canonical(&mut out);
        Ok(out)
    }

    /// The whole config as the pad runs it (RAM, so unsaved changes too),
    /// in the canonical order. Read again when `config_gen` changed
    /// while it was read; after [`READ_AGAIN`] tries the error is
    /// `ReadError::Changed` on the global section.
    pub fn read_config(&mut self, info: &PadInfo, seq: &mut Seq) -> Result<Vec<Section>, ClientError> {
        for _ in 0..READ_AGAIN {
            let before = self.status()?.config_gen;
            let sections = self.read_sections(info, seq)?;
            if self.status()?.config_gen == before {
                return Ok(sections);
            }
        }
        Err(ProtocolError::Section { section: SectionRef::Global, error: ReadError::Changed }.into())
    }

    /// A config backup of the pad: [`Client::read_config`] with the pad's
    /// board, model and build. With `Cap::Variants` it holds the variants
    /// too (format 4), else with `Cap::Macros` the macros (format 3),
    /// else it is format 1 or 2.
    pub fn backup(&mut self, info: &PadInfo, seq: &mut Seq) -> Result<Backup, ClientError> {
        let sections = self.read_config(info, seq)?;
        let mut sections = sections;
        let variants = info.has(Cap::Variants);
        if variants {
            // Not config: read after the config, each one by its ID.
            for e in self.all_variants(info, seq)? {
                let bytes = self.get_variant(info, seq, e.id)?;
                if !bytes.is_empty() {
                    sections.push(Section { section: SectionRef::Variant(e.id), bytes });
                }
            }
        }
        let mut b = Backup::new(&info.board, &info.model_id, info.model_hash, &info.build_id, sections);
        b.holds_macros = info.has(Cap::Macros) || variants;
        b.holds_variants = variants;
        Ok(b)
    }

    /// Writes `b` to the pad and checks it (the module doc has the
    /// steps). On success the pad's flash holds the backup's config and
    /// its config hash is the file's.
    pub fn restore(
        &mut self,
        info: &PadInfo,
        seq: &mut Seq,
        b: &Backup,
        opts: RestoreOptions,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<Restored, RestoreError> {
        let other_model = !same_model(b, info);
        if other_model && !opts.other_model {
            return Err(RestoreError::OtherModel {
                file: (b.board.clone(), b.model_id.clone()),
                pad: (info.board.clone(), info.model_id.clone()),
            });
        }
        let failed = |error| RestoreError::Failed { error, flash: FlashState::Old, reverted: false };
        if b.sections.iter().any(|s| is_image(s.section)) && !info.has(Cap::GameScreen) {
            return Err(RestoreError::NoGameScreen);
        }
        if b.sections.iter().any(|s| is_macros(s.section)) && !info.has(Cap::Macros) {
            return Err(RestoreError::NoMacros);
        }
        let has_variants = info.has(Cap::Variants);
        if b.variants().next().is_some() && !has_variants {
            return Err(RestoreError::NoVariants);
        }
        let status = self.status().map_err(failed)?;
        if status.flags & status_flags::UNSAVED != 0 {
            return Err(RestoreError::Unsaved);
        }
        let entries = self.profile_entries(info).map_err(failed)?;
        let mut pad = PadSlots {
            active: status.profile,
            profiles: entries.iter().map(|e| e.slot).collect(),
            presets: self.preset_slots(info).map_err(failed)?,
            macros: entries.iter().filter_map(|e| Some((e.slot, e.macros_hash?))).collect(),
        };
        let switch = !holds_profile(b, pad.active) && pad.active != SAFE_SLOT;
        let target = if switch { SAFE_SLOT } else { pad.active };
        let at_target = PadSlots { active: target, ..pad.clone() };
        let batches = plan(b, &at_target, Limits::of(info), info.slot_count, info.led_preset_count)
            .map_err(RestoreError::Plan)?;
        if batches.len() > 1 && !opts.batches {
            return Err(RestoreError::NeedsBatches(batches.len()));
        }
        // The variants' plan before any write: a plan error writes nothing.
        let check_variants = b.holds_variants && has_variants;
        let pad_variants: Vec<(u8, u32)> = if check_variants {
            self.all_variants(info, seq).map_err(failed)?.iter().map(|e| (e.id, e.hash)).collect()
        } else {
            Vec::new()
        };
        let variant_batches = variant_plan(b, &pad_variants, Limits::of(info)).map_err(RestoreError::Plan)?;
        let mut switched_from = None;
        if switch {
            let req = Request::SetProfile(SetProfile { slot: SAFE_SLOT, persist: false, confirm: None });
            self.call(info.token, seq, &req).map_err(failed)?;
            switched_from = Some(pad.active);
            progress(Progress::Switched { from: pad.active });
            pad.active = SAFE_SLOT;
        }
        let mut run = Run { saved: 0, of: batches.len(), forced: false };
        for (i, batch) in batches.iter().enumerate() {
            let last = i + 1 == batches.len();
            if let Err(e) = self.apply_batch(info, seq, b, batch) {
                return Err(self.fail(info, seq, &run, e));
            }
            progress(Progress::Applied { batch: i + 1, of: run.of });
            let checked = if last { self.check_all(info, seq, b) } else { self.check_batch(info, seq, b, batch) };
            if let Err(e) = checked {
                return Err(self.fail(info, seq, &run, e));
            }
            match self.save_with(info, seq, opts.force) {
                Ok(forced) => run.forced |= forced,
                Err(e) => {
                    // `302` refuses before it writes; anything else may
                    // have written a part.
                    let refused = matches!(&e, ClientError::Refused(r) if r.code() == Some(Code::NewerConfig));
                    if !refused {
                        return Err(RestoreError::Failed { error: e, flash: FlashState::Unknown, reverted: false });
                    }
                    return Err(self.fail(info, seq, &run, Failure::Request(e)));
                }
            }
            run.saved += 1;
            progress(Progress::Saved { batch: i + 1, of: run.of });
        }
        if check_variants {
            self.restore_variants(info, seq, b, &variant_batches, progress)?;
        }
        let (variants_written, variants_deleted): (Vec<u8>, Vec<u8>) =
            variant_batches.iter().flatten().partition(|&&id| b.section(SectionRef::Variant(id)).is_some());
        let mut image_slots = Vec::new();
        if info.has(Cap::GameScreen) {
            let of = b.sections.iter().filter(|s| matches!(s.section, SectionRef::Profile(_))).count();
            let images = self.restore_images(info, seq, b, |slot| progress(Progress::Images { slot }));
            image_slots = images.map_err(|f| match f {
                ImageFailure::Request { written, error, .. } => {
                    RestoreError::Failed { error, flash: FlashState::Images { written, of }, reverted: false }
                }
                ImageFailure::Differs { written, diff, .. } => RestoreError::Verify {
                    section: Some(diff.section),
                    file: diff.file,
                    read: diff.read,
                    flash: FlashState::Images { written, of },
                    reverted: false,
                },
            })?;
        }
        let clears = |f: fn(&Batch) -> &Vec<u8>| batches.iter().flat_map(|x| f(x).iter().copied()).collect();
        let macros_slots = batches
            .iter()
            .flat_map(|x| &x.writes)
            .filter_map(|s| if let SectionRef::Macros(n) = s { Some(*n) } else { None })
            .collect();
        Ok(Restored {
            config_hash: b.config_hash,
            batches: batches.len(),
            switched_from,
            cleared_profiles: clears(|x| &x.clear_profiles),
            cleared_presets: clears(|x| &x.clear_presets),
            model_data_differs: b.model_hash != info.model_hash,
            other_model,
            forced: run.forced,
            image_slots,
            macros_slots,
            macros_left: !b.holds_macros && info.has(Cap::Macros),
            variants_written,
            variants_deleted,
            variants_left: !b.holds_variants && has_variants,
        })
    }

    /// The variants' transactions of [`variant_plan`], each one saved at
    /// once by the pad; then the pad's variant list must be the file's.
    fn restore_variants(
        &mut self,
        info: &PadInfo,
        seq: &mut Seq,
        b: &Backup,
        batches: &[Vec<u8>],
        progress: &mut dyn FnMut(Progress),
    ) -> Result<(), RestoreError> {
        let of = batches.iter().map(Vec::len).sum();
        let mut written = 0;
        let failed = |error, written| RestoreError::Failed {
            error,
            flash: FlashState::Variants { written, of },
            reverted: false,
        };
        for batch in batches {
            let gen_now = self.status().map_err(|e| failed(e, written))?.config_gen;
            let list: Vec<(u8, &[u8])> =
                batch.iter().map(|&id| (id, b.section(SectionRef::Variant(id)).unwrap_or(&[]))).collect();
            self.put_variants(info, seq, gen_now, &list).map_err(|e| failed(e, written))?;
            written += batch.len();
            progress(Progress::Variants { done: written, of });
        }
        let read = self.all_variants(info, seq).map_err(|e| failed(e, written))?;
        let file_of = |id: u8| b.section(SectionRef::Variant(id)).map(crc32);
        let pad_of = |id: u8| read.iter().find(|e| e.id == id).map(|e| e.hash);
        if let Some(id) = (0..=u8::MAX).find(|&id| file_of(id) != pad_of(id)) {
            return Err(RestoreError::Verify {
                section: Some(SectionRef::Variant(id)),
                file: file_of(id).unwrap_or_else(|| crc32(&[])),
                read: pad_of(id).unwrap_or_else(|| crc32(&[])),
                flash: FlashState::Variants { written, of },
                reverted: false,
            });
        }
        Ok(())
    }

    /// One batch live in RAM: its transaction, then its clears.
    fn apply_batch(&mut self, info: &PadInfo, seq: &mut Seq, b: &Backup, batch: &Batch) -> Result<(), Failure> {
        if !batch.writes.is_empty() {
            let gen_now = self.status()?.config_gen;
            let mut sections = Vec::new();
            for s in &batch.writes {
                // The plan took each write from the backup.
                let bytes = bytes_of(b, *s).ok_or(Failure::Missing(*s))?;
                sections.push((*s, bytes));
            }
            self.write(info, seq, gen_now, &sections)?;
        }
        for &slot in &batch.clear_profiles {
            self.clear_profile(info, seq, slot)?;
        }
        for &slot in &batch.clear_presets {
            self.clear_led_preset(info, seq, slot)?;
        }
        Ok(())
    }

    /// The batch's sections read back as the file has them, and its
    /// cleared slots empty.
    fn check_batch(&mut self, info: &PadInfo, seq: &mut Seq, b: &Backup, batch: &Batch) -> Result<(), Failure> {
        for &s in &batch.writes {
            let file = bytes_of(b, s).ok_or(Failure::Missing(s))?;
            let read = self.get_section(info, seq, s)?.bytes;
            if read != file {
                return Err(Failure::Differs { section: Some(s), file: crc32(file), read: crc32(&read) });
            }
        }
        let cleared = batch.clear_profiles.iter().flat_map(|&n| [SectionRef::ProfileMeta(n), SectionRef::Profile(n)]);
        let macros = info.has(Cap::Macros);
        let cleared_macros = batch.clear_profiles.iter().filter(|_| macros).map(|&n| SectionRef::Macros(n));
        let presets = batch.clear_presets.iter().map(|&n| SectionRef::LedPreset(n));
        for s in cleared.chain(cleared_macros).chain(presets) {
            let read = self.get_section(info, seq, s)?.bytes;
            if !read.is_empty() {
                return Err(Failure::Differs { section: Some(s), file: crc32(&[]), read: crc32(&read) });
            }
        }
        Ok(())
    }

    /// The whole config read back gives the file's config hash. The
    /// image sections are not in this check: they are written after the
    /// last `Save` (a file with images: the hash of its other sections).
    /// Nor are the pad's macros when the file holds none (format 1 or 2).
    fn check_all(&mut self, info: &PadInfo, seq: &mut Seq, b: &Backup) -> Result<(), Failure> {
        let mut read = self.read_config(info, seq)?;
        read.retain(|s| !is_image(s.section) && (b.holds_macros || !is_macros(s.section)));
        let read = config_hash(&read);
        let file = config_hash(&b.config_sections());
        if read != file {
            return Err(Failure::Differs { section: None, file, read });
        }
        Ok(())
    }

    /// `Save`; with `force`, again with the token of a `302`. `true`:
    /// it overwrote a newer firmware's record.
    fn save_with(&mut self, info: &PadInfo, seq: &mut Seq, force: bool) -> Result<bool, ClientError> {
        match self.save(info, seq, None) {
            Ok(_) => Ok(false),
            Err(ClientError::Refused(e)) if force && e.code() == Some(Code::NewerConfig) => {
                let Some(t) = e.confirm_token else { return Err(ClientError::Refused(e)) };
                self.save(info, seq, Some(t)).map(|_| true)
            }
            Err(e) => Err(e),
        }
    }

    /// A failure before a `Save`: `Revert`, and the error with what the
    /// flash holds.
    fn fail(&mut self, info: &PadInfo, seq: &mut Seq, run: &Run, f: Failure) -> RestoreError {
        let reverted = self.revert(info, seq).is_ok();
        let flash = if run.saved == 0 { FlashState::Old } else { FlashState::Partial { saved: run.saved, of: run.of } };
        match f {
            Failure::Request(error) => RestoreError::Failed { error, flash, reverted },
            Failure::Missing(s) => RestoreError::Plan(PlanError::BadSlot(s)),
            Failure::Differs { section, file, read } => RestoreError::Verify { section, file, read, flash, reverted },
        }
    }
}

/// The batches saved so far.
struct Run {
    saved: usize,
    of: usize,
    forced: bool,
}

/// A failed step of a batch, before its `Save`.
enum Failure {
    Request(ClientError),
    /// The plan named a section that the backup does not have (a bug).
    Missing(SectionRef),
    Differs {
        section: Option<SectionRef>,
        file: u32,
        read: u32,
    },
}

impl From<ClientError> for Failure {
    fn from(e: ClientError) -> Self {
        Self::Request(e)
    }
}
