//! Golden tests of the player. The expected outputs come from the
//! owner's rules (2026-11-10) by hand, written next to each check, not
//! from the code. The macros run in the whole pipeline, so SOCD, invert
//! and turbo act on them as on the pad.

use super::*;
use crate::fnkey::KeyPass;
use crate::map::Action;
use crate::pipeline::{Pipeline, Settings};
use crate::socd::SocdMode;
use crate::{Frame, PinMap, PinSample};

const UP: usize = 1;
const LEFT: usize = 3;
const RIGHT: usize = 4;
const A: usize = 5;
/// Two macro keys: no action in the map.
const M: usize = 10;
const N: usize = 11;

const MAP: PinMap = PinMap::empty()
    .with(UP, Action::Dpad(Dpad::UP))
    .with(LEFT, Action::Dpad(Dpad::LEFT))
    .with(RIGHT, Action::Dpad(Dpad::RIGHT))
    .with(A, Action::Button(Buttons::SOUTH));

const MS: u64 = 1000;
const S: Buttons = Buttons::SOUTH;
const NB: Buttons = Buttons::NONE;

fn step(buttons: Buttons, dpad: Dpad, hold_ms: u16, wait_ms: u16) -> MacroStep {
    MacroStep::new(buttons, dpad, hold_ms, wait_ms)
}

/// The test macro: South 10 ms, wait 5 ms, Right 10 ms. One play is
/// 25 ms: South in [0, 10), nothing in [10, 15), Right in [15, 25).
fn fireball() -> [MacroStep; 2] {
    [step(S, Dpad::NONE, 10, 5), step(NB, Dpad::RIGHT, 10, 0)]
}

/// A pipeline with macro 0 on `M` (`repeat`, `queue` as given) and
/// `settings`.
fn with_macro(repeat: bool, queue: bool, settings: Settings) -> Pipeline {
    let mut set = MacroSet::new();
    set.add(0, fireball(), repeat, queue).unwrap();
    let mut p = Pipeline::new(settings, 0);
    p.macros.load(&set);
    p.macros.set_keys(MacroKeys::NONE.with_game(M, Some(0)));
    p
}

/// One pass at `t_us` with `held` game pins.
fn at(p: &mut Pipeline, held: &[usize], t_us: u64) -> (Buttons, Dpad) {
    let game = PinSample(held.iter().fold(0, |m, k| m | 1 << k));
    let mut f = Frame::default();
    p.map_keys(&KeyPass { game, ..KeyPass::default() }, t_us, &MAP, &MAP, &mut f);
    (f.buttons, f.dpad)
}

/// [`at`] in whole ms.
fn ms(p: &mut Pipeline, held: &[usize], t: u64) -> (Buttons, Dpad) {
    at(p, held, t * MS)
}

const NOTHING: (Buttons, Dpad) = (NB, Dpad::NONE);
const SOUTH: (Buttons, Dpad) = (S, Dpad::NONE);
const RIGHT_: (Buttons, Dpad) = (NB, Dpad::RIGHT);

#[test]
fn plays_once_on_its_schedule() {
    let mut p = with_macro(false, false, Settings::new());
    assert_eq!(ms(&mut p, &[], 99), NOTHING);
    // Down at 100: South in [100, 110), nothing to 115, Right to 125.
    assert_eq!(ms(&mut p, &[M], 100), SOUTH);
    assert_eq!(at(&mut p, &[M], 109_999), SOUTH);
    assert_eq!(ms(&mut p, &[M], 110), NOTHING);
    assert_eq!(at(&mut p, &[M], 114_999), NOTHING);
    assert_eq!(ms(&mut p, &[M], 115), RIGHT_);
    assert_eq!(at(&mut p, &[M], 124_999), RIGHT_);
    assert_eq!(ms(&mut p, &[M], 125), NOTHING);
    assert_eq!(p.macros.playing(), None);
    // Still held: it does not play again.
    assert_eq!(ms(&mut p, &[M], 200), NOTHING);
    // Up, then down: a new play.
    assert_eq!(ms(&mut p, &[], 201), NOTHING);
    assert_eq!(ms(&mut p, &[M], 202), SOUTH);
    assert_eq!(ms(&mut p, &[M], 217), RIGHT_);
}

