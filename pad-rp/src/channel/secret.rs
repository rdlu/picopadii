//! The secrets on core 1 (2026-11-04; padii-proto's `secret`): the data
//! that a local signer needs, put by the user over the channel.
//!
//! **Where it is.** One value of the settings storage per kind, under a
//! key of its own ([`store_key`]): not a config section. So it is not in
//! `GetSection`, the config backup, `config_gen` or the unsaved marks,
//! and `Revert` and `Save` do not touch it. A firmware flash keeps it
//! (the store is outside the image). `FactoryReset` formats the store,
//! and the secret goes with it: the user loads it again.
//!
//! **Write only.** `PutSecret` writes the flash at once (through core 0,
//! as every save); `SecretStatus` answers with a CRC-32 of the stored
//! bytes, never the bytes; `EraseSecret` removes the value. The signer
//! (`crate::xsm3`) reads the value once at boot: a change takes effect
//! at the next plug-in.
//!
//! Pure: no hardware types. The host tests include this file.

use super::{Error, Storage, storage_code};
use padii_config::crc::crc32;
use padii_proto::error::Code;
use padii_proto::secret::{SecretKind, SecretStatusReply};

/// The longest secret of any kind.
pub const MAX_SECRET_LEN: usize = padii_proto::secret::XSM3_LEN;
const _: () = assert!(MAX_SECRET_LEN <= padii_store::MAX_VALUE);

/// The storage key of a kind's secret: `0x0100` and the kind's code.
/// Never a config key (those are `u8`) and never the storage test's
/// `0xFFFE`.
pub const fn store_key(kind: SecretKind) -> padii_store::Key {
    0x0100 + kind.code() as padii_store::Key
}

/// What the signer of a kind did in this boot, for `SecretStatus`. The
/// firmware copies it from the signer before each serve
/// ([`super::Service::set_signer`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SignerStats {
    /// The signer runs with a secret.
    pub in_use: bool,
    pub answered: u32,
    pub refused: u32,
    /// The kind's code of the last refusal (`padii_proto::secret`).
    pub last_refusal: Option<u8>,
    /// The longest step's compute, in µs.
    pub longest_us: Option<u32>,
}

fn kind_of(kind: Option<SecretKind>) -> Result<SecretKind, Error> {
    kind.ok_or_else(|| Error::with_text(Code::UnknownCode))
}

/// `PutSecret`: checks the kind and the length, then writes the flash.
pub async fn put<S: Storage>(storage: &mut S, kind: Option<SecretKind>, bytes: &[u8]) -> Result<(), Error> {
    let kind = kind_of(kind)?;
    if bytes.len() != kind.byte_len() {
        return Err(Error::with_text(Code::BadLength));
    }
    storage.save(store_key(kind), bytes).await.map_err(|e| Error::with_text(storage_code(e)))
}

/// `EraseSecret`: removes the value; none there is not an error.
pub async fn erase<S: Storage>(storage: &mut S, kind: Option<SecretKind>) -> Result<(), Error> {
    let kind = kind_of(kind)?;
    storage.remove(store_key(kind)).await.map_err(|e| Error::with_text(storage_code(e)))
}

/// The stored secret of `kind` into `out`; `None` when there is none,
/// or a value of another length (a broken one: the signer does not use
/// it).
pub async fn load<'b, S: Storage>(
    storage: &mut S,
    kind: SecretKind,
    out: &'b mut [u8; MAX_SECRET_LEN],
) -> Result<Option<&'b [u8]>, padii_store::Error> {
    let n = storage.load(store_key(kind), out).await?;
    Ok(n.filter(|n| *n == kind.byte_len()).map(|n| &out[..n]))
}

/// `SecretStatus`: the stored value's CRC-32 and the signer's counts.
pub async fn status<S: Storage>(
    storage: &mut S,
    kind: Option<SecretKind>,
    signer: SignerStats,
) -> Result<SecretStatusReply, Error> {
    let kind = kind_of(kind)?;
    let mut buf = [0u8; MAX_SECRET_LEN];
    let stored = load(storage, kind, &mut buf).await.map_err(|e| Error::with_text(storage_code(e)))?;
    let crc = stored.map(crc32);
    Ok(SecretStatusReply {
        kind: Some(kind),
        stored: crc.is_some(),
        crc,
        in_use: signer.in_use,
        answered: signer.answered,
        refused: signer.refused,
        last_refusal: signer.last_refusal,
        longest_us: signer.longest_us,
    })
}
