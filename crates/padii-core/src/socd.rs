//! The `socd` stage: Simultaneous Opposing Cardinal Directions cleaning
//! (design §6.4 step 4).
//!
//! Each axis is cleaned on its own. Only an axis with both of its
//! directions held is changed; the other axis passes through. So with
//! left + right + up held, neutral mode gives up.
//!
//! | Mode | Up + down | Left + right |
//! |---|---|---|
//! | [`Neutral`](SocdMode::Neutral) | neither | neither |
//! | [`LastWins`](SocdMode::LastWins) | the one pressed last | the one pressed last |
//! | [`UpPriority`](SocdMode::UpPriority) | up | neither |
//! | [`FirstWins`](SocdMode::FirstWins) | the one pressed first | the one pressed first |
//! | [`Off`](SocdMode::Off) | both | both |
//!
//! Last and first wins need the press order. [`Socd`] keeps, per axis,
//! which direction went down most recently. When both directions of an
//! axis go down in the same pass, there is no order: last and first wins
//! give neither (as neutral) until one of them is released and pressed
//! again.
//!
//! The state is tracked in every mode, so a mode change (a hotkey) takes
//! effect on the next pass with the right order.
//!
//! Cost: a few bit operations on one byte. No loops.

use crate::Dpad;

/// The SOCD cleaning mode. GP2040-CE has the same five.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum SocdMode {
    /// Opposing directions cancel: neither is sent.
    #[default]
    Neutral,
    /// The direction pressed last wins (GP2040-CE "second input priority").
    LastWins,
    /// Up wins on the vertical axis; left + right is neutral. The
    /// hitbox convention.
    UpPriority,
    /// The direction pressed first wins.
    FirstWins,
    /// No cleaning: opposing directions go out as pressed.
    Off,
}

impl SocdMode {
    /// The mode to run on a host that may not get opposing directions
    /// (PS3, PS4, Switch, …; the identity knows): there [`Off`](Self::Off)
    /// becomes [`Neutral`](Self::Neutral). Other modes stay.
    pub const fn for_host(self, host_needs_clean: bool) -> Self {
        match self {
            Self::Off if host_needs_clean => Self::Neutral,
            m => m,
        }
    }

    /// The next mode, for a cycle key: neutral, last wins, up priority,
    /// first wins, off, neutral, ….
    pub const fn next(self) -> Self {
        match self {
            Self::Neutral => Self::LastWins,
            Self::LastWins => Self::UpPriority,
            Self::UpPriority => Self::FirstWins,
            Self::FirstWins => Self::Off,
            Self::Off => Self::Neutral,
        }
    }
}

/// The state of the SOCD stage: the press order on each axis.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Socd {
    /// The input of the last pass.
    prev: Dpad,
    /// Per axis, the direction that went down last, alone in its pass.
    /// Empty on an axis whose last press was a tie (or none yet).
    newer: Dpad,
}

impl Socd {
    pub const fn new() -> Self {
        Self { prev: Dpad::NONE, newer: Dpad::NONE }
    }

    /// Cleans `input` with `mode` and records the press order.
    pub fn update(&mut self, mode: SocdMode, input: Dpad) -> Dpad {
        let input = input & Dpad::ALL;
        let down = input & !self.prev;
        self.prev = input;
        self.newer = track(self.newer, down, Dpad::VERTICAL);
        self.newer = track(self.newer, down, Dpad::HORIZONTAL);
        clean(mode, input, self.newer, Dpad::VERTICAL) | clean(mode, input, self.newer, Dpad::HORIZONTAL)
    }
}

/// Updates the press order of one axis from the directions that went down.
fn track(newer: Dpad, down: Dpad, axis: Dpad) -> Dpad {
    let down = down & axis;
    if down.is_empty() {
        newer
    } else if down == axis {
        newer & !axis // both at once: no order
    } else {
        (newer & !axis) | down
    }
}

