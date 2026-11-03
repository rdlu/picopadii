//! Remote wakeup (`wake.rs`, decision 2026-11-03): when the input loop
//! asks the USB task to wake a suspended host. The resume signal itself
//! (SIE_CTRL.RESUME in the patched embassy-rp) needs the hardware: the
//! sleep and wake round checks it.

use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::wake::{self, Bus, Wake};

const AWAKE: Bus = Bus { suspended: false, enabled: true };
const ASLEEP: Bus = Bus { suspended: true, enabled: true };
const ASLEEP_NOT_ENABLED: Bus = Bus { suspended: true, enabled: false };

/// The passes with `home` down or up on `bus`; the passes that ask.
fn run(w: &mut Wake, passes: &[(Bus, bool)]) -> Vec<usize> {
    passes.iter().enumerate().filter(|(_, (bus, home))| w.pass(*bus, *home)).map(|(i, _)| i).collect()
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
