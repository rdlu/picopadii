//! The data of the menu's About page (owner, 2026-11-03; design §6.8.3)
//! that is not read from the pad: the main libraries of the firmware,
//! the thanks, and the text of the uptime and the board's ID.
//! `pad_screen::menu::about` draws the page; `screen.rs` gathers the
//! values.
//!
//! [`CODE`] is the one list of the main libraries. A host test
//! (`host-tests/tests/about.rs`) checks each name and version against
//! `pad-rp/Cargo.lock`, and `tools/credits.py --check` checks each
//! licence against `cargo metadata`, so the list cannot go stale.
//! `docs/credits.md` has the same list and every crate of the build.
//!
//! Pure: no hardware types. The host tests include this file.

use core::fmt::Write as _;
use heapless::String;
use pad_screen::Credit;

/// The main libraries of the firmware, by importance: the embassy
/// crates, the drawing, the data structures, the CBOR coding, the
/// Cortex-M support, the logging, the LEDs. Not every crate of the
/// build: `docs/credits.md` lists those.
pub const CODE: [Credit<'static>; 14] = [
    lib("embassy-executor", "0.10.0", "MIT OR Apache-2.0", ""),
    // The firmware builds a copy with one fix (pad-rp/vendor/embassy-rp).
    lib("embassy-rp", "0.10.0", "MIT OR Apache-2.0", "patched copy"),
    lib("embassy-usb", "0.6.0", "MIT OR Apache-2.0", ""),
    lib("embassy-time", "0.5.1", "MIT OR Apache-2.0", ""),
    lib("embassy-sync", "0.8.0", "MIT OR Apache-2.0", ""),
    lib("embassy-futures", "0.1.2", "MIT OR Apache-2.0", ""),
    lib("embedded-graphics", "0.8.2", "MIT OR Apache-2.0", ""),
    lib("heapless", "0.9.3", "MIT OR Apache-2.0", ""),
    lib("minicbor", "2.3.1", "BlueOak-1.0.0", ""),
    lib("cortex-m", "0.7.10", "MIT OR Apache-2.0", ""),
    lib("cortex-m-rt", "0.7.7", "MIT OR Apache-2.0", ""),
    lib("defmt", "1.2.0", "MIT OR Apache-2.0", ""),
    lib("portable-atomic", "1.15.0", "Apache-2.0 OR MIT", ""),
    lib("smart-leds", "0.4.0", "MIT OR Apache-2.0", ""),
];

const fn lib(name: &'static str, version: &'static str, licence: &'static str, note: &'static str) -> Credit<'static> {
    Credit { name, version, licence, note }
}

/// The thanks (owner, 2026-11-03: "also special thanks to gp2040-ce that
/// was the inspiration"). No code of GP2040-CE is in the firmware: it is
/// the idea, and a reference for what consoles expect.
pub const THANKS: [&str; 1] = ["GP2040-CE, the inspiration"];

/// The uptime as `h:mm:ss` (`0:04:09`, `27:00:00`), at most
/// [`pad_screen::menu::about::UPTIME_MAX`].
pub fn uptime_text(ms: u64) -> String<10> {
    let s = ms / 1000;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    let mut t = String::new();
    if h > 9999 {
        t.push_str(pad_screen::menu::about::UPTIME_MAX).unwrap_or_default();
    } else {
        write!(t, "{h}:{m:02}:{s:02}").unwrap_or_default();
    }
    t
}

/// The board's unique ID as 16 lower-case hex digits, as `padctl hello`
/// prints `uid`.
pub fn uid_text(uid: &[u8; 8]) -> String<16> {
    let mut t = String::new();
    for b in uid {
        write!(t, "{b:02x}").unwrap_or_default();
    }
    t
}
