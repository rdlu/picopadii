//! `/dev/raw-gadget` through ioctls.
//!
//! The numbers and structs come from the kernel uapi header
//! `include/uapi/linux/usb/raw_gadget.h`. The ioctl encoding is the
//! generic one (x86, Arm, RISC-V); a test checks it against values that
//! the C header gives on x86_64.

use crate::endpoints::UdcEp;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::path::Path;

/// The device node of the module.
pub const DEVICE: &str = "/dev/raw-gadget";

/// `UDC_NAME_LENGTH_MAX`.
const UDC_NAME_LENGTH_MAX: usize = 128;
/// `USB_RAW_EPS_NUM_MAX`.
const EPS_NUM_MAX: usize = 30;
/// `USB_RAW_EP_NAME_MAX`.
const EP_NAME_MAX: usize = 16;
/// The largest EP0 or endpoint transfer this tool makes.
const IO_MAX: usize = 1024;

/// `enum usb_device_speed`: `USB_SPEED_FULL`.
pub const SPEED_FULL: u8 = 2;

/// `enum usb_raw_event_type`.
pub mod event {
    pub const CONNECT: u32 = 1;
    pub const CONTROL: u32 = 2;
    pub const SUSPEND: u32 = 3;
    pub const RESUME: u32 = 4;
    pub const RESET: u32 = 5;
    pub const DISCONNECT: u32 = 6;
}

#[repr(C)]
struct Init {
    driver_name: [u8; UDC_NAME_LENGTH_MAX],
    device_name: [u8; UDC_NAME_LENGTH_MAX],
    speed: u8,
}

#[repr(C)]
struct RawEvent {
    kind: u32,
    length: u32,
    data: [u8; 64],
}

#[repr(C)]
struct EpIo {
    ep: u16,
    flags: u16,
    length: u32,
    data: [u8; IO_MAX],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct EpInfo {
    name: [u8; EP_NAME_MAX],
    addr: u32,
    /// A bit field: control, iso, bulk, int, dir in, dir out (bits 0 to 5).
    caps: u32,
    maxpacket_limit: u16,
    max_streams: u16,
    reserved: u32,
}

#[repr(C)]
struct EpsInfo {
    eps: [EpInfo; EPS_NUM_MAX],
}

const IOC_NONE: u32 = 0;
const IOC_WRITE: u32 = 1;
const IOC_READ: u32 = 2;

const fn ioc(dir: u32, nr: u32, size: usize) -> u32 {
    (dir << 30) | ((size as u32) << 16) | ((b'U' as u32) << 8) | nr
}

/// The size of the header of `struct usb_raw_ep_io` and `usb_raw_event`.
const HEADER: usize = 8;
/// `sizeof(struct usb_endpoint_descriptor)`: 7 bytes and the two audio ones.
const ENDPOINT_DESCRIPTOR: usize = 9;

pub const IOCTL_INIT: u32 = ioc(IOC_WRITE, 0, size_of::<Init>());
pub const IOCTL_RUN: u32 = ioc(IOC_NONE, 1, 0);
pub const IOCTL_EVENT_FETCH: u32 = ioc(IOC_READ, 2, HEADER);
pub const IOCTL_EP0_WRITE: u32 = ioc(IOC_WRITE, 3, HEADER);
pub const IOCTL_EP0_READ: u32 = ioc(IOC_READ | IOC_WRITE, 4, HEADER);
pub const IOCTL_EP_ENABLE: u32 = ioc(IOC_WRITE, 5, ENDPOINT_DESCRIPTOR);
pub const IOCTL_EP_DISABLE: u32 = ioc(IOC_WRITE, 6, 4);
pub const IOCTL_EP_WRITE: u32 = ioc(IOC_WRITE, 7, HEADER);
pub const IOCTL_EP_READ: u32 = ioc(IOC_READ | IOC_WRITE, 8, HEADER);
pub const IOCTL_CONFIGURE: u32 = ioc(IOC_NONE, 9, 0);
pub const IOCTL_VBUS_DRAW: u32 = ioc(IOC_WRITE, 10, 4);
pub const IOCTL_EPS_INFO: u32 = ioc(IOC_READ, 11, size_of::<EpsInfo>());
pub const IOCTL_EP0_STALL: u32 = ioc(IOC_NONE, 12, 0);

/// One event from `USB_RAW_IOCTL_EVENT_FETCH`.
#[derive(Clone, Debug)]
pub struct Event {
    pub kind: u32,
    /// The setup packet for [`event::CONTROL`], empty for the others.
    pub data: Vec<u8>,
}

/// An open `/dev/raw-gadget`. Each open is one gadget. The ioctls are
/// safe to call from several threads, as the kernel examples do.
pub struct RawGadget {
    file: File,
}

impl RawGadget {
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        Ok(Self { file })
    }

