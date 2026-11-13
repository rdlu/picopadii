//! The control channel from the host side, through usbfs
//! (`/dev/bus/usb/BBB/DDD`, as libusb does it): control transfers on EP0,
//! and the vendor interface's interrupt endpoints, claimed with no kernel
//! driver to detach (none binds to it).

use super::note;
use padii_proto::ep0::Ep0Op;
use padii_proto::frame::{Assembled, Header, MAX_FRAME_LEN, Packets, Reassembler};
use padii_proto::{Incoming, Reply, Request, decode_reply_frame};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::path::Path;

#[repr(C)]
struct CtrlTransfer {
    request_type: u8,
    request: u8,
    value: u16,
    index: u16,
    length: u16,
    timeout_ms: u32,
    data: *mut libc::c_void,
}

#[repr(C)]
struct BulkTransfer {
    ep: u32,
    len: u32,
    timeout_ms: u32,
    data: *mut libc::c_void,
}

// linux/usbdevice_fs.h, 64-bit: _IOWR('U', 0, 24 bytes), _IOWR('U', 2, 24
// bytes), _IOR('U', 15, unsigned int), _IOR('U', 16, unsigned int).
const USBDEVFS_CONTROL: libc::c_ulong = 0xC018_5500;
const USBDEVFS_BULK: libc::c_ulong = 0xC018_5502;
const USBDEVFS_CLAIMINTERFACE: libc::c_ulong = 0x8004_550F;
const USBDEVFS_RELEASEINTERFACE: libc::c_ulong = 0x8004_5510;

const _: () = assert!(size_of::<CtrlTransfer>() == 24 && size_of::<BulkTransfer>() == 24);

/// The pad's usbfs node.
pub struct UsbDev {
    f: File,
    claimed: Option<u32>,
}

/// The driver bound to interface `n` of the USB device at `usb` (a sysfs
/// directory), if any.
pub fn interface_driver(usb: &Path, n: u8) -> Option<String> {
    let name = usb.file_name()?.to_string_lossy().into_owned();
    let link = fs::read_link(usb.join(format!("{name}:1.{n}/driver"))).ok()?;
    Some(link.file_name()?.to_string_lossy().into_owned())
}

/// A sysfs attribute of interface `n`, trimmed.
pub fn interface_attr(usb: &Path, n: u8, attr: &str) -> String {
    let name = usb.file_name().unwrap().to_string_lossy().into_owned();
    fs::read_to_string(usb.join(format!("{name}:1.{n}/{attr}"))).unwrap_or_default().trim().to_string()
}

