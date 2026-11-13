//! XInput++ (M4 part C): the gamepad interface of a wired 360 pad and the
//! control channel's vendor interface, under `1209:0005`. On Linux, xpad
//! matches vendor `1209` with class `ff/5d/01` (its entry for the
//! Ardwiino pads), so it binds interface 0 only. No driver takes the
//! vendor interface (interface 1), and the channel answers on it and on
//! EP0 through usbfs as the firmware would (the firmware's own channel
//! code runs in `vpad`). Then a press goes through xpad to evdev.
//!
//! Windows (xusb22 on interface 0 through the `XUSB10` compatible ID) is
//! not tested here: only a Windows round can confirm it.
//!
//! Needs what the xpad test needs, and usbfs access to 1209:0005 for the
//! channel part (tools/vpad/README.md); without `/dev/raw-gadget` it says
//! SKIP and passes.

mod common;

use common::usbfs::{check_channel, interface_driver};
use common::*;

#[test]
fn xinput_plus_with_the_channel_interface() {
    if !raw_gadget_or_skip("xinput_plus_with_the_channel_interface") {
        return;
    }
    let before = dummy_nodes("1209", "0005");
    let mut vpad = Vpad::start("xinput-plus");
    let node = vpad.wait_node("1209", "0005", &before);
    let usb = check_device(&node);
    let d = &padii_identity::xinput_plus::DESCRIPTORS;
    assert_eq!(d.interfaces.len(), 2, "the gamepad and the vendor interface");
    assert_eq!(interface_driver(&usb, 0).as_deref(), Some("xpad"));
    assert_eq!(interface_driver(&usb, 1), None, "interface 1: no driver");
    // A composite device (class 0) and no serial: the vendor interface is
    // the passive signature.
    let class = std::fs::read_to_string(usb.join("bDeviceClass")).unwrap_or_default();
    assert_eq!(class.trim(), "00");
    assert!(!usb.join("serial").exists(), "no serial number");
    check_channel(&usb, d, "xinput_plus_with_the_channel_interface");

    // The reports are XInput's: a press reaches evdev through xpad
    // (xpad360_process_packet: South is BTN_A, 0x130).
    let Ok(mut f) = open_node(&node) else {
        note("SKIP the press: cannot open the evdev node (tools/vpad/README.md)");
        vpad.hold("quit");
        return;
    };
    drain(&mut f);
    vpad.hold("south");
    expect(&mut f, &[(EV_KEY, 0x130, 1)], "press south");
    vpad.hold("none");
    expect(&mut f, &[(EV_KEY, 0x130, 0)], "release south");
    vpad.hold("quit");
}
