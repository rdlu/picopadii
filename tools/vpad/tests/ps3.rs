//! The PS3 identity (054c:0268, a DualShock 3) through the kernel's
//! hid-sony (docs/process.md, tests layer 2). hid-sony binds Sony's IDs
//! and, before the input device appears, reads the feature reports 0xF2
//! (17 bytes, the pad's address) and 0xF5 (8 bytes): its probe fails if
//! either read fails (`sixaxis_set_operational_usb`, `sony_check_add`).
//! So a node here proves those replies to a real host. Whether the PS3
//! takes the pad is a hardware test (design §5.4).
//!
//! The expected codes are hid-sony's (`sixaxis_keymap`, `sixaxis_absmap`,
//! `sixaxis_mapping`): Cross is `BTN_SOUTH`, Circle `BTN_EAST`, Square
//! `BTN_WEST`, Triangle `BTN_NORTH`, PS `BTN_MODE`; the D-pad is four
//! keys (`BTN_DPAD_*`); L2 and R2 are keys and their pressure is `ABS_Z`
//! and `ABS_RZ`. hid-sony also adds a motion sensor device (its name ends
//! in "Motion Sensors"); the test reads the other one.
//!
//! Needs what the xpad test needs (tools/vpad/README.md); without
//! `/dev/raw-gadget` it says SKIP and passes.

mod common;

use common::*;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

/// The logical button, its DualShock 3 button, the evdev events.
const CASES: &[Case] = &[
    ("south", &[(EV_KEY, 0x130, 1)]),                      // Cross: BTN_SOUTH
    ("east", &[(EV_KEY, 0x131, 1)]),                       // Circle: BTN_EAST
    ("north", &[(EV_KEY, 0x133, 1)]),                      // Triangle: BTN_NORTH
    ("west", &[(EV_KEY, 0x134, 1)]),                       // Square: BTN_WEST
    ("tl", &[(EV_KEY, 0x136, 1)]),                         // L1: BTN_TL
    ("tr", &[(EV_KEY, 0x137, 1)]),                         // R1: BTN_TR
    ("tl2", &[(EV_KEY, 0x138, 1), (EV_ABS, ABS_Z, 255)]),  // L2: BTN_TL2, pressure
    ("tr2", &[(EV_KEY, 0x139, 1), (EV_ABS, ABS_RZ, 255)]), // R2: BTN_TR2, pressure
    ("select", &[(EV_KEY, 0x13A, 1)]),                     // Select
    ("start", &[(EV_KEY, 0x13B, 1)]),                      // Start
    ("mode", &[(EV_KEY, 0x13C, 1)]),                       // PS: BTN_MODE
    ("thumbl", &[(EV_KEY, 0x13D, 1)]),                     // L3
    ("thumbr", &[(EV_KEY, 0x13E, 1)]),                     // R3
];

/// The D-pad: four keys, `BTN_DPAD_UP` (0x220), DOWN, LEFT, RIGHT.
const DPAD: &[Case] = &[
    ("dpad-up", &[(EV_KEY, 0x220, 1)]),
    ("dpad-down", &[(EV_KEY, 0x221, 1)]),
    ("dpad-left", &[(EV_KEY, 0x222, 1)]),
    ("dpad-right", &[(EV_KEY, 0x223, 1)]),
];

fn name_of(node: &str) -> String {
    fs::read_to_string(Path::new("/sys/class/input").join(node).join("device/name")).unwrap_or_default()
}

/// Waits for the new pad node of hid-sony, not its motion sensor node.
fn wait_pad_node(vpad: &mut Vpad, before: &BTreeSet<String>) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let new = dummy_nodes("054c", "0268");
        if let Some(n) = new.difference(before).find(|n| !name_of(n).trim_end().ends_with("Motion Sensors")) {
            return n.clone();
        }
        if let Ok(Some(status)) = vpad.child.try_wait() {
            panic!("vpad exited before the pad appeared: {status}");
        }
        assert!(
            Instant::now() < deadline,
            "no 054c:0268 pad node on dummy_hcd within 10 s: hid-sony did not take the pad (see dmesg)"
        );
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn ps3_through_hid_sony() {
    if !raw_gadget_or_skip("ps3_through_hid_sony") {
        return;
    }
    let before = dummy_nodes("054c", "0268");
    let mut vpad = Vpad::start("ps3");
    let node = wait_pad_node(&mut vpad, &before);
    check_device(&node);
    assert_eq!(hid_driver_of(&node).as_deref(), Some("sony"));
    assert_eq!(name_of(&node).trim(), "Sony PLAYSTATION(R)3 Controller");

    let mut f = open_node(&node).unwrap_or_else(|e| panic!("open {node}: {e} (see tools/vpad/README.md)"));
    grab(&f).expect("EVIOCGRAB");
    drain(&mut f);

    press_and_release(&mut vpad, &mut f, CASES, |_, _| 0);
    press_and_release(&mut vpad, &mut f, DPAD, |_, _| 0);

    vpad.hold("dpad-down+dpad-right+east");
    let seen = expect(&mut f, &[(EV_KEY, 0x221, 1), (EV_KEY, 0x223, 1)], "down-right");
    assert_eq!(seen, [(EV_KEY, 0x131, 1), (EV_KEY, 0x221, 1), (EV_KEY, 0x223, 1)]);
    vpad.hold("quit");
}
