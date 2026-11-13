//! The core 1 stall watch (design §6.5.1): the stall decision from the
//! counters and the times, the channel's progress in the `Front`, the
//! place markers, and the crash message's length.
mod pad;

use core::fmt::Write as _;
use pad::*;
use pad_rp_host_tests::stall::{
    self, BEAT_LIMIT_MS, CHANNEL_LIMIT_MS, CHECK_MS, Judge, Place, Report, STACK_PAINT, Seen, Stall,
};
use padii_core::crash::{Kind, MESSAGE_LEN, Record, short_path};

/// Checks each [`CHECK_MS`] from `from` to `to` (inclusive) with `seen`
/// (its beats moved by `beat` at each check); the first stall and when.
fn run(j: &mut Judge, from: u64, to: u64, mut seen: Seen, beat: bool) -> Option<(u64, Stall)> {
    let mut t = from;
    while t <= to {
        if beat {
            seen.beats = seen.beats.wrapping_add(1);
        }
        if let Some(s) = j.check(t, seen) {
            return Some((t, s));
        }
        t += CHECK_MS;
    }
    None
}

#[test]
fn a_moving_heartbeat_never_fires() {
    let mut j = Judge::new(0);
    assert_eq!(run(&mut j, CHECK_MS, 600_000, Seen::default(), true), None);
}

#[test]
fn a_stopped_heartbeat_fires_after_the_limit() {
    let mut j = Judge::new(0);
    let seen = Seen { beats: 7, ..Seen::default() };
    // The beats move until 10 s, then stay at the last value.
    assert_eq!(run(&mut j, CHECK_MS, 10_000, seen, true), None);
    let last = Seen { beats: 7 + (10_000 / CHECK_MS) as u32, ..seen };
    let fired = run(&mut j, 10_000 + CHECK_MS, 20_000, last, false);
    assert_eq!(fired, Some((10_000 + BEAT_LIMIT_MS, Stall::Beat)));
}

#[test]
fn a_core_1_that_never_beats_fires() {
    let mut j = Judge::new(500);
    assert_eq!(run(&mut j, 500 + CHECK_MS, 10_000, Seen::default(), false), Some((500 + BEAT_LIMIT_MS, Stall::Beat)));
}

#[test]
fn a_gap_in_the_checks_starts_the_times_again() {
    // A flash step stopped both cores for 1.5 s: no beat came, and core 0
    // did not check. Not a stall.
    let mut j = Judge::new(0);
    let seen = Seen { beats: 3, ..Seen::default() };
    assert_eq!(j.check(250, seen), None);
    assert_eq!(j.check(1750, seen), None);
    let s = Seen { beats: 4, ..seen };
    assert_eq!(run(&mut j, 2000, 20_000, s, true), None);
}

#[test]
fn a_request_that_waits_with_no_step_fires() {
    let mut j = Judge::new(0);
    let seen = Seen { beats: 0, waiting: true, moves: 5, flash_steps: 0 };
    assert_eq!(run(&mut j, CHECK_MS, 20_000, seen, true), Some((CHECK_MS + CHANNEL_LIMIT_MS, Stall::Channel)));
}

#[test]
fn requests_that_core_1_serves_never_fire() {
    // A busy host: a request waits at each check, but core 1 takes and
    // finishes them.
    let mut j = Judge::new(0);
    let mut seen = Seen { beats: 0, waiting: true, moves: 0, flash_steps: 0 };
    for i in 1..2000u64 {
        seen.beats += 1;
        seen.moves = seen.moves.wrapping_add(2);
        assert_eq!(j.check(i * CHECK_MS, seen), None);
    }
}

#[test]
fn a_request_that_ends_before_the_limit_does_not_fire() {
    let mut j = Judge::new(0);
    let wait = Seen { beats: 0, waiting: true, moves: 1, flash_steps: 0 };
    assert_eq!(run(&mut j, CHECK_MS, CHANNEL_LIMIT_MS, wait, true), None);
    let done = Seen { beats: 100, waiting: false, moves: 1, flash_steps: 0 };
    assert_eq!(j.check(CHANNEL_LIMIT_MS + CHECK_MS, done), None);
    // The next request starts its own time.
    let next = Seen { beats: 100, waiting: true, moves: 1, flash_steps: 0 };
    let t = CHANNEL_LIMIT_MS + 2 * CHECK_MS;
    assert_eq!(run(&mut j, t, t + CHANNEL_LIMIT_MS - CHECK_MS, next, true), None);
}

#[test]
fn the_front_counts_core_1s_steps_on_the_inboxes() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let before = pad.front.with(|f| f.progress());
    assert!(!before.waiting);
    let t = pad.hello();
    let mut b = [0u8; MAX_FRAME_LEN];
    let n = Request::Revert(Revert {}).to_frame(Header::request(t, 1), &mut b).unwrap();
    assert!(pad.submit(&b[..n]));
    // Queued: waits; core 0's copy is not a step of core 1.
    let queued = pad.front.with(|f| f.progress());
    assert!(queued.waiting);
    assert_eq!(queued.moves, before.moves);
    pad.step();
    // Taken and finished.
    let served = pad.front.with(|f| f.progress());
    assert!(!served.waiting);
    assert_eq!(served.moves, before.moves.wrapping_add(2));
}

