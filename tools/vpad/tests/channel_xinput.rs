//! The control channel on the XInput identity: the four interfaces of a
//! wired 360 pad and no vendor interface (Windows refused a fifth one:
//! Code 10, 2026-10-27), xpad binds interface 0 only, the serial number
//! is the passive mark, and the channel answers on EP0 through usbfs as
//! the firmware would (the firmware's own channel code runs in `vpad`).
//!
//! Needs what the xpad test needs, and usbfs access to 045e:028e for the
//! EP0 part (tools/vpad/README.md); without `/dev/raw-gadget` it says
//! SKIP and passes.

mod common;

use common::usbfs::{check_ep0_channel, interface_driver};
use common::*;

#[test]
fn xinput_channel_on_ep0() {
    if !raw_gadget_or_skip("xinput_channel_on_ep0") {
        return;
    }
    let before = dummy_nodes("045e", "028e");
    let mut vpad = Vpad::start("xinput");
    let node = vpad.wait_node("045e", "028e", &before);
    let usb = check_device(&node);
    let d = &padii_identity::xinput::DESCRIPTORS;
    assert_eq!(d.interfaces.len(), 4, "the four interfaces of a wired 360 pad");
    assert_eq!(interface_driver(&usb, 0).as_deref(), Some("xpad"));
    for n in 1..d.interfaces.len() as u8 {
        assert_eq!(interface_driver(&usb, n), None, "interface {n}: no driver");
    }
    // The passive mark, read in sysfs before any request.
    let serial = std::fs::read_to_string(usb.join("serial")).unwrap_or_default();
    assert!(serial.trim().starts_with(padii_proto::usb::SERIAL_MARK), "serial {serial:?}");
    check_ep0_channel(&usb, d, "xinput_channel_on_ep0");
    vpad.hold("quit");
}
