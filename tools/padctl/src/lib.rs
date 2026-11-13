//! padctl: the control channel on EP0 from a Linux host (design §8.10,
//! §8.11), for what a flash round and the owner need: `Hello`, `Status`,
//! `Restart` and `Restart { into: Bootsel }`, `SetMode`, the global settings, a
//! profile's LED fields and the custom LED presets (`GetSection`,
//! `Begin`/`Put`/`Apply`, `Save`, `Revert`, `ListLedPresets`, `ListChoices`,
//! `ClearLedPreset`).
//!
//! - [`global`]: the Global record's fields by name, the edits, and the
//!   `get global` / `set global` flows; the write-and-save step that
//!   every `set` shares.
//! - [`profile`]: a profile slot's fields, and `get profile` /
//!   `set profile` (the LED fields, the rumble effect, colour, blink by
//!   and speed).
//! - `choices`: the pad's choice lists (`ListChoices`, 2026-10-29), in
//!   [`leds`].
//! - [`preset`]: the custom LED presets: `list`, `get`, `put`, `clear`.
//! - [`game`]: the game slot: `put`, `get`, `clear` (for a hardware
//!   round; gamepadii is the real client).
//! - [`leds`]: the LED values as text, both ways.
//! - [`config_backup`]: `backup` and `restore`, the config backup as a
//!   file (padii-client reads, writes and checks it).
//! - [`secret`]: the XSM3 key file and the secret's status as text
//!   (`padctl xsm3`, 2026-11-04).
//! - [`status`]: `Status` as text (the unsaved sections, the next mode).
//! - [`host`]: the host port's record as text (`padctl host`, 2026-11-06).
//! - [`capture`]: the capture log as text (`padctl capture`, 2026-11-11).
//! - [`find`]: the candidates in sysfs by VID:PID, and the inputs of the
//!   probe policy (the vendor interface; in XInput the serial number
//!   mark).
//! - [`usbfs`]: the transport, control transfers on `/dev/bus/usb/BBB/DDD`.
//!
//! The EP0 flow (`Hello`, Submit and Collect, the section read and write)
//! and the probe policy are padii-client's; padctl keeps sysfs, usbfs, the
//! command line and the text. All the encoding is padii-proto's, the
//! validation padii-config's.

pub mod capture;
pub mod config_backup;
pub mod events;
pub mod find;
pub mod game;
pub mod global;
pub mod host;
pub mod host_switch;
pub mod images;
pub mod key_colours;
pub mod leds;
pub mod macros;
pub mod preset;
pub mod profile;
pub mod secret;
pub mod status;
pub mod usbfs;
pub mod variant;
