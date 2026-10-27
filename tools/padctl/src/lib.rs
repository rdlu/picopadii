//! padctl: the control channel on EP0 from a Linux host (design §8.10,
//! §8.11), for what a flash round and the owner need: `Hello`, `Status`,
//! `Restart` and `Restart { into: Bootsel }`, and the global settings
//! (`GetSection`, `Begin`/`Put`/`Apply`, `Save`, `Revert`).
//!
//! - [`client`]: the requests and the replies over any EP0 transport (a
//!   trait, so the tests run on recorded frames with no hardware).
//! - [`global`]: the Global record's fields by name, the edits, and the
//!   `get global` / `set global` flows.
//! - [`find`]: the candidates in sysfs by VID:PID, and the passive
//!   signature of the PC identities (the vendor interface; in XInput the
//!   serial number mark).
//! - [`usbfs`]: the transport, control transfers on `/dev/bus/usb/BBB/DDD`.
//!
//! All the encoding is pad-proto's, the validation pad-config's.

pub mod client;
pub mod find;
pub mod global;
pub mod usbfs;
