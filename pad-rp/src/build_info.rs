//! The identity of this build (design §10.11): the build ID that the
//! channel's `Hello` and the About page show, and the RP binary info
//! that `picotool info` reads from the image or from a UF2 file.
//!
//! One source: the binary info's version entry is made from
//! [`BUILD_ID`], the same const that `Hello.build_id` sends. A host test
//! (`host-tests/tests/build_info.rs`) checks each entry against its
//! text, and `tools/check-binary-info.py` checks a UF2 file.
//!
//! The text parts are pure: the host tests include this file. The
//! entries themselves exist only on the target.

use core::ffi::CStr;

use crate::board::{BOARD, MODEL};

/// The channel's `Hello.build_id` and the binary info's version: the
/// git hash (12 digits), `+` when the tree has changes (`059fcae1b2c3+`),
/// `unknown` without git (`build.rs`).
pub const BUILD_ID: &str = match option_env!("PAD_BUILD_ID") {
    Some(id) => id,
    None => "unknown",
};

/// The date of the build's commit (`2026-11-03`), not of the build: two
/// builds of one commit give the same bytes. `unknown` without git.
pub const COMMIT_DATE: &str = match option_env!("PAD_COMMIT_DATE") {
    Some(date) => date,
    None => "unknown",
};

/// The binary info's program name.
pub const PROGRAM_NAME: &str = "picopadii";

/// The binary info's program URL.
pub const PROGRAM_URL: &str = "https://github.com/rdlu/picopadii";

/// The chip of this image, as the target entry names it.
pub const CHIP: &str = if cfg!(feature = "rp235x") { "rp2350" } else { "rp2040" };

/// The target entry's text (design §10.11): `key=value` tokens, one
/// space between them, in this order. gamepadii reads it before a flash.
pub const TARGET_PARTS: [&str; 6] = ["board=", BOARD.id, " model=", MODEL.id, " chip=", CHIP];

/// The clock of a test build, at the end of the description (empty in
/// the other builds): the 144 MHz test build (`clk-144`, design
/// §10.3.1). `picotool info` shows it.
pub const CLOCK_NOTE: &str =
    if cfg!(feature = "clk-144") { "; test build: clk_sys 144 MHz, flash SPI 36 MHz" } else { "" };

/// The binary info's program description: for people, not for tools.
pub const DESCRIPTION_PARTS: [&str; 5] =
    ["The picopadii firmware for the ", BOARD.name, ", model ", MODEL.name, CLOCK_NOTE];

const TARGET_LEN: usize = len(&TARGET_PARTS) + 1;
const DESCRIPTION_LEN: usize = len(&DESCRIPTION_PARTS) + 1;

const NAME_BYTES: [u8; PROGRAM_NAME.len() + 1] = join(&[PROGRAM_NAME]);
const URL_BYTES: [u8; PROGRAM_URL.len() + 1] = join(&[PROGRAM_URL]);
const BUILD_ID_BYTES: [u8; BUILD_ID.len() + 1] = join(&[BUILD_ID]);
const DATE_BYTES: [u8; COMMIT_DATE.len() + 1] = join(&[COMMIT_DATE]);
const BOARD_BYTES: [u8; BOARD.id.len() + 1] = join(&[BOARD.id]);
const TARGET_BYTES: [u8; TARGET_LEN] = join(&TARGET_PARTS);
const DESCRIPTION_BYTES: [u8; DESCRIPTION_LEN] = join(&DESCRIPTION_PARTS);

/// The text of each entry, with its NUL.
pub const NAME_C: &CStr = c_str(&NAME_BYTES);
pub const URL_C: &CStr = c_str(&URL_BYTES);
pub const BUILD_ID_C: &CStr = c_str(&BUILD_ID_BYTES);
pub const DATE_C: &CStr = c_str(&DATE_BYTES);
pub const BOARD_C: &CStr = c_str(&BOARD_BYTES);
pub const TARGET_C: &CStr = c_str(&TARGET_BYTES);
pub const DESCRIPTION_C: &CStr = c_str(&DESCRIPTION_BYTES);

/// The sum of the parts' lengths.
const fn len(parts: &[&str]) -> usize {
    let mut n = 0;
    let mut i = 0;
    while i < parts.len() {
        n += parts[i].len();
        i += 1;
    }
    n
}

/// The parts one after the other, then a NUL. A wrong `N` or a NUL in a
/// part fails the build (the const evaluation panics).
const fn join<const N: usize>(parts: &[&str]) -> [u8; N] {
    let mut out = [0u8; N];
    let mut at = 0;
    let mut i = 0;
    while i < parts.len() {
        let bytes = parts[i].as_bytes();
        let mut j = 0;
        while j < bytes.len() {
            assert!(bytes[j] != 0, "a NUL in a binary info text");
            out[at] = bytes[j];
            at += 1;
            j += 1;
        }
        i += 1;
    }
    assert!(at + 1 == N, "the binary info text has another length");
    out
}

const fn c_str(bytes: &'static [u8]) -> &'static CStr {
    match CStr::from_bytes_with_nul(bytes) {
        Ok(text) => text,
        Err(_) => panic!("a binary info text without its one NUL at the end"),
    }
}

/// The RP binary info (design §10.11). `PICOTOOL_HEADER` of
/// `rp-binary-info` (in `.boot_info`) points picotool to these entries
/// (in `.bi_entries`); the linker scripts place both sections.
#[cfg(target_os = "none")]
mod entries {
    use embassy_rp::binary_info::{self as bi, EntryAddr, consts};

    unsafe extern "C" {
        /// The end of the image in flash (the linker scripts).
        static __flash_binary_end: u32;
    }

    #[unsafe(link_section = ".bi_entries")]
    #[used]
    static ENTRIES: [EntryAddr; 8] = [
        bi::str!(consts::TAG_RASPBERRY_PI, consts::ID_RP_PROGRAM_NAME, super::NAME_C),
        bi::str!(consts::TAG_RASPBERRY_PI, consts::ID_RP_PROGRAM_VERSION_STRING, super::BUILD_ID_C),
        bi::str!(consts::TAG_RASPBERRY_PI, consts::ID_RP_PROGRAM_BUILD_DATE_STRING, super::DATE_C),
        bi::str!(consts::TAG_RASPBERRY_PI, consts::ID_RP_PROGRAM_URL, super::URL_C),
        bi::str!(consts::TAG_RASPBERRY_PI, consts::ID_RP_PROGRAM_DESCRIPTION, super::DESCRIPTION_C),
        bi::str!(consts::TAG_RASPBERRY_PI, consts::ID_RP_PROGRAM_FEATURE, super::TARGET_C),
        bi::str!(consts::TAG_RASPBERRY_PI, consts::ID_RP_PICO_BOARD, super::BOARD_C),
        // The image's flash range: picotool shows it.
        bi::rp_binary_end!(__flash_binary_end),
    ];
}
