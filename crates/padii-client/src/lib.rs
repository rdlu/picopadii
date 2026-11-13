//! The host client of the control channel (design §8.10, §8.11): the
//! requests and the replies over any EP0 transport, and the probe policy
//! that decides which device gets a request. Every host tool uses it, so
//! the EP0 flow is written one time.
//!
//! - [`transport`]: the [`Ep0`] trait (blocking control transfers) and
//!   its error, [`TransportError`].
//! - [`client`]: [`Client`]: `Hello`, `Status`, Submit and Collect with
//!   the header match, the restart, the factory reset, the section read
//!   and write, `Save`, `Revert`, `SetMode` and the LED presets.
//! - [`error`]: [`ClientError`], with a stable kind for each failure.
//! - [`probe`]: [`verdict`], the probe policy (the passive signature of
//!   §8.11) as a pure function of what the host reads before a request.
//! - [`backup`]: the config backup file ([`Backup`]): every config
//!   section in one CBOR file, with the model and the config hash
//!   (design §8.12). Its spec is `config-backup.cddl`.
//! - [`restore`]: [`Client::backup`] and [`Client::restore`]: read the
//!   config into a [`Backup`], write one back and check it.
//! - [`images`]: the game screen's sections (2026-11-06): read, write,
//!   and the last step of a restore.
//!
//! **The rules of this crate.** std, but small: no CLI parsing, no
//! printing, no C library. All the calls are blocking and need no async
//! runtime. A transport that is `Send` makes a `Send` [`Client`], so a GUI
//! can run it on a worker thread. The host finds the device and opens it;
//! this crate does not read sysfs or a USB library's descriptors.
//!
//! **The events (planned, not built).** In the PC identities the pad also
//! pushes events on the vendor interface's interrupt endpoint (§8.5). A
//! second trait will read them, next to [`Ep0`] and not part of it:
//!
//! ```text
//! /// The interrupt IN endpoint of the vendor interface: the frames that
//! /// the pad pushes (events, and the replies to requests sent there).
//! pub trait Events {
//!     /// The next pushed frame, or `TransportError::Timeout`.
//!     fn next_frame(&mut self, timeout: Duration) -> Result<Vec<u8>, TransportError>;
//! }
//! ```
//!
//! It uses the same [`TransportError`]. The identities with no vendor
//! interface (XInput, the console identity) have no pushed events; there
//! a host polls `Status`.

#![warn(clippy::unwrap_used)]

pub mod backup;
pub mod client;
pub mod error;
pub mod images;
pub mod macros;
pub mod probe;
pub mod restore;
pub mod secret;
pub mod transport;
pub mod variants;

pub use backup::{Backup, FileError, Section, config_hash};

#[cfg(not(target_arch = "wasm32"))]
pub use client::random_u16;
pub use client::{
    COLLECT_TRIES, CaptureState, Client, Collected, PadInfo, Restarted, SectionBytes, TRIES, done_of, mode_name,
    parse_collected, parse_hello, parse_status, restart_frame, setup_in, setup_submit,
};
pub use error::{ClientError, NotOurs, ProtocolError};
pub use probe::{Identity, LeaveAlone, Verdict, verdict};
pub use restore::{FlashState, Progress, RestoreError, RestoreOptions, Restored};
pub use transport::{Ep0, TransportError};
