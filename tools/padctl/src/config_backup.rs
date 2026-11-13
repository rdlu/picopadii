//! `backup FILE` and `restore FILE`: the config backup (M4 part D,
//! design §8.12) as a file. The read, the write and the checks are
//! padii-client's ([`padii_client::Client::backup`],
//! [`padii_client::Client::restore`]); padctl keeps the file and the text.
//!
//! A config backup is not a flash backup (`mise run pad:backup`, a
//! picotool copy of the whole flash in BOOTSEL): it holds the config
//! sections only.

use padii_client::backup::Section;
use padii_client::{Backup, FlashState, RestoreError};
use padii_proto::msg::SectionRef;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

/// A section as text: `global`, `profile 2 name`, `profile 2`, `preset 3`.
pub fn section_name(s: SectionRef) -> String {
    match s {
        SectionRef::Global => "global".into(),
        SectionRef::ProfileMeta(n) => format!("profile {n} name"),
        SectionRef::Profile(n) => format!("profile {n}"),
        SectionRef::LedPreset(n) => format!("preset {n}"),
        SectionRef::GameSlot => "game slot".into(),
        SectionRef::Model => "model data".into(),
        SectionRef::ModelId => "model ID".into(),
        SectionRef::Labels(n) => format!("labels {n}"),
        SectionRef::Screen(n) => format!("screen {n}"),
        SectionRef::Splash(n) => format!("splash {n}"),
        SectionRef::GameLabels => "game labels".into(),
        SectionRef::GameScreen => "game screen".into(),
        SectionRef::GameSplash => "game splash".into(),
        SectionRef::Macros(n) => format!("macros {n}"),
        SectionRef::GameMacros => "game macros".into(),
        SectionRef::Variant(n) => format!("variant {n}"),
    }
}

/// The summary's macros line for a file of format 1 or 2.
pub const MACROS_NOT_HELD: &str = "not in this file (format 1 or 2): a restore leaves the pad's macros";
/// The summary's variants line for a file of format 1 to 3.
pub const VARIANTS_NOT_HELD: &str = "not in this file (format 1 to 3): a restore leaves the pad's variants";

/// What a backup holds, for a person.
pub fn summary(b: &Backup) -> String {
    let profiles: Vec<String> = slots(&b.sections, |s| match s {
        SectionRef::Profile(n) => Some(n),
        _ => None,
    });
    let presets: Vec<String> = slots(&b.sections, |s| match s {
        SectionRef::LedPreset(n) => Some(n),
        _ => None,
    });
    let images: Vec<String> = slots(&b.sections, |s| match s.image() {
        Some((padii_proto::ImagePart::Labels, n)) => n,
        Some(_) | None => None,
    });
    let macros: Vec<String> = slots(&b.sections, |s| match s {
        SectionRef::Macros(n) => Some(n),
        _ => None,
    });
    let variants: Vec<String> = b.variants().map(|(id, _)| id.to_string()).collect();
    let bytes: usize = b.sections.iter().map(|s| s.bytes.len()).sum();
    let none = |v: Vec<String>| if v.is_empty() { "none".into() } else { v.join(" ") };
    format!(
        "model:       {} (board {}, model data {:#010x})\n\
         firmware:    build {}\n\
         config hash: {:#010x}\n\
         sections:    {} ({bytes} bytes): global; profile slots {}; LED presets {}\n\
         images:      labels of slots {}\n\
         macros:      {}\n\
         variants:    {}\n\
         format:      {}\n",
        b.model_id,
        b.board,
        b.model_hash,
        b.build_id,
        b.config_hash,
        b.sections.len(),
        none(profiles),
        none(presets),
        none(images),
        if b.holds_macros { format!("slots {}", none(macros)) } else { MACROS_NOT_HELD.into() },
        if b.holds_variants { format!("IDs {}", none(variants)) } else { VARIANTS_NOT_HELD.into() },
        b.format(),
    )
}

