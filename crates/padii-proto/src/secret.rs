//! The secrets (2026-11-04): the data that a local signer needs to
//! answer a console (console authentication §4.4). The user loads a
//! secret from a file of their own; no firmware image holds one.
//!
//! - [`PutSecret`] stores it in the pad's settings storage, outside the
//!   config: no `GetSection`, no config backup, no `config_gen`, no
//!   "unsaved" mark. A firmware flash keeps it; a factory reset erases
//!   it.
//! - [`SecretStatus`] says only whether the pad has it, with its CRC-32,
//!   and how the signer did since the boot.
//! - [`EraseSecret`] removes it.
//!
//! **Write only.** No request sends the bytes of a secret back, and the
//! `Debug` text of [`PutSecret`] shows only their length.

use minicbor::{Decode, Encode};
use padii_config::codes::lenient;

/// The parts of an XSM3 secret, in their order in the bytes: a name (the
/// key file's field name) and a length. Four keys of the Xbox 360's key
/// vault, then the S-box and the table.
pub const XSM3_PARTS: [(&str, usize); 6] =
    [("k_1d", 16), ("k_1e", 16), ("k_root_23", 16), ("k_root_24", 16), ("sbox", 256), ("table", 128)];

/// The length of an XSM3 secret: the sum of [`XSM3_PARTS`].
pub const XSM3_LEN: usize = 448;

const _: () = {
    let mut sum = 0;
    let mut i = 0;
    while i < XSM3_PARTS.len() {
        sum += XSM3_PARTS[i].1;
        i += 1;
    }
    assert!(sum == XSM3_LEN);
};

/// The names of an XSM3 signer's refusals, by code − 1
/// ([`SecretStatusReply::last_refusal`]): a packet from the console with
/// a bad checksum, a bad length byte or a bad MAC, or a verify step
/// before an init step.
pub const XSM3_REFUSALS: [&str; 4] = ["checksum", "length", "mac", "no-init"];

/// A kind of secret: an open code. A later firmware adds kinds; a code
/// is never used again.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum SecretKind {
    /// XSM3, the check of a wired Xbox 360 controller:
    /// [`XSM3_LEN`] bytes, the parts of [`XSM3_PARTS`] in that order.
    #[n(0)]
    Xsm3,
}

impl SecretKind {
    pub const ALL: [SecretKind; 1] = [Self::Xsm3];

    pub const fn code(self) -> u8 {
        match self {
            Self::Xsm3 => 0,
        }
    }

    /// The length of the secret's bytes: a [`PutSecret`] of another
    /// length is refused (`209`).
    pub const fn byte_len(self) -> usize {
        match self {
            Self::Xsm3 => XSM3_LEN,
        }
    }

    /// The parts of the secret's bytes, in order: a name and a length.
    pub const fn parts(self) -> &'static [(&'static str, usize)] {
        match self {
            Self::Xsm3 => &XSM3_PARTS,
        }
    }

    /// The name of a signer's refusal code (1 and up); `None` for a code
    /// this crate does not know.
    pub fn refusal_name(self, code: u8) -> Option<&'static str> {
        let i = usize::from(code).checked_sub(1)?;
        match self {
            Self::Xsm3 => XSM3_REFUSALS.get(i).copied(),
        }
    }
}

/// Stores a secret on the pad. The pad writes it to the flash at once
/// (no `Save`), and its signer takes it at the next boot. Write only.
#[derive(Clone, Copy, PartialEq, Eq, Encode, Decode)]
#[cbor(map)]
pub struct PutSecret<'a> {
    /// `None` after decoding: a kind this firmware does not know (`207`).
    #[n(0)]
    #[cbor(decode_with = "lenient")]
    pub kind: Option<SecretKind>,
    /// Exactly the kind's [`SecretKind::byte_len`] bytes.
    #[b(1)]
    #[cbor(with = "minicbor::bytes")]
    pub bytes: &'a [u8],
}

/// The length only: a log or an error message never shows the bytes.
impl core::fmt::Debug for PutSecret<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PutSecret")
            .field("kind", &self.kind)
            .field("bytes", &format_args!("[{} bytes]", self.bytes.len()))
            .finish()
    }
}

/// Removes a secret from the pad's flash. Its signer stops at the next
/// boot. Removing a secret that the pad does not have is not an error.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct EraseSecret {
    #[n(0)]
    #[cbor(decode_with = "lenient")]
    pub kind: Option<SecretKind>,
}

/// Whether the pad has a secret, and how its signer did since the boot.
/// The reply never has the secret's bytes.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct SecretStatus {
    #[n(0)]
    #[cbor(decode_with = "lenient")]
    pub kind: Option<SecretKind>,
}

/// The reply to [`SecretStatus`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(map)]
pub struct SecretStatusReply {
    #[n(0)]
    #[cbor(decode_with = "lenient")]
    pub kind: Option<SecretKind>,
    /// The flash has the secret.
    #[n(1)]
    pub stored: bool,
    /// The CRC-32 (padii-config's `crc32`) of the stored bytes, when
    /// stored: a host compares it with the CRC-32 of its file. It does
    /// not give the bytes.
    #[n(2)]
    pub crc: Option<u32>,
    /// The signer runs with the secret in this boot. `false` with
    /// `stored`: an input mode that does not use it, or a secret put after
    /// the boot (a re-plug starts the signer).
    #[n(3)]
    pub in_use: bool,
    /// The console's challenges that the signer answered since the boot.
    #[n(4)]
    pub answered: u32,
    /// The challenges that the signer refused since the boot.
    #[n(5)]
    pub refused: u32,
    /// The reason of the last refusal: a code of the kind
    /// ([`SecretKind::refusal_name`]). Not set: no refusal.
    #[n(6)]
    pub last_refusal: Option<u8>,
    /// The longest step of the signer since the boot, in µs: the time
    /// from the challenge to the answer's compute (no USB). Not set: no
    /// step yet.
    #[n(7)]
    pub longest_us: Option<u32>,
}
