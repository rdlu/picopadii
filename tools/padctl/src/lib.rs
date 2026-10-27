//! padctl: the control channel on EP0 from a Linux host (design §8.10,
//! §8.11), for the few things a flash round needs: `Hello`, `Status`,
//! `Restart` and `Restart { into: Bootsel }`.
//!
//! - [`client`]: the requests and the replies over any EP0 transport (a
//!   trait, so the tests run on recorded frames with no hardware).
//! - [`find`]: the candidates in sysfs by VID:PID, and the passive
//!   signature of the PC identities (the vendor interface).
//! - [`usbfs`]: the transport, control transfers on `/dev/bus/usb/BBB/DDD`.
//!
//! All the encoding is pad-proto's.

pub mod client;
pub mod find;
pub mod usbfs;