#[test]
fn the_key_released_early_plays_to_the_end() {
    let mut p = with_macro(false, false, Settings::new());
    assert_eq!(ms(&mut p, &[M], 100), SOUTH);
    assert_eq!(ms(&mut p, &[], 102), SOUTH);
    assert_eq!(ms(&mut p, &[], 112), NOTHING);
    assert_eq!(ms(&mut p, &[], 120), RIGHT_);
    assert_eq!(ms(&mut p, &[], 125), NOTHING);
}

#[test]
fn repeat_plays_while_held_and_stops_at_the_step_end() {
    let mut p = with_macro(true, false, Settings::new());
    // Plays at 0 and 25: South [25, 35), Right [40, 50).
    assert_eq!(ms(&mut p, &[M], 0), SOUTH);
    assert_eq!(ms(&mut p, &[M], 20), RIGHT_);
    assert_eq!(ms(&mut p, &[M], 25), SOUTH);
    assert_eq!(ms(&mut p, &[M], 41), RIGHT_);
    // Up at 42, in the Right step: Right to its end at 50, then nothing.
    assert_eq!(ms(&mut p, &[], 42), RIGHT_);
    assert_eq!(at(&mut p, &[], 49_999), RIGHT_);
    assert_eq!(ms(&mut p, &[], 50), NOTHING);
    assert_eq!(p.macros.playing(), None);
    assert_eq!(ms(&mut p, &[], 60), NOTHING);

    // Up in step 0's wait (at 12): the step ends at 15, no Right.
    let mut p = with_macro(true, false, Settings::new());
    assert_eq!(ms(&mut p, &[M], 0), SOUTH);
    assert_eq!(ms(&mut p, &[], 12), NOTHING);
    assert_eq!(ms(&mut p, &[], 15), NOTHING);
    assert_eq!(ms(&mut p, &[], 20), NOTHING);
    assert_eq!(p.macros.playing(), None);

    // A press again while it still plays has no effect (repeat ignores
    // `again`): it ends at the step end.
    let mut p = with_macro(true, true, Settings::new());
    assert_eq!(ms(&mut p, &[M], 0), SOUTH);
    assert_eq!(ms(&mut p, &[], 2), SOUTH);
    assert_eq!(ms(&mut p, &[M], 4), SOUTH);
    assert_eq!(ms(&mut p, &[M], 10), NOTHING);
    assert_eq!(ms(&mut p, &[M], 15), NOTHING);
    assert_eq!(p.macros.playing(), None);
}

#[test]
fn ignore_drops_a_press_while_it_plays() {
    let mut p = with_macro(false, false, Settings::new());
    assert_eq!(ms(&mut p, &[M], 0), SOUTH);
    assert_eq!(ms(&mut p, &[], 2), SOUTH);
    assert_eq!(ms(&mut p, &[M], 5), SOUTH);
    assert_eq!(ms(&mut p, &[], 7), SOUTH);
    assert_eq!(ms(&mut p, &[], 24), RIGHT_);
    // No second play.
    assert_eq!(ms(&mut p, &[], 25), NOTHING);
    assert_eq!(ms(&mut p, &[], 30), NOTHING);
}

