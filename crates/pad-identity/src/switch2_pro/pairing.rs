//! The pairing key of the Switch 2 controllers (design §5.2; S1,
//! `bluetooth_interface.md`, "Pairing"). It is not an authentication: the
//! controller's key is a constant, and the answer is AES-128 under a key
//! that both sides compute.
//!
//! All the bytes here are in wire order: as they are in the command and
//! the reply.

use aes::Aes128;
use aes::cipher::{BlockEncrypt, KeyInit, generic_array::GenericArray};

/// The controller's key B1, the reply to `15 04` (S1: "appears to be
/// fixed as `5CF6EE792CDF05E1BA2B6325C41A5F10`").
pub const DEVICE_KEY: [u8; 16] =
    [0x5C, 0xF6, 0xEE, 0x79, 0x2C, 0xDF, 0x05, 0xE1, 0xBA, 0x2B, 0x63, 0x25, 0xC4, 0x1A, 0x5F, 0x10];

/// The LTK from the console's key A1 (the data of `15 04`): A1 XOR B1.
pub fn ltk(host_key: &[u8; 16]) -> [u8; 16] {
    let mut k = [0u8; 16];
    for ((k, a), b) in k.iter_mut().zip(host_key).zip(&DEVICE_KEY) {
        *k = a ^ b;
    }
    k
}

/// The answer B2 to the console's challenge A2 (the data of `15 02`):
/// AES-128 (ECB, one block) of the reversed challenge under the reversed
/// LTK. The answer goes as the cipher gives it (S1's example; the test
/// vector below).
pub fn confirm(ltk: &[u8; 16], challenge: &[u8; 16]) -> [u8; 16] {
    let mut key = *ltk;
    key.reverse();
    let mut block = *challenge;
    block.reverse();
    let mut b = GenericArray::from(block);
    Aes128::new(&GenericArray::from(key)).encrypt_block(&mut b);
    b.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// S1's example (`bluetooth_interface.md`, "Pairing", and the `15 04`
    /// and `15 02` rows of `commands.md`): A1, A2 and the controller's
    /// answer B2 from sniffed traffic.
    #[test]
    fn the_example_of_the_notes() {
        let a1 = [0x35, 0x03, 0xE9, 0x29, 0x82, 0x87, 0x71, 0x24, 0xBE, 0xA8, 0x0C, 0x66, 0x46, 0x15, 0x83, 0x4B];
        let a2 = [0x6F, 0xC6, 0xDF, 0x8A, 0xD8, 0xFE, 0xDF, 0x15, 0xBB, 0x8C, 0x15, 0xE9, 0x1F, 0x32, 0x05, 0x44];
        let b2 = [0x13, 0x4C, 0x97, 0xF5, 0x11, 0xB9, 0xB6, 0xDD, 0x4D, 0x86, 0xFD, 0x40, 0xF5, 0x36, 0xE9, 0xED];
        assert_eq!(confirm(&ltk(&a1), &a2), b2);
    }

    /// FIPS-197 appendix C.1: AES-128 of `00112233…ff` under `00010203…0f`
    /// is `69c4e0d8…c55a`. Here through the reversals: the LTK and the
    /// challenge go in reversed.
    #[test]
    fn aes_is_fips_197() {
        let mut key: [u8; 16] = core::array::from_fn(|i| i as u8);
        let mut plain: [u8; 16] = core::array::from_fn(|i| (i as u8) * 0x11);
        key.reverse();
        plain.reverse();
        let expected = [0x69, 0xC4, 0xE0, 0xD8, 0x6A, 0x7B, 0x04, 0x30, 0xD8, 0xCD, 0xB7, 0x80, 0x70, 0xB4, 0xC5, 0x5A];
        assert_eq!(confirm(&key, &plain), expected);
    }
}
