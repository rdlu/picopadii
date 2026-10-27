//! The Fn key and the gate of its layers (configuration §7.4).
//!
//! [`SystemKeys`] sits between the debounce and `map`. Each pass it
//! splits the debounced sample into what reaches the pin map, what takes
//! the profile's shift layer, and what the layers get:
//!
//! | Gesture on the Fn key | Result |
//! |---|---|
//! | held for [`FnSetup::hold_us`] with no other key held at any pass | the menu opens ([`Opened::LongHold`]) |
//! | held, then Home pressed (the same pass counts) | the menu opens at once ([`Opened::FnHome`]) |
//! | held, then Start pressed | the quick settings layer opens at once ([`Opened::FnStart`]) |
//! | held, then Select (Back) pressed | the user layer opens at once ([`Opened::FnSelect`]) |
//! | held, then Capture pressed | the profiles layer opens at once ([`Opened::FnCapture`]) |
//! | held, and other keys pressed before the hold time | each of those keys gives its **Fn + key** action until it is released (the shift layer; the firmware makes most of them turbo toggles) |
//! | down and up within [`FnSetup::tap_us`] (about 300 ms), no other key held | a **tap**: [`KeyPass::tapped`], and [`FnSetup::tap`] for [`TAP_PULSE_US`] |
//! | down and up later, before the hold time, no other key held | nothing |
//!
//! The four entry keys open only one at a time: an entry key that goes
//! down while another entry key is held, or two in the same pass, opens
//! nothing (S1 + S2 + A1 is the BOOTSEL hotkey, Fn held or not); they are
//! Fn + key presses then.
//!
//! A model with no Fn key opens the menu with a **combo**
//! ([`FnSetup::combo`]): exactly those keys, and no other, held for
//! [`FnSetup::combo_us`] (the COSMOX: S1 + S2 for 1 s; with A1 also held
//! it is the BOOTSEL hotkey, not the combo).
//!
//! - The Fn key never reaches the pin map.
//! - A key pressed before the Fn key keeps its normal action, and makes
//!   the Fn hold "not alone" (no tap, no long hold).
//! - "The layer" below is any of them (the menu, the quick settings,
//!   the user layer, the profiles): core 1 tells them apart from [`Opened`].
//! - The key that opened the layer is held at the open: it counts as
//!   pressed in the layer only after a release.
//! - While the layer is open, the pass is **neutral** (the host gets no
//!   buttons, sticks centred), and each key pressed is reported once in
//!   [`KeyPass::presses`] for the layer's service. Keys held when the
//!   layer closes stay blocked until they are released, so nothing leaks
//!   to the host.
//!
//! Cost: with no key held and nothing pending, a few compares; with keys
//! held, a few bit operations on the sample. No loops.

use crate::{Action, PinSample};

/// How long a tap action is held, in µs: 50 ms, three frames of a 60 Hz
/// game, so the game sees it.
pub const TAP_PULSE_US: u64 = 50_000;

/// A tap is the Fn key down and up within this, in µs (round 12: the zen
/// mode's tap, owner 2026-10-26: "about 300 ms").
pub const TAP_MAX_US: u64 = 300_000;

/// The Fn key's setup: the pins (masks of the pin sample) and the times.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FnSetup {
    /// The Fn key's pin; 0: the model has no Fn key.
    pub fn_pin: u64,
    /// Start (S2): Fn + Start opens the quick settings at once.
    pub start_pin: u64,
    /// Home (A1): Fn + Home opens the menu at once.
    pub home_pin: u64,
    /// Select (S1, Back): Fn + Select opens the user layer at once.
    pub select_pin: u64,
    /// Capture (A2): Fn + Capture opens the profiles layer at once.
    pub capture_pin: u64,
    /// The long-hold time.
    pub hold_us: u64,
    /// A release alone within this is a tap ([`TAP_MAX_US`]).
    pub tap_us: u64,
    /// The fallback combo: these pins exactly; 0: none.
    pub combo: u64,
    pub combo_us: u64,
    /// The profile's tap action, pulsed for [`TAP_PULSE_US`] after a tap
    /// (`Action::None`: no pulse; the factory tap is the zen cycle, which
    /// the firmware runs on [`KeyPass::tapped`]).
    pub tap: Action,
}

