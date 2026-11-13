//! The game screen's sections on the channel (design §6.8.8, decisions
//! 2026-11-06): `labels[n]`, `screen[n]` and `splash[n]` of the 16 slots
//! (`[0x40, n]`, `[0x50, n]`, `[0x60, n]`) and of the game slot (`[0x41]`,
//! `[0x51]`, `[0x61]`).
//!
//! - **A stored slot's** go to the image region at `Apply`
//!   ([`Storage::write_images`]: `images::write` on the pad), outside
//!   `Save` and `Revert`, and never into the overlay (16 × 2.4 KB of RAM).
//!   A slot must hold a profile after the `Apply`. The `Save` of a
//!   cleared slot clears its images; a `Revert` clears the images of a
//!   slot that it empties. A profile write never changes them.
//! - **The game slot's** stay in RAM ([`GameImages`], 2.4 KB in the
//!   service's static). Every clear of the game slot clears them, and the
//!   restart hand-off does not carry them.
//! - **The checks** (pass 1 of `Apply`, [`check_image`]): the labels
//!   decode and pass padii-screen's `check_labels`; each image of the
//!   screen part has its length; the splash is 0 or 1024 bytes.
//!
//! The pad stores the bytes as the host sent them: the hash of a part is
//! the CRC-32 of its bytes (`ProfileEntry`, `StatusReply`).

use super::{Config, Service, Staged, Storage, err_text, slot_ok};
use crate::game_view::{action_place, label_font};
use padii_config::crc::crc32;
use padii_config::images::{self, MAX_ACTIONS, SPLASH_LEN};
use padii_config::{ImagePart, MAX_PROFILES};
use padii_proto::error::{Code, Error};
use padii_proto::msg::SectionRef;
use padii_screen::game::{Action, LabelError};

/// The game slot's three sections, in RAM.
pub struct GameImages {
    labels: heapless::Vec<u8, { images::MAX_LABELS_LEN }>,
    screen: heapless::Vec<u8, { images::MAX_SCREEN_LEN }>,
    splash: heapless::Vec<u8, SPLASH_LEN>,
    /// One up at each change: the screen copies the parts when it moves.
    generation: u32,
}

impl GameImages {
    pub const fn new() -> Self {
        Self { labels: heapless::Vec::new(), screen: heapless::Vec::new(), splash: heapless::Vec::new(), generation: 0 }
    }

    /// The count of changes ([`set`](Self::set), a [`clear`](Self::clear)
    /// of a part): the game screen redraws from a new copy when it moves.
    pub fn generation(&self) -> u32 {
        self.generation
    }

    /// The bytes of a part (empty: none).
    pub fn part(&self, part: ImagePart) -> &[u8] {
        match part {
            ImagePart::Labels => &self.labels,
            ImagePart::Screen => &self.screen,
            ImagePart::Splash => &self.splash,
        }
    }

    /// Sets a part; `bytes` passed [`check_image`], so they fit.
    pub fn set(&mut self, part: ImagePart, bytes: &[u8]) -> Result<(), Error> {
        self.generation = self.generation.wrapping_add(1);
        let r = match part {
            ImagePart::Labels => self.labels.clear_and_copy(bytes),
            ImagePart::Screen => self.screen.clear_and_copy(bytes),
            ImagePart::Splash => self.splash.clear_and_copy(bytes),
        };
        r.map_err(|()| Error::with_text(Code::BadLength))
    }

    /// Makes this a copy of `other`, its generation too (the screen's
    /// copy, `screen/game.rs`): in place, with no 2.4 KB temporary.
    pub fn copy_from(&mut self, other: &GameImages) {
        // The same capacities: each copy fits.
        let _ = self.labels.clear_and_copy(&other.labels);
        let _ = self.screen.clear_and_copy(&other.screen);
        let _ = self.splash.clear_and_copy(&other.splash);
        self.generation = other.generation;
    }

    /// No part.
    pub fn clear(&mut self) {
        if ImagePart::ALL.iter().any(|&p| !self.part(p).is_empty()) {
            self.generation = self.generation.wrapping_add(1);
        }
        self.labels.clear();
        self.screen.clear();
        self.splash.clear();
    }

    /// The CRC-32 of each part (`None`: none), in [`ImagePart::ALL`] order.
    pub fn hashes(&self) -> [Option<u32>; 3] {
        ImagePart::ALL.map(|p| hash_of(self.part(p)))
    }
}

impl Default for GameImages {
    fn default() -> Self {
        Self::new()
    }
}

