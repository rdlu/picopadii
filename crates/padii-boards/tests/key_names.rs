//! Every board names its keys from [`KEY_NAMES`], with the key ID of the
//! name's place in the list (owner, 2026-10-29: one profile works on
//! every model).

use padii_boards::{BOARDS, KEY_NAMES};

#[test]
fn every_input_has_its_shared_name_and_id() {
    for board in BOARDS {
        for input in board.inputs {
            let Some(at) = KEY_NAMES.iter().position(|n| *n == input.name) else {
                panic!("{}: the key {:?} is not in KEY_NAMES: add a new name at the end", board.id, input.name);
            };
            assert_eq!(
                usize::from(input.id.0),
                at,
                "{}: the key {:?} has another ID than its name's place",
                board.id,
                input.name
            );
        }
    }
}

#[test]
fn the_names_are_unique() {
    for (i, n) in KEY_NAMES.iter().enumerate() {
        assert!(!KEY_NAMES[..i].contains(n), "{n} twice");
    }
}