#[test]
fn queue_plays_twice_and_drops_the_third_press() {
    let mut p = with_macro(false, true, Settings::new());
    assert_eq!(ms(&mut p, &[M], 0), SOUTH);
    // Press 2 at 3: kept. Press 3 at 6: dropped.
    assert_eq!(ms(&mut p, &[], 1), SOUTH);
    assert_eq!(ms(&mut p, &[M], 3), SOUTH);
    assert_eq!(ms(&mut p, &[], 4), SOUTH);
    assert_eq!(ms(&mut p, &[M], 6), SOUTH);
    assert_eq!(ms(&mut p, &[], 7), SOUTH);
    // The second play at once at 25: South [25, 35), Right [40, 50).
    assert_eq!(ms(&mut p, &[], 24), RIGHT_);
    assert_eq!(ms(&mut p, &[], 25), SOUTH);
    // A press in the second play is dropped too.
    assert_eq!(ms(&mut p, &[M], 30), SOUTH);
    assert_eq!(ms(&mut p, &[], 31), SOUTH);
    assert_eq!(ms(&mut p, &[], 45), RIGHT_);
    assert_eq!(ms(&mut p, &[], 50), NOTHING);
    assert_eq!(ms(&mut p, &[], 80), NOTHING);
    assert_eq!(p.macros.playing(), None);
}

#[test]
fn another_macro_key_has_no_effect_while_one_plays() {
    let mut p = with_macro(false, false, Settings::new());
    let mut set = p.macros.set().clone();
    set.add(3, [step(NB, Dpad::UP, 50, 0)], false, false).unwrap();
    p.macros.load(&set);
    p.macros.set_keys(MacroKeys::NONE.with_game(M, Some(0)).with_game(N, Some(3)));
    assert_eq!(ms(&mut p, &[M], 0), SOUTH);
    // N down at 5: no Up, now or later; it is not kept.
    assert_eq!(ms(&mut p, &[N], 5), SOUTH);
    assert_eq!(ms(&mut p, &[N], 15), RIGHT_);
    assert_eq!(ms(&mut p, &[N], 25), NOTHING);
    assert_eq!(ms(&mut p, &[N], 40), NOTHING);
    // Up and down again: macro 3 plays.
    assert_eq!(ms(&mut p, &[], 41), NOTHING);
    assert_eq!(ms(&mut p, &[N], 42), (NB, Dpad::UP));
}

#[test]
fn an_index_with_no_macro_does_nothing() {
    let mut p = with_macro(false, false, Settings::new());
    p.macros.set_keys(MacroKeys::NONE.with_game(M, Some(0)).with_game(N, Some(7)));
    assert_eq!(ms(&mut p, &[N], 0), NOTHING);
    assert_eq!(p.macros.playing(), None);
    // And it blocks nothing.
    assert_eq!(ms(&mut p, &[N, M], 1), SOUTH);
}

#[test]
fn a_switch_mid_play_stops_it_and_drops_the_kept_press() {
    // As `Runtime::apply` does it on a profile switch: latch, then stop.
    let mut p = with_macro(false, true, Settings::new());
    assert_eq!(ms(&mut p, &[M], 0), SOUTH);
    assert_eq!(ms(&mut p, &[], 1), SOUTH);
    assert_eq!(ms(&mut p, &[M], 3), SOUTH);
    p.latch(&MAP, &MAP);
    p.macros.stop();
    // M held: latched, it gives nothing and starts nothing.
    assert_eq!(ms(&mut p, &[M], 4), NOTHING);
    assert_eq!(ms(&mut p, &[M], 20), NOTHING);
    // The kept press is gone: nothing at 25 and after.
    assert_eq!(ms(&mut p, &[M], 25), NOTHING);
    assert_eq!(ms(&mut p, &[M], 40), NOTHING);
    // Released and pressed again: it plays.
    assert_eq!(ms(&mut p, &[], 41), NOTHING);
    assert_eq!(ms(&mut p, &[M], 42), SOUTH);

    // New macros (an edit) stop it too.
    let mut p = with_macro(false, false, Settings::new());
    assert_eq!(ms(&mut p, &[M], 0), SOUTH);
    let set = p.macros.set().clone();
    p.macros.load(&set);
    assert_eq!(ms(&mut p, &[M], 1), NOTHING);
    // New macro keys too; the same keys do not.
    let mut p = with_macro(false, false, Settings::new());
    assert_eq!(ms(&mut p, &[M], 0), SOUTH);
    p.macros.set_keys(MacroKeys::NONE.with_game(M, Some(0)));
    assert_eq!(ms(&mut p, &[M], 1), SOUTH);
    p.macros.set_keys(MacroKeys::NONE.with_game(M, Some(1)));
    assert_eq!(ms(&mut p, &[M], 2), NOTHING);
}

