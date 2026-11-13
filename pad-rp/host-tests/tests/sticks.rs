//! The analog sticks' burst plan and positions (`pad-rp/src/sticks.rs`),
//! with the two boards that have sticks: the C-AS and the X Series
//! Analog. The firmware builds only the COSMOX (no stick), so these
//! tests are the only run of this code until a stick board is built.
//! No board with sticks has been tested on hardware.
//!
//! The expected values come from the board files (GPIO 26 to 29 are ADC
//! channels 0 to 3, the RP2040 datasheet §4.9) and from the ADC's
//! round-robin order (the RP2040 datasheet §4.9.2: the channels of
//! `RROBIN` in turn, from `AINSEL`), worked by hand.

use pad_rp_host_tests::board;
use pad_rp_host_tests::sticks::{Plan, Positions, Sticks};
use padii_boards::{Stick, StickAxis, StickSide, haute42_cosmox, haute42_cosmox_cas, haute42_cosmox_x_analog};
use padii_core::analog::{ADC_MAX, ADC_MID, CENTRE_SAMPLES};
use padii_core::frame::{STICK_CENTER, STICK_MAX, STICK_MIN};

#[test]
fn the_cosmox_has_no_stick() {
    const { assert!(!board::HAS_STICKS) };
    let plan = Plan::of(board::STICKS);
    assert_eq!((plan.mask, plan.count), (0, 0));
    assert!(haute42_cosmox::BOARD.sticks.is_empty());
}

#[test]
fn the_stick_boards_read_four_channels_in_order() {
    for b in [&haute42_cosmox_cas::BOARD, &haute42_cosmox_x_analog::BOARD] {
        let plan = Plan::of(b.sticks);
        // Left: GPIO 26 (channel 0) and 27 (1); right: 28 (2) and 29 (3).
        assert_eq!(plan.mask, 0b1111, "{}", b.id);
        assert_eq!((plan.count, plan.first), (4, 0));
        assert_eq!(plan.places, [(0, 1), (2, 3)]);
    }
}

const fn axis(channel: u8, invert: bool) -> StickAxis {
    StickAxis { gpio: 26 + channel, channel, invert }
}

#[test]
fn a_plan_follows_the_channel_order_not_the_file_order() {
    // A right stick on channels 3 (x) and 1 (y), then a left stick on 2
    // (x) and 0 (y): the burst is 0, 1, 2, 3.
    let sticks = [
        Stick { side: StickSide::Right, x: axis(3, false), y: axis(1, false) },
        Stick { side: StickSide::Left, x: axis(2, false), y: axis(0, false) },
    ];
    let plan = Plan::of(&sticks);
    assert_eq!((plan.mask, plan.count, plan.first), (0b1111, 4, 0));
    assert_eq!(plan.places, [(3, 1), (2, 0)]);
    // One stick on channels 2 and 3: a burst of two from channel 2.
    let one = [Stick { side: StickSide::Left, x: axis(2, false), y: axis(3, false) }];
    let plan = Plan::of(&one);
    assert_eq!((plan.mask, plan.count, plan.first, plan.places[0]), (0b1100, 2, 2, (0, 1)));
}

#[test]
fn the_cas_sticks_centre_then_move() {
    // The C-AS inverts both axes of both sticks.
    let mut s = Sticks::new(haute42_cosmox_cas::BOARD.sticks);
    let rest = [ADC_MID; 4];
    let centre = Some((STICK_CENTER, STICK_CENTER));
    for _ in 0..CENTRE_SAMPLES {
        assert_eq!(s.update(&rest), Positions { left: centre, right: centre });
    }
    // Left stick: ADC X at 0 (inverted: right), Y at the middle. Right
    // stick: X at the middle, Y at the top (inverted: up).
    let p = s.update(&[0, ADC_MID, ADC_MID, ADC_MAX]);
    assert_eq!(p.left, Some((STICK_MAX, STICK_CENTER)));
    assert_eq!(p.right, Some((STICK_CENTER, STICK_MIN)));
}

#[test]
fn a_one_sided_board_leaves_the_other_side_alone() {
    let one = [Stick { side: StickSide::Right, x: axis(0, false), y: axis(1, false) }];
    let mut s = Sticks::new(&one);
    for _ in 0..CENTRE_SAMPLES {
        s.update(&[ADC_MID; 4]);
    }
    let p = s.update(&[ADC_MAX, ADC_MID, 0, 0]);
    assert_eq!(p, Positions { left: None, right: Some((STICK_MAX, STICK_CENTER)) });
}
