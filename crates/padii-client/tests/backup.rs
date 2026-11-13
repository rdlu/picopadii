//! The config backup file against its golden fixture
//! (`tests/fixtures/config-backup-v1.cbor`). The fixture's bytes were
//! written by hand from `config-backup.cddl` (the annotated hex below),
//! not by the code under test; its config hash is zlib's CRC-32 of the
//! sections array's bytes. Then the file checks (a damaged file, another
//! format, the sections a backup cannot hold) and the restore's plan.

use padii_client::backup::{self, CDDL, FORMAT, FORMAT_V1, FORMAT_V2, FORMAT_V3, MAGIC};
use padii_client::restore::{Batch, Limits, PadSlots, PlanError, plan, variant_plan};
use padii_client::{Backup, FileError, Section};
use padii_proto::msg::SectionRef;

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
        holds_macros: false,
        holds_variants: false,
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
    assert_eq!(padii_proto::crc32(&f[SECTIONS_AT..]), GOLDEN_HASH);
    assert_eq!(backup::config_hash(&golden().sections), GOLDEN_HASH);
}

#[test]
fn a_backup_encodes_as_the_fixture() {
    assert_eq!(golden().to_bytes(), fixture());
    assert_eq!(MAGIC, "PADP config");
    assert_eq!((FORMAT_V1, FORMAT_V2, FORMAT_V3, FORMAT), (1, 2, 3, 4));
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
        holds_macros: false,
        holds_variants: false,
    }
}

