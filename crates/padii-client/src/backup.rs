//! The config backup file (M4 part D, design §8.12): every config
//! section that the channel gives, in one CBOR file, with what the
//! restore checks. The spec is `config-backup.cddl` (next to this
//! crate's `Cargo.toml`); the golden fixture is
//! `tests/fixtures/config-backup-v1.cbor`.
//!
//! A config backup is not a flash backup: it holds the config sections
//! only, as the channel reads and writes them, and a restore goes
//! through the pad's own checks.
//!
//! **The config hash** is the CRC-32 of the preferred CBOR encoding
//! (RFC 8949 §4.1: definite lengths, shortest integers) of the sections
//! array, in the canonical order ([`canonical_order`]). The file keeps
//! it; [`config_hash`] computes it again from the sections, so a host
//! that encodes the file another way gets the same hash.
//!
//! **Format 2** (2026-11-06) adds the game screen's sections of the
//! stored slots (`labels[n]`, `screen[n]`, `splash[n]`). A file with
//! none of them is format 1, as before, so an older reader reads it.
//!
//! **Format 3** (2026-11-10) adds the macros of the stored slots
//! (`macros[n]`). A format 3 file holds the macros of every slot that it
//! holds: a slot with no `macros[n]` section has no macros, and a
//! restore removes the pad's. A file of format 1 or 2 says nothing about
//! the macros: a restore leaves the pad's. A pad with no `Cap::Macros`
//! gives a file of format 1 or 2, as before.
//!
//! **Format 4** (2026-11-11) adds the variants (`[0x72, id]`). A format 4
//! file holds every variant of the pad: a restore writes each variant
//! that is not the file's, and deletes each variant of the pad that the
//! file does not hold. A file of format 1 to 3 says nothing about the
//! variants: a restore leaves the pad's. A format 4 file holds the macros
//! too, as format 3. A pad with no `Cap::Variants` gives a file of format
//! 1 to 3, as before. This crate reads the four formats.

use padii_proto::crc32;
use padii_proto::msg::SectionRef;
use std::fmt;

/// The first field of the file: what it is.
pub const MAGIC: &str = "PADP config";
/// The newest format version that this crate writes and reads: a file
/// that holds the variants of the pad (2026-11-11).
pub const FORMAT: u16 = 4;
/// The format of a file that holds the macros of its slots and no
/// variants (2026-11-10).
pub const FORMAT_V3: u16 = 3;
/// The format of a file with image sections and no macros (2026-11-06).
pub const FORMAT_V2: u16 = 2;
/// The format of a file with no image sections and no macros (and of
/// every file before 2026-11-06).
pub const FORMAT_V1: u16 = 1;
/// The CDDL spec of the file. Its `section-ref` rule is padii-proto's
/// ([`padii_proto::CDDL`]): validate against both, joined.
pub const CDDL: &str = include_str!("../config-backup.cddl");

/// One config section: its reference and its bytes, as `GetSection`
/// gives them (a padii-config record).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Section {
    pub section: SectionRef,
    pub bytes: Vec<u8>,
}

/// A config backup: the pad's config sections and what the restore
/// checks against the target pad.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Backup {
    /// The board's ID (Hello's `board`).
    pub board: String,
    /// The model's ID (Hello's `model_id`). The restore refuses another
    /// model unless the host asks for it.
    pub model_id: String,
    /// The CRC-32 of the model data (Hello's `model_hash`). Information:
    /// another firmware can change the model data of the same model.
    pub model_hash: u32,
    /// The firmware build that wrote the sections (Hello's `build_id`).
    /// Information only.
    pub build_id: String,
    /// [`config_hash`] of `sections`.
    pub config_hash: u32,
    /// The sections, in the canonical order.
    pub sections: Vec<Section>,
    /// The file holds the macros of each slot that it holds (format 3,
    /// 2026-11-10): a slot with no macros section has no macros. False:
    /// the file says nothing about the macros (format 1 or 2).
    pub holds_macros: bool,
    /// The file holds every variant of the pad (format 4, 2026-11-11): a
    /// variant that it does not hold is not on the pad. False: the file
    /// says nothing about the variants (format 1 to 3).
    pub holds_variants: bool,
}

