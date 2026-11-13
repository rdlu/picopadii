//! `image get|put|clear PART SLOT|game [FILE]`: the game screen's
//! sections (2026-11-06, design §6.8.8) as files. PART is `labels`,
//! `screen` or `splash`; the file holds the section's bytes as the pad
//! keeps them (the CBOR of `labels` and `screen`, the 1024 raw bytes of
//! `splash`). The pad checks a write at `Apply`; a slot's go to its
//! flash at once (no `save`), the game slot's stay in RAM.

use padii_proto::msg::SectionRef;
use padii_proto::{ImagePart, StatusReply};

/// A part by its name.
pub fn part(name: &str) -> Result<ImagePart, String> {
    ImagePart::ALL
        .into_iter()
        .find(|p| p.name() == name)
        .ok_or_else(|| format!("{name:?}: a part is labels, screen or splash"))
}

/// The section of `PART` and `SLOT|game`.
pub fn section(part_name: &str, target: &str) -> Result<SectionRef, String> {
    let p = part(part_name)?;
    if target == "game" {
        return Ok(SectionRef::of_image(p, None));
    }
    let slot: u8 = target.parse().map_err(|_| format!("{target:?}: a slot is 0-15, or game"))?;
    if slot >= 16 {
        return Err(format!("slot {slot}: a slot is 0-15"));
    }
    Ok(SectionRef::of_image(p, Some(slot)))
}

/// The game slot's image hashes from `Status`, in one line.
pub fn game_hashes(s: &StatusReply) -> String {
    let parts = [("labels", s.game_labels_hash), ("screen", s.game_screen_hash), ("splash", s.game_splash_hash)];
    let set: Vec<String> = parts.iter().filter_map(|(n, h)| h.map(|h| format!("{n} {h:#010x}"))).collect();
    if set.is_empty() { "none".into() } else { set.join(", ") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sections_by_name() {
        assert_eq!(section("labels", "3"), Ok(SectionRef::Labels(3)));
        assert_eq!(section("screen", "game"), Ok(SectionRef::GameScreen));
        assert_eq!(section("splash", "15"), Ok(SectionRef::Splash(15)));
        assert!(section("splash", "16").is_err());
        assert!(section("logo", "1").is_err());
    }
}
