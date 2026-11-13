//! The HID gamepad (1209:0001) through the kernel's hid-generic and
//! hid-input (docs/process.md, tests layer 2).
//!
//! Needs what the xpad test needs (tools/vpad/README.md); without
//! `/dev/raw-gadget` it says SKIP and passes.
//!
//! The expected codes are hid-input's for a Game Pad application
//! (drivers/hid/hid-input.c): button usage `n` is `BTN_GAMEPAD + n - 1`
//! up to 16, then `BTN_TRIGGER_HAPPY`; X, Y, Z, Rx, Ry, Rz are `ABS_X` to
//! `ABS_RZ`; the hat is `ABS_HAT0X`/`ABS_HAT0Y`. The usages are chosen so
//! that these are the xpad codes (`padii_identity::hid_gamepad`).

mod common;

use common::*;

const CASES: &[Case] = &[
    ("south", &[(EV_KEY, 0x130, 1)]),
    ("east", &[(EV_KEY, 0x131, 1)]),
    ("west", &[(EV_KEY, 0x133, 1)]),  // BTN_X, as xpad
    ("north", &[(EV_KEY, 0x134, 1)]), // BTN_Y, as xpad
    ("tl", &[(EV_KEY, 0x136, 1)]),
    ("tr", &[(EV_KEY, 0x137, 1)]),
    // A digital L2/R2 is its button and a full trigger.
    ("tl2", &[(EV_KEY, 0x138, 1), (EV_ABS, ABS_Z, 255)]),
    ("tr2", &[(EV_KEY, 0x139, 1), (EV_ABS, ABS_RZ, 255)]),
    ("select", &[(EV_KEY, 0x13A, 1)]),
    ("start", &[(EV_KEY, 0x13B, 1)]),
    ("mode", &[(EV_KEY, 0x13C, 1)]),
    ("thumbl", &[(EV_KEY, 0x13D, 1)]),
    ("thumbr", &[(EV_KEY, 0x13E, 1)]),
    ("misc1", &[(EV_KEY, 0x2C0, 1)]), // BTN_TRIGGER_HAPPY1
];

#[test]
fn hid_gamepad_through_hid_generic() {
    if !raw_gadget_or_skip("hid_gamepad_through_hid_generic") {
        return;
    }
    let before = dummy_nodes("1209", "0001");
    let mut vpad = Vpad::start("hid");
    let node = vpad.wait_node("1209", "0001", &before);
    check_device(&node);
    assert_eq!(hid_driver_of(&node).as_deref(), Some("hid-generic"));

    let mut f = open_node(&node).unwrap_or_else(|e| panic!("open {node}: {e} (see tools/vpad/README.md)"));
    drain(&mut f);

    press_and_release(&mut vpad, &mut f, CASES, |_, _| 0);
    press_and_release(&mut vpad, &mut f, DPAD_CASES, |_, _| 0);

    // A diagonal is one hat value, both axes in one report.
    vpad.hold("dpad-up+dpad-left+south");
    let seen = expect(&mut f, &[(EV_ABS, ABS_HAT0X, -1), (EV_ABS, ABS_HAT0Y, -1)], "up-left");
    assert_eq!(seen, [(EV_KEY, 0x130, 1), (EV_ABS, ABS_HAT0X, -1), (EV_ABS, ABS_HAT0Y, -1)]);
    vpad.hold("quit");
}
