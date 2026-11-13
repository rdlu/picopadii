//! The secrets (2026-11-04) for `padctl xsm3`: the key file, and the
//! status as text.
//!
//! **The key file.** Its parser is `padii_client::secret` (shared with
//! gamepadii, 2026-11-04); this module re-exports it.
//!
//! **Never show a key byte.** No message here quotes a line or a value
//! of the file: an error names the field and the line number only, and
//! the status shows a CRC-32.

pub use padii_client::secret::{KeyFileError, crc, field_names, parse};
use padii_proto::secret::{SecretKind, SecretStatusReply};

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