#[test]
fn socd_acts_on_a_macro_direction_and_a_live_one() {
    // Neutral: macro Right + live Left gives nothing on that axis.
    let mut p = with_macro(false, false, Settings::new());
    assert_eq!(ms(&mut p, &[LEFT], 0), (NB, Dpad::LEFT));
    assert_eq!(ms(&mut p, &[LEFT, M], 5), (S, Dpad::LEFT));
    assert_eq!(ms(&mut p, &[LEFT], 20), NOTHING);
    // The macro ends: Left again.
    assert_eq!(ms(&mut p, &[LEFT], 30), (NB, Dpad::LEFT));

    // Last wins: the macro's Right comes after Left, so Right; Left
    // again when the macro's Right ends.
    let mut p = with_macro(false, false, Settings { socd: SocdMode::LastWins, ..Settings::new() });
    assert_eq!(ms(&mut p, &[LEFT], 0), (NB, Dpad::LEFT));
    assert_eq!(ms(&mut p, &[LEFT, M], 5), (S, Dpad::LEFT));
    assert_eq!(ms(&mut p, &[LEFT], 20), RIGHT_);
    assert_eq!(ms(&mut p, &[LEFT], 30), (NB, Dpad::LEFT));
}

/// The screen's macro mark (design §6.8.1): `macro_only` is what the
/// macro gives and no live key gives. Expected values from the rule.
#[test]
fn macro_only_is_what_no_live_key_gives() {
    let mut p = with_macro(false, false, Settings::new());
    assert_eq!(ms(&mut p, &[M], 0), SOUTH);
    assert_eq!(p.macro_only(), SOUTH);
    // The wait: nothing.
    assert_eq!(ms(&mut p, &[M], 12), NOTHING);
    assert_eq!(p.macro_only(), NOTHING);
    // A live South with the macro's South: South is not the macro's only.
    let mut p = with_macro(false, false, Settings::new());
    assert_eq!(ms(&mut p, &[M, A], 0), SOUTH);
    assert_eq!(p.macro_only(), NOTHING);
    // The macro's Right with a live Up: only Right is the macro's.
    assert_eq!(ms(&mut p, &[UP], 15), (NB, Dpad(Dpad::UP.0 | Dpad::RIGHT.0)));
    assert_eq!(p.macro_only(), RIGHT_);
    // The same direction live and from the macro: not the macro's only.
    let mut p = with_macro(false, false, Settings::new());
    ms(&mut p, &[M], 0);
    assert_eq!(ms(&mut p, &[RIGHT], 15), RIGHT_);
    assert_eq!(p.macro_only(), NOTHING);
    // SOCD last wins: a live Left, then the macro's Right wins. The host
    // gets Right, and Right is the macro's only.
    let mut p = with_macro(false, false, Settings { socd: SocdMode::LastWins, ..Settings::new() });
    ms(&mut p, &[LEFT, M], 0);
    assert_eq!(ms(&mut p, &[LEFT], 20), RIGHT_);
    assert_eq!(p.macro_only(), RIGHT_);
    // Invert: the macro's Right is Left after invert, as the host sees it.
    let mut p = with_macro(false, false, Settings { invert_x: true, ..Settings::new() });
    ms(&mut p, &[M], 0);
    assert_eq!(ms(&mut p, &[M], 15), (NB, Dpad::LEFT));
    assert_eq!(p.macro_only(), (NB, Dpad::LEFT));
    // A neutral pass (a layer is open): nothing.
    let mut p = with_macro(false, false, Settings::new());
    let mut f = Frame::default();
    let pass = KeyPass { game: PinSample(1 << M), neutral: true, ..KeyPass::default() };
    p.map_keys(&pass, 0, &MAP, &MAP, &mut f);
    assert_eq!(p.macro_only(), NOTHING);
}