#[test]
fn a_backup_with_images_is_format_2() {
    let f = hex(GOLDEN_V2_HEX);
    assert_eq!(golden_v2().to_bytes(), f);
    assert_eq!(Backup::from_bytes(&f).unwrap(), golden_v2());
    let spec = format!("{CDDL}\n{}", padii_proto::CDDL);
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
    let spec = format!("{CDDL}\n{}", padii_proto::CDDL);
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
    // `01 01` → `01 05`.
    let at = f.windows(2).position(|w| w == [0x01, 0x01]).unwrap();
    f[at + 1] = 0x05;
    assert_eq!(Backup::from_bytes(&f), Err(FileError::Format(5)));
    f[at + 1] = 0x00;
    assert_eq!(Backup::from_bytes(&f), Err(FileError::Format(0)));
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

// --- format 3: the macros (2026-11-10) -----------------------------------

/// Format 3: a file that holds the macros of its slots. Written by hand
/// as the other fixtures; the macros are padii-proto's fixture
/// `macros-fireball.cbor` (20 bytes); the hash is zlib's CRC-32 of the
/// array.
const GOLDEN_V3_HEX: &str = "
    A8                                  # map(8)
    00 6B 50414450 20 636F6E666967      # 0: \"PADP config\"
    01 03                               # 1: format 3
    02 6E 686175746534322D636F736D6F78  # 2: \"haute42-cosmox\"
    03 6B 686175746534322D733136        # 3: \"haute42-s16\"
    04 1A 12345678                      # 4: model hash
    05 67 61626331323334                # 5: \"abc1234\"
    06 1A 17175009                      # 6: config hash
    07 83                               # 7: array(3)
       A2 00 8100     01 41 A0          #   {0: [0],       1: h'A0'}
       A2 00 820100   01 43 A10001      #   {0: [1, 0],    1: h'A10001'}
       A2 00 82187000 01 54             #   {0: [0x70, 0], 1: h'…' (20 bytes)
          A200010181A100838300021183000A1183040811
";

fn golden_v3() -> Backup {
    let fireball = hex("A200010181A100838300021183000A1183040811");
    Backup {
        board: "haute42-cosmox".into(),
        model_id: "haute42-s16".into(),
        model_hash: 0x1234_5678,
        build_id: "abc1234".into(),
        config_hash: 0x1717_5009,
        sections: vec![
            sec(SectionRef::Global, &[0xA0]),
            sec(SectionRef::ProfileMeta(0), &[0xA1, 0x00, 0x01]),
            sec(SectionRef::Macros(0), &fireball),
        ],
        holds_macros: true,
        holds_variants: false,
    }
}

fn fixture_v3() -> Vec<u8> {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/config-backup-v3.cbor");
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

#[test]
fn a_backup_with_macros_is_format_3() {
    let f = fixture_v3();
    assert_eq!(f, hex(GOLDEN_V3_HEX));
    assert_eq!(padii_proto::crc32(&f[SECTIONS_AT..]), 0x1717_5009);
    assert_eq!(golden_v3().to_bytes(), f);
    assert_eq!(Backup::from_bytes(&f).unwrap(), golden_v3());
    let spec = format!("{CDDL}\n{}", padii_proto::CDDL);
    cddl::validate_cbor_from_slice(&spec, &f, None).unwrap();
    // `new` finds the macros section.
    let b = Backup::new("haute42-cosmox", "haute42-s16", 0x1234_5678, "abc1234", golden_v3().sections);
    assert_eq!(b, golden_v3());
}

#[test]
fn a_format_3_file_with_no_macros_still_holds_them() {
    // A pad with no macros at all: format 3 and no macros section. The
    // file says "no macros" for its slots, so it stays format 3.
    let mut b = golden();
    b.holds_macros = true;
    assert_eq!(b.format(), FORMAT_V3);
    let f = b.to_bytes();
    assert_eq!(f[f.windows(2).position(|w| w == [0x01, 0x03]).unwrap() + 1], 3);
    assert_eq!(Backup::from_bytes(&f).unwrap(), b);
    // The same sections without it: format 1, which says nothing about
    // the macros.
    assert!(!Backup::from_bytes(&golden().to_bytes()).unwrap().holds_macros);
    assert!(!Backup::from_bytes(&hex(GOLDEN_V2_HEX)).unwrap().holds_macros);
}

#[test]
fn a_macros_section_in_format_1_or_2_or_of_the_game_slot_is_refused() {
    let f = fixture_v3();
    for v in [1, 2] {
        let mut g = f.clone();
        let at = g.windows(2).position(|w| w == [0x01, 0x03]).unwrap();
        g[at + 1] = v;
        assert_eq!(Backup::from_bytes(&g), Err(FileError::BadSection(SectionRef::Macros(0))), "format {v}");
    }
    let mut g = golden_v3();
    g.sections[2].section = SectionRef::GameMacros;
    g.config_hash = backup::config_hash(&g.sections);
    assert_eq!(Backup::from_bytes(&g.to_bytes()), Err(FileError::BadSection(SectionRef::GameMacros)));
}

#[test]
fn the_macros_sort_after_the_images() {
    let mk = |s: &[SectionRef]| -> Vec<Section> { s.iter().map(|&section| sec(section, &[0xA0])).collect() };
    use SectionRef::*;
    let b = Backup::new("b", "m", 0, "x", mk(&[Macros(0), Splash(1), Macros(1), Profile(1), Global]));
    let order: Vec<_> = b.sections.iter().map(|s| s.section).collect();
    assert_eq!(order, [Global, Profile(1), Splash(1), Macros(0), Macros(1)]);
    assert_eq!(b.profile_slots(), [1]);
    assert_eq!(b.config_sections().len(), 4, "the macros are config");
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
    PadSlots { active, profiles: profiles.to_vec(), presets: presets.to_vec(), macros: Vec::new() }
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

// --- the plan of the macros (format 3, 2026-11-10) -----------------------

/// `config(slots, [])` with the macros `macros` (slot, bytes), as format 3.
fn with_macros(slots: &[u8], macros: &[(u8, &[u8])]) -> Backup {
    let mut s = config(slots, &[]).sections;
    s.extend(macros.iter().map(|(n, b)| sec(SectionRef::Macros(*n), b)));
    let mut b = Backup::new("b", "m", 0, "x", s);
    b.holds_macros = true;
    b
}

#[test]
fn a_slots_macros_follow_its_profile_and_only_when_they_differ() {
    use SectionRef::*;
    let fireball: &[u8] = &[0xA1; 20];
    let b = with_macros(&[0, 1, 2], &[(1, fireball), (2, fireball)]);
    // Slot 0: the pad has macros, the file none (removed). Slot 1: the
    // pad has the file's (not written). Slot 2: the pad has none.
    let mut p = pad(0, &[0, 1], &[]);
    p.macros = vec![(0, 0x1111_1111), (1, padii_proto::crc32(fireball))];
    let batches = plan(&b, &p, S16, 16, 16).unwrap();
    assert_eq!(batches.len(), 1);
    assert_eq!(
        batches[0].writes,
        [
            Global,
            ProfileMeta(0),
            Profile(0),
            Macros(0),
            ProfileMeta(1),
            Profile(1),
            ProfileMeta(2),
            Profile(2),
            Macros(2)
        ]
    );
}

#[test]
fn a_file_of_format_2_writes_no_macros() {
    let mut b = with_macros(&[0, 1], &[]);
    b.holds_macros = false;
    let mut p = pad(0, &[0, 1], &[]);
    p.macros = vec![(0, 1), (1, 2)];
    let batches = plan(&b, &p, S16, 16, 16).unwrap();
    assert!(!batches[0].writes.iter().any(|s| matches!(s, SectionRef::Macros(_))), "{batches:?}");
}

#[test]
fn the_macros_count_in_the_unsaved_sections_and_a_clear_with_macros_costs_three() {
    // Slots 0..=4 with macros: the profiles of slots 1..=4 cost 8, the
    // macros 5 (the active slot's too): 13 of 16.
    let m: &[u8] = &[0xA1; 20];
    let five: Vec<(u8, &[u8])> = (0..5).map(|n| (n, m)).collect();
    let b = with_macros(&[0, 1, 2, 3, 4], &five);
    assert_eq!(plan(&b, &pad(0, &[0], &[]), S16, 16, 16).unwrap().len(), 1);
    // Six slots: 10 + 6 = 16, still one batch; and a clear of a slot with
    // macros (3) needs a second one.
    let six: Vec<(u8, &[u8])> = (0..6).map(|n| (n, m)).collect();
    let b = with_macros(&[0, 1, 2, 3, 4, 5], &six);
    assert_eq!(plan(&b, &pad(0, &[0], &[]), S16, 16, 16).unwrap().len(), 1);
    let mut p = pad(0, &[0, 9], &[]);
    p.macros = vec![(9, 7)];
    let batches = plan(&b, &p, S16, 16, 16).unwrap();
    assert_eq!(batches.len(), 2, "{batches:?}");
    assert_eq!(batches[1].clear_profiles, [9]);
    // Four slots' macros: 10 + 4 = 14. The clear of slot 9 with macros
    // (3) needs a second batch; without macros (2) it fits.
    let b = with_macros(&[0, 1, 2, 3, 4, 5], &six[..4]);
    assert_eq!(plan(&b, &p, S16, 16, 16).unwrap().len(), 2);
    p.macros.clear();
    assert_eq!(plan(&b, &p, S16, 16, 16).unwrap().len(), 1);
}

#[test]
fn macros_of_a_slot_the_pad_does_not_have_have_no_plan() {
    // The pad has 8 slots; the file has slot 9's macros only (no profile:
    // `Backup::new` keeps it, the plan refuses the slot).
    let mut s = config(&[0], &[]).sections;
    s.push(sec(SectionRef::Macros(9), &[0xA1]));
    let mut b = Backup::new("b", "m", 0, "x", s);
    b.sections.push(sec(SectionRef::ProfileMeta(9), &[0xA1]));
    assert_eq!(plan(&b, &pad(0, &[0], &[]), S16, 8, 16), Err(PlanError::BadSlot(SectionRef::ProfileMeta(9))));
    // A slot's macros with no profile of the slot in the file: no plan.
    b.sections.pop();
    assert_eq!(plan(&b, &pad(0, &[0], &[]), S16, 16, 16), Err(PlanError::BadSlot(SectionRef::Macros(9))));
}

// --- format 4: the variants (2026-11-11) ---------------------------------

/// Format 4: a file that holds the variants. Written by hand as the other
/// fixtures; the variant is padii-proto's fixture `variant-scorpion.cbor`
/// (45 bytes), the macros the format 3 fixture's; the hash is zlib's
/// CRC-32 of the array.
const GOLDEN_V4_HEX: &str = "
    A8                                  # map(8)
    00 6B 50414450 20 636F6E666967      # 0: \"PADP config\"
    01 04                               # 1: format 4
    02 6E 686175746534322D636F736D6F78  # 2: \"haute42-cosmox\"
    03 6B 686175746534322D733136        # 3: \"haute42-s16\"
    04 1A 12345678                      # 4: model hash
    05 67 61626331323334                # 5: \"abc1234\"
    06 1A 5503AC4B                      # 6: config hash
    07 84                               # 7: array(4)
       A2 00 8100     01 41 A0          #   {0: [0],       1: h'A0'}
       A2 00 820100   01 43 A10001      #   {0: [1, 0],    1: h'A10001'}
       A2 00 82187000 01 54             #   {0: [0x70, 0], 1: h'…' (20 bytes)
          A200010181A100838300021183000A1183040811
       A2 00 82187207 01 58 2D          #   {0: [0x72, 7], 1: h'…' (45 bytes)
          A40001016D554D4B332053636F7270696F6E026553636F7270
          0381A20082830004118304041103655370656172
";

const SCORPION_HEX: &str = "A40001016D554D4B332053636F7270696F6E026553636F72700381A20082830004118304041103655370656172";

fn golden_v4() -> Backup {
    let mut b = golden_v3();
    b.sections.push(sec(SectionRef::Variant(7), &hex(SCORPION_HEX)));
    b.config_hash = 0x5503_AC4B;
    b.holds_variants = true;
    b
}

fn fixture_v4() -> Vec<u8> {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/config-backup-v4.cbor");
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

#[test]
fn a_backup_with_variants_is_format_4() {
    let f = fixture_v4();
    assert_eq!(f, hex(GOLDEN_V4_HEX));
    assert_eq!(padii_proto::crc32(&f[SECTIONS_AT..]), 0x5503_AC4B);
    assert_eq!(golden_v4().to_bytes(), f);
    let b = Backup::from_bytes(&f).unwrap();
    assert_eq!(b, golden_v4());
    assert!(b.holds_macros, "format 4 holds the macros too");
    assert_eq!(b.variants().collect::<Vec<_>>(), [(7, &hex(SCORPION_HEX)[..])]);
    let spec = format!("{CDDL}\n{}", padii_proto::CDDL);
    cddl::validate_cbor_from_slice(&spec, &f, None).unwrap();
    // `new` finds the variant and sorts it last.
    let mut s = golden_v4().sections;
    s.reverse();
    assert_eq!(Backup::new("haute42-cosmox", "haute42-s16", 0x1234_5678, "abc1234", s), golden_v4());
    // The variants are not config: `Save` does not write them.
    assert_eq!(b.config_sections().len(), 3);
}

#[test]
fn a_format_4_file_with_no_variants_still_holds_them() {
    let mut b = golden_v3();
    b.holds_variants = true;
    assert_eq!(b.format(), FORMAT);
    let read = Backup::from_bytes(&b.to_bytes()).unwrap();
    assert!(read.holds_variants && read.holds_macros);
    assert_eq!(read, b);
}

#[test]
fn a_format_3_file_is_still_read_and_holds_no_variants() {
    let b = Backup::from_bytes(&fixture_v3()).unwrap();
    assert_eq!(b, golden_v3());
    assert!(b.holds_macros && !b.holds_variants);
    assert_eq!(b.format(), FORMAT_V3);
    assert_eq!(b.to_bytes(), fixture_v3(), "written again as format 3");
}

#[test]
fn a_variant_in_format_1_to_3_is_refused() {
    let f = fixture_v4();
    for v in [1, 2, 3] {
        let mut g = f.clone();
        let at = g.windows(2).position(|w| w == [0x01, 0x04]).unwrap();
        g[at + 1] = v;
        let want = if v == 3 { SectionRef::Variant(7) } else { SectionRef::Macros(0) };
        assert_eq!(Backup::from_bytes(&g), Err(FileError::BadSection(want)), "format {v}");
    }
}

#[test]
fn the_variants_sort_last_by_id() {
    use SectionRef::*;
    let mk = |s: &[SectionRef]| -> Vec<Section> { s.iter().map(|&section| sec(section, &[0xA0])).collect() };
    let b = Backup::new("b", "m", 0, "x", mk(&[Variant(9), Macros(0), Variant(2), Splash(0), Profile(0)]));
    let order: Vec<_> = b.sections.iter().map(|s| s.section).collect();
    assert_eq!(order, [Profile(0), Splash(0), Macros(0), Variant(2), Variant(9)]);
    assert_eq!(b.format(), FORMAT);
}

/// A backup with variants `ids`, each of `len` bytes.
fn with_variants(ids: &[(u8, usize)]) -> Backup {
    let s = ids.iter().map(|&(id, len)| sec(SectionRef::Variant(id), &vec![0xA0 + id % 16; len])).collect();
    let mut b = Backup::new("b", "m", 0, "x", s);
    b.holds_variants = true;
    b
}

#[test]
fn the_variant_plan_writes_what_differs_and_deletes_what_the_file_lacks() {
    let b = with_variants(&[(1, 100), (2, 100), (5, 100)]);
    let same = padii_proto::crc32(b.section(SectionRef::Variant(2)).unwrap());
    // The pad: 2 is the file's, 5 differs, 3 and 200 are not in the file.
    let pad = [(2, same), (3, 0x1234), (5, 0x5678), (200, 0x9ABC)];
    assert_eq!(variant_plan(&b, &pad, S16).unwrap(), [vec![1, 3, 5, 200]]);
    // Nothing to do when the pad has the file's variants.
    let all: Vec<(u8, u32)> = b.variants().map(|(id, x)| (id, padii_proto::crc32(x))).collect();
    assert_eq!(variant_plan(&b, &all, S16).unwrap(), Vec::<Vec<u8>>::new());
}

#[test]
fn a_file_of_format_3_has_no_variant_plan() {
    let mut b = with_variants(&[]);
    b.holds_variants = false;
    assert_eq!(variant_plan(&b, &[(3, 1)], S16).unwrap(), Vec::<Vec<u8>>::new());
    // Format 4 with no variants deletes the pad's.
    b.holds_variants = true;
    assert_eq!(variant_plan(&b, &[(3, 1)], S16).unwrap(), [vec![3]]);
}

#[test]
fn the_staging_bytes_and_sections_split_the_variants() {
    // Five variants of 1024 bytes: four fit 4096 staging bytes.
    let ids: Vec<(u8, usize)> = (0..5).map(|id| (id, 1024)).collect();
    let b = with_variants(&ids);
    assert_eq!(variant_plan(&b, &[], S16).unwrap(), [vec![0, 1, 2, 3], vec![4]]);
    let few = Limits { staged_sections: 2, ..S16 };
    assert_eq!(variant_plan(&b, &[], few).unwrap(), [vec![0, 1], vec![2, 3], vec![4]]);
    let small = Limits { staging_len: 1000, ..S16 };
    assert_eq!(variant_plan(&b, &[], small), Err(PlanError::TooLarge(SectionRef::Variant(0))));
}

#[test]
fn the_config_plan_leaves_the_variants_out() {
    let mut s = config(&[0], &[]).sections;
    s.push(sec(SectionRef::Variant(4), &[0xA0; 10]));
    let b = Backup::new("b", "m", 0, "x", s);
    let p = plan(&b, &pad(0, &[0], &[]), S16, 16, 16).unwrap();
    assert!(p.iter().flat_map(|x| &x.writes).all(|s| !matches!(s, SectionRef::Variant(_))), "{p:?}");
}
