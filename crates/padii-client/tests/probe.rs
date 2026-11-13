//! The probe policy: one test for each rule, and the identities against
//! padii-proto's `usb::IDENTITIES`.

use padii_client::{Identity, LeaveAlone, Verdict, verdict};
use padii_proto::usb::IDENTITIES;

#[test]
fn every_identity_is_a_row_of_the_table() {
    assert_eq!(Identity::ALL.len(), IDENTITIES.len());
    for &(vid, pid, name, vendor_interface) in &IDENTITIES {
        let i = Identity::from_ids(vid, pid).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(i.name(), name);
        assert_eq!(i.to_string(), name);
        assert_eq!(i.ids(), Some((vid, pid)));
        assert_eq!(i.has_vendor_interface(), vendor_interface, "{name}");
    }
    // The spec's values (§8.6): XInput borrows the 360 pad's IDs.
    assert_eq!(Identity::from_ids(0x045E, 0x028E), Some(Identity::XInput));
    assert_eq!(Identity::from_ids(0x0F0D, 0x0092), Some(Identity::Switch));
    assert_eq!(Identity::from_ids(0x057E, 0x2009), Some(Identity::SwitchPro));
    // XInput++: the next pid.codes test PID (owner, 2026-10-30).
    assert_eq!(Identity::from_ids(0x1209, 0x0005), Some(Identity::XInputPlus));
    // The Switch 2 Pro Controller's IDs (design §5.2).
    assert_eq!(Identity::from_ids(0x057E, 0x2069), Some(Identity::Switch2Pro));
    // A DualShock 3's IDs (design §5.4).
    assert_eq!(Identity::from_ids(0x054C, 0x0268), Some(Identity::Ps3));
    assert_eq!(Identity::from_ids(0x2E8A, 0x0003), None, "BOOTSEL is not an identity");
}

#[test]
fn learn_never() {
    // Not even with the interface or the mark.
    assert_eq!(verdict(Identity::Learn, true, Some("PADP")), Verdict::LeaveAlone(LeaveAlone::Learn));
    assert_eq!(verdict(Identity::Learn, false, None), Verdict::LeaveAlone(LeaveAlone::Learn));
}

#[test]
fn the_vendor_interface_is_a_signature() {
    for i in [Identity::Hid, Identity::Keyboard, Identity::Switch, Identity::Config, Identity::XInputPlus] {
        assert_eq!(verdict(i, true, None), Verdict::Signature, "{i}");
    }
    // An XInput build from before 2026-10-27 had the interface.
    assert_eq!(verdict(Identity::XInput, true, Some("035362E")), Verdict::Signature);
}

#[test]
fn xinput_and_switch_pro_with_the_serial_mark() {
    for i in [Identity::XInput, Identity::SwitchPro, Identity::Switch2Pro] {
        assert_eq!(verdict(i, false, Some("PADP")), Verdict::SerialMark, "{i}");
        // The mark starts the serial; more can follow.
        assert_eq!(verdict(i, false, Some("PADP-0001")), Verdict::SerialMark, "{i}");
    }
}

#[test]
fn xinput_and_switch_pro_without_the_mark_are_left_alone() {
    // No serial (some clones), a real pad's (a 360 pad's, a Pro
    // Controller's), an empty one, a part of the mark, the mark in lower
    // case.
    // A Pro Controller 2's serial is `00` (design §5.2).
    let serials =
        [None, Some("035362E"), Some("000000000001"), Some("00"), Some(""), Some("PAD"), Some("padp"), Some("XPADP")];
    for i in [Identity::XInput, Identity::SwitchPro, Identity::Switch2Pro] {
        for serial in serials {
            assert_eq!(verdict(i, false, serial), Verdict::LeaveAlone(LeaveAlone::NoSerialMark), "{i} {serial:?}");
        }
    }
}

#[test]
fn an_identity_with_the_interface_that_shows_none_is_left_alone() {
    for i in [Identity::Hid, Identity::Keyboard, Identity::XInputPlus] {
        assert_eq!(verdict(i, false, None), Verdict::LeaveAlone(LeaveAlone::NoVendorInterface), "{i}");
        // The mark on another identity's IDs proves nothing.
        assert_eq!(verdict(i, false, Some("PADP")), Verdict::LeaveAlone(LeaveAlone::NoVendorInterface), "{i}");
    }
}

#[test]
fn anything_else_is_probed() {
    // The PS3 identity has no serial, as a real DualShock 3: a real pad
    // gets a `Hello` too, and stalls it.
    for i in [Identity::Switch, Identity::Config, Identity::Ps3] {
        assert_eq!(verdict(i, false, None), Verdict::Probe, "{i}");
        assert_eq!(verdict(i, false, Some("PADP")), Verdict::Probe, "{i}");
    }
}

#[test]
fn the_reasons_have_stable_names() {
    let names = [LeaveAlone::Learn.kind(), LeaveAlone::NoSerialMark.kind(), LeaveAlone::NoVendorInterface.kind()];
    assert_eq!(names, ["learn", "no_serial_mark", "no_vendor_interface"]);
}
