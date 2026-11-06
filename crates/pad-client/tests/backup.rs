//! The config backup file against its golden fixture
//! (`tests/fixtures/config-backup-v1.cbor`). The fixture's bytes were
//! written by hand from `config-backup.cddl` (the annotated hex below),
//! not by the code under test; its config hash is zlib's CRC-32 of the
//! sections array's bytes. Then the file checks (a damaged file, another
//! format, the sections a backup cannot hold) and the restore's plan.

use pad_client::backup::{self, CDDL, FORMAT, FORMAT_V1, MAGIC};
use pad_client::restore::{Batch, Limits, PadSlots, PlanError, plan};
use pad_client::{Backup, FileError, Section};
use pad_proto::msg::SectionRef;

/// The fixture, field by field (preferred CBOR, RFC 8949 §4.1).
const GOLDEN_HEX: &str = "
    A8                                  # map(8)
    00 6B 50414450 20 636F6E666967      # 0: \"PADP config\"
    01 01                               # 1: format 1
    02 6E 686175746534322D636F736D6F78  # 2: \"haute42-cosmox\"
    03 6B 686175746534322D733136        # 3: \"haute42-s16\"
    04 1A 12345678                      # 4: model hash
    05 67 61626331323334                # 5: \"abc1234\"
    06 1A E8B89850                      # 6: config hash
    07 83                               # 7: array(3)
       A2 00 8100   01 41 A0            #   {0: [0],    1: h'A0'}
       A2 00 820100 01 43 A10001        #   {0: [1, 0], 1: h'A10001'}
       A2 00 820602 01 41 A0            #   {0: [6, 2], 1: h'A0'}
";

/// Where the sections array starts in the fixture.
const SECTIONS_AT: usize = 67;
/// zlib's CRC-32 of the fixture's sections array.
const GOLDEN_HASH: u32 = 0xE8B8_9850;

fn hex(s: &str) -> Vec<u8> {
    let digits: String =
        s.lines().map(|l| l.split('#').next().unwrap_or("")).collect::<String>().split_whitespace().collect();
    (0..digits.len()).step_by(2).map(|i| u8::from_str_radix(&digits[i..i + 2], 16).unwrap()).collect()
}

