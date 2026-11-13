//! The game screen's sections (2026-11-06, design §6.8.8): `labels[n]`,
//! `screen[n]` and `splash[n]` of a slot (`SectionRef::Labels(n)`, …) and
//! of the game slot (`SectionRef::GameLabels`, …). The pad needs
//! `Cap::GameScreen`.
//!
//! A write of a stored slot's sections goes to the pad's flash at
//! `Apply`: no `Save`, and a `Revert` does not undo it. The slot must
//! hold a profile after the `Apply` (else `212`). The game slot's
//! sections stay in the pad's RAM until the game slot is cleared.
//!
//! [`Client::restore_images`] is the last step of a restore: the stored
//! slots' images of a backup. The game slot's are never in a backup.

use crate::backup::Backup;
use crate::client::{Client, PadInfo};
use crate::error::ClientError;
use crate::transport::Ep0;
use padii_proto::msg::{Cap, Done, ProfileEntry, SectionRef};
use padii_proto::session::Seq;
use padii_proto::{ImagePart, crc32};

/// The hash of a part's bytes as `ProfileEntry` and `Status` give it:
/// `None` for no part (empty bytes).
pub fn image_hash(bytes: &[u8]) -> Option<u32> {
    (!bytes.is_empty()).then(|| crc32(bytes))
}

/// The image sections of a stored slot, in `ImagePart::ALL` order.
pub fn slot_sections(slot: u8) -> [SectionRef; 3] {
    ImagePart::ALL.map(|p| SectionRef::of_image(p, Some(slot)))
}

/// One slot's images that a restore wrote, or that did not read back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ImageDiff {
    pub section: SectionRef,
    /// The CRC-32 of the file's bytes and of the bytes read back.
    pub file: u32,
    pub read: u32,
}

/// Why the images of a restore failed. The config is saved; the slots
/// before `slot` have their images.
#[derive(Debug)]
pub enum ImageFailure {
    Request { slot: u8, written: usize, error: ClientError },
    Differs { slot: u8, written: usize, diff: ImageDiff },
}

impl<T: Ep0> Client<T> {
    /// Every slot's entry, page by page (`ListProfiles`): the name, the
    /// flag, the content hash and the three image hashes.
    pub fn profile_entries(&mut self, info: &PadInfo) -> Result<Vec<ProfileEntry>, ClientError> {
        let mut out = Vec::new();
        let mut first = 0;
        loop {
            let l = self.list_profiles(info, first)?;
            out.extend(l.entries.iter().cloned());
            match l.next {
                Some(n) if n > first => first = n,
                Some(_) | None => return Ok(out),
            }
        }
    }

    /// The bytes of an image section; empty: no part.
    pub fn get_image(&mut self, info: &PadInfo, seq: &mut Seq, section: SectionRef) -> Result<Vec<u8>, ClientError> {
        if !info.has(Cap::GameScreen) {
            return Err(ClientError::NoCap(Cap::GameScreen));
        }
        Ok(self.get_section(info, seq, section)?.bytes)
    }

    /// Writes image sections in one transaction (an empty one clears its
    /// part). A stored slot's go to the flash at once. With them, the
    /// transaction can hold the slot's profile.
    pub fn put_images(
        &mut self,
        info: &PadInfo,
        seq: &mut Seq,
        sections: &[(SectionRef, &[u8])],
    ) -> Result<Done, ClientError> {
        if !info.has(Cap::GameScreen) {
            return Err(ClientError::NoCap(Cap::GameScreen));
        }
        let config_gen = self.status()?.config_gen;
        self.write(info, seq, config_gen, sections)
    }

    /// The last step of a restore, after its last `Save`: each slot that
    /// the backup holds gets the backup's three image sections (an
    /// absent one is empty: no part). A slot whose hashes are already
    /// the file's is not written. Each written slot reads back as the
    /// file. The slots that it wrote, in order.
    pub fn restore_images(
        &mut self,
        info: &PadInfo,
        seq: &mut Seq,
        b: &Backup,
        mut progress: impl FnMut(u8),
    ) -> Result<Vec<u8>, ImageFailure> {
        let fail = |slot, written, error| ImageFailure::Request { slot, written, error };
        let entries = self.profile_entries(info).map_err(|e| fail(0, 0, e))?;
        let mut written = Vec::new();
        for e in entries.iter().filter(|e| b.holds_profile(e.slot)) {
            let n = e.slot;
            let want = slot_sections(n).map(|s| b.section(s).unwrap_or_default());
            let same = ImagePart::ALL.into_iter().all(|p| e.image_hash(p) == image_hash(want[p.index()]));
            if same {
                continue;
            }
            let parts: Vec<(SectionRef, &[u8])> = slot_sections(n).into_iter().zip(want).collect();
            self.put_images(info, seq, &parts).map_err(|e| fail(n, written.len(), e))?;
            for (s, file) in parts {
                let read = self.get_image(info, seq, s).map_err(|e| fail(n, written.len(), e))?;
                if read != file {
                    let diff = ImageDiff { section: s, file: crc32(file), read: crc32(&read) };
                    return Err(ImageFailure::Differs { slot: n, written: written.len(), diff });
                }
            }
            written.push(n);
            progress(n);
        }
        Ok(written)
    }
}
