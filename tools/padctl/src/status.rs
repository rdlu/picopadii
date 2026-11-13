//! `Status` as text: every field, the flags by name, the unsaved
//! sections by slot. A pad built before 2026-10-28 sends no unsaved
//! sections and no next mode: those lines say "not sent".

use padii_client::mode_name;
use padii_proto::StatusReply;
use padii_proto::msg::status_flags;

/// The flags by name, in bit order; a bit this tool does not know as
/// its number.
pub fn flag_names(flags: u32) -> String {
    const NAMES: [(u32, &str); 9] = [
        (status_flags::UNSAVED, "unsaved"),
        (status_flags::SYSTEM_LAYER, "system-layer"),
        (status_flags::NEWER_CONFIG, "newer-config"),
        (status_flags::GAME_SLOT, "game-slot"),
        (status_flags::RESTART_PENDING, "restart-pending"),
        (status_flags::TRANSACTION, "transaction"),
        (status_flags::UNSAVED_GLOBAL, "unsaved-global"),
        (status_flags::UNSAVED_MODEL, "unsaved-model"),
        (status_flags::ONE_BOOT, "one-boot"),
    ];
    let mut out: Vec<String> = NAMES.iter().filter(|(b, _)| flags & b != 0).map(|(_, n)| (*n).to_string()).collect();
    let known = NAMES.iter().fold(0, |a, (b, _)| a | b);
    for bit in 0..32 {
        if flags & !known & (1 << bit) != 0 {
            out.push(format!("bit{bit}"));
        }
    }
    if out.is_empty() { "none".into() } else { out.join(", ") }
}

/// The slots of a bit set, 0-based (`0 2`), or "none".
pub fn slots(bits: u16) -> String {
    let v: Vec<String> = (0..16).filter(|n| bits & (1 << n) != 0).map(|n: u16| n.to_string()).collect();
    if v.is_empty() { "none".into() } else { v.join(" ") }
}

fn or_not_sent<T>(v: Option<T>, f: impl FnOnce(T) -> String) -> String {
    v.map_or_else(|| "not sent (a pad built before 2026-10-28)".into(), f)
}

/// The unsaved sections in one line: `global, profile slots 0 2, preset
/// slots 3`, or "none".
pub fn unsaved(s: &StatusReply) -> String {
    let mut parts = Vec::new();
    if s.flags & status_flags::UNSAVED_GLOBAL != 0 {
        parts.push("global".to_string());
    }
    if s.flags & status_flags::UNSAVED_MODEL != 0 {
        parts.push("model".to_string());
    }
    match (s.unsaved_profiles, s.unsaved_presets) {
        (None, None) => {
            return if s.flags & status_flags::UNSAVED != 0 {
                "yes (this pad does not say which sections)".into()
            } else {
                "none".into()
            };
        }
        (p, l) => {
            if let Some(p) = p.filter(|p| *p != 0) {
                parts.push(format!("profile slots {}", slots(p)));
            }
            if let Some(l) = l.filter(|l| *l != 0) {
                parts.push(format!("preset slots {}", slots(l)));
            }
        }
    }
    if parts.is_empty() { "none".into() } else { parts.join(", ") }
}

/// The next restart's mode, and where it comes from.
pub fn next(s: &StatusReply) -> String {
    or_not_sent(s.next_mode, |m| {
        let why =
            if s.flags & status_flags::ONE_BOOT != 0 { "for one boot (a SetMode)" } else { "the mode at plug-in" };
        format!("{}, {why}", mode_name(Some(m)))
    })
}

/// The storage's use (field 18): `31.2 of 56.0 KB (56 %), a section of
/// up to 1024 bytes fits; images in 3 of 16 slots`.
pub fn storage(storage: Option<padii_proto::StorageUse>) -> String {
    let Some(u) = storage else {
        return "not sent (not known now, or a pad built before 2026-11-10)".into();
    };
    {
        let kb = |n: u32| f64::from(n) / 1024.0;
        let pct = if u.capacity == 0 { 0 } else { u64::from(u.used) * 100 / u64::from(u.capacity) };
        let fits = if u.largest == 0 {
            "a save can fail".to_string()
        } else {
            format!("a section of up to {} bytes fits", u.largest)
        };
        format!(
            "{:.1} of {:.1} KB ({pct} %), {fits}; images in {} of 16 slots",
            kb(u.used),
            kb(u.capacity),
            u.image_slots
        )
    }
}

/// Every field, one per line.
pub fn show(s: &StatusReply) -> String {
    let lines = [
        ("mode", mode_name(s.mode).to_string()),
        ("profile", format!("slot {} (the screen's P{})", s.profile, u16::from(s.profile) + 1)),
        ("flags", format!("{} ({})", s.flags, flag_names(s.flags))),
        ("unsaved", unsaved(s)),
        ("next mode", next(s)),
        ("default", or_not_sent(s.default_mode, |m| mode_name(Some(m)).into())),
        ("uptime", format!("{:.1} s", s.uptime_ms as f64 / 1000.0)),
        ("config_gen", s.config_gen.to_string()),
        (
            "channel_gen",
            or_not_sent(s.channel_gen, |g| {
                if g == s.config_gen {
                    format!("{g} (the last change came from the channel)")
                } else {
                    format!("{g} (the pad changed the config since)")
                }
            }),
        ),
        ("profiles_gen", s.profiles_gen.to_string()),
        ("presets_gen", or_not_sent(s.presets_gen, |g| g.to_string())),
        ("last result", s.last_result.to_string()),
        ("event_seq", s.event_seq.to_string()),
        ("game images", crate::images::game_hashes(s)),
        ("game macros", crate::macros::game_hash(s)),
        ("storage", storage(s.storage)),
    ];
    lines.iter().map(|(k, v)| format!("{:<13} {v}\n", format!("{k}:"))).collect()
}

#[cfg(test)]
mod storage_tests {
    use super::*;

    #[test]
    fn the_storage_line() {
        let u = padii_proto::StorageUse { used: 31_904, capacity: 57_316, largest: 1024, image_slots: 3 };
        assert_eq!(
            storage(Some(u)),
            "31.2 of 56.0 KB (55 %), a section of up to 1024 bytes fits; images in 3 of 16 slots"
        );
    }
}
