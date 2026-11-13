//! Every board and model as the build turns them into consts: the other
//! Haute42 boards (M4 part F), the pill keys and the analog sticks.

use padii_boards::{BOARDS, Shape, Size, Status, StickSide};
use padii_boards::{
    haute42_cosmox, haute42_cosmox_cas, haute42_cosmox_cat, haute42_cosmox_m_lite, haute42_cosmox_m_ultra,
    haute42_cosmox_x_analog,
};

/// Each key of each model is an input of its board, on the same GPIO.
#[test]
fn every_model_key_is_on_its_board() {
    for board in BOARDS {
        for model in board.models {
            for key in model.keys {
                let Some(input) = board.input(key.id) else {
                    panic!("{}: key {:?} of {} is not an input", board.id, key.id, model.id);
                };
                assert_eq!(input.gpio, key.gpio, "{} {}: {}", board.id, model.id, input.name);
            }
            for common in board.common_keys {
                assert!(model.key(*common).is_some(), "{} lacks the common key {common:?}", model.id);
            }
        }
    }
}

/// A model ID names one model in every board, so `Hello`'s model ID is
/// never ambiguous.
#[test]
fn model_ids_are_unique() {
    let ids: Vec<&str> = BOARDS.iter().flat_map(|b| b.models.iter().map(|m| m.id)).collect();
    for (i, id) in ids.iter().enumerate() {
        assert!(!ids[..i].contains(id), "{id} twice");
    }
    assert_eq!(ids.len(), 15);
}

/// Only the COSMOX and its S16 are checked on a pad. Every other board
/// and model is `unverified` in every section.
#[test]
fn the_new_boards_are_unverified() {
    for board in &BOARDS[1..] {
        let s = board.status;
        for status in [s.inputs, s.leds, s.screen, s.bootsel, s.reserved] {
            assert_eq!(status, Status::Unverified, "{}", board.id);
        }
        assert!(matches!(s.sticks, None | Some(Status::Unverified)), "{}", board.id);
    }
    for board in BOARDS {
        for model in board.models {
            if model.id == "haute42-s16" {
                continue;
            }
            let s = model.status;
            for status in [s.keys, s.leds, s.positions, s.labels] {
                assert_eq!(status, Status::Unverified, "{}", model.id);
            }
        }
    }
}

#[test]
fn the_cosmox_models() {
    let b = &haute42_cosmox::BOARD;
    let ids: Vec<&str> = b.models.iter().map(|m| m.id).collect();
    assert_eq!(ids, ["haute42-s16", "haute42-s13", "haute42-t16", "haute42-t13", "haute42-r16", "haute42-e16"]);
    // The T models have a large thumb Up key; the S, R and E models a
    // jumbo one.
    let up = |m: &padii_boards::Model| m.key(haute42_cosmox::keys::UP).map(|k| k.size);
    assert_eq!(up(&haute42_cosmox::T16), Some(Size::Large));
    assert_eq!(up(&haute42_cosmox::T13), Some(Size::Large));
    assert_eq!(up(&haute42_cosmox::R16), Some(Size::Jumbo));
    assert_eq!(up(&haute42_cosmox::E16), Some(Size::Jumbo));
    // The E16 is a mirror image: the direction keys are at the right of
    // the action keys.
    let e16 = &haute42_cosmox::E16;
    let x = |id| e16.key(id).map(|k| k.x).unwrap();
    assert!(x(haute42_cosmox::keys::LEFT) > x(haute42_cosmox::keys::B3));
}

#[test]
fn the_c_at_has_three_up_keys_and_two_r3_keys() {
    use haute42_cosmox_cat::{BOARD, keys};
    assert_eq!(BOARD.input(keys::UP).map(|i| i.gpio), Some(2));
    assert_eq!(BOARD.input(keys::UP2).map(|i| i.gpio), Some(29));
    assert_eq!(BOARD.input(keys::UP3).map(|i| i.gpio), Some(27));
    assert_eq!(BOARD.input(keys::R3B).map(|i| i.gpio), Some(25));
    assert_eq!(BOARD.leds.count, 50);
    assert_eq!(BOARD.default_model.keys.len(), 23);
}

#[test]
fn the_m_boards_have_the_cosmox_pins() {
    let cosmox = haute42_cosmox::BOARD.inputs;
    assert_eq!(haute42_cosmox_m_lite::BOARD.inputs, cosmox);
    assert_eq!(haute42_cosmox_m_ultra::BOARD.inputs, cosmox);
    assert_eq!(haute42_cosmox_m_lite::BOARD.leds.count, 36);
    assert_eq!(haute42_cosmox_m_ultra::BOARD.leds.count, 46);
    assert_eq!(haute42_cosmox_m_ultra::BOARD.models.len(), 5);
}

/// The C16-S has four pills; every other key of every model is round.
#[test]
fn the_c16_s_pills() {
    use haute42_cosmox_m_ultra::{C16_S, keys};
    let shape = |id| C16_S.key(id).map(|k| k.shape);
    assert_eq!(shape(keys::L3), Some(Shape::Pill { length: 390, angle: 120 }));
    assert_eq!(shape(keys::UP), Some(Shape::Pill { length: 390, angle: 120 }));
    assert_eq!(shape(keys::R3), Some(Shape::Pill { length: 390, angle: 60 }));
    assert_eq!(shape(keys::UP2), Some(Shape::Pill { length: 390, angle: 60 }));
    let pills = BOARDS
        .iter()
        .flat_map(|b| b.models.iter())
        .flat_map(|m| m.keys.iter())
        .filter(|k| matches!(k.shape, Shape::Pill { .. }))
        .count();
    assert_eq!(pills, 4);
}

/// The two boards with analog sticks: GPIO 26 and 27 left, 28 and 29
/// right, both axes inverted (GP2040-CE's INVERT_XY).
#[test]
fn the_analog_sticks() {
    for board in [&haute42_cosmox_cas::BOARD, &haute42_cosmox_x_analog::BOARD] {
        let [left, right] = board.sticks else { panic!("{}: two sticks", board.id) };
        assert_eq!(
            (left.side, left.x.gpio, left.x.channel, left.y.gpio, left.y.channel),
            (StickSide::Left, 26, 0, 27, 1)
        );
        assert_eq!((right.side, right.x.channel, right.y.channel), (StickSide::Right, 2, 3));
        assert!(left.x.invert && left.y.invert && right.x.invert && right.y.invert);
        assert_eq!(board.status.sticks, Some(Status::Unverified));
        // No key input on a stick pin.
        assert!((26..=29).all(|g| board.input_by_gpio(g).is_none()), "{}", board.id);
    }
    let without: Vec<&str> = BOARDS.iter().filter(|b| b.sticks.is_empty()).map(|b| b.id).collect();
    assert_eq!(without, ["haute42-cosmox", "haute42-cosmox-cat", "haute42-cosmox-m-lite", "haute42-cosmox-m-ultra"]);
}
