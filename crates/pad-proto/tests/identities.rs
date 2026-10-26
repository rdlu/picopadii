//! `usb::IDENTITIES` holds pad-identity's USB IDs.

use pad_identity::{hid_gamepad, hori, keyboard, learn, xinput};
use pad_proto::usb::IDENTITIES;

#[test]
fn the_ids_are_pad_identitys() {
    let ids = |name: &str| IDENTITIES.iter().find(|i| i.2 == name).map(|i| (i.0, i.1)).unwrap();
    for (name, d) in [
        ("xinput", xinput::DESCRIPTORS),
        ("hid", hid_gamepad::DESCRIPTORS),
        ("keyboard", keyboard::DESCRIPTORS),
        ("switch", hori::DESCRIPTORS),
        ("learn", learn::DESCRIPTORS),
    ] {
        assert_eq!(ids(name), (d.device.vendor_id, d.device.product_id), "{name}");
    }
    // The config identity (M4) is not in pad-identity yet: §8.6's test PID.
    assert_eq!(ids("config"), (0x1209, 0x0004));
    // The PC identities have the vendor interface; the others EP0 only.
    let with: Vec<&str> = IDENTITIES.iter().filter(|i| i.3).map(|i| i.2).collect();
    assert_eq!(with, ["xinput", "hid", "keyboard"]);
    // The names are the input modes' CDDL names (and `config`).
    for (_, _, name, _) in IDENTITIES {
        assert!(pad_proto::CDDL.contains(&format!("{name}: ")) || name == "config", "{name}");
    }
}
