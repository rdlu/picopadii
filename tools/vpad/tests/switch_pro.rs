//! The Switch Pro identity (057e:2009) through the kernel's hid-nintendo
//! (docs/process.md, tests layer 2). hid-nintendo binds Nintendo's own
//! IDs and does the USB handshake of a real Pro Controller (`80 02`,
//! `80 03`, `80 02`, `80 04`, then the subcommands: device info, the SPI
//! calibration reads, the report mode, the IMU, the vibration). The
//! input device appears only after that handshake, so a node here proves
//! the identity's replies to a real host. Whether the Switch takes the
//! pad is a hardware test.
//!
//! The expected codes are hid-nintendo's (`procon_button_mappings`):
//! B is `BTN_SOUTH`, A `BTN_EAST`, Y `BTN_WEST`, X `BTN_NORTH`, Capture
//! `BTN_Z`; the D-pad is `ABS_HAT0X`/`ABS_HAT0Y` (`joycon_report_dpad`).
//! hid-nintendo also adds an IMU device (its name ends in "(IMU)"); the
//! test reads the other one.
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

/// The logical button, its Switch button, the evdev code.
const CASES: &[Case] = &[
    ("south", &[(EV_KEY, 0x130, 1)]),  // B: BTN_SOUTH
    ("east", &[(EV_KEY, 0x131, 1)]),   // A: BTN_EAST
    ("north", &[(EV_KEY, 0x133, 1)]),  // X: BTN_NORTH
    ("west", &[(EV_KEY, 0x134, 1)]),   // Y: BTN_WEST
    ("misc1", &[(EV_KEY, 0x135, 1)]),  // Capture: BTN_Z
    ("tl", &[(EV_KEY, 0x136, 1)]),     // L
    ("tr", &[(EV_KEY, 0x137, 1)]),     // R
    ("tl2", &[(EV_KEY, 0x138, 1)]),    // ZL
    ("tr2", &[(EV_KEY, 0x139, 1)]),    // ZR
    ("select", &[(EV_KEY, 0x13A, 1)]), // Minus
    ("start", &[(EV_KEY, 0x13B, 1)]),  // Plus
    ("mode", &[(EV_KEY, 0x13C, 1)]),   // Home
    ("thumbl", &[(EV_KEY, 0x13D, 1)]), // L-stick
    ("thumbr", &[(EV_KEY, 0x13E, 1)]), // R-stick
];

fn name_of(node: &str) -> String {
    fs::read_to_string(Path::new("/sys/class/input").join(node).join("device/name")).unwrap_or_default()
}

/// Waits for the new pad node of hid-nintendo, not its IMU node. The
/// handshake comes first, so this waits longer than `wait_node`.
fn wait_pad_node(vpad: &mut Vpad, before: &BTreeSet<String>) -> String {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let new = dummy_nodes("057e", "2009");
        if let Some(n) = new.difference(before).find(|n| !name_of(n).trim_end().ends_with("(IMU)")) {
            return n.clone();
        }
        if let Ok(Some(status)) = vpad.child.try_wait() {
            panic!("vpad exited before the pad appeared: {status}");
        }
        assert!(
            Instant::now() < deadline,
            "no 057e:2009 pad node on dummy_hcd within 20 s: hid-nintendo did not finish the handshake (see dmesg)"
        );
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn switch_pro_through_hid_nintendo() {
    if !raw_gadget_or_skip("switch_pro_through_hid_nintendo") {
        return;
    }
    let before = dummy_nodes("057e", "2009");
    let mut vpad = Vpad::start("switch-pro");
    let node = wait_pad_node(&mut vpad, &before);
    check_device(&node);
    assert_eq!(hid_driver_of(&node).as_deref(), Some("nintendo"));
    let usb = usb_device_of(&node).expect("the USB device");
    // The passive mark, for padctl and gamepadii (provisional: m4-plan).
    assert_eq!(fs::read_to_string(usb.join("serial")).unwrap().trim(), "PADP");

    let mut f = open_node(&node).unwrap_or_else(|e| panic!("open {node}: {e} (see tools/vpad/README.md)"));
    drain(&mut f);

    press_and_release(&mut vpad, &mut f, CASES, |_, _| 0);
    press_and_release(&mut vpad, &mut f, DPAD_CASES, |_, _| 0);
    vpad.hold("quit");
}