fn fixture() -> Vec<u8> {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/config-backup-v1.cbor");
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn sec(section: SectionRef, bytes: &[u8]) -> Section {
    Section { section, bytes: bytes.to_vec() }
}

fn golden() -> Backup {
    Backup {
        board: "haute42-cosmox".into(),
        model_id: "haute42-s16".into(),
        model_hash: 0x1234_5678,
        build_id: "abc1234".into(),
        config_hash: GOLDEN_HASH,
        sections: vec![
            sec(SectionRef::Global, &[0xA0]),
            sec(SectionRef::ProfileMeta(0), &[0xA1, 0x00, 0x01]),
            sec(SectionRef::LedPreset(2), &[0xA0]),
        ],
    }
}

#[test]
fn the_fixture_is_the_annotated_hex() {
    let f = fixture();
    assert_eq!(f, hex(GOLDEN_HEX));
    assert_eq!(f[SECTIONS_AT], 0x83, "the sections array starts here");
}

#[test]
fn the_config_hash_is_the_crc_of_the_sections_array() {
    let f = fixture();
    assert_eq!(pad_proto::crc32(&f[SECTIONS_AT..]), GOLDEN_HASH);
    assert_eq!(backup::config_hash(&golden().sections), GOLDEN_HASH);
}

#[test]
fn a_backup_encodes_as_the_fixture() {
    assert_eq!(golden().to_bytes(), fixture());
    assert_eq!(MAGIC, "PADP config");
    assert_eq!((FORMAT_V1, FORMAT), (1, 2));
}

/// Format 2 (2026-11-06): a file with an image section. Written by hand
/// as the format 1 fixture; the hash is zlib's CRC-32 of the array.
const GOLDEN_V2_HEX: &str = "
    A8                                  # map(8)
    00 6B 50414450 20 636F6E666967      # 0: \"PADP config\"
    01 02                               # 1: format 2
    02 6E 686175746534322D636F736D6F78  # 2: \"haute42-cosmox\"
    03 6B 686175746534322D733136        # 3: \"haute42-s16\"
    04 1A 12345678                      # 4: model hash
    05 67 61626331323334                # 5: \"abc1234\"
    06 1A FBFBE5C3                      # 6: config hash
    07 83                               # 7: array(3)
       A2 00 8100     01 41 A0          #   {0: [0],       1: h'A0'}
       A2 00 820100   01 43 A10001      #   {0: [1, 0],    1: h'A10001'}
       A2 00 82184000 01 41 A0          #   {0: [0x40, 0], 1: h'A0'}
";

fn golden_v2() -> Backup {
    Backup {
        board: "haute42-cosmox".into(),
        model_id: "haute42-s16".into(),
        model_hash: 0x1234_5678,
        build_id: "abc1234".into(),
        config_hash: 0xFBFB_E5C3,
        sections: vec![
            sec(SectionRef::Global, &[0xA0]),
            sec(SectionRef::ProfileMeta(0), &[0xA1, 0x00, 0x01]),
            sec(SectionRef::Labels(0), &[0xA0]),
        ],
    }
}

#[test]
fn a_backup_with_images_is_format_2() {
    let f = hex(GOLDEN_V2_HEX);
    assert_eq!(golden_v2().to_bytes(), f);
    assert_eq!(Backup::from_bytes(&f).unwrap(), golden_v2());
    let spec = format!("{CDDL}\n{}", pad_proto::CDDL);
    cddl::validate_cbor_from_slice(&spec, &f, None).unwrap();
    // The game slot's images are never in a backup.
    let mut g = golden_v2();
    g.sections[2].section = SectionRef::GameLabels;
    g.config_hash = backup::config_hash(&g.sections);
    assert_eq!(Backup::from_bytes(&g.to_bytes()), Err(FileError::BadSection(SectionRef::GameLabels)));
}

#[test]
fn the_fixture_decodes() {
    assert_eq!(Backup::from_bytes(&fixture()).unwrap(), golden());
}

#[test]
fn new_sorts_the_sections_and_hashes_them() {
    let mut g = golden();
    g.sections.reverse();
    let b = Backup::new("haute42-cosmox", "haute42-s16", 0x1234_5678, "abc1234", g.sections);
    assert_eq!(b, golden());
}

#[test]
fn the_fixture_validates_against_the_cddl() {
    let spec = format!("{CDDL}\n{}", pad_proto::CDDL);
    cddl::validate_cbor_from_slice(&spec, &fixture(), None).unwrap();
    // The first rule of the file is the backup's.
    assert!(CDDL.lines().find(|l| l.contains(" = ")).unwrap().starts_with("config-backup = "));
}

#[test]
fn a_damaged_section_fails_the_hash() {
    let mut f = fixture();
    let last = f.len() - 1;
    f[last] = 0xA1;
    assert_eq!(
        Backup::from_bytes(&f),
        Err(FileError::Hash {
            file: GOLDEN_HASH,
            sections: {
                let mut s = golden().sections;
                s[2].bytes = vec![0xA1];
                backup::config_hash(&s)
            }
        })
    );
}

#[test]
fn a_cut_file_does_not_decode() {
    let f = fixture();
    for n in [0, 1, 10, f.len() - 1] {
        let e = Backup::from_bytes(&f[..n]).unwrap_err();
        assert_eq!(e.kind(), "decode", "{n} bytes: {e}");
    }
    let mut more = f.clone();
    more.push(0x00);
    assert_eq!(Backup::from_bytes(&more).unwrap_err().kind(), "decode");
}

#[test]
fn another_format_is_refused() {
    let mut f = fixture();
    // `01 01` → `01 03`.
    let at = f.windows(2).position(|w| w == [0x01, 0x01]).unwrap();
    f[at + 1] = 0x03;
    assert_eq!(Backup::from_bytes(&f), Err(FileError::Format(3)));
}

#[test]
fn another_magic_is_refused() {
    let mut f = fixture();
    f[3] = b'X';
    assert_eq!(Backup::from_bytes(&f), Err(FileError::Magic));
}

#[test]
fn an_unknown_field_is_skipped() {
    let mut f = fixture();
    f[0] = 0xA9; // map(9)
    f.extend_from_slice(&[0x18, 0x20, 0x63, b'n', b'e', b'w']); // 32: "new"
    assert_eq!(Backup::from_bytes(&f).unwrap(), golden());
}

#[test]
fn a_backup_cannot_hold_the_runtime_sections_or_one_twice() {
    for s in [SectionRef::GameSlot, SectionRef::Model, SectionRef::ModelId] {
        let mut b = golden();
        b.sections.push(sec(s, &[0xA0]));
        b.config_hash = backup::config_hash(&b.sections);
        assert_eq!(Backup::from_bytes(&b.to_bytes()), Err(FileError::BadSection(s)));
    }
    let mut b = golden();
    b.sections.push(sec(SectionRef::Global, &[0xA0]));
    b.config_hash = backup::config_hash(&b.sections);
    assert_eq!(Backup::from_bytes(&b.to_bytes()), Err(FileError::BadSection(SectionRef::Global)));
}

// --- the plan -------------------------------------------------------------

const S16: Limits = Limits { staged_sections: 40, staging_len: 4096, unsaved_sections: 16 };

/// A backup with the globals, profile slots `slots` (a 200-byte content
/// each) and LED presets `presets`.
fn config(slots: &[u8], presets: &[u8]) -> Backup {
    let mut s = vec![sec(SectionRef::Global, &[0xA0; 40])];
    for &n in slots {
        s.push(sec(SectionRef::ProfileMeta(n), &[0xA1; 10]));
        s.push(sec(SectionRef::Profile(n), &[0xA2; 200]));
    }
    for &n in presets {
        s.push(sec(SectionRef::LedPreset(n), &[0xA3; 100]));
    }
    Backup::new("b", "m", 0, "x", s)
}

fn pad(active: u8, profiles: &[u8], presets: &[u8]) -> PadSlots {
    PadSlots { active, profiles: profiles.to_vec(), presets: presets.to_vec() }
}

#[test]
fn a_usual_config_is_one_batch_presets_first() {
    let b = config(&[0, 1, 2, 3], &[0, 1]);
    let p = plan(&b, &pad(0, &[0], &[]), S16, 16, 16).unwrap();
    assert_eq!(p.len(), 1);
    use SectionRef::*;
    assert_eq!(
        p[0].writes,
        [
            LedPreset(0),
            LedPreset(1),
            Global,
            ProfileMeta(0),
            Profile(0),
            ProfileMeta(1),
            Profile(1),
            ProfileMeta(2),
            Profile(2),
            ProfileMeta(3),
            Profile(3)
        ]
    );
}

#[test]
fn the_slots_and_presets_that_the_backup_lacks_are_cleared_last() {
    let b = config(&[0, 2], &[1]);
    let p = plan(&b, &pad(0, &[0, 1, 2, 5], &[1, 3]), S16, 16, 16).unwrap();
    assert_eq!(
        p,
        [Batch {
            writes: vec![
                SectionRef::LedPreset(1),
                SectionRef::Global,
                SectionRef::ProfileMeta(0),
                SectionRef::Profile(0),
                SectionRef::ProfileMeta(2),
                SectionRef::Profile(2)
            ],
            clear_profiles: vec![1, 5],
            clear_presets: vec![3],
        }]
    );
}

#[test]
fn the_unsaved_sections_split_a_large_config() {
    // 15 other slots × 2 + 16 presets = 46 unsaved sections: 3 batches of
    // at most 16; the active slot and the globals cost none.
    let all: Vec<u8> = (0..16).collect();
    let b = config(&all, &all);
    let p = plan(&b, &pad(0, &[0], &[]), S16, 16, 16).unwrap();
    assert!(p.len() >= 3, "{} batches", p.len());
    for batch in &p {
        let unsaved = batch
            .writes
            .iter()
            .filter(|s| !matches!(s, SectionRef::Global | SectionRef::ProfileMeta(0) | SectionRef::Profile(0)))
            .count();
        assert!(unsaved <= 16, "{batch:?}");
        let bytes: usize = batch.writes.iter().map(|s| b.section(*s).unwrap().len()).sum();
        assert!(bytes <= 4096 && batch.writes.len() <= 40, "{batch:?}");
    }
    let written: usize = p.iter().map(|x| x.writes.len()).sum();
    assert_eq!(written, b.sections.len(), "every section once");
}

#[test]
fn the_staging_bytes_split_a_large_config() {
    let b = config(&[0, 1, 2, 3], &[]);
    let small = Limits { staging_len: 500, ..S16 };
    let p = plan(&b, &pad(0, &[0], &[]), small, 16, 16).unwrap();
    assert!(p.len() > 1);
    for batch in &p {
        let bytes: usize = batch.writes.iter().map(|s| b.section(*s).unwrap().len()).sum();
        assert!(bytes <= 500);
    }
}

#[test]
fn a_slot_the_pad_does_not_have_or_a_section_too_large_has_no_plan() {
    let b = config(&[0, 9], &[]);
    assert_eq!(plan(&b, &pad(0, &[0], &[]), S16, 8, 16), Err(PlanError::BadSlot(SectionRef::ProfileMeta(9))));
    let tiny = Limits { staging_len: 100, ..S16 };
    assert_eq!(plan(&b, &pad(0, &[0], &[]), tiny, 16, 16), Err(PlanError::TooLarge(SectionRef::Profile(0))));
}
