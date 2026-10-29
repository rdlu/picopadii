//! padctl: the control channel on EP0 from a Linux host (design §8.10,
//! §8.11), for what a flash round and the owner need: `Hello`, `Status`,
//! `Restart` and `Restart { into: Bootsel }`, `SetMode`, the global settings, a
//! profile's LED fields and the custom LED presets (`GetSection`,
//! `Begin`/`Put`/`Apply`, `Save`, `Revert`, `ListLedPresets`,
//! `ClearLedPreset`).
//!
//! - [`client`]: the requests and the replies over any EP0 transport (a
//!   trait, so the tests run on recorded frames with no hardware).
//! - [`global`]: the Global record's fields by name, the edits, and the
//!   `get global` / `set global` flows; the write-and-save step that
//!   every `set` shares.
//! - [`profile`]: a profile slot's fields, and `get profile` /
//!   `set profile` (`leds`, `rumble_leds`, `rumble_speed`).
//! - [`preset`]: the custom LED presets: `list`, `get`, `put`, `clear`.
//! - [`leds`]: the LED values as text, both ways.
//! - [`status`]: `Status` as text (the unsaved sections, the next mode).
//! - [`find`]: the candidates in sysfs by VID:PID, and the passive
//!   signature of the PC identities (the vendor interface; in XInput the
//!   serial number mark).
//! - [`usbfs`]: the transport, control transfers on `/dev/bus/usb/BBB/DDD`.
//!
//! All the encoding is pad-proto's, the validation pad-config's.

pub mod client;
pub mod find;
pub mod global;
pub mod leds;
pub mod preset;
pub mod profile;
pub mod status;
pub mod usbfs;
