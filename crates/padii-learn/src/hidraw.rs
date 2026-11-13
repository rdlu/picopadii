//! The learn identity through Linux hidraw: find the node by VID:PID in
//! sysfs, read the pin masks.
//!
//! Each `/sys/class/hidraw/hidrawN/device/uevent` has a line
//! `HID_ID=0003:00001209:00000003` (bus, vendor, product). The node is
//! `/dev/hidrawN`; a read gives one input report (no report ID: the 6
//! bytes of `padii_identity::learn`).
//!
//! The node is usually `root`-only. For one session:
//! `pkexec setfacl -m u:$USER:rw /dev/hidrawN` (see [`access_hint`]).

use padii_identity::learn;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// One hidraw node of a device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    /// `/dev/hidrawN`.
    pub dev: PathBuf,
    /// The HID device in sysfs, resolved (it shows the bus: a real port,
    /// or `dummy_hcd` for the virtual pad).
    pub sysfs: PathBuf,
}

/// The vendor and product of a `HID_ID=bus:vendor:product` uevent line.
fn hid_id(uevent: &str) -> Option<(u16, u16)> {
    let id = uevent.lines().find_map(|l| l.strip_prefix("HID_ID="))?;
    let mut parts = id.split(':');
    let _bus = parts.next()?;
    let vid = u32::from_str_radix(parts.next()?, 16).ok()?;
    let pid = u32::from_str_radix(parts.next()?, 16).ok()?;
    Some((u16::try_from(vid).ok()?, u16::try_from(pid).ok()?))
}

/// Every hidraw node of `vid:pid`, by node number, under a sysfs root
/// (`/sys` on a live system; a directory tree in tests).
pub fn find_in(sys: &Path, vid: u16, pid: u16) -> Vec<Node> {
    let Ok(dir) = fs::read_dir(sys.join("class/hidraw")) else { return Vec::new() };
    let mut out: Vec<(u32, Node)> = dir
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let n: u32 = name.strip_prefix("hidraw")?.parse().ok()?;
            let device = e.path().join("device");
            let uevent = fs::read_to_string(device.join("uevent")).ok()?;
            (hid_id(&uevent)? == (vid, pid)).then(|| {
                let sysfs = fs::canonicalize(&device).unwrap_or(device);
                (n, Node { dev: Path::new("/dev").join(&name), sysfs })
            })
        })
        .collect();
    out.sort_by_key(|(n, _)| *n);
    out.into_iter().map(|(_, node)| node).collect()
}

/// Every hidraw node of the learn identity (`1209:0003`).
pub fn find() -> Vec<Node> {
    find_in(Path::new("/sys"), learn::VID, learn::PID)
}

/// What to tell the user when the node does not open.
pub fn access_hint(dev: &Path, e: &io::Error) -> String {
    if e.kind() == io::ErrorKind::PermissionDenied {
        format!(
            "cannot open {}: permission denied. Give your user access for this session:\n  pkexec setfacl -m u:$USER:rw {}",
            dev.display(),
            dev.display()
        )
    } else {
        format!("cannot open {}: {e}", dev.display())
    }
}

/// An open learn device.
pub struct Device {
    file: File,
    pub node: Node,
}

impl Device {
    pub fn open(node: Node) -> io::Result<Self> {
        let file = File::open(&node.dev)?;
        Ok(Self { file, node })
    }

    /// Waits up to `timeout` for a report and returns its pin mask, or
    /// `None` if none came. A report of the wrong length is an error
    /// (`InvalidData`): the node is not the learn identity.
    pub fn read(&mut self, timeout: Duration) -> io::Result<Option<u64>> {
        let mut pfd = libc::pollfd { fd: self.file.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        let ms = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
        // SAFETY: one valid pollfd for the duration of the call.
        let r = unsafe { libc::poll(&mut pfd, 1, ms) };
        if r < 0 {
            let e = io::Error::last_os_error();
            return if e.kind() == io::ErrorKind::Interrupted { Ok(None) } else { Err(e) };
        }
        if r == 0 {
            return Ok(None);
        }
        if pfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 && pfd.revents & libc::POLLIN == 0 {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "the device went away"));
        }
        let mut buf = [0u8; 64];
        let n = self.file.read(&mut buf)?;
        learn::decode(&buf[..n]).map(Some).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, format!("a {n}-byte report, not {}", learn::REPORT_LEN))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uevent_ids() {
        let u = "DRIVER=hid-generic\nHID_ID=0003:00001209:00000003\nHID_NAME=picopadii Learn\n";
        assert_eq!(hid_id(u), Some((0x1209, 0x0003)));
        assert_eq!(hid_id("HID_ID=0003:0000045E:0000028E"), Some((0x045E, 0x028E)));
        assert_eq!(hid_id("HID_NAME=x"), None);
        assert_eq!(hid_id("HID_ID=0003:zz:0003"), None);
    }

    /// A fake sysfs tree: two learn devices and another one.
    #[test]
    fn find_by_id_in_a_sysfs_tree() {
        let root = std::env::temp_dir().join(format!("padii-learn-sysfs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (n, id) in [(11, "0003:00001209:00000003"), (2, "0003:00001209:00000003"), (3, "0003:0000045E:0000028E")] {
            let d = root.join(format!("class/hidraw/hidraw{n}/device"));
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("uevent"), format!("HID_ID={id}\n")).unwrap();
        }
        let found = find_in(&root, 0x1209, 0x0003);
        let devs: Vec<_> = found.iter().map(|n| n.dev.clone()).collect();
        assert_eq!(devs, [PathBuf::from("/dev/hidraw2"), PathBuf::from("/dev/hidraw11")]);
        assert!(find_in(&root, 0x1209, 0x0001).is_empty());
        assert!(find_in(&root.join("nothing"), 0x1209, 0x0003).is_empty());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_hint_names_setfacl() {
        let e = io::Error::from(io::ErrorKind::PermissionDenied);
        let h = access_hint(Path::new("/dev/hidraw7"), &e);
        assert!(h.contains("pkexec setfacl -m u:$USER:rw /dev/hidraw7"), "{h}");
    }
}
