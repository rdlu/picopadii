//! The EP0 transport: what a host gives the [`Client`](crate::Client).

use padii_proto::ep0::Setup;
use std::error::Error;
use std::fmt;

/// Why a control transfer failed. The host's USB layer maps its own
/// errors to these: usbfs maps `EPIPE` to [`Stall`](Self::Stall),
/// `ETIMEDOUT` to [`Timeout`](Self::Timeout) and `ENODEV` to
/// [`Disconnected`](Self::Disconnected); nusb has its own stall error.
/// Each rule of the channel that depends on a stall uses
/// [`Stall`](Self::Stall).
#[derive(Debug)]
pub enum TransportError {
    /// The device stalled the request. On the channel: an unknown request
    /// (not this firmware), or a refused Submit (`Status.last_result`
    /// says why).
    Stall,
    /// The device did not complete the transfer in time.
    Timeout,
    /// The device is not on the bus any more (a restart, an unplug).
    Disconnected,
    /// Any other failure of the host's USB layer.
    Other(Box<dyn Error + Send + Sync>),
}

impl TransportError {
    /// A stable name for each kind, for a host that reports errors as
    /// data (JSON).
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Stall => "stall",
            Self::Timeout => "timeout",
            Self::Disconnected => "disconnected",
            Self::Other(_) => "other",
        }
    }
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stall => f.write_str("the device stalled the request"),
            Self::Timeout => f.write_str("the transfer timed out"),
            Self::Disconnected => f.write_str("the device is not on the bus"),
            Self::Other(e) => write!(f, "{e}"),
        }
    }
}

impl Error for TransportError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Other(e) => Some(e.as_ref()),
            Self::Stall | Self::Timeout | Self::Disconnected => None,
        }
    }
}

/// An EP0 transport: blocking control transfers to one device. A host
/// implements it on its USB layer (usbfs, nusb, libusb); a test
/// implements it on recorded frames.
pub trait Ep0 {
    /// A vendor IN request: the bytes the device sent (at most
    /// `setup.length`).
    fn control_in(&mut self, setup: Setup) -> Result<Vec<u8>, TransportError>;
    /// A vendor OUT request with `data` (`setup.length` is its length).
    fn control_out(&mut self, setup: Setup, data: &[u8]) -> Result<(), TransportError>;
    /// Wait a moment before asking again (a Pending reply, `300 Busy`).
    ///
    /// On `wasm32` the default does not wait: a browser has no
    /// `thread::sleep` (it panics). A web host overrides it, for example
    /// with `Atomics.wait` in a Web Worker.
    fn pause(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}
