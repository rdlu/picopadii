//! The secrets (2026-11-04) for `padctl xsm3`: the key file, and the
//! status as text.
//!
//! **The key file.** Text. A line that starts with `#` is a comment; a
//! blank line is skipped. Every other line is a field name, one space,
//! and the field's bytes in hex: `k_1d 00112233…`. The fields are the
//! kind's parts (`pad_proto::secret::XSM3_PARTS`), each once, in any
//! order. The bytes go to the pad in the parts' order.
//!
//! **Never show a key byte.** No message here quotes a line or a value
//! of the file: an error names the field and the line number only, and
//! the status shows a CRC-32.

use pad_proto::crc32;
use pad_proto::secret::{SecretKind, SecretStatusReply};

/// The bytes of a key file, in the kind's order of parts. The error
/// names the line or the field, never a value.
pub fn parse(kind: SecretKind, text: &str) -> Result<Vec<u8>, String> {
    let parts = kind.parts();
    let mut found: Vec<Option<Vec<u8>>> = vec![None; parts.len()];
    for (n, line) in text.lines().enumerate() {
        let at = n + 1;
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((name, hex)) = line.split_once(char::is_whitespace) else {
            return Err(format!("line {at}: not `<field> <hex>`"));
        };
        let Some(i) = parts.iter().position(|(p, _)| *p == name) else {
            // Not the name: a broken line can start with key bytes.
            return Err(format!("line {at}: not one of the fields {}", names(kind)));
        };
        if found[i].is_some() {
            return Err(format!("line {at}: {name} again"));
        }
        let bytes = from_hex(hex.trim()).ok_or_else(|| format!("line {at}: {name}: not hex"))?;
        let want = parts[i].1;
        if bytes.len() != want {
            return Err(format!("line {at}: {name}: {} bytes, want {want}", bytes.len()));
        }
        found[i] = Some(bytes);
    }
    let missing: Vec<&str> = parts.iter().zip(&found).filter(|(_, f)| f.is_none()).map(|((p, _), _)| *p).collect();
    if !missing.is_empty() {
        return Err(format!("no {}", missing.join(", ")));
    }
    let out: Vec<u8> = found.into_iter().flatten().flatten().collect();
    debug_assert_eq!(out.len(), kind.byte_len());
    Ok(out)
}

fn names(kind: SecretKind) -> String {
    kind.parts().iter().map(|(p, _)| *p).collect::<Vec<_>>().join(", ")
}

/// Hex digits, two for each byte; `None` for an odd count or another
/// character.
fn from_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// The CRC-32 that the pad reports for these bytes (`SecretStatusReply::crc`).
pub fn crc(bytes: &[u8]) -> u32 {
    crc32(bytes)
}

/// The status as text. `file`: the CRC-32 of a key file, to compare.
pub fn show(kind: SecretKind, r: &SecretStatusReply, file: Option<u32>) -> String {
    let mut s = String::new();
    match (r.stored, r.crc) {
        (true, Some(c)) => s += &format!("stored:   yes, CRC-32 {c:08x}\n"),
        (true, None) => s += "stored:   yes\n",
        (false, _) => s += "stored:   no\n",
    }
    if let Some(f) = file {
        let verdict = match r.crc {
            Some(c) if c == f => "the same as the pad's",
            Some(_) => "NOT the pad's: load the file again",
            None => "the pad has none",
        };
        s += &format!("file:     CRC-32 {f:08x}, {verdict}\n");
    }
    let in_use = match (r.in_use, r.stored) {
        (true, _) => "yes",
        (false, true) => "no: plug the pad in again in XInput mode (the signer takes the secret at boot)",
        (false, false) => "no",
    };
    s += &format!("in use:   {in_use}\n");
    s += &format!("answered: {}\n", r.answered);
    let last = match r.last_refusal {
        Some(code) => format!(
            ", the last: {}",
            kind.refusal_name(code).map_or_else(|| format!("code {code}"), std::string::ToString::to_string)
        ),
        None => String::new(),
    };
    s += &format!("refused:  {}{last}\n", r.refused);
    if let Some(us) = r.longest_us {
        s += &format!("longest:  {:.1} ms (the longest step's compute since the boot)\n", f64::from(us) / 1000.0);
    }
    if r.last_refusal.and_then(|c| kind.refusal_name(c)) == Some("mac") && r.answered == 0 {
        s += "          a MAC refusal and no answer: the key material can be wrong (docs/m6-rounds.md)\n";
    }
    s
}
