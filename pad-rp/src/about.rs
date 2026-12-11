//! The data of the menu's Stats and Credits pages (owner, 2026-11-03
//! as one About page, split 2026-11-10; design §6.8.3) that is not read
//! from the pad: the main libraries of the firmware and the thanks (the
//! Credits page), and the text of the uptime, the board's ID, the wake
//! counters (`wake.rs`) and the memory rows (`memory.rs`; the Stats
//! page).
//! `padii_screen::menu::about` draws the pages; `screen.rs` gathers the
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
use padii_screen::Credit;

/// The main libraries of the firmware, by importance: the embassy
/// crates, the drawing, the data structures, the CBOR coding, the
/// Cortex-M support, the logging, the LEDs. Not every crate of the
/// build: `docs/credits.md` lists those.
pub const CODE: [Credit<'static>; 14] = [
    lib("embassy-executor", "0.10.0", "MIT OR Apache-2.0", ""),
    // Every embassy crate comes from one commit of embassy's git main
    // (2026-12-11, pad-rp/Cargo.toml): no embassy-rp release has the USB
    // driver of embassy-usb 0.7 yet.
    lib("embassy-rp", "0.10.0", "MIT OR Apache-2.0", "git main"),
    lib("embassy-usb", "0.7.0", "MIT OR Apache-2.0", ""),
    lib("embassy-time", "0.5.2", "MIT OR Apache-2.0", ""),
    lib("embassy-sync", "0.9.0", "MIT OR Apache-2.0", ""),
    lib("embassy-futures", "0.1.2", "MIT OR Apache-2.0", ""),
    // A copy that accepts az 1.3 (vendor/embedded-graphics, 2026-12-11).
    lib("embedded-graphics", "0.8.2", "MIT OR Apache-2.0", "patched copy"),
    lib("heapless", "0.9.4", "MIT OR Apache-2.0", ""),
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
/// [`padii_screen::menu::about::UPTIME_MAX`].
pub fn uptime_text(ms: u64) -> String<10> {
    let s = ms / 1000;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    let mut t = String::new();
    if h > 9999 {
        t.push_str(padii_screen::menu::about::UPTIME_MAX).unwrap_or_default();
    } else {
        write!(t, "{h}:{m:02}:{s:02}").unwrap_or_default();
    }
    t
}

/// A wake count: the number up to
/// [`padii_screen::menu::about::COUNT_SHOWN`], then
/// [`padii_screen::menu::about::COUNT_MAX`] (`999+`).
pub fn count_text(n: u32) -> String<4> {
    use padii_screen::menu::about::{COUNT_MAX, COUNT_SHOWN};
    let mut t = String::new();
    if n > COUNT_SHOWN {
        t.push_str(COUNT_MAX).unwrap_or_default();
    } else {
        write!(t, "{n}").unwrap_or_default();
    }
    t
}

/// Two wake counts as `a/b`: the `Sleep` row (the suspends, the host's
/// resumes) and the `Signal` row (the resume signals sent, refused).
pub fn pair_text(a: u32, b: u32) -> String<9> {
    let mut t = String::new();
    write!(t, "{}/{}", count_text(a), count_text(b)).unwrap_or_default();
    t
}

/// The `Wakeup` row: the host's enable now and its enable requests,
/// `On 2` or `Off 0`.
pub fn wakeup_text(enabled: bool, enables: u32) -> String<8> {
    use padii_screen::menu::about::{WAKEUP_OFF, WAKEUP_ON};
    let mut t = String::new();
    let word = if enabled { WAKEUP_ON } else { WAKEUP_OFF };
    write!(t, "{word} {}", count_text(enables)).unwrap_or_default();
    t
}

/// A memory row's value (2026-11-13): `used/size KB`, the used KB with
/// one decimal below 100 KB (`31.2/56 KB`), else whole (`608/1760 KB`);
/// the size whole. Each is rounded and at most 9999 KB, so the text is
/// at most 12 bytes (`padii_screen::menu::about::PROGRAM_FIT`).
pub fn kb_text(used: u32, size: u32) -> String<12> {
    const MAX: u32 = 9999 * 1024;
    let mut t = String::new();
    let tenths = (used.min(MAX) * 10 + 512) / 1024;
    let size = (size.min(MAX) + 512) / 1024;
    if tenths < 1000 {
        write!(t, "{}.{}/{size} KB", tenths / 10, tenths % 10).unwrap_or_default();
    } else {
        write!(t, "{}/{size} KB", (used.min(MAX) + 512) / 1024).unwrap_or_default();
    }
    t
}

/// [`kb_text`], or `?` (`STORAGE_UNKNOWN`) when the pad does not know the
/// use: `use_` is the used bytes and the size.
pub fn kb_or_unknown(use_: Option<(u32, u32)>) -> String<12> {
    match use_ {
        Some((used, size)) => kb_text(used, size),
        None => {
            let mut t = String::new();
            t.push_str(padii_screen::menu::about::STORAGE_UNKNOWN).unwrap_or_default();
            t
        }
    }
}

/// The settings storage's use (2026-11-10): the KB of the live records
/// with one decimal and the KB that the map holds, `31.2/56 KB`; `?`
/// when the store does not know it. `use_`: the used bytes and the
/// capacity (`padii_store::Usage`). Each is clamped to 99 999 bytes, so the
/// text fits `STORAGE_FIT`; the map holds at most 57 316 bytes.
pub fn storage_text(use_: Option<(u32, u32)>) -> String<12> {
    kb_or_unknown(use_.map(|(used, capacity)| (used.min(99_999), capacity.min(99_999))))
}

/// The capture row (2026-11-13): `recording` while this boot's capture
/// is not on the flash yet; else the saved log's size against the area
/// (`4.8/32 KB`); else `armed` when the next plug-in records; else
/// `empty`.
pub fn capture_text(recording: bool, saved: u32, armed: bool, area: u32) -> String<12> {
    use padii_screen::menu::about::{CAPTURE_ARMED, CAPTURE_EMPTY, CAPTURE_RECORDING};
    let word = if recording {
        CAPTURE_RECORDING
    } else if saved > 0 {
        return kb_text(saved, area);
    } else if armed {
        CAPTURE_ARMED
    } else {
        CAPTURE_EMPTY
    };
    let mut t = String::new();
    t.push_str(word).unwrap_or_default();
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
