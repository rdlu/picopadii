//! The macro player (design §6.4, configuration §7.1.1, owner
//! 2026-11-10): a key with a macro action plays a list of steps.
//!
//! - [`MacroSet`] holds the macros of the running profile: up to
//!   [`MAX_MACROS`], with [`MAX_MACRO_STEPS`] steps in all. A step
//!   ([`MacroStep`]) presses its buttons and directions for `hold_ms`,
//!   then nothing for `wait_ms`. A step with no input is a pause.
//! - [`MacroKeys`] tells which pins start which macro: one table for the
//!   pin map, one for the shift layer.
//! - [`MacroPlayer`] plays them, one pass at a time, from the pass
//!   timestamps (no timer). The pipeline runs it at stage 2, after the
//!   map ([`crate::Pipeline::map_keys`]): its inputs are an OR with the
//!   live keys, before the direction modifiers, SOCD and the D-pad mode,
//!   so those act on them as on a key. Turbo does not act on them.
//!
//! **The rules** (owner, 2026-11-10):
//!
//! - A key down starts its macro. An index with no macro does nothing.
//! - A macro plays one time, to its end, also when its key goes up.
//! - `repeat`: the macro plays again while its key stays down. It stops
//!   at the end of the step in which the key goes up.
//! - `queue` (not with `repeat`): a press of the macro's key while it
//!   plays is kept, and the macro plays again at once at its end. A
//!   further press is dropped: at most two plays in a row. Without
//!   `queue` (`ignore`), such a press has no effect.
//! - One macro plays at a time: another macro key has no effect while one
//!   plays, and is not kept.
//! - [`MacroPlayer::stop`] stops the macro and drops a kept press (a
//!   profile switch, an edit of the maps or the macros).
//! - [`MacroPlayer::set_enabled`] turns the player off and on (the
//!   controller relay; a tournament rule later, M9).
//!
//! **The time** (builder, 2026-11-10). A play has a fixed schedule from
//! the pass in which its key went down: step *k* starts when step *k* − 1
//! ends, not at the pass that sees it end. A late pass (a flash step
//! stops core 0 for about 45 ms) moves the player to the step that the
//! pass's time is in: the steps that fell in the gap are not played
//! again, and the macro does not get longer. Only the step that the late
//! pass lands in can show for a shorter time. A `repeat` macro that is
//! more than a full play behind skips the whole plays at once.
//!
//! **"The key"** of a play is the pin that started it. A press of
//! another pin with the same macro index counts as a press of the
//! macro's key (for `queue`). A key is up when its pin is in neither the
//! game pins nor the shifted pins of the pass. A latched pin (design
//! §6.4) is never a macro key: the pipeline leaves it out.
//!
//! **Cost of a pass** with no macro playing and no macro key held: two
//! ANDs, two ORs and two compares, then a return. While a macro plays: a
//! compare with the step's end, and a step for each step that ends in
//! the pass.

use crate::{Buttons, Dpad};

/// The macros of one profile.
pub const MAX_MACROS: usize = 16;
/// The steps of all the macros of one profile.
pub const MAX_MACRO_STEPS: usize = 128;

const PINS: usize = 48;
/// The directions' place in [`MacroStep`]'s input word.
const DPAD_SHIFT: u32 = 24;
const BUTTON_BITS: u32 = (1 << DPAD_SHIFT) - 1;
/// No macro on this pin (in [`MacroKeys`]).
const NO_MACRO: u8 = u8::MAX;

/// One step: the inputs held for `hold_ms`, then no input for `wait_ms`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct MacroStep {
    /// The buttons in bits 0–23, the directions in bits 24–27 (8 bytes a
    /// step, not 12).
    inputs: u32,
    /// At least 1 ([`MacroStep::new`]).
    hold_ms: u16,
    wait_ms: u16,
}

impl MacroStep {
    /// A step. The buttons above bit 23 are dropped (no build has them),
    /// and a `hold_ms` of 0 (a write refuses it) is 1 ms.
    pub const fn new(buttons: Buttons, dpad: Dpad, hold_ms: u16, wait_ms: u16) -> Self {
        let inputs = (buttons.0 & BUTTON_BITS) | ((dpad.0 & Dpad::ALL.0) as u32) << DPAD_SHIFT;
        let hold_ms = if hold_ms == 0 { 1 } else { hold_ms };
        Self { inputs, hold_ms, wait_ms }
    }