#[test]
fn invert_acts_on_a_macro_direction() {
    let mut p = with_macro(false, false, Settings { invert_x: true, ..Settings::new() });
    assert_eq!(ms(&mut p, &[M], 0), SOUTH);
    assert_eq!(ms(&mut p, &[M], 15), (NB, Dpad::LEFT));
}

#[test]
fn a_pause_step_presses_nothing() {
    let mut set = MacroSet::new();
    let steps = [step(S, Dpad::NONE, 10, 0), step(NB, Dpad::NONE, 10, 0), step(S, Dpad::NONE, 10, 0)];
    set.add(0, steps, false, false).unwrap();
    let mut p = Pipeline::new(Settings::new(), 0);
    p.macros.load(&set);
    p.macros.set_keys(MacroKeys::NONE.with_game(M, Some(0)));
    // South [0, 10), nothing [10, 20), South [20, 30), then the end.
    assert_eq!(ms(&mut p, &[M], 0), SOUTH);
    assert_eq!(ms(&mut p, &[M], 10), NOTHING);
    assert_eq!(at(&mut p, &[M], 19_999), NOTHING);
    assert_eq!(ms(&mut p, &[M], 20), SOUTH);
    assert_eq!(ms(&mut p, &[M], 30), NOTHING);
    assert_eq!(p.macros.playing(), None);
}

#[test]
fn a_late_pass_moves_to_the_step_of_its_time() {
    // A pass at 0, the next one at 20 (a flash step): 20 is in the
    // Right step [15, 25).
    let mut p = with_macro(false, false, Settings::new());
    assert_eq!(ms(&mut p, &[M], 0), SOUTH);
    assert_eq!(ms(&mut p, &[M], 20), RIGHT_);
    assert_eq!(ms(&mut p, &[M], 25), NOTHING);
    // From 9 to 30: the macro ended at 25 in the gap.
    let mut p = with_macro(false, false, Settings::new());
    assert_eq!(ms(&mut p, &[M], 0), SOUTH);
    assert_eq!(ms(&mut p, &[M], 9), SOUTH);
    assert_eq!(ms(&mut p, &[M], 30), NOTHING);
    assert_eq!(p.macros.playing(), None);
    // Repeat, held, from 0 to 60: plays at 0, 25, 50; 60 is in the wait
    // [60, 65), 66 in the Right step [65, 75).
    let mut p = with_macro(true, false, Settings::new());
    assert_eq!(ms(&mut p, &[M], 0), SOUTH);
    assert_eq!(ms(&mut p, &[M], 60), NOTHING);
    assert_eq!(ms(&mut p, &[M], 66), RIGHT_);
    assert_eq!(ms(&mut p, &[M], 75), SOUTH);
    // Ten seconds late: still on the 25 ms grid (10 000 is a play's
    // start).
    assert_eq!(ms(&mut p, &[M], 10_000), SOUTH);
    assert_eq!(ms(&mut p, &[M], 10_016), RIGHT_);
}

#[test]
fn turbo_does_not_act_on_macro_inputs() {
    // Turbo on M and on A (South): the macro's South stays on in turbo's
    // off half, and turbo drops nothing of it.
    let mut set = MacroSet::new();
    set.add(0, [step(S, Dpad::NONE, 200, 0)], false, false).unwrap();
    let mut p = Pipeline::new(Settings::new(), 0);
    p.macros.load(&set);
    p.macros.set_keys(MacroKeys::NONE.with_game(M, Some(0)));
    p.turbo.set(1 << M | 1 << A, 10);
    assert_eq!(ms(&mut p, &[M, A], 0), SOUTH);
    // 60 ms: turbo's off half (on for 50 ms at 10 a second).
    assert_eq!(ms(&mut p, &[M, A], 60), SOUTH);
    assert_eq!(p.turbo_dropped(), (NB, Dpad::NONE));
    // The macro ends at 200; turbo starts A again from that late pass
    // (on), and 60 ms later A is in its off half: nothing.
    assert_eq!(ms(&mut p, &[M, A], 200), SOUTH);
    assert_eq!(p.macros.playing(), None);
    assert_eq!(ms(&mut p, &[M, A], 260), NOTHING);
}

