//! What the end-to-end tests share: start `vpad`, find its evdev node on
//! the dummy bus, read `struct input_event`s.
//!
//! Each test file is its own test binary, and cargo runs the binaries one
//! after the other, so only one virtual pad is on `dummy_udc.0` at a time.
//! Keep one end-to-end test per file.

#![allow(dead_code, reason = "each test file uses only part of it")]

pub mod usbfs;

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub const EV_SYN: u16 = 0x00;
pub const EV_KEY: u16 = 0x01;
pub const EV_ABS: u16 = 0x03;
pub const ABS_X: u16 = 0x00;
pub const ABS_Y: u16 = 0x01;
pub const ABS_Z: u16 = 0x02;
pub const ABS_RX: u16 = 0x03;
pub const ABS_RY: u16 = 0x04;
pub const ABS_RZ: u16 = 0x05;
pub const ABS_HAT0X: u16 = 0x10;
pub const ABS_HAT0Y: u16 = 0x11;

/// An evdev event: type, code, value.
pub type Event = (u16, u16, i32);
/// A vpad input state and the events it must give.
pub type Case = (&'static str, &'static [Event]);

/// The D-pad cases every gamepad test shares: the hat as evdev reads it.
pub const DPAD_CASES: &[Case] = &[
    ("dpad-up", &[(EV_ABS, ABS_HAT0Y, -1)]),
    ("dpad-down", &[(EV_ABS, ABS_HAT0Y, 1)]),
    ("dpad-left", &[(EV_ABS, ABS_HAT0X, -1)]),
    ("dpad-right", &[(EV_ABS, ABS_HAT0X, 1)]),
];

/// Writes past the test harness capture, so a skip shows in `cargo test`.
pub fn note(msg: &str) {
    let _ = writeln!(std::io::stderr().lock(), "{msg}");
}

/// True if `/dev/raw-gadget` opens; otherwise prints the SKIP line.
pub fn raw_gadget_or_skip(test: &str) -> bool {
    match OpenOptions::new().read(true).write(true).open("/dev/raw-gadget") {
        Ok(_) => true,
        Err(e) => {
            note(&format!(
                "SKIP {test}: cannot open /dev/raw-gadget ({e}). \
                 Load dummy_hcd and raw_gadget and grant access: see tools/vpad/README.md."
            ));
            false
        }
    }
}

pub struct Vpad {
    pub child: Child,
    stdin: ChildStdin,
}

impl Vpad {
    /// Starts `vpad IDENTITY`, states from stdin.
    pub fn start(identity: &str) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_vpad"))
            .arg(identity)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("start vpad");
        let stdin = child.stdin.take().unwrap();
        Self { child, stdin }
    }

    pub fn hold(&mut self, state: &str) {
        writeln!(self.stdin, "{state}").expect("vpad stdin");
        self.stdin.flush().unwrap();
    }

    /// Waits for a new event node of `vid:pid` on the dummy bus (one that
    /// is not in `before`).
    pub fn wait_node(&mut self, vid: &str, pid: &str, before: &BTreeSet<String>) -> String {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(n) = dummy_nodes(vid, pid).difference(before).next() {
                return n.clone();
            }
            if let Ok(Some(status)) = self.child.try_wait() {
                panic!("vpad exited before the pad appeared: {status}");
            }
            assert!(Instant::now() < deadline, "no {vid}:{pid} evdev node on dummy_hcd within 10 s");
            thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Vpad {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The event nodes of `vid:pid` devices on the dummy bus.
pub fn dummy_nodes(vid: &str, pid: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let Ok(dir) = fs::read_dir("/sys/class/input") else { return out };
    for entry in dir.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("event") {
            continue;
        }
        let path = entry.path();
        let read = |f: &str| fs::read_to_string(path.join("device/id").join(f)).unwrap_or_default();
        let on_dummy = fs::canonicalize(&path).is_ok_and(|p| p.to_string_lossy().contains("dummy_hcd"));
        if on_dummy && read("vendor").trim() == vid && read("product").trim() == pid {
            out.insert(name);
        }
    }
    out
}

/// The USB device directory above an event node, by its `idVendor` file.
pub fn usb_device_of(event: &str) -> Option<PathBuf> {
    let p = fs::canonicalize(Path::new("/sys/class/input").join(event)).ok()?;
    p.ancestors().find(|a| a.join("idVendor").exists()).map(Path::to_path_buf)
}

/// The kernel driver bound to the HID device above an event node, for
/// example `hid-generic`.
pub fn hid_driver_of(event: &str) -> Option<String> {
    let p = fs::canonicalize(Path::new("/sys/class/input").join(event)).ok()?;
    let hid = p.ancestors().find(|a| a.join("report_descriptor").exists())?;
    let driver = fs::read_link(hid.join("driver")).ok()?;
    Some(driver.file_name()?.to_string_lossy().into_owned())
}

/// Checks full speed and logs the node; returns the USB device directory.
pub fn check_device(node: &str) -> PathBuf {
    let usb = usb_device_of(node).expect("the USB device above the event node");
    let speed = fs::read_to_string(usb.join("speed")).unwrap();
    assert_eq!(speed.trim(), "12", "the pad must enumerate at full speed, like the RP2040");
    let name = fs::read_to_string(Path::new("/sys/class/input").join(node).join("device/name")).unwrap();
    let driver = hid_driver_of(node).unwrap_or_else(|| "(not HID)".into());
    note(&format!("vpad: {node} is `{}` at {} Mb/s, driver {driver}, {}", name.trim(), speed.trim(), usb.display()));
    usb
}

/// Opens the event node, waiting up to 3 s for udev to set its access.
pub fn open_node(node: &str) -> std::io::Result<File> {
    let dev = Path::new("/dev/input").join(node);
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(&dev) {
            Ok(f) => return Ok(f),
            Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(e),
        }
    }
}

