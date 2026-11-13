//! A host's side of `GetSection`: [`SectionReader`] joins the parts of a
//! section into the caller's buffer, and checks that they belong
//! together: the same `total`, `crc` and `config_gen` in every part, each
//! part at the offset after the last one, and the CRC-32 of the whole.

use crate::msg::{GetSection, SectionData, SectionRef};
use core::fmt;
use padii_config::crc::crc32;

/// Why a part was not taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReadError {
    /// A part of another section.
    OtherSection,
    /// Not at the offset after the last part ([`SectionReader::next`]
    /// says which).
    BadOffset,
    /// `total`, `crc` or `config_gen` differ from the first part's: the
    /// section changed between two parts. The reader has started over;
    /// read again from offset 0.
    Changed,
    /// More bytes than `total`, or a `total` over the caller's buffer.
    TooLong,
    /// The joined bytes do not match `crc`. The reader has started over.
    BadCrc,
    /// A part with no bytes before the end: the pad would answer the same
    /// again. The reader has started over.
    Empty,
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OtherSection => "a part of another section",
            Self::BadOffset => "a part out of order",
            Self::Changed => "the section changed while it was read",
            Self::TooLong => "the section is longer than its total or the buffer",
            Self::BadCrc => "the section's CRC-32 does not match",
            Self::Empty => "an empty part before the end",
        })
    }
}

impl core::error::Error for ReadError {}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Head {
    total: u16,
    crc: u32,
    config_gen: u32,
}

/// Joins the `SectionData` parts of one section.
///
/// ```text
/// let mut r = SectionReader::new(SectionRef::Profile(3), &mut buf);
/// while let Some(req) = r.next() {
///     let data = /* send GetSection req, collect its SectionData */;
///     r.push(&data)?; // on Changed or BadCrc: the loop starts over
/// }
/// let bytes = r.bytes().unwrap();
/// ```
pub struct SectionReader<'b> {
    section: SectionRef,
    buf: &'b mut [u8],
    len: usize,
    head: Option<Head>,
    done: bool,
}

impl<'b> SectionReader<'b> {
    /// `buf` holds the whole section: padii-config's `MAX_SECTION_LEN` for
    /// a config section, `model::MAX_MODEL_DATA_LEN` for the model data.
    pub fn new(section: SectionRef, buf: &'b mut [u8]) -> Self {
        Self { section, buf, len: 0, head: None, done: false }
    }

    /// Starts over: the next part asked for is at offset 0.
    pub fn reset(&mut self) {
        self.len = 0;
        self.head = None;
        self.done = false;
    }

    /// The `GetSection` to send next; `None` once the section is whole.
    #[allow(clippy::should_implement_trait, reason = "borrows, not an iterator")]
    #[allow(
        clippy::cast_possible_truncation,
        reason = "len is at most the section's total, and a section is at most MAX_SECTION_LEN"
    )]
    pub fn next(&self) -> Option<GetSection> {
        (!self.done).then_some(GetSection { section: self.section, offset: self.len as u16 })
    }

    /// Takes one part. `Ok(true)` when the section is whole and its CRC
    /// matches.
    pub fn push(&mut self, d: &SectionData<'_>) -> Result<bool, ReadError> {
        if d.section != self.section {
            return Err(ReadError::OtherSection);
        }
        if self.done || d.offset as usize != self.len {
            return Err(ReadError::BadOffset);
        }
        let head = Head { total: d.total, crc: d.crc, config_gen: d.config_gen };
        match self.head {
            None if head.total as usize > self.buf.len() => return Err(ReadError::TooLong),
            None => self.head = Some(head),
            Some(h) if h != head => {
                self.reset();
                return Err(ReadError::Changed);
            }
            Some(_) => {}
        }
        let end = self.len + d.bytes.len();
        if end > head.total as usize {
            self.reset();
            return Err(ReadError::TooLong);
        }
        self.buf[self.len..end].copy_from_slice(d.bytes);
        self.len = end;
        if self.len < head.total as usize {
            if d.bytes.is_empty() {
                self.reset();
                return Err(ReadError::Empty);
            }
            return Ok(false);
        }
        if crc32(&self.buf[..self.len]) != head.crc {
            self.reset();
            return Err(ReadError::BadCrc);
        }
        self.done = true;
        Ok(true)
    }

    /// The whole section, once [`Self::push`] said so. An empty slot is
    /// `Some(&[])`.
    pub fn bytes(&self) -> Option<&[u8]> {
        self.done.then(|| &self.buf[..self.len])
    }

    /// The `config_gen` that every part had.
    pub fn config_gen(&self) -> Option<u32> {
        self.head.map(|h| h.config_gen)
    }

    /// The section's CRC-32 (for a preset, its `LedPresetEntry::hash`).
    pub fn crc(&self) -> Option<u32> {
        self.head.map(|h| h.crc)
    }
}