fn slots(sections: &[Section], f: impl Fn(SectionRef) -> Option<u8>) -> Vec<String> {
    sections.iter().filter_map(|s| f(s.section)).map(|n| n.to_string()).collect()
}

/// Writes `b` to a new file: an existing file is never overwritten.
pub fn write_file(path: &Path, b: &Backup) -> Result<(), String> {
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("{}: {e} (padctl never overwrites a file: give a new name)", path.display()))?;
    f.write_all(&b.to_bytes()).and_then(|()| f.sync_all()).map_err(|e| format!("{}: {e}", path.display()))
}

/// Reads and checks a config backup file.
pub fn read_file(path: &Path) -> Result<Backup, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Backup::from_bytes(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// The next step after a failed restore.
pub fn advice(e: &RestoreError) -> &'static str {
    match e {
        RestoreError::OtherModel { .. } => "to try anyway: --other-model (the pad checks every section)",
        RestoreError::Unsaved => "`padctl save` keeps them, `padctl revert` drops them; then restore again",
        RestoreError::NeedsBatches(_) => {
            "--batches restores it in parts, with a save after each: a failure then leaves a mix in the flash"
        }
        RestoreError::Plan(_) => "the backup does not fit this pad",
        RestoreError::NoGameScreen => "this firmware has no game screen: update it, then restore again",
        RestoreError::NoMacros => "this firmware has no macros: update it, then restore again (nothing was written)",
        RestoreError::NoVariants => {
            "this firmware has no variants: update it, then restore again (nothing was written)"
        }
        RestoreError::Failed { .. } | RestoreError::Verify { .. } => match e.flash() {
            FlashState::Old => "nothing was saved: the pad keeps its config",
            FlashState::Partial { .. } | FlashState::Unknown => {
                "restore again; a `padctl revert` or a restart drops what was not saved"
            }
            FlashState::New => "the flash holds the restored sections, but they read back otherwise",
            FlashState::Images { .. } => "the config is saved; restore again to write the other slots' images",
            FlashState::Variants { .. } => {
                "the config is saved; restore again to write the other variants and the images"
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_lists_the_slots() {
        let s = |section| Section { section, bytes: vec![0xA0] };
        let b = Backup::new(
            "haute42-cosmox",
            "haute42-s16",
            1,
            "abc",
            vec![
                s(SectionRef::Global),
                s(SectionRef::Profile(2)),
                s(SectionRef::ProfileMeta(2)),
                s(SectionRef::LedPreset(3)),
            ],
        );
        let t = summary(&b);
        assert!(t.contains("profile slots 2; LED presets 3"), "{t}");
        assert!(t.contains("4 (4 bytes)"), "{t}");
        assert!(t.contains(MACROS_NOT_HELD), "{t}");
        let mut b = b;
        b.holds_macros = true;
        assert!(summary(&b).contains("macros:      slots none\n"), "{}", summary(&b));
        assert!(summary(&b).contains(&format!("{VARIANTS_NOT_HELD}\nformat:      3")), "{}", summary(&b));
    }

    #[test]
    fn the_summary_lists_the_variants() {
        let s = |section| Section { section, bytes: vec![0xA0] };
        let b = Backup::new(
            "b",
            "m",
            1,
            "abc",
            vec![s(SectionRef::Global), s(SectionRef::Variant(9)), s(SectionRef::Variant(2))],
        );
        let t = summary(&b);
        assert!(t.contains("variants:    IDs 2 9\nformat:      4"), "{t}");
        assert!(t.contains("macros:      slots none"), "{t}");
        assert_eq!(section_name(SectionRef::Variant(9)), "variant 9");
    }

    #[test]
    fn a_file_is_never_overwritten() {
        let dir = std::env::temp_dir().join(format!("padctl-backup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.cbor");
        let b = Backup::new("b", "m", 0, "x", vec![]);
        write_file(&p, &b).unwrap();
        assert!(write_file(&p, &b).unwrap_err().contains("never overwrites"));
        assert_eq!(read_file(&p).unwrap(), b);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
