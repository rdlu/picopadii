//! The direction stages other than SOCD: invert and 4-way (design §6.4
//! step 3, the direction modifiers) and the D-pad mode (step 5).
//!
//! Cost: bit operations on one byte; 4-way also walks a list of at most
//! four held directions.

use crate::frame::{STICK_CENTER, STICK_MAX, STICK_MIN};
use crate::{Dpad, Frame};

/// Swaps left and right (`x`) and up and down (`y`).
pub const fn invert(d: Dpad, x: bool, y: bool) -> Dpad {
    let mut out = d.0 & Dpad::ALL.0;
    if x {
        out = (out & !Dpad::HORIZONTAL.0) | swap(out, Dpad::LEFT.0, Dpad::RIGHT.0);
    }
    if y {
        out = (out & !Dpad::VERTICAL.0) | swap(out, Dpad::UP.0, Dpad::DOWN.0);
    }
    Dpad(out)
}

/// The bits `a` and `b` of `d`, exchanged.
const fn swap(d: u8, a: u8, b: u8) -> u8 {
    (if d & a != 0 { b } else { 0 }) | (if d & b != 0 { a } else { 0 })
}

/// The 4-way restriction: the output is one direction at most, like a
/// 4-way lever.
///
/// The rule: **the direction pressed last wins**. When it is released,
/// the newest of the directions still held takes over. Directions that go
/// down in the same pass are ordered up, down, left, right, the first one
/// winning (so up + right pressed at once gives up).
///
/// It runs before SOCD (design §6.4), so it also decides between opposing
/// directions, and the SOCD mode has nothing left to clean while 4-way is
/// on.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct FourWay {
    /// The held directions, oldest first.
    order: [Dpad; 4],
    len: u8,
}

/// The tie order of [`FourWay`], last pushed = winner.
const PUSH_ORDER: [Dpad; 4] = [Dpad::RIGHT, Dpad::LEFT, Dpad::DOWN, Dpad::UP];

impl FourWay {
    pub const fn new() -> Self {
        Self { order: [Dpad::NONE; 4], len: 0 }
    }

    /// Records `input` and returns the one direction to send (or none).
    pub fn update(&mut self, input: Dpad) -> Dpad {
        let input = input & Dpad::ALL;
        // Drop the released directions, keeping the order.
        let mut held = Dpad::NONE;
        let mut kept = 0;
        for i in 0..self.len as usize {
            let d = self.order[i];
            if input.contains(d) {
                self.order[kept] = d;
                held |= d;
                kept += 1;
            }
        }
        // Push the new ones.
        let down = input & !held;
        if !down.is_empty() {
            for d in PUSH_ORDER {
                if down.contains(d) {
                    self.order[kept] = d;
                    kept += 1;
                }
            }
        }
        #[allow(clippy::cast_possible_truncation, reason = "at most the 4 directions of `order`")]
        let len = kept as u8;
        self.len = len;
        if kept == 0 { Dpad::NONE } else { self.order[kept - 1] }
    }
}

/// Where the directions go out.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum DpadMode {
    /// As the D-pad (hat).
    #[default]
    Digital,
    /// As the left stick, at full deflection; the D-pad stays empty.
    LeftStick,
    /// As the right stick, at full deflection; the D-pad stays empty.
    RightStick,
}

impl DpadMode {
    /// The next mode, for a cycle key: digital, left, right, digital, ….
    pub const fn next(self) -> Self {
        match self {
            Self::Digital => Self::LeftStick,
            Self::LeftStick => Self::RightStick,
            Self::RightStick => Self::Digital,
        }
    }