#[test]
fn a_place_marker_keeps_its_pass_count() {
    let p = Place::new();
    assert_eq!(p.get(), 0);
    p.next(stall::oled::FRAME);
    assert_eq!(p.get(), 0x0100_0001);
    p.at(stall::oled::FLUSH, 3);
    assert_eq!(p.get(), 0x0D03_0001);
    p.at(stall::oled::WAIT, 0);
    assert_eq!(p.get(), 0x0F00_0001);
    // The pass count wraps in 16 bits and leaves the part alone.
    for _ in 0..0xFFFF {
        p.next(stall::oled::FRAME);
    }
    assert_eq!(p.get(), 0x0100_0000);
}

#[test]
fn the_longest_report_fits_the_crash_record() {
    let r = Report {
        stall: Stall::Channel,
        beats: u32::MAX,
        oled: u32::MAX,
        lights: u32::MAX,
        config: u32::MAX,
        events: u32::MAX,
        host: u32::MAX,
        stack_free: 32768,
    };
    // As the panic handler writes it: the location, then the message.
    // pad-rp is its own workspace, so `file!()` is `src/watch.rs` (the
    // records of the step 2 round show it).
    let mut rec = Record::new(Kind::Panic, 1, 0, 0, 0);
    write!(rec, "{}:{}: ", short_path("src/watch.rs"), 99999).unwrap();
    write!(rec, "{r}").unwrap();
    let text = core::str::from_utf8(rec.message()).unwrap();
    assert!(text.ends_with("s=32768"), "cut: {text}");
    assert!(rec.message().len() <= MESSAGE_LEN);
    assert_eq!(
        format!(
            "{}",
            Report {
                stall: Stall::Beat,
                beats: 12,
                oled: 0x0D03_002A,
                lights: 0x0400_0010,
                config: 0x0200_0003,
                events: 0x0100_0009,
                host: 0,
                stack_free: 20480
            }
        ),
        "c1 stall beat b=12 o=0d03002a l=04000010 c=02000003 e=01000009 s=20480"
    );
    // The host-port build: the host task's part and pass count.
    assert_eq!(
        format!(
            "{}",
            Report {
                stall: Stall::Beat,
                beats: 1478,
                oled: 0x0F00_1CE0,
                lights: 0x0400_171E,
                config: 0x0200_0004,
                events: 0x0100_0002,
                host: 0x0500_2A3F,
                stack_free: 12892
            }
        ),
        "c1 stall beat b=1478 o=0f001ce0 l=0400171e c=02000004 e=01000002 h=052a3f s=12892"
    );
}

#[test]
fn the_unused_stack_is_the_painted_words_at_the_bottom() {
    let words = [STACK_PAINT, STACK_PAINT, 0, STACK_PAINT, 7];
    assert_eq!(stall::unused(words.iter().copied()), 8);
    assert_eq!(stall::unused([0u32; 4].iter().copied()), 0);
    assert_eq!(stall::unused([STACK_PAINT; 3].iter().copied()), 12);
}

#[test]
fn the_stall_test_keys_are_outside_the_bootsel_combos() {
    use pad_rp_host_tests::{board, profile};
    let (core, channel) = (profile::STALL_TEST_KEYS, profile::STALL_TEST_CHANNEL_KEYS);
    for keys in [core, channel] {
        // A BOOTSEL combo held does not hold all of a test's keys.
        assert_ne!(keys & !board::BOOTSEL_AT_BOOT, 0);
        assert_ne!(keys & !board::BOOTSEL_HOTKEY, 0);
    }
    // Neither test's keys hold the other's.
    assert_ne!(core & !channel, 0);
    assert_ne!(channel & !core, 0);
}

/// A Save or a format in work on EP0: the request waits, and core 1
/// makes no step on the inboxes until the reply. Its flash steps show
/// that it moves, so a long one does not fire; when they stop, it does.
#[test]
fn flash_steps_keep_a_long_save_from_firing() {
    let mut judge = Judge::new(0);
    let mut seen = Seen { beats: 0, waiting: true, moves: 1, flash_steps: 0 };
    for t in (CHECK_MS..=10_000).step_by(CHECK_MS as usize) {
        seen.beats = seen.beats.wrapping_add(2);
        seen.flash_steps = seen.flash_steps.wrapping_add(3);
        assert_eq!(judge.check(t, seen), None, "{t} ms");
    }
    let mut fired = None;
    for t in (10_000 + CHECK_MS..=20_000).step_by(CHECK_MS as usize) {
        seen.beats = seen.beats.wrapping_add(2);
        fired = fired.or(judge.check(t, seen).map(|s| (s, t)));
    }
    let (what, at) = fired.expect("a request with no step of any kind fires");
    assert_eq!(what, Stall::Channel);
    assert!((10_000 + CHANNEL_LIMIT_MS..=10_000 + CHANNEL_LIMIT_MS + 2 * CHECK_MS).contains(&at), "{at}");
}