impl UsbDev {
    /// Opens the usbfs node of the USB device at `usb`; `None` (and a SKIP
    /// line) without access.
    pub fn open(usb: &Path, test: &str) -> Option<Self> {
        let num = |f: &str| fs::read_to_string(usb.join(f)).unwrap().trim().parse::<u32>().unwrap();
        let node = format!("/dev/bus/usb/{:03}/{:03}", num("busnum"), num("devnum"));
        // udev sets the access a moment after the device appears.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            match OpenOptions::new().read(true).write(true).open(&node) {
                Ok(f) => return Some(Self { f, claimed: None }),
                Err(_) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(50))
                }
                Err(e) => {
                    note(&format!(
                        "SKIP the channel part of {test}: cannot open {node} ({e}). \
                         A udev rule gives access: see tools/vpad/README.md."
                    ));
                    return None;
                }
            }
        }
    }

    /// A control transfer: the bytes read (IN), or the length written.
    pub fn control(
        &self,
        request_type: u8,
        request: u8,
        value: u16,
        index: u16,
        data: &mut [u8],
    ) -> io::Result<Vec<u8>> {
        let mut t = CtrlTransfer {
            request_type,
            request,
            value,
            index,
            length: data.len() as u16,
            timeout_ms: 1000,
            data: data.as_mut_ptr().cast(),
        };
        // SAFETY: `t` points at `data`, which outlives the call.
        let r = unsafe { libc::ioctl(self.f.as_raw_fd(), USBDEVFS_CONTROL, &mut t) };
        if r < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(data[..r as usize].to_vec())
    }

    /// A channel EP0 request: the reply frame, or the error (a stall).
    pub fn ep0(&self, op: Ep0Op, out: &[u8]) -> io::Result<Vec<u8>> {
        let s = op.setup(if out.is_empty() { MAX_FRAME_LEN as u16 } else { out.len() as u16 });
        let mut buf = if out.is_empty() { vec![0u8; s.length as usize] } else { out.to_vec() };
        self.control(s.request_type, s.request, s.value, s.index, &mut buf)
    }

    pub fn claim(&mut self, n: u32) -> io::Result<()> {
        let mut v = n as libc::c_uint;
        // SAFETY: an unsigned int by pointer, as the ioctl takes it.
        if unsafe { libc::ioctl(self.f.as_raw_fd(), USBDEVFS_CLAIMINTERFACE, &mut v) } < 0 {
            return Err(io::Error::last_os_error());
        }
        self.claimed = Some(n);
        Ok(())
    }

    fn transfer(&self, ep: u8, data: &mut [u8], timeout_ms: u32) -> io::Result<usize> {
        let mut t = BulkTransfer { ep: ep.into(), len: data.len() as u32, timeout_ms, data: data.as_mut_ptr().cast() };
        // SAFETY: `t` points at `data`, which outlives the call.
        let r = unsafe { libc::ioctl(self.f.as_raw_fd(), USBDEVFS_BULK, &mut t) };
        if r < 0 { Err(io::Error::last_os_error()) } else { Ok(r as usize) }
    }

    /// Sends a frame on the vendor OUT endpoint, in 64-byte packets.
    pub fn send(&self, ep_out: u8, frame: &[u8]) {
        for p in Packets::new(frame) {
            let mut p = p.to_vec();
            self.transfer(ep_out, &mut p, 1000).expect("vendor OUT");
        }
    }

    /// The next frame on the vendor IN endpoint, or `None` after `timeout_ms`.
    pub fn receive(&self, ep_in: u8, timeout_ms: u32) -> Option<Vec<u8>> {
        let mut r = Reassembler::new();
        loop {
            let mut p = [0u8; 64];
            let n = match self.transfer(ep_in, &mut p, timeout_ms) {
                Ok(n) => n,
                Err(e) if e.raw_os_error() == Some(libc::ETIMEDOUT) => return None,
                Err(e) => panic!("vendor IN: {e}"),
            };
            match r.push(&p[..n]) {
                Assembled::Frame(f) => return Some(f.to_vec()),
                Assembled::More => {}
                Assembled::Overflow => panic!("vendor IN: frame too long"),
            }
        }
    }

    /// A request on the vendor interface: its reply frame (the events
    /// pushed meanwhile are skipped and counted in `events`).
    pub fn request(&self, ep_in: u8, ep_out: u8, h: Header, req: &Request<'_>, events: &mut u32) -> Vec<u8> {
        let mut b = [0u8; MAX_FRAME_LEN];
        let n = req.to_frame(h, &mut b).unwrap();
        self.send(ep_out, &b[..n]);
        loop {
            let f = self.receive(ep_in, 2000).unwrap_or_else(|| panic!("no reply to {req:?} within 2 s"));
            let got = Header::from_bytes(f[..8].try_into().unwrap());
            if got.is_event() {
                *events += 1;
                continue;
            }
            assert!(got.is_reply() && got.seq == h.seq, "{got:?} for {h:?}");
            return f;
        }
    }
}

impl Drop for UsbDev {
    fn drop(&mut self) {
        if let Some(n) = self.claimed {
            let mut v = n as libc::c_uint;
            // SAFETY: as in `claim`.
            unsafe { libc::ioctl(self.f.as_raw_fd(), USBDEVFS_RELEASEINTERFACE, &mut v) };
        }
    }
}

/// The reply in a frame.
pub fn reply(f: &[u8]) -> Reply<'_> {
    match decode_reply_frame(f).unwrap() {
        Incoming::Reply(_, r) => r,
        other => panic!("{other:?}"),
    }
}

