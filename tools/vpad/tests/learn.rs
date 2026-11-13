//! The learn identity (1209:0003) through the kernel's hid-generic and
//! hid-input, and through hidraw as the learn wizard reads it
//! (docs/process.md, tests layer 2).
//!
//! Needs what the xpad test needs (tools/vpad/README.md); without
//! `/dev/raw-gadget` it says SKIP and passes.
//!
//! evdev: hid-input gives every one of the 48 pins a key code
//! (`padii_identity::learn::evdev_code`): GPIO 0-15 are `BTN_GAMEPAD` +
//! n, GPIO 16-47 `BTN_TRIGGER_HAPPY1` + n - 16. All 48 are checked.
//!
//! hidraw: the wizard's own reader (`padii_learn::hidraw`) finds the node
//! by VID:PID in sysfs and reads the masks. hidraw nodes are root-only
//! unless a rule or an ACL opens them; without access that part says
//! SKIP (with the `setfacl` line) and the evdev part still runs.

mod common;

use common::*;
use padii_identity::learn;
use padii_learn::hidraw::{self, Device};
use std::time::{Duration, Instant};

#[test]
fn learn_through_hid_generic_and_hidraw() {
    if !raw_gadget_or_skip("learn_through_hid_generic_and_hidraw") {
        return;
    }
    let before = dummy_nodes("1209", "0003");
    let mut vpad = Vpad::start("learn");
    let node = vpad.wait_node("1209", "0003", &before);
    let usb = check_device(&node);
    assert_eq!(hid_driver_of(&node).as_deref(), Some("hid-generic"));

    let mut f = open_node(&node).unwrap_or_else(|e| panic!("open {node}: {e} (see tools/vpad/README.md)"));
    drain(&mut f);

    // Every pin, one at a time, on its own code.
    for pin in 0..learn::PINS {
        let code = learn::evdev_code(pin).unwrap();
        let input = format!("gpio{pin}");
        vpad.hold(&input);
        assert_eq!(expect(&mut f, &[(EV_KEY, code, 1)], &input), [(EV_KEY, code, 1)], "press {input}");
        vpad.hold("none");
        assert_eq!(expect(&mut f, &[(EV_KEY, code, 0)], &input), [(EV_KEY, code, 0)], "release {input}");
    }
    // Several at once: one report.
    vpad.hold("gpio2+gpio19+gpio47");
    let want = [(EV_KEY, 0x132, 1), (EV_KEY, 0x2C3, 1), (EV_KEY, 0x2DF, 1)];
    assert_eq!(expect(&mut f, &want, "three pins"), want);
    vpad.hold("none");
    drain(&mut f);

    // hidraw: the node of this device, as the wizard finds it.
    let ours: Vec<_> = hidraw::find()
        .into_iter()
        .filter(|n| n.sysfs.starts_with(&usb) || n.sysfs.to_string_lossy().contains("dummy_hcd"))
        .collect();
    assert_eq!(ours.len(), 1, "one hidraw node of 1209:0003 on dummy_hcd: {ours:?}");
    let hid = ours.into_iter().next().unwrap();
    note(&format!("vpad: hidraw node {}", hid.dev.display()));
    let mut dev = match Device::open(hid.clone()) {
        Ok(d) => d,
        Err(e) => {
            note(&format!("SKIP the hidraw part: {}", hidraw::access_hint(&hid.dev, &e)));
            vpad.hold("quit");
            return;
        }
    };
    for state in ["gpio5", "gpio5+gpio27", "gpio40", "none"] {
        let want = state
            .split('+')
            .filter_map(|p| p.strip_prefix("gpio"))
            .fold(0u64, |m, p| m | 1 << p.parse::<u32>().unwrap());
        vpad.hold(state);
        // vpad sends a report at each poll; wait for one with the state.
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut last = None;
        while Instant::now() < deadline {
            last = dev.read(Duration::from_millis(100)).expect("hidraw read");
            if last == Some(want) {
                break;
            }
        }
        assert_eq!(last, Some(want), "hidraw {state}");
    }
    vpad.hold("quit");
}