    pub const fn buttons(self) -> Buttons {
        Buttons(self.inputs & BUTTON_BITS)
    }

    pub const fn dpad(self) -> Dpad {
        #[allow(clippy::cast_possible_truncation, reason = "four bits")]
        Dpad((self.inputs >> DPAD_SHIFT) as u8)
    }

    pub const fn hold_ms(self) -> u16 {
        self.hold_ms
    }

    pub const fn wait_ms(self) -> u16 {
        self.wait_ms
    }

    const fn hold_us(self) -> u64 {
        self.hold_ms as u64 * 1000
    }

    const fn total_us(self) -> u64 {
        (self.hold_ms as u64 + self.wait_ms as u64) * 1000
    }
}

/// A macro's place in the step list. `len` 0: no macro at that index.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
struct Entry {
    first: u8,
    len: u8,
    repeat: bool,
    queue: bool,
}

/// The macros of the running profile, as the player plays them: about
/// 1.1 KB, so keep one in a static or in the input loop's state.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MacroSet {
    entries: [Entry; MAX_MACROS],
    steps: [MacroStep; MAX_MACRO_STEPS],
    /// The steps in use.
    used: u8,
}

impl Default for MacroSet {
    fn default() -> Self {
        Self::new()
    }
}

/// Why [`MacroSet::add`] did not add a macro.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AddError {
    /// An index of [`MAX_MACROS`] or more.
    Index,
    /// No step.
    NoSteps,
    /// More than [`MAX_MACRO_STEPS`] steps in all.
    Full,
}

impl MacroSet {
    /// No macro.
    pub const fn new() -> Self {
        Self {
            entries: [Entry { first: 0, len: 0, repeat: false, queue: false }; MAX_MACROS],
            steps: [MacroStep { inputs: 0, hold_ms: 1, wait_ms: 0 }; MAX_MACRO_STEPS],
            used: 0,
        }
    }

    /// Removes every macro.
    pub fn clear(&mut self) {
        self.entries = [Entry::default(); MAX_MACROS];
        self.used = 0;
    }

    /// Puts a macro at `index` (an index used before gets the new one;
    /// its old steps stay used until [`MacroSet::clear`]). `queue` is the
    /// `again` setting `queue`; with `repeat` it does not count. On an
    /// error nothing changes.
    pub fn add(
        &mut self,
        index: usize,
        steps: impl IntoIterator<Item = MacroStep>,
        repeat: bool,
        queue: bool,
    ) -> Result<(), AddError> {
        if index >= MAX_MACROS {
            return Err(AddError::Index);
        }
        let first = self.used;
        let mut n = usize::from(first);
        for s in steps {
            let Some(slot) = self.steps.get_mut(n) else { return Err(AddError::Full) };
            *slot = s;
            n += 1;
        }
        if n == usize::from(first) {
            return Err(AddError::NoSteps);
        }
        // At most MAX_MACRO_STEPS (128).
        #[allow(clippy::cast_possible_truncation, reason = "at most 128")]
        let used = n as u8;
        self.used = used;
        self.entries[index] = Entry { first, len: used - first, repeat, queue: queue && !repeat };
        Ok(())
    }

    /// The steps of macro `index`: empty for an index with no macro.
    pub fn steps(&self, index: usize) -> &[MacroStep] {
        let Some(e) = self.entries.get(index) else { return &[] };
        self.steps.get(usize::from(e.first)..usize::from(e.first) + usize::from(e.len)).unwrap_or(&[])
    }

    /// No index holds a macro.
    pub fn is_empty(&self) -> bool {
        self.entries.iter().all(|e| e.len == 0)
    }

    fn entry(&self, index: u8) -> Option<Entry> {
        self.entries.get(usize::from(index)).copied().filter(|e| e.len > 0)
    }

    fn step(&self, e: Entry, step: u8) -> MacroStep {
        self.steps.get(usize::from(e.first) + usize::from(step)).copied().unwrap_or_default()
    }