/// Why a file is not a config backup that this crate can use.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum FileError {
    /// The bytes are not the CBOR of the spec: the byte offset and what
    /// the decoder said (debug text, not stable).
    Decode { at: usize, what: String },
    /// The first field is not [`MAGIC`].
    Magic,
    /// Another format version: the file's.
    Format(u64),
    /// A field that the format needs is not there: its index.
    Missing(u8),
    /// A section that a backup cannot hold (the game slot, the model
    /// data, the model ID), one that is there two times, a macros
    /// section in a file of format 1 or 2, or a variant in a file of
    /// format 1 to 3.
    BadSection(SectionRef),
    /// The sections do not give the file's config hash: the file is
    /// damaged.
    Hash { file: u32, sections: u32 },
}

impl FileError {
    /// A stable name for each kind.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Decode { .. } => "decode",
            Self::Magic => "magic",
            Self::Format(_) => "format",
            Self::Missing(_) => "missing",
            Self::BadSection(_) => "bad_section",
            Self::Hash { .. } => "hash",
        }
    }
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Decode { at, what } => write!(f, "not a config backup: CBOR at byte {at}: {what}"),
            Self::Magic => write!(f, "not a config backup: the first field is not {MAGIC:?}"),
            Self::Format(v) => write!(f, "config backup format {v}; this tool reads formats {FORMAT_V1} to {FORMAT}"),
            Self::Missing(i) => write!(f, "the config backup has no field {i}"),
            Self::BadSection(s) => {
                write!(f, "the config backup holds {s:?}, which a backup cannot hold or holds twice")
            }
            Self::Hash { file, sections } => {
                write!(f, "the config backup is damaged: its hash is {file:#010x}, its sections give {sections:#010x}")
            }
        }
    }
}

impl std::error::Error for FileError {}

/// The field indexes of the file's map.
mod field {
    pub const MAGIC: u8 = 0;
    pub const FORMAT: u8 = 1;
    pub const BOARD: u8 = 2;
    pub const MODEL_ID: u8 = 3;
    pub const MODEL_HASH: u8 = 4;
    pub const BUILD_ID: u8 = 5;
    pub const CONFIG_HASH: u8 = 6;
    pub const SECTIONS: u8 = 7;
}

/// A section's place in the canonical order: by code, then by slot.
/// `None`: a section that a backup does not hold.
pub fn canonical_order(s: SectionRef) -> Option<(u8, u8)> {
    match s {
        SectionRef::Global => Some((0, 0)),
        SectionRef::ProfileMeta(n) => Some((1, n)),
        SectionRef::Profile(n) => Some((2, n)),
        SectionRef::LedPreset(n) => Some((6, n)),
        // Format 2: a stored slot's game screen.
        SectionRef::Labels(n) => Some((0x40, n)),
        SectionRef::Screen(n) => Some((0x50, n)),
        SectionRef::Splash(n) => Some((0x60, n)),
        // Format 3 (2026-11-10): a stored slot's macros.
        SectionRef::Macros(n) => Some((0x70, n)),
        // RAM only, read only, and fixed by the build (design §8.12).
        SectionRef::GameSlot
        | SectionRef::GameMacros
        | SectionRef::Model
        | SectionRef::ModelId
        | SectionRef::GameLabels
        | SectionRef::GameScreen
        | SectionRef::GameSplash => None,
        // Format 4 (2026-11-11): the variants, by ID.
        SectionRef::Variant(n) => Some((0x72, n)),
    }
}

/// A section that a backup holds.
pub fn in_backup(s: SectionRef) -> bool {
    canonical_order(s).is_some()
}

/// A game screen section (format 2): the restore writes it after the
/// config, outside the config's `Save`.
pub fn is_image(s: SectionRef) -> bool {
    s.image().is_some()
}

/// A stored slot's macros section (format 3): a config section, which
/// the restore writes in its batches, before a `Save`.
pub fn is_macros(s: SectionRef) -> bool {
    matches!(s, SectionRef::Macros(_))
}

