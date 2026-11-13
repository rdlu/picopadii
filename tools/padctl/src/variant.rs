//! `variant list|get|put|delete|select|make` (2026-11-11): the variants
//! as files. The file holds padii-config's `VariantRecord` as CBOR. The pad
//! checks a write at `Apply` and writes it to its flash at once: no
//! `padctl save`, and `padctl revert` does not undo it.

use padii_proto::padii_config::{
    MacrosRecord, VariantRecord, WireText, decode_macros_into, decode_variant_into, encode_section, encode_variant,
};
use padii_proto::{StatusReply, VariantList, VariantUse};

/// A variant ID, 0-255.
pub fn id(v: &str) -> Result<u8, String> {
    v.parse().map_err(|_| format!("{v:?}: a variant ID is 0-255"))
}

/// The pick of `variant select`: an ID, or `none`.
pub fn pick(v: &str) -> Result<Option<u8>, String> {
    if v == "none" { Ok(None) } else { id(v).map(Some) }
}

/// A list of IDs for a profile's `variants` and `favourites`: `7,9,12`;
/// `none`: an empty list.
pub fn ids(v: &str) -> Result<Vec<u8>, String> {
    if v == "none" {
        return Ok(Vec::new());
    }
    v.split(',').map(|s| id(s.trim())).collect()
}

/// The variants area's use, for a person.
pub fn show_use(u: &VariantUse) -> String {
    format!("{} variants, {} of {} bytes used, a variant of {} bytes fits now", u.count, u.used, u.capacity, u.largest)
}

/// The active variant from `Status`: `7 (CRC-32 0x…)`, or `none`.
pub fn active(s: &StatusReply) -> String {
    match (s.variant, s.variant_hash) {
        (Some(v), Some(h)) => format!("{v} (CRC-32 {h:#010x})"),
        (Some(v), None) => format!("{v} (not on the pad)"),
        (None, _) => "none".into(),
    }
}

/// `ListVariants`' entries, one line each.
pub fn list_lines(l: &VariantList) -> Vec<String> {
    l.entries.iter().map(|e| format!("variant {:3}: {:4} bytes, CRC-32 {:#010x}", e.id, e.len, e.hash)).collect()
}

/// A variant's bytes for a person: its name, its short name and its
/// macros, one line each.
pub fn lines(bytes: &[u8]) -> Result<Vec<String>, String> {
    let mut rec = VariantRecord::new();
    decode_variant_into(bytes, &mut rec).map_err(|e| format!("not a variant: {e}"))?;
    let mut out = vec![format!("name {:?}, short {:?}", rec.name(), rec.label())];
    let mut buf = vec![0u8; 4096];
    let n = encode_section(&rec.macros, &mut buf).map_err(|e| format!("its macros: {e}"))?;
    out.extend(crate::macros::lines(&buf[..n])?);
    Ok(out)
}

/// `variant make FILE NAME [short=S] [macros=FILE]`: a variant's bytes
/// from a name, a short name and the CBOR of a macros section (`padctl
/// macros get SLOT FILE` writes one). With no macros, the variant has
/// none. padii-config's checks apply, as on the pad.
pub fn make(name: &str, short: Option<&str>, macros: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let mut rec = VariantRecord::new();
    rec.name = WireText::new(name).ok_or_else(|| format!("{name:?}: a name is at most 80 bytes"))?;
    if let Some(s) = short {
        rec.short = Some(WireText::new(s).ok_or_else(|| format!("{s:?}: a short name is at most 6 bytes"))?);
    }
    if let Some(bytes) = macros {
        let mut m = MacrosRecord::default();
        decode_macros_into(bytes, &mut m).map_err(|e| format!("not a macros section: {e}"))?;
        rec.macros = m;
        // A variant's macros have no schema of their own: the variant's.
        rec.macros.schema = None;
    }
    rec.check().map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 4096];
    let n = encode_variant(&rec, &mut buf).map_err(|e| e.to_string())?;
    buf.truncate(n);
    Ok(buf)
}

/// The options of `variant make`: `short=S` and `macros=FILE`.
pub fn make_options(words: &[&str]) -> Result<(Option<String>, Option<String>), String> {
    let (mut short, mut macros) = (None, None);
    for w in words {
        match w.split_once('=') {
            Some(("short", v)) => short = Some(v.to_string()),
            Some(("macros", v)) => macros = Some(v.to_string()),
            _ => return Err(format!("{w:?}: give short=S or macros=FILE")),
        }
    }
    Ok((short, macros))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made variant reads back with its name, its short name and its
    /// macros (the golden fireball macros of padii-proto's fixtures).
    #[test]
    fn a_made_variant_reads_back() {
        let fireball = include_bytes!("../../../crates/padii-proto/tests/fixtures/macros-fireball.cbor");
        let bytes = make("Ultimate Scorpion", Some("Scorp"), Some(fireball)).unwrap();
        let mut rec = VariantRecord::new();
        decode_variant_into(&bytes, &mut rec).unwrap();
        assert_eq!((rec.name(), rec.label()), ("Ultimate Scorpion", "Scorp"));
        assert!(!rec.macros.is_empty());
        let plain = make("Jax", None, None).unwrap();
        assert_eq!(lines(&plain).unwrap()[0], "name \"Jax\", short \"Jax\"");
    }

    /// padii-config's checks: a name of more than 20 characters, a short
    /// name of more than 6 bytes, an option with no `=`.
    #[test]
    fn a_bad_variant_is_refused() {
        assert!(make("A name of twenty-one!", None, None).is_err());
        assert!(make("Jax", Some("Jaxxxxx"), None).is_err());
        assert!(make_options(&["short"]).is_err());
        assert_eq!(make_options(&["short=Sc", "macros=m.cbor"]).unwrap(), (Some("Sc".into()), Some("m.cbor".into())));
    }
}
