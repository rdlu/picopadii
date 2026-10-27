//! The pipeline: raw pin reads → [`Frame`] (design §6.4).
//!
//! One pass, in this order:
//!
//! 1. debounce: raw reads → [`PinSample`] ([`Debouncer`]);
//! 2. `map`: [`PinSample`] × [`PinMap`] → buttons, D-pad (and `raw_dpad`);
//! 3. direction modifiers: invert X/Y, then 4-way ([`FourWay`]);
//! 4. SOCD ([`Socd`]);
//! 5. turbo: the turbo keys in their off half lose their buttons, and
//!    the directions only they give ([`Turbo`], after SOCD);
//! 6. D-pad mode: the directions go out as the D-pad or one stick.
//!
//! The later stages of §6.4 (analog inputs, button modifiers, hotkeys)
//! come with their features.
//!
//! Cost of one pass: the debounce and `map` are bit operations on the
//! whole sample plus one step per pressed or releasing pin; the
//! direction stages work on one byte (4-way walks at most four entries).
//! No stage loops over the 48 pins.

use crate::directions::{DpadMode, FourWay, invert};
use crate::fnkey::KeyPass;
use crate::map::{Action, map_layered};
use crate::socd::{Socd, SocdMode};
use crate::turbo::Turbo;
use crate::{Buttons, Debouncer, Dpad, Frame, PinMap, PinSample, map};

/// The settings of the direction stages. Plain data; a hotkey or the
/// config changes them between passes.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Settings {
    /// Already resolved for the host (see [`SocdMode::for_host`]).
    pub socd: SocdMode,
    pub dpad_mode: DpadMode,
    pub four_way: bool,
    /// Swap left and right.
    pub invert_x: bool,
    /// Swap up and down.
    pub invert_y: bool,
}

impl Settings {
    /// The defaults: neutral SOCD, digital D-pad, no 4-way, no invert.
    pub const fn new() -> Self {
        Self {
            socd: SocdMode::Neutral,
            dpad_mode: DpadMode::Digital,
            four_way: false,
            invert_x: false,
            invert_y: false,
        }
    }
}

/// The pipeline with its state: the debounce timestamps, the press
/// orders of 4-way and SOCD, the turbo phases. One per pad, owned by the
/// input loop.
#[derive(Clone, Debug)]
pub struct Pipeline {
    pub settings: Settings,
    /// The turbo keys and their phases ([`Turbo::set`] between passes).
    pub turbo: Turbo,
    debouncer: Debouncer,
    four_way: FourWay,
    socd: Socd,
    /// What turbo took from the last pass's output (its off half).
    dropped: (Buttons, Dpad),
}

impl Pipeline {
    /// A pipeline with nothing held and a debounce window of
    /// `debounce_us` (see [`Debouncer::new`]).
    pub const fn new(settings: Settings, debounce_us: u32) -> Self {
        Self {
            settings,
            turbo: Turbo::new(),
            debouncer: Debouncer::new(debounce_us),
            four_way: FourWay::new(),
            socd: Socd::new(),
            dropped: (Buttons::NONE, Dpad::NONE),
        }
    }

    /// One full pass: debounces `raw` (read at `now_us`), maps it with
    /// `pins` into `frame`, and runs the direction stages. Returns the
    /// debounced sample (for the pin-level hotkeys and the snapshot).
    ///
    /// The sticks and triggers in `frame` stay as they are, except the
    /// stick the D-pad mode writes. The counter is not touched.
    pub fn run(&mut self, raw: PinSample, now_us: u64, pins: &PinMap, frame: &mut Frame) -> PinSample {
        let sample = self.debouncer.update(raw, now_us);
        map(sample, pins, frame);
        self.directions(frame);
        sample
    }

    /// Step 1 alone: the debounced sample of `raw` read at `now_us`. With
    /// [`map_keys`](Self::map_keys) it is [`run`](Self::run) with the Fn
    /// key and the system layer between the two ([`crate::fnkey`]).
    pub fn debounce(&mut self, raw: PinSample, now_us: u64) -> PinSample {
        self.debouncer.update(raw, now_us)
    }