    /// Puts the cleaned directions `d` into `frame`: the D-pad, or one
    /// stick. In a stick mode the whole stick is written each pass (centre
    /// when no direction is held), so it overrides that stick. A stick
    /// that the mode does not use is centred each pass, so a mode change
    /// while a direction is held leaves no stick deflected (2026-11-03);
    /// the analog sticks (`analog::combine`) write theirs after this. The
    /// triggers are not touched. A diagonal is the full corner, as on
    /// GP2040-CE (so its length is √2 of a cardinal).
    pub fn apply(self, d: Dpad, frame: &mut Frame) {
        const CENTRE: (u16, u16) = (STICK_CENTER, STICK_CENTER);
        match self {
            Self::Digital => {
                frame.dpad = d;
                frame.left = CENTRE;
                frame.right = CENTRE;
            }
            Self::LeftStick => {
                frame.dpad = Dpad::NONE;
                frame.left = stick(d);
                frame.right = CENTRE;
            }
            Self::RightStick => {
                frame.dpad = Dpad::NONE;
                frame.left = CENTRE;
                frame.right = stick(d);
            }
        }
    }
}

/// Directions to a stick position on the `u16` scale (0 = left, up). An
/// axis with both or neither direction is centred.
pub const fn stick(d: Dpad) -> (u16, u16) {
    (axis(d, Dpad::LEFT, Dpad::RIGHT), axis(d, Dpad::UP, Dpad::DOWN))
}

