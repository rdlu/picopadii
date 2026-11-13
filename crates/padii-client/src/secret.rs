//! The key file of a secret (2026-11-04; `padctl xsm3 load`, and
//! gamepadii's load assistant): its parser and the CRC-32 that the pad
//! reports. One copy for both tools.
//!
//! **The format.** Text. A line that starts with `#` is a comment; a
//! blank line is skipped. Every other line is a field name, white space,
//! and the field's bytes in hex: `k_1d 00112233…`. The fields are the
//! kind's parts (`padii_proto::secret::XSM3_PARTS`), each once, in any
//! order. The bytes go to the pad in the parts' order.
//!
//! **Never show a key byte.** No error holds a line or a value of the
//! file: a [`KeyFileError`] has the line number and the field name only.
//! The caller keeps the bytes out of logs, sockets and backups.

use core::fmt;

use padii_proto::crc32;
use padii_proto::secret::SecretKind;

/// What is wrong with a key file. It holds no byte of the file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum KeyFileError {
    /// Line `line` is not `<field> <hex>`.
    BadLine { line: usize },
    /// Line `line` has a name that is not one of the kind's fields. The
    /// name is not kept: a broken line can start with key bytes.
    UnknownField { line: usize },
    /// Line `line` has `field` a second time.
    FieldAgain { line: usize, field: &'static str },
    /// Line `line`: the value of `field` is not hex.
    NotHex { line: usize, field: &'static str },
    /// Line `line`: `field` has `got` bytes, not `want`.
    BadLength { line: usize, field: &'static str, got: usize, want: usize },
    /// The file has no line for these fields.
    MissingFields { fields: Vec<&'static str> },
}

impl fmt::Display for KeyFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadLine { line } => write!(f, "line {line}: not `<field> <hex>`"),
            Self::UnknownField { line } => write!(f, "line {line}: not one of the fields"),
            Self::FieldAgain { line, field } => write!(f, "line {line}: {field} again"),
            Self::NotHex { line, field } => write!(f, "line {line}: {field}: not hex"),
            Self::BadLength { line, field, got, want } => {
                write!(f, "line {line}: {field}: {got} bytes, want {want}")
            }
            Self::MissingFields { fields } => write!(f, "no {}", fields.join(", ")),
        }
    }
}

impl std::error::Error for KeyFileError {}

/// The bytes of a key file of `kind`, in the kind's order of parts.
pub fn parse(kind: SecretKind, text: &str) -> Result<Vec<u8>, KeyFileError> {
    let parts = kind.parts();
    let mut found: Vec<Option<Vec<u8>>> = vec![None; parts.len()];
    for (n, line) in text.lines().enumerate() {
        let at = n + 1;
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((name, hex)) = line.split_once(char::is_whitespace) else {
            return Err(KeyFileError::BadLine { line: at });
        };
        let Some(i) = parts.iter().position(|(p, _)| *p == name) else {
            return Err(KeyFileError::UnknownField { line: at });
        };
        let (field, want) = parts[i];
        if found[i].is_some() {
            return Err(KeyFileError::FieldAgain { line: at, field });
        }
        let bytes = from_hex(hex.trim()).ok_or(KeyFileError::NotHex { line: at, field })?;
        if bytes.len() != want {
            return Err(KeyFileError::BadLength { line: at, field, got: bytes.len(), want });
        }
        found[i] = Some(bytes);
    }
    let missing: Vec<&'static str> =
        parts.iter().zip(&found).filter(|(_, f)| f.is_none()).map(|((p, _), _)| *p).collect();
    if !missing.is_empty() {
        return Err(KeyFileError::MissingFields { fields: missing });
    }
    let out: Vec<u8> = found.into_iter().flatten().flatten().collect();
    debug_assert_eq!(out.len(), kind.byte_len());
    Ok(out)
}

/// The names of the kind's fields, in the order the pad takes them.
pub fn field_names(kind: SecretKind) -> Vec<&'static str> {
    kind.parts().iter().map(|(p, _)| *p).collect()
}

/// Hex digits, two for each byte; `None` for an odd count or another
/// character.
fn from_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// The CRC-32 that the pad reports for these bytes
/// (`SecretStatusReply::crc`).
pub fn crc(bytes: &[u8]) -> u32 {
    crc32(bytes)
}
