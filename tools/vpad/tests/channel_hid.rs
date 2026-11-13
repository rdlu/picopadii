//! The control channel on the HID gamepad (M2 part C): two interfaces,
//! hid-generic binds interface 0 only, and the vendor interface
//! (interface 1) answers on usbfs as the firmware would (the firmware's
//! own channel code runs in `vpad`).
//!
//! Needs what the xpad test needs, and usbfs access to 1209:0001 for the
//! channel part (tools/vpad/README.md); without `/dev/raw-gadget` it
//! says SKIP and passes.

mod common;

use common::usbfs::{check_channel, interface_driver};
use common::*;

#[test]
fn hid_with_the_channel_interface() {
    if !raw_gadget_or_skip("hid_with_the_channel_interface") {
        return;
    }
    let before = dummy_nodes("1209", "0001");
    let mut vpad = Vpad::start("hid");
    let node = vpad.wait_node("1209", "0001", &before);
    let usb = check_device(&node);
    assert_eq!(hid_driver_of(&node).as_deref(), Some("hid-generic"));
    assert_eq!(interface_driver(&usb, 0).as_deref(), Some("usbhid"));
    assert_eq!(interface_driver(&usb, 1), None, "interface 1: no driver");
    check_channel(&usb, &padii_identity::hid_gamepad::DESCRIPTORS, "hid_with_the_channel_interface");
    vpad.hold("quit");
}
