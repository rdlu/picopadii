//! The pipeline: raw pin reads → [`Frame`] (design §6.4).
//!
//! One pass, in this order:
//!
//! 1. debounce: raw reads → [`PinSample`] ([`Debouncer`]);
//! 2. `map`: [`PinSample`] × [`PinMap`] → buttons, D-pad (and `raw_dpad`),
//!    then the macro's inputs ORed in ([`MacroPlayer`], in
//!    [`map_keys`](Pipeline::map_keys) only);
//! 3. direction modifiers: invert X/Y, then 4-way ([`FourWay`]);
//! 4. SOCD ([`Socd`]);
//! 5. turbo: the turbo keys in their off half lose their buttons, and
//!    the directions only they give ([`Turbo`], after SOCD);
//! 6. D-pad mode: the directions go out as the D-pad or one stick.
//!
//! The later stages of §6.4 (analog inputs, button modifiers, hotkeys)
//! come with their features.
//!
//! **Latched keys** (design §6.4, owner 2026-11-02): when the maps
//! change between two passes (a profile switch, an edit of the active
//! profile), [`Pipeline::latch`] keeps the action of each key held at
//! that moment: its button or its direction, from the map or the shift
//! layer that it went down with, and its turbo. A latched key gives that
//! action until it leaves the mapped pins (a release, or a layer that
//! opens); its next press takes the new maps. The direction stages
//! (4-way, SOCD, the D-pad mode) are the new profile's at once and work
//! on the old and the new directions together; invert is the exception,
//! as it changes what a direction is: a latched direction keeps the
//! invert it went down with.
//!
//! **The merge** (owner, 2026-11-13): the buttons and the D-pad of an
//! added controller ([`Pipeline::merge`], [`crate::merge`]) are added
//! with the macro's inputs, after the map: the direction stages act on
//! them as on a key (SOCD sees one D-pad), and turbo does not. Its sticks
//! go into the frame later, after the analog sticks
//! ([`Merge::sticks`](crate::merge::Merge::sticks)): the caller calls it.
//!
//! **Macros** (design §6.4, owner 2026-11-10): the inputs of the macro
//! that plays are added after the map, as the Fn tap's action is. So the
//! direction modifiers, SOCD and the D-pad mode act on them as on a key,
//! and turbo does not: a macro input is never in turbo's off half. A
//! latched pin never starts a macro. [`latch`](Pipeline::latch) does not
//! stop the macro: the caller stops it when the maps or the macros
//! change ([`MacroPlayer::stop`], [`MacroPlayer::set_keys`]).
//!
//! Cost of one pass: the debounce and `map` are bit operations on the
//! whole sample plus one step per pressed or releasing pin; the
//! direction stages work on one byte (4-way walks at most four entries).
//! No stage loops over the 48 pins. With no latched key, the latch costs
//! one compare and two stores a pass; with some, a step per latched pin.

use crate::directions::{DpadMode, FourWay, invert};
use crate::fnkey::KeyPass;
use crate::macros::MacroPlayer;
use crate::map::PINS;
use crate::map::{Action, map_layered};
use crate::merge::Merge;
use crate::socd::{Socd, SocdMode};
use crate::turbo::Turbo;
use crate::{Buttons, Debouncer, Dpad, Frame, PinMap, PinSample};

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
    /// The macros of the running profile and the one that plays
    /// ([`MacroPlayer::load`], [`MacroPlayer::set_keys`] between passes).
    pub macros: MacroPlayer,
    /// The added controller's input and the profile's merge settings
    /// ([`Merge::set`], `setup` between passes).
    pub merge: Merge,
    debouncer: Debouncer,
    four_way: FourWay,
    socd: Socd,
    /// What turbo took from the last pass's output (its off half).
    dropped: (Buttons, Dpad),
    /// The inputs that only the macro gave in the last pass
    /// ([`macro_only`](Self::macro_only)).
    macro_only: (Buttons, Dpad),
    /// The pins of the last pass that took the pin map and the shift
    /// layer: the keys that [`latch`](Self::latch) latches.
    mapped: (u64, u64),
    /// The latched pins, and the action each one keeps (a direction
    /// already inverted as it went down; design §6.4).
    latched: u64,
    latched_actions: [Action; PINS],
}

