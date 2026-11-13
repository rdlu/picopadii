//! The candidates and the passive signature, on a sysfs tree written to
//! a temporary directory.

use padctl::find::*;
use padii_client::{Identity, Verdict};
use std::fs;
use std::path::{Path, PathBuf};

fn tree(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("padctl-sysfs-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn device(sys: &Path, name: &str, vid: &str, pid: &str, dev: u32) -> PathBuf {
    let d = sys.join(name);
    fs::create_dir_all(&d).unwrap();
    for (f, v) in [("idVendor", vid), ("idProduct", pid), ("busnum", "3"), ("devnum", &dev.to_string())] {
        fs::write(d.join(f), format!("{v}\n")).unwrap();
    }
    d
}

/// Interface `n`, inside the device directory as sysfs has it.
fn interface(dev: &Path, n: u8, class: &str, sub: &str, string: Option<&str>) {
    let name = dev.file_name().unwrap().to_string_lossy();
    let i = dev.join(format!("{name}:1.{n}"));
    fs::create_dir_all(&i).unwrap();
    fs::write(i.join("bInterfaceClass"), format!("{class}\n")).unwrap();
    fs::write(i.join("bInterfaceSubClass"), format!("{sub}\n")).unwrap();
    if let Some(s) = string {
        fs::write(i.join("interface"), format!("{s}\n")).unwrap();
    }
}

/// The four interfaces of a wired 360 pad.
fn xbox_interfaces(d: &Path) {
    interface(d, 0, "ff", "5d", None);
    interface(d, 1, "ff", "5d", None);
    interface(d, 2, "ff", "5d", None);
    interface(d, 3, "ff", "fd", Some("Xbox Security Method 3, Version 1.00, \u{a9} 2005 Microsoft Corporation."));
}

#[test]
fn our_xinput_pad_has_the_serial_mark() {
    let sys = tree("ours");
    let d = device(&sys, "3-2", "045e", "028e", 7);
    xbox_interfaces(&d);
    fs::write(d.join("serial"), "PADP\n").unwrap();
    device(&sys, "3-1", "046d", "c52b", 2); // a mouse receiver
    let c = candidates(&sys);
    assert_eq!(c.len(), 1);
    assert_eq!((c[0].identity, c[0].id().as_str()), (Identity::XInput, "045e:028e"));
    assert_eq!(c[0].node(), PathBuf::from("/dev/bus/usb/003/007"));
    assert_eq!(verdict(&c[0]), Verdict::SerialMark);
}

#[test]
fn an_older_xinput_build_with_the_vendor_interface() {
    let sys = tree("older");
    let d = device(&sys, "3-2", "045e", "028e", 7);
    xbox_interfaces(&d);
    interface(&d, 4, "ff", "70", Some("pad-proto control channel"));
    fs::write(d.join("serial"), "035362E\n").unwrap();
    assert_eq!(verdict(&candidates(&sys)[0]), Verdict::Signature);
}

#[test]
fn a_real_xbox_pad_or_the_fork_gets_no_request() {
    let sys = tree("xbox");
    let d = device(&sys, "3-2", "045e", "028e", 7);
    xbox_interfaces(&d);
    // No serial (some clones), then a real pad's or the fork's serial.
    assert!(matches!(verdict(&candidates(&sys)[0]), Verdict::LeaveAlone(_)));
    for serial in ["035362E", "", "PAD"] {
        fs::write(d.join("serial"), format!("{serial}\n")).unwrap();
        assert!(matches!(verdict(&candidates(&sys)[0]), Verdict::LeaveAlone(_)), "{serial:?}");
    }
    // The mark on another identity's IDs proves nothing.
    let sys = tree("hid-mark");
    let d = device(&sys, "3-2", "1209", "0001", 4);
    fs::write(d.join("serial"), "PADP\n").unwrap();
    assert!(matches!(verdict(&candidates(&sys)[0]), Verdict::LeaveAlone(_)));
    // Class and subclass alone are not enough: the string too.
    let sys = tree("half");
    let d = device(&sys, "3-2", "1209", "0001", 4);
    interface(&d, 1, "ff", "70", Some("something else"));
    assert!(matches!(verdict(&candidates(&sys)[0]), Verdict::LeaveAlone(_)));
}

#[test]
fn console_and_learn_identities() {
    let sys = tree("console");
    device(&sys, "3-2", "0f0d", "0092", 9);
    device(&sys, "1-4", "1209", "0003", 3);
    let c = candidates(&sys);
    let by = |id: Identity| c.iter().find(|c| c.identity == id).unwrap();
    // No vendor interface in the Switch identity: Hello decides.
    assert_eq!(verdict(by(Identity::Switch)), Verdict::Probe);
    // The learn identity has no channel at all.
    assert!(matches!(verdict(by(Identity::Learn)), Verdict::LeaveAlone(_)));
}

#[test]
fn bootsel_is_found() {
    let sys = tree("bootsel");
    assert!(!present(&sys, BOOTSEL_ID));
    device(&sys, "3-2", "2e8a", "0003", 12);
    assert!(present(&sys, BOOTSEL_ID));
    assert!(candidates(&sys).is_empty());
}
