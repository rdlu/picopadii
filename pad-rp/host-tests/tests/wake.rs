//! Remote wakeup (`wake.rs`, decision 2026-11-03): when the input loop
//! asks the USB task to wake a suspended host. The resume signal itself
//! (SIE_CTRL.RESUME in the patched embassy-rp) needs the hardware: the
//! sleep and wake round checks it.

use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::wake::{self, Ask, Bus, StickyHome, Wake};
use padii_core::Buttons;

const AWAKE: Bus = Bus { suspended: false, enabled: true };
const ASLEEP: Bus = Bus { suspended: true, enabled: true };
const ASLEEP_NOT_ENABLED: Bus = Bus { suspended: true, enabled: false };

/// The passes with `home` down or up on `bus`; the passes that ask.
fn run(w: &mut Wake, passes: &[(Bus, bool)]) -> Vec<usize> {
    passes.iter().enumerate().filter(|(_, (bus, home))| w.pass(*bus, *home) == Ask::Wake).map(|(i, _)| i).collect()
}

/// Home in a suspend with no wake possible: "Wake off" at each press;
/// never while the bus runs.
#[test]
fn home_with_no_wake_possible_is_off() {
    let mut w = Wake::new(true);
    let asks: Vec<Ask> = [(ASLEEP_NOT_ENABLED, true), (ASLEEP_NOT_ENABLED, false), (ASLEEP_NOT_ENABLED, true)]
        .iter()
        .map(|(b, h)| w.pass(*b, *h))
        .collect();
    assert_eq!(asks, [Ask::Off, Ask::Nothing, Ask::Off]);
    let mut w = Wake::new(false);
    assert_eq!(w.pass(ASLEEP, true), Ask::Off);
    assert_eq!(w.pass(AWAKE, false), Ask::Nothing);
    assert_eq!(w.pass(AWAKE, true), Ask::Nothing);
}

#[test]
fn a_home_press_wakes_a_suspended_host_that_enabled_it() {
    let mut w = Wake::new(true);
    assert_eq!(run(&mut w, &[(ASLEEP, false), (ASLEEP, true), (ASLEEP, true), (ASLEEP, false)]), [1]);
}

#[test]
fn no_wake_when_the_host_did_not_enable_it() {
    let mut w = Wake::new(true);
    assert!(run(&mut w, &[(ASLEEP_NOT_ENABLED, false), (ASLEEP_NOT_ENABLED, true)]).is_empty());
}

#[test]
fn no_wake_when_the_identity_does_not_declare_it() {
    let mut w = Wake::new(false);
    assert!(run(&mut w, &[(ASLEEP, false), (ASLEEP, true)]).is_empty());
}

#[test]
fn no_wake_while_the_bus_runs() {
    let mut w = Wake::new(true);
    assert!(run(&mut w, &[(AWAKE, false), (AWAKE, true), (AWAKE, false)]).is_empty());
}

#[test]
fn home_held_into_the_suspend_is_no_press() {
    let mut w = Wake::new(true);
    // Held from before the suspend: no edge. Release and press: a wake.
    assert_eq!(run(&mut w, &[(AWAKE, true), (ASLEEP, true), (ASLEEP, false), (ASLEEP, true)]), [3]);
}

#[test]
fn one_wake_for_each_suspend() {
    let mut w = Wake::new(true);
    let passes = [
        (ASLEEP, true),
        (ASLEEP, false),
        // A second press before the bus resumes: no second wake.
        (ASLEEP, true),
        (ASLEEP, false),
        // The bus resumes, then the host suspends it again.
        (AWAKE, false),
        (ASLEEP, false),
        (ASLEEP, true),
    ];
    assert_eq!(run(&mut w, &passes), [0, 6]);
}

#[test]
fn only_the_enable_after_the_press_counts() {
    let mut w = Wake::new(true);
    // The press came while remote wakeup was off; the enable alone
    // asks for nothing.
    assert!(run(&mut w, &[(ASLEEP_NOT_ENABLED, true), (ASLEEP, true)]).is_empty());
}

#[test]
fn the_bus_state_follows_the_handler_calls() {
    wake::bus_reset();
    assert_eq!(wake::bus(), Bus::default());
    wake::set_enabled(true);
    wake::set_suspended(true);
    assert_eq!(wake::bus(), ASLEEP);
    wake::set_suspended(false);
    assert_eq!(wake::bus(), AWAKE);
    wake::bus_reset();
    assert_eq!(wake::bus(), Bus::default());
}