impl Pipeline {
    /// A pipeline with nothing held and a debounce window of
    /// `debounce_us` (see [`Debouncer::new`]).
    pub const fn new(settings: Settings, debounce_us: u32) -> Self {
        Self {
            settings,
            turbo: Turbo::new(),
            macros: MacroPlayer::new(),
            merge: Merge::new(),
            debouncer: Debouncer::new(debounce_us),
            four_way: FourWay::new(),
            socd: Socd::new(),
            dropped: (Buttons::NONE, Dpad::NONE),
            macro_only: (Buttons::NONE, Dpad::NONE),
            mapped: (0, 0),
            latched: 0,
            latched_actions: [Action::None; PINS],
        }
    }

    /// The maps change after this pass: `pins` and `shift` are the maps
    /// of the last pass, and `settings` still its settings. Each key that
    /// the last pass mapped keeps the action it has now (a key latched
    /// before keeps its first one) and its turbo, until it leaves the
    /// mapped pins. Call it before the new maps and
    /// [`Turbo::set`](crate::Turbo::set). A rare call: one step per
    /// held key.
    pub fn latch(&mut self, pins: &PinMap, shift: &PinMap) {
        let (game, shifted) = self.mapped;
        let new = (game | shifted) & !self.latched;
        let s = self.settings;
        let mut bits = new;
        while bits != 0 {
            let pin = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            let table = if shifted >> pin & 1 == 1 { shift } else { pins };
            let action = match table.0.get(pin).copied().unwrap_or_default() {
                Action::Dpad(d) => Action::Dpad(invert(d, s.invert_x, s.invert_y)),
                a @ (Action::None | Action::Button(_)) => a,
            };
            if let Some(slot) = self.latched_actions.get_mut(pin) {
                *slot = action;
            }
        }
        self.latched |= new;
        self.turbo.latch(game & new);
    }

    /// The latched pins (design §6.4).
    pub const fn latched(&self) -> u64 {
        self.latched
    }

    /// Each pass, before the map: the latched pins that left `game` and
    /// `shifted` are free, and the two masks are kept for
    /// [`latch`](Self::latch).
    fn track(&mut self, game: u64, shifted: u64) {
        self.mapped = (game, shifted);
        if self.latched == 0 {
            return;
        }
        let gone = self.latched & !(game | shifted);
        if gone != 0 {
            self.latched &= !gone;
            self.turbo.unlatch(gone);
        }
    }

    /// [`map_layered`], with the latched pins' kept actions in place of
    /// the maps'.
    fn map_pass(&self, game: u64, shifted: u64, pins: &PinMap, shift: &PinMap, frame: &mut Frame) {
        let l = self.latched;
        map_layered(PinSample(game & !l), PinSample(shifted & !l), pins, shift, frame);
        let mut bits = (game | shifted) & l;
        if bits == 0 {
            return;
        }
        let mut dpad = Dpad::NONE;
        while bits != 0 {
            let pin = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            match self.latched_actions.get(pin) {
                Some(Action::Button(b)) => frame.buttons |= *b,
                Some(Action::Dpad(d)) => dpad |= *d,
                Some(Action::None) | None => {}
            }
        }
        // The kept direction is the one after its own invert: undo the
        // invert that the direction stages apply now.
        let s = self.settings;
        let d = invert(dpad, s.invert_x, s.invert_y);
        frame.dpad |= d;
        frame.raw_dpad |= d;
    }