/// `EVIOCGRAB`: only this file gets the node's events (the desktop does
/// not see them).
pub fn grab(f: &File) -> std::io::Result<()> {
    // _IOW('E', 0x90, int)
    const EVIOCGRAB: libc::c_ulong = 0x4004_4590;
    // SAFETY: an int argument by value, as the ioctl takes it.
    let r = unsafe { libc::ioctl(f.as_raw_fd(), EVIOCGRAB, 1 as libc::c_int) };
    if r == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

/// One `struct input_event`: its size follows the target (24 bytes on
/// 64-bit).
pub fn read_event(f: &mut File, deadline: Instant) -> Option<(u16, u16, i32)> {
    loop {
        let left = deadline.checked_duration_since(Instant::now())?;
        let mut pfd = libc::pollfd { fd: f.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: one valid pollfd.
        let r = unsafe { libc::poll(&mut pfd, 1, left.as_millis().max(1) as i32) };
        if r <= 0 {
            continue;
        }
        let mut buf = [0u8; size_of::<libc::input_event>()];
        match f.read(&mut buf) {
            Ok(n) if n == buf.len() => {
                // SAFETY: `input_event` is plain old data of this size.
                let e: libc::input_event = unsafe { std::ptr::read_unaligned(buf.as_ptr().cast()) };
                return Some((e.type_, e.code, e.value));
            }
            Ok(_) => panic!("short read from evdev"),
            Err(e) if e.kind() == ErrorKind::WouldBlock => continue,
            Err(e) => panic!("evdev read: {e}"),
        }
    }
}

/// Reads until every event of `want` has come and the `SYN_REPORT` after
/// them. Returns every key and axis event of those reports (others, such
/// as `EV_MSC` scan codes and `EV_LED`, are dropped), sorted.
pub fn expect(f: &mut File, want: &[(u16, u16, i32)], what: &str) -> Vec<(u16, u16, i32)> {
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut seen = Vec::new();
    loop {
        let Some(e) = read_event(f, deadline) else {
            panic!("{what}: not all of {want:x?} within 2 s; saw {seen:x?}");
        };
        if e.0 == EV_SYN {
            if want.iter().all(|w| seen.contains(w)) {
                seen.sort();
                return seen;
            }
            continue;
        }
        if e.0 == EV_KEY || e.0 == EV_ABS {
            seen.push(e);
        }
    }
}

pub fn drain(f: &mut File) {
    while read_event(f, Instant::now() + Duration::from_millis(200)).is_some() {}
}

/// Presses each input, checks that exactly the wanted events come, then
/// releases it and checks that they go back (keys to 0, axes to `rest`).
pub fn press_and_release(vpad: &mut Vpad, f: &mut File, cases: &[Case], rest: impl Fn(u16, u16) -> i32) {
    for &(input, want) in cases {
        vpad.hold(input);
        let mut sorted = want.to_vec();
        sorted.sort();
        assert_eq!(expect(f, want, &format!("press {input}")), sorted, "press {input}: only these events");
        vpad.hold("none");
        let mut back: Vec<_> = want.iter().map(|&(t, c, _)| (t, c, rest(t, c))).collect();
        back.sort();
        assert_eq!(expect(f, &back, &format!("release {input}")), back, "release {input}: only these events");
    }
}
