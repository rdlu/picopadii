//! `variant list|get|put|delete|select` (2026-11-11): the variants as
//! files. The file holds pad-config's `VariantRecord` as CBOR. The pad
//! checks a write at `Apply` and writes it to its flash at once: no
//! `padctl save`, and `padctl revert` does not undo it.

use pad_proto::pad_config::{VariantRecord, decode_variant_into, encode_section};
use pad_proto::{StatusReply, VariantList, VariantUse};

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