    fn ioctl<T>(&self, request: u32, arg: *mut T) -> io::Result<i32> {
        // SAFETY: each caller passes a pointer to a live `repr(C)` value
        // of the size that `request` encodes, or null for the ioctls that
        // take no argument.
        let r = unsafe { libc::ioctl(self.file.as_raw_fd(), request as libc::Ioctl, arg) };
        if r < 0 { Err(io::Error::last_os_error()) } else { Ok(r) }
    }

    fn ioctl_value(&self, request: u32, value: u32) -> io::Result<i32> {
        // SAFETY: these ioctls take their argument by value.
        let r = unsafe { libc::ioctl(self.file.as_raw_fd(), request as libc::Ioctl, value as libc::c_ulong) };
        if r < 0 { Err(io::Error::last_os_error()) } else { Ok(r) }
    }

    /// `USB_RAW_IOCTL_INIT`: binds to the UDC `driver` / `device` at `speed`.
    pub fn init(&self, driver: &str, device: &str, speed: u8) -> io::Result<()> {
        let mut init = Init { driver_name: [0; UDC_NAME_LENGTH_MAX], device_name: [0; UDC_NAME_LENGTH_MAX], speed };
        copy_name(&mut init.driver_name, driver)?;
        copy_name(&mut init.device_name, device)?;
        self.ioctl(IOCTL_INIT, &mut init).map(drop)
    }

    pub fn run(&self) -> io::Result<()> {
        self.ioctl::<u8>(IOCTL_RUN, std::ptr::null_mut()).map(drop)
    }

    /// Blocks until the next event.
    pub fn fetch_event(&self) -> io::Result<Event> {
        let mut e = RawEvent { kind: 0, length: 64, data: [0; 64] };
        self.ioctl(IOCTL_EVENT_FETCH, &mut e)?;
        let len = (e.length as usize).min(e.data.len());
        Ok(Event { kind: e.kind, data: e.data[..len].to_vec() })
    }

    /// Answers the pending IN control request with `data`. `w_length` is
    /// the setup's wLength: a reply shorter than it ends with a short
    /// packet, or with a zero-length packet when its length is a multiple
    /// of the packet size (USB 2.0 §8.5.3.2), as embassy-usb does on the
    /// pad. `USB_RAW_IO_FLAGS_ZERO` asks raw_gadget for that packet.
    pub fn ep0_write(&self, data: &[u8], w_length: u16) -> io::Result<usize> {
        let mut io = ep_io(0, data)?;
        if data.len() < usize::from(w_length) {
            io.flags = IO_FLAGS_ZERO;
        }
        self.ioctl(IOCTL_EP0_WRITE, &mut *io).map(|n| n as usize)
    }

    /// Answers the pending OUT control request: reads its data stage, or
    /// acks the status stage when `buf` is empty.
    pub fn ep0_read(&self, buf: &mut [u8]) -> io::Result<usize> {
        let mut io = ep_io(0, &vec![0; buf.len()])?;
        let n = self.ioctl(IOCTL_EP0_READ, &mut *io)? as usize;
        let n = n.min(buf.len());
        buf[..n].copy_from_slice(&io.data[..n]);
        Ok(n)
    }

    pub fn ep0_stall(&self) -> io::Result<()> {
        self.ioctl::<u8>(IOCTL_EP0_STALL, std::ptr::null_mut()).map(drop)
    }

    /// Enables the endpoint that the 7-byte `descriptor` describes and
    /// returns its handle.
    pub fn ep_enable(&self, descriptor: &[u8; 7]) -> io::Result<u32> {
        let mut d = [0u8; ENDPOINT_DESCRIPTOR];
        d[..7].copy_from_slice(descriptor);
        self.ioctl(IOCTL_EP_ENABLE, d.as_mut_ptr()).map(|h| h as u32)
    }

    pub fn ep_disable(&self, handle: u32) -> io::Result<()> {
        self.ioctl_value(IOCTL_EP_DISABLE, handle).map(drop)
    }

    /// Queues `data` on an IN endpoint and blocks until the host takes it.
    pub fn ep_write(&self, handle: u32, data: &[u8]) -> io::Result<usize> {
        let mut io = ep_io(handle, data)?;
        self.ioctl(IOCTL_EP_WRITE, &mut *io).map(|n| n as usize)
    }

    /// Blocks until the host sends a packet on an OUT endpoint.
    pub fn ep_read(&self, handle: u32, buf: &mut [u8]) -> io::Result<usize> {
        let mut io = ep_io(handle, &vec![0; buf.len()])?;
        let n = (self.ioctl(IOCTL_EP_READ, &mut *io)? as usize).min(buf.len());
        buf[..n].copy_from_slice(&io.data[..n]);
        Ok(n)
    }

