//! The XInput identity through the real xpad driver (docs/process.md,
//! tests layer 2).
//!
//! Needs `dummy_hcd` and `raw_gadget` loaded and access to
//! `/dev/raw-gadget` and the new evdev node (tools/vpad/README.md). If
//! `/dev/raw-gadget` is absent or cannot be opened, the test says so and
//! passes.
//!
//! The expected events are from xpad.c (`xpad360_process_packet`) for
//! 045e:028e, mapping 0: Xbox X is `BTN_X` (0x133, which the kernel also
//! calls `BTN_NORTH`) and Xbox Y is `BTN_Y` (0x134, also `BTN_WEST`). So
//! the logical WEST button reads as 0x133 and NORTH as 0x134. The D-pad
//! is `ABS_HAT0X`/`ABS_HAT0Y` and the triggers are `ABS_Z`/`ABS_RZ`,
//! unless xpad has `dpad_to_buttons` or `triggers_to_buttons` set.

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const EV_SYN: u16 = 0x00;
const EV_KEY: u16 = 0x01;
const EV_ABS: u16 = 0x03;
const ABS_Z: u16 = 0x02;
const ABS_RZ: u16 = 0x05;
const ABS_HAT0X: u16 = 0x10;
const ABS_HAT0Y: u16 = 0x11;

/// The vpad input name, the event, the pressed value. Release is value 0.
const CASES: &[(&str, u16, u16, i32)] = &[
    ("south", EV_KEY, 0x130, 1), // BTN_A / BTN_SOUTH
    ("east", EV_KEY, 0x131, 1),  // BTN_B / BTN_EAST
    ("west", EV_KEY, 0x133, 1),  // BTN_X (= BTN_NORTH in the header)
    ("north", EV_KEY, 0x134, 1), // BTN_Y (= BTN_WEST in the header)
    ("tl", EV_KEY, 0x136, 1),
    ("tr", EV_KEY, 0x137, 1),
    ("select", EV_KEY, 0x13A, 1),
    ("start", EV_KEY, 0x13B, 1),
    ("mode", EV_KEY, 0x13C, 1),
    ("thumbl", EV_KEY, 0x13D, 1),
    ("thumbr", EV_KEY, 0x13E, 1),
    ("tl2", EV_ABS, ABS_Z, 255),
    ("tr2", EV_ABS, ABS_RZ, 255),
    ("dpad-up", EV_ABS, ABS_HAT0Y, -1),
    ("dpad-down", EV_ABS, ABS_HAT0Y, 1),
    ("dpad-left", EV_ABS, ABS_HAT0X, -1),
    ("dpad-right", EV_ABS, ABS_HAT0X, 1),
];

/// Writes past the test harness capture, so a skip shows in `cargo test`.
fn note(msg: &str) {
    let _ = writeln!(std::io::stderr().lock(), "{msg}");
}

struct Vpad {
    child: Child,
    stdin: ChildStdin,
}

impl Vpad {
    fn hold(&mut self, state: &str) {
        writeln!(self.stdin, "{state}").expect("vpad stdin");
        self.stdin.flush().unwrap();
    }
}

impl Drop for Vpad {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The event nodes of 045e:028e pads on the dummy bus.
fn dummy_xinput_nodes() -> BTreeSet<String> {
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
        if on_dummy && read("vendor").trim() == "045e" && read("product").trim() == "028e" {
            out.insert(name);
        }
    }
    out
}

/// The USB device directory above an event node, by its `idVendor` file.
fn usb_device_of(event: &str) -> Option<PathBuf> {
    let p = fs::canonicalize(Path::new("/sys/class/input").join(event)).ok()?;
    p.ancestors().find(|a| a.join("idVendor").exists()).map(Path::to_path_buf)
}

/// One `struct input_event`: its size follows the target (24 bytes on
/// 64-bit).
fn read_event(f: &mut File, deadline: Instant) -> Option<(u16, u16, i32)> {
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

/// Reads until `want` and the `SYN_REPORT` after it. Returns every
/// non-SYN event of those reports.
fn expect(f: &mut File, want: (u16, u16, i32), what: &str) -> Vec<(u16, u16, i32)> {
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut seen = Vec::new();
    let mut matched = false;
    loop {
        let Some(e) = read_event(f, deadline) else {
            panic!("{what}: no {want:x?} within 2 s; saw {seen:x?}");
        };
        if e.0 == EV_SYN {
            if matched {
                return seen;
            }
            continue;
        }
        matched |= e == want;
        seen.push(e);
    }
}

fn drain(f: &mut File) {
    while read_event(f, Instant::now() + Duration::from_millis(200)).is_some() {}
}

#[test]
fn xinput_through_xpad() {
    match OpenOptions::new().read(true).write(true).open("/dev/raw-gadget") {
        Ok(_) => {}
        Err(e) => {
            note(&format!(
                "SKIP xinput_through_xpad: cannot open /dev/raw-gadget ({e}). \
                 Load dummy_hcd and raw_gadget and grant access: see tools/vpad/README.md."
            ));
            return;
        }
    }

    let before = dummy_xinput_nodes();
    let mut child = Command::new(env!("CARGO_BIN_EXE_vpad"))
        .arg("xinput")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("start vpad");
    let stdin = child.stdin.take().unwrap();
    let mut vpad = Vpad { child, stdin };

    // Enumeration, xpad probe, then udev (permissions on the new node).
    let deadline = Instant::now() + Duration::from_secs(10);
    let node = loop {
        if let Some(n) = dummy_xinput_nodes().difference(&before).next() {
            break n.clone();
        }
        if let Ok(Some(status)) = vpad.child.try_wait() {
            panic!("vpad exited before the pad appeared: {status}");
        }
        assert!(Instant::now() < deadline, "no 045e:028e evdev node on dummy_hcd within 10 s (is xpad loaded?)");
        thread::sleep(Duration::from_millis(50));
    };

    let usb = usb_device_of(&node).expect("the USB device above the event node");
    let speed = fs::read_to_string(usb.join("speed")).unwrap();
    assert_eq!(speed.trim(), "12", "the pad must enumerate at full speed, like the RP2040");
    let name = fs::read_to_string(Path::new("/sys/class/input").join(&node).join("device/name")).unwrap();
    note(&format!("vpad: {node} is `{}` at {} Mb/s, {}", name.trim(), speed.trim(), usb.display()));

    let dev = Path::new("/dev/input").join(&node);
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut f = loop {
        match OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(&dev) {
            Ok(f) => break f,
            Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(50)),
            Err(e) => panic!("open {}: {e} (grant read access: see tools/vpad/README.md)", dev.display()),
        }
    };
    // Opening the node starts xpad's report URB. Let the first reports in.
    drain(&mut f);

    for &(input, kind, code, value) in CASES {
        vpad.hold(input);
        let seen = expect(&mut f, (kind, code, value), &format!("press {input}"));
        assert_eq!(seen, [(kind, code, value)], "press {input}: only one event");
        vpad.hold("none");
        let seen = expect(&mut f, (kind, code, 0), &format!("release {input}"));
        assert_eq!(seen, [(kind, code, 0)], "release {input}: only one event");
    }

    // Two at once, in one report.
    vpad.hold("south+dpad-right");
    let mut seen = expect(&mut f, (EV_KEY, 0x130, 1), "press south+dpad-right");
    seen.sort();
    assert_eq!(seen, [(EV_KEY, 0x130, 1), (EV_ABS, ABS_HAT0X, 1)]);
    vpad.hold("quit");
}