    /// Steps 2–6 for a pass of [`crate::SystemKeys`] read at `now_us`:
    /// the game pins take `pins`, the shifted pins `shift`, the tap
    /// action is added, then the direction stages and turbo (on the game
    /// pins only). A neutral pass (a layer is open) gives no buttons, no
    /// D-pad and centred sticks; the direction stages still run, so their
    /// press orders see the keys go.
    pub fn map_keys(&mut self, pass: &KeyPass, now_us: u64, pins: &PinMap, shift: &PinMap, frame: &mut Frame) {
        map_layered(pass.game, pass.shifted, pins, shift, frame);
        let (mut tap_buttons, mut tap_dpad) = (Buttons::NONE, Dpad::NONE);
        match pass.tap {
            Action::None => {}
            Action::Button(b) => tap_buttons = b,
            Action::Dpad(d) => tap_dpad = d,
        }
        frame.buttons |= tap_buttons;
        frame.dpad |= tap_dpad;
        frame.raw_dpad |= tap_dpad;
        let off = self.turbo.update(pass.game, now_us);
        let mut drop = Dpad::NONE;
        self.dropped = (Buttons::NONE, Dpad::NONE);
        if off != 0 {
            // What the other held keys give: that stays.
            let mut keep = Frame::default();
            map_layered(PinSample(pass.game.0 & !off), pass.shifted, pins, shift, &mut keep);
            let buttons = keep.buttons | tap_buttons;
            self.dropped.0 = Buttons(frame.buttons.0 & !buttons.0);
            frame.buttons = buttons;
            let s = self.settings;
            drop = invert(frame.raw_dpad & !(keep.raw_dpad | tap_dpad), s.invert_x, s.invert_y);
        }
        self.directions_dropping(frame, drop);
        if pass.neutral {
            *frame = Frame { counter: frame.counter, ..Frame::default() };
        }
    }

    /// What turbo took from the last [`map_keys`](Self::map_keys) pass:
    /// the buttons, and the directions after SOCD (before the D-pad
    /// mode). The screen's history adds them back, so a turbo key shows as
    /// one held entry, not a run of presses.
    pub const fn turbo_dropped(&self) -> (Buttons, Dpad) {
        self.dropped
    }

    /// Steps 3–6 on a frame that `map` filled: from `frame.raw_dpad` to
    /// `frame.dpad` or a stick.
    pub fn directions(&mut self, frame: &mut Frame) {
        self.directions_dropping(frame, Dpad::NONE);
    }

    /// [`directions`](Self::directions), with `drop` taken out after
    /// SOCD (turbo's off half).
    fn directions_dropping(&mut self, frame: &mut Frame, drop: Dpad) {
        let s = self.settings;
        let mut d = invert(frame.raw_dpad, s.invert_x, s.invert_y);
        // 4-way keeps its press order even while it is off, as SOCD does,
        // so a toggle never starts from a stale order.
        let one = self.four_way.update(d);
        if s.four_way {
            d = one;
        }
        let d = self.socd.update(s.socd, d);
        let kept = d & !drop;
        self.dropped.1 = d & drop;
        s.dpad_mode.apply(kept, frame);
    }
}

