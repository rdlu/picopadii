//! The pad in sysfs (`/sys/bus/usb/devices`): the candidates by VID:PID,
//! and the passive signature (design §8.11) before any request.
//!
//! VID:PID never proves the pad: XInput (`045E:028E`) and the Switch
//! identity (`0F0D:0092`) borrow real products' IDs, and the GP2040-CE
//! fork uses some of them too. In HID and keyboard the pad has the vendor
//! interface (class `FF`, subclass `70`, the string "pad-proto control
//! channel"); in XInput it has the serial number mark (`serial` starts
//! with `PADP`, pad-proto's `SERIAL_MARK`), as XInput has no vendor
//! interface (Windows refused it). A device with those IDs and neither
//! gets no request at all. The other identities have no passive
//! signature; there the channel's `Hello` decides (a device that does not
//! know it stalls it).

use pad_proto::usb::{IDENTITIES, INTERFACE_CLASS, INTERFACE_STRING, INTERFACE_SUBCLASS, SERIAL_MARK};
use std::fs;
use std::path::{Path, PathBuf};

pub const SYS_USB: &str = "/sys/bus/usb/devices";

/// The RP2040 boot ROM's USB device (BOOTSEL).
pub const BOOTSEL_ID: (u16, u16) = (0x2E8A, 0x0003);
/// The RP2350's boot ROM.
pub const BOOTSEL_ID_RP2350: (u16, u16) = (0x2E8A, 0x000F);

/// A USB device whose VID:PID is one of ours.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Candidate {
    /// The sysfs directory.
    pub dir: PathBuf,
    pub vid: u16,
    pub pid: u16,
    /// The identity's name (pad-proto's `IDENTITIES`).
    pub identity: &'static str,
    /// This identity has the vendor interface.
    pub vendor_interface: bool,
    pub busnum: u32,
    pub devnum: u32,
}

impl Candidate {
    /// The usbfs node.
    pub fn node(&self) -> PathBuf {
        PathBuf::from(format!("/dev/bus/usb/{:03}/{:03}", self.busnum, self.devnum))
    }

    pub fn id(&self) -> String {
        format!("{:04x}:{:04x}", self.vid, self.pid)
    }
}

/// What to do with a candidate before any request.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// The vendor interface is there (HID, keyboard, or an XInput build
    /// from before 2026-10-27): send `Hello` to confirm.
    Signature,
    /// XInput: the serial number starts with the mark. Send `Hello` to
    /// confirm.
    SerialMark,
    /// No vendor interface in this identity (Switch, config): `Hello`
    /// decides.
    Probe,
    /// Leave it alone, with why.
    LeaveAlone(String),
}

fn attr(dir: &Path, name: &str) -> Option<String> {
    fs::read_to_string(dir.join(name)).ok().map(|s| s.trim().to_string())
}

fn hex(dir: &Path, name: &str) -> Option<u16> {
    u16::from_str_radix(&attr(dir, name)?, 16).ok()
}

/// The USB devices under `sys` (`/sys/bus/usb/devices`): (dir, vid, pid).
/// Interfaces and devices without IDs are skipped.
pub fn devices(sys: &Path) -> Vec<(PathBuf, u16, u16)> {
    let Ok(rd) = fs::read_dir(sys) else { return Vec::new() };
    let mut out: Vec<_> = rd
        .filter_map(std::result::Result::ok)
        .map(|e| e.path())
        .filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().contains(':')))
        .filter_map(|p| Some((hex(&p, "idVendor")?, hex(&p, "idProduct")?, p)))
        .map(|(v, p, d)| (d, v, p))
        .collect();
    out.sort();
    out
}

/// The devices with one of our identities' VID:PID.
pub fn candidates(sys: &Path) -> Vec<Candidate> {
    devices(sys)
        .into_iter()
        .filter_map(|(dir, vid, pid)| {
            let &(_, _, identity, vendor_interface) = IDENTITIES.iter().find(|i| i.0 == vid && i.1 == pid)?;
            let num = |f: &str| attr(&dir, f)?.parse::<u32>().ok();
            Some(Candidate {
                busnum: num("busnum")?,
                devnum: num("devnum")?,
                dir,
                vid,
                pid,
                identity,
                vendor_interface,
            })
        })
        .collect()
}

/// A device with this VID:PID is on the bus.
pub fn present(sys: &Path, id: (u16, u16)) -> bool {
    devices(sys).iter().any(|(_, v, p)| (*v, *p) == id)
}

/// The interface directories of a device (`1-4:1.0`, …).
fn interfaces(dir: &Path) -> Vec<PathBuf> {
    let Some(name) = dir.file_name().map(|n| n.to_string_lossy().into_owned()) else { return Vec::new() };
    let prefix = format!("{name}:");
    let Ok(rd) = fs::read_dir(dir) else { return Vec::new() };
    rd.filter_map(std::result::Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with(&prefix))
        .map(|e| e.path())
        .collect()
}

/// The vendor interface is there: class `FF`, subclass `70` and its
/// string (the passive signature of §8.11).
pub fn has_vendor_interface(dir: &Path) -> bool {
    interfaces(dir).iter().any(|i| {
        hex(i, "bInterfaceClass") == Some(INTERFACE_CLASS.into())
            && hex(i, "bInterfaceSubClass") == Some(INTERFACE_SUBCLASS.into())
            && attr(i, "interface").as_deref() == Some(INTERFACE_STRING)
    })
}

/// The device's serial number (sysfs `serial`) starts with the mark.
pub fn has_serial_mark(dir: &Path) -> bool {
    attr(dir, "serial").is_some_and(|s| s.starts_with(SERIAL_MARK))
}

/// What to do with `c` before any request.
pub fn verdict(c: &Candidate) -> Verdict {
    match c.identity {
        "learn" => Verdict::LeaveAlone(
            "the learn identity has no channel: restart the pad without holding R3 at plug-in".into(),
        ),
        _ if has_vendor_interface(&c.dir) => Verdict::Signature,
        "xinput" if has_serial_mark(&c.dir) => Verdict::SerialMark,
        "xinput" => Verdict::LeaveAlone(format!(
            "no pad-proto vendor interface and no serial number mark ({SERIAL_MARK}): a real pad, the \
             GP2040-CE fork, or a build of this firmware before M2 part C; no request sent"
        )),
        _ if c.vendor_interface => Verdict::LeaveAlone(
            "no pad-proto vendor interface: a real pad, the GP2040-CE fork, or a build of this \
             firmware before M2 part C; no request sent"
                .into(),
        ),
        _ => Verdict::Probe,
    }
}