/// The channel of an identity without the vendor interface (XInput, the
/// Switch): the device has the identity's interfaces only, and with usbfs
/// access the MS OS 2.0 request stalls, and `Hello` (without the
/// vendor interface capability), `Status` and `ListProfiles` answer on
/// EP0.
pub fn check_ep0_channel(usb: &Path, d: &padii_identity::Descriptors, test: &str) {
    use padii_proto::msg::*;

    assert_eq!(d.channel_interface(), None, "the identity has no vendor interface");
    let count: usize = fs::read_to_string(usb.join("bNumInterfaces")).unwrap().trim().parse().unwrap();
    assert_eq!(count, d.interfaces.len(), "bNumInterfaces");
    for n in 0..count as u8 {
        let sub = interface_attr(usb, n, "bInterfaceSubClass");
        assert_ne!(sub, "70", "interface {n}: no vendor interface");
    }

    let Some(dev) = UsbDev::open(usb, test) else { return };
    let mut buf = vec![0u8; 256];
    let set = dev.control(
        0xC0,
        padii_identity::channel::MS_OS_20_VENDOR_CODE,
        0,
        padii_identity::channel::MS_OS_20_DESCRIPTOR_INDEX,
        &mut buf,
    );
    assert!(set.is_err(), "no MS OS 2.0 set: {set:02x?}");

    let f = dev.ep0(Ep0Op::Hello(Hello { nonce: 0x0BAD }), &[]).expect("EP0 Hello");
    let Reply::Hello(h) = reply(&f) else { panic!("EP0 Hello: {f:02x?}") };
    assert_eq!((h.magic, h.major, h.nonce), (padii_proto::HELLO_MAGIC, padii_proto::MAJOR, 0x0BAD));
    assert!(!h.capabilities.has(Cap::VendorInterface), "no vendor interface capability");
    let Reply::Status(_) = reply(&dev.ep0(Ep0Op::Status, &[]).expect("EP0 Status")) else { panic!() };
    let Reply::ListProfiles(l) = reply(&dev.ep0(Ep0Op::ListProfiles(ListProfiles { first: 0 }), &[]).unwrap()) else {
        panic!()
    };
    note(&format!(
        "vpad: the channel on EP0: Hello (board {}, model {}), Status, ListProfiles ({} entries); no MS OS 2.0 set",
        h.board,
        h.model_id,
        l.entries.len()
    ));
}

