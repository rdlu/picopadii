//! The input history of the bottom line (design §6.8.1).
//!
//! Fed with the state the host sees, once per pass or whenever it
//! changes: the D-pad after SOCD and the D-pad mode, and the buttons
//! after the map ([`History::update`]). Learn mode has no map: there the
//! history takes the keys, as a mask over the model's keys
//! ([`History::update_keys`]); the screen names them by
//! [`crate::Names::Keys`]. A new direction or a newly pressed input
//! starts an entry; inputs within [`Timing::combine_ms`] of the
//! entry's start join it (`↓+LB`). An entry stays *held* while one of
//! its inputs is still down; a released entry fades out after
//! [`Timing::fade_ms`]. An entry that comes after a pause gets a gap.
//! Fixed capacity: the oldest entry goes when a new one does not fit.
//!
//! **Turbo counts** (round 13, owner): a held turbo key is one entry (the
//! firmware feeds the buttons with turbo's off half put back), and the
//! entry counts its pulses: `A×12`, counting up while held, frozen at the
//! release. The pulses are faster than the screen's frames (30 a second
//! is 60 edges), so core 0 counts them: [`Presses`] holds, per input,
//! a wrapping count of the times its output went on again while it was
//! held, and [`History::update_counted`] adds what each held entry's
//! inputs gained since the last frame ([`Entry::count`]).
//!
//! **Macro entries** (owner, 2026-11-10): the screen marks the entries
//! that the macro player gives. [`History::update_with_macro`] takes,
//! with the state, the inputs that only the macro gave
//! ([`MacroInputs`]). The rule:
//!
//! - An entry is a *macro entry* ([`Entry::from_macro`]) when every input
//!   that started it is a macro input: its new direction (each of its
//!   bits) and its newly pressed buttons.
//! - The entry keeps that at its start. A live key that joins it later
//!   (within [`Timing::combine_ms`]) does not change it, and a macro
//!   input that joins a live entry does not either.
//! - An input that a live key also gives in that pass is not a macro
//!   input (core 0 leaves it out of the mask). So a live input is never
//!   a macro entry because the macro gives it too; with SOCD, the
//!   direction that the host gets decides.
//!
//! **Macro steps** (round K4, owner: "each step of a macro gets its own
//! entry"): a macro's steps can be shorter than a screen frame (a
//! fireball's are 17 ms). The frame's state alone cannot show them: it
//! joins inputs within [`Timing::combine_ms`], and a new direction then
//! takes the place of the old one. So core 0 logs a *step event*
//! ([`MacroStep`]) each time the macro's inputs change to a state that
//! adds something new ([`MacroSteps::pass`]). The screen gives the
//! frame's events, in order, with the frame's state to
//! [`History::update_with_steps`]. Each event starts its own macro entry
//! with the step's state (`→+X`): it never joins the entry before it,
//! and a later step or direction never joins it (a live button can, as
//! above). The state then starts no entry for the macro's inputs (the
//! events showed them): its entries are live entries, by the other
//! rules above.

use padii_core::{Buttons, Dpad};

/// How many entries the history keeps (design: about 10 to 12).
pub const CAPACITY: usize = 12;

/// The time rules, in milliseconds. Proposals of §6.8.1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    /// Inputs within this time of an entry's start join it (three game
    /// frames: a 16 ms window, smaller than a screen frame, split real combos).
    pub combine_ms: u32,
    /// A released entry goes after this time.
    pub fade_ms: u32,
    /// An entry that starts after this long with nothing held gets a gap.
    pub pause_ms: u32,
}

impl Timing {
    pub const DEFAULT: Timing = Timing { combine_ms: 50, fade_ms: 2000, pause_ms: 500 };
}

impl Default for Timing {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// One history entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The direction, or [`Dpad::NONE`].
    pub dpad: Dpad,
    /// The other inputs: [`Buttons`] bits, or in learn mode a mask over
    /// the model's keys (bit i: `keys[i]`).
    pub inputs: u32,
    /// Whether one of its inputs is still down.
    pub held: bool,
    /// A pause came before it: drawn with a wider gap.
    pub after_pause: bool,
    /// When it started.
    pub start: u32,
    /// The last time it was held (its release, once released).
    pub last: u32,
    /// Turbo: its pulses so far, the first press included (at least 2);
    /// 0 for a normal press.
    pub count: u16,
    /// The macro player gave the inputs that started it (the module's
    /// rule): drawn with the dashed mark.
    pub from_macro: bool,
    /// Its direction is still the current one.
    dpad_held: bool,
    /// Its inputs that are still down.
    inputs_held: u32,
    /// A step event started it ([`History::update_with_steps`]): no later
    /// direction joins it.
    step: bool,
}

impl Entry {
    const EMPTY: Entry = Entry {
        dpad: Dpad::NONE,
        inputs: 0,
        held: false,
        after_pause: false,
        start: 0,
        last: 0,
        count: 0,
        from_macro: false,
        dpad_held: false,
        inputs_held: 0,
        step: false,
    };
}