/// The input loop's report path (`main.rs`), with one report in flight:
/// a pass sees a take first, then the sticky Home, then arms the state
/// when it changed. Only the buttons, as the reports carry them.
struct Loop {
    home: StickyHome,
    /// The report armed and not yet taken.
    in_flight: Option<Buttons>,
    /// What the report armed last was made from.
    sent: Option<Buttons>,
    /// Use the sticky Home (false: the loop before 2026-11-04).
    sticky: bool,
    /// The reports that the host took, in order.
    taken: Vec<Buttons>,
}

impl Loop {
    fn new(sticky: bool) -> Self {
        Self { home: StickyHome::new(), in_flight: None, sent: None, sticky, taken: Vec::new() }
    }

    /// A loop that sent `old` before the sleep: the host has not taken it.
    fn asleep_with(old: Buttons) -> Self {
        Self { in_flight: Some(old), sent: Some(old), ..Self::new(true) }
    }

    /// One pass with the frame `buttons` (`neutral`: the layer is open);
    /// `read`: the host took the report in flight before this pass.
    fn pass(&mut self, buttons: Buttons, neutral: bool, read: bool) {
        self.pass_with(buttons, neutral, read, true);
    }

    /// As [`pass`](Self::pass); `state`: a report armed now carries the
    /// state (the Switch Pro's `81` reply does not).
    fn pass_with(&mut self, mut buttons: Buttons, neutral: bool, read: bool, state: bool) {
        self.home.pass(buttons.contains(Buttons::MODE), neutral);
        if read && let Some(r) = self.in_flight.take() {
            self.taken.push(r);
            self.home.taken();
        }
        if self.sticky && self.home.holds() {
            buttons |= Buttons::MODE;
        }
        if self.in_flight.is_none() && self.sent != Some(buttons) {
            let carried = if state { buttons } else { Buttons::NONE };
            self.home.armed(carried.contains(Buttons::MODE));
            self.in_flight = Some(carried);
            self.sent = Some(buttons);
        }
    }

    /// A bus reset: the report in flight is gone, the state goes again.
    fn bus_reset(&mut self) {
        self.in_flight = None;
        self.sent = None;
        self.home.dropped();
    }

    fn homes(&self) -> Vec<bool> {
        self.taken.iter().map(|b| b.contains(Buttons::MODE)).collect()
    }
}

const HOME: Buttons = Buttons::MODE;
const UP: Buttons = Buttons::NONE;

/// The owner's round (2026-11-04): the old report from before the sleep
/// goes first, then the Home press, though the tap ended long before the
/// host read again. Then the release.
#[test]
fn a_tap_in_the_sleep_goes_after_the_old_report() {
    let mut l = Loop::asleep_with(UP);
    for _ in 0..3 {
        l.pass(HOME, false, false);
    }
    for _ in 0..20 {
        l.pass(UP, false, false);
    }
    for _ in 0..5 {
        l.pass(UP, false, true);
    }
    assert_eq!(l.homes(), [false, true, false]);
}

/// A tap shorter than a read is taken once, also with the bus awake.
#[test]
fn a_tap_shorter_than_a_read_is_taken_once() {
    // A report is in flight; the host reads every 4 passes; the tap
    // lasts 2, between two reads.
    let run = |sticky| {
        let mut l = Loop::new(sticky);
        l.pass(UP, false, false);
        let mut frames = vec![HOME, HOME];
        frames.extend([UP; 30]);
        for (i, b) in frames.into_iter().enumerate() {
            l.pass(b, false, i % 4 == 3);
        }
        l.homes()
    };
    assert_eq!(run(true), [false, true, false]);
    // Before: the tap was lost.
    assert_eq!(run(false), [false]);
}

/// A held Home stays in the reports after its report is taken; the
/// release goes at the pass that sees the take.
#[test]
fn a_held_home_stays_until_its_release() {
    let mut l = Loop::new(true);
    for _ in 0..10 {
        l.pass(HOME, false, true);
    }
    // One report: Home, then nothing new while it is held.
    assert_eq!(l.homes(), [true]);
    assert_eq!(l.in_flight, None);
    l.pass(UP, false, true);
    l.pass(UP, false, true);
    assert_eq!(l.homes(), [true, false]);
}

/// A press held over a read gives the same reports as before: the
/// sticky Home changes no timing.
#[test]
fn a_press_longer_than_a_read_gives_the_same_reports() {
    for (held, every) in [(5, 4), (12, 4), (9, 8), (40, 8), (8, 8)] {
        let run = |sticky| {
            let mut l = Loop::new(sticky);
            let mut frames = vec![UP; 3];
            frames.extend(vec![HOME | Buttons::SOUTH; held]);
            frames.extend([UP; 30]);
            for (i, b) in frames.into_iter().enumerate() {
                l.pass(b, false, i % every == 0);
            }
            l.taken
        };
        assert_eq!(run(true), run(false), "held {held}, a read every {every}");
    }
}