/// The output of one axis.
fn clean(mode: SocdMode, input: Dpad, newer: Dpad, axis: Dpad) -> Dpad {
    let held = input & axis;
    if held != axis {
        return held;
    }
    match mode {
        SocdMode::Off => axis,
        SocdMode::Neutral => Dpad::NONE,
        SocdMode::UpPriority => axis & Dpad::UP,
        SocdMode::LastWins => newer & axis,
        // The other one, if there is an order.
        SocdMode::FirstWins if (newer & axis).is_empty() => Dpad::NONE,
        SocdMode::FirstWins => axis & !newer,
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

    const MODES: [SocdMode; 5] =
        [SocdMode::Neutral, SocdMode::LastWins, SocdMode::UpPriority, SocdMode::FirstWins, SocdMode::Off];

    /// Runs a sequence of inputs and returns the outputs.
    fn run(mode: SocdMode, inputs: &[u8]) -> Vec<u8> {
        let mut s = Socd::new();
        inputs.iter().map(|&i| s.update(mode, Dpad(i)).0).collect()
    }

    /// The expected output for one of the 16 combinations, reached from
    /// nothing held in one pass (so opposing directions are a tie).
    fn expected_from_rest(mode: SocdMode, input: u8) -> u8 {
        let axis = |pair: u8| -> u8 {
            let held = input & pair;
            if held != pair {
                return held;
            }
            match mode {
                SocdMode::Off => pair,
                SocdMode::UpPriority => pair & U,
                // A tie: no order, neutral.
                SocdMode::Neutral | SocdMode::LastWins | SocdMode::FirstWins => 0,
            }
        };
        axis(U | D) | axis(L | R)
    }

    /// Every mode over all 16 combinations, pressed at once from rest.
    #[test]
    fn table_all_combinations_from_rest() {
        for mode in MODES {
            for input in 0..16u8 {
                let out = run(mode, &[input])[0];
                assert_eq!(out, expected_from_rest(mode, input), "{mode:?} input {input:04b}");
            }
        }
    }

    /// Every mode over all 16 combinations, with an order: the
    /// directions go down one at a time, in the order up, down, left,
    /// right (so down is newer than up, right newer than left).
    #[test]
    fn table_all_combinations_in_order() {
        for mode in MODES {
            for input in 0..16u8 {
                let steps: Vec<u8> = (0..4).map(|n| input & ((1 << (n + 1)) - 1)).collect();
                let out = *run(mode, &steps).last().unwrap();
                let axis = |first: u8, last: u8| -> u8 {
                    let held = input & (first | last);
                    if held != first | last {
                        return held;
                    }
                    match mode {
                        SocdMode::Neutral => 0,
                        SocdMode::LastWins => last,
                        SocdMode::FirstWins => first,
                        SocdMode::UpPriority => first & U,
                        SocdMode::Off => first | last,
                    }
                };
                assert_eq!(out, axis(U, D) | axis(L, R), "{mode:?} input {input:04b}");
            }
        }
    }

    #[test]
    fn up_priority_is_neutral_on_the_horizontal() {
        assert_eq!(run(SocdMode::UpPriority, &[D, U | D, U | D | L | R]), [D, U, U]);
        assert_eq!(run(SocdMode::UpPriority, &[L, L | R]), [L, 0]);
    }

    #[test]
    fn last_wins_follows_the_newest_press() {
        // Hold left, press right, release right, press it again, release left.
        let out = run(SocdMode::LastWins, &[L, L | R, L, L | R, R]);
        assert_eq!(out, [L, R, L, R, R]);
        // Hold right, press left: left.
        assert_eq!(run(SocdMode::LastWins, &[R, L | R, L | R]), [R, L, L]);
        // Release the older one and press it again: it is newer now.
        assert_eq!(run(SocdMode::LastWins, &[U, U | D, D, U | D]), [U, D, D, U]);
    }

    #[test]
    fn first_wins_keeps_the_held_one() {
        assert_eq!(run(SocdMode::FirstWins, &[L, L | R, R, L | R]), [L, L, R, R]);
        assert_eq!(run(SocdMode::FirstWins, &[D, U | D, U]), [D, D, U]);
    }

    #[test]
    fn a_tie_is_neutral_until_one_is_pressed_again() {
        for mode in [SocdMode::LastWins, SocdMode::FirstWins] {
            let out = run(mode, &[L | R, L | R, R, L | R]);
            let won = if mode == SocdMode::LastWins { L } else { R };
            assert_eq!(out, [0, 0, R, won], "{mode:?}");
        }
    }

    #[test]
    fn the_order_is_kept_across_a_mode_change() {
        let mut s = Socd::new();
        s.update(SocdMode::Off, Dpad(L));
        assert_eq!(s.update(SocdMode::Off, Dpad(L | R)).0, L | R);
        assert_eq!(s.update(SocdMode::LastWins, Dpad(L | R)).0, R);
        assert_eq!(s.update(SocdMode::FirstWins, Dpad(L | R)).0, L);
    }

    #[test]
    fn high_bits_are_dropped() {
        assert_eq!(run(SocdMode::Off, &[0xF0 | U]), [U]);
    }

    #[test]
    fn off_becomes_neutral_only_where_the_host_needs_it() {
        assert_eq!(SocdMode::Off.for_host(true), SocdMode::Neutral);
        assert_eq!(SocdMode::Off.for_host(false), SocdMode::Off);
        assert_eq!(SocdMode::LastWins.for_host(true), SocdMode::LastWins);
    }

    #[test]
    fn next_cycles_through_all_five() {
        let mut m = SocdMode::Neutral;
        for want in [SocdMode::LastWins, SocdMode::UpPriority, SocdMode::FirstWins, SocdMode::Off, SocdMode::Neutral] {
            m = m.next();
            assert_eq!(m, want);
        }
    }

    /// Random walks over the 16 combinations: with any mode but off, the
    /// output never has opposing directions, never has a direction that
    /// is not held, and keeps an axis with one direction as it is.
    #[test]
    fn random_inputs_never_give_opposing_directions() {
        let mut rng = Lcg(0x5EED);
        for mode in [SocdMode::Neutral, SocdMode::LastWins, SocdMode::UpPriority, SocdMode::FirstWins] {
            let mut s = Socd::new();
            let mut input = 0u8;
            for step in 0..100_000 {
                // Mostly one key changes per pass, sometimes several.
                if rng.next().is_multiple_of(4) {
                    input = rng.next() as u8 & 0x0F;
                } else {
                    input ^= 1 << (rng.next() % 4);
                }
                let out = s.update(mode, Dpad(input));
                assert!(!out.has_opposing(), "{mode:?} step {step}: {input:04b} -> {:04b}", out.0);
                assert_eq!(out.0 & !input, 0, "{mode:?} step {step}: not held");
                for pair in [U | D, L | R] {
                    if (input & pair).count_ones() == 1 {
                        assert_eq!(out.0 & pair, input & pair, "{mode:?} step {step}: single changed");
                    }
                }
            }
        }
    }
}