/// What both channel tests check once the pad is up: the vendor
/// interface is as declared and no driver has it; then, with usbfs
/// access, the BOS and the MS OS 2.0 set, `Hello` and `Status` on EP0,
/// and on the vendor interface `Hello`, `GetSection(Model)` and a profile
/// written with `Begin`/`Put`/`Apply` and saved.
pub fn check_channel(usb: &Path, d: &padii_identity::Descriptors, test: &str) {
    use padii_config::*;
    use padii_proto::msg::*;

    let at = d.channel_interface().expect("the identity has the vendor interface") as u8;
    let count: usize = fs::read_to_string(usb.join("bNumInterfaces")).unwrap().trim().parse().unwrap();
    assert_eq!(count, d.interfaces.len(), "bNumInterfaces");
    let class = ["bInterfaceClass", "bInterfaceSubClass", "bInterfaceProtocol"].map(|a| interface_attr(usb, at, a));
    assert_eq!(class, ["ff", "70", "02"], "the vendor interface's class");
    assert_eq!(interface_driver(usb, at), None, "no kernel driver binds the vendor interface");
    note(&format!("vpad: interface {at} is the channel's (ff/70/02), no driver"));

    let Some(mut dev) = UsbDev::open(usb, test) else { return };
    // The BOS and the MS OS 2.0 set, as the firmware serves them.
    let mut bos = vec![0u8; 64];
    let got = dev.control(0x80, 0x06, 0x0F00, 0, &mut bos).expect("GET_DESCRIPTOR(BOS)");
    let mut want = [0u8; 64];
    let n = d.write_bos(&mut want).unwrap();
    assert_eq!(got, want[..n], "the BOS");
    let set = d.ms_os_20.unwrap();
    let mut buf = vec![0u8; set.len()];
    let got = dev
        .control(
            0xC0,
            padii_identity::channel::MS_OS_20_VENDOR_CODE,
            0,
            padii_identity::channel::MS_OS_20_DESCRIPTOR_INDEX,
            &mut buf,
        )
        .expect("the MS OS 2.0 set");
    assert_eq!(got, set, "the MS OS 2.0 set");

    // EP0: Hello and Status.
    let f = dev.ep0(Ep0Op::Hello(Hello { nonce: 0x0BAD }), &[]).expect("EP0 Hello");
    let Reply::Hello(h) = reply(&f) else { panic!("EP0 Hello: {f:02x?}") };
    assert_eq!((h.magic, h.major, h.nonce), (padii_proto::HELLO_MAGIC, padii_proto::MAJOR, 0x0BAD));
    assert!(h.capabilities.has(Cap::VendorInterface));
    let Reply::Status(s) = reply(&dev.ep0(Ep0Op::Status, &[]).expect("EP0 Status")) else { panic!() };
    let generation = s.config_gen;
    note(&format!("vpad: EP0 Hello: board {}, model {}, build {}", h.board, h.model_id, h.build_id));

    // The vendor interface: Hello, then requests with its token.
    dev.claim(at.into()).expect("claim the vendor interface");
    let ep_in = padii_identity::channel::EP_IN;
    let ep_out = padii_identity::channel::EP_OUT;
    let mut events = 0;
    let f = dev.request(ep_in, ep_out, Header::request(0, 0), &Request::Hello(Hello { nonce: 7 }), &mut events);
    let Reply::Hello(h) = reply(&f) else { panic!() };
    let token = h.token;
    let mut seq = 0u16;
    let mut ask = |req: &Request<'_>| {
        seq += 1;
        dev.request(ep_in, ep_out, Header::request(token, seq), req, &mut events)
    };

    // GetSection(Model): the model data, in parts.
    let mut model = vec![0u8; 4096];
    let mut r = padii_proto::SectionReader::new(SectionRef::Model, &mut model);
    let mut parts = 0;
    while let Some(g) = r.next() {
        let f = ask(&Request::GetSection(g));
        let Reply::GetSection(d) = reply(&f) else { panic!("GetSection(Model): {:?}", reply(&f)) };
        r.push(&d).unwrap();
        parts += 1;
    }
    let model_len = r.bytes().unwrap().len();
    assert!(model_len > 0);
    note(&format!("vpad: the model data: {model_len} bytes in {parts} parts"));

    // A profile in slot 2: Begin, Put, Apply, Save.
    let mut b = [0u8; MAX_SECTION_LEN];
    let p = ProfileRecord { schema: Some(SCHEMA_VERSION), socd: Some(SocdCode::Neutral), ..ProfileRecord::default() };
    let n = encode_section(&p, &mut b).unwrap();
    let profile = b[..n].to_vec();
    let m = ProfileMetaRecord { schema: Some(SCHEMA_VERSION), name: WireText::new("vpad"), enabled: Some(true) };
    let n = encode_section(&m, &mut b).unwrap();
    let meta = b[..n].to_vec();
    let done = |f: &[u8]| match reply(f) {
        Reply::Done { done, .. } => done,
        other => panic!("{other:?}"),
    };
    done(&ask(&Request::Begin(Begin { expect_config_gen: generation })));
    let mut all = Vec::new();
    for (s, bytes) in [(SectionRef::Profile(2), &profile), (SectionRef::ProfileMeta(2), &meta)] {
        for p in Put::chunks(s, bytes) {
            all.extend_from_slice(p.bytes);
            assert_eq!(done(&ask(&Request::Put(p))).staged, Some(all.len() as u16));
        }
    }
    done(&ask(&Request::Apply(Apply { len: all.len() as u32, crc: padii_proto::crc32(&all) })));
    done(&ask(&Request::Save(Save { force: None })));

    // EP0 reads what the vendor interface wrote.
    let Reply::ListProfiles(l) = reply(&dev.ep0(Ep0Op::ListProfiles(ListProfiles { first: 0 }), &[]).unwrap()) else {
        panic!()
    };
    let e = l.entries.iter().find(|e| e.slot == 2).expect("slot 2 listed");
    assert_eq!(e.name, WireText::new("vpad").unwrap());
    let Reply::Status(s) = reply(&dev.ep0(Ep0Op::Status, &[]).unwrap()) else { panic!() };
    assert_eq!(s.flags & status_flags::UNSAVED, 0, "saved");
    // The fields of 2026-10-28 come through EP0 too.
    assert_eq!((s.unsaved_profiles, s.unsaved_presets), (Some(0), Some(0)), "saved");
    assert!(s.next_mode.is_some() && s.default_mode.is_some() && s.channel_gen.is_some(), "{s:?}");
    note(&format!(
        "vpad: the channel: Hello, GetSection(Model) and Begin/Put/Apply/Save of slot 2 ({} bytes); {events} events pushed",
        all.len()
    ));
}
