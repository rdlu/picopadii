//! The RP binary info's texts (`pad-rp/src/build_info.rs`, design
//! §10.11): each entry is its text with one NUL, the version entry is
//! the build ID that `Hello` sends, and the target entry has the form
//! of the contract with gamepadii.

use pad_rp_host_tests::board::{BOARD, MODEL};
use pad_rp_host_tests::build_info::*;

#[test]
fn the_version_entry_is_the_hello_build_id() {
    assert_eq!(BUILD_ID_C.to_str().unwrap(), BUILD_ID);
    assert_eq!(BUILD_ID_C.to_bytes_with_nul().len(), BUILD_ID.len() + 1);
}

#[test]
fn each_entry_is_its_text() {
    assert_eq!(NAME_C.to_str().unwrap(), "picopadii");
    assert_eq!(URL_C.to_str().unwrap(), "https://github.com/rdlu/picopadii");
    assert_eq!(DATE_C.to_str().unwrap(), COMMIT_DATE);
    assert_eq!(BOARD_C.to_str().unwrap(), BOARD.id);
    let description = "The picopadii firmware for the Haute42 COSMOX, model Haute42 S16";
    if cfg!(feature = "clk-144") {
        let clocked = format!("{description}; test build: clk_sys 144 MHz, flash SPI 36 MHz");
        assert_eq!(DESCRIPTION_C.to_str().unwrap(), clocked);
    } else {
        assert_eq!(DESCRIPTION_C.to_str().unwrap(), description);
    }
}

/// The contract's example (design §10.11), written by hand: a change
/// to the form breaks gamepadii's store.
#[test]
fn the_target_entry_has_the_contract_form() {
    assert_eq!(TARGET_C.to_str().unwrap(), "board=haute42-cosmox model=haute42-s16 chip=rp2040");
}

/// Each value is lower case letters, digits and `-`: no space, no `=`.
#[test]
fn the_target_values_need_no_quoting() {
    for value in [BOARD.id, MODEL.id, CHIP] {
        assert!(!value.is_empty());
        assert!(value.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'), "{value}");
    }
}

/// The host-test build has no `PAD_BUILD_ID`: the fallback of build.rs.
#[test]
fn the_build_id_has_the_form_of_build_rs() {
    let ok = BUILD_ID == "unknown" || {
        let hash = BUILD_ID.strip_suffix('+').unwrap_or(BUILD_ID);
        hash.len() == 12 && hash.bytes().all(|b| b.is_ascii_hexdigit())
    };
    assert!(ok, "{BUILD_ID}");
    assert!(BUILD_ID.len() <= padii_proto::BUILD_ID_LEN);
}