/// The hash of a part's bytes: `None` for an empty one.
pub fn hash_of(bytes: &[u8]) -> Option<u32> {
    (!bytes.is_empty()).then(|| crc32(bytes))
}

trait ClearAndCopy {
    fn clear_and_copy(&mut self, bytes: &[u8]) -> Result<(), ()>;
}

impl<const N: usize> ClearAndCopy for heapless::Vec<u8, N> {
    fn clear_and_copy(&mut self, bytes: &[u8]) -> Result<(), ()> {
        self.clear();
        self.extend_from_slice(bytes).map_err(|_| ())
    }
}

/// The path of a section in an error: `labels[3]`, `game.labels`.
fn path(section: SectionRef, rest: core::fmt::Arguments<'_>) -> padii_proto::FieldPath {
    use core::fmt::Write as _;
    let mut s = heapless::String::<{ padii_proto::error::PATH_LEN }>::new();
    let _ = match section.image() {
        Some((part, Some(n))) => write!(s, "{}[{n}]", part.name()),
        Some((part, None)) => write!(s, "game.{}", part.name()),
        None => Ok(()),
    };
    let _ = s.write_fmt(rest);
    padii_config::WireText::Ok(s)
}

/// An error with a text and the path of `section` (and `rest`).
fn invalid(code: Code, section: SectionRef, rest: core::fmt::Arguments<'_>, text: core::fmt::Arguments<'_>) -> Error {
    use core::fmt::Write as _;
    let mut t = heapless::String::<{ padii_proto::error::TEXT_LEN }>::new();
    let _ = t.write_fmt(text);
    Error { text: Some(padii_config::WireText::Ok(t)), path: Some(path(section, rest)), ..Error::new(code) }
}

/// The index of the action that a label error names.
const fn error_action(e: LabelError) -> Option<u8> {
    match e {
        LabelError::TooMany | LabelError::TooManyOnScreen | LabelError::NoRoom | LabelError::NoFont => None,
        LabelError::NotAscii(i)
        | LabelError::NotCapital(i)
        | LabelError::TooTall(i)
        | LabelError::TooWide(i)
        | LabelError::NoShort(i)
        | LabelError::LongTooLong(i)
        | LabelError::NoLong(i)
        | LabelError::NoPosition(i)
        | LabelError::OutOfArea(i)
        | LabelError::Overlap(_, i)
        | LabelError::SameInput(_, i) => Some(i),
    }
}

/// The labels decode, and pass padii-screen's checks.
fn check_labels(section: SectionRef, bytes: &[u8]) -> Result<(), Error> {
    let rec = images::decode_labels(bytes).map_err(|e| Error::from_codec(&e))?;
    let font = match rec.font_code() {
        Ok(f) => f.map(label_font),
        Err(c) => return Err(invalid(Code::UnknownCode, section, format_args!(".font"), format_args!("font {c}"))),
    };
    let mut actions: heapless::Vec<Action<'_>, MAX_ACTIONS> = heapless::Vec::new();
    for (i, a) in rec.actions.iter().enumerate() {
        let Some(p) = a.place() else {
            let msg = format_args!("x and y: both, none, or x 255 alone");
            return Err(invalid(Code::Invalid, section, format_args!(".actions[{i}]"), msg));
        };
        // At most MAX_ACTIONS: the decode refuses more.
        let _ = actions.push(Action { input: a.input, place: action_place(p), short: a.short, long: a.long });
    }
    padii_screen::game::check_labels(font, &actions).map_err(|e| match error_action(e) {
        Some(i) => invalid(Code::Invalid, section, format_args!(".actions[{i}]"), format_args!("{e:?}")),
        None => invalid(Code::Invalid, section, format_args!(""), format_args!("{e:?}")),
    })
}

/// Pass 1 of `Apply` for an image section: it decodes and validates. An
/// empty section (no part) always passes.
pub(super) fn check_image(section: SectionRef, part: ImagePart, bytes: &[u8]) -> Result<(), Error> {
    if bytes.is_empty() {
        return Ok(());
    }
    match part {
        ImagePart::Labels => check_labels(section, bytes),
        ImagePart::Screen => {
            let rec = images::decode_screen(bytes).map_err(|e| Error::from_codec(&e))?;
            match rec.bad_image() {
                None => Ok(()),
                Some(name) => {
                    Err(invalid(Code::Invalid, section, format_args!(".{name}"), format_args!("{name}: wrong length")))
                }
            }
        }
        ImagePart::Splash if bytes.len() == SPLASH_LEN => Ok(()),
        ImagePart::Splash => Err(Error::with_text(Code::BadLength)),
    }
}

