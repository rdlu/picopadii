//! The stored secret's bytes as the xsm3 crate's `KeyMaterial`, and an
//! xsm3 error as the refusal code of `SecretStatus`.
//!
//! The bytes are padii-proto's `XSM3_PARTS` in order: `k_1d`, `k_1e`,
//! `k_root_23`, `k_root_24` (16 bytes each), the S-box (256), the table
//! (128). `KeyMaterial` has no `Debug`: no log shows it.
//!
//! Pure: the xsm3 crate only. The xsm3 check crate (`pad-rp/xsm3-check`)
//! includes this file.

use padii_proto::secret::{XSM3_LEN, XSM3_PARTS};
use xsm3::{Error, KeyMaterial};

/// `N` bytes of `bytes` from `start`.
fn part<const N: usize>(bytes: &[u8; XSM3_LEN], start: usize) -> [u8; N] {
    core::array::from_fn(|i| bytes[start + i])
}

/// The key material of the stored bytes.
pub fn key_material(bytes: &[u8; XSM3_LEN]) -> KeyMaterial {
    // The offsets of `XSM3_PARTS`; the asserts tie the two together.
    const _: () = {
        assert!(XSM3_PARTS[0].1 == 16 && XSM3_PARTS[1].1 == 16 && XSM3_PARTS[2].1 == 16 && XSM3_PARTS[3].1 == 16);
        assert!(XSM3_PARTS[4].1 == 256 && XSM3_PARTS[5].1 == 128);
    };
    KeyMaterial {
        k_1d: part(bytes, 0),
        k_1e: part(bytes, 16),
        k_root_23: part(bytes, 32),
        k_root_24: part(bytes, 48),
        sbox: part(bytes, 64),
        table: part(bytes, 320),
    }
}

/// The refusal code of an error (padii-proto's `XSM3_REFUSALS`, from 1).
pub const fn refusal(e: Error) -> u8 {
    match e {
        Error::Checksum => 1,
        Error::Length => 2,
        Error::Mac => 3,
        Error::NoInit => 4,
    }
}
