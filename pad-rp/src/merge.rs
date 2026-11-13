//! The merge (owner, 2026-11-13; M6 part 3 step 3, design §10.3.8): the
//! added controller's input joins the pad's keys in the pad's own mode.
//!
//! **The handoff** (core 1 → core 0, a [`SeqLock`] as the relay's). Core
//! 1's host task decodes and calibrates each full report of a streaming
//! controller once, and writes a [`Record`] to [`RECORD`]: the logical
//! buttons by position, the D-pad, the four calibrated stick axes, the
//! three IMU samples as they came, and the time in µs (the timer's low
//! word: core 0 compares it with its pass time, with no division). 56
//! bytes. Core 0 reads only the newest record, and only when it changed ([`Reader::poll`]):
//! a torn read keeps the last good copy, and core 0 never waits.
//!
//! **The drop.** A record [`FRESH_US`] (the relay's [`FRESH_MS`]) old or
//! older is no input: no buttons, the sticks of the pad, no IMU. A
//! detach clears the record. The pad's keys keep working.
//!
//! **The rumble back** (core 0 → core 1, the relay's
//! [`RUMBLE`](crate::relay::RUMBLE)). While the merge runs, core 0 puts the
//! host's rumble there: in the Switch Pro mode the host's 8 bytes, in the
//! other modes the two levels through `switch_pro::rumble_bytes`
//! ([`host_rumble`]). Core 1 sends them to the controller while the
//! profile's `added_rumble` is on ([`for_controller`]), else neutral.
//!
//! **What does not merge.** The macros never play while `added` is merge
//! (decision of 2026-11-10). A capture boot does not merge (owner,
//! 2026-11-12, [`set_capture_boot`]): so the merge needs no RAM of the
//! capture log. The learn mode does not merge.
//!
//! Pure: no hardware types. The host tests include this file.

// The default build has no host port: core 1's writers are not used, and
// core 0's read is one `cfg!` that folds to "no input".
#![cfg_attr(
    not(feature = "host-port"),
    allow(dead_code, reason = "the default build has no host port: the merge never runs")
)]

use crate::relay::{self, FRESH_MS, SeqLock};
use core::sync::atomic::{AtomicBool, Ordering};
use padii_config::Added as AddedSetting;
use padii_core::merge::Added;
use padii_core::{Buttons, Dpad};
use padii_identity::switch_pro::{IMU_LEN, NEUTRAL_RUMBLE, decode, rumble_bytes};

/// The IMU block's first byte in a full report.
pub const IMU_FROM: usize = decode::IMU_AT;

/// The record's words: buttons, D-pad and flags, two words of sticks, the
/// IMU (9 words), the time in ms.
const WORDS: usize = 14;
const IMU_WORDS: usize = IMU_LEN / 4;
const IMU_AT: usize = 4;
const TIME_AT: usize = IMU_AT + IMU_WORDS;
/// Word 1, bit 8: the record holds input (clear: no controller).
const VALID: u32 = 1 << 8;
/// A record this old or older (µs) is no input: the relay's rule.
pub const FRESH_US: u32 = FRESH_MS * 1000;

/// The decoded input of one full report, as core 0 reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Record {
    /// Goes up by two with each write.
    pub seq: u32,
    pub added: Added,
    /// Bytes 13 to 48 of the controller's full report, as they came.
    pub imu: [u8; IMU_LEN],
    /// When it came: the timer's low word in µs (it wraps).
    pub time_us: u32,
}

/// The controller's last decoded input (core 1 writes).
pub struct MergeBox(SeqLock<WORDS>);

impl Default for MergeBox {
    fn default() -> Self {
        Self::new()
    }
}

const fn pair(a: i16, b: i16) -> u32 {
    a.cast_unsigned() as u32 | (b.cast_unsigned() as u32) << 16
}

#[allow(clippy::cast_possible_truncation, reason = "the low and the high half of the word")]
const fn unpair(w: u32) -> [i16; 2] {
    [(w as u16).cast_signed(), ((w >> 16) as u16).cast_signed()]
}

impl MergeBox {
    pub const fn new() -> Self {
        Self(SeqLock::new())
    }

    /// Core 1: a full report came at `now_us` with input `a` and the IMU
    /// block `imu` (bytes 13 to 48 of the report; a shorter one is padded
    /// with zeros).
    pub fn put(&self, a: &Added, imu: &[u8], now_us: u32) {
        let mut w = [0u32; WORDS];
        w[0] = a.buttons.0;
        w[1] = u32::from(a.dpad.0) | VALID;
        w[2] = pair(a.left[0], a.left[1]);
        w[3] = pair(a.right[0], a.right[1]);
        for (i, o) in w[IMU_AT..TIME_AT].iter_mut().enumerate() {
            let mut b = [0u8; 4];
            for (j, x) in b.iter_mut().enumerate() {
                *x = imu.get(4 * i + j).copied().unwrap_or(0);
            }
            *o = u32::from_le_bytes(b);
        }
        w[TIME_AT] = now_us;
        self.0.write(&w);
    }

    /// Core 1: no input any more (a detach, a new device).
    pub fn clear(&self, now_us: u32) {
        let mut w = [0u32; WORDS];
        w[TIME_AT] = now_us;
        self.0.write(&w);
    }

