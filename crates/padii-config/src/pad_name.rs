//! The pad's name (owner, 2026-11-02; design §7.1): the global field 19,
//! or a default made from the model and the pad's unique ID.
//!
//! The **effective name** is the name that the pad shows: in `Hello`, on
//! the boot splash and as the USB product string of our own identities.
//! It is the set name, or else the model's name, a space and the
//! **short serial**: four uppercase hex digits made from the 8 bytes of
//! the flash unique ID (`Haute42 S16 9AB9`).
//!
//! **Why a CRC and not the last bytes of the ID.** The S16's flash sends
//! an ID that is ASCII text (`433030383835362e`, `C008856.`): its last
//! byte can be the same on every chip, and a digit byte has only ten
//! values. The short serial is the CRC-16/CCITT-FALSE of all 8 bytes
//! (polynomial `0x1021`, init `0xFFFF`, no reflection, no final XOR). A
//! CRC-16 finds every error burst of 16 bits or shorter, so two IDs that
//! differ only in one byte, or in two bytes side by side, always give
//! two different short serials. Other IDs give the same one with a
//! chance of 1 in 65536.
//!
//! The RP2350 build reads no unique ID (zeros): its short serial is
//! always `313E`.

use crate::PAD_NAME_LEN;
use core::fmt::Write;
use heapless::String;
use padii_boards::Model;

/// The longest effective name, in bytes: a set name ([`PAD_NAME_LEN`])
/// or the default name (a model name of at most
/// [`MODEL_NAME_PART`] bytes, a space and four digits).
pub const EFFECTIVE_NAME_LEN: usize = 40;

/// The most bytes of the model's name in the default name. A longer
/// model name is cut at a character boundary (no model has one: the
/// longest is 30 bytes).
pub const MODEL_NAME_PART: usize = EFFECTIVE_NAME_LEN - 5;

const _: () = assert!(PAD_NAME_LEN <= EFFECTIVE_NAME_LEN);

/// The short serial of a unique ID: its CRC-16/CCITT-FALSE.
pub fn short_serial(uid: &[u8; 8]) -> u16 {
    crc16(uid)
}

/// CRC-16/CCITT-FALSE.
fn crc16(bytes: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in bytes {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

/// The default name: the model's name (cut to [`MODEL_NAME_PART`]
/// bytes), a space and the short serial (`Haute42 S16 9AB9`).
pub fn default_name(model: &Model, uid: &[u8; 8]) -> String<EFFECTIVE_NAME_LEN> {
    let mut out = String::new();
    let mut end = model.name.len().min(MODEL_NAME_PART);
    while !model.name.is_char_boundary(end) {
        end -= 1;
    }
    // Cannot fail: at most MODEL_NAME_PART + 5 bytes.
    let _ = write!(out, "{} {:04X}", &model.name[..end], short_serial(uid));
    out
}

/// The name that the pad shows: `name` (the global field 19) when it is
/// not empty, else [`default_name`].
pub fn effective_name(name: &str, model: &Model, uid: &[u8; 8]) -> String<EFFECTIVE_NAME_LEN> {
    if name.is_empty() {
        return default_name(model, uid);
    }
    let mut out = String::new();
    // Cannot fail for a set name (at most PAD_NAME_LEN bytes); a longer
    // `name` from a caller gives the default name.
    if out.push_str(name).is_err() {
        return default_name(model, uid);
    }
    out
}

/// The longest effective name that `model` can show, in bytes: a full
/// set name, or its default name. A screen picks its font from this
/// length, never from the name it shows (the font does not change with
/// the name).
pub fn longest_effective_name(model: &Model) -> usize {
    PAD_NAME_LEN.max(model.name.len().min(MODEL_NAME_PART) + 5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc16_check_value() {
        // The catalogue's check value of CRC-16/CCITT-FALSE ("123456789").
        assert_eq!(crc16(b"123456789"), 0x29B1);
    }
}