/// Per input, a wrapping count of its re-presses: the times its output
/// went on again while the input stayed held (a turbo key's pulses after
/// the first). Core 0 counts them each pass; the screen reads them each
/// frame ([`History::update_counted`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Presses {
    /// By [`Buttons`] bit.
    pub buttons: [u8; 32],
    /// By [`Dpad`] bit (up, down, left, right).
    pub dpad: [u8; 4],
}

impl Presses {
    pub const NONE: Presses = Presses { buttons: [0; 32], dpad: [0; 4] };

    /// One pass: `held` is what is held (turbo's off half included),
    /// `out` what the host gets, `before` the last pass's pair. Each
    /// input whose output went on again while it stayed held counts one.
    /// With no turbo key held, a few compares.
    pub fn count(&mut self, before: (Buttons, Dpad, Buttons, Dpad), held: (Buttons, Dpad), out: (Buttons, Dpad)) {
        let (held_b, held_d, out_b, out_d) = before;
        let mut b = out.0.0 & !out_b.0 & held_b.0 & held.0.0;
        while b != 0 {
            let i = b.trailing_zeros() as usize;
            b &= b - 1;
            self.buttons[i] = self.buttons[i].wrapping_add(1);
        }
        let mut d = out.1.0 & !out_d.0 & held_d.0 & held.1.0 & Dpad::ALL.0;
        while d != 0 {
            let i = d.trailing_zeros() as usize;
            d &= d - 1;
            if let Some(c) = self.dpad.get_mut(i) {
                *c = c.wrapping_add(1);
            }
        }
    }
}

/// The inputs that only the macro player gave, as the history sees
/// them: the buttons after the map, the directions after invert (the
/// host's directions are a part of them after 4-way and SOCD). Sticky
/// over a screen frame, as the buttons are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MacroInputs {
    pub buttons: Buttons,
    pub dpad: Dpad,
}

impl MacroInputs {
    pub const NONE: MacroInputs = MacroInputs { buttons: Buttons::NONE, dpad: Dpad::NONE };
}

/// A step event: the macro's inputs changed to a state that adds a new
/// direction or a newly pressed button. The state is all that only the
/// macro gives ([`MacroInputs`]), at the pass where it started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MacroStep {
    /// When the step started, on the history's millisecond clock.
    pub time: u32,
    pub buttons: Buttons,
    pub dpad: Dpad,
}

impl MacroStep {
    pub const NONE: MacroStep = MacroStep { time: 0, buttons: Buttons::NONE, dpad: Dpad::NONE };
}

/// How many step events core 0 keeps between two screen frames. A
/// frame is 20 ms; eight steps in it are steps of 2.5 ms, too short to
/// read on the screen.
pub const STEP_CAPACITY: usize = 8;

/// Core 0's log of step events ([`MacroStep`]) since the screen's last
/// read. Fixed capacity: when it is full, a new event takes the place of
/// the newest one. So the last entry shows the macro's state now, and a
/// pass never moves the queue. The steps between are lost; they were
/// shorter than 2.5 ms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MacroSteps {
    steps: [MacroStep; STEP_CAPACITY],
    len: u8,
    /// The macro's inputs at the last pass.
    last: MacroInputs,
}

impl Default for MacroSteps {
    fn default() -> Self {
        Self::NONE
    }
}

impl MacroSteps {
    pub const NONE: MacroSteps =
        MacroSteps { steps: [MacroStep::NONE; STEP_CAPACITY], len: 0, last: MacroInputs::NONE };

    /// One pass of core 0: `from_macro` is what only the macro gives now,
    /// `before` the host's buttons and direction at the last pass, `dpad`
    /// the host's direction now. A step event when the macro gives a
    /// button that the host did not have, or a new direction that
    /// changes the host's direction. `now` (milliseconds) runs only for
    /// an event. With no change of the macro's inputs, one compare.
    #[inline(always)]
    pub fn pass(&mut self, now: impl FnOnce() -> u32, before: (Buttons, Dpad), dpad: Dpad, from_macro: MacroInputs) {
        if from_macro == self.last {
            return;
        }
        let new_buttons = from_macro.buttons.0 & !self.last.buttons.0 & !before.0.0;
        let new_dpad = !from_macro.dpad.is_empty() && from_macro.dpad != self.last.dpad && dpad != before.1;
        self.last = from_macro;
        if new_buttons != 0 || new_dpad {
            let step = MacroStep { time: now(), buttons: from_macro.buttons, dpad: from_macro.dpad };
            let len = usize::from(self.len);
            match self.steps.get_mut(len) {
                Some(slot) => {
                    *slot = step;
                    self.len += 1;
                }
                None => self.steps[STEP_CAPACITY - 1] = step,
            }
        }
    }

    /// The events since the last [`clear`](Self::clear), oldest first.
    pub fn steps(&self) -> &[MacroStep] {
        &self.steps[..usize::from(self.len)]
    }

    /// Empties the log (the screen's read); keeps the last pass's state.
    pub fn clear(&mut self) {
        self.len = 0;
    }
}