    /// The time of one play of `e`, in µs (at least 1 ms: a hold is).
    fn total_us(&self, e: Entry) -> u64 {
        (0..e.len).map(|s| self.step(e, s).total_us()).sum()
    }
}

/// Which pins start which macro: in the pin map (`game`) and in the
/// shift layer (`shift`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MacroKeys {
    game: u64,
    shift: u64,
    game_index: [u8; PINS],
    shift_index: [u8; PINS],
}

impl Default for MacroKeys {
    fn default() -> Self {
        Self::NONE
    }
}

impl MacroKeys {
    /// No macro key.
    pub const NONE: Self = Self { game: 0, shift: 0, game_index: [NO_MACRO; PINS], shift_index: [NO_MACRO; PINS] };

    /// `pin` starts macro `index` in the pin map (`None`: no macro).
    /// A pin of 48 or more, or an index of 16 or more, is no macro key.
    pub const fn with_game(mut self, pin: usize, index: Option<u8>) -> Self {
        if pin < PINS {
            let (bit, i) = Self::entry(pin, index);
            self.game = (self.game & !(1 << pin)) | bit;
            self.game_index[pin] = i;
        }
        self
    }

    /// `pin` starts macro `index` in the shift layer (`None`: no macro).
    pub const fn with_shift(mut self, pin: usize, index: Option<u8>) -> Self {
        if pin < PINS {
            let (bit, i) = Self::entry(pin, index);
            self.shift = (self.shift & !(1 << pin)) | bit;
            self.shift_index[pin] = i;
        }
        self
    }

    const fn entry(pin: usize, index: Option<u8>) -> (u64, u8) {
        match index {
            Some(i) if (i as usize) < MAX_MACROS => (1 << pin, i),
            Some(_) | None => (0, NO_MACRO),
        }
    }

    /// The macro of `pin` in the pin map.
    pub const fn game(&self, pin: usize) -> Option<u8> {
        if pin < PINS && self.game >> pin & 1 == 1 { Some(self.game_index[pin]) } else { None }
    }

    /// The macro of `pin` in the shift layer.
    pub const fn shift(&self, pin: usize) -> Option<u8> {
        if pin < PINS && self.shift >> pin & 1 == 1 { Some(self.shift_index[pin]) } else { None }
    }
}

/// The macro that plays.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Play {
    index: u8,
    entry: Entry,
    /// The pin that started it.
    pin: u8,
    /// The step that plays, and when it started (µs).
    step: u8,
    step_start: u64,
    /// `repeat`: the key went up; the macro ends with this step.
    released: bool,
    /// `queue`: a press waits for one more play.
    queued: bool,
    /// `queue`: this is the second play: no press is kept now.
    second: bool,
}

/// What [`MacroPlayer::update`] does with a press of a macro key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Press {
    Start(u8),
    Queue,
    Nothing,
}

/// The macro player of the pad. One per pad, in the pipeline
/// ([`crate::Pipeline::macros`]).
#[derive(Clone, Debug)]
pub struct MacroPlayer {
    set: MacroSet,
    keys: MacroKeys,
    enabled: bool,
    /// The macro keys held at the last pass.
    held: u64,
    play: Option<Play>,
}

impl Default for MacroPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl MacroPlayer {
    /// No macros, no macro keys, on.
    pub const fn new() -> Self {
        Self { set: MacroSet::new(), keys: MacroKeys::NONE, enabled: true, held: 0, play: None }
    }

    /// The macros of a new running profile: the macro stops.
    pub fn load(&mut self, set: &MacroSet) {
        self.stop();
        self.set.clone_from(set);
    }

    /// The macros in use.
    pub const fn set(&self) -> &MacroSet {
        &self.set
    }

    /// The macro keys of a new running profile. A change stops the macro.
    pub fn set_keys(&mut self, keys: MacroKeys) {
        if keys != self.keys {
            self.stop();
            self.keys = keys;
        }
    }

    pub const fn keys(&self) -> &MacroKeys {
        &self.keys
    }