#[test]
fn a_shift_layer_macro_key() {
    let mut p = with_macro(false, false, Settings::new());
    // M starts nothing in the map, macro 0 in the shift layer.
    p.macros.set_keys(MacroKeys::NONE.with_shift(M, Some(0)));
    assert_eq!(ms(&mut p, &[M], 0), NOTHING);
    assert_eq!(ms(&mut p, &[], 1), NOTHING);
    let mut f = Frame::default();
    let pass = KeyPass { shifted: PinSample(1 << M), ..KeyPass::default() };
    p.map_keys(&pass, 2 * MS, &MAP, &MAP, &mut f);
    assert_eq!((f.buttons, f.dpad), SOUTH);
}

#[test]
fn off_stops_and_starts_nothing() {
    let mut p = with_macro(false, false, Settings::new());
    assert_eq!(ms(&mut p, &[M], 0), SOUTH);
    p.macros.set_enabled(false);
    assert_eq!(ms(&mut p, &[M], 1), NOTHING);
    assert_eq!(ms(&mut p, &[], 2), NOTHING);
    assert_eq!(ms(&mut p, &[M], 3), NOTHING);
    p.macros.set_enabled(true);
    assert_eq!(ms(&mut p, &[], 4), NOTHING);
    assert_eq!(ms(&mut p, &[M], 5), SOUTH);
}

#[test]
fn the_set_keeps_its_limits() {
    let mut set = MacroSet::new();
    assert_eq!(set.add(16, fireball(), false, false), Err(AddError::Index));
    assert_eq!(set.add(0, [], false, false), Err(AddError::NoSteps));
    for i in 0..MAX_MACROS {
        set.add(i, [step(S, Dpad::NONE, 1, 0); 8], false, false).unwrap();
    }
    // 128 steps in use: one more does not fit, and nothing changes.
    let before = set.clone();
    assert_eq!(set.add(0, [step(S, Dpad::NONE, 1, 0)], false, false), Err(AddError::Full));
    assert_eq!(set, before);
    set.clear();
    assert!(set.is_empty());
    // A step keeps its inputs; a hold of 0 is 1 ms; repeat drops queue.
    let s = step(Buttons(1 << 16 | 1), Dpad(0xFF), 0, 7);
    assert_eq!((s.buttons(), s.dpad(), s.hold_ms(), s.wait_ms()), (Buttons(1 << 16 | 1), Dpad::ALL, 1, 7));
    set.add(2, [s], true, true).unwrap();
    assert_eq!(set.steps(2), &[s]);
    assert_eq!(set.steps(1), &[]);
}

/// Random keys and times with no macro key pressed: a pipeline with
/// macros gives the frames of one with none.
#[test]
fn random_passes_without_a_macro_key_are_unchanged() {
    use crate::test_util::Lcg;
    let mut rng = Lcg(31);
    let mut a = with_macro(true, false, Settings::new());
    let mut b = Pipeline::new(Settings::new(), 0);
    let mut held = 0u64;
    let mut t = 0;
    for i in 0..20_000 {
        if rng.next().is_multiple_of(10) {
            held ^= 1 << rng.range(UP as u64, A as u64);
        }
        t += rng.range(50, 3000);
        let pass = KeyPass { game: PinSample(held), ..KeyPass::default() };
        let (mut fa, mut fb) = (Frame::default(), Frame::default());
        a.map_keys(&pass, t, &MAP, &MAP, &mut fa);
        b.map_keys(&pass, t, &MAP, &MAP, &mut fb);
        assert_eq!(fa, fb, "pass {i}");
    }
}