/// What a frame's update knows of the macro's inputs.
#[derive(Clone, Copy)]
enum Macro {
    /// Only the state: the module's macro-entry rule.
    State(MacroInputs),
    /// The step events showed them: they start no entry.
    Logged(MacroInputs),
}

/// The history: at most [`CAPACITY`] entries, oldest first.
#[derive(Clone, Debug)]
pub struct History {
    timing: Timing,
    entries: [Entry; CAPACITY],
    len: usize,
    prev_dpad: Dpad,
    prev_inputs: u32,
    /// Since when nothing is held; `None` while something is.
    idle_since: Option<u32>,
    /// The re-press counts at the last [`History::update_counted`];
    /// `None` before the first.
    presses: Option<Presses>,
}

impl Default for History {
    fn default() -> Self {
        Self::new(Timing::DEFAULT)
    }
}

/// `a` is at least `ms` after `b`, on a wrapping millisecond clock.
fn elapsed(now: u32, since: u32) -> u32 {
    now.wrapping_sub(since)
}

impl History {
    pub const fn new(timing: Timing) -> Self {
        Self {
            timing,
            entries: [Entry::EMPTY; CAPACITY],
            len: 0,
            prev_dpad: Dpad::NONE,
            prev_inputs: 0,
            idle_since: None,
            presses: None,
        }
    }