    /// Off: the macro stops and a macro key does nothing until it is on
    /// again. One call turns all macros off (the relay; M9's tournament
    /// rule).
    pub fn set_enabled(&mut self, on: bool) {
        if !on {
            self.stop();
        }
        self.enabled = on;
    }

    pub const fn enabled(&self) -> bool {
        self.enabled
    }

    /// Stops the macro and drops a kept press. A key that is held now
    /// starts nothing until it goes down again.
    pub fn stop(&mut self) {
        self.play = None;
    }

    /// The index of the macro that plays.
    pub fn playing(&self) -> Option<u8> {
        self.play.map(|p| p.index)
    }

    /// One pass at `now_us`: `game` and `shifted` are the pins that take
    /// the pin map and the shift layer (no latched pin). Returns the
    /// inputs of the macro for this pass.
    #[inline]
    pub fn update(&mut self, game: u64, shifted: u64, now_us: u64) -> (Buttons, Dpad) {
        let keys = (game & self.keys.game) | (shifted & self.keys.shift);
        if keys | self.held == 0 && self.play.is_none() {
            return (Buttons::NONE, Dpad::NONE);
        }
        self.update_slow(keys, game | shifted, shifted, now_us)
    }

    fn update_slow(&mut self, keys: u64, down_pins: u64, shifted: u64, now_us: u64) -> (Buttons, Dpad) {
        let pressed = keys & !self.held;
        self.held = keys;
        // The time first: the steps that ended since the last pass.
        if let Some(mut p) = self.play {
            self.play = self.advance(&mut p, now_us).then_some(p);
        }
        // Then the key: up ends a repeat at this step's end.
        if let Some(p) = self.play.as_mut()
            && p.entry.repeat
            && down_pins >> p.pin & 1 == 0
        {
            p.released = true;
        }
        let mut bits = pressed;
        while bits != 0 {
            let pin = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            let index = if shifted >> pin & 1 == 1 { self.keys.shift(pin) } else { self.keys.game(pin) };
            let Some(index) = index else { continue };
            match self.press(index) {
                Press::Start(index) => {
                    let Some(entry) = self.set.entry(index) else { continue };
                    // Below 48: a u8.
                    #[allow(clippy::cast_possible_truncation, reason = "a pin below 48")]
                    let pin = pin as u8;
                    self.play = Some(Play {
                        index,
                        entry,
                        pin,
                        step: 0,
                        step_start: now_us,
                        released: false,
                        queued: false,
                        second: false,
                    });
                }
                Press::Queue => {
                    if let Some(p) = self.play.as_mut() {
                        p.queued = true;
                    }
                }
                Press::Nothing => {}
            }
        }
        let Some(p) = self.play else { return (Buttons::NONE, Dpad::NONE) };
        let s = self.set.step(p.entry, p.step);
        if now_us.wrapping_sub(p.step_start) < s.hold_us() {
            (s.buttons(), s.dpad())
        } else {
            (Buttons::NONE, Dpad::NONE)
        }
    }

    /// What a press of a key with macro `index` does now.
    fn press(&self, index: u8) -> Press {
        let Some(p) = self.play else {
            return if self.enabled && self.set.entry(index).is_some() { Press::Start(index) } else { Press::Nothing };
        };
        let keep = p.index == index && p.entry.queue && !p.queued && !p.second;
        if keep { Press::Queue } else { Press::Nothing }
    }

    /// Moves `p` to the step that `now_us` is in; `false`: the macro
    /// ended.
    fn advance(&self, p: &mut Play, now_us: u64) -> bool {
        loop {
            let end = p.step_start + self.set.step(p.entry, p.step).total_us();
            if now_us < end {
                return true;
            }
            p.step_start = end;
            if p.released {
                return false;
            }
            p.step += 1;
            if p.step < p.entry.len {
                continue;
            }
            p.step = 0;
            if p.entry.repeat {
                // A full play or more behind: skip the whole plays.
                let total = self.set.total_us(p.entry);
                let behind = now_us - end;
                if behind >= total {
                    p.step_start += behind / total * total;
                }
            } else if p.queued {
                p.queued = false;
                p.second = true;
            } else {
                return false;
            }
        }
    }
}

#[cfg(test)]
mod tests;
