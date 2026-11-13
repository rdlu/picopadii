//! The texts and hosts of the input modes (2026-11-03): one table for the
//! OLED, the menu, padctl and gamepadii. The expected texts are the ones
//! the OLED showed before the table (the firmware's `Mode::name` and the
//! menu's `mode_label`), not from the code under test.

use padii_boards::Platform;
use padii_config::{Host, InputMode};

/// (mode, name, short name, host, button names), for every mode.
const TABLE: [(InputMode, &str, &str, Host, Option<Platform>); 9] = [
    (InputMode::XInput, "Xbox", "Xbox", Host::Pc, Some(Platform::Xbox)),
    (InputMode::Hid, "HID", "HID", Host::Pc, Some(Platform::Xbox)),
    (InputMode::Keyboard, "Keyboard", "Kbd", Host::Pc, Some(Platform::Xbox)),
    (InputMode::Switch, "Switch", "Switch", Host::Switch, Some(Platform::Switch)),
    (InputMode::Learn, "Learn", "Learn", Host::Pc, None),
    (InputMode::SwitchPro, "Switch Pro", "SwPro", Host::Switch, Some(Platform::Switch)),
    (InputMode::XInputPlus, "XInput++", "XIn++", Host::Pc, Some(Platform::Xbox)),
    (InputMode::Switch2Pro, "Switch 2 Pro", "Sw2Pro", Host::Switch2, Some(Platform::Switch)),
    (InputMode::Ps3, "PS3", "PS3", Host::Ps3, Some(Platform::Ps3)),
];

#[test]
fn every_mode_has_its_texts_and_host() {
    assert_eq!(TABLE.map(|r| r.0), InputMode::ALL);
    for (m, name, short, host, names) in TABLE {
        assert_eq!(m.name(), name, "{m:?}");
        assert_eq!(m.short_name(), short, "{m:?}");
        assert_eq!(m.host(), host, "{m:?}");
        assert_eq!(m.button_names(), names, "{m:?}");
    }
}

#[test]
fn the_short_names_fit_the_sidebar() {
    for m in InputMode::ALL {
        assert!(m.short_name().chars().count() <= InputMode::SHORT_NAME_LEN, "{m:?}");
        if m.name().chars().count() <= InputMode::SHORT_NAME_LEN {
            assert_eq!(m.short_name(), m.name(), "{m:?}: the name fits, so the short name is the name");
        }
    }
}

#[test]
fn the_names_are_unique() {
    for a in InputMode::ALL {
        for b in InputMode::ALL {
            if a != b {
                assert_ne!(a.name(), b.name());
                assert_ne!(a.short_name(), b.short_name());
            }
        }
    }
}

#[test]
fn the_host_names() {
    assert_eq!(Host::ALL.map(Host::name), ["PC", "Switch", "Switch 2", "PS3"]);
}