/// A variant (format 4): not a config section. The restore writes it
/// after the config's last `Save`, and the pad saves it at once.
pub fn is_variant(s: SectionRef) -> bool {
    matches!(s, SectionRef::Variant(_))
}

type Enc = minicbor::Encoder<Vec<u8>>;

/// A write to a `Vec` cannot fail (`Infallible`), and the values here
/// (integers, text, bytes, padii-proto's derived `SectionRef`) make no
/// other encode error.
fn done<T>(r: Result<T, minicbor::encode::Error<core::convert::Infallible>>) -> T {
    r.expect("a write to a Vec cannot fail, and these values make no other encode error")
}

fn encode_sections(e: &mut Enc, sections: &[Section]) {
    done(e.array(sections.len() as u64));
    for s in sections {
        done(e.map(2));
        done(e.u8(0));
        done(e.encode(s.section));
        done(e.u8(1));
        done(e.bytes(&s.bytes));
    }
}

/// The config hash of `sections`: the CRC-32 of their array's preferred
/// CBOR encoding, in the order given.
pub fn config_hash(sections: &[Section]) -> u32 {
    let mut e = Enc::new(Vec::new());
    encode_sections(&mut e, sections);
    crc32(e.writer())
}

/// Sorts `sections` into the canonical order. Sections that a backup
/// does not hold go last.
pub fn sort_canonical(sections: &mut [Section]) {
    sections.sort_by_key(|s| canonical_order(s.section).unwrap_or((u8::MAX, u8::MAX)));
}

impl Backup {
    /// A backup of `sections` (sorted here) with their config hash. It
    /// holds the macros ([`Backup::holds_macros`]) when a section is a
    /// macros section, and the variants ([`Backup::holds_variants`]) when
    /// a section is a variant; [`crate::Client::backup`] sets both from
    /// the pad's `Cap::Macros` and `Cap::Variants`.
    pub fn new(board: &str, model_id: &str, model_hash: u32, build_id: &str, mut sections: Vec<Section>) -> Self {
        sort_canonical(&mut sections);
        let holds_variants = sections.iter().any(|s| is_variant(s.section));
        let holds_macros = holds_variants || sections.iter().any(|s| is_macros(s.section));
        Self {
            board: board.into(),
            model_id: model_id.into(),
            model_hash,
            build_id: build_id.into(),
            config_hash: config_hash(&sections),
            sections,
            holds_macros,
            holds_variants,
        }
    }

    /// The format of the file: [`FORMAT`] when it holds the variants (or
    /// a variant), else [`FORMAT_V3`] when it holds the macros (or a
    /// macros section), else [`FORMAT_V2`] with image sections, else
    /// [`FORMAT_V1`].
    pub fn format(&self) -> u16 {
        if self.holds_variants || self.sections.iter().any(|s| is_variant(s.section)) {
            FORMAT
        } else if self.holds_macros || self.sections.iter().any(|s| is_macros(s.section)) {
            FORMAT_V3
        } else if self.sections.iter().any(|s| is_image(s.section)) {
            FORMAT_V2
        } else {
            FORMAT_V1
        }
    }

    /// The sections that are not images or variants: the config that
    /// `Save` writes (the macros too).
    pub fn config_sections(&self) -> Vec<Section> {
        self.sections.iter().filter(|s| !is_image(s.section) && !is_variant(s.section)).cloned().collect()
    }

    /// The variants that the file holds (format 4): each ID and its bytes,
    /// by ID.
    pub fn variants(&self) -> impl Iterator<Item = (u8, &[u8])> {
        self.sections
            .iter()
            .filter_map(|s| if let SectionRef::Variant(id) = s.section { Some((id, s.bytes.as_slice())) } else { None })
    }

    /// The backup holds slot `n`'s profile (its name or its content).
    pub fn holds_profile(&self, n: u8) -> bool {
        self.sections.iter().any(|s| matches!(s.section, SectionRef::ProfileMeta(m) | SectionRef::Profile(m) if m == n))
    }