/// No other button sticks: a short tap of A is still lost, as before.
#[test]
fn no_other_button_sticks() {
    let mut l = Loop::asleep_with(UP);
    l.pass(Buttons::SOUTH, false, false);
    for _ in 0..5 {
        l.pass(UP, false, false);
    }
    for _ in 0..3 {
        l.pass(UP, false, true);
    }
    assert_eq!(l.taken, [UP]);
}

/// The system layer: a waiting Home press clears when the layer opens
/// (its reports stay neutral), and a Home key inside the layer sends
/// nothing (the frame is neutral, so no edge).
#[test]
fn the_layer_stays_neutral() {
    let mut l = Loop::asleep_with(UP);
    l.pass(HOME, false, false);
    l.pass(UP, false, false);
    // The layer opens before the host reads.
    for _ in 0..3 {
        l.pass(UP, true, false);
    }
    for _ in 0..3 {
        l.pass(UP, true, true);
    }
    assert_eq!(l.homes(), [false]);
    // Inside the layer: Home pressed, the frame neutral.
    l.pass(UP, true, true);
    l.pass(UP, true, true);
    // The layer closes: no Home.
    for _ in 0..3 {
        l.pass(UP, false, true);
    }
    assert_eq!(l.homes(), [false]);
}

/// A bus reset drops the report in flight: the press stays for the
/// state that goes after the reset.
#[test]
fn a_bus_reset_keeps_the_press() {
    let mut l = Loop::asleep_with(UP);
    l.pass(HOME, false, false);
    l.pass(UP, false, false);
    l.bus_reset();
    l.pass(UP, false, false);
    l.pass(UP, false, true);
    l.pass(UP, false, true);
    assert_eq!(l.homes(), [true, false]);
}

/// A reply without the state (the Switch Pro's `81`) does not carry the
/// press: the next state report does (the Switch Pro's refresh, which
/// arms the state again).
#[test]
fn a_reply_without_the_state_does_not_carry_the_press() {
    let mut l = Loop::new(true);
    l.pass_with(HOME, false, false, false);
    l.pass(UP, false, true);
    // The refresh: the state goes again though it did not change.
    l.sent = None;
    l.pass(UP, false, false);
    l.pass(UP, false, true);
    l.pass(UP, false, true);
    assert_eq!(l.homes(), [false, true, false]);
}

/// A second tap while a report with Home is in flight joins the first:
/// the host sees Home down once, then up. Home never sticks.
#[test]
fn a_second_tap_in_flight_joins_the_first() {
    let mut l = Loop::asleep_with(UP);
    l.pass(HOME, false, false);
    l.pass(UP, false, true);
    // The old report is taken; the Home report is in flight. A new tap.
    l.pass(HOME, false, false);
    l.pass(UP, false, false);
    for _ in 0..3 {
        l.pass(UP, false, true);
    }
    assert_eq!(l.homes(), [false, true, false]);
    assert!(!l.home.holds());
}

/// Home held when its report goes, released and pressed again before the
/// host takes it: the wait ends with that report, so Home does not stick
/// (the state has not changed, so the loop arms nothing new).
#[test]
fn a_press_again_under_a_held_report_does_not_stick() {
    let mut l = Loop::new(true);
    l.pass(HOME, false, true);
    l.pass(HOME, false, true);
    // The held report was taken; a new one goes only on a change.
    l.pass(UP, false, false);
    l.pass(HOME, false, false);
    for _ in 0..3 {
        l.pass(HOME, false, true);
    }
    l.pass(UP, false, true);
    l.pass(UP, false, true);
    assert!(!l.home.holds());
    assert_eq!(l.homes().last(), Some(&false));
}

/// The identities that declare remote wakeup are the ones that wake the
/// host: the Switch Pro (as the capture of a real Pro Controller, Home),
/// XInput and XInput++ (Guide). The Switch 2 Pro's capture (S2) does not
/// declare it.
#[test]
fn the_identities_that_declare_remote_wakeup() {
    for m in Mode::ALL {
        let expected = matches!(m, Mode::XInput | Mode::XInputPlus | Mode::SwitchPro);
        assert_eq!(m.descriptors().device.remote_wakeup, expected, "{m:?}");
    }
}
