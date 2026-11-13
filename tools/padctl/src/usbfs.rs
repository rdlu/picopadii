//! Control transfers through usbfs (`/dev/bus/usb/BBB/DDD`), as libusb
//! does them, with no library.
//!
//! **No interface is claimed and no driver is detached.** A vendor
//! request (`bmRequestType` type bits `0x40`) to the device is passed by
//! the kernel's `check_ctrlrecip()` (drivers/usb/core/devio.c) before any
//! interface check: only standard and class requests addressed to an
//! interface or an endpoint make usbfs claim that interface (which would
//! fail while xpad or usbhid has it). So `USBDEVFS_CONTROL` with the
//! channel's `0xC0`/`0x40` requests leaves xpad on interface 0, and
//! usbhid on the HID identities, bound and running; opening the node does
//! not touch them either. `tools/crash.py` relies on the same rule.

use padii_client::{Ep0, TransportError};
use padii_proto::ep0::Setup;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};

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

// linux/usbdevice_fs.h: _IOWR('U', 0, struct usbdevfs_ctrltransfer), 24
// bytes on a 64-bit host.
const USBDEVFS_CONTROL: libc::c_ulong = 0xC018_5500;
const _: () = assert!(size_of::<CtrlTransfer>() == 24);

const TIMEOUT_MS: u32 = 1000;

/// A device's usbfs node, open for control transfers.
pub struct UsbDev {
    f: File,
    pub node: PathBuf,
}

impl UsbDev {
    pub fn open(node: &Path) -> io::Result<Self> {
        let f = OpenOptions::new().read(true).write(true).open(node)?;
        Ok(Self { f, node: node.to_path_buf() })
    }

    fn control(&self, s: Setup, data: &mut [u8]) -> io::Result<usize> {
        assert!(data.len() >= s.length as usize);
        let mut t = CtrlTransfer {
            request_type: s.request_type,
            request: s.request,
            value: s.value,
            index: s.index,
            length: s.length,
            timeout_ms: TIMEOUT_MS,
            data: data.as_mut_ptr().cast(),
        };
        // SAFETY: `t` points at `data`, at least `length` bytes, which
        // outlives the call.
        let r = unsafe { libc::ioctl(self.f.as_raw_fd(), USBDEVFS_CONTROL, &mut t) };
        if r < 0 { Err(io::Error::last_os_error()) } else { Ok(r as usize) }
    }
}

/// The usbfs error as padii-client's: `EPIPE` is a stall, `ETIMEDOUT` the
/// timeout, `ENODEV` a device that left the bus; anything else is
/// [`TransportError::Other`].
pub fn transport_error(e: io::Error) -> TransportError {
    match e.raw_os_error() {
        Some(libc::EPIPE) => TransportError::Stall,
        Some(libc::ETIMEDOUT) => TransportError::Timeout,
        Some(libc::ENODEV) => TransportError::Disconnected,
        _ => TransportError::Other(Box::new(e)),
    }
}

impl Ep0 for UsbDev {
    fn control_in(&mut self, setup: Setup) -> Result<Vec<u8>, TransportError> {
        let mut buf = vec![0u8; setup.length as usize];
        let n = self.control(setup, &mut buf).map_err(transport_error)?;
        buf.truncate(n);
        Ok(buf)
    }

    fn control_out(&mut self, setup: Setup, data: &[u8]) -> Result<(), TransportError> {
        let mut buf = data.to_vec();
        self.control(setup, &mut buf).map_err(transport_error)?;
        Ok(())
    }
}