    /// One full pass: debounces `raw` (read at `now_us`), maps it with
    /// `pins` into `frame`, and runs the direction stages. Returns the
    /// debounced sample (for the pin-level hotkeys and the snapshot).
    ///
    /// The triggers in `frame` stay as they are; the D-pad mode writes
    /// both sticks (the one it uses, and the centre on the other). The counter is not touched.
    pub fn run(&mut self, raw: PinSample, now_us: u64, pins: &PinMap, frame: &mut Frame) -> PinSample {
        let sample = self.debouncer.update(raw, now_us);
        self.track(sample.0, 0);
        self.map_pass(sample.0, 0, pins, pins, frame);
        self.directions(frame);
        sample
    }

    /// Step 1 alone: the debounced sample of `raw` read at `now_us`. With
    /// [`map_keys`](Self::map_keys) it is [`run`](Self::run) with the Fn
    /// key and the system layer between the two ([`crate::fnkey`]), and
    /// with turbo and the macros.
    pub fn debounce(&mut self, raw: PinSample, now_us: u64) -> PinSample {
        self.debouncer.update(raw, now_us)
    }

    /// Steps 2–6 for a pass of [`crate::SystemKeys`] read at `now_us`:
    /// the game pins take `pins`, the shifted pins `shift`, the tap
    /// action is added, then the direction stages and turbo (on the game
    /// pins only). A neutral pass (a layer is open) gives no buttons, no
    /// D-pad and centred sticks; the direction stages still run, so their
    /// press orders see the keys go.
    ///
    /// A latched key ([`latch`](Self::latch)) gives its kept action.
    ///
    /// The macro's inputs ([`Self::macros`]) and the added controller's
    /// buttons and D-pad ([`Self::merge`]) are added with the tap action:
    /// after the map, before the direction stages, and outside turbo.
    pub fn map_keys(&mut self, pass: &KeyPass, now_us: u64, pins: &PinMap, shift: &PinMap, frame: &mut Frame) {
        self.track(pass.game.0, pass.shifted.0);
        self.map_pass(pass.game.0, pass.shifted.0, pins, shift, frame);
        let l = self.latched;
        let (macro_buttons, macro_dpad) = self.macros.update(pass.game.0 & !l, pass.shifted.0 & !l, now_us);
        let (mut tap_buttons, mut tap_dpad) = (Buttons::NONE, Dpad::NONE);
        match pass.tap {
            Action::None => {}
            Action::Button(b) => tap_buttons = b,
            Action::Dpad(d) => tap_dpad = d,
        }
        // What only the macro gives: no live key and not the tap (the
        // screen's macro mark, design §6.8.1). The directions inverted as
        // the direction stages do.
        let s = self.settings;
        let only_dpad = macro_dpad & !(frame.raw_dpad | tap_dpad);
        self.macro_only =
            (Buttons(macro_buttons.0 & !(frame.buttons.0 | tap_buttons.0)), invert(only_dpad, s.invert_x, s.invert_y));
        // The added controller's buttons and D-pad (the merge): with the
        // macro's, outside turbo, before the direction stages.
        let (added_buttons, added_dpad) = self.merge.keys();
        tap_buttons |= macro_buttons | added_buttons;
        tap_dpad |= macro_dpad | added_dpad;
        frame.buttons |= tap_buttons;
        frame.dpad |= tap_dpad;
        frame.raw_dpad |= tap_dpad;
        let off = self.turbo.update(pass.game, now_us);
        let mut drop = Dpad::NONE;
        self.dropped = (Buttons::NONE, Dpad::NONE);
        if off != 0 {
            // What the other held keys, the tap and the macro give: that
            // stays.
            let mut keep = Frame::default();
            self.map_pass(pass.game.0 & !off, pass.shifted.0, pins, shift, &mut keep);
            let buttons = keep.buttons | tap_buttons;
            self.dropped.0 = Buttons(frame.buttons.0 & !buttons.0);
            frame.buttons = buttons;
            drop = invert(frame.raw_dpad & !(keep.raw_dpad | tap_dpad), s.invert_x, s.invert_y);
        }
        self.directions_dropping(frame, drop);
        if pass.neutral {
            *frame = Frame { counter: frame.counter, ..Frame::default() };
            self.macro_only = (Buttons::NONE, Dpad::NONE);
        }
    }