/// The hashes of a stored slot's three parts, in [`ImagePart::ALL`] order.
pub(super) fn stored_hashes<S: Storage>(storage: &mut S, slot: u8) -> [Option<u32>; 3] {
    ImagePart::ALL.map(|p| storage.image_hash(slot, p))
}

/// The image region of the host tests and vpad, in RAM: the same rules
/// as the pad's (`images.rs`), with no flash.
#[cfg(not(target_os = "none"))]
pub struct RamImages {
    slots: [[heapless::Vec<u8, { images::MAX_LABELS_LEN }>; 3]; padii_config::MAX_PROFILES],
    /// The writes and clears so far: a test sees the flash work.
    pub writes: u32,
    /// The variants area (2026-11-11), in RAM too.
    pub variants: RamVariants,
}

/// The variants area of the host tests and vpad, in RAM: at most
/// [`RAM_VARIANTS`] variants, with the use of the pad's area
/// (`padii_store::VARIANT_PAGES`).
#[cfg(not(target_os = "none"))]
pub struct RamVariants {
    variants: heapless::Vec<(u8, heapless::Vec<u8, { padii_store::MAX_VALUE }>), RAM_VARIANTS>,
    /// The saves and deletes so far.
    pub writes: u32,
}

/// The variants that [`RamVariants`] holds: more than one page of
/// `ListVariants`.
#[cfg(not(target_os = "none"))]
pub const RAM_VARIANTS: usize = 64;

#[cfg(not(target_os = "none"))]
impl RamVariants {
    pub const fn new() -> Self {
        Self { variants: heapless::Vec::new(), writes: 0 }
    }

    pub fn get(&self, id: u8) -> Option<&[u8]> {
        self.variants.iter().find(|(k, _)| *k == id).map(|(_, v)| v.as_slice())
    }

    pub fn load(&self, id: u8, out: &mut [u8]) -> Result<Option<usize>, Code> {
        let Some(b) = self.get(id) else { return Ok(None) };
        out.get_mut(..b.len()).ok_or(Code::ReadFailed)?.copy_from_slice(b);
        Ok(Some(b.len()))
    }

    pub fn save(&mut self, id: u8, bytes: &[u8]) -> Result<(), Code> {
        let v = heapless::Vec::from_slice(bytes).map_err(|_| Code::BadLength)?;
        let others = self.variants.iter().filter(|(k, _)| *k != id).map(|(_, v)| v.len());
        let u = padii_store::Usage::of_pages(padii_store::VARIANT_PAGES, others.chain([bytes.len()]));
        if u.used > u.capacity {
            return Err(Code::StorageFull);
        }
        self.remove(id);
        self.variants.push((id, v)).map_err(|_| Code::StorageFull)?;
        Ok(())
    }

    pub fn remove(&mut self, id: u8) {
        self.variants.retain(|(k, _)| *k != id);
        self.writes += 1;
    }

    pub fn len(&self, id: u8) -> u16 {
        // At most MAX_VALUE (1024).
        self.get(id).map_or(0, |b| u16::try_from(b.len()).unwrap_or(u16::MAX))
    }

    pub fn usage(&self) -> (padii_store::Usage, u16) {
        let u = padii_store::Usage::of_pages(padii_store::VARIANT_PAGES, self.variants.iter().map(|(_, v)| v.len()));
        // At most RAM_VARIANTS.
        (u, u16::try_from(self.variants.len()).unwrap_or(u16::MAX))
    }
}

#[cfg(not(target_os = "none"))]
impl Default for RamVariants {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(target_os = "none"))]
impl RamImages {
    pub const fn new() -> Self {
        Self {
            slots: [const { [const { heapless::Vec::new() }; 3] }; padii_config::MAX_PROFILES],
            writes: 0,
            variants: RamVariants::new(),
        }
    }

    pub fn part(&self, slot: u8, part: ImagePart) -> Option<&[u8]> {
        let b = self.slots.get(usize::from(slot))?.get(part.index())?;
        (!b.is_empty()).then_some(b.as_slice())
    }

    pub fn image(&self, slot: u8, part: ImagePart, out: &mut [u8]) -> Option<usize> {
        let b = self.part(slot, part)?;
        out.get_mut(..b.len())?.copy_from_slice(b);
        Some(b.len())
    }

    pub fn hash(&self, slot: u8, part: ImagePart) -> Option<u32> {
        self.part(slot, part).map(crc32)
    }