    /// The file's bytes (preferred CBOR, fields in index order).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut e = Enc::new(Vec::new());
        done(e.map(8));
        done(e.u8(field::MAGIC));
        done(e.str(MAGIC));
        done(e.u8(field::FORMAT));
        done(e.u16(self.format()));
        done(e.u8(field::BOARD));
        done(e.str(&self.board));
        done(e.u8(field::MODEL_ID));
        done(e.str(&self.model_id));
        done(e.u8(field::MODEL_HASH));
        done(e.u32(self.model_hash));
        done(e.u8(field::BUILD_ID));
        done(e.str(&self.build_id));
        done(e.u8(field::CONFIG_HASH));
        done(e.u32(self.config_hash));
        done(e.u8(field::SECTIONS));
        encode_sections(&mut e, &self.sections);
        e.into_writer()
    }

    /// Reads a file and checks it: the magic, the format, every field
    /// it needs, the sections (each one a backup can hold, once, in any
    /// order: sorted here), and the config hash. A field index that this
    /// format does not know is skipped (a later minor change).
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, FileError> {
        let mut d = minicbor::Decoder::new(bytes);
        let bad = |d: &minicbor::Decoder<'_>, e: minicbor::decode::Error| FileError::Decode {
            at: d.position(),
            what: e.to_string(),
        };
        let n = d
            .map()
            .map_err(|e| bad(&d, e))?
            .ok_or(FileError::Decode { at: 0, what: "an indefinite-length map".into() })?;
        let (mut magic, mut format, mut board, mut model_id) = (None, None, None, None);
        let (mut model_hash, mut build_id, mut hash, mut sections) = (None, None, None, None);
        for _ in 0..n {
            let key = d.u64().map_err(|e| bad(&d, e))?;
            match key {
                0 => magic = Some(d.str().map_err(|e| bad(&d, e))? == MAGIC),
                1 => format = Some(d.u64().map_err(|e| bad(&d, e))?),
                2 => board = Some(d.str().map_err(|e| bad(&d, e))?.to_string()),
                3 => model_id = Some(d.str().map_err(|e| bad(&d, e))?.to_string()),
                4 => model_hash = Some(d.u32().map_err(|e| bad(&d, e))?),
                5 => build_id = Some(d.str().map_err(|e| bad(&d, e))?.to_string()),
                6 => hash = Some(d.u32().map_err(|e| bad(&d, e))?),
                7 => sections = Some(decode_sections(&mut d)?),
                _ => d.skip().map_err(|e| bad(&d, e))?,
            }
        }
        if d.position() != bytes.len() {
            return Err(FileError::Decode { at: d.position(), what: "bytes after the map".into() });
        }
        match magic {
            Some(true) => {}
            Some(false) => return Err(FileError::Magic),
            None => return Err(FileError::Missing(field::MAGIC)),
        }
        let format = format.ok_or(FileError::Missing(field::FORMAT))?;
        if !(u64::from(FORMAT_V1)..=u64::from(FORMAT)).contains(&format) {
            return Err(FileError::Format(format));
        }
        let holds_macros = format >= u64::from(FORMAT_V3);
        let holds_variants = format >= u64::from(FORMAT);
        let mut sections = sections.ok_or(FileError::Missing(field::SECTIONS))?;
        let refused =
            |s: &Section| (!holds_macros && is_macros(s.section)) || (!holds_variants && is_variant(s.section));
        if let Some(s) = sections.iter().find(|s| refused(s)) {
            return Err(FileError::BadSection(s.section));
        }
        sort_canonical(&mut sections);
        for w in sections.windows(2) {
            if w[0].section == w[1].section {
                return Err(FileError::BadSection(w[0].section));
            }
        }
        let file = hash.ok_or(FileError::Missing(field::CONFIG_HASH))?;
        let got = config_hash(&sections);
        if got != file {
            return Err(FileError::Hash { file, sections: got });
        }
        Ok(Self {
            board: board.ok_or(FileError::Missing(field::BOARD))?,
            model_id: model_id.ok_or(FileError::Missing(field::MODEL_ID))?,
            model_hash: model_hash.ok_or(FileError::Missing(field::MODEL_HASH))?,
            build_id: build_id.ok_or(FileError::Missing(field::BUILD_ID))?,
            config_hash: file,
            sections,
            holds_macros,
            holds_variants,
        })
    }

    /// The section `s`, if the backup holds it.
    pub fn section(&self, s: SectionRef) -> Option<&[u8]> {
        self.sections.iter().find(|x| x.section == s).map(|x| x.bytes.as_slice())
    }

    /// The profile slots that the backup holds, in order, once each.
    pub fn profile_slots(&self) -> Vec<u8> {
        let mut out: Vec<u8> = self
            .sections
            .iter()
            .filter_map(|s| {
                if let SectionRef::ProfileMeta(n) | SectionRef::Profile(n) = s.section { Some(n) } else { None }
            })
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

fn decode_sections(d: &mut minicbor::Decoder<'_>) -> Result<Vec<Section>, FileError> {
    let bad = |d: &minicbor::Decoder<'_>, e: minicbor::decode::Error| FileError::Decode {
        at: d.position(),
        what: e.to_string(),
    };
    let n = d
        .array()
        .map_err(|e| bad(d, e))?
        .ok_or(FileError::Decode { at: d.position(), what: "an indefinite-length array".into() })?;
    let mut out = Vec::new();
    for _ in 0..n {
        let m = d
            .map()
            .map_err(|e| bad(d, e))?
            .ok_or(FileError::Decode { at: d.position(), what: "an indefinite-length map".into() })?;
        let (mut section, mut bytes) = (None, None);
        for _ in 0..m {
            match d.u64().map_err(|e| bad(d, e))? {
                0 => section = Some(d.decode::<SectionRef>().map_err(|e| bad(d, e))?),
                1 => bytes = Some(d.bytes().map_err(|e| bad(d, e))?.to_vec()),
                _ => d.skip().map_err(|e| bad(d, e))?,
            }
        }
        let section = section.ok_or(FileError::Missing(0))?;
        if !in_backup(section) {
            return Err(FileError::BadSection(section));
        }
        out.push(Section { section, bytes: bytes.ok_or(FileError::Missing(1))? });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_canonical_order_is_by_code_then_slot() {
        let mut s: Vec<Section> = [
            SectionRef::LedPreset(0),
            SectionRef::Profile(1),
            SectionRef::ProfileMeta(3),
            SectionRef::Global,
            SectionRef::ProfileMeta(1),
        ]
        .into_iter()
        .map(|section| Section { section, bytes: vec![0xA0] })
        .collect();
        sort_canonical(&mut s);
        let order: Vec<_> = s.iter().map(|s| s.section).collect();
        assert_eq!(
            order,
            [
                SectionRef::Global,
                SectionRef::ProfileMeta(1),
                SectionRef::ProfileMeta(3),
                SectionRef::Profile(1),
                SectionRef::LedPreset(0)
            ]
        );
    }

    #[test]
    fn a_backup_never_holds_the_runtime_sections() {
        let game = [SectionRef::GameLabels, SectionRef::GameScreen, SectionRef::GameSplash];
        for s in [SectionRef::GameSlot, SectionRef::Model, SectionRef::ModelId].into_iter().chain(game) {
            assert!(!in_backup(s), "{s:?}");
        }
    }

    #[test]
    fn images_sort_after_the_config_and_make_format_2() {
        let mk = |s: &[SectionRef]| -> Vec<Section> {
            s.iter().map(|&section| Section { section, bytes: vec![0xA0] }).collect()
        };
        let all = [SectionRef::Splash(0), SectionRef::Labels(1), SectionRef::Profile(1), SectionRef::Screen(0)];
        let b = Backup::new("b", "m", 0, "x", mk(&all));
        let order: Vec<_> = b.sections.iter().map(|s| s.section).collect();
        assert_eq!(
            order,
            [SectionRef::Profile(1), SectionRef::Labels(1), SectionRef::Screen(0), SectionRef::Splash(0)]
        );
        assert_eq!(b.format(), FORMAT_V2);
        assert_eq!(Backup::from_bytes(&b.to_bytes()).unwrap(), b);
        assert_eq!(b.config_sections().len(), 1);
        assert_eq!(Backup::new("b", "m", 0, "x", mk(&[SectionRef::Global])).format(), FORMAT_V1);
    }
}