impl FnSetup {
    /// No Fn key and no combo: every key passes (learn mode).
    pub const NONE: Self = Self {
        fn_pin: 0,
        start_pin: 0,
        home_pin: 0,
        select_pin: 0,
        capture_pin: 0,
        hold_us: 0,
        tap_us: 0,
        combo: 0,
        combo_us: 0,
        tap: Action::None,
    };

    /// The entry keys' pins.
    const fn entries(&self) -> u64 {
        self.start_pin | self.home_pin | self.select_pin | self.capture_pin
    }
}

/// How the layer opened: which one core 1 shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Opened {
    /// Fn held alone: the menu.
    LongHold,
    /// Fn + Home: the menu.
    FnHome,
    /// Fn + Start: the quick settings.
    FnStart,
    /// Fn + Select: the user layer.
    FnSelect,
    /// Fn + Capture: the profiles layer.
    FnCapture,
    /// The fallback combo (no Fn key): the menu.
    Combo,
}

/// One pass of [`SystemKeys`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct KeyPass {
    /// The pins that take the pin map.
    pub game: PinSample,
    /// The pins that take the shift layer.
    pub shifted: PinSample,
    /// The tap action while its pulse lasts.
    pub tap: Action,
    /// The layer is open: the frame is neutral.
    pub neutral: bool,
    /// The layer opened in this pass.
    pub opened: Option<Opened>,
    /// Keys pressed in this pass while the layer is open.
    pub presses: PinSample,
    /// A tap of the Fn key ended in this pass.
    pub tapped: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct FnDown {
    since: u64,
    /// No other key held at any pass of this hold.
    alone: bool,
}

/// The Fn key's tap-hold engine and the layer's gate. One per pad,
/// owned by the input loop.
#[derive(Clone, Debug)]
pub struct SystemKeys {
    pub setup: FnSetup,
    /// The sample of the last pass.
    prev: u64,
    fn_down: Option<FnDown>,
    /// Keys pressed while the Fn key was held: shift actions until
    /// released.
    shifted: u64,
    combo_since: Option<u64>,
    /// False after the combo opened the layer, until the combo is let go.
    combo_armed: bool,
    open: bool,
    /// Keys held while the layer was open: they wait for release.
    blocked: u64,
    tap_until: Option<u64>,
}

impl SystemKeys {
    pub const fn new(setup: FnSetup) -> Self {
        Self {
            setup,
            prev: 0,
            fn_down: None,
            shifted: 0,
            combo_since: None,
            combo_armed: true,
            open: false,
            blocked: 0,
            tap_until: None,
        }
    }

    pub const fn is_open(&self) -> bool {
        self.open
    }

    /// Keys held at boot after a restart from a layer (a new
    /// input mode): they wait for release, as keys held at a close do,
    /// and none of them counts as pressed (the Fn key neither).
    pub fn hold_back(&mut self, held: PinSample) {
        self.blocked |= held.0;
        self.prev |= held.0;
    }

