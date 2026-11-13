//! `usb::IDENTITIES` holds padii-identity's USB IDs.

use padii_identity::{hid_gamepad, hori, keyboard, learn, ps3, switch_pro, switch2_pro, xinput, xinput_plus};
use padii_proto::usb::IDENTITIES;

#[test]
fn the_ids_are_pad_identitys() {
    let ids = |name: &str| IDENTITIES.iter().find(|i| i.2 == name).map(|i| (i.0, i.1)).unwrap();
    for (name, d) in [
        ("xinput", xinput::DESCRIPTORS),
        ("hid", hid_gamepad::DESCRIPTORS),
        ("keyboard", keyboard::DESCRIPTORS),
        ("switch", hori::DESCRIPTORS),
        ("learn", learn::DESCRIPTORS),
        ("switch-pro", switch_pro::DESCRIPTORS),
        ("xinput-plus", xinput_plus::DESCRIPTORS),
        ("switch2-pro", switch2_pro::DESCRIPTORS),
        ("ps3", ps3::DESCRIPTORS),
    ] {
        assert_eq!(ids(name), (d.device.vendor_id, d.device.product_id), "{name}");
    }
    // The config identity (M4, host side only): §8.6's test PID.
    let c = padii_identity::config::DESCRIPTORS.device;
    assert_eq!(ids("config"), (c.vendor_id, c.product_id));
    assert_eq!(ids("config"), (0x1209, 0x0004));
    // Its bulk interface is not the vendor interface.
    assert_eq!(padii_identity::config::DESCRIPTORS.channel_interface(), None);
    assert_eq!(padii_identity::config::WEBUSB_VENDOR_CODE, padii_proto::usb::WEBUSB_VENDOR_CODE);
    // HID, the keyboard and XInput++ have the vendor interface; the
    // others EP0 only.
    let with: Vec<&str> = IDENTITIES.iter().filter(|i| i.3).map(|i| i.2).collect();
    assert_eq!(with, ["hid", "keyboard", "xinput-plus"]);
    // Each VID:PID once.
    for (n, a) in IDENTITIES.iter().enumerate() {
        assert!(IDENTITIES[n + 1..].iter().all(|b| (a.0, a.1) != (b.0, b.1)), "{}", a.2);
    }
    // The names are the input modes' CDDL names (and `config`).
    for (_, _, name, _) in IDENTITIES {
        assert!(padii_proto::CDDL.contains(&format!("{name}: ")) || name == "config", "{name}");
    }
}

/// The vendor interface of `usb` is padii-identity's, in the identities
/// that `IDENTITIES` says have it.
#[test]
fn the_vendor_interface_is_pad_identitys() {
    use padii_identity::channel;
    use padii_proto::usb;
    assert_eq!(
        (channel::CLASS, channel::SUBCLASS, channel::PROTOCOL, channel::STRING),
        (usb::INTERFACE_CLASS, usb::INTERFACE_SUBCLASS, usb::INTERFACE_PROTOCOL, usb::INTERFACE_STRING)
    );
    assert_eq!((channel::EP_IN, channel::EP_OUT), (usb::EP_IN, usb::EP_OUT));
    assert_eq!((channel::PACKET_LEN as usize, channel::INTERVAL_MS), (usb::PACKET_LEN, usb::INTERVAL_MS));
    assert_eq!(channel::MS_OS_20_VENDOR_CODE, usb::MS_OS_20_VENDOR_CODE);
    assert_eq!(channel::DEVICE_INTERFACE_GUID, usb::DEVICE_INTERFACE_GUID);
    for (name, d) in [
        ("xinput", xinput::DESCRIPTORS),
        ("hid", hid_gamepad::DESCRIPTORS),
        ("keyboard", keyboard::DESCRIPTORS),
        ("switch", hori::DESCRIPTORS),
        ("learn", learn::DESCRIPTORS),
        ("switch-pro", switch_pro::DESCRIPTORS),
        ("xinput-plus", xinput_plus::DESCRIPTORS),
        ("switch2-pro", switch2_pro::DESCRIPTORS),
        ("ps3", ps3::DESCRIPTORS),
    ] {
        let has = IDENTITIES.iter().find(|i| i.2 == name).unwrap().3;
        assert_eq!(d.channel_interface().is_some(), has, "{name}");
    }
}

/// The `xinput`, `switch-pro` and `switch2-pro` identities' serial number carries the
/// passive mark; the other identities have no serial (and so no false
/// mark).
#[test]
fn the_xinput_and_switch_pro_serial_is_the_mark() {
    use padii_proto::usb::SERIAL_MARK;
    assert!(xinput::DESCRIPTORS.device.serial.starts_with(SERIAL_MARK));
    assert!(switch_pro::DESCRIPTORS.device.serial.starts_with(SERIAL_MARK));
    assert!(switch2_pro::DESCRIPTORS.device.serial.starts_with(SERIAL_MARK));
    assert_eq!(SERIAL_MARK.as_bytes(), padii_proto::HELLO_MAGIC.to_be_bytes());
    for d in [
        hid_gamepad::DESCRIPTORS,
        keyboard::DESCRIPTORS,
        hori::DESCRIPTORS,
        learn::DESCRIPTORS,
        xinput_plus::DESCRIPTORS,
    ] {
        assert!(!d.device.serial.starts_with(SERIAL_MARK), "{:04x}", d.device.product_id);
    }
}