impl Default for Pipeline {
    fn default() -> Self {
        Self::new(Settings::new(), crate::debounce::DEFAULT_WINDOW_US)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{STICK_CENTER, STICK_MAX, STICK_MIN};
    use crate::map::Action;
    use crate::test_util::Lcg;
    use crate::{Buttons, Dpad};

    const UP: usize = 1;
    const DOWN: usize = 2;
    const LEFT: usize = 3;
    const RIGHT: usize = 4;
    const A: usize = 5;

    const PINS: PinMap = PinMap::empty()
        .with(UP, Action::Dpad(Dpad::UP))
        .with(DOWN, Action::Dpad(Dpad::DOWN))
        .with(LEFT, Action::Dpad(Dpad::LEFT))
        .with(RIGHT, Action::Dpad(Dpad::RIGHT))
        .with(A, Action::Button(Buttons::SOUTH));

    fn pins(list: &[usize]) -> PinSample {
        PinSample(list.iter().fold(0, |m, p| m | 1 << p))
    }

    fn pass(p: &mut Pipeline, held: &[usize], t: u64) -> Frame {
        let mut f = Frame::default();
        p.run(pins(held), t, &PINS, &mut f);
        f
    }

    #[test]
    fn defaults_clean_to_neutral_on_the_dpad() {
        let mut p = Pipeline::new(Settings::new(), 0);
        let f = pass(&mut p, &[LEFT, RIGHT, UP, A], 0);
        assert_eq!(f.buttons, Buttons::SOUTH);
        assert_eq!(f.dpad, Dpad::UP);
        assert_eq!(f.raw_dpad, Dpad(Dpad::UP.0 | Dpad::LEFT.0 | Dpad::RIGHT.0));
    }

    #[test]
    fn the_returned_sample_is_debounced() {
        let mut p = Pipeline::default();
        let mut f = Frame::default();
        assert_eq!(p.run(pins(&[A]), 0, &PINS, &mut f), pins(&[A]));
        // Released 1 ms later: still pressed within the window.
        assert_eq!(p.run(pins(&[]), 1000, &PINS, &mut f), pins(&[A]));
        assert_eq!(f.buttons, Buttons::SOUTH);
    }

    #[test]
    fn invert_runs_before_socd() {
        // Up priority with Y inverted: the up key is down now, the down
        // key is up and wins.
        let s = Settings { socd: SocdMode::UpPriority, invert_y: true, ..Settings::new() };
        let mut p = Pipeline::new(s, 0);
        assert_eq!(pass(&mut p, &[UP], 0).dpad, Dpad::DOWN);
        assert_eq!(pass(&mut p, &[UP, DOWN], 1).dpad, Dpad::UP);
    }

    #[test]
    fn four_way_runs_before_socd() {
        // Left, then right: 4-way gives right alone, SOCD has no pair.
        let s = Settings { four_way: true, ..Settings::new() };
        let mut p = Pipeline::new(s, 0);
        assert_eq!(pass(&mut p, &[LEFT], 0).dpad, Dpad::LEFT);
        assert_eq!(pass(&mut p, &[LEFT, RIGHT], 1).dpad, Dpad::RIGHT);
        assert_eq!(pass(&mut p, &[LEFT, RIGHT, UP], 2).dpad, Dpad::UP);
    }

    #[test]
    fn four_way_turned_on_while_held_uses_the_real_order() {
        let mut p = Pipeline::new(Settings::new(), 0);
        pass(&mut p, &[UP], 0);
        pass(&mut p, &[UP, RIGHT], 1);
        p.settings.four_way = true;
        assert_eq!(pass(&mut p, &[UP, RIGHT], 2).dpad, Dpad::RIGHT);
    }

    #[test]
    fn stick_mode_after_socd() {
        let s = Settings { dpad_mode: DpadMode::LeftStick, socd: SocdMode::LastWins, ..Settings::new() };
        let mut p = Pipeline::new(s, 0);
        let f = pass(&mut p, &[LEFT], 0);
        assert_eq!((f.dpad, f.left), (Dpad::NONE, (STICK_MIN, STICK_CENTER)));
        let f = pass(&mut p, &[LEFT, RIGHT, DOWN], 1);
        assert_eq!((f.dpad, f.left), (Dpad::NONE, (STICK_MAX, STICK_MAX)));
        assert_eq!(f.right, (STICK_CENTER, STICK_CENTER));
    }

    #[test]
    fn map_keys_shift_tap_and_neutral() {
        use crate::fnkey::KeyPass;
        let shift = PINS.with(A, Action::Button(Buttons::NORTH));
        let s = Settings { dpad_mode: DpadMode::LeftStick, ..Settings::new() };
        let mut p = Pipeline::new(s, 0);
        let mut f = Frame { counter: 9, ..Frame::default() };
        let pass = KeyPass { game: pins(&[LEFT]), shifted: pins(&[A]), ..KeyPass::default() };
        p.map_keys(&pass, 0, &PINS, &shift, &mut f);
        assert_eq!((f.buttons, f.left), (Buttons::NORTH, (STICK_MIN, STICK_CENTER)));
        // The tap action: a direction goes through the direction stages.
        let pass = KeyPass { tap: Action::Dpad(Dpad::DOWN), ..KeyPass::default() };
        p.map_keys(&pass, 0, &PINS, &shift, &mut f);
        assert_eq!((f.buttons, f.left), (Buttons::NONE, (STICK_CENTER, STICK_MAX)));
        // Neutral: nothing, sticks centred, the counter kept.
        let pass = KeyPass { game: pins(&[LEFT, A]), neutral: true, ..KeyPass::default() };
        p.map_keys(&pass, 0, &PINS, &shift, &mut f);
        assert_eq!(f, Frame { counter: 9, ..Frame::default() });
        // `debounce` then `map_keys` with every pin a game pin is `run`.
        let (mut a, mut b) = (Pipeline::new(Settings::new(), 5000), Pipeline::new(Settings::new(), 5000));
        for (t, held) in [(0, &[UP, A][..]), (1000, &[UP][..]), (9000, &[DOWN, LEFT][..])] {
            let (mut fa, mut fb) = (Frame::default(), Frame::default());
            let sa = a.run(pins(held), t, &PINS, &mut fa);
            let sb = b.debounce(pins(held), t);
            b.map_keys(&KeyPass { game: sb, ..KeyPass::default() }, t, &PINS, &PinMap::empty(), &mut fb);
            assert_eq!((sa, fa), (sb, fb));
        }
    }

    fn turbo_pass(p: &mut Pipeline, held: &[usize], t: u64, neutral: bool) -> Frame {
        let mut f = Frame::default();
        let pass = KeyPass { game: pins(held), neutral, ..KeyPass::default() };
        p.map_keys(&pass, t, &PINS, &PinMap::empty(), &mut f);
        f
    }

    const MS: u64 = 1000;

    #[test]
    fn turbo_toggles_a_button_and_a_release_ends_it() {
        let mut p = Pipeline::new(Settings::new(), 0);
        p.turbo.set(1 << A, 10);
        assert_eq!(turbo_pass(&mut p, &[A], 0, false).buttons, Buttons::SOUTH);
        assert_eq!(turbo_pass(&mut p, &[A], 50 * MS, false).buttons, Buttons::NONE);
        assert_eq!(p.turbo_dropped().0, Buttons::SOUTH);
        assert_eq!(turbo_pass(&mut p, &[A], 100 * MS, false).buttons, Buttons::SOUTH);
        // Released: nothing at once; pressed again: on at once.
        assert_eq!(turbo_pass(&mut p, &[], 101 * MS, false).buttons, Buttons::NONE);
        assert_eq!(turbo_pass(&mut p, &[A], 102 * MS, false).buttons, Buttons::SOUTH);
    }

    #[test]
    fn turbo_keeps_a_button_that_another_key_holds() {
        const A2: usize = 12;
        let map = PINS.with(A2, Action::Button(Buttons::SOUTH));
        let mut p = Pipeline::new(Settings::new(), 0);
        p.turbo.set(1 << A, 10);
        let mut f = Frame::default();
        let pass = KeyPass { game: pins(&[A, A2]), ..KeyPass::default() };
        p.map_keys(&pass, 0, &map, &PinMap::empty(), &mut f);
        p.map_keys(&pass, 60 * MS, &map, &PinMap::empty(), &mut f);
        assert_eq!(f.buttons, Buttons::SOUTH);
    }

    #[test]
    fn no_turbo_in_a_neutral_pass() {
        let mut p = Pipeline::new(Settings::new(), 0);
        p.turbo.set(1 << A, 10);
        turbo_pass(&mut p, &[A], 0, false);
        // A layer opens: the game pins are empty, the frame neutral.
        let f = turbo_pass(&mut p, &[], 10 * MS, true);
        assert_eq!(f, Frame::default());
        // After it, A pressed again starts pressed.
        assert_eq!(turbo_pass(&mut p, &[A], 70 * MS, false).buttons, Buttons::SOUTH);
    }

    #[test]
    fn turbo_on_a_direction_runs_after_socd() {
        // Last wins: Right held, then a turbo Left: Left, nothing, Left;
        // never Right while Left is held.
        let s = Settings { socd: SocdMode::LastWins, ..Settings::new() };
        let mut p = Pipeline::new(s, 0);
        p.turbo.set(1 << LEFT, 10);
        assert_eq!(turbo_pass(&mut p, &[RIGHT], 0, false).dpad, Dpad::RIGHT);
        assert_eq!(turbo_pass(&mut p, &[RIGHT, LEFT], MS, false).dpad, Dpad::LEFT);
        assert_eq!(turbo_pass(&mut p, &[RIGHT, LEFT], 51 * MS, false).dpad, Dpad::NONE);
        assert_eq!(p.turbo_dropped().1, Dpad::LEFT);
        assert_eq!(turbo_pass(&mut p, &[RIGHT, LEFT], 101 * MS, false).dpad, Dpad::LEFT);
        // Left let go: Right again, at once.
        assert_eq!(turbo_pass(&mut p, &[RIGHT], 102 * MS, false).dpad, Dpad::RIGHT);
        // A turbo Left held first, then Right: Right wins and stays.
        assert_eq!(turbo_pass(&mut p, &[], 103 * MS, false).dpad, Dpad::NONE);
        turbo_pass(&mut p, &[LEFT], 104 * MS, false);
        for t in [105, 160, 210, 260] {
            assert_eq!(turbo_pass(&mut p, &[LEFT, RIGHT], t * MS, false).dpad, Dpad::RIGHT, "{t}");
        }
        // In stick mode, the stick centres in the off half.
        let s = Settings { dpad_mode: DpadMode::LeftStick, ..s };
        let mut p = Pipeline::new(s, 0);
        p.turbo.set(1 << LEFT, 10);
        assert_eq!(turbo_pass(&mut p, &[LEFT], 0, false).left, (STICK_MIN, STICK_CENTER));
        assert_eq!(turbo_pass(&mut p, &[LEFT], 60 * MS, false).left, (STICK_CENTER, STICK_CENTER));
    }

    /// Random keys, settings and times with turbo on Left and A: SOCD's
    /// rules hold, a turbo key's output is only ever its own, and in a
    /// pass with no turbo key held the frame is the frame without turbo.
    #[test]
    fn random_turbo_passes_keep_socd() {
        let mut rng = Lcg(19);
        let modes = [SocdMode::Neutral, SocdMode::LastWins, SocdMode::UpPriority, SocdMode::FirstWins];
        let (mut a, mut b) = (Pipeline::new(Settings::new(), 0), Pipeline::new(Settings::new(), 0));
        a.turbo.set(1 << LEFT | 1 << A, 12);
        let mut held = 0u64;
        let mut t = 0;
        for step in 0..50_000 {
            if rng.next().is_multiple_of(700) {
                let s = Settings { socd: modes[rng.next() as usize % 4], ..Settings::new() };
                a.settings = s;
                b.settings = s;
            }
            if rng.next().is_multiple_of(40) {
                held ^= 1 << rng.range(UP as u64, A as u64);
            }
            t += rng.range(50, 2000);
            let pass = KeyPass { game: PinSample(held), ..KeyPass::default() };
            let (mut fa, mut fb) = (Frame::default(), Frame::default());
            a.map_keys(&pass, t, &PINS, &PinMap::empty(), &mut fa);
            b.map_keys(&pass, t, &PINS, &PinMap::empty(), &mut fb);
            assert!(!fa.dpad.has_opposing(), "step {step}");
            // Turbo only takes away, and only what is its own.
            assert_eq!(fa.buttons.0 & !fb.buttons.0, 0, "step {step}");
            assert_eq!(fa.dpad.0 & !fb.dpad.0, 0, "step {step}");
            assert_eq!(fb.dpad.0 & !fa.dpad.0 & !Dpad::LEFT.0, 0, "step {step}");
            if held & (1 << LEFT | 1 << A) == 0 {
                assert_eq!(fa, fb, "step {step}");
            }
        }
    }

    /// The whole pass with random settings changes and random keys: with
    /// SOCD on, no opposing directions on the D-pad nor a stick pinned
    /// to both ends; with 4-way on, one direction at most.
    #[test]
    fn random_passes_never_give_opposing_directions() {
        let mut rng = Lcg(7);
        let mut p = Pipeline::new(Settings::new(), 5000);
        let modes = [SocdMode::Neutral, SocdMode::LastWins, SocdMode::UpPriority, SocdMode::FirstWins];
        let mut held = 0u64;
        let mut t = 0;
        for step in 0..50_000 {
            if rng.next().is_multiple_of(500) {
                p.settings = Settings {
                    socd: modes[rng.next() as usize % 4],
                    dpad_mode: [DpadMode::Digital, DpadMode::LeftStick][rng.next() as usize % 2],
                    four_way: rng.next().is_multiple_of(2),
                    invert_x: rng.next().is_multiple_of(2),
                    invert_y: rng.next().is_multiple_of(2),
                };
            }
            held ^= 1 << rng.range(UP as u64, A as u64);
            t += rng.range(50, 2000);
            let mut f = Frame::default();
            p.run(PinSample(held), t, &PINS, &mut f);
            let d = match p.settings.dpad_mode {
                DpadMode::Digital => f.dpad,
                _ => {
                    assert_eq!(f.dpad, Dpad::NONE);
                    let (x, y) = f.left;
                    let mut d = Dpad::NONE;
                    d |= if x == STICK_MIN { Dpad::LEFT } else { Dpad::NONE };
                    d |= if x == STICK_MAX { Dpad::RIGHT } else { Dpad::NONE };
                    d |= if y == STICK_MIN { Dpad::UP } else { Dpad::NONE };
                    d |= if y == STICK_MAX { Dpad::DOWN } else { Dpad::NONE };
                    d
                }
            };
            assert!(!d.has_opposing(), "step {step}: {:04b} from {:04b}", d.0, f.raw_dpad.0);
            if p.settings.four_way {
                assert!(d.0.count_ones() <= 1, "step {step}");
            }
        }
    }
}
