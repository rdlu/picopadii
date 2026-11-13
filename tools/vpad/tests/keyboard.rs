//! The keyboard (1209:0002, the default keymap) through the kernel's
//! hid-generic and hid-input (docs/process.md, tests layer 2).
//!
//! A keyboard on the dummy bus types into the desktop like any keyboard.
//! So the test presses keys only after it holds the node with `EVIOCGRAB`
//! (then only the test sees them). Keyboard nodes are not given to the
//! seat user the way joystick nodes are; without read access the test
//! checks what sysfs shows (hid-generic bound, the keys the device
//! declares), says SKIP for the key presses and passes. To run them, add
//! the `dummy_hcd` uaccess rule of tools/vpad/README.md.
//!
//! The expected codes are hid-input's `hid_keyboard[]` table for the
//! Keyboard/Keypad page (drivers/hid/hid-input.c).

mod common;

use common::*;
use std::fs;
use std::path::Path;

const KEY_ESC: u16 = 1;
const KEY_Q: u16 = 16;
const KEY_W: u16 = 17;
const KEY_E: u16 = 18;
const KEY_R: u16 = 19;
const KEY_ENTER: u16 = 28;
const KEY_A: u16 = 30;
const KEY_S: u16 = 31;
const KEY_Z: u16 = 44;
const KEY_X: u16 = 45;
const KEY_C: u16 = 46;
const KEY_V: u16 = 47;
const KEY_F1: u16 = 59;
const KEY_F2: u16 = 60;
const KEY_UP: u16 = 103;
const KEY_LEFT: u16 = 105;
const KEY_RIGHT: u16 = 106;
const KEY_DOWN: u16 = 108;

/// `padii_identity::keyboard::DEFAULT_KEYMAP`, as evdev codes.
const CASES: &[Case] = &[
    ("dpad-up", &[(EV_KEY, KEY_UP, 1)]),
    ("dpad-down", &[(EV_KEY, KEY_DOWN, 1)]),
    ("dpad-left", &[(EV_KEY, KEY_LEFT, 1)]),
    ("dpad-right", &[(EV_KEY, KEY_RIGHT, 1)]),
    ("south", &[(EV_KEY, KEY_Z, 1)]),
    ("east", &[(EV_KEY, KEY_X, 1)]),
    ("west", &[(EV_KEY, KEY_A, 1)]),
    ("north", &[(EV_KEY, KEY_S, 1)]),
    ("tl", &[(EV_KEY, KEY_Q, 1)]),
    ("tr", &[(EV_KEY, KEY_W, 1)]),
    ("tl2", &[(EV_KEY, KEY_E, 1)]),
    ("tr2", &[(EV_KEY, KEY_R, 1)]),
    ("select", &[(EV_KEY, KEY_ESC, 1)]),
    ("start", &[(EV_KEY, KEY_ENTER, 1)]),
    ("thumbl", &[(EV_KEY, KEY_C, 1)]),
    ("thumbr", &[(EV_KEY, KEY_V, 1)]),
    ("mode", &[(EV_KEY, KEY_F1, 1)]),
    ("misc1", &[(EV_KEY, KEY_F2, 1)]),
];

/// The key bitmap of an event node from sysfs (`capabilities/key`: hex
/// words of `BITS_PER_LONG` bits, the highest word first).
fn declared_keys(node: &str) -> Vec<u16> {
    let path = Path::new("/sys/class/input").join(node).join("device/capabilities/key");
    let text = fs::read_to_string(path).unwrap();
    let words: Vec<u64> = text.split_whitespace().rev().map(|w| u64::from_str_radix(w, 16).unwrap()).collect();
    let bits = usize::BITS as usize;
    (0..words.len() * bits).filter(|&n| words[n / bits] >> (n % bits) & 1 != 0).map(|n| n as u16).collect()
}

#[test]
fn keyboard_through_hid_generic() {
    if !raw_gadget_or_skip("keyboard_through_hid_generic") {
        return;
    }
    let before = dummy_nodes("1209", "0002");
    let mut vpad = Vpad::start("keyboard");
    let node = vpad.wait_node("1209", "0002", &before);
    let usb = check_device(&node);
    assert_eq!(hid_driver_of(&node).as_deref(), Some("hid-generic"));
    let interface =
        fs::read_to_string(usb.join(format!("{}:1.0/bInterfaceProtocol", usb.file_name().unwrap().to_string_lossy())))
            .unwrap_or_default();
    assert_eq!(interface.trim(), "01", "the boot keyboard protocol");

    // hid-input declares every key of the array's usage range; the
    // keymap's keys must be among them.
    let declared = declared_keys(&node);
    for (input, want) in CASES {
        assert!(declared.contains(&want[0].1), "{input}: key {} not declared", want[0].1);
    }

    let mut f = match open_node(&node) {
        Ok(f) => f,
        Err(e) => {
            note(&format!(
                "SKIP keyboard_through_hid_generic key presses: cannot open /dev/input/{node} ({e}). \
                 hid-generic bound and the keys are declared. Add the dummy_hcd uaccess rule of \
                 tools/vpad/README.md to run them."
            ));
            return;
        }
    };
    if let Err(e) = grab(&f) {
        note(&format!("SKIP keyboard_through_hid_generic key presses: cannot grab /dev/input/{node} ({e})"));
        return;
    }
    drain(&mut f);

    press_and_release(&mut vpad, &mut f, CASES, |_, _| 0);

    // Two keys in one report.
    vpad.hold("south+dpad-right");
    let seen = expect(&mut f, &[(EV_KEY, KEY_Z, 1), (EV_KEY, KEY_RIGHT, 1)], "south+dpad-right");
    assert_eq!(seen, [(EV_KEY, KEY_Z, 1), (EV_KEY, KEY_RIGHT, 1)]);
    vpad.hold("none");
    expect(&mut f, &[(EV_KEY, KEY_Z, 0), (EV_KEY, KEY_RIGHT, 0)], "release both");

    // Seven keys: ErrorRollOver; the host keeps the keys it had and adds
    // none.
    vpad.hold("south+east+west+north+tl+tr");
    expect(&mut f, &[(EV_KEY, KEY_W, 1)], "six keys");
    vpad.hold("south+east+west+north+tl+tr+tl2");
    assert!(
        read_event(&mut f, std::time::Instant::now() + std::time::Duration::from_millis(300))
            .is_none_or(|e| e != (EV_KEY, KEY_E, 1)),
        "a seventh key must not come through"
    );
    vpad.hold("quit");
}