    pub fn configure(&self) -> io::Result<()> {
        self.ioctl::<u8>(IOCTL_CONFIGURE, std::ptr::null_mut()).map(drop)
    }

    /// Sets the power limit, in 2 mA units (the `bMaxPower` scale).
    pub fn vbus_draw(&self, units_2ma: u32) -> io::Result<()> {
        self.ioctl_value(IOCTL_VBUS_DRAW, units_2ma).map(drop)
    }

    /// The non-control endpoints of the UDC. Valid after the connect event.
    pub fn eps_info(&self) -> io::Result<Vec<UdcEp>> {
        let blank =
            EpInfo { name: [0; EP_NAME_MAX], addr: 0, caps: 0, maxpacket_limit: 0, max_streams: 0, reserved: 0 };
        let mut info = Box::new(EpsInfo { eps: [blank; EPS_NUM_MAX] });
        let n = (self.ioctl(IOCTL_EPS_INFO, &mut *info)? as usize).min(EPS_NUM_MAX);
        Ok(info.eps[..n].iter().map(udc_ep).collect())
    }
}

fn copy_name(out: &mut [u8; UDC_NAME_LENGTH_MAX], name: &str) -> io::Result<()> {
    if name.len() >= UDC_NAME_LENGTH_MAX {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "UDC name too long"));
    }
    out[..name.len()].copy_from_slice(name.as_bytes());
    Ok(())
}

/// `USB_RAW_IO_FLAGS_ZERO` (linux/usb/raw_gadget.h): end the transfer
/// with a zero-length packet when its length is a multiple of the packet
/// size.
const IO_FLAGS_ZERO: u16 = 0x0001;

fn ep_io(handle: u32, data: &[u8]) -> io::Result<Box<EpIo>> {
    if data.len() > IO_MAX {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "transfer too long"));
    }
    let mut io = Box::new(EpIo { ep: handle as u16, flags: 0, length: data.len() as u32, data: [0; IO_MAX] });
    io.data[..data.len()].copy_from_slice(data);
    Ok(io)
}

fn udc_ep(e: &EpInfo) -> UdcEp {
    let len = e.name.iter().position(|&b| b == 0).unwrap_or(EP_NAME_MAX);
    let bit = |n: u32| e.caps & (1 << n) != 0;
    UdcEp {
        name: String::from_utf8_lossy(&e.name[..len]).into_owned(),
        addr: e.addr as u8,
        bulk: bit(2),
        interrupt: bit(3),
        dir_in: bit(4),
        dir_out: bit(5),
        max_packet: e.maxpacket_limit,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn struct_sizes_match_the_uapi_header() {
        assert_eq!(size_of::<Init>(), 257);
        assert_eq!(size_of::<EpInfo>(), 32);
        assert_eq!(size_of::<EpsInfo>(), 960);
        assert_eq!(std::mem::offset_of!(EpIo, data), HEADER);
        assert_eq!(std::mem::offset_of!(RawEvent, data), HEADER);
    }

    /// The values that `linux/usb/raw_gadget.h` gives on x86_64 (printed
    /// by a C program on the owner's machine, kernel 7.3).
    #[test]
    fn ioctl_numbers_match_the_uapi_header() {
        assert_eq!(IOCTL_INIT, 0x4101_5500);
        assert_eq!(IOCTL_RUN, 0x0000_5501);
        assert_eq!(IOCTL_EVENT_FETCH, 0x8008_5502);
        assert_eq!(IOCTL_EP0_WRITE, 0x4008_5503);
        assert_eq!(IOCTL_EP0_READ, 0xC008_5504);
        assert_eq!(IOCTL_EP_ENABLE, 0x4009_5505);
        assert_eq!(IOCTL_EP_DISABLE, 0x4004_5506);
        assert_eq!(IOCTL_EP_WRITE, 0x4008_5507);
        assert_eq!(IOCTL_EP_READ, 0xC008_5508);
        assert_eq!(IOCTL_CONFIGURE, 0x0000_5509);
        assert_eq!(IOCTL_VBUS_DRAW, 0x4004_550A);
        assert_eq!(IOCTL_EPS_INFO, 0x83C0_550B);
        assert_eq!(IOCTL_EP0_STALL, 0x0000_550C);
    }

    #[test]
    fn caps_bits_decode() {
        // `type_int = 1, dir_in = 1` is 0x18 in the C bit field.
        let mut e =
            EpInfo { name: [0; EP_NAME_MAX], addr: 5, caps: 0x18, maxpacket_limit: 64, max_streams: 0, reserved: 0 };
        e.name[..9].copy_from_slice(b"ep5in-int");
        let u = udc_ep(&e);
        assert_eq!(u.name, "ep5in-int");
        assert!(u.interrupt && u.dir_in && !u.bulk && !u.dir_out);
    }
}