    /// The last record: `Some(None)`: no input; `None`: a torn read.
    pub fn get(&self) -> Option<Option<Record>> {
        let (seq, w) = self.0.read()?;
        if w[1] & VALID == 0 {
            return Some(None);
        }
        let mut imu = [0u8; IMU_LEN];
        for (o, word) in imu.chunks_mut(4).zip(&w[IMU_AT..TIME_AT]) {
            o.copy_from_slice(&word.to_le_bytes());
        }
        #[allow(clippy::cast_possible_truncation, reason = "the D-pad is the low byte")]
        let dpad = Dpad(w[1] as u8);
        let added = Added { buttons: Buttons(w[0]), dpad, left: unpair(w[2]), right: unpair(w[3]) };
        Some(Some(Record { seq, added, imu, time_us: w[TIME_AT] }))
    }

    /// The seqlock, for the tests of a torn read.
    #[allow(dead_code, reason = "the host tests of a torn read")]
    pub const fn lock(&self) -> &SeqLock<WORDS> {
        &self.0
    }
}

/// Core 0's view of [`RECORD`]: the last good copy.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reader {
    last: Option<Record>,
    /// The sequence number of the last good read. Odd at the start: a
    /// written record's number is even, so the first poll reads.
    seen: u32,
}

impl Default for Reader {
    fn default() -> Self {
        Self::new()
    }
}

impl Reader {
    pub const fn new() -> Self {
        Self { last: None, seen: 1 }
    }

    /// Core 0, at each pass: the record that counts at `now_us`. It reads
    /// `b` only when its sequence number changed since the last good read;
    /// otherwise it keeps its copy (one load, no copy). The merge round
    /// (2026-11-13) measured a pass mean of 21.5 µs with a full read at
    /// each pass, against 14 µs with no merge.
    #[inline]
    pub fn poll(&mut self, b: &MergeBox, now_us: u32) -> Option<&Record> {
        let s = b.0.seq();
        let got = if s == self.seen { None } else { b.get() };
        if got.is_some() {
            // A write between the two loads gives a newer record with the
            // older number: the next poll reads it again, which is safe.
            self.seen = s;
        }
        self.read(got, now_us)
    }

    /// The record that counts at `now_us` (the timer's low word), from the
    /// read `got` (`None`: a torn read, so the last good copy): `None` when
    /// there is none or it is [`FRESH_US`] old or older (the drop).
    pub fn read(&mut self, got: Option<Option<Record>>, now_us: u32) -> Option<&Record> {
        if let Some(r) = got {
            self.last = r;
        }
        self.last.as_ref().filter(|r| now_us.wrapping_sub(r.time_us) < FRESH_US)
    }
}

/// The controller's input for the merge from a full report's buttons
/// (bytes 3 to 5) and its calibrated sticks (left X, Y, right X, Y): the
/// buttons by position ([`decode::logical`]).
pub fn added_of(buttons: u32, sticks: [i16; 4]) -> Added {
    let (buttons, dpad) = decode::logical(buttons);
    Added { buttons, dpad, left: [sticks[0], sticks[1]], right: [sticks[2], sticks[3]] }
}

// --- the statics ---------------------------------------------------------------

/// The controller's last decoded input (core 1 writes, core 0 reads).
pub static RECORD: MergeBox = MergeBox::new();
/// The running profile's `added_rumble` (core 0 writes it with each new
/// runtime; core 1 reads it).
static RUMBLE_BACK: AtomicBool = AtomicBool::new(true);
/// This boot captures (`main`, once before core 1 starts).
static CAPTURE_BOOT: AtomicBool = AtomicBool::new(false);

/// The merge runs: the host-port build, the global `added` is merge, and
/// this boot does not capture.
pub fn runs() -> bool {
    cfg!(feature = "host-port") && relay::added() == AddedSetting::Merge && !CAPTURE_BOOT.load(Ordering::Relaxed)
}

/// `main`, before core 1 starts: this boot captures, so it does not merge
/// (owner, 2026-11-12).
pub fn set_capture_boot() {
    CAPTURE_BOOT.store(true, Ordering::Relaxed);
}

/// Core 0, with each new runtime: the profile's `added_rumble`.
pub fn set_rumble_back(on: bool) {
    RUMBLE_BACK.store(on, Ordering::Relaxed);
}

/// Core 0: the host's rumble levels (0–255, left and right) in a mode
/// other than the Switch Pro, for the controller while the merge runs.
pub fn host_rumble(levels: (u8, u8)) {
    if runs() {
        relay::RUMBLE.put(rumble_bytes(step_of(levels.0), step_of(levels.1)));
    }
}

/// A level 0–255 as an amplitude step 0–100 (rounded; 0 stays 0).
pub fn step_of(level: u8) -> u8 {
    // At most (255 × 100 + 127) / 255 = 100.
    u8::try_from((u16::from(level) * 100 + 127) / 255).unwrap_or(100)
}

/// Core 1: the rumble bytes for the controller, from the host's `bytes`.
/// In the merge with the profile's `added_rumble` off: neutral.
pub fn for_controller(bytes: [u8; 8]) -> [u8; 8] {
    if runs() && !RUMBLE_BACK.load(Ordering::Relaxed) { NEUTRAL_RUMBLE } else { bytes }
}