const fn axis(d: Dpad, low: Dpad, high: Dpad) -> u16 {
    match (d.contains(low), d.contains(high)) {
        (true, false) => STICK_MIN,
        (false, true) => STICK_MAX,
        _ => STICK_CENTER,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::Lcg;
    use std::vec::Vec;

    const U: u8 = Dpad::UP.0;
    const D: u8 = Dpad::DOWN.0;
    const L: u8 = Dpad::LEFT.0;
    const R: u8 = Dpad::RIGHT.0;

    #[test]
    fn invert_swaps_each_axis_alone() {
        for input in 0..16u8 {
            let d = Dpad(input);
            assert_eq!(invert(d, false, false), d);
            let x = invert(d, true, false);
            assert_eq!(x & Dpad::VERTICAL, d & Dpad::VERTICAL);
            assert_eq!(x.contains(Dpad::LEFT), d.contains(Dpad::RIGHT));
            assert_eq!(x.contains(Dpad::RIGHT), d.contains(Dpad::LEFT));
            let y = invert(d, false, true);
            assert_eq!(y & Dpad::HORIZONTAL, d & Dpad::HORIZONTAL);
            assert_eq!(y.contains(Dpad::UP), d.contains(Dpad::DOWN));
            assert_eq!(y.contains(Dpad::DOWN), d.contains(Dpad::UP));
            assert_eq!(invert(invert(d, true, true), true, true), d);
        }
        assert_eq!(invert(Dpad(U | L), true, true), Dpad(D | R));
        assert_eq!(invert(Dpad(0xF0 | U), false, false), Dpad(U));
    }

    fn four_way(inputs: &[u8]) -> Vec<u8> {
        let mut f = FourWay::new();
        inputs.iter().map(|&i| f.update(Dpad(i)).0).collect()
    }

    #[test]
    fn four_way_newest_wins_and_falls_back() {
        // Up, then right (right is newer), release right: back to up.
        assert_eq!(four_way(&[U, U | R, U, 0]), [U, R, U, 0]);
        // Left, down, up; release up, then down: down, then left.
        assert_eq!(four_way(&[L, L | D, L | D | U, L | D, L]), [L, D, U, D, L]);
        // Release the older one: the newest stays.
        assert_eq!(four_way(&[U, U | R, R]), [U, R, R]);
    }

    #[test]
    fn four_way_ties_go_up_down_left_right() {
        for (input, want) in [(U | R, U), (D | L, D), (L | R, L), (U | D | L | R, U), (D | R, D)] {
            assert_eq!(four_way(&[input]), [want], "{input:04b}");
        }
        // Held left, then up + right at once: up.
        assert_eq!(four_way(&[L, L | U | R, L | R]), [L, U, R]);
    }

    #[test]
    fn four_way_gives_at_most_one_held_direction() {
        let mut rng = Lcg(42);
        let mut f = FourWay::new();
        let mut input = 0u8;
        let mut prev_out = 0u8;
        for step in 0..100_000 {
            let prev_in = input;
            if rng.next().is_multiple_of(4) {
                input = rng.next() as u8 & 0x0F;
            } else {
                input ^= 1 << (rng.next() % 4);
            }
            let out = f.update(Dpad(input)).0;
            assert!(out.count_ones() <= 1, "step {step}");
            assert_eq!(out & !input, 0, "step {step}: not held");
            assert_eq!(out == 0, input == 0, "step {step}: held but none");
            // A winner that is still held changes only for a new press.
            if prev_out & input != 0 && out != prev_out {
                assert_ne!(input & !prev_in, 0, "step {step}: changed with no new press");
            }
            // A new press alone in its pass always wins.
            let down = input & !prev_in;
            if down.count_ones() == 1 {
                assert_eq!(out, down, "step {step}: the newest lost");
            }
            prev_out = out;
        }
    }

    #[test]
    fn stick_values() {
        assert_eq!(stick(Dpad::NONE), (STICK_CENTER, STICK_CENTER));
        assert_eq!(stick(Dpad(U)), (STICK_CENTER, STICK_MIN));
        assert_eq!(stick(Dpad(D | R)), (STICK_MAX, STICK_MAX));
        assert_eq!(stick(Dpad(U | L)), (STICK_MIN, STICK_MIN));
        // Off SOCD may leave opposing directions: centred.
        assert_eq!(stick(Dpad(L | R | D)), (STICK_CENTER, STICK_MAX));
    }

    #[test]
    fn dpad_mode_writes_the_dpad_or_one_stick() {
        let mut f = Frame { right: (1, 2), left_trigger: 9, ..Frame::default() };
        DpadMode::Digital.apply(Dpad(U | R), &mut f);
        assert_eq!(f.dpad, Dpad(U | R));
        assert_eq!(f.left, (STICK_CENTER, STICK_CENTER));

        DpadMode::LeftStick.apply(Dpad(U | R), &mut f);
        assert_eq!(f.dpad, Dpad::NONE);
        assert_eq!(f.left, (STICK_MAX, STICK_MIN));
        assert_eq!(f.right, (STICK_CENTER, STICK_CENTER), "the stick the mode does not use is centred");
        assert_eq!(f.left_trigger, 9);

        // Released: the stick goes back to the centre.
        DpadMode::LeftStick.apply(Dpad::NONE, &mut f);
        assert_eq!(f.left, (STICK_CENTER, STICK_CENTER));

        DpadMode::RightStick.apply(Dpad(D | L), &mut f);
        assert_eq!(f.dpad, Dpad::NONE);
        assert_eq!(f.right, (STICK_MIN, STICK_MAX));
        assert_eq!(f.left, (STICK_CENTER, STICK_CENTER));
    }

    #[test]
    fn dpad_mode_cycles() {
        assert_eq!(DpadMode::Digital.next(), DpadMode::LeftStick);
        assert_eq!(DpadMode::LeftStick.next(), DpadMode::RightStick);
        assert_eq!(DpadMode::RightStick.next(), DpadMode::Digital);
    }

    /// A D-pad mode change while Left is held: the stick of the old mode
    /// goes back to the centre (2026-11-03: it stayed at the left before).
    #[test]
    fn a_mode_change_centres_the_old_stick() {
        let mut frame = Frame::default();
        DpadMode::LeftStick.apply(Dpad(L), &mut frame);
        assert_eq!(frame.left, (STICK_MIN, STICK_CENTER));
        DpadMode::Digital.apply(Dpad(L), &mut frame);
        assert_eq!(
            (frame.dpad, frame.left, frame.right),
            (Dpad(L), (STICK_CENTER, STICK_CENTER), (STICK_CENTER, STICK_CENTER))
        );
        DpadMode::RightStick.apply(Dpad(L), &mut frame);
        assert_eq!((frame.left, frame.right), ((STICK_CENTER, STICK_CENTER), (STICK_MIN, STICK_CENTER)));
        DpadMode::LeftStick.apply(Dpad(L), &mut frame);
        assert_eq!((frame.left, frame.right), ((STICK_MIN, STICK_CENTER), (STICK_CENTER, STICK_CENTER)));
    }
}