    /// One pass: `sample` is the debounced sample read at `now_us`.
    /// `close` closes an open layer (the layer's service asked); it is
    /// ignored when the layer is closed.
    pub fn update(&mut self, sample: PinSample, now_us: u64, close: bool) -> KeyPass {
        let s = sample.0;
        let pressed = s & !self.prev;
        self.prev = s;
        if self.open {
            if !close {
                self.blocked |= s;
                return KeyPass { neutral: true, presses: PinSample(pressed), ..KeyPass::default() };
            }
            // Closed: what is held now stays blocked until released.
            self.open = false;
            self.blocked |= s;
        }
        self.blocked &= s;
        self.shifted &= s;
        let mut out = KeyPass::default();
        let setup = self.setup;

        let fn_pin = setup.fn_pin;
        if fn_pin != 0 {
            if pressed & fn_pin != 0 {
                self.fn_down = Some(FnDown { since: now_us, alone: true });
            }
            if let Some(d) = &mut self.fn_down {
                if s & fn_pin != 0 {
                    if s & !fn_pin != 0 {
                        d.alone = false;
                    }
                    let entry = pressed & setup.entries();
                    if entry != 0 && s & setup.entries() == entry && entry.is_power_of_two() {
                        let how = if entry == setup.start_pin {
                            Opened::FnStart
                        } else if entry == setup.home_pin {
                            Opened::FnHome
                        } else if entry == setup.select_pin {
                            Opened::FnSelect
                        } else {
                            Opened::FnCapture
                        };
                        return self.open_now(s, how);
                    }
                    if d.alone && now_us.saturating_sub(d.since) >= setup.hold_us {
                        return self.open_now(s, Opened::LongHold);
                    }
                    self.shifted |= pressed & !fn_pin;
                } else {
                    // Released before the hold time (the long hold opens
                    // the layer and ends the hold); a tap if quick.
                    if d.alone && now_us.saturating_sub(d.since) < setup.tap_us {
                        out.tapped = true;
                        if setup.tap != Action::None {
                            self.tap_until = Some(now_us + TAP_PULSE_US);
                        }
                    }
                    self.fn_down = None;
                }
            }
        }

        if setup.combo != 0 {
            if s == setup.combo {
                if self.combo_armed {
                    let since = *self.combo_since.get_or_insert(now_us);
                    if now_us.saturating_sub(since) >= setup.combo_us {
                        return self.open_now(s, Opened::Combo);
                    }
                }
            } else {
                self.combo_since = None;
                self.combo_armed = true;
            }
        }

        if let Some(until) = self.tap_until {
            if now_us < until {
                out.tap = setup.tap;
            } else {
                self.tap_until = None;
            }
        }
        out.game = PinSample(s & !fn_pin & !self.blocked & !self.shifted);
        out.shifted = PinSample(self.shifted & !self.blocked);
        out
    }