    pub fn write(&mut self, slot: u8, parts: [Option<&[u8]>; 3]) -> Result<(), Code> {
        let s = self.slots.get_mut(usize::from(slot)).ok_or(Code::BadSlot)?;
        for (p, b) in ImagePart::ALL.into_iter().zip(parts) {
            if let Some(b) = b {
                if b.len() > p.max_len() {
                    return Err(Code::BadLength);
                }
                s[p.index()].clear_and_copy(b).map_err(|()| Code::BadLength)?;
            }
        }
        self.writes += 1;
        Ok(())
    }

    pub fn erase_all(&mut self) {
        for s in &mut self.slots {
            for p in s {
                p.clear();
            }
        }
        self.variants = RamVariants::new();
    }
}

#[cfg(not(target_os = "none"))]
impl Default for RamImages {
    fn default() -> Self {
        Self::new()
    }
}

impl Service {
    /// The hashes of `slot`'s images, from the storage: at boot and after
    /// each write.
    pub(super) fn refresh_images<S: Storage>(&mut self, storage: &mut S, slot: u8) {
        if let Some(h) = self.image_hashes.get_mut(usize::from(slot)) {
            *h = stored_hashes(storage, slot);
        }
    }

    /// The hashes of a slot's images (`None`: no such part).
    pub(super) fn image_hashes(&self, slot: u8) -> [Option<u32>; 3] {
        self.image_hashes.get(usize::from(slot)).copied().unwrap_or([None; 3])
    }

    /// The game slot's images, for the game screen (step 4).
    pub fn game_images(&self) -> &GameImages {
        &self.game_images
    }

    /// `GetSection` of an image section: its bytes into `buf`; 0 for no
    /// part.
    pub(super) async fn get_image<S: Storage>(
        &self,
        storage: &mut S,
        part: ImagePart,
        slot: Option<u8>,
        buf: &mut [u8],
    ) -> Result<usize, Error> {
        let Some(n) = slot else {
            let b = self.game_images.part(part);
            buf.get_mut(..b.len()).ok_or_else(|| Error::with_text(Code::TooLarge))?.copy_from_slice(b);
            return Ok(b.len());
        };
        slot_ok(n, MAX_PROFILES)?;
        Ok(storage.image(n, part, buf).await.unwrap_or(0))
    }

    /// Pass 1 of `Apply` for the image sections: each one checks, and its
    /// slot holds a profile after the `Apply` (the game slot is set).
    pub(super) fn check_images(&self, cfg: &Config, sections: &[Staged]) -> Result<(), Error> {
        for s in sections {
            let Some((part, slot)) = s.section.image() else { continue };
            check_image(s.section, part, &self.staging[s.start as usize..(s.start + s.len) as usize])?;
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

    /// The first step of pass 2 of `Apply`: a stored slot's image
    /// sections go to the flash, one write for each slot (its other parts
    /// stay); the game slot's to RAM. A transaction with the game slot's
    /// profile clears the game slot's other parts. A flash failure stops
    /// here: the slots before it are written.
    pub(super) async fn apply_images<S: Storage>(&mut self, storage: &mut S, sections: &[Staged]) -> Result<(), Error> {
        let mut written = 0u32;
        for s in sections {
            let Some((_, Some(n))) = s.section.image() else { continue };
            if written & (1 << n) != 0 {
                continue;
            }
            written |= 1 << n;
            let mut parts: [Option<&[u8]>; 3] = [None; 3];
            for t in sections {
                if let Some((p, Some(m))) = t.section.image()
                    && m == n
                {
                    parts[p.index()] = Some(&self.staging[t.start as usize..(t.start + t.len) as usize]);
                }
            }
            storage.write_images(n, parts).await.map_err(Error::with_text)?;
            self.refresh_images(storage, n);
        }
        // A new game slot profile drops the old game's images; the parts
        // that come with it are set below (2026-11-06, with gamepadii).
        if sections.iter().any(|s| s.section == SectionRef::GameSlot) {
            self.game_images.clear();
        }
        for s in sections {
            let Some((p, None)) = s.section.image() else { continue };
            self.game_images.set(p, &self.staging[s.start as usize..(s.start + s.len) as usize])?;
        }
        Ok(())
    }

    /// Clears `slot`'s images when it has some: the `Save` of a cleared
    /// slot, a `Revert` that empties a slot.
    pub(super) async fn clear_images<S: Storage>(&mut self, storage: &mut S, slot: u8) -> Result<(), Error> {
        if self.image_hashes(slot).iter().all(Option::is_none) {
            return Ok(());
        }
        let r = storage.write_images(slot, [Some(&[]); 3]).await;
        self.refresh_images(storage, slot);
        r.map_err(Error::with_text)
    }
}
