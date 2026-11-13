//! `macros get|put|clear SLOT|game [FILE]`: the macros' sections
//! (2026-11-10) as files. The file holds the section's CBOR (padii-config's
//! `MacrosRecord`). The pad checks a write at `Apply`. A slot's are
//! unsaved until `padctl save`; the game slot's stay in RAM.

use padii_proto::StatusReply;
use padii_proto::msg::SectionRef;
use padii_proto::padii_config::{Again, MacrosRecord, Step, decode_section};

/// The section of `SLOT|game`.
pub fn section(target: &str) -> Result<SectionRef, String> {
    if target == "game" {
        return Ok(SectionRef::GameMacros);
    }
    let slot: u8 = target.parse().map_err(|_| format!("{target:?}: a slot is 0-15, or game"))?;
    if slot >= 16 {
        return Err(format!("slot {slot}: a slot is 0-15"));
    }
    Ok(SectionRef::Macros(slot))
}

/// The game slot's macros hash from `Status`.
pub fn game_hash(s: &StatusReply) -> String {
    s.game_macros_hash.map_or_else(|| "none".into(), |h| format!("{h:#010x}"))
}

/// A step as text: `#0+#2+down 34 ms`, `pause 50 ms`, with the wait.
fn step(s: &Step) -> String {
    let inputs: Vec<String> = s
        .inputs()
        .map(|i| match i {
            32 => "up".into(),
            33 => "down".into(),
            34 => "left".into(),
            35 => "right".into(),
            n => format!("#{n}"),
        })
        .collect();
    let what = if inputs.is_empty() { "pause".into() } else { inputs.join("+") };
    let wait = if s.wait_ms == 0 { String::new() } else { format!(", wait {} ms", s.wait_ms) };
    format!("{what} {} ms{wait}", s.hold_ms)
}

/// The macros of a section's bytes, one line each.
pub fn lines(bytes: &[u8]) -> Result<Vec<String>, String> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let rec: MacrosRecord = decode_section(bytes).map_err(|e| format!("not a macros section: {e}"))?;
    let mut out = Vec::new();
    for (i, m) in rec.iter().enumerate() {
        let Some(m) = m else { continue };
        let mode = match (m.repeat, m.again()) {
            (true, _) => "repeat while held",
            (false, Again::Ignore) => "once, a press while it plays is ignored",
            (false, Again::Queue) => "once, a press while it plays queues one more",
        };
        let steps: Vec<String> = m.steps.iter().map(step).collect();
        let ms: u32 = m.steps.iter().map(Step::total_ms).sum();
        out.push(format!("macro-{i}: {} steps, {ms} ms, {mode}: {}", m.steps.len(), steps.join("; ")));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sections_by_name() {
        assert_eq!(section("3"), Ok(SectionRef::Macros(3)));
        assert_eq!(section("game"), Ok(SectionRef::GameMacros));
        assert!(section("16").is_err());
        assert!(section("x").is_err());
    }

    #[test]
    fn the_fireball_as_text() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../crates/padii-proto/tests/fixtures/macros-fireball.cbor");
        let l = lines(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(
            l,
            [
                "macro-0: 3 steps, 51 ms, once, a press while it plays is ignored: down 17 ms; down+right 17 ms; #2+right 17 ms"
            ]
        );
    }
}