    fn open_now(&mut self, s: u64, how: Opened) -> KeyPass {
        self.open = true;
        self.blocked = s;
        self.fn_down = None;
        self.shifted = 0;
        self.combo_since = None;
        self.combo_armed = false;
        self.tap_until = None;
        KeyPass { neutral: true, opened: Some(how), ..KeyPass::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::Lcg;
    use crate::{Buttons, Dpad};

    const FN: u64 = 1 << 14;
    const START: u64 = 1 << 17;
    const BACK: u64 = 1 << 16;
    const GUIDE: u64 = 1 << 20;
    const CAPTURE: u64 = 1 << 21;
    const A: u64 = 1 << 6;
    const B: u64 = 1 << 7;
    const HOLD: u64 = 5_000_000;
    const MS: u64 = 1000;

    fn fn_setup(tap: Action) -> FnSetup {
        FnSetup {
            fn_pin: FN,
            start_pin: START,
            home_pin: GUIDE,
            select_pin: BACK,
            capture_pin: CAPTURE,
            hold_us: HOLD,
            tap_us: TAP_MAX_US,
            combo: 0,
            combo_us: 0,
            tap,
        }
    }

    fn combo_setup() -> FnSetup {
        FnSetup {
            fn_pin: 0,
            start_pin: START,
            home_pin: GUIDE,
            select_pin: BACK,
            capture_pin: CAPTURE,
            hold_us: HOLD,
            tap_us: TAP_MAX_US,
            combo: BACK | START,
            combo_us: 1_000_000,
            tap: Action::None,
        }
    }

    fn run(k: &mut SystemKeys, s: u64, t: u64) -> KeyPass {
        k.update(PinSample(s), t, false)
    }

    #[test]
    fn with_no_fn_key_every_key_passes() {
        let mut k = SystemKeys::new(FnSetup::NONE);
        for (s, t) in [(0, 0), (A | FN, 1), (A | FN | START, 2), (A | FN | START, 10 * HOLD), (0, 10 * HOLD + 1)] {
            let p = run(&mut k, s, t);
            assert_eq!(p, KeyPass { game: PinSample(s), ..KeyPass::default() });
        }
    }

    #[test]
    fn keys_held_back_wait_for_release() {
        let mut k = SystemKeys::new(fn_setup(Action::None));
        k.hold_back(PinSample(A | FN));
        // Held through the hold time: no long hold, no game key.
        assert_eq!(run(&mut k, A | FN, 0), KeyPass::default());
        assert_eq!(run(&mut k, A | FN, 2 * HOLD), KeyPass::default());
        // Fn released: no tap; A still waits.
        assert_eq!(run(&mut k, A, 2 * HOLD + MS), KeyPass::default());
        assert_eq!(run(&mut k, A | B, 2 * HOLD + 2 * MS).game, PinSample(B));
        assert_eq!(run(&mut k, 0, 2 * HOLD + 3 * MS), KeyPass::default());
        assert_eq!(run(&mut k, A, 2 * HOLD + 4 * MS).game, PinSample(A));
    }

    #[test]
    fn the_fn_key_never_reaches_the_map() {
        let mut k = SystemKeys::new(fn_setup(Action::None));
        assert_eq!(run(&mut k, FN, 0).game, PinSample(0));
        assert_eq!(run(&mut k, FN | A, MS).game, PinSample(0));
        assert_eq!(run(&mut k, FN | A, 2 * MS).shifted, PinSample(A));
        assert_eq!(run(&mut k, A, 3 * MS).game, PinSample(0));
        assert_eq!(run(&mut k, A | B, 4 * MS).game, PinSample(B));
    }

    #[test]
    fn a_tap_alone_gives_the_tap_action_for_a_pulse() {
        let tap = Action::Button(Buttons::NORTH);
        let mut k = SystemKeys::new(fn_setup(tap));
        assert_eq!(run(&mut k, FN, 0).tap, Action::None);
        assert_eq!(run(&mut k, FN, 100 * MS).tap, Action::None);
        let p = run(&mut k, 0, 200 * MS);
        assert!(p.tapped);
        assert_eq!(p.tap, tap);
        assert_eq!(run(&mut k, 0, 200 * MS + TAP_PULSE_US - 1).tap, tap);
        let p = run(&mut k, 0, 200 * MS + TAP_PULSE_US);
        assert_eq!((p.tap, p.tapped), (Action::None, false));
        // A key during the pulse is a game key.
        let mut k = SystemKeys::new(fn_setup(tap));
        run(&mut k, FN, 0);
        run(&mut k, 0, MS);
        assert_eq!(run(&mut k, A, 2 * MS), KeyPass { game: PinSample(A), tap, ..KeyPass::default() });
    }

    #[test]
    fn turbo_or_no_tap_action_does_nothing_visible() {
        let mut k = SystemKeys::new(fn_setup(Action::None));
        run(&mut k, FN, 0);
        let p = run(&mut k, 0, MS);
        assert!(p.tapped);
        assert_eq!(p, KeyPass { tapped: true, ..KeyPass::default() });
    }

    #[test]
    fn a_tap_is_quick() {
        // Released one µs before the tap time: a tap; at it: nothing.
        let mut k = SystemKeys::new(fn_setup(Action::None));
        run(&mut k, FN, 7);
        assert!(run(&mut k, 0, 7 + TAP_MAX_US - 1).tapped);
        let mut k = SystemKeys::new(fn_setup(Action::Button(Buttons::NORTH)));
        run(&mut k, FN, 7);
        let p = run(&mut k, 0, 7 + TAP_MAX_US);
        assert_eq!((p.tapped, p.tap), (false, Action::None));
        assert_eq!(run(&mut k, 0, 8 + TAP_MAX_US).tap, Action::None);
    }

    #[test]
    fn the_hold_time_edges() {
        // Released one µs before the hold time: no tap, no layer.
        let mut k = SystemKeys::new(fn_setup(Action::None));
        run(&mut k, FN, 7);
        assert_eq!(run(&mut k, FN, 7 + HOLD - 1).opened, None);
        let p = run(&mut k, 0, 7 + HOLD - 1);
        assert!(!p.tapped && p.opened.is_none());
        // Held at the hold time: the layer, once; the release is no tap.
        let mut k = SystemKeys::new(fn_setup(Action::None));
        run(&mut k, FN, 7);
        let p = run(&mut k, FN, 7 + HOLD);
        assert_eq!(p.opened, Some(Opened::LongHold));
        assert!(p.neutral && k.is_open());
        let p = run(&mut k, FN, 7 + 2 * HOLD);
        assert_eq!((p.opened, p.neutral), (None, true));
        let p = run(&mut k, 0, 7 + 3 * HOLD);
        assert!(!p.tapped && p.neutral);
    }

    #[test]
    fn a_long_hold_counts_only_alone() {
        // Another key during the hold: no layer, no tap, however long.
        let mut k = SystemKeys::new(fn_setup(Action::None));
        run(&mut k, FN, 0);
        run(&mut k, FN | A, MS);
        run(&mut k, FN, 2 * MS);
        assert_eq!(run(&mut k, FN, 10 * HOLD).opened, None);
        assert!(!run(&mut k, 0, 10 * HOLD + 1).tapped);
        // A key held before Fn: not alone either, and it stays a game key.
        let mut k = SystemKeys::new(fn_setup(Action::None));
        assert_eq!(run(&mut k, A, 0).game, PinSample(A));
        let p = run(&mut k, A | FN, MS);
        assert_eq!((p.game, p.shifted), (PinSample(A), PinSample(0)));
        assert_eq!(run(&mut k, A | FN, 10 * HOLD).opened, None);
        let p = run(&mut k, A, 10 * HOLD + 1);
        assert_eq!((p.game, p.tapped), (PinSample(A), false));
    }

    #[test]
    fn keys_pressed_while_fn_is_held_take_the_shift_layer() {
        let mut k = SystemKeys::new(fn_setup(Action::None));
        run(&mut k, FN, 0);
        let p = run(&mut k, FN | A, MS);
        assert_eq!((p.game, p.shifted), (PinSample(0), PinSample(A)));
        // Fn let go first: A stays shifted until it is released.
        let p = run(&mut k, A, 2 * MS);
        assert_eq!((p.game, p.shifted, p.tapped), (PinSample(0), PinSample(A), false));
        let p = run(&mut k, A | B, 3 * MS);
        assert_eq!((p.game, p.shifted), (PinSample(B), PinSample(A)));
        let p = run(&mut k, B, 4 * MS);
        assert_eq!((p.game, p.shifted), (PinSample(B), PinSample(0)));
        // Released and pressed again with no Fn: a game key.
        run(&mut k, 0, 5 * MS);
        assert_eq!(run(&mut k, A, 6 * MS).game, PinSample(A));
    }

    #[test]
    fn a_key_in_the_same_pass_as_fn_is_shifted() {
        let mut k = SystemKeys::new(fn_setup(Action::None));
        let p = run(&mut k, FN | A, 0);
        assert_eq!((p.game, p.shifted), (PinSample(0), PinSample(A)));
        assert!(!run(&mut k, 0, MS).tapped);
    }

    #[test]
    fn fn_then_start_opens_at_once() {
        for gap in [0, 1, HOLD - 1] {
            let mut k = SystemKeys::new(fn_setup(Action::None));
            run(&mut k, FN, 0);
            let p = run(&mut k, FN | START, gap.max(1));
            assert_eq!(p.opened, Some(Opened::FnStart), "{gap}");
            assert_eq!(p.game, PinSample(0));
        }
        // In one pass.
        let mut k = SystemKeys::new(fn_setup(Action::None));
        assert_eq!(run(&mut k, FN | START, 0).opened, Some(Opened::FnStart));
        // After shift keys too: Start is not a shift key.
        let mut k = SystemKeys::new(fn_setup(Action::None));
        run(&mut k, FN | A, 0);
        assert_eq!(run(&mut k, FN | A | START, MS).opened, Some(Opened::FnStart));
        // Start held first, then Fn: a game Start, no layer.
        let mut k = SystemKeys::new(fn_setup(Action::None));
        assert_eq!(run(&mut k, START, 0).game, PinSample(START));
        let p = run(&mut k, START | FN, MS);
        assert_eq!((p.opened, p.game), (None, PinSample(START)));
    }

    #[test]
    fn each_entry_key_opens_its_layer() {
        for (key, how) in
            [(START, Opened::FnStart), (GUIDE, Opened::FnHome), (BACK, Opened::FnSelect), (CAPTURE, Opened::FnCapture)]
        {
            let mut k = SystemKeys::new(fn_setup(Action::None));
            run(&mut k, FN, 0);
            assert_eq!(run(&mut k, FN | key, MS).opened, Some(how));
            // The key that opened it is no press in the layer until it is
            // released and pressed again; Fn neither.
            assert_eq!(run(&mut k, FN | key, 2 * MS).presses, PinSample(0));
            assert_eq!(run(&mut k, key, 3 * MS).presses, PinSample(0));
            assert_eq!(run(&mut k, 0, 4 * MS).presses, PinSample(0));
            assert_eq!(run(&mut k, key, 5 * MS).presses, PinSample(key));
            // In one pass with Fn.
            let mut k = SystemKeys::new(fn_setup(Action::None));
            assert_eq!(run(&mut k, FN | key, 0).opened, Some(how));
        }
    }

    /// Fn + S1 + S2 + A1 (the BOOTSEL hotkey with Fn): together, nothing
    /// opens; one after the other, the first one opens its layer and the
    /// others are presses in it (core 1 drops them: `in_hotkey`).
    #[test]
    fn two_entry_keys_open_nothing() {
        let hotkey = BACK | START | GUIDE;
        let mut k = SystemKeys::new(fn_setup(Action::None));
        run(&mut k, FN, 0);
        let p = run(&mut k, FN | hotkey, MS);
        assert_eq!((p.opened, p.shifted), (None, PinSample(hotkey)));
        assert_eq!(run(&mut k, FN | hotkey, 10 * HOLD).opened, None);
        // Two in one pass, then a third: still nothing.
        let mut k = SystemKeys::new(fn_setup(Action::None));
        run(&mut k, FN, 0);
        assert_eq!(run(&mut k, FN | BACK | START, MS).opened, None);
        assert_eq!(run(&mut k, FN | hotkey, 2 * MS).opened, None);
        // One after the other: Select opens the user layer; Start and Home are
        // presses in it.
        let mut k = SystemKeys::new(fn_setup(Action::None));
        run(&mut k, FN, 0);
        assert_eq!(run(&mut k, FN | BACK, MS).opened, Some(Opened::FnSelect));
        assert_eq!(run(&mut k, FN | BACK | START, 2 * MS).presses, PinSample(START));
        assert_eq!(run(&mut k, FN | hotkey, 3 * MS).presses, PinSample(GUIDE));
    }

    #[test]
    fn the_layer_is_neutral_and_reports_presses() {
        let mut k = SystemKeys::new(fn_setup(Action::None));
        run(&mut k, FN, 0);
        run(&mut k, FN | START, MS);
        // Held at the open: no press. New presses: once each.
        assert_eq!(run(&mut k, FN | START, 2 * MS), KeyPass { neutral: true, ..KeyPass::default() });
        assert_eq!(run(&mut k, START, 3 * MS).presses, PinSample(0));
        assert_eq!(run(&mut k, START | A, 4 * MS).presses, PinSample(A));
        assert_eq!(run(&mut k, START | A, 5 * MS).presses, PinSample(0));
        assert_eq!(run(&mut k, A, 6 * MS).presses, PinSample(0));
        assert_eq!(run(&mut k, A | START, 7 * MS).presses, PinSample(START));
        // Closed with A and Start held: they wait for release.
        let p = k.update(PinSample(A | START), 8 * MS, true);
        assert!(!p.neutral && !k.is_open());
        assert_eq!((p.game, p.shifted), (PinSample(0), PinSample(0)));
        assert_eq!(run(&mut k, A | START | B, 9 * MS).game, PinSample(B));
        assert_eq!(run(&mut k, START | B, 10 * MS).game, PinSample(B));
        assert_eq!(run(&mut k, A | START | B, 11 * MS).game, PinSample(A | B));
        assert_eq!(run(&mut k, A | B, 12 * MS).game, PinSample(A | B));
        assert_eq!(run(&mut k, A | B | START, 13 * MS).game, PinSample(A | B | START));
    }

    #[test]
    fn fn_held_across_the_close_is_no_tap_and_no_new_hold() {
        let mut k = SystemKeys::new(fn_setup(Action::Button(Buttons::NORTH)));
        run(&mut k, FN, 0);
        run(&mut k, FN, HOLD);
        assert!(k.is_open());
        k.update(PinSample(FN), HOLD + MS, true);
        assert_eq!(run(&mut k, FN, 3 * HOLD).opened, None);
        let p = run(&mut k, 0, 3 * HOLD + 1);
        assert_eq!((p.tapped, p.tap), (false, Action::None));
        // A fresh press works again.
        run(&mut k, FN, 4 * HOLD);
        assert!(run(&mut k, 0, 4 * HOLD + MS).tapped);
    }

    #[test]
    fn close_is_ignored_when_closed() {
        let mut k = SystemKeys::new(fn_setup(Action::None));
        assert_eq!(k.update(PinSample(A), 0, true).game, PinSample(A));
    }

    #[test]
    fn the_combo_opens_after_its_time_with_no_other_key() {
        let mut k = SystemKeys::new(combo_setup());
        assert_eq!(run(&mut k, BACK | START, 0).game, PinSample(BACK | START));
        assert_eq!(run(&mut k, BACK | START, 999_999).opened, None);
        let p = run(&mut k, BACK | START, 1_000_000);
        assert_eq!(p.opened, Some(Opened::Combo));
        // Closed with both held: no new open until they are let go.
        k.update(PinSample(BACK | START), 1_100_000, true);
        assert_eq!(run(&mut k, BACK | START, 5_000_000).opened, None);
        run(&mut k, BACK, 5_000_001);
        run(&mut k, BACK | START, 5_000_002);
        assert_eq!(run(&mut k, BACK | START, 6_000_002).opened, Some(Opened::Combo));
    }

    #[test]
    fn the_combo_with_another_key_never_opens() {
        // S1 + S2 + A1 is the BOOTSEL hotkey: no layer.
        let mut k = SystemKeys::new(combo_setup());
        for t in 0..20 {
            assert_eq!(run(&mut k, BACK | START | GUIDE, t * 500_000).opened, None);
        }
        // Another key during the hold restarts its time.
        let mut k = SystemKeys::new(combo_setup());
        run(&mut k, BACK | START, 0);
        run(&mut k, BACK | START | A, 600_000);
        assert_eq!(run(&mut k, BACK | START, 700_000).opened, None);
        assert_eq!(run(&mut k, BACK | START, 1_699_999).opened, None);
        assert_eq!(run(&mut k, BACK | START, 1_700_000).opened, Some(Opened::Combo));
    }

    /// Random keys and times: the Fn key never reaches the map, the game
    /// and shifted pins are held pins and apart, and an open layer is
    /// neutral.
    #[test]
    fn random_passes_keep_the_rules() {
        let mut rng = Lcg(11);
        let keys = [FN, START, BACK, A, B];
        let mut k = SystemKeys::new(fn_setup(Action::Dpad(Dpad::UP)));
        let mut held = 0u64;
        let mut t = 0;
        let mut opens = 0;
        for step in 0..200_000 {
            if rng.next().is_multiple_of(3) {
                held ^= keys[rng.next() as usize % keys.len()];
            }
            t += rng.range(50, 400_000);
            let close = k.is_open() && rng.next().is_multiple_of(20);
            let p = k.update(PinSample(held), t, close);
            assert_eq!(p.game.0 & FN, 0, "step {step}");
            assert_eq!(p.game.0 & !held, 0, "step {step}");
            assert_eq!(p.shifted.0 & !held, 0, "step {step}");
            assert_eq!(p.game.0 & p.shifted.0, 0, "step {step}");
            if p.neutral {
                assert_eq!((p.game, p.shifted, p.tap), (PinSample(0), PinSample(0), Action::None), "step {step}");
            }
            opens += u32::from(p.opened.is_some());
        }
        assert!(opens > 10, "{opens}");
    }
}
