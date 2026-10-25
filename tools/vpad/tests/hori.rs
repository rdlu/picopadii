//! The Switch identity (HORI, 0f0d:0092) through the kernel's hid-generic
//! and hid-input (docs/process.md, tests layer 2). Linux has no special
//! driver for this pad (hid-nintendo takes Nintendo's own IDs), so this
//! checks the descriptor and the report the way a generic host reads
//! them: the Switch bit `n` is button usage `n + 1`, which hid-input
//! makes `BTN_GAMEPAD + n` (drivers/hid/hid-input.c). Whether the Switch
//! takes the pad is a hardware test.
//!
//! Needs what the xpad test needs (tools/vpad/README.md); without
//! `/dev/raw-gadget` it says SKIP and passes.

mod common;

use common::*;

/// The logical button, its Switch button, the evdev code.
const CASES: &[Case] = &[
    ("west", &[(EV_KEY, 0x130, 1)]),   // Y, bit 0
    ("south", &[(EV_KEY, 0x131, 1)]),  // B, bit 1
    ("east", &[(EV_KEY, 0x132, 1)]),   // A, bit 2
    ("north", &[(EV_KEY, 0x133, 1)]),  // X, bit 3
    ("tl", &[(EV_KEY, 0x134, 1)]),     // L
    ("tr", &[(EV_KEY, 0x135, 1)]),     // R
    ("tl2", &[(EV_KEY, 0x136, 1)]),    // ZL
    ("tr2", &[(EV_KEY, 0x137, 1)]),    // ZR
    ("select", &[(EV_KEY, 0x138, 1)]), // Minus
    ("start", &[(EV_KEY, 0x139, 1)]),  // Plus
    ("thumbl", &[(EV_KEY, 0x13A, 1)]), // L-stick
    ("thumbr", &[(EV_KEY, 0x13B, 1)]), // R-stick
    ("mode", &[(EV_KEY, 0x13C, 1)]),   // Home
    ("misc1", &[(EV_KEY, 0x13D, 1)]),  // Capture
];

#[test]
fn hori_through_hid_generic() {
    if !raw_gadget_or_skip("hori_through_hid_generic") {
        return;
    }
    let before = dummy_nodes("0f0d", "0092");
    let mut vpad = Vpad::start("hori");
    let node = vpad.wait_node("0f0d", "0092", &before);
    check_device(&node);
    assert_eq!(hid_driver_of(&node).as_deref(), Some("hid-generic"));

    let mut f = open_node(&node).unwrap_or_else(|e| panic!("open {node}: {e} (see tools/vpad/README.md)"));
    drain(&mut f);

    press_and_release(&mut vpad, &mut f, CASES, |_, _| 0);
    press_and_release(&mut vpad, &mut f, DPAD_CASES, |_, _| 0);

    vpad.hold("dpad-down+dpad-right+east");
    let seen = expect(&mut f, &[(EV_ABS, ABS_HAT0X, 1), (EV_ABS, ABS_HAT0Y, 1)], "down-right");
    assert_eq!(seen, [(EV_KEY, 0x132, 1), (EV_ABS, ABS_HAT0X, 1), (EV_ABS, ABS_HAT0Y, 1)]);
    vpad.hold("quit");
}