    /// The inputs that only the macro gave in the last
    /// [`map_keys`](Self::map_keys) pass: the buttons, and the directions
    /// after invert (before 4-way, SOCD and the D-pad mode). An input
    /// that a live key or the tap also gives is not in it. The screen's
    /// history marks the entries that these inputs start (design §6.8.1).
    pub const fn macro_only(&self) -> (Buttons, Dpad) {
        self.macro_only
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
    use crate::map::{Action, map};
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

    // --- latched keys (design §6.4) ---

    /// The second profile: A is the left shoulder, Up is Down, Left is
    /// Right.
    const OTHER: PinMap = PINS
        .with(A, Action::Button(Buttons::TL2))
        .with(UP, Action::Dpad(Dpad::DOWN))
        .with(LEFT, Action::Dpad(Dpad::RIGHT));

    fn keys(p: &mut Pipeline, game: &[usize], shifted: &[usize], t: u64, map: &PinMap, shift: &PinMap) -> Frame {
        let mut f = Frame::default();
        let pass = KeyPass { game: pins(game), shifted: pins(shifted), ..KeyPass::default() };
        p.map_keys(&pass, t, map, shift, &mut f);
        f
    }

    #[test]
    fn a_held_key_keeps_its_action_until_released() {
        let mut p = Pipeline::new(Settings::new(), 0);
        assert_eq!(keys(&mut p, &[A], &[], 0, &PINS, &PINS).buttons, Buttons::SOUTH);
        p.latch(&PINS, &PINS);
        assert_eq!(p.latched(), 1 << A);
        // The new map: A still gives south while it is held.
        assert_eq!(keys(&mut p, &[A], &[], 1, &OTHER, &OTHER).buttons, Buttons::SOUTH);
        // A key pressed after the switch takes the new map.
        let f = keys(&mut p, &[A, UP], &[], 2, &OTHER, &OTHER);
        assert_eq!((f.buttons, f.dpad), (Buttons::SOUTH, Dpad::DOWN));
        // Released: nothing; pressed again: the new action.
        assert_eq!(keys(&mut p, &[UP], &[], 3, &OTHER, &OTHER).buttons, Buttons::NONE);
        assert_eq!(p.latched(), 0);
        assert_eq!(keys(&mut p, &[A, UP], &[], 4, &OTHER, &OTHER).buttons, Buttons::TL2);
    }

    #[test]
    fn a_key_latched_twice_keeps_its_first_action() {
        let mut p = Pipeline::new(Settings::new(), 0);
        keys(&mut p, &[A], &[], 0, &PINS, &PINS);
        p.latch(&PINS, &PINS);
        keys(&mut p, &[A], &[], 1, &OTHER, &OTHER);
        p.latch(&OTHER, &OTHER);
        let third = PINS.with(A, Action::Button(Buttons::EAST));
        assert_eq!(keys(&mut p, &[A], &[], 2, &third, &third).buttons, Buttons::SOUTH);
    }

    #[test]
    fn a_shifted_key_keeps_its_shift_action() {
        let shift = PINS.with(A, Action::Button(Buttons::NORTH));
        let mut p = Pipeline::new(Settings::new(), 0);
        assert_eq!(keys(&mut p, &[], &[A], 0, &PINS, &shift).buttons, Buttons::NORTH);
        p.latch(&PINS, &shift);
        assert_eq!(keys(&mut p, &[], &[A], 1, &OTHER, &OTHER).buttons, Buttons::NORTH);
        // A shift key with a system action gives nothing (the shift map
        // has no action there), and keeps nothing.
        let mut p = Pipeline::new(Settings::new(), 0);
        let system = PINS.with(A, Action::None);
        keys(&mut p, &[], &[A], 0, &PINS, &system);
        p.latch(&PINS, &system);
        assert_eq!(keys(&mut p, &[], &[A], 1, &OTHER, &OTHER).buttons, Buttons::NONE);
    }

    #[test]
    fn a_layer_ends_the_latch() {
        let mut p = Pipeline::new(Settings::new(), 0);
        keys(&mut p, &[A], &[], 0, &PINS, &PINS);
        p.latch(&PINS, &PINS);
        // The layer opens: a neutral pass maps no pins.
        let pass = KeyPass { neutral: true, ..KeyPass::default() };
        p.map_keys(&pass, 1, &OTHER, &OTHER, &mut Frame::default());
        assert_eq!(p.latched(), 0);
    }

    #[test]
    fn a_latched_direction_keeps_its_direction_and_its_invert() {
        // Left held with invert X (the host sees Right); the new profile
        // maps it to Right and has no invert: still Right until release.
        let s = Settings { invert_x: true, ..Settings::new() };
        let mut p = Pipeline::new(s, 0);
        assert_eq!(keys(&mut p, &[LEFT], &[], 0, &PINS, &PINS).dpad, Dpad::RIGHT);
        p.latch(&PINS, &PINS);
        p.settings = Settings::new();
        assert_eq!(keys(&mut p, &[LEFT], &[], 1, &OTHER, &OTHER).dpad, Dpad::RIGHT);
        // And the other way: no invert, then invert on.
        let mut p = Pipeline::new(Settings::new(), 0);
        assert_eq!(keys(&mut p, &[LEFT], &[], 0, &PINS, &PINS).dpad, Dpad::LEFT);
        p.latch(&PINS, &PINS);
        p.settings = s;
        assert_eq!(keys(&mut p, &[LEFT], &[], 1, &PINS, &PINS).dpad, Dpad::LEFT);
        // A new press takes the new invert.
        assert_eq!(keys(&mut p, &[LEFT, UP], &[], 2, &PINS, &PINS).dpad, Dpad::LEFT | Dpad::UP);
        assert_eq!(keys(&mut p, &[UP], &[], 3, &PINS, &PINS).dpad, Dpad::UP);
        assert_eq!(keys(&mut p, &[UP, LEFT], &[], 4, &PINS, &PINS).dpad, Dpad::RIGHT | Dpad::UP);
    }

    #[test]
    fn socd_works_on_a_latched_and_a_new_direction() {
        // Last wins. Left held (latched); the new profile maps Up to Down
        // and has Right; Right pressed after the switch wins, and Left
        // comes back at its release order.
        let s = Settings { socd: SocdMode::LastWins, ..Settings::new() };
        let mut p = Pipeline::new(s, 0);
        assert_eq!(keys(&mut p, &[LEFT], &[], 0, &PINS, &PINS).dpad, Dpad::LEFT);
        p.latch(&PINS, &PINS);
        let other = OTHER.with(LEFT, Action::Dpad(Dpad::RIGHT));
        assert_eq!(keys(&mut p, &[LEFT, RIGHT], &[], 1, &other, &other).dpad, Dpad::RIGHT);
        assert_eq!(keys(&mut p, &[LEFT], &[], 2, &other, &other).dpad, Dpad::LEFT);
        // Neutral: the latched Left and a new Right cancel.
        let s = Settings { socd: SocdMode::Neutral, ..Settings::new() };
        let mut p = Pipeline::new(s, 0);
        keys(&mut p, &[LEFT], &[], 0, &PINS, &PINS);
        p.latch(&PINS, &PINS);
        assert_eq!(keys(&mut p, &[LEFT, RIGHT], &[], 1, &other, &other).dpad, Dpad::NONE);
        // The new D-pad mode applies at once to the latched direction.
        let mut p = Pipeline::new(Settings::new(), 0);
        keys(&mut p, &[LEFT], &[], 0, &PINS, &PINS);
        p.latch(&PINS, &PINS);
        p.settings.dpad_mode = DpadMode::LeftStick;
        let f = keys(&mut p, &[LEFT], &[], 1, &other, &other);
        assert_eq!((f.dpad, f.left), (Dpad::NONE, (STICK_MIN, STICK_CENTER)));
    }

    #[test]
    fn a_latched_key_keeps_its_turbo() {
        // A has turbo; the new profile has none: A still pulses until
        // released. B has none; the new profile gives it turbo: B stays
        // held until released.
        const B: usize = 6;
        let map = PINS.with(B, Action::Button(Buttons::EAST));
        let mut p = Pipeline::new(Settings::new(), 0);
        p.turbo.set(1 << A, 10);
        keys(&mut p, &[A, B], &[], 0, &map, &map);
        p.latch(&map, &map);
        p.turbo.set(1 << B, 10);
        assert_eq!(keys(&mut p, &[A, B], &[], 60 * MS, &map, &map).buttons, Buttons::EAST);
        assert_eq!(keys(&mut p, &[A, B], &[], 110 * MS, &map, &map).buttons, Buttons::EAST | Buttons::SOUTH);
        // Both released and pressed again: B pulses, A is plain.
        keys(&mut p, &[], &[], 111 * MS, &map, &map);
        keys(&mut p, &[A, B], &[], 112 * MS, &map, &map);
        assert_eq!(keys(&mut p, &[A, B], &[], 170 * MS, &map, &map).buttons, Buttons::SOUTH);
    }

    #[test]
    fn run_latches_too() {
        let mut p = Pipeline::new(Settings::new(), 0);
        let mut f = Frame::default();
        p.run(pins(&[A]), 0, &PINS, &mut f);
        p.latch(&PINS, &PINS);
        p.run(pins(&[A]), 1, &OTHER, &mut f);
        assert_eq!(f.buttons, Buttons::SOUTH);
        p.run(pins(&[]), 2, &OTHER, &mut f);
        p.run(pins(&[A]), 3, &OTHER, &mut f);
        assert_eq!(f.buttons, Buttons::TL2);
    }

    /// Random keys and random map changes: a frame is always what the
    /// maps give when each held key takes the map of the pass it went
    /// down in.
    #[test]
    fn random_switches_keep_each_key_on_its_first_map() {
        let maps = [PINS, OTHER, PINS.with(A, Action::Button(Buttons::EAST)).with(DOWN, Action::Dpad(Dpad::LEFT))];
        let mut rng = Lcg(23);
        let mut p = Pipeline::new(Settings::new(), 0);
        let mut active = 0;
        let mut held = 0u64;
        // The map each held pin went down with.
        let mut down_in = [0usize; 8];
        for step in 0..20_000u64 {
            if rng.next().is_multiple_of(30) {
                p.latch(&maps[active], &maps[active]);
                active = rng.next() as usize % maps.len();
            }
            let pin = rng.range(UP as u64, A as u64 + 1) as usize;
            held ^= 1 << pin;
            if held & 1 << pin != 0 {
                down_in[pin] = active;
            }
            let mut f = Frame::default();
            let pass = KeyPass { game: PinSample(held), ..KeyPass::default() };
            p.map_keys(&pass, step, &maps[active], &maps[active], &mut f);
            let mut want = Frame::default();
            for pin in UP..=A {
                if held & 1 << pin != 0 {
                    let mut one = Frame::default();
                    map(PinSample(1 << pin), &maps[down_in[pin]], &mut one);
                    want.buttons |= one.buttons;
                    want.raw_dpad |= one.raw_dpad;
                }
            }
            assert_eq!((f.buttons, f.raw_dpad), (want.buttons, want.raw_dpad), "step {step}");
        }
    }
}
