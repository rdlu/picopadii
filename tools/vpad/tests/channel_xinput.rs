//! The control channel on the XInput identity (M2 part C): five
//! interfaces, xpad binds interface 0 only, and the vendor interface
//! (interface 4) answers on usbfs as the firmware would (the firmware's
//! own channel code runs in `vpad`).
//!
//! Needs what the xpad test needs, and usbfs access to 045e:028e for the
//! channel part (tools/vpad/README.md); without `/dev/raw-gadget` it
//! says SKIP and passes.

mod common;

use common::usbfs::{check_channel, interface_driver};
use common::*;

#[test]
fn xinput_with_the_channel_interface() {
    if !raw_gadget_or_skip("xinput_with_the_channel_interface") {
        return;
    }
    let before = dummy_nodes("045e", "028e");
    let mut vpad = Vpad::start("xinput");
    let node = vpad.wait_node("045e", "028e", &before);
    let usb = check_device(&node);
    let d = &pad_identity::xinput::DESCRIPTORS;
    assert_eq!(interface_driver(&usb, 0).as_deref(), Some("xpad"));
    for n in 1..d.interfaces.len() as u8 {
        assert_eq!(interface_driver(&usb, n), None, "interface {n}: no driver");
    }
    check_channel(&usb, d, "xinput_with_the_channel_interface");
    vpad.hold("quit");
}