    /// The entries, oldest first.
    pub fn entries(&self) -> &[Entry] {
        &self.entries[..self.len]
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    /// Takes the state at `now` (milliseconds, wrapping): the direction
    /// and the buttons as the host sees them.
    pub fn update(&mut self, now: u32, dpad: Dpad, buttons: Buttons) {
        self.feed(now, dpad, buttons.0, None, Macro::State(MacroInputs::NONE));
    }

    /// [`update`](Self::update) with the re-press counts: each held
    /// entry counts what its held inputs gained since the last call (the
    /// most of them, for an entry of two turbo keys). The first call
    /// only takes the counts.
    pub fn update_counted(&mut self, now: u32, dpad: Dpad, buttons: Buttons, presses: &Presses) {
        self.feed(now, dpad, buttons.0, Some(presses), Macro::State(MacroInputs::NONE));
    }

    /// [`update_counted`](Self::update_counted) with the inputs that only
    /// the macro player gave: the entries that they start are macro
    /// entries ([`Entry::from_macro`]).
    pub fn update_with_macro(
        &mut self,
        now: u32,
        dpad: Dpad,
        buttons: Buttons,
        presses: &Presses,
        from_macro: MacroInputs,
    ) {
        self.feed(now, dpad, buttons.0, Some(presses), Macro::State(from_macro));
    }

    /// [`update_with_macro`](Self::update_with_macro) with core 0's step
    /// events of the frame ([`MacroSteps::steps`], oldest first): each
    /// event is a macro entry of its own with the step's state. Then the
    /// state: the macro's inputs start no entry there (the events showed
    /// them), so each entry that the state starts is a live entry.
    pub fn update_with_steps(
        &mut self,
        now: u32,
        dpad: Dpad,
        buttons: Buttons,
        presses: &Presses,
        from_macro: MacroInputs,
        steps: &[MacroStep],
    ) {
        for step in steps {
            self.macro_step(*step);
        }
        self.feed(now, dpad, buttons.0, Some(presses), Macro::Logged(from_macro));
    }

    /// One step event: a new macro entry with the step's state.
    fn macro_step(&mut self, step: MacroStep) {
        let dpad = step.dpad & Dpad::ALL;
        let inputs = step.buttons.0;
        if dpad.is_empty() && inputs == 0 {
            return;
        }
        // A new direction releases the other directions, as in an update.
        if !dpad.is_empty() {
            for e in &mut self.entries[..self.len] {
                e.dpad_held &= e.dpad == dpad;
            }
        }
        // The last frame can be read after the event's time: then no pause.
        let pause = self.timing.pause_ms;
        let after_pause = self.idle_since.is_some_and(|t| {
            let d = elapsed(step.time, t);
            d < 1 << 31 && d >= pause
        });
        self.push(Entry {
            dpad,
            inputs,
            held: true,
            after_pause,
            start: step.time,
            last: step.time,
            count: 0,
            from_macro: true,
            dpad_held: !dpad.is_empty(),
            inputs_held: inputs,
            step: true,
        });
        self.idle_since = None;
    }

    /// Learn mode: the direction (none, with no map) and the pressed
    /// keys, a mask over the model's keys.
    pub fn update_keys(&mut self, now: u32, dpad: Dpad, keys: u32) {
        self.feed(now, dpad, keys, None, Macro::State(MacroInputs::NONE));
    }

    fn feed(&mut self, now: u32, dpad: Dpad, inputs: u32, presses: Option<&Presses>, from_macro: Macro) {
        let dpad = dpad & Dpad::ALL;
        // 1. What is still held.
        for e in &mut self.entries[..self.len] {
            e.dpad_held &= e.dpad == dpad;
            e.inputs_held &= inputs;
            let held = e.dpad_held || e.inputs_held != 0;
            if e.held {
                e.last = now;
            }
            e.held = held;
        }

        // 2. New inputs: a new direction, newly pressed inputs. With the
        // step events, not the macro's: the events showed them.
        let mut new_dpad = dpad != self.prev_dpad && !dpad.is_empty();
        let mut new_inputs = inputs & !self.prev_inputs;
        let from_macro = match from_macro {
            Macro::State(m) => m,
            Macro::Logged(m) => {
                new_dpad &= !m.dpad.contains(dpad);
                new_inputs &= !m.buttons.0;
                MacroInputs::NONE
            }
        };
        if new_dpad || new_inputs != 0 {
            let combine = self.len > 0 && {
                let last = &self.entries[self.len - 1];
                elapsed(now, last.start) < self.timing.combine_ms && !(new_dpad && last.step)
            };
            if combine {
                let e = &mut self.entries[self.len - 1];
                if new_dpad {
                    e.dpad = dpad;
                    e.dpad_held = true;
                }
                e.inputs |= new_inputs;
                e.inputs_held |= new_inputs;
                e.held = true;
                e.last = now;
            } else {
                let after_pause = self.idle_since.is_some_and(|t| elapsed(now, t) >= self.timing.pause_ms);
                // Every input that starts it is the macro's.
                let macro_dpad = !new_dpad || from_macro.dpad.contains(dpad);
                let macro_inputs = new_inputs & !from_macro.buttons.0 == 0;
                let e = Entry {
                    dpad: if new_dpad { dpad } else { Dpad::NONE },
                    inputs: new_inputs,
                    held: true,
                    after_pause,
                    start: now,
                    last: now,
                    count: 0,
                    from_macro: macro_dpad && macro_inputs,
                    dpad_held: new_dpad,
                    inputs_held: new_inputs,
                    step: false,
                };
                self.push(e);
            }
        }

        // 3. Turbo: the held entries count their inputs' new pulses.
        if let Some(p) = presses {
            if let Some(last) = self.presses {
                for e in &mut self.entries[..self.len] {
                    let mut gained = 0u8;
                    let mut bits = e.inputs_held;
                    while bits != 0 {
                        let i = bits.trailing_zeros() as usize;
                        bits &= bits - 1;
                        gained = gained.max(p.buttons[i].wrapping_sub(last.buttons[i]));
                    }
                    if e.dpad_held {
                        for i in (0..4).filter(|i| e.dpad.0 >> i & 1 == 1) {
                            gained = gained.max(p.dpad[i].wrapping_sub(last.dpad[i]));
                        }
                    }
                    if gained > 0 {
                        e.count = e.count.max(1).saturating_add(u16::from(gained));
                    }
                }
            }
            self.presses = Some(*p);
        }

        // 4. Released entries fade out.
        let fade = self.timing.fade_ms;
        self.retain(|e| e.held || elapsed(now, e.last) < fade);

        let anything = !dpad.is_empty() || inputs != 0;
        match (anything, self.idle_since) {
            (true, _) => self.idle_since = None,
            (false, None) => self.idle_since = Some(now),
            (false, Some(_)) => {}
        }
        self.prev_dpad = dpad;
        self.prev_inputs = inputs;
    }

    fn push(&mut self, e: Entry) {
        if self.len == CAPACITY {
            self.entries.copy_within(1.., 0);
            self.len -= 1;
        }
        self.entries[self.len] = e;
        self.len += 1;
    }

    fn retain(&mut self, keep: impl Fn(&Entry) -> bool) {
        let mut kept = 0;
        for i in 0..self.len {
            if keep(&self.entries[i]) {
                self.entries[kept] = self.entries[i];
                kept += 1;
            }
        }
        self.len = kept;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOWN: Dpad = Dpad::DOWN;
    const DOWN_RIGHT: Dpad = Dpad(Dpad::DOWN.0 | Dpad::RIGHT.0);
    const RIGHT: Dpad = Dpad::RIGHT;
    const A: Buttons = Buttons::SOUTH;
    const LB: Buttons = Buttons::TL;
    const NO: Buttons = Buttons::NONE;

    fn summary(h: &History) -> std::vec::Vec<(u8, Buttons, bool, bool)> {
        h.entries().iter().map(|e| (e.dpad.0, Buttons(e.inputs), e.held, e.after_pause)).collect()
    }

    #[test]
    fn a_motion_then_a_button() {
        let mut h = History::default();
        h.update(0, DOWN, NO);
        h.update(100, DOWN_RIGHT, NO);
        h.update(200, RIGHT, NO);
        h.update(250, Dpad::NONE, NO);
        h.update(300, Dpad::NONE, A);
        h.update(350, Dpad::NONE, NO);
        assert_eq!(
            summary(&h),
            [
                (DOWN.0, NO, false, false),
                (DOWN_RIGHT.0, NO, false, false),
                (RIGHT.0, NO, false, false),
                (0, A, false, false)
            ]
        );
    }

    #[test]
    fn inputs_in_one_frame_join_and_stay_held() {
        let mut h = History::default();
        h.update(1000, DOWN, NO);
        h.update(1010, DOWN, LB);
        assert_eq!(summary(&h), [(DOWN.0, LB, true, false)]);
        // Still held while either is down.
        h.update(1500, Dpad::NONE, LB);
        assert_eq!(summary(&h), [(DOWN.0, LB, true, false)]);
        h.update(1600, Dpad::NONE, NO);
        assert_eq!(summary(&h), [(DOWN.0, LB, false, false)]);
        // Too late to join: a new entry.
        h.update(1620, DOWN, NO);
        h.update(1680, DOWN, A);
        assert_eq!(summary(&h)[1..], [(DOWN.0, NO, true, false), (0, A, true, false)]);
    }

    #[test]
    fn keys_pressed_up_to_50_ms_apart_join() {
        // The screen samples each 20 ms: keys pressed 30 ms apart land two
        // frames apart and still join.
        let mut h = History::default();
        h.update(1000, DOWN, NO);
        h.update(1020, DOWN, NO);
        h.update(1040, DOWN, LB);
        assert_eq!(summary(&h), [(DOWN.0, LB, true, false)]);
        h.update(1060, Dpad::NONE, NO);
        h.update(2000, Dpad::NONE, A);
        h.update(2060, Dpad::NONE, A | LB);
        assert_eq!(summary(&h)[1..], [(0, A, true, true), (0, LB, true, false)]);
    }

    #[test]
    fn a_direction_change_releases_the_old_direction() {
        let mut h = History::default();
        h.update(0, DOWN, NO);
        h.update(100, DOWN_RIGHT, NO);
        assert_eq!(summary(&h), [(DOWN.0, NO, false, false), (DOWN_RIGHT.0, NO, true, false)]);
        // Back to down: a new entry, not the old one held again.
        h.update(200, DOWN, NO);
        assert_eq!(summary(&h)[2], (DOWN.0, NO, true, false));
        assert!(!h.entries()[0].held);
    }

    #[test]
    fn a_pause_gives_a_gap() {
        let mut h = History::default();
        h.update(0, Dpad::NONE, A);
        h.update(50, Dpad::NONE, NO);
        h.update(400, Dpad::NONE, A);
        h.update(450, Dpad::NONE, NO);
        h.update(1500, DOWN, LB);
        assert_eq!(summary(&h), [(0, A, false, false), (0, A, false, false), (DOWN.0, LB, true, true)]);
    }

    #[test]
    fn released_entries_fade_held_ones_stay() {
        let mut h = History::default();
        h.update(0, Dpad::NONE, LB);
        h.update(10, Dpad::NONE, LB | A);
        h.update(30, Dpad::NONE, LB);
        h.update(60, DOWN, LB);
        h.update(70, Dpad::NONE, LB);
        // LB+A is held (LB down), the down entry was released at 70.
        h.update(2069, Dpad::NONE, LB);
        assert_eq!(h.entries().len(), 2);
        h.update(2070, Dpad::NONE, LB);
        assert_eq!(summary(&h), [(0, LB | A, true, false)]);
        h.update(3000, Dpad::NONE, NO);
        h.update(4999, Dpad::NONE, NO);
        assert_eq!(h.entries().len(), 1);
        h.update(5000, Dpad::NONE, NO);
        assert!(h.entries().is_empty());
    }

    #[test]
    fn keeps_the_newest_when_full() {
        let mut h = History::default();
        for i in 0..20u32 {
            h.update(i * 100, Dpad::NONE, Buttons(1 << (i % 8)));
            h.update(i * 100 + 50, Dpad::NONE, NO);
        }
        assert_eq!(h.entries().len(), CAPACITY);
        assert_eq!(h.entries()[CAPACITY - 1].inputs, 1 << (19 % 8));
        assert_eq!(h.entries()[0].start, (20 - CAPACITY as u32) * 100);
    }

    /// Core 0's side: one pass at a time, the output pulsing while held.
    fn pulse(p: &mut Presses, prev: &mut (Buttons, Dpad, Buttons, Dpad), held: (Buttons, Dpad), out: (Buttons, Dpad)) {
        p.count(*prev, held, out);
        *prev = (held.0, held.1, out.0, out.1);
    }

    #[test]
    fn presses_count_the_output_going_on_again_while_held() {
        let mut p = Presses::NONE;
        let mut prev = (NO, Dpad::NONE, NO, Dpad::NONE);
        // A normal press: on, held, released: nothing counted.
        pulse(&mut p, &mut prev, (LB, Dpad::NONE), (LB, Dpad::NONE));
        pulse(&mut p, &mut prev, (LB, Dpad::NONE), (LB, Dpad::NONE));
        pulse(&mut p, &mut prev, (NO, Dpad::NONE), (NO, Dpad::NONE));
        assert_eq!(p, Presses::NONE);
        // Turbo A: on (the press), off, on, off, on: two re-presses.
        for out in [A, NO, A, NO, A] {
            pulse(&mut p, &mut prev, (A, Dpad::NONE), (out, Dpad::NONE));
        }
        assert_eq!(p.buttons[0], 2);
        // A release and a new press is not a re-press.
        pulse(&mut p, &mut prev, (NO, Dpad::NONE), (NO, Dpad::NONE));
        pulse(&mut p, &mut prev, (A, Dpad::NONE), (A, Dpad::NONE));
        assert_eq!(p.buttons[0], 2);
        // A turbo direction.
        for out in [DOWN, Dpad::NONE, DOWN] {
            pulse(&mut p, &mut prev, (NO, DOWN), (NO, out));
        }
        assert_eq!(p.dpad, [0, 1, 0, 0]);
    }

    /// A held turbo key: one entry, counting up while held, frozen at
    /// the release; a normal press has no count.
    #[test]
    fn a_turbo_entry_counts_its_pulses() {
        let mut h = History::default();
        let mut p = Presses::NONE;
        p.buttons[5] = 200; // Core 0's counts before the screen's first frame.
        h.update_counted(0, Dpad::NONE, NO, &p);
        h.update_counted(20, Dpad::NONE, A, &p);
        assert_eq!(h.entries()[0].count, 0);
        // Ten pulses a second, read each 20 ms frame: one re-press a 100 ms.
        let mut t = 20;
        for n in 1..=11u16 {
            t += 100;
            p.buttons[0] = p.buttons[0].wrapping_add(1);
            h.update_counted(t, Dpad::NONE, A, &p);
            assert_eq!(h.entries()[0].count, n + 1);
        }
        // Released: frozen, though the counts move on (another key).
        h.update_counted(t + 20, Dpad::NONE, NO, &p);
        p.buttons[0] = p.buttons[0].wrapping_add(3);
        h.update_counted(t + 40, Dpad::NONE, NO, &p);
        assert_eq!((h.entries()[0].count, h.entries()[0].held), (12, false));
        // A normal press after it: no count.
        h.update_counted(t + 60, Dpad::NONE, LB, &p);
        h.update_counted(t + 80, Dpad::NONE, NO, &p);
        assert_eq!(h.entries()[1].count, 0);
        // Two pulses within one frame both count; the counts may wrap.
        let mut h = History::default();
        let mut p = Presses { buttons: [254; 32], dpad: [0; 4] };
        h.update_counted(0, Dpad::NONE, A, &p);
        p.buttons[0] = 0;
        h.update_counted(20, Dpad::NONE, A, &p);
        assert_eq!(h.entries()[0].count, 3);
        // A turbo direction counts too; plain `update` never counts.
        let mut h = History::default();
        let mut p = Presses::NONE;
        h.update_counted(0, DOWN, NO, &p);
        p.dpad[1] = 4;
        h.update_counted(20, DOWN, NO, &p);
        assert_eq!(h.entries()[0].count, 5);
        h.update(40, DOWN, NO);
        assert_eq!(h.entries()[0].count, 5);
    }

    /// The macro-entry rule (module doc), by hand: each entry's
    /// `from_macro` from what started it.
    #[test]
    fn macro_entries_are_the_ones_the_macro_starts() {
        let p = Presses::NONE;
        let m = |buttons, dpad| MacroInputs { buttons, dpad };
        let none = MacroInputs::NONE;
        let macros = |h: &History| h.entries().iter().map(|e| e.from_macro).collect::<std::vec::Vec<_>>();
        // A macro's A, then its Right: two macro entries.
        let mut h = History::default();
        h.update_with_macro(0, Dpad::NONE, A, &p, m(A, Dpad::NONE));
        h.update_with_macro(100, Dpad::NONE, NO, &p, none);
        h.update_with_macro(200, RIGHT, NO, &p, m(NO, RIGHT));
        assert_eq!(macros(&h), [true, true]);
        // A live key that joins the macro entry keeps it a macro entry,
        // and it stays held while the live key is down.
        h.update_with_macro(220, RIGHT, LB, &p, m(NO, RIGHT));
        h.update_with_macro(400, Dpad::NONE, LB, &p, none);
        assert_eq!(summary(&h)[1], (RIGHT.0, LB, true, false));
        assert_eq!(macros(&h), [true, true]);
        // A live entry that the macro joins stays a live entry.
        let mut h = History::default();
        h.update_with_macro(0, Dpad::NONE, LB, &p, none);
        h.update_with_macro(20, Dpad::NONE, LB | A, &p, m(A, Dpad::NONE));
        assert_eq!(summary(&h), [(0, LB | A, true, false)]);
        assert_eq!(macros(&h), [false]);
        // A live key and a macro input start one entry: a live entry.
        let mut h = History::default();
        h.update_with_macro(0, Dpad::NONE, LB | A, &p, m(A, Dpad::NONE));
        assert_eq!(macros(&h), [false]);
        // The same input, live and from the macro: core 0 leaves it out
        // of the mask, so it is a live entry.
        let mut h = History::default();
        h.update_with_macro(0, Dpad::NONE, A, &p, none);
        assert_eq!(macros(&h), [false]);
        // A diagonal of a live Down and the macro's Right: a live entry.
        let mut h = History::default();
        h.update_with_macro(0, DOWN_RIGHT, NO, &p, m(NO, RIGHT));
        assert_eq!(macros(&h), [false]);
        // SOCD gave the host the macro's Right of a live Left and the
        // macro's Right: a macro entry; the live Left back is a live one.
        let mut h = History::default();
        h.update_with_macro(0, Dpad::LEFT, NO, &p, none);
        h.update_with_macro(100, RIGHT, NO, &p, m(NO, RIGHT));
        h.update_with_macro(200, Dpad::LEFT, NO, &p, none);
        assert_eq!(macros(&h), [false, true, false]);
        // The other updates never make a macro entry.
        let mut h = History::default();
        h.update(0, Dpad::NONE, A);
        h.update_counted(100, Dpad::NONE, LB, &p);
        h.update_keys(200, Dpad::NONE, 1);
        assert_eq!(macros(&h), [false, false, false]);
    }

    /// Core 0 and the screen, one millisecond at a time: `live` and
    /// `play` (the macro's inputs) at each millisecond, a frame each 20 ms
    /// from `phase`, until `end`. Core 0 keeps the sticky inputs as the
    /// snapshot does; the frame takes the D-pad as the screen does (an
    /// axis seen during the frame shows its value now).
    fn run(
        phase: u32,
        end: u32,
        live: impl Fn(u32) -> (Buttons, Dpad),
        play: impl Fn(u32) -> (Buttons, Dpad),
    ) -> History {
        let mut h = History::default();
        let mut log = MacroSteps::NONE;
        let (mut host, mut seen_b, mut seen_d, mut seen_m) = ((NO, Dpad::NONE), NO, Dpad::NONE, MacroInputs::NONE);
        let p = Presses::NONE;
        for t in 0..end {
            let (lb, ld) = live(t);
            let (mb, md) = play(t);
            let now = (lb | mb, ld | md);
            // What only the macro gives (`Pipeline::macro_only`).
            let m = MacroInputs { buttons: Buttons(mb.0 & !lb.0), dpad: md & !ld };
            log.pass(|| t, host, now.1, m);
            host = now;
            seen_b |= now.0;
            seen_d |= now.1;
            seen_m.buttons |= m.buttons;
            seen_m.dpad |= m.dpad;
            if t % 20 == phase {
                let mut d = seen_d;
                for axis in [Dpad::VERTICAL, Dpad::HORIZONTAL] {
                    if d.contains(axis) {
                        d = (d & !axis) | (now.1 & axis);
                    }
                }
                h.update_with_steps(t, d, Buttons(now.0.0 | seen_b.0), &p, seen_m, log.steps());
                log.clear();
                (seen_b, seen_d, seen_m) = (NO, Dpad::NONE, MacroInputs::NONE);
            }
        }
        h
    }

    fn shown(h: &History) -> std::vec::Vec<(u8, Buttons, bool)> {
        h.entries().iter().map(|e| (e.dpad.0, Buttons(e.inputs), e.from_macro)).collect()
    }

    const X: Buttons = Buttons::WEST;

    /// Round K4: the fireball (macro-3, 17 ms steps) shows its three
    /// steps in order, each a macro entry, whatever the frames' phase.
    #[test]
    fn a_fireball_shows_each_step() {
        let fireball = |t: u32| match t {
            100..117 => (NO, DOWN),
            117..134 => (NO, DOWN_RIGHT),
            134..151 => (X, RIGHT),
            _ => (NO, Dpad::NONE),
        };
        for phase in 0..20 {
            let h = run(phase, 300, |_| (NO, Dpad::NONE), fireball);
            assert_eq!(shown(&h), [(DOWN.0, NO, true), (DOWN_RIGHT.0, NO, true), (RIGHT.0, X, true)], "{phase}");
            assert_eq!(h.entries().iter().map(|e| e.start).collect::<std::vec::Vec<_>>(), [100, 117, 134]);
            assert!(h.entries().iter().all(|e| !e.held));
        }
    }

    /// Round K2: macro-0 (300 ms steps) shows A, →, →+A, as before the
    /// step events.
    #[test]
    fn a_slow_macro_shows_each_step() {
        let slow = |t: u32| match t {
            100..400 => (A, Dpad::NONE),
            700..1000 => (NO, RIGHT),
            1600..1900 => (A, RIGHT),
            _ => (NO, Dpad::NONE),
        };
        for phase in [0, 7, 19] {
            let h = run(phase, 2000, |_| (NO, Dpad::NONE), slow);
            assert_eq!(shown(&h), [(0, A, true), (RIGHT.0, NO, true), (RIGHT.0, A, true)]);
            assert!(h.entries()[2].after_pause);
        }
    }

    /// Round K3: a live A held under macro-0. The live A keeps its live,
    /// held entry; the macro's A is the live key's, so its steps show
    /// only →, twice.
    #[test]
    fn a_live_key_under_a_macro_keeps_its_entry() {
        let slow = |t: u32| match t {
            100..400 => (A, Dpad::NONE),
            700..1000 => (NO, RIGHT),
            1600..1900 => (A, RIGHT),
            _ => (NO, Dpad::NONE),
        };
        let h = run(5, 2000, |_| (A, Dpad::NONE), slow);
        assert_eq!(shown(&h), [(0, A, false), (RIGHT.0, NO, true), (RIGHT.0, NO, true)]);
        assert!(h.entries()[0].held);
        // A live LB pressed 10 ms after a step joins the step's entry.
        // A live direction then is a live entry of its own (and, by the
        // 50 ms rule, ↘ turns ↓ when the macro lets Right go).
        let play = |t: u32| if (100..117).contains(&t) { (NO, RIGHT) } else { (NO, Dpad::NONE) };
        let live = |t: u32| match t {
            110..300 => (LB, Dpad::NONE),
            _ => (NO, Dpad::NONE),
        };
        let h = run(15, 400, live, play);
        assert_eq!(shown(&h), [(RIGHT.0, LB, true)]);
        let live = |t: u32| if (105..300).contains(&t) { (NO, DOWN) } else { (NO, Dpad::NONE) };
        let h = run(15, 400, live, play);
        assert_eq!(shown(&h), [(RIGHT.0, NO, true), (DOWN.0, NO, false)]);
    }

    /// A full log keeps its first events and the newest one: the last
    /// entry shows the macro's state now.
    #[test]
    fn a_full_step_log_keeps_the_newest_event() {
        let mut log = MacroSteps::NONE;
        let none = (NO, Dpad::NONE);
        for i in 0..10u32 {
            let m = MacroInputs { buttons: Buttons(1 << i), dpad: Dpad::NONE };
            log.pass(|| i, none, Dpad::NONE, m);
        }
        assert_eq!(log.steps().len(), STEP_CAPACITY);
        assert_eq!(log.steps()[6], MacroStep { time: 6, buttons: Buttons(1 << 6), dpad: Dpad::NONE });
        assert_eq!(log.steps()[7], MacroStep { time: 9, buttons: Buttons(1 << 9), dpad: Dpad::NONE });
        let mut h = History::default();
        let m = MacroInputs { buttons: Buttons(0x3ff), dpad: Dpad::NONE };
        h.update_with_steps(20, Dpad::NONE, Buttons(1 << 9), &Presses::NONE, m, log.steps());
        // Eight macro entries; the state adds none.
        assert_eq!(h.entries().len(), STEP_CAPACITY);
        assert!(h.entries().iter().all(|e| e.from_macro));
        assert_eq!(h.entries()[7].inputs, 1 << 9);
        assert!(h.entries()[7].held && !h.entries()[6].held);
        // After the read the log is empty and logs again; the same state
        // logs nothing.
        log.clear();
        log.pass(|| 30, none, Dpad::NONE, MacroInputs { buttons: Buttons(1 << 9), dpad: Dpad::NONE });
        assert!(log.steps().is_empty());
        log.pass(|| 31, none, Dpad::NONE, MacroInputs { buttons: Buttons((1 << 9) | 1), dpad: Dpad::NONE });
        assert_eq!(log.steps().len(), 1);
    }

    /// Core 0's log: an event when the macro adds a button the host did
    /// not have, or changes the host's direction to a new one of its own.
    #[test]
    fn the_step_log_takes_what_the_macro_adds() {
        let m = |buttons, dpad| MacroInputs { buttons, dpad };
        let none = (NO, Dpad::NONE);
        let mut log = MacroSteps::NONE;
        // A release in the macro's state, and a pause: no event.
        log.pass(|| 0, none, DOWN_RIGHT, m(A, DOWN_RIGHT));
        log.pass(|| 1, (A, DOWN_RIGHT), DOWN_RIGHT, m(NO, DOWN_RIGHT));
        log.pass(|| 2, (NO, DOWN_RIGHT), Dpad::NONE, MacroInputs::NONE);
        // A direction change with the same buttons: an event.
        log.pass(|| 3, none, DOWN, m(NO, DOWN));
        log.pass(|| 4, (NO, DOWN), RIGHT, m(NO, RIGHT));
        let times = |log: &MacroSteps| log.steps().iter().map(|s| s.time).collect::<std::vec::Vec<_>>();
        assert_eq!(times(&log), [0, 3, 4]);
        // A live Right released while the macro gives Right: the host's
        // direction does not change, no event. The same for a button.
        let mut log = MacroSteps::NONE;
        log.pass(|| 0, (A, RIGHT), RIGHT, m(A, RIGHT));
        assert!(log.steps().is_empty());
    }

    #[test]
    fn the_clock_may_wrap() {
        let mut h = History::default();
        let t = u32::MAX - 5;
        h.update(t, DOWN, NO);
        h.update(t.wrapping_add(10), DOWN, A);
        assert_eq!(summary(&h), [(DOWN.0, A, true, false)]);
        h.update(t.wrapping_add(20), Dpad::NONE, NO);
        h.update(t.wrapping_add(2019), Dpad::NONE, NO);
        assert_eq!(h.entries().len(), 1);
        h.update(t.wrapping_add(2020), Dpad::NONE, NO);
        assert!(h.entries().is_empty());
    }
}
